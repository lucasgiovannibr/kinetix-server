// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Resting areas: the protection zones of towns, where food keeps working.

use std::{cell::RefCell, collections::HashSet};

use kinetix_core::Position;
use kinetix_data::items::Role;
use rustc_hash::FxHashMap;

use crate::World;

/// Whether each tile looked at so far is in a resting area.
pub(crate) type Known = RefCell<FxHashMap<Position, bool>>;

/// Two corners, from the smallest to the largest coordinates.
type Room = (Position, Position);

// ASSUMED(15.40): these three have a depot and are no resting areas, and the
// guild has none and is one, as in Canary.
/// Feyrist, Krailos and Gnomebase Alpha.
const NO_REST: [Room; 3] = [
    (
        Position::new(33_470, 32_200, 4),
        Position::new(33_530, 32_260, 8),
    ),
    (
        Position::new(33_610, 31_640, 6),
        Position::new(33_670, 31_700, 9),
    ),
    (
        Position::new(32_750, 31_725, 8),
        Position::new(32_845, 31_815, 12),
    ),
];
const ADVENTURERS_GUILD: Room = (
    Position::new(32_170, 32_278, 5),
    Position::new(32_225, 32_322, 8),
);

fn is_inside(at: Position, (first, last): Room) -> bool {
    (first.x..=last.x).contains(&at.x)
        && (first.y..=last.y).contains(&at.y)
        && (first.z..=last.z).contains(&at.z)
}

fn around(at: Position) -> impl Iterator<Item = Position> {
    let near = |of: u16| of.saturating_sub(1)..=of.saturating_add(1);
    near(at.x).flat_map(move |x| near(at.y).map(move |y| Position::new(x, y, at.z)))
}

impl World {
    /// Whether players rest on a tile: a house, or a protection zone with a
    /// depot or the temple of a town.
    #[must_use]
    pub fn is_resting_area(&self, at: Position) -> bool {
        if !self.is_safe_zone(at) || NO_REST.into_iter().any(|room| is_inside(at, room)) {
            return false;
        }
        if self.house_at(at).is_some() || is_inside(at, ADVENTURERS_GUILD) {
            return true;
        }
        if let Some(&known) = self.rests.borrow().get(&at) {
            return known;
        }
        let zone = self.zone_around(at);
        let has_depot = |&tile: &Position| {
            // Lockers may stand at the edge, out of the zone.
            around(tile).any(|near| self.house_at(near).is_none() && self.has_locker(near))
        };
        let rests =
            self.towns().any(|(_, _, temple)| zone.contains(&temple)) || zone.iter().any(has_depot);
        let mut known = self.rests.borrow_mut();
        known.extend(zone.into_iter().map(|tile| (tile, rests)));
        rests
    }

    fn has_locker(&self, at: Position) -> bool {
        let mut kinds = self
            .stack(at)
            .into_iter()
            .flatten()
            .filter_map(|item| self.types.get(item.type_id()));
        kinds.any(|kind| kind.role == Role::Depot)
    }

    /// Every tile of the same protection zone, on one floor and out of houses.
    fn zone_around(&self, start: Position) -> HashSet<Position> {
        let mut zone = HashSet::from([start]);
        let mut pending = vec![start];
        while let Some(tile) = pending.pop() {
            for near in around(tile) {
                if self.is_safe_zone(near) && self.house_at(near).is_none() && zone.insert(near) {
                    pending.push(near);
                }
            }
        }
        zone
    }
}
