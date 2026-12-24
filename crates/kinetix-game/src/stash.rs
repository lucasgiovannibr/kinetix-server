// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The supply stash: how many units of common items a player keeps, without
//! places or weight.

use kinetix_core::{Attributes, Spot};
use kinetix_data::items::ItemType;

use crate::{
    Creature, CreatureId, GameEvent, MessageKind, Refusal, World,
    item::{ContainerId, FULL_STACK, Item, Place},
    moving::is_beside,
};

/// What a player puts in the stash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stow {
    /// So many units of what it points to.
    Units(u16),
    /// Everything that fits inside the container it points to.
    Contents,
    /// Every pile of the same type where that one is.
    Alike,
}

/// Most units moved at once.
const MOST_UNITS: u32 = 100_000;

impl World {
    /// Units of each type a player has in the stash.
    pub fn stash(&self, id: CreatureId) -> impl ExactSizeIterator<Item = (u16, u32)> + '_ {
        let player = self.creature(id).and_then(Creature::player);
        let stash = player.map(|player| &player.stash);
        stash
            .map(|stash| stash.iter())
            .unwrap_or_default()
            .map(|(&type_id, &amount)| (type_id, amount))
    }

    #[must_use]
    pub fn stashed(&self, id: CreatureId, type_id: u16) -> u32 {
        let player = self.creature(id).and_then(Creature::player);
        player.map_or(0, |player| player.stash.get(&type_id).copied().unwrap_or(0))
    }

    /// Takes units out of the stash, all of them or none.
    pub fn take_stashed(&mut self, id: CreatureId, type_id: u16, amount: u32) -> bool {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let Some(left) = player
            .stash
            .get(&type_id)
            .and_then(|kept| kept.checked_sub(amount))
        else {
            return amount == 0;
        };
        if left == 0 {
            player.stash.remove(&type_id);
        } else {
            player.stash.insert(type_id, left);
        }
        true
    }

    /// Adds units to the stash, unless there would be more than it can count.
    pub fn add_stashed(&mut self, id: CreatureId, type_id: u16, amount: u32) -> bool {
        let is_common = |kind: &ItemType| kind.stackable() && kind.ware != 0;
        if amount == 0 || !self.types.get(type_id).is_some_and(is_common) {
            return false;
        }
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let kept = player.stash.entry(type_id).or_insert(0);
        let sum = kept.checked_add(amount);
        *kept = sum.unwrap_or(*kept);
        sum.is_some()
    }

    /// Only common items: what tells one from another would be lost.
    fn is_stowable(&self, item: &Item) -> bool {
        item.attributes.is_none()
            && self
                .types
                .get(item.type_id)
                .is_some_and(|kind| kind.stackable() && kind.ware != 0)
    }

    /// Shows the stash to a player at the depot, or `anywhere` with who
    /// brings it, such as a hireling.
    ///
    /// # Errors
    /// Fails away from the depot.
    pub fn open_stash(&mut self, id: CreatureId, anywhere: bool) -> Result<(), Refusal> {
        let here = self.creature(id).map(Creature::position);
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.stash_at = here.filter(|_| anywhere);
        }
        self.check_stash(id)?;
        self.emit(GameEvent::StashShown { id });
        Ok(())
    }

    /// Puts items in the stash.
    ///
    /// # Errors
    /// Tells why nothing was stowed.
    pub fn stow(
        &mut self,
        id: CreatureId,
        (spot, stack, type_id): (Spot, u8, u16),
        what: Stow,
    ) -> Result<(), Refusal> {
        self.check_stash(id)?;
        let player = self.creature(id).and_then(Creature::player);
        if !player.is_some_and(|player| player.is_premium(self.unix_time())) {
            return Err(Refusal::NeedsPremium);
        }
        self.reach(id, spot)?;
        let (place, number) = self.find(id, spot, stack, type_id, |_| Ok(()))?;
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        if self.is_store_inbox(place) {
            return Err(Refusal::CannotStow);
        }
        self.may_carry(id, (place, Place::Nowhere), false)?;
        let has_marks = item.attributes().is_some_and(|it| {
            it.get(Attributes::ACTION_ID).is_some() || it.get(Attributes::UNIQUE_ID).is_some()
        });
        if has_marks || self.is_fastened(item) || !self.may_open(id, number) {
            return Err(Refusal::CannotStow);
        }
        let mut piles = Vec::new();
        match what {
            Stow::Units(units) => {
                if !self.is_stowable(item) {
                    return Err(Refusal::CannotStow);
                }
                if units == 0 || units > item.count {
                    return Err(Refusal::NotPossible);
                }
                piles.push((place, number, units));
            }
            Stow::Contents => {
                let inside = item.contents.ok_or(Refusal::CannotStow)?;
                self.gather(inside, None, &mut piles);
            }
            Stow::Alike => {
                if !self.is_stowable(item) {
                    return Err(Refusal::CannotStow);
                }
                if self.locker_owner(place) == Some(id) {
                    for (_, kept) in self.kept(id) {
                        self.gather(kept, Some(type_id), &mut piles);
                    }
                } else if self.owner(place) == Some(id) {
                    let carried = self.carried_of(id, type_id, None);
                    piles.extend(carried.filter(|&(place, number, _)| {
                        self.item(place, number)
                            .is_some_and(|it| self.is_stowable(it))
                    }));
                } else {
                    piles.push((place, number, item.count));
                }
            }
        }
        if piles.is_empty() {
            return Err(Refusal::NothingToStow);
        }
        let mut stowed = 0;
        for (place, number, units) in piles {
            if stowed + u32::from(units) > MOST_UNITS {
                break;
            }
            let Some(type_id) = self.item(place, number).map(|item| item.type_id) else {
                continue;
            };
            if !self.add_stashed(id, type_id, units.into()) {
                continue;
            }
            self.change_hands(place, |world| {
                if let Some(item) = world.take(place, number, units) {
                    world.destroy(item);
                }
            });
            stowed += u32::from(units);
        }
        self.traders.insert(id);
        let things = if stowed == 1 { "object" } else { "objects" };
        let text = format!("Stowed {stowed} {things}.");
        self.tell(id, MessageKind::Status, &text);
        Ok(())
    }

    /// Every stowable pile inside a container, at any depth.
    fn gather(&self, inside: ContainerId, only: Option<u16>, piles: &mut Vec<(Place, u64, u16)>) {
        for id in self.items.tree(inside) {
            let items = self.container(id).into_iter().flat_map(|it| &it.items);
            piles.extend(
                items
                    .filter(|item| only.is_none_or(|only| item.type_id == only))
                    .filter(|item| self.is_stowable(item))
                    .map(|item| (Place::Inside(id), item.id, item.count)),
            );
        }
    }

    fn check_stash(&self, id: CreatureId) -> Result<(), Refusal> {
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        let brought = creature.player().is_some_and(|player| {
            let at = player.stash_at;
            player.near_depot || at.is_some_and(|at| is_beside(at, creature.position()))
        });
        if brought {
            Ok(())
        } else {
            Err(Refusal::NotPossible)
        }
    }

    /// Takes items out of the stash, as many as the player can carry.
    ///
    /// # Errors
    /// Tells why nothing was taken.
    pub fn unstow(&mut self, id: CreatureId, type_id: u16, amount: u32) -> Result<(), Refusal> {
        self.check_stash(id)?;
        let kept = self.stashed(id, type_id);
        if amount == 0 || amount > kept {
            return Err(Refusal::NotPossible);
        }
        let kind = self.types.get(type_id).ok_or(Refusal::NotPossible)?;
        let strength = self
            .free_capacity(id)
            .checked_div(kind.weight)
            .unwrap_or(u32::MAX);
        if strength == 0 {
            return Err(Refusal::TooHeavy);
        }
        let room = self.free_places(id).saturating_mul(FULL_STACK.into());
        let most = amount.min(strength).min(MOST_UNITS);
        // Piles that are not full may have room even without free places.
        let given = [most, most.min(room), most.min(FULL_STACK.into())]
            .into_iter()
            .filter(|&units| units > 0)
            .find(|&units| self.check_room(id, &[(type_id, units)], None).is_ok())
            .ok_or(Refusal::NoRoom)?;
        if !self.take_stashed(id, type_id, given) {
            return Err(Refusal::NotPossible);
        }
        if let Err(reason) = self.give(id, type_id, given) {
            self.add_stashed(id, type_id, given);
            return Err(reason);
        }
        self.emit(GameEvent::StashShown { id });
        Ok(())
    }
}
