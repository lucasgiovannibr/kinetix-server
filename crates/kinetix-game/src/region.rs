// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Named regions of the map that scripts care about, such as the room of a
//! boss.

use kinetix_core::Position;

use crate::{Creature, CreatureId, World, using::Trigger};

/// What is inside two opposite corners, on every floor between them.
#[derive(Clone, Copy, Debug)]
struct Block {
    low: Position,
    high: Position,
}

impl Block {
    fn between(one: Position, other: Position) -> Self {
        Self {
            low: Position {
                x: one.x.min(other.x),
                y: one.y.min(other.y),
                z: one.z.min(other.z),
            },
            high: Position {
                x: one.x.max(other.x),
                y: one.y.max(other.y),
                z: one.z.max(other.z),
            },
        }
    }

    fn contains(&self, at: Position) -> bool {
        (self.low.x..=self.high.x).contains(&at.x)
            && (self.low.y..=self.high.y).contains(&at.y)
            && (self.low.z..=self.high.z).contains(&at.z)
    }

    fn tiles(self) -> impl Iterator<Item = Position> {
        (self.low.z..=self.high.z).flat_map(move |z| {
            (self.low.y..=self.high.y)
                .flat_map(move |y| (self.low.x..=self.high.x).map(move |x| Position { x, y, z }))
        })
    }
}

/// Regions are few and made of few blocks, so looking through all of them
/// costs less than keeping a table of their tiles.
#[derive(Debug, Default)]
pub struct Region {
    /// Each one adds or takes away; the last that has a tile decides.
    blocks: Vec<(Block, bool)>,
    /// Creatures that serve a player do not get in.
    pub bars_servants: bool,
    /// Monsters do not get out.
    pub keeps_monsters: bool,
    /// No echoes come there.
    pub bars_echoes: bool,
    /// Its monsters are as dangerous as each player chooses.
    pub is_hazardous: bool,
}

impl Region {
    #[must_use]
    pub fn contains(&self, at: Position) -> bool {
        let last = self.blocks.iter().rev().find(|(it, _)| it.contains(at));
        last.is_some_and(|&(_, inside)| inside)
    }

    /// Adds, or takes away, all between two corners.
    pub fn mark(&mut self, one: Position, other: Position, inside: bool) {
        self.blocks.push((Block::between(one, other), inside));
    }
}

impl World {
    /// Makes an empty region and tells its number.
    pub fn add_region(&mut self) -> usize {
        self.regions.push(Region::default());
        self.regions.len() - 1
    }

    pub fn region_mut(&mut self, region: usize) -> Option<&mut Region> {
        self.regions.get_mut(region)
    }

    /// Numbers of the regions with a tile.
    pub fn regions_at(&self, at: Position) -> impl Iterator<Item = usize> + '_ {
        let regions = self.regions.iter().enumerate();
        regions
            .filter(move |(_, region)| region.contains(at))
            .map(|(number, _)| number)
    }

    /// Tiles of a region that exist on the map.
    #[must_use]
    pub fn tiles_of(&self, region: usize) -> Vec<Position> {
        let Some(region) = self.regions.get(region) else {
            return Vec::new();
        };
        let mut tiles: Vec<_> = region
            .blocks
            .iter()
            .filter(|(_, inside)| *inside)
            .flat_map(|(block, _)| block.tiles())
            .filter(|&at| region.contains(at) && self.traits(at).has_ground())
            .collect();
        tiles.sort_unstable_by_key(|at| (at.z, at.y, at.x));
        tiles.dedup();
        tiles
    }

    /// Places of a region for monsters to appear, chosen by chance. One comes
    /// up again only when there are not enough.
    pub fn places_for_monsters(&mut self, region: usize, amount: usize) -> Vec<Position> {
        let mut places = self.tiles_of(region);
        places.retain(|&place| self.takes_monsters(place));
        self.chance.shuffle(&mut places);
        places.into_iter().cycle().take(amount).collect()
    }

    /// Creatures in a region.
    #[must_use]
    pub fn those_in(&self, region: usize) -> Vec<CreatureId> {
        let Some(region) = self.regions.get(region) else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for (block, _) in region.blocks.iter().filter(|(_, inside)| *inside) {
            let middle = Position {
                x: block.low.x.midpoint(block.high.x),
                y: block.low.y.midpoint(block.high.y),
                z: block.low.z,
            };
            let reach = (block.high.x - block.low.x).max(block.high.y - block.low.y) / 2 + 1;
            for id in self.creatures_around(middle, reach, block.low.z..=block.high.z) {
                let here = self.creature(id).map(Creature::position);
                if here.is_some_and(|here| region.contains(here)) && !found.contains(&id) {
                    found.push(id);
                }
            }
        }
        found
    }

    /// Whether the regions let a creature go from its tile to another.
    pub(crate) fn regions_allow(&self, id: CreatureId, to: Position) -> bool {
        if self.regions.is_empty() {
            return true;
        }
        let Some(creature) = self.creature(id) else {
            return true;
        };
        if creature.monster().is_none() {
            return true;
        }
        let served = creature.master.and_then(|master| self.creature(master));
        let serves_player = served.is_some_and(|master| master.player().is_some());
        let from = creature.position();
        self.regions.iter().all(|region| {
            if !(region.bars_servants && serves_player || region.keeps_monsters) {
                return true;
            }
            let (was, will) = (region.contains(from), region.contains(to));
            !(region.bars_servants && serves_player && will && !was
                || region.keeps_monsters && was && !will)
        })
    }

    /// Tells the regions a creature left and got into. Someone who appears
    /// comes from nowhere.
    pub(crate) fn cross_regions(&mut self, id: CreatureId, from: Option<Position>, to: Position) {
        let mut nears_hazard = false;
        for (region, area) in self.regions.iter().enumerate() {
            let was = from.is_some_and(|from| area.contains(from));
            let is = area.contains(to);
            if was != is {
                nears_hazard |= area.is_hazardous;
                let entered = is;
                self.triggers.push_back(Trigger::Region {
                    id,
                    region,
                    entered,
                });
            }
        }
        if nears_hazard && self.creature(id).is_some_and(|it| it.player().is_some()) {
            self.show_hazard(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(x: u16, y: u16) -> Position {
        Position { x, y, z: 7 }
    }

    #[test]
    fn the_last_block_decides_what_is_in_a_region() {
        let mut region = Region::default();
        region.mark(at(20, 20), at(10, 10), true);
        region.mark(at(12, 12), at(14, 14), false);
        assert!(region.contains(at(10, 20)));
        assert!(!region.contains(at(13, 13)));
        assert!(!region.contains(at(21, 20)));
        region.mark(at(13, 13), at(13, 13), true);
        assert!(region.contains(at(13, 13)));
    }
}
