// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Luck. Every draw of the world comes from here, so that a test can repeat
//! one by choosing the seed.

/// A source of random numbers that nobody can use to guess secrets.
#[derive(Debug, Default)]
pub(crate) struct Chance(fastrand::Rng);

impl Chance {
    pub fn seeded(seed: u64) -> Self {
        Self(fastrand::Rng::with_seed(seed))
    }

    /// Any number between the two, both included and in any order.
    pub fn between(&mut self, one: u32, other: u32) -> u32 {
        self.0.u32(one.min(other)..=one.max(other))
    }

    /// Like [`between`](Self::between), but the middle comes up more often.
    pub fn around_middle(&mut self, one: u32, other: u32) -> u32 {
        let (low, high) = (one.min(other), one.max(other));
        // Within the range by construction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let above = (self.bell() * f64::from(high - low)).round() as u32;
        low + above.min(high - low)
    }

    /// A number from 0 to 1, spread as a bell around the middle.
    fn bell(&mut self) -> f64 {
        const SPREAD: f64 = 0.25;
        loop {
            let radius = (-2.0 * (1.0 - self.0.f64()).ln()).sqrt();
            let angle = std::f64::consts::TAU * self.0.f64();
            let value = 0.5 + SPREAD * radius * angle.cos();
            if (0.0..=1.0).contains(&value) {
                return value;
            }
        }
    }

    /// True this many times in a hundred.
    pub fn percent(&mut self, percent: u32) -> bool {
        self.one_in(percent, 100)
    }

    /// True `times` in `total`.
    pub fn one_in(&mut self, times: u32, total: u32) -> bool {
        self.0.u32(0..total.max(1)) < times
    }

    pub fn pick<'a, T>(&mut self, options: &'a [T]) -> Option<&'a T> {
        self.0.choice(options)
    }

    pub fn shuffle<T>(&mut self, options: &mut [T]) {
        self.0.shuffle(options);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_in_range_and_prefers_the_middle() {
        let mut chance = Chance::seeded(7);
        let draws: Vec<_> = (0..4000).map(|_| chance.around_middle(20, 10)).collect();
        assert!(draws.iter().all(|draw| (10..=20).contains(draw)));
        let middle = draws
            .iter()
            .filter(|draw| (13..=17).contains(*draw))
            .count();
        assert!((2400..3400).contains(&middle), "{middle}");
        assert_eq!(chance.around_middle(5, 5), 5);
        assert!(!chance.percent(0) && chance.percent(100));
    }
}
