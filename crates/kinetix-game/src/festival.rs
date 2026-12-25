// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the events of today change for everyone.

use crate::World;

/// In hundredths of the usual.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Festivity {
    pub skill: u16,
    pub loot: u16,
    /// Of what bosses that reward each fighter give.
    pub boss_loot: u16,
    pub births: u16,
    /// Added to the chance of a fusion, in a hundred.
    pub forge: i16,
    pub double_bestiary: bool,
    pub double_bosstiary: bool,
}

impl Default for Festivity {
    fn default() -> Self {
        Self {
            skill: 100,
            loot: 100,
            boss_loot: 100,
            births: 100,
            forge: 0,
            double_bestiary: false,
            double_bosstiary: false,
        }
    }
}

impl Festivity {
    pub(crate) fn skill(self) -> f64 {
        f64::from(self.skill) / 100.0
    }

    /// How much more likely loot is.
    pub(crate) fn loot(self) -> f64 {
        f64::from(self.loot) / 100.0
    }

    pub(crate) fn boss_loot(self) -> f64 {
        f64::from(self.boss_loot) / 100.0
    }

    /// How long a monster takes to return.
    pub(crate) fn wait(self, usual: u64) -> u64 {
        usual * 100 / u64::from(self.births.max(1))
    }

    pub(crate) fn fusion(self, usual: u32) -> u32 {
        usual.saturating_add_signed(self.forge.into()).min(100)
    }
}

impl World {
    #[must_use]
    pub fn festivity(&self) -> Festivity {
        self.festivity
    }

    /// Changes what is different today. Monsters already on their way back
    /// keep the time they had.
    pub fn celebrate(&mut self, festivity: Festivity) {
        self.festivity = festivity;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_parts_of_the_usual() {
        let usual = Festivity::default();
        assert_eq!((usual.wait(60_000), usual.fusion(50)), (60_000, 50));
        let more = Festivity {
            births: 200,
            forge: 20,
            ..usual
        };
        assert_eq!((more.wait(60_000), more.fusion(65)), (30_000, 85));
        assert_eq!(more.fusion(95), 100);
        // Nobody is born all at once because of a mistake in a file.
        let none = Festivity { births: 0, ..usual };
        assert_eq!(none.wait(1_000), 100_000);
    }
}
