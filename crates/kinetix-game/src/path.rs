// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Finding the way to something close by.

use std::{cmp::Reverse, collections::BinaryHeap};

use kinetix_core::{Direction, Position};
use rustc_hash::FxHashMap;

use crate::{CreatureId, Refusal, World, moving::Intent};

/// Tiles looked at before giving up, enough for everything on the screen.
const MOST_TILES: usize = 1000;
/// How far from the start a path may go: the edge of the screen.
const FARTHEST: u16 = 12;
const STRAIGHT: u32 = 10;
/// As much longer as the step takes.
const DIAGONAL: u32 = 30;

/// How close to the target a path has to end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reach {
    pub near: u16,
    pub far: u16,
    /// Whether nothing may be in between.
    pub sight: bool,
}

impl Reach {
    pub const BESIDE: Self = Self {
        near: 0,
        far: 1,
        sight: false,
    };
}

pub(crate) const DIRECTIONS: [Direction; 8] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
    Direction::NorthEast,
    Direction::SouthEast,
    Direction::SouthWest,
    Direction::NorthWest,
];

impl World {
    /// Walks until beside `target` and then carries out the intent.
    pub(crate) fn approach(
        &mut self,
        id: CreatureId,
        target: Position,
        intent: Intent,
        now: u64,
    ) -> Result<(), Refusal> {
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        let path = self
            .find_path(id, creature.position(), target, Reach::BESIDE)
            .ok_or(Refusal::NoWay)?;
        self.follow_path_to(id, path, Some(intent), now);
        Ok(())
    }

    /// The quickest way between two places for someone who avoids danger.
    #[must_use]
    pub fn way(
        &self,
        from: Position,
        to: Position,
        near: u16,
        far: u16,
        sight: bool,
    ) -> Option<Vec<Direction>> {
        let reach = Reach { near, far, sight };
        self.find_path(CreatureId::default(), from, to, reach)
    }

    /// The quickest way for a creature to walk near a place.
    #[must_use]
    pub fn way_of(
        &self,
        id: CreatureId,
        to: Position,
        near: u16,
        far: u16,
        sight: bool,
    ) -> Option<Vec<Direction>> {
        let from = self.creature(id)?.position();
        self.find_path(id, from, to, Reach { near, far, sight })
    }

    /// The quickest way for a creature from a tile to one near `target` on the
    /// same floor. Empty when it is already there.
    pub(crate) fn find_path(
        &self,
        id: CreatureId,
        from: Position,
        target: Position,
        reach: Reach,
    ) -> Option<Vec<Direction>> {
        if from.z != target.z || distance(from, target) > FARTHEST {
            return None;
        }
        let arrives = |position| {
            (reach.near..=reach.far).contains(&distance(position, target))
                && (!reach.sight || self.has_clear_line(position, target))
        };
        // A diagonal costs more than going around, so the steps left are at
        // least those along both axes.
        let ahead = |position: Position| {
            let along = |one: u16, other: u16| one.abs_diff(other).saturating_sub(reach.far);
            let steps = along(position.x, target.x) + along(position.y, target.y);
            u32::from(steps) * STRAIGHT
        };
        let mut open = BinaryHeap::from([Reverse((ahead(from), 0_u32, 0_u32))]);
        let mut numbers = vec![from];
        // Cost to get to a tile and the last step taken.
        let mut best: FxHashMap<Position, (u32, Option<Direction>)> = FxHashMap::default();
        best.insert(from, (0, None));
        while let Some(Reverse((_, cost, number))) = open.pop() {
            let here = *numbers.get(number as usize)?;
            if best.get(&here).is_some_and(|&(known, _)| known < cost) {
                continue;
            }
            if arrives(here) {
                return walk_back(&best, here);
            }
            for direction in DIRECTIONS {
                let Some(next) = here.step(direction) else {
                    continue;
                };
                if distance(next, from) > FARTHEST {
                    continue;
                }
                let step = if direction.is_diagonal() {
                    DIAGONAL
                } else {
                    STRAIGHT
                };
                let total = cost + step;
                if best.get(&next).is_some_and(|&(known, _)| known <= total) {
                    continue;
                }
                if !self.may_enter(id, next) {
                    continue;
                }
                if numbers.len() >= MOST_TILES {
                    return None;
                }
                best.insert(next, (total, Some(direction)));
                let number = u32::try_from(numbers.len()).ok()?;
                numbers.push(next);
                open.push(Reverse((total + ahead(next), total, number)));
            }
        }
        None
    }
}

/// Steps between two tiles, when diagonals count as one.
pub(crate) fn distance(one: Position, other: Position) -> u16 {
    one.x.abs_diff(other.x).max(one.y.abs_diff(other.y))
}

fn walk_back(
    best: &FxHashMap<Position, (u32, Option<Direction>)>,
    end: Position,
) -> Option<Vec<Direction>> {
    let mut path = Vec::new();
    let mut here = end;
    while let (_, Some(direction)) = *best.get(&here)? {
        path.push(direction);
        let (dx, dy) = direction.offset();
        here = here.offset(-dx, -dy, 0)?;
    }
    path.reverse();
    Some(path)
}
