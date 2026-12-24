// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use serde::{Deserialize, Serialize};

/// What a blow is made of. Numbered as scripts number it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Element {
    #[default]
    Physical = 0,
    Fire = 1,
    Earth = 2,
    Energy = 3,
    /// Nothing protects from it.
    Pure = 4,
    LifeDrain = 5,
    ManaDrain = 6,
    Healing = 7,
    Drown = 8,
    Ice = 9,
    Holy = 10,
    Death = 11,
    Agony = 12,
    Neutral = 13,
}

impl Element {
    pub const ALL: [Self; 14] = [
        Self::Physical,
        Self::Fire,
        Self::Earth,
        Self::Energy,
        Self::Pure,
        Self::LifeDrain,
        Self::ManaDrain,
        Self::Healing,
        Self::Drown,
        Self::Ice,
        Self::Holy,
        Self::Death,
        Self::Agony,
        Self::Neutral,
    ];

    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// As players read it.
    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Physical => "physical",
            Self::Fire => "fire",
            Self::Earth => "earth",
            Self::Energy => "energy",
            Self::Pure => "undefined",
            Self::LifeDrain => "life drain",
            Self::ManaDrain => "mana drain",
            Self::Healing => "healing",
            Self::Drown => "drown",
            Self::Ice => "ice",
            Self::Holy => "holy",
            Self::Death => "death",
            Self::Agony => "agony",
            Self::Neutral => "neutral",
        }
    }

    /// From the names used in data files.
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "physical" => Self::Physical,
            "fire" => Self::Fire,
            "earth" | "poison" => Self::Earth,
            "energy" => Self::Energy,
            "lifedrain" => Self::LifeDrain,
            "manadrain" => Self::ManaDrain,
            "drown" => Self::Drown,
            "ice" => Self::Ice,
            "holy" => Self::Holy,
            "death" => Self::Death,
            _ => return None,
        })
    }
}

/// A percentage for each element: positive protects, negative weakens.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Resistances([i8; Element::ALL.len()]);

impl Resistances {
    #[must_use]
    pub fn get(&self, element: Element) -> i8 {
        self.0.get(element as usize).copied().unwrap_or(0)
    }

    pub fn set(&mut self, element: Element, percent: i8) {
        if let Some(known) = self.0.get_mut(element as usize) {
            *known = percent;
        }
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.0.iter().all(|&percent| percent == 0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_and_elements_agree() {
        for (number, element) in (0..).zip(Element::ALL) {
            assert_eq!(element as u8, number);
            assert_eq!(Element::numbered(number), Some(element));
        }
        assert_eq!(Element::numbered(14), None);
    }
}
