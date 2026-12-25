// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Gems: what their mods do, which ones each vocation gets and what it costs
//! to make them better.
//!
//! Values from the official planner of 15.40, for the first grade.

use kinetix_core::Element;

use super::{
    board::Domain,
    powers::{Boost, Path},
};
use crate::{bosstiary::BossRank, chance::Chance};

/// How good a gem is: it has one, two or three mods.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Quality {
    Lesser = 0,
    Regular = 1,
    Greater = 2,
}

impl Quality {
    pub const ALL: [Self; 3] = [Self::Lesser, Self::Regular, Self::Greater];

    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// How many mods a gem has.
    #[must_use]
    pub fn mods(self) -> usize {
        self as usize + 1
    }

    pub(super) fn price(self) -> u64 {
        match self {
            Self::Lesser => 125_000,
            Self::Regular => 1_000_000,
            Self::Greater => 6_000_000,
        }
    }
}

/// A gem after its mods were revealed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Gem {
    /// Its own for as long as it exists, so that a late request never
    /// reaches another gem.
    pub number: u16,
    pub quality: Quality,
    /// Two basic mods and a supreme one, as many as the quality has.
    pub mods: [u8; 3],
    pub locked: bool,
    /// The vessel it is in.
    pub vessel: Option<u8>,
}

impl Gem {
    pub(super) fn set_mod(&mut self, place: usize, number: Mod) {
        if let Some(there) = self.mods.get_mut(place) {
            *there = number;
        }
    }

    /// Each mod and whether it is a supreme one.
    pub(super) fn mods(&self) -> impl Iterator<Item = (Mod, bool)> + '_ {
        let mods = self.mods.iter().take(self.quality.mods());
        (0..).zip(mods).map(|(place, &number)| (number, place == 2))
    }
}

pub(super) type Mod = u8;

/// Which quality goes into each vessel.
pub const VESSELS: [Quality; 8] = {
    use Quality::{Greater, Lesser, Regular};
    [
        Lesser, Regular, Greater, Lesser, Greater, Regular, Greater, Greater,
    ]
};
/// Most revealed gems someone can have.
pub const MOST_GEMS: usize = 600;
pub const LAST_GRADE: u8 = 3;

pub const BASIC_MODS: usize = 49;
pub const SUPREME_MODS: usize = 114;

/// Unrevealed gems of each vocation, from lesser to greater.
pub(super) fn unrevealed(path: Path) -> [u16; 3] {
    match path {
        Path::Knight => [44_602, 44_603, 44_604],
        Path::Paladin => [44_605, 44_606, 44_607],
        Path::Sorcerer => [44_608, 44_609, 44_610],
        Path::Druid => [44_611, 44_612, 44_613],
        Path::Monk => [49_371, 49_372, 49_373],
    }
}

/// Unrevealed gems a boss leaves for one player.
///
/// ASSUMED(15.40): only archfoes do, with the odds of Canary.
pub(crate) fn of_a_boss(rank: BossRank, chance: &mut Chance) -> Vec<u16> {
    // Which quality, how many at most and how often, in a hundred.
    const ODDS: [(usize, u32, u32); 2] = [(1, 2, 9), (2, 1, 3)];
    let mut found = Vec::new();
    if rank != BossRank::Archfoe {
        return found;
    }
    for (quality, most, percent) in ODDS {
        for _ in 0..most {
            if !chance.percent(percent) {
                break;
            }
            let path = chance.pick(&Path::ALL).copied();
            found.extend(path.and_then(|path| unrevealed(path).get(quality).copied()));
        }
    }
    found
}

pub(super) const LESSER_FRAGMENT: u16 = 46_625;
pub(super) const GREATER_FRAGMENT: u16 = 46_626;

/// What another mod in each place of a gem costs: gold, fragment and how many.
pub(super) const RESHAPES: [(u64, u16, u16); 3] = [
    (125_000, LESSER_FRAGMENT, 1),
    (1_000_000, LESSER_FRAGMENT, 2),
    (5_000_000, GREATER_FRAGMENT, 3),
];

/// What the next grade of a mod costs.
pub(super) fn grade_price(supreme: bool, grade: u8) -> Option<(u64, u16, u16)> {
    const BASIC: [(u64, u16); 3] = [(2_000_000, 5), (5_000_000, 15), (30_000_000, 30)];
    const SUPREME: [(u64, u16); 3] = [(5_000_000, 5), (12_500_000, 15), (75_000_000, 30)];
    let (prices, fragment) = match supreme {
        false => (BASIC, LESSER_FRAGMENT),
        true => (SUPREME, GREATER_FRAGMENT),
    };
    let &(gold, count) = prices.get(usize::from(grade))?;
    Some((gold, fragment, count))
}

/// Mods the first place of a gem can get.
pub(super) const FIRST_MODS: [Mod; 20] = [
    3, 5, 6, 4, 30, 31, 37, 48, 38, 41, 39, 40, 33, 34, 35, 36, 44, 45, 46, 47,
];
/// Those of the second place, which never repeats the first.
pub(super) const SECOND_MODS: [Mod; 30] = [
    0, 1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23, 24, 25, 26,
    27, 28, 29, 30,
];

/// Whether the basic mod exists; the client has names for some that do not.
pub(super) fn is_basic(number: Mod) -> bool {
    usize::from(number) < BASIC_MODS && !matches!(number, 32 | 42 | 43)
}

/// Every basic mod there is.
pub fn basic_mods() -> impl Iterator<Item = Mod> {
    (0..=48).filter(|&number| is_basic(number))
}

/// Supreme mods of a vocation.
pub fn supreme_mods(path: Path) -> impl Iterator<Item = Mod> {
    let (own, more, heals) = match path {
        Path::Knight => (6..=23, 94..=97, false),
        Path::Paladin => (24..=41, 98..=101, false),
        Path::Sorcerer => (42..=58, 102..=105, true),
        Path::Druid => (59..=75, 106..=109, true),
        Path::Monk => (76..=93, 110..=113, false),
    };
    /// Makes Ultimate Healing better.
    const HEALING: Mod = 4;
    (0..=5)
        .filter(move |&number| heals || number != HEALING)
        .chain(own)
        .chain(more)
}

/// What a mod does, in hundredths of a percent where it is a share.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Effect {
    Resistance(Element, i16),
    /// All that the vocation gets from a mod, or half of it.
    Health(bool),
    Mana(bool),
    Capacity(bool),
    Mitigation(u32),
    Dodge(u16),
    CriticalDamage(u16),
    LifeLeech(u16),
    ManaLeech(u16),
    Mastery(Domain, u16),
    Spell(u16, Boost),
    /// Shortens the wait of a spell by milliseconds. It does not grow with
    /// the grade, which gives momentum instead.
    Cooldown(u16, u32),
    /// More targets and reach for a spell, up to the grade.
    Chain(u16),
}

/// What a share is worth at a grade.
pub(super) fn graded(value: u32, grade: u8) -> u32 {
    let percent = match grade {
        0 => 100,
        1 => 110,
        2 => 120,
        _ => 150,
    };
    value * percent / 100
}

pub(super) fn basic_effects(number: Mod) -> [Option<Effect>; 2] {
    use Effect::{Capacity, Health, Mana, Mitigation, Resistance};
    use Element::{Death, Earth, Energy, Fire, Holy, Ice, LifeDrain, ManaDrain, Physical};
    let resists = |element, share| Some(Resistance(element, share));
    let pair = |one, other| [resists(one, 100), resists(other, 100)];
    let trade = |one, other| [resists(one, 300), resists(other, -200)];
    match number {
        0 => [resists(Physical, 100), None],
        1 => [resists(Holy, 100), None],
        2 => [resists(Death, 100), None],
        3 => [resists(Fire, 200), None],
        4 => [resists(Earth, 200), None],
        5 => [resists(Ice, 200), None],
        6 => [resists(Energy, 200), None],
        7 => [resists(Holy, 150), resists(Death, -100)],
        8 => [resists(Death, 150), resists(Holy, -100)],
        9 => pair(Fire, Earth),
        10 => pair(Fire, Ice),
        11 => pair(Fire, Energy),
        12 => pair(Earth, Ice),
        13 => pair(Earth, Energy),
        14 => pair(Ice, Energy),
        15 => trade(Fire, Earth),
        16 => trade(Fire, Ice),
        17 => trade(Fire, Energy),
        18 => trade(Earth, Fire),
        19 => trade(Earth, Ice),
        20 => trade(Earth, Energy),
        21 => trade(Ice, Earth),
        22 => trade(Ice, Fire),
        23 => trade(Ice, Energy),
        24 => trade(Energy, Earth),
        25 => trade(Energy, Ice),
        26 => trade(Energy, Fire),
        27 => [resists(ManaDrain, 300), None],
        28 => [resists(LifeDrain, 300), None],
        29 => [resists(ManaDrain, 150), resists(LifeDrain, 150)],
        30 => [Some(Mitigation(2_000)), None],
        31 => [Some(Health(true)), None],
        33 => [Some(Mana(false)), resists(Fire, 100)],
        34 => [Some(Mana(false)), resists(Energy, 100)],
        35 => [Some(Mana(false)), resists(Earth, 100)],
        36 => [Some(Mana(false)), resists(Ice, 100)],
        37 => [Some(Mana(true)), None],
        38 => [Some(Health(false)), resists(Fire, 100)],
        39 => [Some(Health(false)), resists(Energy, 100)],
        40 => [Some(Health(false)), resists(Earth, 100)],
        41 => [Some(Health(false)), resists(Ice, 100)],
        44 => [Some(Capacity(false)), resists(Fire, 100)],
        45 => [Some(Capacity(false)), resists(Energy, 100)],
        46 => [Some(Capacity(false)), resists(Earth, 100)],
        47 => [Some(Capacity(false)), resists(Ice, 100)],
        48 => [Some(Capacity(true)), None],
        _ => [None, None],
    }
}

pub(super) fn supreme_effect(number: Mod) -> Option<Effect> {
    use Effect::{Chain, Cooldown, CriticalDamage, Dodge, LifeLeech, ManaLeech, Mastery};
    let damage = |spell, percent: u32| {
        Effect::Spell(
            spell,
            Boost {
                damage: percent * 100,
                ..Boost::default()
            },
        )
    };
    let critical = |spell, percent: u32| {
        Effect::Spell(
            spell,
            Boost {
                critical_damage: percent * 100,
                ..Boost::default()
            },
        )
    };
    let heal = |spell, percent: u32| {
        Effect::Spell(
            spell,
            Boost {
                heal: percent * 100,
                ..Boost::default()
            },
        )
    };
    let seconds = |spell, seconds: u32| Cooldown(spell, seconds * 1000);
    const MASTERY: u16 = 150;
    Some(match number {
        0 => Dodge(28),
        1 => CriticalDamage(200),
        2 => LifeLeech(200),
        3 => ManaLeech(80),
        4 => heal(3, 5),
        5 => Mastery(Domain::Green, MASTERY),
        21 | 39 | 56 | 73 | 91 => Mastery(Domain::Purple, MASTERY),
        22 | 40 | 57 | 74 | 92 => Mastery(Domain::Red, MASTERY),
        23 | 41 | 58 | 75 | 93 => Mastery(Domain::Blue, MASTERY),
        // Knights.
        6 => seconds(264, 900),
        7 => seconds(261, 2),
        8 => damage(261, 6),
        9 => critical(261, 12),
        10 => damage(105, 5),
        11 => critical(105, 10),
        12 => damage(80, 5),
        13 => critical(80, 12),
        14 => damage(59, 7),
        15 => critical(59, 14),
        16 => damage(106, 8),
        17 => critical(106, 16),
        18 => damage(62, 12),
        19 => critical(62, 24),
        20 => heal(239, 10),
        94 => damage(316, 10),
        95 => critical(316, 15),
        96 => heal(158, 20),
        97 => Chain(237),
        // Paladins.
        24 => seconds(265, 900),
        25 => Chain(238),
        26 => damage(258, 6),
        27 => critical(258, 12),
        28 => damage(124, 5),
        29 => critical(124, 10),
        30 => damage(122, 8),
        31 => critical(122, 16),
        32 => damage(111, 10),
        33 => critical(111, 20),
        34 => damage(57, 8),
        35 => critical(57, 12),
        36 => seconds(268, 6),
        37 => seconds(258, 2),
        38 => heal(36, 6),
        98 => damage(302, 8),
        99 => critical(302, 15),
        100 => damage(303, 5),
        101 => critical(303, 10),
        // Sorcerers.
        42 => seconds(266, 900),
        43 => seconds(13, 1),
        44 => damage(260, 6),
        45 => critical(260, 12),
        46 => damage(24, 6),
        47 => critical(24, 12),
        48 => damage(13, 5),
        49 => critical(13, 12),
        50 => damage(240, 5),
        51 => critical(240, 10),
        52 => damage(119, 8),
        53 => critical(119, 12),
        54 => damage(23, 6),
        55 => critical(23, 12),
        102 => damage(310, 5),
        103 => critical(310, 10),
        104 => damage(149, 10),
        105 => Chain(149),
        // Druids.
        59 => seconds(267, 900),
        60 => seconds(242, 10),
        61 => damage(263, 7),
        62 => critical(263, 14),
        63 => damage(262, 7),
        64 => critical(262, 14),
        65 => damage(118, 8),
        66 => critical(118, 12),
        67 => damage(120, 5),
        68 => critical(120, 12),
        69 => damage(43, 8),
        70 => critical(43, 15),
        71 => heal(84, 5),
        72 => heal(82, 5),
        106 => damage(317, 6),
        // ASSUMED(15.40): the client text of this one was not seen; the
        // twin mod of Forked Thorns gives as much.
        107 => critical(317, 12),
        108 => damage(318, 6),
        109 => critical(318, 12),
        // Monks.
        76 => seconds(283, 900),
        77 => heal(273, 6),
        78 => damage(295, 5),
        79 => critical(295, 10),
        80 => damage(286, 10),
        81 => critical(286, 20),
        82 => damage(287, 7),
        83 => critical(287, 14),
        84 => damage(289, 5),
        85 => critical(289, 10),
        86 => damage(294, 5),
        87 => critical(294, 10),
        88 => seconds(281, 150),
        89 => seconds(279, 30),
        90 => heal(296, 5),
        110 => damage(288, 5),
        111 => critical(288, 12),
        112 => damage(301, 5),
        113 => critical(301, 12),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_mod_does_something() {
        assert_eq!(basic_mods().count(), 46);
        for number in basic_mods() {
            assert!(basic_effects(number)[0].is_some(), "{number}");
        }
        for path in Path::ALL {
            let own: Vec<_> = supreme_mods(path).collect();
            assert_eq!(own.len(), 27, "{path:?}");
            assert!(own.iter().all(|&number| supreme_effect(number).is_some()));
        }
        let mut all: Vec<_> = Path::ALL.into_iter().flat_map(supreme_mods).collect();
        all.sort_unstable();
        all.dedup();
        assert_eq!(all.len(), SUPREME_MODS);
        let offered = FIRST_MODS.into_iter().chain(SECOND_MODS);
        assert!(offered.into_iter().all(is_basic));
    }

    #[test]
    fn archfoes_leave_gems_now_and_then() {
        let mut chance = Chance::seeded(7);
        let mut left = |rank| -> Vec<u16> {
            let fights = 0..2_000;
            fights.flat_map(|_| of_a_boss(rank, &mut chance)).collect()
        };
        assert!(left(BossRank::Bane).is_empty());
        assert!(left(BossRank::Nemesis).is_empty());
        let found = left(BossRank::Archfoe);
        // Never a lesser one, and three regular for each greater.
        let count = |quality: usize| {
            let kinds = Path::ALL.map(|path| unrevealed(path)[quality]);
            found.iter().filter(|gem| kinds.contains(gem)).count()
        };
        assert_eq!(count(0), 0);
        assert!((140..260).contains(&count(1)), "{}", count(1));
        assert!((30..100).contains(&count(2)), "{}", count(2));
    }

    #[test]
    fn grades_make_mods_better() {
        assert_eq!(
            [0, 1, 2, 3].map(|grade| graded(150, grade)),
            [150, 165, 180, 225]
        );
        assert_eq!(grade_price(false, 0), Some((2_000_000, LESSER_FRAGMENT, 5)));
        assert_eq!(
            grade_price(true, 2),
            Some((75_000_000, GREATER_FRAGMENT, 30))
        );
        assert_eq!(grade_price(true, LAST_GRADE), None);
    }
}
