// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Fights between players: who may start one, and what it costs.

use crate::{
    Affliction, Ailment, Creature, CreatureId, Feat, GameEvent, MessageKind, Moment, Murder, Realm,
    Refusal, World, blame::WHOLE,
};

/// Below it nobody attacks or is attacked by players.
/// ASSUMED(15.40): as in the published manual.
pub(crate) const PROTECTION_LEVEL: u32 = 8;
/// A fight ends this long after its last blow.
pub(crate) const FIGHT_MS: u32 = 60_000;
/// And this long after killing a player.
const KILLER_MS: u32 = 15 * 60_000;
const DAY: u64 = 24 * 60 * 60;
/// Unjustified kills that lead to a red skull, and in how many days.
const TOO_MANY: [(u64, u32); 3] = [(1, 3), (7, 5), (30, 10)];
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
    /// Killed the viewer without a reason and got away with it.
    Orange = 6,
}

/// What a player chose about fighting others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tactics {
    /// Walks after the target.
    pub chases: bool,
    /// Aims only at whom its mode covers.
    pub secure: bool,
    /// The mode chosen, as the client numbers it.
    pub pvp: u8,
}

impl World {
    /// The mark one player sees on another.
    #[must_use]
    pub fn skull_seen(&self, viewer: CreatureId, id: CreatureId) -> Skull {
        let id = self.leader(id);
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return Skull::None;
        };
        if !self.realm.has_skulls() {
            return Skull::None;
        }
        if player.skull != Skull::None {
            return player.skull;
        }
        let unix = self.unix_time();
        if viewer == id {
            // Someone may still take revenge on it.
            return if player.is_resented(unix) {
                Skull::Orange
            } else {
                Skull::None
            };
        }
        let seer = self.creature(viewer).and_then(Creature::player);
        let resents = seer.is_some_and(|it| it.resents(player.character, unix));
        if resents {
            return Skull::Orange;
        }
        // Where attacking leaves no white mark, only who has one itself or
        // is hunted for revenge sees that it was attacked.
        // ASSUMED(15.40): no source tells whether retro worlds have it.
        let provoked = self.realm == Realm::Open
            || seer.is_some_and(|it| it.skull != Skull::None || it.is_resented(unix));
        if provoked && player.attacked.contains(&viewer) {
            return Skull::Yellow;
        }
        if self.realm == Realm::RetroOpen {
            return self.companion_skull(viewer, id);
        }
        Skull::None
    }

    /// Gives a player a skull, or takes it; a red or black one lasts for this
    /// many seconds.
    pub fn set_skull(&mut self, id: CreatureId, skull: u8, seconds: u64) -> bool {
        let skull = match skull {
            0 => Skull::None,
            3 => Skull::White,
            4 => Skull::Red,
            5 => Skull::Black,
            // The others depend on who looks.
            _ => return false,
        };
        let until = self.unix_time().saturating_add(seconds);
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        player.skull = skull;
        player.skull_until = until;
        self.emit(GameEvent::SkullChanged { id });
        true
    }

    pub fn set_tactics(&mut self, id: CreatureId, tactics: Tactics) {
        let before = self.stance(id);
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
        if self.stance(id) != before {
            self.note_attitude(id);
        }
        self.pursue(id);
    }

    /// Whether the target has a mark, attacked first, is a companion or is in
    /// the same guild or in one at war with it.
    fn is_fair(&self, by: CreatureId, target: CreatureId) -> bool {
        self.skull_seen(by, target) != Skull::None
            || self.has_attacked(target, by)
            || self.are_friends(by, target)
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
        if !self.is_pvp(by, target) || self.is_arena(by) && self.is_arena(target) {
            return;
        }
        self.risk_blessing(by, target);
        let at_war = self.are_at_war(by, target);
        if self.are_friends(by, target) && !at_war {
            return;
        }
        let answers = self.has_attacked(target, by);
        let fair = self.is_fair(by, target);
        let marks = self.realm == Realm::Open && !fair;
        let locks = !answers || at_war || self.realm.locks_defenders();
        let Some(player) = self.creatures.get_mut(by).and_then(Creature::player_mut) else {
            return;
        };
        player.locked |= locks;
        if answers || at_war || player.attacked.contains(&target) {
            return;
        }
        player.attacked.push(target);
        if marks && player.skull == Skull::None {
            player.skull = Skull::White;
        }
        if let Some(player) = self.creature_mut(target).and_then(Creature::player_mut)
            && !player.assailants.contains(&by)
        {
            player.assailants.push(by);
        }
        self.celebrate_feat(target, Feat::Moment(Moment::Attacked));
        self.emit(GameEvent::SkullChanged { id: by });
        self.note_attitude(by);
        self.note_attitude(target);
    }

    /// Using a paralysing rune on someone without a mark is what gives a white
    /// one in the retro worlds.
    pub(crate) fn mark_paralyser(&mut self, by: CreatureId, target: CreatureId) {
        let (by, target) = (self.leader(by), self.leader(target));
        let applies = self.realm == Realm::RetroOpen
            && by != target
            && self.is_pvp(by, target)
            && !self.is_arena(target)
            && !self.is_fair(by, target);
        if applies
            && let Some(player) = self.creature_mut(by).and_then(Creature::player_mut)
            && player.skull == Skull::None
        {
            player.skull = Skull::White;
            self.emit(GameEvent::SkullChanged { id: by });
        }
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
            let forgiven = std::mem::take(&mut player.attacked);
            let same = before == player.skull;
            if !forgiven.is_empty() {
                for &other in &forgiven {
                    let other = self.creature_mut(other).and_then(Creature::player_mut);
                    if let Some(other) = other {
                        other.assailants.retain(|&it| it != id);
                    }
                }
                self.note_attitude(id);
                for other in forgiven {
                    self.note_attitude(other);
                }
                if same {
                    self.emit(GameEvent::SkullChanged { id });
                    return;
                }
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
        // With one of the lasting marks, the bars tell how far the next is.
        let times = if player.skull >= Skull::Red { 2 } else { 1 };
        TOO_MANY.map(|(days, limit)| {
            let limit = limit * times * u32::from(WHOLE);
            let sum = player.murdered(now, days);
            let percent = (sum * 100 / limit).min(100);
            let left = limit.saturating_sub(sum).div_ceil(WHOLE.into());
            let part = |value: u32| u8::try_from(value).unwrap_or(u8::MAX);
            (part(percent), part(left))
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

    /// Judges a player who took this part in the death of another.
    pub(crate) fn judge(&mut self, who: CreatureId, victim: CreatureId, part: u8, struck: bool) {
        if who == victim || !self.is_pvp(who, victim) {
            return;
        }
        let fair = self.is_fair(who, victim);
        if struck {
            self.keep_fighting(who, KILLER_MS);
            if let Some(player) = self.creature_mut(who).and_then(Creature::player_mut) {
                player.locked = true;
            }
            self.note_murder(who, victim, fair);
        }
        if fair || !self.realm.has_skulls() {
            return;
        }
        let name = self.named(victim).map(|named| named.name);
        let unix = self.unix_time();
        let Some(player) = self.creatures.get_mut(who).and_then(Creature::player_mut) else {
            return;
        };
        let oldest = unix.saturating_sub(30 * DAY);
        player.kills.retain(|kill| kill.at > oldest);
        player.kills.push(Murder { at: unix, part });
        let reaches = |times: u32| {
            TOO_MANY.iter().any(|&(days, limit)| {
                player.murdered(unix, days) >= limit * times * u32::from(WHOLE)
            })
        };
        // Each new point makes the mark last as long as at first.
        if player.skull == Skull::Black || reaches(2) {
            player.skull = Skull::Black;
            player.skull_until = unix + BLACK_SECONDS;
        } else if reaches(1) {
            player.skull = Skull::Red;
            player.skull_until = unix + RED_SECONDS;
        }
        self.emit(GameEvent::SkullChanged { id: who });
        if let Some(name) = name {
            let text = format!("Warning! The murder of {name} was not justified.");
            self.tell(who, MessageKind::Event, &text);
        }
    }
}

impl crate::Player {
    /// The kills without a reason of the last days, in hundredths.
    fn murdered(&self, unix: u64, days: u64) -> u32 {
        let from = unix.saturating_sub(days * DAY);
        let kills = self.kills.iter().filter(|kill| kill.at > from);
        kills.map(|kill| u32::from(kill.part)).sum()
    }
}
