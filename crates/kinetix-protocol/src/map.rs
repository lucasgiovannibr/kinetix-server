// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How a piece of the map is laid out in a message.
//!
//! Tiles go floor by floor, column by column, with no coordinates: the client
//! counts them. Runs of missing tiles become a marker with their length.

use kinetix_core::{GROUND_FLOOR, MAX_FLOOR, Position};

use crate::wire::Writer;

/// Most things the client keeps on one tile.
pub const MAX_THINGS: usize = 10;

/// Tiles the client keeps around the player: 8 west, 9 east, 6 north, 7 south.
pub const VIEW: View = View {
    left: 8,
    top: 6,
    width: 18,
    height: 14,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct View {
    pub left: i32,
    pub top: i32,
    pub width: i32,
    pub height: i32,
}

/// A rectangle around a player, repeated on every floor the player sees.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Area {
    center: Position,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

impl Area {
    /// Everything the client keeps when the player is at `center`.
    #[must_use]
    pub fn whole(center: Position) -> Self {
        Self {
            center,
            x: i32::from(center.x) - VIEW.left,
            y: i32::from(center.y) - VIEW.top,
            width: VIEW.width,
            height: VIEW.height,
        }
    }

    #[must_use]
    pub fn north_row(center: Position) -> Self {
        Self {
            height: 1,
            ..Self::whole(center)
        }
    }

    #[must_use]
    pub fn south_row(center: Position) -> Self {
        let whole = Self::whole(center);
        Self {
            y: whole.y + VIEW.height - 1,
            height: 1,
            ..whole
        }
    }

    #[must_use]
    pub fn west_column(center: Position) -> Self {
        Self {
            width: 1,
            ..Self::whole(center)
        }
    }

    #[must_use]
    pub fn east_column(center: Position) -> Self {
        let whole = Self::whole(center);
        Self {
            x: whole.x + VIEW.width - 1,
            width: 1,
            ..whole
        }
    }

    /// Writes the area. `tile` writes the things of one tile and tells whether
    /// the tile exists.
    pub(crate) fn write(
        self,
        writer: &mut Writer,
        mut tile: impl FnMut(&mut Writer, Position) -> bool,
    ) {
        const LONGEST_RUN: u8 = 0xFF;
        // Missing tiles since the last marker; none pending before the first tile.
        let mut missing: Option<u8> = None;
        for z in visible_floors(self.center.z) {
            // Floors are drawn shifted by one tile for each level of distance.
            let shift = i32::from(self.center.z) - i32::from(z);
            for x in self.x..self.x + self.width {
                for y in self.y..self.y + self.height {
                    let position = match (u16::try_from(x + shift), u16::try_from(y + shift)) {
                        (Ok(x), Ok(y)) => Some(Position::new(x, y, z)),
                        _ => None,
                    };
                    let mark = writer.len();
                    // The marker comes before the tile it leads to, so make
                    // room for it and give it back if there is no tile.
                    if let Some(run) = missing {
                        writer.u8(run).u8(0xFF);
                    }
                    if position.is_some_and(|position| tile(writer, position)) {
                        missing = Some(0);
                        continue;
                    }
                    writer.truncate(mark);
                    missing = match missing {
                        None => Some(0),
                        Some(run) if run + 1 == LONGEST_RUN => {
                            writer.u8(LONGEST_RUN).u8(0xFF);
                            None
                        }
                        Some(run) => Some(run + 1),
                    };
                }
            }
        }
        if let Some(run) = missing {
            writer.u8(run).u8(0xFF);
        }
    }
}

/// Floors shown to someone on floor `z`, in the order they are sent: from the
/// ground up on the surface, and two floors around when underground.
pub fn visible_floors(z: u8) -> impl Iterator<Item = u8> {
    let (first, count, down) = if z <= GROUND_FLOOR {
        (GROUND_FLOOR, GROUND_FLOOR + 1, false)
    } else {
        let first = z - 2;
        (first, MAX_FLOOR.min(z + 2) - first + 1, true)
    };
    (0..count).map(move |step| if down { first + step } else { first - step })
}

/// Whether the client of a player at `from` keeps the tile at `target`.
#[must_use]
pub fn sees(from: Position, target: Position) -> bool {
    if !visible_floors(from.z).any(|z| z == target.z) {
        return false;
    }
    let shift = i32::from(from.z) - i32::from(target.z);
    let dx = i32::from(target.x) - i32::from(from.x) - shift + VIEW.left;
    let dy = i32::from(target.y) - i32::from(from.y) - shift + VIEW.top;
    (0..VIEW.width).contains(&dx) && (0..VIEW.height).contains(&dy)
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use super::*;

    /// Reads an area back like the client does and returns the tiles found.
    /// Every test tile holds the single item 100.
    fn read(area: Area, bytes: &[u8]) -> HashSet<Position> {
        let mut words = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair));
        let mut found = HashSet::new();
        let mut skip = 0;
        for z in visible_floors(area.center.z) {
            let shift = i32::from(area.center.z) - i32::from(z);
            for x in area.x..area.x + area.width {
                for y in area.y..area.y + area.height {
                    if skip > 0 {
                        skip -= 1;
                        continue;
                    }
                    let mut word = words.next().unwrap();
                    while word < 0xFF00 {
                        assert_eq!(word, 100);
                        found.insert(Position::new(
                            u16::try_from(x + shift).unwrap(),
                            u16::try_from(y + shift).unwrap(),
                            z,
                        ));
                        word = words.next().unwrap();
                    }
                    skip = word & 0xFF;
                }
            }
        }
        assert_eq!((words.next(), skip), (None, 0), "bytes left or missing");
        found
    }

    fn round_trip(area: Area, exists: impl Fn(Position) -> bool) -> HashSet<Position> {
        let mut writer = Writer::default();
        area.write(&mut writer, |writer, position| {
            // Writing before finding out there is nothing must leave no trace.
            writer.u16(100);
            exists(position)
        });
        read(area, writer.as_bytes())
    }

    #[test]
    fn the_client_reads_back_exactly_the_tiles_sent() {
        for center in [
            Position::new(1000, 1000, 7),
            Position::new(1000, 1000, 0),
            Position::new(1000, 1000, 8),
            Position::new(1000, 1000, 15),
        ] {
            for area in [
                Area::whole(center),
                Area::north_row(center),
                Area::south_row(center),
                Area::west_column(center),
                Area::east_column(center),
            ] {
                assert!(round_trip(area, |_| false).is_empty());
                let all = round_trip(area, |_| true);
                assert!(all.iter().all(|&position| sees(center, position)));
                for modulus in [2, 7, 255, 256, 257, 300] {
                    let exists =
                        |p: Position| (u32::from(p.x) * 31 + u32::from(p.y)) % modulus == 0;
                    let expected: HashSet<_> = all.iter().copied().filter(|&p| exists(p)).collect();
                    assert_eq!(round_trip(area, exists), expected);
                }
            }
            let floors = visible_floors(center.z).count();
            assert_eq!(
                round_trip(Area::whole(center), |_| true).len(),
                18 * 14 * floors
            );
        }
    }

    #[test]
    fn the_edge_of_the_world_is_just_missing_tiles() {
        let corner = Position::new(0, 0, 7);
        assert_eq!(round_trip(Area::whole(corner), |p| p.z == 7).len(), 10 * 8);
    }

    #[test]
    fn floors_follow_the_client_order() {
        let floors = |z| visible_floors(z).collect::<Vec<_>>();
        assert_eq!(floors(3), [7, 6, 5, 4, 3, 2, 1, 0]);
        assert_eq!(floors(8), [6, 7, 8, 9, 10]);
        assert_eq!(floors(15), [13, 14, 15]);
    }
}
