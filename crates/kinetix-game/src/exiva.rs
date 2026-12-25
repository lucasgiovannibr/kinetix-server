// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Who may find a player with a spell, in worlds of optional PvP.

use crate::{Creature, CreatureId, GameEvent, World};

/// Most characters, and most guilds, a player names.
pub const MOST_NAMED: usize = 100;

/// Whom a player lets find it.
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExivaRules {
    pub everyone: bool,
    pub guild: bool,
    pub party: bool,
    pub friends: bool,
    pub listed_players: bool,
    pub listed_guilds: bool,
    /// By their numbers, with the names they had when they were listed.
    pub players: Vec<(u32, Box<str>)>,
    pub guilds: Vec<(u32, Box<str>)>,
}

impl Default for ExivaRules {
    fn default() -> Self {
        Self {
            everyone: false,
            guild: true,
            party: true,
            friends: true,
            listed_players: true,
            listed_guilds: true,
            players: Vec::new(),
            guilds: Vec::new(),
        }
    }
}

impl World {
    /// Whether a player may find another one with a spell. The other one is
    /// told when it may not.
    pub fn may_find(&mut self, id: CreatureId, other: CreatureId) -> bool {
        let may = !self.realm.is_peaceful() || self.lets_find(id, other);
        if !may {
            self.emit(GameEvent::SearchPrevented { id: other });
        }
        may
    }

    fn lets_find(&self, id: CreatureId, other: CreatureId) -> bool {
        let player = |id| self.creature(id).and_then(Creature::player);
        let Some((seeker, sought)) = player(id).zip(player(other)) else {
            return true;
        };
        let rules = &sought.exiva;
        let party = sought.party.is_some() && sought.party == seeker.party;
        let is_friend = || {
            let mut friends = sought.friends.list.iter();
            friends.any(|friend| friend.character == seeker.character)
        };
        let guild = self.guild_seat(id).map(|seat| seat.guild);
        let has = |list: &[(u32, Box<str>)], number| list.iter().any(|it| it.0 == number);
        id == other
            || self.has_access(id)
            || rules.everyone
            || rules.guild && self.are_mates(id, other)
            || rules.party && party
            || rules.friends && is_friend()
            || rules.listed_guilds && guild.is_some_and(|guild| has(&rules.guilds, guild))
            || rules.listed_players && has(&rules.players, seeker.character)
    }
}
