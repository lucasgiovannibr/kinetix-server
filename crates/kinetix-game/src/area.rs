// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The tiles something reaches around a center.

use kinetix_core::Direction;

/// Farthest tile of an area, so that no script can ask for the whole map.
const FARTHEST: i8 = 32;

/// Tiles relative to a center, drawn as if facing north.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Area {
    straight: Vec<(i8, i8)>,
    /// Drawn as if facing northwest. Without it, diagonals use the other.
    diagonal: Vec<(i8, i8)>,
}

/// Distance of each tile of a circle from its center.
const CIRCLE: [[u8; 13]; 13] = [
    [0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0],
    [0, 0, 0, 0, 8, 8, 7, 8, 8, 0, 0, 0, 0],
    [0, 0, 0, 8, 7, 6, 6, 6, 7, 8, 0, 0, 0],
    [0, 0, 8, 7, 6, 5, 5, 5, 6, 7, 8, 0, 0],
    [0, 8, 7, 6, 5, 4, 4, 4, 5, 6, 7, 8, 0],
    [0, 8, 6, 5, 4, 3, 2, 3, 4, 5, 6, 8, 0],
    [8, 7, 6, 5, 4, 2, 1, 2, 4, 5, 6, 7, 8],
    [0, 8, 6, 5, 4, 3, 2, 3, 4, 5, 6, 8, 0],
    [0, 8, 7, 6, 5, 4, 4, 4, 5, 6, 7, 8, 0],
    [0, 0, 8, 7, 6, 5, 5, 5, 6, 7, 8, 0, 0],
    [0, 0, 0, 8, 7, 6, 6, 6, 7, 8, 0, 0, 0],
    [0, 0, 0, 0, 8, 8, 7, 8, 8, 0, 0, 0, 0],
    [0, 0, 0, 0, 0, 0, 8, 0, 0, 0, 0, 0, 0],
];

impl Area {
    /// An area from its tiles. Those too far away are left out.
    #[must_use]
    pub fn new(straight: Vec<(i8, i8)>, diagonal: Vec<(i8, i8)>) -> Self {
        let near = |tiles: Vec<(i8, i8)>| {
            let reach = -FARTHEST..=FARTHEST;
            tiles
                .into_iter()
                .filter(|(x, y)| reach.contains(x) && reach.contains(y))
                .collect()
        };
        Self {
            straight: near(straight),
            diagonal: near(diagonal),
        }
    }

    #[must_use]
    pub fn circle(radius: u8) -> Self {
        let middle = 6;
        let rows = (-middle..).zip(CIRCLE);
        let tiles = rows.flat_map(|(y, row)| {
            (-middle..)
                .zip(row)
                .filter(move |&(_, distance)| (1..=radius).contains(&distance))
                .map(move |(x, _)| (x, y))
        });
        Self::new(tiles.collect(), Vec::new())
    }

    /// A wave from the tile ahead, one tile wider on each side every `spread`
    /// tiles; a beam when `spread` is zero.
    #[must_use]
    pub fn wave(length: u8, spread: u8) -> Self {
        let length = i8::try_from(length).unwrap_or(FARTHEST).min(FARTHEST);
        let mut tiles = Vec::new();
        for ahead in 0..length {
            let side = match i8::try_from(spread) {
                // Counted from the far end, which is always the widest.
                Ok(spread) if spread > 0 => length / spread - (length - 1 - ahead) / spread,
                _ => 0,
            };
            tiles.extend((-side..=side).map(|x| (x, -ahead)));
        }
        Self::new(tiles, Vec::new())
    }

    /// The tiles as they are when facing a direction.
    pub fn facing(&self, direction: Direction) -> impl Iterator<Item = (i8, i8)> + '_ {
        let diagonal = direction.is_diagonal() && !self.diagonal.is_empty();
        let tiles = if diagonal {
            &self.diagonal
        } else {
            &self.straight
        };
        tiles.iter().map(move |&(x, y)| match direction {
            Direction::NorthEast if diagonal => (-x, y),
            Direction::SouthWest if diagonal => (x, -y),
            Direction::SouthEast if diagonal => (-x, -y),
            Direction::NorthWest if diagonal => (x, y),
            Direction::North => (x, y),
            Direction::East | Direction::NorthEast | Direction::SouthEast => (-y, x),
            Direction::South => (-x, -y),
            Direction::West | Direction::NorthWest | Direction::SouthWest => (y, -x),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn circles_grow_with_the_radius() {
        let count = |radius| Area::circle(radius).facing(Direction::North).count();
        assert_eq!((count(1), count(2), count(3), count(4)), (1, 5, 9, 21));
        assert!(Area::circle(1).facing(Direction::East).eq([(0, 0)]));
    }

    #[test]
    fn waves_open_away_from_who_casts_them() {
        let wave = Area::wave(3, 1);
        let ahead: Vec<_> = wave.facing(Direction::North).collect();
        assert_eq!(ahead.len(), 3 + 5 + 7);
        assert!(ahead.contains(&(3, -2)) && !ahead.contains(&(0, 1)));
        let east: Vec<_> = wave.facing(Direction::East).collect();
        assert!(east.contains(&(2, 2)) && !east.contains(&(-1, 0)));
        let narrow = |ahead: i8| {
            let tiles = Area::wave(8, 3);
            tiles
                .facing(Direction::North)
                .filter(|&(_, y)| y == -ahead)
                .count()
        };
        assert_eq!((narrow(0), narrow(2), narrow(7)), (1, 3, 5));
        assert_eq!(Area::wave(5, 0).facing(Direction::South).count(), 5);
        assert!(Area::wave(255, 0).facing(Direction::South).count() <= 32);
    }

    #[test]
    fn a_diagonal_is_mirrored_to_each_corner() {
        let area = Area::new(vec![(0, 0)], vec![(-1, -1)]);
        let one = |direction| area.facing(direction).next();
        assert_eq!(one(Direction::NorthEast), Some((1, -1)));
        assert_eq!(one(Direction::SouthEast), Some((1, 1)));
        assert_eq!(one(Direction::SouthWest), Some((-1, 1)));
    }
}
