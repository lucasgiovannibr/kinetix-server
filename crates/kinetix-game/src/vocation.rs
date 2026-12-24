// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

/// What a vocation changes. Vocations are numbered as in the database.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Vocation {
    health: u32,
    mana: u32,
    /// In ounces.
    capacity: u32,
    /// How much harder each magic level is than the one before.
    magic: f64,
    /// The same for each skill, in the order of the player's skills.
    skills: [f64; 7],
    /// Milliseconds for one point of health, and for two of mana, once fed.
    pub(crate) health_every: u32,
    pub(crate) mana_every: u32,
    pub(crate) mitigation: Mitigation,
    pub promoted: bool,
}

/// How shielding and shields reduce what gets through the armor.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Mitigation {
    pub skill: f64,
    pub shield: f64,
    /// With a two-handed weapon.
    pub weapon: f64,
}

/// Tries for the first level of each skill above the initial one.
const FIRST_TRIES: [f64; 7] = [50.0, 50.0, 50.0, 50.0, 30.0, 100.0, 20.0];
/// Level every skill starts with.
pub(crate) const FIRST_SKILL_LEVEL: u16 = 10;
const FIRST_MAGIC_MANA: f64 = 1600.0;

impl Vocation {
    /// Until this level everyone grows as if without a vocation.
    const FIRST_LEVELS: u32 = 8;
    const NONE: Self = Self {
        health: 5,
        mana: 5,
        capacity: 10,
        magic: 4.0,
        skills: [1.5, 2.0, 2.0, 2.0, 2.0, 1.5, 1.1],
        health_every: 12_000,
        mana_every: 6_000,
        mitigation: Mitigation {
            skill: 1.3,
            shield: 2.05,
            weapon: 1.25,
        },
        promoted: false,
    };

    /// In lower case; empty for a number that is not in use.
    #[must_use]
    pub fn name_of(number: u8) -> &'static str {
        const NAMES: [&str; 11] = [
            "none",
            "sorcerer",
            "druid",
            "paladin",
            "knight",
            "master sorcerer",
            "elder druid",
            "royal paladin",
            "elite knight",
            "monk",
            "exalted monk",
        ];
        NAMES.get(usize::from(number)).copied().unwrap_or_default()
    }

    /// The vocation before any promotion.
    #[must_use]
    pub fn base_of(number: u8) -> u8 {
        match number {
            5..=8 => number - 4,
            10 => 9,
            other => other,
        }
    }

    #[must_use]
    pub fn get(number: u8) -> Self {
        let mage = Mitigation {
            skill: 1.26,
            shield: 2.0,
            weapon: 1.2,
        };
        let light = Mitigation {
            skill: 1.28,
            shield: 2.08,
            weapon: 1.2,
        };
        let base = match number {
            1 | 5 => Self {
                mana: 30,
                magic: 1.1,
                mana_every: 3_000,
                mitigation: mage,
                ..Self::NONE
            },
            2 | 6 => Self {
                mana: 30,
                magic: 1.1,
                skills: [1.5, 1.8, 1.8, 1.8, 1.8, 1.5, 1.1],
                mana_every: 3_000,
                mitigation: mage,
                ..Self::NONE
            },
            3 | 7 => Self {
                health: 10,
                mana: 15,
                capacity: 20,
                magic: 1.4,
                skills: [1.2, 1.2, 1.2, 1.2, 1.1, 1.1, 1.1],
                health_every: 8_000,
                mana_every: 4_000,
                mitigation: light,
                ..Self::NONE
            },
            4 | 8 => Self {
                health: 15,
                capacity: 25,
                magic: 3.0,
                skills: [1.1, 1.1, 1.1, 1.1, 1.4, 1.1, 1.1],
                health_every: 6_000,
                ..Self::NONE
            },
            9 | 10 => Self {
                health: 10,
                mana: 10,
                capacity: 25,
                magic: 1.3,
                skills: [1.1, 1.5, 1.5, 1.5, 2.0, 1.2, 1.1],
                health_every: 6_000,
                mitigation: light,
                ..Self::NONE
            },
            _ => return Self::NONE,
        };
        // Promotions only make recovering quicker.
        let (health_every, mana_every, promoted) = match number {
            5 | 6 => (12_000, 2_000, true),
            7 => (6_000, 3_000, true),
            8 | 10 => (4_000, 6_000, true),
            _ => (base.health_every, base.mana_every, false),
        };
        Self {
            health_every,
            mana_every,
            promoted,
            ..base
        }
    }

    #[must_use]
    pub fn max_health(self, level: u32) -> u32 {
        grow(150, Self::NONE.health, self.health, level)
    }

    #[must_use]
    pub fn max_mana(self, level: u32) -> u32 {
        grow(55, Self::NONE.mana, self.mana, level)
    }

    /// In ounces.
    #[must_use]
    pub fn capacity(self, level: u32) -> u32 {
        grow(400, Self::NONE.capacity, self.capacity, level)
    }

    /// Health, mana and ounces each level gives after the first ones.
    #[must_use]
    pub fn gains(self) -> [u32; 3] {
        [self.health, self.mana, self.capacity]
    }

    /// Milliseconds for one point of health, and for two of mana, once fed.
    #[must_use]
    pub fn recovery(self) -> [u32; 2] {
        [self.health_every, self.mana_every]
    }

    #[must_use]
    pub fn max_soul(self) -> u8 {
        if self.promoted { 200 } else { 100 }
    }

    /// Milliseconds for each point of soul after a fight.
    pub(crate) fn soul_every(self) -> u32 {
        if self.promoted { 15_000 } else { 120_000 }
    }

    /// Tries that take a skill from the level before to `level`.
    #[must_use]
    pub fn tries_for(self, skill: usize, level: u16) -> u64 {
        let (Some(first), Some(harder)) = (FIRST_TRIES.get(skill), self.skills.get(skill)) else {
            return u64::MAX;
        };
        if level <= FIRST_SKILL_LEVEL {
            return 0;
        }
        whole(first * harder.powi(i32::from(level - FIRST_SKILL_LEVEL - 1)))
    }

    /// Mana that takes the magic level from the one before to `level`.
    #[must_use]
    pub fn mana_for(self, level: u16) -> u64 {
        match level {
            0 => 0,
            level => whole(FIRST_MAGIC_MANA * self.magic.powi(i32::from(level) - 1)),
        }
    }
}

/// Out of reach for anyone when it does not fit.
fn whole(value: f64) -> u64 {
    // The conversion stops at the limits of the type.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let value = value as u64;
    value
}

fn grow(start: u32, first: u32, later: u32, level: u32) -> u32 {
    let gained = level.saturating_sub(1);
    let early = gained.min(Vocation::FIRST_LEVELS - 1);
    start
        .saturating_add(early * first)
        .saturating_add((gained - early).saturating_mul(later))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_characters_grown_in_the_game() {
        for (vocation, level, health, mana, capacity) in [
            (0, 2, 155, 60, 410),
            (0, 253, 1410, 1315, 2920),
            (1, 8, 185, 90, 470),
            (3, 194, 2045, 2880, 4190),
            (6, 282, 1555, 8310, 3210),
            (8, 1817, 27320, 9135, 45695),
        ] {
            let it = Vocation::get(vocation);
            let grown = (it.max_health(level), it.max_mana(level), it.capacity(level));
            assert_eq!(grown, (health, mana, capacity), "{vocation} at {level}");
        }
        assert_eq!(Vocation::get(4).max_health(u32::MAX), u32::MAX);
    }

    #[test]
    fn each_level_of_a_skill_is_harder() {
        let knight = Vocation::get(4);
        assert_eq!(knight.tries_for(2, 10), 0);
        assert_eq!(knight.tries_for(2, 11), 50);
        assert_eq!(knight.tries_for(2, 13), 60);
        assert_eq!((knight.mana_for(1), knight.mana_for(2)), (1600, 4800));
        assert_eq!(knight.tries_for(2, u16::MAX), u64::MAX);
        assert_eq!(knight.tries_for(9, 11), u64::MAX);
    }
}
