// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The 36 slices of the wheel: what each one gives and how they are reached.
//!
//! Read from the 15.40 client, which draws the same tables.

/// A quarter of the wheel. Numbered as the client does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Domain {
    Green = 0,
    Red = 1,
    Blue = 2,
    Purple = 3,
}

impl Domain {
    pub const ALL: [Self; 4] = [Self::Green, Self::Red, Self::Blue, Self::Purple];
}

/// What each point of a slice gives.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Gain {
    Health,
    Mana,
    HealthAndMana,
    Capacity,
    Mitigation,
}

/// What a slice gives once it is full.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Perk {
    /// One of the two that only this vocation has.
    First,
    Second,
    LifeLeech,
    ManaLeech,
    Skill,
    /// Opens the next vessel for gems.
    Vessel,
    /// Counts as more points of its domain.
    Mastery,
    /// Makes one of the five spells of the vocation better.
    Spell(usize),
}

#[derive(Clone, Copy, Debug)]
pub(super) struct Slice {
    pub most: u16,
    pub domain: Domain,
    pub gain: Gain,
    pub perk: Perk,
    /// Slices that open this one when any of them is full, one bit each.
    /// Empty for the four in the middle, which are always open.
    opened_by: u64,
}

const fn slice(most: u16, domain: Domain, gain: Gain, perk: Perk, opened_by: &[u8]) -> Slice {
    let mut bits = 0;
    let mut rest = opened_by;
    while let [first, others @ ..] = rest {
        bits |= 1 << (*first - 1);
        rest = others;
    }
    Slice {
        most,
        domain,
        gain,
        perk,
        opened_by: bits,
    }
}

pub const SLICES: usize = 36;
/// Points of each slice.
pub type Points = [u16; SLICES];

pub(super) const BOARD: [Slice; SLICES] = {
    use Domain::{Blue, Green, Purple, Red};
    use Gain::{Capacity, Health, HealthAndMana, Mana, Mitigation};
    use Perk::{First, LifeLeech, ManaLeech, Mastery, Second, Skill, Spell, Vessel};
    [
        slice(200, Green, HealthAndMana, First, &[2, 7]),
        slice(150, Green, Mitigation, ManaLeech, &[3, 8, 7, 1]),
        slice(100, Green, Health, LifeLeech, &[8, 9, 4, 2]),
        slice(100, Red, Mana, Skill, &[3, 10, 11, 5]),
        slice(150, Red, Health, Vessel, &[4, 11, 12, 6]),
        slice(200, Red, HealthAndMana, Spell(0), &[12, 5]),
        slice(150, Green, Mitigation, Vessel, &[8, 13, 2, 1]),
        slice(100, Green, Health, Spell(1), &[14, 9, 13, 3, 7, 2]),
        slice(75, Green, Mana, Mastery, &[14, 15, 10, 3, 8]),
        slice(75, Red, Capacity, Vessel, &[9, 16, 17, 4, 11]),
        slice(100, Red, Mana, Spell(2), &[10, 17, 4, 18, 5, 12]),
        slice(150, Red, Health, ManaLeech, &[11, 18, 5, 6]),
        slice(100, Green, Health, Spell(3), &[8, 14, 19, 7]),
        slice(75, Green, Mana, Skill, &[9, 15, 20, 13, 8]),
        slice(50, Green, Capacity, Vessel, &[]),
        slice(50, Red, Mitigation, Spell(4), &[]),
        slice(75, Red, Capacity, Mastery, &[10, 16, 23, 18, 11]),
        slice(100, Red, Mana, LifeLeech, &[17, 11, 24, 12]),
        slice(100, Blue, Mitigation, ManaLeech, &[13, 20, 26, 25]),
        slice(75, Blue, Health, Mastery, &[21, 14, 27, 19, 26]),
        slice(50, Blue, Mana, Spell(0), &[]),
        slice(50, Purple, Health, Vessel, &[]),
        slice(75, Purple, Mitigation, Skill, &[22, 28, 17, 24, 29]),
        slice(100, Purple, Capacity, Spell(3), &[23, 18, 29, 30]),
        slice(150, Blue, Capacity, LifeLeech, &[19, 26, 32, 31]),
        slice(100, Blue, Mitigation, Spell(2), &[27, 20, 19, 25, 32, 33]),
        slice(75, Blue, Health, Vessel, &[21, 28, 20, 26, 33]),
        slice(75, Purple, Mitigation, Mastery, &[22, 23, 27, 29, 34]),
        slice(100, Purple, Capacity, Spell(1), &[23, 28, 24, 34, 30, 35]),
        slice(150, Purple, Mana, Vessel, &[24, 29, 35, 36]),
        slice(200, Blue, HealthAndMana, Spell(4), &[25, 32]),
        slice(150, Blue, Capacity, Vessel, &[26, 25, 33, 31]),
        slice(100, Blue, Mitigation, Skill, &[27, 34, 26, 32]),
        slice(100, Purple, Capacity, ManaLeech, &[28, 33, 29, 35]),
        slice(150, Purple, Mana, LifeLeech, &[29, 34, 30, 36]),
        slice(200, Purple, HealthAndMana, Second, &[30, 35]),
    ]
};

/// The full slices.
pub(super) fn full(points: &Points) -> impl Iterator<Item = &'static Slice> {
    let slices = BOARD.iter().zip(*points);
    slices
        .filter(|(it, points)| *points >= it.most)
        .map(|(it, _)| it)
}

/// Whether these points could have been put there one by one: none has too
/// many, and each used slice is reached from the middle through full ones.
#[must_use]
pub fn is_valid(points: &Points) -> bool {
    let fits = BOARD.iter().zip(points);
    if fits.clone().any(|(slice, &points)| points > slice.most) {
        return false;
    }
    let bits = |chosen: &dyn Fn(&Slice, u16) -> bool| {
        let marks = (0..).zip(fits.clone());
        marks
            .filter(|(_, (slice, points))| chosen(slice, **points))
            .fold(0_u64, |bits, (place, _)| bits | 1 << place)
    };
    let used = bits(&|_, points| points > 0);
    let filled = bits(&|slice, points| points == slice.most);
    let mut open = bits(&|slice, _| slice.opened_by == 0);
    loop {
        let more = open | bits(&|slice, _| slice.opened_by & open & filled != 0);
        if more == open {
            return used & !open == 0;
        }
        open = more;
    }
}

#[must_use]
pub fn total(points: &Points) -> u32 {
    points.iter().copied().map(u32::from).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn with(slices: &[(usize, u16)]) -> Points {
        let mut points = [0; SLICES];
        for &(slice, amount) in slices {
            points[slice - 1] = amount;
        }
        points
    }

    #[test]
    fn the_board_is_whole() {
        for domain in Domain::ALL {
            let own = BOARD.iter().filter(|slice| slice.domain == domain);
            assert_eq!(own.clone().count(), 9);
            assert_eq!(own.map(|slice| u32::from(slice.most)).sum::<u32>(), 1000);
        }
        let count = |perk| BOARD.iter().filter(|slice| slice.perk == perk).count();
        assert_eq!(count(Perk::Vessel), 8);
        assert_eq!(count(Perk::Mastery), 4);
        assert_eq!(count(Perk::Skill), 4);
        assert_eq!(count(Perk::ManaLeech) + count(Perk::LifeLeech), 8);
        assert!((0..5).all(|spell| count(Perk::Spell(spell)) == 2));
        // Neighbours open each other, except for those in the middle.
        for (place, slice) in BOARD.iter().enumerate() {
            for (other, there) in BOARD.iter().enumerate() {
                let opens = slice.opened_by >> other & 1 == 1;
                let back = there.opened_by == 0 || there.opened_by >> place & 1 == 1;
                assert!(!opens || back, "{} and {}", place + 1, other + 1);
            }
        }
    }

    #[test]
    fn slices_open_from_the_middle() {
        assert!(is_valid(&with(&[])));
        assert!(is_valid(&with(&[(15, 30), (16, 50)])));
        assert!(!is_valid(&with(&[(15, 51)])), "too many");
        assert!(!is_valid(&with(&[(9, 1)])), "nothing leads there");
        assert!(!is_valid(&with(&[(15, 49), (9, 1)])), "not full yet");
        assert!(is_valid(&with(&[(15, 50), (9, 1)])));
        // Full slices that only hold each other up.
        assert!(!is_valid(&with(&[(1, 200), (2, 150)])));
        let mut whole = [0; SLICES];
        for (points, slice) in whole.iter_mut().zip(&BOARD) {
            *points = slice.most;
        }
        assert!(is_valid(&whole));
        assert_eq!(total(&whole), 4000);
    }
}
