// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How the server is doing while it runs: watched all the time, told in the
//! log and, if the configuration wants it, shown on a page.

mod page;

use std::{
    collections::VecDeque,
    sync::{Arc, Mutex, PoisonError},
    time::{Duration, Instant},
};

use kinetix_db::Meter;
use memory_stats::memory_stats;
use serde::Serialize;
use tokio::{
    sync::{Semaphore, mpsc, watch},
    time::timeout,
};
use tracing::{info, warn};

use crate::{
    backup::Copies,
    game::{Beat, Command, unix_time},
};

pub use page::serve;

/// The game tells its pace every 10 seconds; after this long something holds it.
const SILENCE: Duration = Duration::from_secs(15);
/// What is kept to look back: about an hour.
const KEPT: usize = 360;
/// How many of those pass between two lines in the log: about ten minutes.
const TOLD_EVERY: usize = 60;
/// Players feel a turn from about here on.
const SLOW_US: u32 = 200_000;
/// From here on little is missing for everybody to wait.
const BUSY_PERCENT: u32 = 80;

/// Where to look.
#[derive(Debug)]
pub struct Sources {
    pub beats: watch::Receiver<Beat>,
    pub storage: Arc<Meter>,
    /// Weak, so that watching does not keep the game going.
    pub commands: mpsc::WeakSender<Command>,
    pub slots: Arc<Semaphore>,
    pub max_connections: usize,
    /// None if the databases are not copied.
    pub copies: Option<Arc<Copies>>,
}

/// What was seen at a moment.
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Sample {
    /// Seconds since 1970.
    pub at: u64,
    #[serde(flatten)]
    pub beat: Beat,
    /// Seconds since the game last told its pace, if it is late.
    pub silent_for: u64,
    pub memory_mb: usize,
    pub connections: usize,
    /// What clients sent and the game did not take yet.
    pub commands_waiting: usize,
    pub storage_waiting: usize,
    pub refused_saves: usize,
    pub database_away: bool,
    pub loads: u64,
    pub longest_load_ms: u128,
    pub saves: u64,
    pub longest_save_ms: u128,
    /// Whether the databases are copied now and then.
    pub copies: bool,
    /// Unix time of the last copy.
    pub copied_at: Option<u64>,
    pub copy_failed: bool,
}

/// What needs someone to look at the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum Problem {
    /// The game does not finish its turn.
    GameStopped,
    /// Nothing is saved while the database does not answer.
    DatabaseAway,
    /// The database refused what some characters have.
    SavesRefused,
    /// A turn took long enough for players to feel it.
    GameSlow,
    /// The game has little time left.
    GameBusy,
    /// The databases could not be copied.
    CopyFailed,
}

impl Sample {
    pub fn problems(&self) -> Vec<Problem> {
        let all = [
            (self.silent_for > 0, Problem::GameStopped),
            (self.database_away, Problem::DatabaseAway),
            (self.refused_saves > 0, Problem::SavesRefused),
            (self.beat.max_us >= SLOW_US, Problem::GameSlow),
            (self.beat.busy_percent >= BUSY_PERCENT, Problem::GameBusy),
            (self.copy_failed, Problem::CopyFailed),
        ];
        let there = all.into_iter().filter(|(is_there, _)| *is_there);
        there.map(|(_, problem)| problem).collect()
    }
}

/// The last hour, from the oldest.
#[derive(Debug)]
pub struct Board {
    world: String,
    started: Instant,
    /// Only who watches and the page use it, never the game.
    samples: Mutex<VecDeque<Sample>>,
}

impl Board {
    pub fn new(world: String) -> Arc<Self> {
        Arc::new(Self {
            world,
            started: Instant::now(),
            samples: Mutex::default(),
        })
    }

    fn add(&self, sample: Sample) {
        let mut samples = self.samples.lock().unwrap_or_else(PoisonError::into_inner);
        if samples.len() == KEPT {
            samples.pop_front();
        }
        samples.push_back(sample);
    }

    fn samples(&self) -> Vec<Sample> {
        let samples = self.samples.lock().unwrap_or_else(PoisonError::into_inner);
        samples.iter().cloned().collect()
    }
}

/// Notes how everything is until the game ends.
pub async fn watch(mut sources: Sources, board: Arc<Board>) {
    let mut heard = tokio::time::Instant::now();
    let mut known = Vec::new();
    let mut count = 0usize;
    loop {
        let silent_for = match timeout(SILENCE, sources.beats.changed()).await {
            Ok(Ok(())) => {
                heard = tokio::time::Instant::now();
                0
            }
            Ok(Err(_)) => return,
            Err(_) => heard.elapsed().as_secs(),
        };
        let sample = look(&mut sources, silent_for);
        let problems = sample.problems();
        if problems != known {
            if problems.is_empty() {
                info!("the server is well again");
            } else {
                warn!(
                    "the server needs attention: {problems:?}, {}",
                    told(&sample)
                );
            }
            known = problems;
        }
        count += 1;
        if count.is_multiple_of(TOLD_EVERY) {
            info!("{}", told(&sample));
        }
        board.add(sample);
    }
}

fn told(sample: &Sample) -> String {
    format!(
        "{} players, the game busy {}% of the time with turns up to {} ms, {} MB",
        sample.beat.players,
        sample.beat.busy_percent,
        sample.beat.max_us / 1000,
        sample.memory_mb
    )
}

fn look(sources: &mut Sources, silent_for: u64) -> Sample {
    let health = sources.storage.look();
    let commands = sources.commands.upgrade();
    let copies = sources.copies.as_deref();
    Sample {
        at: unix_time(),
        beat: sources.beats.borrow_and_update().clone(),
        silent_for,
        memory_mb: memory() / (1024 * 1024),
        connections: sources
            .max_connections
            .saturating_sub(sources.slots.available_permits()),
        commands_waiting: commands.map_or(0, |all| all.max_capacity() - all.capacity()),
        storage_waiting: health.waiting,
        refused_saves: health.refused,
        database_away: health.out_of_reach,
        loads: health.loads,
        longest_load_ms: health.longest_load.as_millis(),
        saves: health.saves,
        longest_save_ms: health.longest_save.as_millis(),
        copies: copies.is_some(),
        copied_at: copies.and_then(Copies::last),
        copy_failed: copies.is_some_and(Copies::failed),
    }
}

/// What the server takes for itself. Windows gives that as the virtual memory;
/// elsewhere that has much that is never used.
fn memory() -> usize {
    memory_stats().map_or(0, |stats| {
        if cfg!(windows) {
            stats.virtual_mem
        } else {
            stats.physical_mem
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_calm_server_has_no_problems() {
        let mut sample = Sample::default();
        assert_eq!(sample.problems(), []);
        sample.beat.max_us = SLOW_US;
        sample.database_away = true;
        assert_eq!(
            sample.problems(),
            [Problem::DatabaseAway, Problem::GameSlow]
        );
    }

    #[test]
    fn only_the_last_hour_is_kept() {
        let board = Board::new("Test".into());
        for at in 0..KEPT as u64 + 5 {
            board.add(Sample {
                at,
                ..Sample::default()
            });
        }
        let samples = board.samples();
        assert_eq!(samples.len(), KEPT);
        assert_eq!(samples.first().map(|sample| sample.at), Some(5));
    }

    #[tokio::test(start_paused = true)]
    async fn a_game_that_stops_is_noticed() {
        let (beat, beats) = watch::channel(Beat::default());
        let (commands, _inbox) = mpsc::channel(4);
        let board = Board::new("Test".into());
        let sources = Sources {
            beats,
            storage: Arc::default(),
            commands: commands.downgrade(),
            slots: Arc::new(Semaphore::new(7)),
            max_connections: 10,
            copies: None,
        };
        let watching = tokio::spawn(watch(sources, Arc::clone(&board)));
        tokio::time::sleep(Duration::from_secs(1)).await;
        beat.send_replace(Beat {
            players: 3,
            ..Beat::default()
        });
        tokio::time::sleep(Duration::from_secs(1)).await;
        let last = board.samples().pop().unwrap();
        assert_eq!((last.beat.players, last.connections), (3, 3));
        assert_eq!(last.problems(), []);
        tokio::time::sleep(SILENCE).await;
        let last = board.samples().pop().unwrap();
        assert_eq!(last.problems(), [Problem::GameStopped]);
        drop(beat);
        watching.await.unwrap();
    }
}
