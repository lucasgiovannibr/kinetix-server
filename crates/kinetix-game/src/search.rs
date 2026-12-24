// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Finding things in the depot by their type.

use crate::{Creature, CreatureId, GameEvent, Item, ItemRef, Look, Place, Refusal, World};

/// Milliseconds between two retrievals.
/// ASSUMED(15.40): as in Canary.
const PAUSE: u64 = 500;
/// Most of each part that a client is shown.
pub const MOST_FOUND: usize = 255;

/// What a player searches for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Search {
    #[default]
    Closed,
    Everything,
    One(u16, u8),
}

/// Where in the depot one thing is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Findings {
    pub type_id: u16,
    pub tier: u8,
    /// Units in the boxes and what there is of them.
    pub depot: (u32, Vec<Look>),
    pub inbox: (u32, Vec<Look>),
    pub stash: u32,
}

impl World {
    /// Opens the search, which lists all there is.
    pub fn open_search(&mut self, id: CreatureId) {
        if !self
            .creature(id)
            .is_some_and(|it| it.player().is_some_and(|it| it.near_depot))
        {
            return self.refuse(id, Refusal::NotPossible);
        }
        self.set_search(id, Search::Everything);
        self.emit(GameEvent::DepotListed { id });
    }

    pub fn close_search(&mut self, id: CreatureId) {
        self.set_search(id, Search::Closed);
    }

    fn set_search(&mut self, id: CreatureId, search: Search) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.search = search;
        }
    }

    pub(crate) fn searches(&self, id: CreatureId) -> Search {
        let player = self.creature(id).and_then(Creature::player);
        player.map_or(Search::Closed, |player| player.search)
    }

    /// Looks for one type.
    pub fn search_for(&mut self, id: CreatureId, type_id: u16, tier: u8) {
        if self.searches(id) == Search::Closed {
            return self.refuse(id, Refusal::NotPossible);
        }
        self.set_search(id, Search::One(type_id, tier));
        self.emit(GameEvent::DepotSearched { id });
    }

    /// Everything in the depot, in the inbox and in the stash, by type and
    /// tier.
    #[must_use]
    pub fn depot_list(&self, id: CreatureId) -> Vec<(u16, u8, u32)> {
        let stashed = self.stash(id);
        let stashed = stashed.map(|(type_id, amount)| ((type_id, 0), amount));
        let kept = self.kept(id);
        let kept = kept.filter(|&(number, _)| number != kinetix_core::ItemPlace::REWARDS);
        self.amounts(kept.map(|(_, kept)| kept), stashed.collect())
    }

    pub(crate) fn pieces_of(&self, item: &Item) -> u32 {
        let stackable = self
            .types
            .get(item.type_id)
            .is_some_and(|it| it.stackable());
        if stackable { item.count.into() } else { 1 }
    }

    /// Where what is searched is, in the order it is shown.
    fn found(&self, id: CreatureId, in_inbox: bool) -> Vec<(Place, &Item)> {
        let Search::One(type_id, tier) = self.searches(id) else {
            return Vec::new();
        };
        let kept = self.kept(id).filter(|&(number, _)| {
            let is_inbox = number == kinetix_core::ItemPlace::INBOX;
            number != kinetix_core::ItemPlace::REWARDS && is_inbox == in_inbox
        });
        kept.flat_map(|(_, kept)| self.items.tree(kept))
            .filter_map(|container| Some((container, self.container(container)?)))
            .flat_map(|(container, it)| {
                let items = it.items.iter();
                items.map(move |item| (Place::Inside(container), item))
            })
            .filter(|(_, item)| item.type_id == type_id && Self::tier_of_item(item) == tier)
            .collect()
    }

    pub(crate) fn found_item(
        &self,
        id: CreatureId,
        in_inbox: bool,
        index: u8,
    ) -> Option<(Place, &Item)> {
        self.found(id, in_inbox).into_iter().nth(index.into())
    }

    /// What the search for one type found.
    #[must_use]
    pub fn findings(&self, id: CreatureId) -> Option<Findings> {
        let Search::One(type_id, tier) = self.searches(id) else {
            return None;
        };
        let part = |in_inbox| {
            let found = self.found(id, in_inbox);
            let units = found.iter().map(|(_, item)| self.pieces_of(item)).sum();
            let looks = found.iter().take(MOST_FOUND);
            (
                units,
                looks.map(|(_, item)| ItemRef::Own(item).look()).collect(),
            )
        };
        Some(Findings {
            type_id,
            tier,
            depot: part(false),
            inbox: part(true),
            stash: if tier == 0 {
                self.stashed(id, type_id)
            } else {
                0
            },
        })
    }

    /// Opens the container that has something that was found.
    pub fn open_found(&mut self, id: CreatureId, in_inbox: bool, index: u8) {
        let found = self.found_item(id, in_inbox, index).map(|found| found.0);
        let Some(Place::Inside(container)) = found else {
            return self.refuse(id, Refusal::NotPossible);
        };
        if self.window_showing(id, container).is_some() {
            return;
        }
        match self.free_window(id) {
            Some(window) => {
                let _ = self.show(id, window, container);
            }
            None => self.refuse(id, Refusal::NotPossible),
        }
    }

    /// Takes as many of what was found as the player can carry.
    ///
    /// # Errors
    /// Tells why some or all of it stayed.
    pub fn retrieve(
        &mut self,
        id: CreatureId,
        (type_id, tier): (u16, u8),
        from_inbox: bool,
    ) -> Result<(), Refusal> {
        let is_container = self.types.get(type_id).is_none_or(|it| it.is_container());
        let search = self.searches(id);
        if is_container || search != Search::One(type_id, tier) {
            return Err(Refusal::NotPossible);
        }
        if !self.is_rested(id, PAUSE) {
            return Err(Refusal::Exhausted);
        }
        let found = self.found(id, from_inbox);
        let found: Vec<_> = found
            .into_iter()
            .map(|(place, it)| (place, it.id))
            .collect();
        // It is shown again only once, at the end.
        self.set_search(id, Search::Everything);
        let mut result = Ok(());
        for (place, number) in found {
            let units = self.item(place, number).map_or(0, |item| item.count);
            let bound = self.item(place, number).is_some_and(|it| self.is_bound(it));
            let destination = match bound {
                true => Err(Refusal::CannotMove),
                false => self.anywhere(id, place, number, units),
            };
            match destination {
                Ok(destination) => self.carry_out(id, place, number, units, destination),
                Err(reason) => {
                    result = Err(reason);
                    break;
                }
            }
        }
        self.set_search(id, search);
        self.emit(GameEvent::DepotSearched { id });
        result
    }
}
