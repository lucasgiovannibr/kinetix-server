// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::{collections::HashMap, ops::RangeInclusive};

use kinetix_core::Position;

use crate::CreatureId;

const CELL_BITS: u16 = 4;

type Cell = (u16, u16, u8);

/// Finds creatures by place. Each 16x16 cell lists its creatures from the
/// earliest to the latest arrival, which is also their order on a tile.
#[derive(Debug, Default)]
pub struct Grid {
    cells: HashMap<Cell, Vec<(Position, CreatureId)>>,
}

impl Grid {
    /// Puts a creature on a tile after all others, or right before one.
    pub fn insert(&mut self, position: Position, id: CreatureId, before: Option<CreatureId>) {
        let cell = self.cells.entry(cell(position)).or_default();
        let index = before.and_then(|it| cell.iter().position(|&(_, other)| other == it));
        cell.insert(index.unwrap_or(cell.len()), (position, id));
    }

    pub fn remove(&mut self, position: Position, id: CreatureId) {
        if let Some(creatures) = self.cells.get_mut(&cell(position)) {
            creatures.retain(|&(_, other)| other != id);
            if creatures.is_empty() {
                self.cells.remove(&cell(position));
            }
        }
    }

    pub fn at(&self, position: Position) -> impl Iterator<Item = CreatureId> + '_ {
        self.cells
            .get(&cell(position))
            .into_iter()
            .flatten()
            .filter(move |&&(place, _)| place == position)
            .map(|&(_, id)| id)
    }

    /// Creatures up to `reach` tiles away in x and y, on the given floors.
    pub fn around(
        &self,
        center: Position,
        reach: u16,
        floors: RangeInclusive<u8>,
    ) -> impl Iterator<Item = CreatureId> + '_ {
        let span = move |middle: u16| {
            (middle.saturating_sub(reach) >> CELL_BITS)
                ..=(middle.saturating_add(reach) >> CELL_BITS)
        };
        floors
            .flat_map(move |z| span(center.x).map(move |x| (x, z)))
            .flat_map(move |(x, z)| span(center.y).map(move |y| (x, y, z)))
            .filter_map(|cell| self.cells.get(&cell))
            .flatten()
            .filter(move |(place, _)| {
                place.x.abs_diff(center.x) <= reach && place.y.abs_diff(center.y) <= reach
            })
            .map(|&(_, id)| id)
    }
}

fn cell(position: Position) -> Cell {
    (position.x >> CELL_BITS, position.y >> CELL_BITS, position.z)
}
