// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids: monsters that come to a place from time to time, with a warning.
//! There is never more than one at a time.

use kinetix_core::Position;
use kinetix_data::raids::{Band, Happening, Raid};

use crate::{GameEvent, MessageKind, World, agenda::Due};

const MINUTE: u64 = 60 * 1000;
/// From when a raid is chosen until it starts, so that players can be told.
const NOTICE: u64 = 60 * MINUTE;
/// The sound of a warning.
const DRUMS: u16 = 2776;
/// Places tried for each monster of an area.
const TRIES: u32 = 10;

#[derive(Debug, Default)]
pub(crate) struct Raids {
    all: Vec<Known>,
    running: Option<Running>,
    /// When the last one ended or was chosen.
    last: u64,
}

#[derive(Debug)]
struct Known {
    raid: Raid,
    /// When it starts, if it was chosen.
    starts_at: Option<u64>,
    /// It came already and does not come again.
    is_over: bool,
}

#[derive(Clone, Copy, Debug)]
struct Running {
    raid: usize,
    step: usize,
    started_at: u64,
}

/// Why a raid does not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaidRefusal {
    Unknown,
    AnotherIsRunning,
}

/// What is known of a raid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaidNews<'a> {
    pub raid: &'a Raid,
    pub is_running: bool,
    /// Milliseconds until it starts, if it was chosen.
    pub starts_in: Option<u64>,
}

impl World {
    /// Brings raids from now on. They come by themselves, by chance.
    pub fn load_raids(&mut self, raids: Vec<Raid>) {
        let was_empty = self.raids.all.is_empty();
        self.raids.all = raids
            .into_iter()
            .map(|raid| Known {
                raid,
                starts_at: None,
                is_over: false,
            })
            .collect();
        self.raids.last = self.now;
        if was_empty && !self.raids.all.is_empty() {
            self.schedule(self.now + MINUTE, Due::Raid);
        }
    }

    pub fn raids(&self) -> impl Iterator<Item = RaidNews<'_>> {
        let running = self.raids.running.map(|running| running.raid);
        let all = self.raids.all.iter().enumerate();
        all.map(move |(index, known)| RaidNews {
            raid: &known.raid,
            is_running: running == Some(index),
            starts_in: known.starts_at.map(|when| when.saturating_sub(self.now)),
        })
    }

    /// Starts a raid now.
    ///
    /// # Errors
    /// Fails if it does not exist or while there is another one.
    pub fn start_raid(&mut self, name: &str) -> Result<(), RaidRefusal> {
        let mut all = self.raids.all.iter();
        let raid = all.position(|known| known.raid.name.eq_ignore_ascii_case(name));
        let raid = raid.ok_or(RaidRefusal::Unknown)?;
        if self.raids.running.is_some() {
            return Err(RaidRefusal::AnotherIsRunning);
        }
        self.launch(raid);
        Ok(())
    }

    fn launch(&mut self, raid: usize) {
        if let Some(known) = self.raids.all.get_mut(raid) {
            known.starts_at = None;
        }
        self.raids.running = Some(Running {
            raid,
            step: 0,
            started_at: self.now,
        });
        self.await_step();
    }

    /// Waits for the next step of the raid, or ends it.
    fn await_step(&mut self) {
        let Some(running) = self.raids.running else {
            return;
        };
        let known = self.raids.all.get(running.raid);
        let step = known.and_then(|known| known.raid.steps.get(running.step));
        if let Some(step) = step {
            let when = running.started_at + u64::from(step.after);
            self.schedule(when.max(self.now), Due::RaidStep);
        } else {
            self.raids.running = None;
            self.raids.last = self.now;
        }
    }

    pub(crate) fn raid_step(&mut self) {
        let Some(running) = &mut self.raids.running else {
            return;
        };
        let known = self.raids.all.get(running.raid);
        let step = known.and_then(|known| known.raid.steps.get(running.step));
        let step = step.map(|step| step.what.clone());
        running.step += 1;
        match step {
            Some(Happening::Warning { text, urgent }) => self.warn_everyone(&text, urgent),
            Some(Happening::Arrival { area, monsters }) => {
                for band in &monsters {
                    self.bring(area, band);
                }
            }
            None => {}
        }
        self.await_step();
    }

    fn warn_everyone(&mut self, text: &str, urgent: bool) {
        let kind = match urgent {
            true => MessageKind::Highlight,
            false => MessageKind::Event,
        };
        let players = self.players();
        let players: Vec<_> = players.map(|(id, it)| (id, it.position())).collect();
        for (id, position) in players {
            self.tell(id, kind, text);
            self.emit(GameEvent::Sound {
                position,
                sound: DRUMS,
                only: Some(id),
            });
        }
    }

    fn bring(&mut self, (from, to): (Position, Position), band: &Band) {
        let amount = self.chance.between(band.least, band.most);
        for _ in 0..amount {
            if from == to {
                if !self.is_safe_zone(from) {
                    self.create_monster(&band.name, from, None, false);
                }
                continue;
            }
            for _ in 0..TRIES {
                let Some(place) = self.any_place(from, to) else {
                    continue;
                };
                if self.takes_monsters(place) && self.creatures_at(place).next().is_none() {
                    self.create_monster(&band.name, place, None, false);
                    break;
                }
            }
        }
    }

    /// Whether a monster may appear there. Protection zones, which houses are
    /// too, are closed to monsters.
    pub(crate) fn takes_monsters(&self, place: Position) -> bool {
        self.is_stand(place) && !self.is_safe_zone(place)
    }

    fn any_place(&mut self, from: Position, to: Position) -> Option<Position> {
        let mut between = |one: u16, other: u16| self.chance.between(one.into(), other.into());
        let (x, y) = (between(from.x, to.x), between(from.y, to.y));
        let z = between(from.z.into(), to.z.into());
        Some(Position::new(
            u16::try_from(x).ok()?,
            u16::try_from(y).ok()?,
            u8::try_from(z).ok()?,
        ))
    }

    /// Once a minute: starts a raid whose time has come, or chooses another.
    pub(crate) fn raid_clock(&mut self) {
        self.schedule(self.now + MINUTE, Due::Raid);
        if self.raids.running.is_some() {
            return;
        }
        let now = self.now;
        let mut all = self.raids.all.iter();
        let due = all.position(|known| known.starts_at.is_some_and(|when| when <= now));
        if let Some(raid) = due {
            return self.launch(raid);
        }
        let since = now.saturating_sub(self.raids.last);
        let chance = &mut self.chance;
        let chosen = self.raids.all.iter_mut().find(|known| {
            let may = known.starts_at.is_none() && !known.is_over;
            may && since >= u64::from(known.raid.rest) * MINUTE
                && chance.one_in(1, known.raid.every)
        });
        if let Some(known) = chosen {
            known.starts_at = Some(now + NOTICE);
            known.is_over = !known.raid.repeats;
            self.raids.last = now;
        }
    }
}
