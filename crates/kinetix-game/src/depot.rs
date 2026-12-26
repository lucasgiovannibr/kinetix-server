// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The locker of each player: the boxes of the depot, the inbox, the supply
//! stash and the way to the market. The lockers of the map are only doors to
//! it.

use kinetix_core::{ItemPlace, Position};
use kinetix_data::items::Role;

use crate::{
    Creature, CreatureId, GameEvent, ItemHandle, Refusal, World,
    combat::zone,
    item::{ContainerId, Item, Place},
    moving::is_beside,
    player::STAFF,
};

/// Types of what is inside a locker, as the client knows them.
pub mod locker {
    pub const LOCKER: u16 = 3497;
    pub const CHEST: u16 = 3502;
    pub const INBOX: u16 = 12902;
    pub const MARKET: u16 = 12903;
    pub const STASH: u16 = 28750;
    pub const REWARDS: u16 = 19250;
}

/// The boxes, in order.
const BOXES: [u16; ItemPlace::BOXES as usize] = [
    22797, 22798, 22799, 22800, 22801, 22802, 22803, 22804, 22805, 22806, 22807, 22808, 22809,
    22810, 22811, 22812, 22813, 31915, 39723, 39724,
];

/// Most items in the boxes together, without premium and with it.
/// ASSUMED(15.40): the same as in Canary.
const DEPOT_LIMITS: [usize; 2] = [2_000, 15_000];

/// What may go in and out of a container.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Hold {
    /// As many things as it has places.
    #[default]
    Plain,
    /// What is there stays, and nothing else gets in.
    Fixed,
    /// A box of the depot: it has as many pages as needed.
    Box,
    /// Players can only take from it.
    Inbox,
}

impl Hold {
    /// Whether it shows its things in pages, and so is never full.
    pub fn has_pages(self) -> bool {
        matches!(self, Self::Box | Self::Inbox)
    }
}

/// What a player keeps in the depot.
#[derive(Debug)]
pub(crate) struct Locker {
    pub root: ContainerId,
    chest: ContainerId,
    pub inbox: ContainerId,
    /// The reward chest, which is not in the locker.
    pub rewards: ContainerId,
    boxes: Vec<ContainerId>,
    /// The locker of the map it was opened at.
    pub opened_at: Option<Position>,
}

impl World {
    pub(crate) fn locker(&self, id: CreatureId) -> Option<&Locker> {
        self.creature(id)?.player()?.locker.as_deref()
    }

    /// Makes the locker of a player who has just arrived, empty.
    pub(crate) fn furnish(&mut self, id: CreatureId) {
        const PAGE: u8 = 30;
        let root = self.new_hold(locker::LOCKER, Place::Locker(id), Hold::Fixed, 4);
        let within = Place::Inside(root);
        let boxes = u8::try_from(BOXES.len()).unwrap_or(u8::MAX);
        let chest = self.new_hold(locker::CHEST, within, Hold::Fixed, boxes);
        let inbox = self.new_hold(locker::INBOX, within, Hold::Inbox, PAGE);
        let rewards = self.new_hold(locker::REWARDS, Place::Locker(id), Hold::Inbox, PAGE);
        let boxes: Vec<_> = BOXES
            .iter()
            .map(|&type_id| {
                /// ASSUMED(15.40): places on a page, as in Canary.
                const PAGE: u8 = 32;
                self.new_hold(type_id, Place::Inside(chest), Hold::Box, PAGE)
            })
            .collect();
        let furniture = [
            (root, locker::CHEST, Some(chest)),
            (root, locker::INBOX, Some(inbox)),
            (root, locker::STASH, None),
            (root, locker::MARKET, None),
        ];
        let boxed = BOXES.iter().zip(&boxes);
        let boxed = boxed.map(|(&type_id, &inside)| (chest, type_id, Some(inside)));
        for (container, type_id, contents) in furniture.into_iter().chain(boxed) {
            let item = Item {
                id: self.items.new_id(),
                type_id,
                count: 1,
                attributes: None,
                contents,
            };
            if let Some(container) = self.items.containers.get_mut(container) {
                container.items.push(item);
            }
        }
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.locker = Some(Box::new(Locker {
                root,
                chest,
                inbox,
                rewards,
                boxes,
                opened_at: None,
            }));
        }
    }

    fn new_hold(&mut self, type_id: u16, place: Place, hold: Hold, capacity: u8) -> ContainerId {
        let id = self.items.new_container(type_id, &self.types, place);
        if let Some(container) = self.items.containers.get_mut(id) {
            container.hold = hold;
            container.capacity = capacity;
        }
        id
    }

    /// Where the depot of a player keeps what is saved with this number.
    pub(crate) fn keeps(&self, id: CreatureId, number: u8) -> Option<ContainerId> {
        let locker = self.locker(id)?;
        if number == ItemPlace::INBOX {
            return Some(locker.inbox);
        }
        if number == ItemPlace::REWARDS {
            return Some(locker.rewards);
        }
        let index = usize::from(number.checked_sub(1)?);
        locker.boxes.get(index).copied()
    }

    /// Every place of the depot that keeps things, with its number.
    pub(crate) fn kept(&self, id: CreatureId) -> impl Iterator<Item = (u8, ContainerId)> + '_ {
        let locker = self.locker(id).into_iter();
        locker.flat_map(|locker| {
            let boxes = (1..).zip(locker.boxes.iter().copied());
            boxes.chain([
                (ItemPlace::INBOX, locker.inbox),
                (ItemPlace::REWARDS, locker.rewards),
            ])
        })
    }

    /// The inbox of a player.
    #[must_use]
    pub fn inbox(&self, id: CreatureId) -> Option<ContainerId> {
        Some(self.locker(id)?.inbox)
    }

    /// The item that is the inbox, or a box of the depot, of a player.
    #[must_use]
    pub fn depot_item(&self, id: CreatureId, number: u8) -> Option<ItemHandle> {
        self.holder_of(self.keeps(id, number)?)
    }

    /// A box of the depot of a player, from 1 to 20.
    #[must_use]
    pub fn depot_box(&self, id: CreatureId, number: u8) -> Option<ContainerId> {
        self.keeps(id, number)
            .filter(|_| number <= ItemPlace::BOXES)
    }

    /// Whose locker a place is in.
    pub(crate) fn locker_owner(&self, place: Place) -> Option<CreatureId> {
        match self.items.root(place) {
            Place::Locker(id) => Some(id),
            _ => None,
        }
    }

    /// Opens the own locker, or the own reward chest, at one of the map, or
    /// closes it.
    pub(crate) fn open_locker(
        &mut self,
        id: CreatureId,
        at: Position,
        window: u8,
        rewards: bool,
    ) -> Result<(), Refusal> {
        let locker = self.locker(id).ok_or(Refusal::NotPossible)?;
        let root = if rewards { locker.rewards } else { locker.root };
        if let Some(open) = self.window_showing(id, root) {
            self.close(id, open);
            return Ok(());
        }
        if rewards {
            // Bags may have been emptied from the corpse of the boss.
            self.tidy_rewards(id);
        }
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut)
            && let Some(locker) = &mut player.locker
        {
            locker.opened_at = Some(at);
        }
        self.show(id, window, root)
    }

    /// Whether a player stands by the locker it opened last.
    pub(crate) fn is_at_locker(&self, id: CreatureId) -> bool {
        let opened = self.locker(id).and_then(|locker| locker.opened_at);
        let here = self.creature(id).map(Creature::position);
        opened
            .zip(here)
            .is_some_and(|(opened, here)| is_beside(opened, here))
    }

    /// Whether a player is where the depot can be used: next to a locker, in
    /// a protection zone.
    #[must_use]
    pub fn is_near_depot(&self, id: CreatureId) -> bool {
        let Some(here) = self.creature(id).map(Creature::position) else {
            return false;
        };
        if self.tile_flags(here) & zone::PROTECTION == 0 {
            return false;
        }
        let around = |of: u16| of.saturating_sub(1)..=of.saturating_add(1);
        around(here.x)
            .flat_map(|x| around(here.y).map(move |y| Position::new(x, y, here.z)))
            .filter_map(|position| self.stack(position))
            .flatten()
            .filter_map(|item| self.types.get(item.type_id()))
            .any(|kind| kind.role == Role::Depot)
    }

    /// Notes whether a player who moved came to the depot or left it.
    pub(crate) fn mind_depot(&mut self, id: CreatureId) {
        if self.creature(id).is_none_or(|it| it.player().is_none()) {
            return;
        }
        let near = self.is_near_depot(id);
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut)
            && std::mem::replace(&mut player.near_depot, near) != near
        {
            if std::mem::take(&mut player.in_market) {
                self.emit(GameEvent::MarketLeft { id });
            }
            if !near && self.searches(id) != crate::search::Search::Closed {
                self.close_search(id);
                self.emit(GameEvent::DepotSearchEnded { id });
            }
            self.emit(GameEvent::DepotReached { id, near });
        }
    }

    /// Items in the boxes, at any depth.
    #[must_use]
    pub fn depot_count(&self, id: CreatureId) -> usize {
        let Some(locker) = self.locker(id) else {
            return 0;
        };
        // The boxes themselves do not count.
        self.held_in(locker.chest)
            .saturating_sub(locker.boxes.len())
    }

    /// Items a player may have in the boxes together.
    #[must_use]
    pub fn depot_limit(&self, id: CreatureId) -> usize {
        let player = self.creature(id).and_then(Creature::player);
        let [free, premium] = DEPOT_LIMITS;
        if player.is_some_and(|player| player.rank >= STAFF || player.is_premium(self.unix_time()))
        {
            premium
        } else {
            free
        }
    }

    /// Items inside a container, at any depth.
    pub(crate) fn held_in(&self, container: ContainerId) -> usize {
        let tree = self.items.tree(container).into_iter();
        tree.filter_map(|id| self.container(id))
            .map(|container| container.items.len())
            .sum()
    }

    /// Whether `item`, coming from `from`, still fits in the depot that has
    /// `target`. `grows` tells whether another pile is made.
    pub(crate) fn check_depot(
        &self,
        owner: CreatureId,
        from: Place,
        item: &Item,
        grows: bool,
        splits: bool,
    ) -> Result<(), Refusal> {
        if !grows {
            return Ok(());
        }
        let in_box = |place| {
            let mut place = place;
            while let Place::Inside(id) = place {
                let Some(container) = self.container(id) else {
                    break;
                };
                if container.hold == Hold::Box {
                    return self.locker_owner(place) == Some(owner);
                }
                place = container.place;
            }
            false
        };
        let added = if in_box(from) {
            usize::from(splits)
        } else {
            1 + item.contents.map_or(0, |inside| self.held_in(inside))
        };
        if added > 0 && self.depot_count(owner) + added > self.depot_limit(owner) {
            return Err(Refusal::DepotFull);
        }
        Ok(())
    }

    /// Puts an item in the inbox of a player, whatever it holds already.
    ///
    /// # Errors
    /// Fails for what cannot be carried.
    pub fn put_in_inbox(&mut self, id: CreatureId, item: ItemHandle) -> Result<(), Refusal> {
        let inbox = self.inbox(id).ok_or(Refusal::NotPossible)?;
        self.put_inside(inbox, item)
    }
}
