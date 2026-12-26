// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Day and night. A day of the world lasts an hour, and everything about it
//! comes from the clock: nothing is kept or saved.

use crate::{GameEvent, Trigger, World, agenda::Due};

/// How often the clock of the clients is set right.
const EVERY_MS: u64 = 10_000;
/// Minutes of the world in one of its days, which takes an hour.
const DAY: u64 = 24 * 60;
const SECONDS_A_DAY: u64 = 3600;
/// ASSUMED(15.40): the hours are those of the wiki of the official game, where
/// the night goes from a quarter to the hour to a quarter past it.
const SUNRISE: u64 = 6 * 60;
const SUNSET: u64 = 18 * 60;
/// How long the light takes to change, in minutes of the world.
/// ASSUMED(15.40): this and the levels are those of Canary; the client only
/// draws what it is told.
const DAWN: u64 = 120;
const DARK: u64 = 40;
const BRIGHT: u64 = 250;
const COLOR: u8 = 215;

/// Parts of a day, in the order they come.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Period {
    Sunrise,
    Day,
    Sunset,
    Night,
}

fn period_at(minutes: u64) -> Period {
    match minutes {
        SUNSET.. if minutes >= SUNSET + DAWN => Period::Night,
        SUNSET.. => Period::Sunset,
        SUNRISE.. if minutes >= SUNRISE + DAWN => Period::Day,
        SUNRISE.. => Period::Sunrise,
        _ => Period::Night,
    }
}

fn level_at(minutes: u64) -> u8 {
    let part = |since: u64| (BRIGHT - DARK) * (minutes - since) / DAWN;
    let level = match period_at(minutes) {
        Period::Sunrise => DARK + part(SUNRISE),
        Period::Day => BRIGHT,
        Period::Sunset => BRIGHT - part(SUNSET),
        Period::Night => DARK,
    };
    u8::try_from(level).unwrap_or(u8::MAX)
}

impl World {
    /// Minutes since midnight in the world, below 1440.
    #[must_use]
    pub fn time_of_day(&self) -> u16 {
        let minutes = self.unix_time() % SECONDS_A_DAY * DAY / SECONDS_A_DAY;
        u16::try_from(minutes).unwrap_or(0)
    }

    /// Level and color of the light outside.
    #[must_use]
    pub fn daylight(&self) -> (u8, u8) {
        (level_at(self.time_of_day().into()), COLOR)
    }

    #[must_use]
    pub fn period(&self) -> Period {
        period_at(self.time_of_day().into())
    }

    /// Makes days pass from now on, and tells scripts which part of one it
    /// is, so that what comes out at night is there after a start at night.
    pub fn start_days(&mut self) {
        if self.last_period.is_none() {
            self.days_pass();
        }
    }

    pub(crate) fn days_pass(&mut self) {
        let period = self.period();
        let before = self.last_period.replace(period);
        if before != Some(period) {
            // Scripts act when the sun rises and sets.
            let missed = match (before, period) {
                (None, Period::Day) => Some(Period::Sunrise),
                (None, Period::Night) => Some(Period::Sunset),
                _ => None,
            };
            for period in missed.into_iter().chain([period]) {
                self.triggers.push_back(Trigger::Period(period));
            }
        }
        self.emit(GameEvent::TimePassed);
        self.schedule(self.now + EVERY_MS, Due::Daylight);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn light_follows_the_sun() {
        let seen = |hour: u64, minute: u64| level_at(hour * 60 + minute);
        assert_eq!(seen(0, 0), 40);
        assert_eq!(seen(6, 0), 40);
        assert_eq!(seen(7, 0), 145);
        assert_eq!(seen(8, 0), 250);
        assert_eq!(seen(18, 0), 250);
        assert_eq!(seen(19, 0), 145);
        assert_eq!(seen(20, 0), 40);
        assert_eq!(seen(23, 59), 40);
        assert_eq!(period_at(18 * 60 - 1), Period::Day);
        assert_eq!(period_at(18 * 60), Period::Sunset);
        assert_eq!(period_at(5 * 60), Period::Night);
    }
}
