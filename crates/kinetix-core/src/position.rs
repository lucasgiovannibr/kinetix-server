// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::fmt;

use crate::Direction;

/// Deepest floor of the world; floor 7 is ground level.
pub const MAX_FLOOR: u8 = 15;

/// The surface. Smaller floors are above it, larger ones underground.
pub const GROUND_FLOOR: u8 = 7;

/// A tile coordinate in the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct Position {
    pub x: u16,
    pub y: u16,
    pub z: u8,
}

impl Position {
    #[must_use]
    pub const fn new(x: u16, y: u16, z: u8) -> Self {
        Self { x, y, z }
    }

    /// The position `dx` tiles east, `dy` south and `dz` floors down.
    /// `None` outside the world.
    #[must_use]
    pub fn offset(self, dx: i8, dy: i8, dz: i8) -> Option<Self> {
        let z = self.z.checked_add_signed(dz)?;
        (z <= MAX_FLOOR).then_some(Self {
            x: self.x.checked_add_signed(i16::from(dx))?,
            y: self.y.checked_add_signed(i16::from(dy))?,
            z,
        })
    }

    #[must_use]
    pub fn step(self, direction: Direction) -> Option<Self> {
        let (dx, dy) = direction.offset();
        self.offset(dx, dy, 0)
    }
}

impl fmt::Display for Position {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "({}, {}, {})", self.x, self.y, self.z)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_stop_at_the_edge_of_the_world() {
        let corner = Position::new(0, 0, 0);
        assert_eq!(corner.step(Direction::NorthWest), None);
        assert_eq!(
            corner.step(Direction::SouthEast),
            Some(Position::new(1, 1, 0))
        );
        assert_eq!(corner.offset(0, 0, -1), None);
        assert_eq!(Position::new(5, 5, MAX_FLOOR).offset(0, 0, 1), None);
    }

    #[test]
    fn stays_small() {
        assert_eq!(size_of::<Position>(), 6);
    }
}
