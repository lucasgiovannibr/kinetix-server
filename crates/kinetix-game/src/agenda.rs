// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the world has to do by itself, and when.

use std::cmp::Reverse;

use crate::{CreatureId, World, chance::Chance};

/// Something due at a certain time. If what it is about is gone by then,
/// nothing happens.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Due {
    /// The next step of a walk.
    Step(CreatureId),
    /// The clock of a creature that is awake, once a second.
    Beat(CreatureId),
    /// A creature looks for a way to who it follows.
    Chase(CreatureId),
    /// The next attack of a player.
    Swing(CreatureId),
    /// A monster comes back, after this many warnings.
    Birth { spawn: u32, warnings: u8 },
    /// An item on the ground turns into another.
    Fade { item: u64, x: u16, y: u16, z: u8 },
    /// The clock of the world.
    Daylight,
    /// Time to see which offers of the market ended.
    Market,
    /// Time to see whether monsters touched by the forge are missing.
    Influence,
    /// Time to see where echoes are missing.
    Echoes,
    /// The monsters of an echo have been there for long enough.
    EchoRaid,
    /// What wardens do to who is near them.
    EchoAura,
    /// Time to see whether raids come.
    Raid,
    /// An item in a container changes.
    FadeInside {
        item: u64,
        inside: crate::ContainerId,
    },
    /// The next thing that happens in a raid.
    RaidStep,
    /// The monsters of a raid have been there for long enough.
    RaidEnd,
}

impl World {
    /// Tells the world the time: milliseconds on any clock that never goes
    /// back.
    pub fn set_time(&mut self, now: u64) {
        self.now = self.now.max(now);
    }

    /// Makes luck repeat itself, as tests need.
    pub fn choose_luck(&mut self, seed: u64) {
        self.chance = Chance::seeded(seed);
    }

    /// Tells what the unix time is, in seconds, when the other clock is zero.
    pub fn set_epoch(&mut self, seconds: u64) {
        self.epoch = seconds;
    }

    #[must_use]
    pub fn now(&self) -> u64 {
        self.now
    }

    /// Unix time in seconds.
    #[must_use]
    pub fn unix_time(&self) -> u64 {
        self.epoch + self.now / 1000
    }

    pub(crate) fn schedule(&mut self, when: u64, what: Due) {
        self.agenda.push(Reverse((when, what)));
    }

    /// When the world has something to do next.
    #[must_use]
    pub fn next_due_at(&self) -> Option<u64> {
        self.agenda.peek().map(|&Reverse((when, _))| when)
    }

    /// Does the soonest thing, if one is due by `now`.
    ///
    /// One at a time, so that whoever describes the event still finds the
    /// world as it was right after it.
    pub fn take_due(&mut self, now: u64) -> bool {
        self.set_time(now);
        let Some(&Reverse((when, what))) = self.agenda.peek() else {
            return false;
        };
        if when > now {
            return false;
        }
        self.agenda.pop();
        match what {
            Due::Step(id) => self.take_step(id, when, now),
            Due::Beat(id) => self.beat(id),
            Due::Chase(id) => self.chase(id),
            Due::Swing(id) => self.swing(id),
            Due::Birth { spawn, warnings } => self.birth(spawn, warnings),
            Due::Daylight => self.days_pass(),
            Due::Market => self.market_clock(),
            Due::Influence => self.renew_influence(),
            Due::Echoes => self.renew_echoes(),
            Due::EchoRaid => self.end_echo_raids(),
            Due::EchoAura => self.glow(),
            Due::Raid => self.raid_clock(),
            Due::RaidStep => self.raid_step(),
            Due::RaidEnd => self.end_raids(),
            Due::Fade { item, x, y, z } => {
                self.fade(
                    item,
                    crate::Place::Ground(kinetix_core::Position::new(x, y, z)),
                );
            }
            Due::FadeInside { item, inside } => self.fade(item, crate::Place::Inside(inside)),
        }
        true
    }
}
