// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Shortcuts of the client for handling items: to put something on with a key,
//! to turn furniture and to sort a container.

use std::cmp::{Ordering, Reverse};

use kinetix_core::{Attributes, Spot};
use kinetix_data::items::{Weapon, Wear};

use crate::{
    Creature, CreatureId, GameEvent, Item, ItemRef, Place, Refusal, World, depot::Hold,
    inventory::slot, item::ContainerId, moving::Destination,
};

/// Milliseconds between things done with keys and buttons.
/// ASSUMED(15.40): both as in Canary.
const PAUSE: u64 = 200;
const PAUSE_SORTING: u64 = 500;

/// What the items of a container are put in order by.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SortKey {
    Name,
    Weight,
    Expiry,
    Units,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Sorting {
    pub by: SortKey,
    pub descending: bool,
    /// Containers come before everything else.
    pub containers_first: bool,
    /// Also what is in the containers inside.
    pub nested: bool,
}

impl World {
    /// Counts something a player does with a key. False if it was too soon.
    pub(crate) fn is_rested(&mut self, id: CreatureId, pause: u64) -> bool {
        let now = self.now;
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let rested = now >= player.may_use_at;
        if rested {
            player.may_use_at = now + pause;
        }
        rested
    }

    /// Puts on an item of a type that the player carries, or takes it off if
    /// it is already worn.
    pub fn equip_by_key(&mut self, id: CreatureId, type_id: u16, tier: Option<u8>) {
        let result = if self.is_rested(id, PAUSE) {
            self.try_equip(id, type_id, tier)
        } else {
            Err(Refusal::Exhausted)
        };
        match result {
            Ok(()) => self.set_training(id, false),
            Err(reason) => self.refuse(id, reason),
        }
    }

    fn try_equip(&mut self, id: CreatureId, type_id: u16, tier: Option<u8>) -> Result<(), Refusal> {
        // A key may have been given either of the two forms.
        let type_id = self.types.kept_form(type_id);
        let worn_type = self.types.worn_form(type_id);
        let kind = *self.types.get(type_id).ok_or(Refusal::NotPossible)?;
        let worn_in = match kind.wear {
            Some(Wear::BothHands) => slot::LEFT_HAND,
            Some(Wear::Slot(slot)) => slot,
            None if kind.weapon == Weapon::Ammunition => slot::EXTRA,
            None => return Err(Refusal::CannotWearThere),
        };
        let is_it = |item: &Item| {
            let own = item.attributes().and_then(|it| it.number(Attributes::TIER));
            [type_id, worn_type].contains(&item.type_id())
                && tier.is_none_or(|tier| own.unwrap_or(0) == i64::from(tier))
        };
        let worn = self.worn_item(id, worn_in, None);
        if let Some(worn) = worn.filter(|worn| is_it(worn)) {
            let number = worn.id;
            return self.take_off(id, worn_in, number);
        }
        let found = self
            .carried_of(id, type_id, None)
            .find(|&(place, number, _)| {
                matches!(place, Place::Inside(_)) && self.item(place, number).is_some_and(is_it)
            });
        let (from, number, _) = found.ok_or(Refusal::NotPossible)?;
        // Arrows go to the quiver, if there is one.
        if kind.weapon == Weapon::Ammunition {
            let quiver = self.worn_item(id, slot::RIGHT_HAND, None);
            let quiver = quiver.filter(|it| self.types.get(it.type_id).is_some_and(|it| it.quiver));
            if let Some(inside) = quiver.and_then(Item::contents) {
                return self.pour(id, (from, number), inside);
            }
        }
        // What stands in the way in the other hand goes first.
        let other = match worn_in {
            slot::LEFT_HAND => slot::RIGHT_HAND,
            slot::RIGHT_HAND => slot::LEFT_HAND,
            _ => 0,
        };
        if self.can_wear(id, type_id, worn_in, None) == Err(Refusal::BothHandsNeeded)
            && let Some(held) = self.worn_item(id, other, None).map(|held| held.id)
        {
            self.take_off(id, other, held)?;
        }
        self.can_wear(id, type_id, worn_in, None)?;
        let units = self.item(from, number).map_or(0, |item| item.count);
        let worn = self.worn_item(id, worn_in, None);
        let destination = match worn {
            None => Destination::Body(worn_in),
            Some(worn) => Destination::Exchange(worn_in, worn.id),
        };
        if let (Some(worn), Place::Inside(container)) = (worn, from) {
            self.check_inside(worn, container, false)?;
        }
        self.carry_out(id, from, number, units, destination);
        Ok(())
    }

    /// Puts something worn in the bags of the player.
    fn take_off(&mut self, id: CreatureId, worn_in: u8, number: u64) -> Result<(), Refusal> {
        let from = Place::Body(id, worn_in);
        let units = self.item(from, number).map_or(0, |item| item.count);
        let destination = match self.anywhere(id, from, number, units)? {
            it @ (Destination::Front(_) | Destination::Merge(Place::Inside(_), _)) => it,
            _ => return Err(Refusal::NoRoom),
        };
        self.carry_out(id, from, number, units, destination);
        Ok(())
    }

    /// Turns furniture to its next side.
    pub fn rotate(&mut self, id: CreatureId, spot: Spot, stack: u8, type_id: u16, now: u64) {
        self.act(
            id,
            crate::moving::Intent::Rotate(spot, stack, type_id),
            now,
            true,
        );
    }

    pub(crate) fn try_rotate(
        &mut self,
        id: CreatureId,
        (spot, stack, type_id): (Spot, u8, u16),
    ) -> Result<(), Refusal> {
        if crate::PodiumKind::of(type_id).is_some() {
            return self.try_turn_podium(id, (spot, stack, type_id));
        }
        let next = self.types.notes(type_id).map_or(0, |notes| notes.rotates);
        if next == 0 {
            return Err(Refusal::NotPossible);
        }
        let (place, number) = self.find(id, spot, stack, type_id, |_| Ok(()))?;
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        let marks = ItemRef::Own(item).marks();
        let sleeper = item.attributes();
        let sleeper = sleeper.and_then(|it| it.get(kinetix_core::Attributes::SLEEPER));
        let is_held = marks.unique_id != 0 || marks.action_id == crate::barter::FASTENED;
        if is_held || sleeper.is_some() {
            return Err(Refusal::NotPossible);
        }
        self.may_carry(id, (place, place), false)?;
        self.become_type(crate::ItemHandle { number, place }, next, None)
    }

    /// Whether what a window shows can be put in order. Only the own things:
    /// what lies around may be seen by others.
    #[must_use]
    pub fn may_sort(&self, id: CreatureId, window: u8) -> bool {
        let Some(shown) = self.window(id, window) else {
            return false;
        };
        let place = Place::Inside(shown);
        let is_free = |it: &crate::Container| matches!(it.hold, Hold::Plain);
        self.keeper(place) == Some(id)
            && self.container(shown).is_some_and(is_free)
            && !self.is_store_inbox(place)
    }

    /// Whether a window shows something the player carries.
    #[must_use]
    pub fn shows_own(&self, id: CreatureId, window: u8) -> bool {
        let shown = self.window(id, window);
        shown.is_some_and(|shown| self.owner(Place::Inside(shown)) == Some(id))
    }

    /// Whether the depot search is offered in a window: in those of its own
    /// locker.
    #[must_use]
    pub fn may_search_from(&self, id: CreatureId, window: u8) -> bool {
        let shown = self.window(id, window);
        shown.is_some_and(|shown| {
            matches!(self.items.root(Place::Inside(shown)), Place::Locker(owner) if owner == id)
        })
    }

    /// Puts what a window shows in order.
    pub fn sort_window(&mut self, id: CreatureId, window: u8, sorting: Sorting) {
        let Some(shown) = self.window(id, window) else {
            return;
        };
        if !self.is_rested(id, PAUSE_SORTING) {
            return self.refuse(id, Refusal::Exhausted);
        }
        let is_free = |hold| matches!(hold, Hold::Plain);
        if !self.may_sort(id, window) {
            return self.refuse(id, Refusal::NotPossible);
        }
        let containers = match sorting.nested {
            true => self.items.tree(shown),
            false => vec![shown],
        };
        for container in containers {
            if self.container(container).is_some_and(|it| is_free(it.hold)) {
                self.sort(container, sorting);
            }
        }
        self.traders.insert(id);
    }

    fn sort(&mut self, container: ContainerId, sorting: Sorting) {
        let Some(found) = self.items.containers.get_mut(container) else {
            return;
        };
        let mut items = std::mem::take(&mut found.items);
        let types = &self.types;
        let units = |item: &Item| match types.get(item.type_id).is_some_and(|it| it.stackable()) {
            true => item.count,
            false => 1,
        };
        let left = |item: &Item| {
            let own = item
                .attributes()
                .and_then(|it| it.number(Attributes::DURATION));
            let whole = || types.lifetime(item.type_id).map(|it| i64::from(it) * 1000);
            // What never ends comes last.
            own.or_else(whole).unwrap_or(i64::MAX)
        };
        let compare = |one: &Item, two: &Item| match sorting.by {
            SortKey::Name => types.name(one.type_id).cmp(types.name(two.type_id)),
            SortKey::Weight => {
                let weight = |it: &Item| self.items.weight(it, it.count, types);
                weight(one).cmp(&weight(two))
            }
            SortKey::Expiry => left(one).cmp(&left(two)),
            SortKey::Units => units(one).cmp(&units(two)),
        };
        items.sort_by(|one, two| {
            let holds = |item: &Item| Reverse(item.contents.is_some());
            let apart = match sorting.containers_first {
                true => holds(one).cmp(&holds(two)),
                false => Ordering::Equal,
            };
            let order = compare(one, two);
            let order = if sorting.descending {
                order.reverse()
            } else {
                order
            };
            apart
                .then(order)
                .then_with(|| one.type_id.cmp(&two.type_id))
        });
        let mut viewers = Vec::new();
        if let Some(found) = self.items.containers.get_mut(container) {
            found.items = items;
            viewers.clone_from(&found.viewers);
        }
        for id in viewers {
            if let Some(window) = self.window_showing(id, container) {
                self.emit(GameEvent::WindowShown { id, window });
            }
        }
    }
}
