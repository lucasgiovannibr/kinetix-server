// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Guilds, their members and their wars.

use std::collections::{BTreeMap, HashMap};

use kinetix_core::{GuildChange, GuildRank, GuildRecord, GuildSeat, GuildWar};
use sqlx::{MySqlConnection, QueryBuilder, Row};

use crate::character::number;

/// The guild of a character, as it was when the character was read.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Membership {
    pub seat: GuildSeat,
    pub guild: GuildRecord,
    pub wars: Vec<GuildWar>,
}

/// Every guild, or `only` one of them, with the wars that are not over.
pub async fn read(
    connection: &mut MySqlConnection,
    only: Option<u32>,
) -> Result<(Vec<GuildRecord>, Vec<GuildWar>), sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, name, motto, bank, (SELECT COUNT(*) FROM guild_members \
         WHERE guild_id = guilds.id) AS members \
         FROM guilds WHERE ? IS NULL OR id = ? ORDER BY id",
    )
    .bind(only)
    .bind(only)
    .fetch_all(&mut *connection)
    .await?;
    let mut guilds = BTreeMap::new();
    for row in &rows {
        let guild = GuildRecord {
            id: number(row, "id")?,
            name: row.try_get::<String, _>("name")?.into(),
            motto: row.try_get::<String, _>("motto")?.into(),
            bank: row.try_get("bank")?,
            members: number(row, "members")?,
            ranks: Vec::new(),
        };
        guilds.insert(guild.id, guild);
    }
    let rows = sqlx::query(
        "SELECT id, guild_id, name, level FROM guild_ranks \
         WHERE ? IS NULL OR guild_id = ? ORDER BY level DESC, id",
    )
    .bind(only)
    .bind(only)
    .fetch_all(&mut *connection)
    .await?;
    for row in &rows {
        if let Some(guild) = guilds.get_mut(&number(row, "guild_id")?) {
            guild.ranks.push(GuildRank {
                id: number(row, "id")?,
                name: row.try_get::<String, _>("name")?.into(),
                level: number(row, "level")?,
            });
        }
    }
    let wars = read_wars(connection, only).await?;
    Ok((guilds.into_values().collect(), wars))
}

async fn read_wars(
    connection: &mut MySqlConnection,
    only: Option<u32>,
) -> Result<Vec<GuildWar>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, guild_id, enemy_id, kill_limit, \
         COALESCE(TIMESTAMPDIFF(SECOND, '1970-01-01', ends_at), 0) AS ends_at \
         FROM guild_wars WHERE started_at IS NOT NULL \
         AND (ends_at IS NULL OR ends_at > UTC_TIMESTAMP()) \
         AND (? IS NULL OR ? IN (guild_id, enemy_id)) ORDER BY id",
    )
    .bind(only)
    .bind(only)
    .fetch_all(&mut *connection)
    .await?;
    let mut wars = Vec::with_capacity(rows.len());
    for row in &rows {
        wars.push(GuildWar {
            id: number(row, "id")?,
            guilds: [number(row, "guild_id")?, number(row, "enemy_id")?],
            kills: [0; 2],
            kill_limit: number(row, "kill_limit")?,
            ends_at: number(row, "ends_at")?,
        });
    }
    if wars.is_empty() {
        return Ok(wars);
    }
    let mut query = QueryBuilder::new(
        "SELECT war_id, guild_id, COUNT(*) AS kills FROM guild_war_kills WHERE war_id IN (",
    );
    let mut list = query.separated(", ");
    for war in &wars {
        list.push_bind(war.id);
    }
    query.push(") GROUP BY war_id, guild_id");
    let mut kills = HashMap::new();
    for row in &query.build().fetch_all(connection).await? {
        let key: (u32, u32) = (number(row, "war_id")?, number(row, "guild_id")?);
        kills.insert(key, number(row, "kills")?);
    }
    for war in &mut wars {
        for (count, guild) in war.kills.iter_mut().zip(war.guilds) {
            *count = kills.get(&(war.id, guild)).copied().unwrap_or(0);
        }
    }
    Ok(wars)
}

pub async fn read_membership(
    connection: &mut MySqlConnection,
    character: u32,
) -> Result<Option<Membership>, sqlx::Error> {
    let row =
        sqlx::query("SELECT guild_id, rank_id, nick FROM guild_members WHERE character_id = ?")
            .bind(character)
            .fetch_optional(&mut *connection)
            .await?;
    let Some(row) = row else { return Ok(None) };
    let seat = GuildSeat {
        guild: number(&row, "guild_id")?,
        rank: number(&row, "rank_id")?,
        nick: row.try_get::<String, _>("nick")?.into(),
    };
    let (guilds, wars) = read(connection, Some(seat.guild)).await?;
    let guild = guilds.into_iter().next();
    Ok(guild.map(|guild| Membership { seat, guild, wars }))
}

/// Writes what changed. What the website took away meanwhile is left alone.
pub async fn write(
    connection: &mut MySqlConnection,
    changes: &[GuildChange],
) -> Result<(), sqlx::Error> {
    for change in changes {
        let query = match change {
            GuildChange::Bank { guild, gold } => {
                sqlx::query("UPDATE guilds SET bank = ? WHERE id = ?")
                    .bind(gold)
                    .bind(guild)
            }
            GuildChange::Motto { guild, text } => {
                sqlx::query("UPDATE guilds SET motto = ? WHERE id = ?")
                    .bind(text.as_ref())
                    .bind(guild)
            }
            GuildChange::Kill {
                war,
                by,
                killer,
                victim,
                at,
            } => sqlx::query(
                "INSERT INTO guild_war_kills (war_id, guild_id, killer, victim, killed_at) \
                 SELECT id, ?, ?, ?, TIMESTAMPADD(SECOND, ?, '1970-01-01') \
                 FROM guild_wars WHERE id = ?",
            )
            .bind(by)
            .bind(killer.as_ref())
            .bind(victim.as_ref())
            .bind(at)
            .bind(war),
            GuildChange::WarOver { war, at } => sqlx::query(
                "UPDATE guild_wars SET ends_at = TIMESTAMPADD(SECOND, ?, '1970-01-01') \
                 WHERE id = ?",
            )
            .bind(at)
            .bind(war),
        };
        query.execute(&mut *connection).await?;
    }
    Ok(())
}
