// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Items on the ground that change with time.

use kinetix_core::Position;
use kinetix_data::items::Role;

use crate::{
    CreatureId, ItemHandle, World,
    agenda::Due,
    item::{ItemRef, Place},
};

/// Who may open a corpse, for a while.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Claim {
    pub character: u32,
    pub until: u64,
}

/// How long a corpse belongs to who earned it.
/// ASSUMED(15.40): ten seconds, as players describe it; Canary waits for the
/// corpse to rot.
const CLAIM_MS: u64 = 10_000;

impl World {
    /// Starts the clock of an item that was just put on a tile.
    pub(crate) fn begin_fading(&mut self, position: Position, item: u64, type_id: u16) {
        let Some(decay) = self.types.decay(type_id) else {
            return;
        };
        // One that was already fading goes on from where it was.
        let when = match self.fading.get(&item) {
            Some(&when) => when,
            None => {
                let place = Place::Ground(position);
                let left = self.item(place, item).and_then(crate::wearing::left_of);
                self.now + left.unwrap_or(u64::from(decay.seconds) * 1000)
            }
        };
        self.fading.insert(item, when);
        let Position { x, y, z } = position;
        self.schedule(when, Due::Fade { item, x, y, z });
    }

    /// Makes an item that changes with time do it after this many seconds,
    /// instead of what its type says.
    pub fn set_lasting(&mut self, item: ItemHandle, seconds: u32) {
        let Some(place) = self.whereabouts(item) else {
            return;
        };
        let type_id = self.item(place, item.number).map(crate::Item::type_id);
        if type_id.and_then(|it| self.types.decay(it)).is_none() {
            return;
        }
        let lasts = u64::from(seconds) * 1000;
        if let Place::Body(id, slot) = place {
            self.edit(place, item.number, |item| {
                crate::wearing::set_left(item, Some(lasts));
            });
            return self.emit(crate::GameEvent::WornChanged { id, slot });
        }
        let when = self.now + lasts;
        self.fading.insert(item.number, when);
        // One that is nowhere yet starts when it is put down.
        if let Place::Ground(Position { x, y, z }) = place {
            let item = item.number;
            self.schedule(when, Due::Fade { item, x, y, z });
        }
    }

    /// Keeps something as it is until it is put down again.
    pub fn stop_fading(&mut self, item: ItemHandle) {
        self.fading.remove(&item.number);
    }

    /// Number of the character a corpse is reserved for.
    #[must_use]
    pub fn corpse_owner(&self, item: ItemHandle) -> Option<u32> {
        self.claims.get(&item.number).map(|claim| claim.character)
    }

    pub(crate) fn fade(&mut self, item: u64, position: Position) {
        if self.fading.get(&item).is_none_or(|&when| when > self.now) {
            return;
        }
        let place = Place::Ground(position);
        let Some(type_id) = self.item(place, item).map(crate::Item::type_id) else {
            // It was moved: its new place has a time of its own.
            return;
        };
        self.fading.remove(&item);
        let handle = ItemHandle {
            number: item,
            place,
        };
        match self.types.decay(type_id).and_then(|decay| decay.into) {
            Some(next) if self.types.get(next).is_some() => {
                let _ = self.become_type(handle, next, None);
            }
            _ => {
                // Whatever is still inside goes with it.
                let _ = self.remove_item(handle, None);
            }
        }
    }

    /// Reserves a corpse for a player.
    pub(crate) fn claim(&mut self, item: ItemHandle, character: u32) {
        let until = self.now + CLAIM_MS;
        self.claims.insert(item.number, Claim { character, until });
    }

    /// Whether a player may look inside something that others may claim.
    pub(crate) fn may_open(&self, id: CreatureId, item: u64) -> bool {
        let character = self
            .creature(id)
            .and_then(crate::Creature::player)
            .map(|player| player.character);
        self.claims.get(&item).is_none_or(|claim| {
            claim.until <= self.now
                || Some(claim.character) == character
                || self.may_loot(id, claim.character)
        })
    }

    pub(crate) fn maker_of(&self, item: &ItemRef<'_>) -> Option<crate::stance::Maker> {
        match item {
            ItemRef::Own(item) => self.field_makers.get(&item.id).copied(),
            ItemRef::Map(_) => None,
        }
    }

    /// Forgets what was known about an item that no longer exists.
    pub(crate) fn forget_item(&mut self, item: u64) {
        self.moved.remove(&item);
        self.fading.remove(&item);
        self.claims.remove(&item);
        self.field_makers.remove(&item);
    }

    /// Removes the magic fields that others left on a tile.
    pub(crate) fn clear_fields(&mut self, position: Position) {
        self.remove_where(position, |world, type_id| {
            world
                .types
                .get(type_id)
                .is_some_and(|kind| kind.role == Role::Field && !kind.blocks)
        });
    }

    pub(crate) fn remove_of_type(&mut self, position: Position, type_id: u16) {
        self.remove_where(position, |_, other| other == type_id);
    }

    /// Items of the map itself stay.
    fn remove_where(&mut self, position: Position, which: impl Fn(&Self, u16) -> bool) {
        let found: Vec<_> = self
            .stack(position)
            .into_iter()
            .flatten()
            .filter_map(|item| match item {
                ItemRef::Own(item) if which(self, item.type_id) => Some(item.id),
                _ => None,
            })
            .collect();
        for number in found {
            let place = Place::Ground(position);
            let _ = self.remove_item(ItemHandle { number, place }, None);
        }
    }
}
