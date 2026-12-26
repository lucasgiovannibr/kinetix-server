// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids: monsters that come to a place from time to time and leave after a
//! while. When each one comes next is known long before, and kept, so that a
//! restart changes nothing.

use kinetix_core::{Data, Position};
use kinetix_data::raids::{Band, DAY, Happening, Raid, Rhythm};

use crate::{CreatureId, GameEvent, MessageKind, World, agenda::Due, combat::effect};

const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
/// A raid that was to begin while the server closed for a moment still comes,
/// if it is one of those that come many times a day.
const PATIENCE: u64 = 10 * MINUTE;
/// How long a raid still counts as coming after its last step, so that who
/// looks from time to time sees it.
const AFTERGLOW: u64 = MINUTE;
/// The sound of a warning.
const DRUMS: u16 = 2776;
/// Places tried for each monster of an area.
const TRIES: u32 = 100;
/// Draws of a moment, until one leaves enough time before the server save.
const DRAWS: u32 = 100;
/// Where the moment of each raid is kept, followed by its name.
const KEPT: &str = "raid.next.";

#[derive(Debug, Default)]
pub(crate) struct Raids {
    all: Vec<Known>,
    running: Vec<Running>,
    /// Seconds from midnight to the server save, in unix time.
    save_at: u64,
}

#[derive(Debug)]
struct Known {
    raid: Raid,
    /// When it comes next, in unix time. Nothing until the first look at the
    /// clock, or if it only comes when called.
    next: Option<u64>,
}

/// A raid that began. Times are of the clock of the world.
#[derive(Debug)]
struct Running {
    raid: usize,
    step: usize,
    started_at: u64,
    monsters: Vec<CreatureId>,
}

/// Why a raid does not start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RaidRefusal {
    Unknown,
    /// Not all of it has come yet.
    AlreadyComing,
}

/// What is known of a raid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RaidNews<'a> {
    pub raid: &'a Raid,
    /// Whether it is coming now.
    pub is_running: bool,
    /// Seconds until it comes next, if that is known.
    pub starts_in: Option<u64>,
}

impl World {
    /// Brings raids from now on. They come by themselves.
    pub fn load_raids(&mut self, raids: Vec<Raid>) {
        let was_empty = self.raids.all.is_empty();
        let known = raids.into_iter().map(|raid| Known { raid, next: None });
        self.raids.all = known.collect();
        self.raids.running.clear();
        if was_empty && !self.raids.all.is_empty() {
            self.schedule(self.now + MINUTE * 1000, Due::Raid);
        }
    }

    /// Tells when the server save is, in seconds after midnight of unix time.
    pub fn set_server_save(&mut self, seconds: u64) {
        self.raids.save_at = seconds % u64::from(DAY);
    }

    pub fn raids(&self) -> impl Iterator<Item = RaidNews<'_>> {
        let now = self.unix_time();
        let all = self.raids.all.iter().enumerate();
        all.map(move |(index, known)| RaidNews {
            raid: &known.raid,
            is_running: self.raids.running.iter().any(|running| {
                let last = known.raid.steps.last().map_or(0, |step| step.after);
                let until = running.started_at + (u64::from(last) + AFTERGLOW) * 1000;
                running.raid == index && self.now < until
            }),
            starts_in: known.next.map(|when| when.saturating_sub(now)),
        })
    }

    /// Starts a raid now. When it comes by itself does not change.
    ///
    /// # Errors
    /// Fails if it does not exist or did not come to its end yet.
    pub fn start_raid(&mut self, name: &str) -> Result<(), RaidRefusal> {
        let mut all = self.raids.all.iter();
        let raid = all.position(|known| known.raid.name.eq_ignore_ascii_case(name));
        self.launch(raid.ok_or(RaidRefusal::Unknown)?)
    }

    fn launch(&mut self, raid: usize) -> Result<(), RaidRefusal> {
        let known = self.raids.all.get(raid).ok_or(RaidRefusal::Unknown)?;
        let steps = &known.raid.steps;
        let mut others = self.raids.running.iter().filter(|it| it.raid == raid);
        if others.any(|it| it.step < steps.len()) {
            return Err(RaidRefusal::AlreadyComing);
        }
        let now = self.now;
        let ends = now + u64::from(known.raid.lasts) * 1000;
        let steps = steps.iter().map(|step| now + u64::from(step.after) * 1000);
        for when in steps.collect::<Vec<_>>() {
            self.schedule(when, Due::RaidStep);
        }
        self.schedule(ends, Due::RaidEnd);
        self.raids.running.push(Running {
            raid,
            step: 0,
            started_at: now,
            monsters: Vec::new(),
        });
        Ok(())
    }

    /// Does one step whose time has come. Each was scheduled by itself.
    pub(crate) fn raid_step(&mut self) {
        let Raids { all, running, .. } = &mut self.raids;
        let due = running.iter_mut().enumerate().find_map(|(index, it)| {
            let step = all.get(it.raid)?.raid.steps.get(it.step)?;
            (it.started_at + u64::from(step.after) * 1000 <= self.now).then(|| {
                it.step += 1;
                (index, step.what.clone())
            })
        });
        match due {
            Some((_, Happening::Warning(text))) => self.warn_everyone(&text),
            Some((index, Happening::Wave { areas, monsters })) => {
                let last = u32::try_from(areas.len()).unwrap_or(1).saturating_sub(1);
                let chosen = self.chance.between(0, last) as usize;
                let mut came = Vec::new();
                if let Some(&area) = areas.get(chosen) {
                    for band in &monsters {
                        self.bring(area, band, &mut came);
                    }
                }
                if let Some(running) = self.raids.running.get_mut(index) {
                    running.monsters.extend(came);
                }
            }
            None => {}
        }
    }

    /// Takes away what is left of the raids whose time is over.
    pub(crate) fn end_raids(&mut self) {
        let now = self.now;
        let all = &self.raids.all;
        let is_over = |it: &Running| {
            let lasts = all.get(it.raid).map_or(0, |known| known.raid.lasts);
            it.started_at + u64::from(lasts) * 1000 <= now
        };
        let running = std::mem::take(&mut self.raids.running);
        let (over, others): (Vec<_>, Vec<_>) = running.into_iter().partition(is_over);
        self.raids.running = others;
        for id in over.into_iter().flat_map(|it| it.monsters) {
            let helpers: Vec<_> = self.summons(id).collect();
            for id in helpers.into_iter().chain([id]) {
                let Some(creature) = self.creature(id).filter(|it| it.health() > 0) else {
                    continue;
                };
                self.show_effect(creature.position, effect::POFF);
                self.remove_creature(id);
            }
        }
    }

    fn warn_everyone(&mut self, text: &str) {
        let players = self.players();
        let players: Vec<_> = players.map(|(id, it)| (id, it.position())).collect();
        for (id, position) in players {
            self.tell(id, MessageKind::Event, text);
            self.emit(GameEvent::Sound {
                position,
                sound: DRUMS,
                only: Some(id),
            });
        }
    }

    fn bring(&mut self, area: (Position, Position), band: &Band, came: &mut Vec<CreatureId>) {
        for _ in 0..self.chance.between(band.least, band.most) {
            let place = self.raid_place(area);
            let id = place.and_then(|at| self.create_monster(&band.name, at, None, false));
            if let Some(at) = id.and_then(|id| self.creature(id)).map(|it| it.position) {
                self.show_effect(at, effect::TELEPORT);
            }
            came.extend(id);
        }
    }

    fn raid_place(&mut self, (from, to): (Position, Position)) -> Option<Position> {
        if from == to {
            // Nobody keeps a raid away by standing there: it comes beside.
            return (!self.is_safe_zone(from)).then_some(from);
        }
        (0..TRIES).find_map(|_| {
            let place = self.any_place(from, to)?;
            let is_free = self.creatures_at(place).next().is_none();
            (is_free && self.takes_monsters(place)).then_some(place)
        })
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

    /// Once a minute: starts the raids whose time has come, and draws when
    /// they come again.
    pub(crate) fn raid_clock(&mut self) {
        self.schedule(self.now + MINUTE * 1000, Due::Raid);
        let now = self.unix_time();
        for index in 0..self.raids.all.len() {
            let Some(known) = self.raids.all.get(index) else {
                continue;
            };
            let next = match known.next {
                Some(when) if when > now => continue,
                Some(when) => {
                    // One that is still coming, called by the staff, is enough.
                    let _ = self.launch(index);
                    self.after_raid(index, when)
                }
                None => self.first_raid(index),
            };
            self.await_raid(index, next);
        }
    }

    /// When a raid comes for the first time since the server started.
    fn first_raid(&mut self, index: usize) -> Option<u64> {
        let now = self.unix_time();
        let known = self.raids.all.get(index)?;
        let Rhythm::Days { most, .. } = known.raid.rhythm else {
            return self.after_raid(index, now.saturating_sub(PATIENCE));
        };
        let kept = self.data.get(&format!("{KEPT}{}", known.raid.name));
        let kept = match kept {
            Some(&Data::Whole(when)) => u64::try_from(when).ok(),
            _ => None,
        };
        let longest = u64::from(most) * u64::from(DAY);
        match kept {
            Some(when) if when > now && when - now <= longest => Some(when),
            // It would have come while the server was closed, and was missed.
            Some(when) if when <= now && now - when <= longest => {
                let mut next = self.after_raid(index, when)?;
                while next <= now {
                    next = self.after_raid(index, next)?;
                }
                Some(next)
            }
            // A new world, or one closed for long. Any moment, so that they do
            // not all come together.
            _ => self.draw_raid(index, now, (HOUR, longest)),
        }
    }

    /// When a raid comes again after it came at a moment.
    fn after_raid(&mut self, index: usize, last: u64) -> Option<u64> {
        match self.raids.all.get(index)?.raid.rhythm {
            Rhythm::Called => None,
            Rhythm::Days { least, most } => {
                let day = u64::from(DAY);
                self.draw_raid(index, last, (u64::from(least) * day, u64::from(most) * day))
            }
            Rhythm::Hours(hours) => {
                // As many as fit between two saves, the first one at the save.
                let day = u64::from(DAY);
                let since = (last + day - self.raids.save_at) % day;
                let every = u64::from(hours) * HOUR;
                Some(last - since + ((since / every + 1) * every).min(day))
            }
        }
    }

    /// Any moment of the window is as likely as another, but the monsters go
    /// away by themselves before the server save (`TibiaWiki`). Those that last
    /// for a whole day come at any hour.
    fn draw_raid(&mut self, index: usize, from: u64, (least, most): (u64, u64)) -> Option<u64> {
        let lasts = u64::from(self.raids.all.get(index)?.raid.lasts);
        let (least, most) = (u32::try_from(least).ok()?, u32::try_from(most).ok()?);
        let day = u64::from(DAY);
        let mut when = from;
        for _ in 0..DRAWS {
            when = from + u64::from(self.chance.between(least, most));
            let until_save = day - (when + day - self.raids.save_at) % day;
            if lasts >= day || lasts <= until_save {
                break;
            }
        }
        Some(when)
    }

    fn await_raid(&mut self, index: usize, next: Option<u64>) {
        let Some(known) = self.raids.all.get_mut(index) else {
            return;
        };
        known.next = next;
        if let (Rhythm::Days { .. }, Some(when)) = (known.raid.rhythm, next) {
            let name = format!("{KEPT}{}", known.raid.name);
            let when = i64::try_from(when).ok().map(Data::Whole);
            self.data.set(&name, when);
        }
    }
}
