// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

/// The eight ways to step. A creature only ever faces the first four.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Direction {
    North,
    East,
    #[default]
    South,
    West,
    SouthWest,
    SouthEast,
    NorthWest,
    NorthEast,
}

impl Direction {
    #[must_use]
    pub const fn is_diagonal(self) -> bool {
        matches!(
            self,
            Self::SouthWest | Self::SouthEast | Self::NorthWest | Self::NorthEast
        )
    }

    /// Change in x and y of one step.
    #[must_use]
    pub const fn offset(self) -> (i8, i8) {
        match self {
            Self::North => (0, -1),
            Self::East => (1, 0),
            Self::South => (0, 1),
            Self::West => (-1, 0),
            Self::SouthWest => (-1, 1),
            Self::SouthEast => (1, 1),
            Self::NorthWest => (-1, -1),
            Self::NorthEast => (1, -1),
        }
    }

    /// Where a creature looks while stepping this way.
    #[must_use]
    pub const fn facing(self) -> Self {
        match self {
            Self::SouthWest | Self::NorthWest => Self::West,
            Self::SouthEast | Self::NorthEast => Self::East,
            straight => straight,
        }
    }
}
