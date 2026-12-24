// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::BTreeMap;

/// A value scripts keep about a player or the world.
#[derive(Clone, Debug, PartialEq)]
pub enum Data {
    Flag(bool),
    Whole(i64),
    Real(f64),
    Text(String),
    List(Vec<Self>),
    Map(BTreeMap<String, Self>),
}

impl Data {
    #[must_use]
    pub fn whole(&self) -> Option<i64> {
        match self {
            Self::Whole(value) => Some(*value),
            _ => None,
        }
    }

    /// Longest name of a value.
    pub const LONGEST_NAME: usize = 190;
    /// Deepest a list or map can be inside others.
    pub const DEEPEST: usize = 16;

    /// Most a value may take, by `size`.
    pub const LARGEST: usize = 60_000;

    /// About how many bytes the value takes when kept.
    #[must_use]
    pub fn size(&self) -> usize {
        match self {
            Self::Flag(_) | Self::Whole(_) | Self::Real(_) => 8,
            Self::Text(text) => text.len(),
            Self::List(list) => list.iter().map(|value| 1 + value.size()).sum(),
            Self::Map(map) => map
                .iter()
                .map(|(name, value)| name.len() + value.size())
                .sum(),
        }
    }

    /// Whether something can be kept under this name.
    #[must_use]
    pub fn is_name(name: &str) -> bool {
        !name.is_empty() && name.len() <= Self::LONGEST_NAME && !name.contains(char::is_control)
    }
}
