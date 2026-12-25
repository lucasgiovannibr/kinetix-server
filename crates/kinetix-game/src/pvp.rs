// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Fights between players: who may start one, and what it costs.

use crate::{Affliction, Ailment, Creature, CreatureId, GameEvent, MessageKind, Refusal, World};

/// Below it nobody attacks or is attacked by players.
/// ASSUMED(15.40): as in the published manual.
pub(crate) const PROTECTION_LEVEL: u32 = 8;
/// A fight ends this long after its last blow.
pub(crate) const FIGHT_MS: u32 = 60_000;
/// And this long after killing a player.
const KILLER_MS: u32 = 15 * 60_000;
const DAY: u64 = 24 * 60 * 60;
/// Unjustified kills that lead to a red skull, and in how many days.
const TOO_MANY: [(u64, usize); 3] = [(1, 3), (7, 5), (30, 10)];
const RED_SECONDS: u64 = 30 * DAY;
const BLACK_SECONDS: u64 = 45 * DAY;

/// The mark over the head of who attacks other players, numbered as the client
/// does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub enum Skull {
    #[default]
    None = 0,
    Yellow = 1,
    Green = 2,
    White = 3,
    Red = 4,
    Black = 5,
}

/// What a player chose about fighting others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tactics {
    /// Walks after the target.
    pub chases: bool,
    /// Does not attack players without a mark.
    pub secure: bool,
    pub pvp: u8,
}

impl World {
    /// The mark one player sees on another.
    #[must_use]
    pub fn skull_seen(&self, viewer: CreatureId, id: CreatureId) -> Skull {
        let Some(player) = self.creature(self.leader(id)).and_then(Creature::player) else {
            return Skull::None;
        };
        match player.skull {
            Skull::None if player.attacked.contains(&viewer) => Skull::Yellow,
            Skull::None => self.companion_skull(viewer, self.leader(id)),
            skull => skull,
        }
    }

    pub fn set_tactics(&mut self, id: CreatureId, tactics: Tactics) {
        if let Some(creature) = self.creatures.get_mut(id) {
            if tactics.chases {
                creature.following = creature.target;
            } else if creature.following == creature.target {
                creature.following = None;
            }
            if let Some(player) = creature.player_mut() {
                player.tactics = tactics;
            }
        }
        self.pursue(id);
    }

    /// Whether the player accepts to hit someone who did nothing.
    pub(crate) fn check_secure(&self, by: CreatureId, target: CreatureId) -> Result<(), Refusal> {
        let Some(player) = self.creature(by).and_then(Creature::player) else {
            return Ok(());
        };
        if player.tactics.secure
            && by != target
            && self.is_pvp(by, target)
            && matches!(self.skull_seen(by, target), Skull::None | Skull::Green)
        {
            return Err(Refusal::SecureMode);
        }
        Ok(())
    }

    /// Whether the target has a mark, attacked first, is a companion or is in
    /// the same guild or in one at war with it.
    fn is_fair(&self, by: CreatureId, target: CreatureId) -> bool {
        self.skull_seen(by, target) != Skull::None
            || self.are_mates(by, target)
            || self.are_at_war(by, target)
    }

    /// Notes that one creature attacks another.
    pub(crate) fn begin_fight(&mut self, by: CreatureId, target: CreatureId) {
        let (by, target) = (self.leader(by), self.leader(target));
        if by == target {
            return;
        }
        self.keep_fighting(by, FIGHT_MS);
        self.keep_fighting(target, FIGHT_MS);
        if !self.is_pvp(by, target) {
            return;
        }
        self.risk_blessing(by, target);
        let fair = self.is_fair(by, target);
        let Some(player) = self.creatures.get_mut(by).and_then(Creature::player_mut) else {
            return;
        };
        player.locked = true;
        if fair || player.attacked.contains(&target) {
            return;
        }
        player.attacked.push(target);
        if player.skull == Skull::None {
            player.skull = Skull::White;
        }
        self.emit(GameEvent::SkullChanged { id: by });
    }

    pub(crate) fn keep_fighting(&mut self, id: CreatureId, lasts_ms: u32) {
        if self.creature(id).and_then(Creature::player).is_some() {
            self.afflict(
                id,
                &Affliction::simple(Ailment::InFight, Some(lasts_ms)),
                None,
            );
        }
    }

    /// Once the fight is over, its marks go away.
    pub(crate) fn review_fight(&mut self, id: CreatureId) {
        let fighting = self.has_condition(id, Ailment::InFight);
        let unix = self.unix_time();
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let lasting = matches!(player.skull, Skull::Red | Skull::Black);
        let before = player.skull;
        if lasting && player.skull_until <= unix {
            player.skull = Skull::None;
        }
        if !fighting {
            player.locked = false;
            if !lasting {
                player.skull = Skull::None;
            }
            let forgives = !std::mem::take(&mut player.attacked).is_empty();
            if forgives && before == player.skull {
                self.emit(GameEvent::SkullChanged { id });
                return;
            }
        }
        let changed = self
            .creature(id)
            .and_then(Creature::player)
            .is_some_and(|player| player.skull != before);
        if changed {
            self.emit(GameEvent::SkullChanged { id });
        }
    }

    /// Unjustified kills in a day, a week and a month: how close each is to a
    /// red skull, in hundredths, and how many are left before it.
    #[must_use]
    pub fn unjustified(&self, id: CreatureId) -> [(u8, u8); 3] {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return Default::default();
        };
        let now = self.unix_time();
        TOO_MANY.map(|(days, limit)| {
            let from = now.saturating_sub(days * DAY);
            let kills = player.kills.iter().filter(|&&when| when > from).count();
            let percent = (kills * 100 / limit).min(100);
            let part = |value: usize| u8::try_from(value).unwrap_or(u8::MAX);
            (part(percent), part(limit.saturating_sub(kills)))
        })
    }

    /// Whether a player may leave the game where it is.
    ///
    /// # Errors
    /// Tells why not.
    pub fn may_leave(&self, id: CreatureId) -> Result<(), Refusal> {
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        if creature.health() == 0 {
            return Ok(());
        }
        if self.tile_flags(creature.position()) & crate::combat::zone::NO_LOGOUT != 0 {
            return Err(Refusal::CannotLogoutHere);
        }
        let safe = self.is_safe_zone(creature.position());
        let locked = creature.player().is_some_and(|player| player.locked);
        if self.has_condition(id, Ailment::InFight) && (!safe || locked) {
            return Err(Refusal::CannotLogoutFighting);
        }
        Ok(())
    }

    /// Judges the death of a player by another.
    pub(crate) fn judge(&mut self, killer: CreatureId, victim: CreatureId) {
        if killer == victim || !self.is_pvp(killer, victim) {
            return;
        }
        let fair = self.is_fair(killer, victim);
        self.keep_fighting(killer, KILLER_MS);
        let name = self.named(victim).map(|named| named.name);
        let unix = self.unix_time();
        if let Some(name) = &name
            && let Some(player) = self.creature_mut(killer).and_then(Creature::player_mut)
        {
            player.chronicle.note_victim(crate::honors::Victim {
                at: unix,
                name: name.as_ref().into(),
                fair,
            });
        }
        if fair {
            return;
        }
        let Some(player) = self
            .creatures
            .get_mut(killer)
            .and_then(Creature::player_mut)
        else {
            return;
        };
        let oldest = unix.saturating_sub(30 * DAY);
        player.kills.retain(|&when| when > oldest);
        player.kills.push(unix);
        let count = |days: u64| {
            let from = unix.saturating_sub(days * DAY);
            player.kills.iter().filter(|&&when| when > from).count()
        };
        let reaches = |times: usize| {
            TOO_MANY
                .iter()
                .any(|&(days, limit)| count(days) >= limit * times)
        };
        if reaches(2) {
            player.skull = Skull::Black;
            player.skull_until = unix + BLACK_SECONDS;
        } else if reaches(1) && player.skull != Skull::Black {
            player.skull = Skull::Red;
            player.skull_until = unix + RED_SECONDS;
        }
        self.emit(GameEvent::SkullChanged { id: killer });
        if let Some(name) = name {
            let text = format!("Warning! The murder of {name} was not justified.");
            self.tell(killer, MessageKind::Event, &text);
        }
    }
}
