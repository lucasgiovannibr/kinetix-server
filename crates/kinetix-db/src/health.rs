// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How the storage is doing, for whoever watches the server.

use std::{
    sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering::Relaxed},
    time::Duration,
};

/// Work of one kind that was done.
#[derive(Debug, Default)]
struct Work {
    count: AtomicU64,
    /// Microseconds of the one that took longest since the last look.
    longest: AtomicU64,
}

impl Work {
    fn note(&self, took: Duration) {
        self.count.fetch_add(1, Relaxed);
        let took = u64::try_from(took.as_micros()).unwrap_or(u64::MAX);
        self.longest.fetch_max(took, Relaxed);
    }

    fn look(&self) -> (u64, Duration) {
        let longest = Duration::from_micros(self.longest.swap(0, Relaxed));
        (self.count.load(Relaxed), longest)
    }
}

/// What the storage notes about itself. It is only numbers, so looking at them
/// never makes anyone wait.
#[derive(Debug, Default)]
pub struct Meter {
    waiting: AtomicUsize,
    refused: AtomicUsize,
    out_of_reach: AtomicBool,
    loads: Work,
    saves: Work,
}

/// How the storage is at a moment.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Health {
    /// Requests nobody took yet.
    pub waiting: usize,
    /// Saves the database refused, which are tried again.
    pub refused: usize,
    /// Whether a save waits for a database that does not answer.
    pub out_of_reach: bool,
    /// Characters asked for, since the start, that were answered.
    pub loads: u64,
    /// The longest anyone waited for a character since the last look.
    pub longest_load: Duration,
    /// Times something was written since the start.
    pub saves: u64,
    /// The longest writing took since the last look.
    pub longest_save: Duration,
}

impl Meter {
    /// How it is now. The longest times begin again, so only one should look.
    #[must_use]
    pub fn look(&self) -> Health {
        let (loads, longest_load) = self.loads.look();
        let (saves, longest_save) = self.saves.look();
        Health {
            waiting: self.waiting.load(Relaxed),
            refused: self.refused.load(Relaxed),
            out_of_reach: self.out_of_reach.load(Relaxed),
            loads,
            longest_load,
            saves,
            longest_save,
        }
    }

    pub(crate) fn asked(&self) {
        self.waiting.fetch_add(1, Relaxed);
    }

    pub(crate) fn taken(&self) {
        self.waiting.fetch_sub(1, Relaxed);
    }

    pub(crate) fn refused(&self, saves: usize) {
        self.refused.store(saves, Relaxed);
    }

    pub(crate) fn reached(&self, reached: bool) {
        self.out_of_reach.store(!reached, Relaxed);
    }

    pub(crate) fn loaded(&self, took: Duration) {
        self.loads.note(took);
    }

    pub(crate) fn saved(&self, took: Duration) {
        self.saves.note(took);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_longest_begins_again_and_the_count_goes_on() {
        let meter = Meter::default();
        meter.loaded(Duration::from_millis(5));
        meter.loaded(Duration::from_millis(2));
        meter.asked();
        let health = meter.look();
        assert_eq!((health.loads, health.waiting), (2, 1));
        assert_eq!(health.longest_load, Duration::from_millis(5));
        let health = meter.look();
        assert_eq!((health.loads, health.longest_load), (2, Duration::ZERO));
    }
}
