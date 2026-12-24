// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the world and the database tell each other about guilds.

/// A guild as it is kept.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildRecord {
    pub id: u32,
    pub name: Box<str>,
    /// The message its members read.
    pub motto: Box<str>,
    pub bank: u64,
    /// How many belong to it, here or not.
    pub members: u32,
    pub ranks: Vec<GuildRank>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildRank {
    pub id: u32,
    pub name: Box<str>,
    /// 1 for members, 2 for vice leaders, 3 for the leader.
    pub level: u8,
}

/// A war that began and is not over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GuildWar {
    pub id: u32,
    pub guilds: [u32; 2],
    /// Deaths each one caused.
    pub kills: [u32; 2],
    /// Kills that win it; zero for no limit.
    pub kill_limit: u32,
    /// Unix time when it ends by itself; zero for never.
    pub ends_at: u64,
}

/// The place of a character in a guild.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuildSeat {
    pub guild: u32,
    pub rank: u32,
    pub nick: Box<str>,
}

/// What changed about guilds in the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GuildChange {
    Bank {
        guild: u32,
        gold: u64,
    },
    Motto {
        guild: u32,
        text: Box<str>,
    },
    Kill {
        war: u32,
        /// The guild of the killer.
        by: u32,
        killer: Box<str>,
        victim: Box<str>,
        at: u64,
    },
    WarOver {
        war: u32,
        at: u64,
    },
}
