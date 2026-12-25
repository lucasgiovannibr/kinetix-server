// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::sync::Arc;

use kinetix_core::{Direction, Outfit, Position};
use slotmap::new_key_type;

use crate::{
    combat::Wound,
    condition::{Ailment, Condition, State},
    heed::Heeds,
    monster::{Monster, MonsterKind},
    npc::Npc,
    player::Player,
    quirk::Quirks,
    walk::Walk,
};

new_key_type! {
    /// Identifies a creature. The id of a removed creature never matches a
    /// later one, so late timers and scripts find nothing instead of a stranger.
    pub struct CreatureId;
}

#[derive(Debug)]
pub enum CreatureKind {
    Player(Box<Player>),
    Monster(Box<Monster>),
    Npc(Box<Npc>),
    /// Neither fights nor plays.
    Other,
}

#[derive(Debug)]
pub struct Creature {
    /// Shared by all the monsters of a kind.
    pub name: Arc<str>,
    pub outfit: Outfit,
    /// Without anything that changes it.
    pub speed: u16,
    /// What scripts add to it, or take.
    pub(crate) given_speed: i32,
    /// With all that changes it.
    pub(crate) pace: u16,
    pub kind: CreatureKind,
    pub(crate) position: Position,
    pub(crate) direction: Direction,
    pub(crate) walk: Walk,
    health: u32,
    max_health: u32,
    /// Whether its clock is running.
    pub(crate) awake: bool,
    /// Whether it is about to look for a way to who it follows.
    pub(crate) chasing: bool,
    /// Whether someone may be after it.
    pub(crate) chased: bool,
    /// Blows it can still block.
    pub(crate) blocks: u8,
    pub(crate) target: Option<CreatureId>,
    pub(crate) following: Option<CreatureId>,
    pub(crate) master: Option<CreatureId>,
    pub(crate) conditions: Vec<Condition>,
    pub(crate) wounds: Vec<Wound>,
    pub(crate) heeds: Heeds,
    pub(crate) quirks: Option<Box<Quirks>>,
    /// How clients and scripts know it.
    pub(crate) number: u32,
}

impl Creature {
    #[must_use]
    pub fn new(name: impl Into<Arc<str>>, position: Position, max_health: u32) -> Self {
        Self {
            name: name.into(),
            outfit: Outfit::default(),
            speed: 0,
            pace: 0,
            given_speed: 0,
            kind: CreatureKind::Other,
            position,
            direction: Direction::default(),
            walk: Walk::default(),
            health: max_health,
            max_health,
            awake: false,
            chasing: false,
            chased: false,
            blocks: 0,
            target: None,
            following: None,
            master: None,
            conditions: Vec::new(),
            wounds: Vec::new(),
            heeds: Heeds::default(),
            quirks: None,
            number: 0,
        }
    }

    #[must_use]
    pub fn monster_of(kind: Arc<MonsterKind>, position: Position) -> Self {
        let mut creature = Self::new(Arc::clone(&kind.name), position, kind.max_health);
        creature.outfit = kind.outfit;
        creature.speed = kind.speed;
        creature.heeds = kind.heeds;
        creature.kind = CreatureKind::Monster(Box::new(Monster::new(kind, position)));
        creature
    }

    /// The number by which clients and scripts know it. No two creatures have
    /// the same at once, and a character always has the same.
    #[must_use]
    pub fn number(&self) -> u32 {
        self.number
    }

    /// Speed with everything that changes it.
    #[must_use]
    pub fn pace(&self) -> u16 {
        self.pace
    }

    /// Who it attacks.
    #[must_use]
    pub fn target(&self) -> Option<CreatureId> {
        self.target
    }

    #[must_use]
    pub fn master(&self) -> Option<CreatureId> {
        self.master
    }

    #[must_use]
    pub fn conditions(&self) -> &[Condition] {
        &self.conditions
    }

    /// Whether only the staff sees it.
    #[must_use]
    pub fn is_hidden(&self) -> bool {
        self.player().is_some_and(|player| player.hidden)
    }

    #[must_use]
    pub fn is_invisible(&self) -> bool {
        self.conditions
            .iter()
            .any(|condition| condition.kind == Ailment::Invisible)
    }

    /// How it looks now, with any disguise.
    #[must_use]
    pub fn shown_outfit(&self) -> Outfit {
        if self.is_invisible() {
            return Outfit::default();
        }
        let disguise = self.conditions.iter().rev().find_map(|it| match it.state {
            State::Outfit(outfit) => Some(outfit),
            _ => None,
        });
        disguise.unwrap_or(self.outfit)
    }

    /// Level and color of the light around it.
    #[must_use]
    pub fn light(&self) -> (u8, u8) {
        let own = match &self.kind {
            CreatureKind::Monster(monster) => monster.kind.light,
            CreatureKind::Npc(npc) => npc.kind.light,
            _ => (0, 0),
        };
        self.conditions
            .iter()
            .filter_map(|it| match it.state {
                State::Light { level, color, .. } => Some((level, color)),
                _ => None,
            })
            .chain([own])
            .max_by_key(|&(level, _)| level)
            .unwrap_or(own)
    }

    /// The position only changes through the [`World`](crate::World), which
    /// keeps track of who is where.
    #[must_use]
    pub fn position(&self) -> Position {
        self.position
    }

    #[must_use]
    pub fn direction(&self) -> Direction {
        self.direction
    }

    #[must_use]
    pub fn player(&self) -> Option<&Player> {
        match &self.kind {
            CreatureKind::Player(player) => Some(player),
            _ => None,
        }
    }

    #[must_use]
    pub fn monster(&self) -> Option<&Monster> {
        match &self.kind {
            CreatureKind::Monster(monster) => Some(monster),
            _ => None,
        }
    }

    pub(crate) fn monster_mut(&mut self) -> Option<&mut Monster> {
        match &mut self.kind {
            CreatureKind::Monster(monster) => Some(monster),
            _ => None,
        }
    }

    pub fn player_mut(&mut self) -> Option<&mut Player> {
        match &mut self.kind {
            CreatureKind::Player(player) => Some(player),
            _ => None,
        }
    }

    #[must_use]
    pub fn health(&self) -> u32 {
        self.health
    }

    #[must_use]
    pub fn max_health(&self) -> u32 {
        self.max_health
    }

    #[must_use]
    pub fn health_percent(&self) -> u8 {
        if self.health > 0 && self.hides_health() {
            return 100;
        }
        let percent = u64::from(self.health) * 100 / u64::from(self.max_health.max(1));
        // Someone alive never looks dead.
        let shown = percent.max(u64::from(self.health > 0));
        u8::try_from(shown).unwrap_or(100)
    }

    /// Heals or hurts, staying between zero and the maximum.
    pub fn change_health(&mut self, delta: i32) {
        self.health = self
            .health
            .saturating_add_signed(delta)
            .min(self.max_health);
    }
}

impl Creature {
    /// Returns how much was really given.
    pub(crate) fn gain_health(&mut self, amount: u32) -> u32 {
        let given = amount.min(self.max_health.saturating_sub(self.health));
        self.health += given;
        given
    }

    pub(crate) fn lose_health(&mut self, amount: u32) {
        self.health = self.health.saturating_sub(amount);
    }

    pub(crate) fn set_max_health(&mut self, max_health: u32) {
        self.max_health = max_health.max(1);
        self.health = self.health.min(self.max_health);
    }

    pub(crate) fn remember_wound(&mut self, by: CreatureId, amount: u32, now: u64) {
        let amount = u64::from(amount);
        match self.wounds.iter_mut().find(|wound| wound.by == by) {
            Some(wound) => {
                wound.amount += amount;
                wound.at = now;
            }
            None => {
                // Whoever fights for hours keeps only who still matters.
                const MANY: usize = 32;
                if self.wounds.len() >= MANY {
                    self.wounds
                        .retain(|wound| wound.at + crate::death::MEMORY_MS >= now);
                }
                self.wounds.push(Wound {
                    by,
                    amount,
                    at: now,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn health_stays_within_limits() {
        let mut rat = Creature::new("Rat", Position::default(), 2000);
        rat.change_health(i32::MAX);
        assert_eq!((rat.health(), rat.health_percent()), (2000, 100));
        rat.change_health(-1999);
        assert_eq!((rat.health(), rat.health_percent()), (1, 1));
        rat.change_health(i32::MIN);
        assert_eq!((rat.health(), rat.health_percent()), (0, 0));
    }
}
