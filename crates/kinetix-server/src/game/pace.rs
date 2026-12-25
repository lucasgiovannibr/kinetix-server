// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How long the turns of the game take. Everybody waits for the longest one.

use std::time::{Duration, Instant};

use serde::Serialize;
use tracing::{debug, warn};

/// How often what was measured is told.
const TELL_EVERY: Duration = Duration::from_secs(10);
/// Players feel a turn from about here on.
const SLOW: Duration = Duration::from_millis(200);

/// What a turn is made of, in order.
#[derive(Clone, Copy, Debug)]
pub enum Part {
    /// What came from clients and the database.
    Answers,
    /// What the world does by itself, such as monsters.
    World,
    /// What scripts and clients are told of that.
    Telling,
    /// What scripts asked to do later.
    Timers,
    Saving,
    Sending,
}

/// How the turns of about ten seconds went.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Beat {
    pub players: usize,
    pub turns: usize,
    pub busy_percent: u32,
    /// Microseconds that half of the turns do not pass.
    pub p50_us: u32,
    pub p99_us: u32,
    pub max_us: u32,
    /// Milliseconds of each [`Part`], in order.
    pub parts_ms: [u128; 6],
    pub scripts_mb: usize,
}

#[derive(Debug)]
pub struct Pace {
    since: Instant,
    /// When the part that goes on began.
    part_since: Instant,
    /// What each part took since then.
    parts: [Duration; 6],
    /// Microseconds of each turn since then.
    turns: Vec<u32>,
}

impl Pace {
    pub fn new() -> Self {
        Self {
            since: Instant::now(),
            part_since: Instant::now(),
            parts: Default::default(),
            turns: Vec::new(),
        }
    }

    /// A turn begins.
    pub fn wake(&mut self, at: Instant) {
        self.part_since = at;
    }

    /// What was done since the last part belongs to this one.
    pub fn end(&mut self, part: Part) {
        let now = Instant::now();
        if let Some(sum) = self.parts.get_mut(part as usize) {
            *sum += now - self.part_since;
        }
        self.part_since = now;
    }

    /// Notes a turn that began at `start` and ends now. `scripts` tells the
    /// memory they use. Now and then gives how it went since the last time.
    pub fn note(
        &mut self,
        start: Instant,
        players: usize,
        scripts: impl FnOnce() -> usize,
    ) -> Option<Beat> {
        let now = Instant::now();
        let took = now - start;
        if took >= SLOW {
            warn!("the game stood still for {took:.0?}, with {players} players");
        }
        self.turns
            .push(u32::try_from(took.as_micros()).unwrap_or(u32::MAX));
        let time = now - self.since;
        if time < TELL_EVERY {
            return None;
        }
        self.turns.sort_unstable();
        let busy: u64 = self.turns.iter().copied().map(u64::from).sum();
        let busy = u128::from(busy) * 100 / time.as_micros().max(1);
        let beat = Beat {
            players,
            turns: self.turns.len(),
            busy_percent: u32::try_from(busy).unwrap_or(u32::MAX),
            p50_us: at(&self.turns, 50),
            p99_us: at(&self.turns, 99),
            max_us: at(&self.turns, 100),
            parts_ms: self.parts.map(|part| part.as_millis()),
            scripts_mb: scripts() / (1024 * 1024),
        };
        debug!(
            players,
            turns = beat.turns,
            busy_percent = beat.busy_percent,
            p50_us = beat.p50_us,
            p99_us = beat.p99_us,
            max_us = beat.max_us,
            parts_ms = ?beat.parts_ms,
            scripts_mb = beat.scripts_mb,
            "pace"
        );
        self.turns.clear();
        self.parts = Default::default();
        self.since = now;
        Some(beat)
    }
}

/// The value this many percent of the others do not pass.
fn at(sorted: &[u32], percent: usize) -> u32 {
    let last = sorted.len().saturating_sub(1);
    let index = last * percent / 100;
    sorted.get(index).copied().unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_what_most_turns_do_not_pass() {
        let turns: Vec<u32> = (0..=100).collect();
        assert_eq!(
            [at(&turns, 50), at(&turns, 99), at(&turns, 100)],
            [50, 99, 100]
        );
        assert_eq!(at(&[], 99), 0);
        assert_eq!(at(&[7], 50), 7);
    }
}
