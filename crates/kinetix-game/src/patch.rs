// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Parts of the map that scripts replace, as when a flood comes.

use kinetix_core::Position;
use kinetix_data::map::BaseMap;

use crate::{
    GameEvent, World,
    item::{Entry, Pile, Place},
};

impl World {
    /// Puts every tile of a small map in the place of what is there now.
    /// Creatures stay where they are; the zones and houses of the map do too.
    /// Returns how many tiles changed.
    pub fn lay_map(&mut self, patch: &BaseMap) -> usize {
        let mut count = 0;
        for (position, tile) in patch.tiles() {
            if self
                .map
                .tile(position)
                .is_some_and(|it| it.house_id().is_some())
            {
                continue;
            }
            self.forget_ground(position);
            // What the map already has costs nothing.
            let is_original = self.map.tile(position).is_some_and(|original| {
                let plain = |it: kinetix_data::map::Item<'_>| (it.type_id, it.details.is_some());
                let is_plain = tile.items().all(|it| it.details.is_none());
                is_plain && original.items().map(plain).eq(tile.items().map(plain))
            });
            if is_original {
                self.piles.remove(&position);
            } else {
                let place = Place::Ground(position);
                let entries = tile
                    .items()
                    .map(|item| Entry::Own(self.items.adopt(item, &self.types, place)));
                let entries = entries.collect();
                let traits = tile.traits();
                self.piles.insert(position, Pile { entries, traits });
            }
            self.emit(GameEvent::GroundReplaced { position });
            count += 1;
        }
        count
    }

    /// Everything that was put or changed on a tile is gone.
    fn forget_ground(&mut self, position: Position) {
        let own: Vec<_> = self
            .piles
            .get(&position)
            .into_iter()
            .flat_map(|pile| &pile.entries)
            .filter_map(|entry| match entry {
                Entry::Own(item) => Some(item.id),
                Entry::Map(_) => None,
            })
            .collect();
        for id in own {
            if let Some(item) = self.take_from_ground(position, id) {
                self.destroy(item);
            }
        }
    }
}
