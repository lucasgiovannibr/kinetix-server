// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How much of the usual loss a death costs: less after an unfair fight, and
//! nothing in an arena or with the Adventurer's Blessing.

use kinetix_core::Data;

use crate::{Creature, CreatureId, Emblem, GameEvent, Player, World, combat::zone};

/// The blessing ends for good at this level.
const GROWN_UP: u32 = 21;
/// Where it is kept that it ended.
const LOST: &str = "blessings.adventurer-lost";
/// However many the attackers were, this much of the loss stays, in
/// hundredths.
const LEAST: u64 = 20;
/// Players are to blame from this part of the damage on, one in so many, even
/// if something else gave the last blow.
/// ASSUMED(15.40): the part is the one of Canary.
const BLAME: u64 = 20;

/// What a player who dies pays.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Toll {
    /// This part of the usual loss, in hundredths. Less than all of it after
    /// an unfair fight.
    Part(u8),
    /// Nothing, thanks to the Adventurer's Blessing.
    Blessed,
    /// Nothing, because of where it was.
    Free,
}

impl Default for Toll {
    fn default() -> Self {
        Self::Part(100)
    }
}

/// What a death costs and whether other players are to blame for it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Verdict {
    pub toll: Toll,
    pub by_players: bool,
}

impl Player {
    fn is_adventurer(&self) -> bool {
        // ASSUMED(15.40): as in Canary, only with a vocation.
        self.vocation != 0 && self.level < GROWN_UP && self.data.get(LOST).is_none()
    }
}

/// What is left of the loss of a player when the levels of its attackers add
/// up to more than its own.
fn fair_part(level: u32, attackers: u64) -> u8 {
    let level = u64::from(level);
    if attackers <= level {
        return 100;
    }
    let part = (level * 100 + attackers / 2) / attackers;
    u8::try_from(part.clamp(LEAST, 100)).unwrap_or(100)
}

impl World {
    /// Whether a player loses nothing when others kill it: until it reaches
    /// level 21 or attacks another one first. Only in open PvP.
    #[must_use]
    pub fn has_adventurers_blessing(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        self.realm == crate::Realm::Open && player.is_some_and(Player::is_adventurer)
    }

    /// What the last death of a player cost.
    #[must_use]
    pub fn last_toll(&self, id: CreatureId) -> Toll {
        let player = self.creature(id).and_then(Creature::player);
        player.map(|player| player.toll).unwrap_or_default()
    }

    pub(crate) fn end_adventurers_blessing(&mut self, id: CreatureId) {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if player.data.get(LOST).is_none() {
            player.data.set(LOST, Some(Data::Flag(true)));
            self.tell_once(GameEvent::BlessingsChanged { id });
        }
    }

    /// Whoever reached the level once does not get the blessing back by dying.
    pub(crate) fn outgrow_blessing(&mut self, id: CreatureId, before: u32, after: u32) {
        if before.max(after) >= GROWN_UP {
            self.end_adventurers_blessing(id);
        }
    }

    /// Attacking another player first ends the blessing.
    pub(crate) fn risk_blessing(&mut self, by: CreatureId, target: CreatureId) {
        if !self.has_adventurers_blessing(by) {
            return;
        }
        let answers = self.creature(by).is_some_and(|it| {
            let mut wounds = it.wounds.iter();
            wounds.any(|wound| self.leader(wound.by) == target)
        });
        let provoked = self.creature(target).and_then(Creature::player);
        let provoked = provoked.is_some_and(|player| player.attacked.contains(&by));
        // ASSUMED(15.40): friends who train and fights in an arena do not
        // count, as in Canary.
        let plays = self.companions(by).any(|friend| friend == target)
            || (self.is_arena(by) && self.is_arena(target));
        if !(answers || provoked || plays) {
            self.end_adventurers_blessing(by);
        }
    }

    pub(crate) fn is_arena(&self, id: CreatureId) -> bool {
        self.creature(id)
            .is_some_and(|it| self.tile_flags(it.position) & zone::PVP != 0)
    }

    /// Judges the death of a player by who hurt it.
    pub(crate) fn verdict(&self, id: CreatureId, killer: Option<CreatureId>) -> Verdict {
        let mut attackers: Vec<CreatureId> = Vec::new();
        let (mut all, mut theirs) = (0_u64, 0_u64);
        for wound in self.creature(id).into_iter().flat_map(|it| &it.wounds) {
            all += wound.amount;
            let who = self.leader(wound.by);
            if who != id && self.is_pvp(who, id) {
                theirs += wound.amount;
                if !attackers.contains(&who) {
                    attackers.push(who);
                }
            }
        }
        let killed = killer.is_some_and(|by| by != id && self.is_pvp(by, id));
        let by_players = killed || (theirs > 0 && theirs * BLAME >= all);
        // ASSUMED(15.40): an arena forgives every death in it, whoever caused
        // it.
        let toll = if self.is_arena(id) {
            Toll::Free
        } else if by_players && self.has_adventurers_blessing(id) {
            Toll::Blessed
        } else if by_players && self.realm.is_fair() {
            let level = |id| {
                self.creature(id)
                    .and_then(Creature::player)
                    .map(|it| it.level)
            };
            // Members of the same guild do not count while it is at war.
            let levels = attackers
                .iter()
                .filter(|&&who| self.emblem_seen(id, who) != Emblem::Ally)
                .filter_map(|&who| level(who));
            Toll::Part(fair_part(
                level(id).unwrap_or(1),
                levels.map(u64::from).sum(),
            ))
        } else {
            Toll::default()
        };
        Verdict { toll, by_players }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn many_attackers_make_a_death_cheaper_but_never_free() {
        assert_eq!(fair_part(100, 0), 100);
        assert_eq!(fair_part(100, 100), 100);
        assert_eq!(fair_part(100, 150), 67);
        assert_eq!(fair_part(100, 400), 25);
        assert_eq!(fair_part(100, 500), 20);
        assert_eq!(fair_part(8, 100_000), 20);
        assert_eq!(fair_part(0, 1), 20);
    }
}
