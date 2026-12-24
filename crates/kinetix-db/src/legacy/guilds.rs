// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Guilds of the old database, all brought over at once.

use sqlx::{MySqlConnection, MySqlPool, Row};

use crate::character::number;

/// Copies guilds, ranks, members, invitations and the wars that are going on.
/// Returns how many guilds there were.
pub async fn bring_over(old: &MySqlPool, new: &mut MySqlConnection) -> Result<usize, sqlx::Error> {
    let guilds =
        sqlx::query("SELECT id, LEFT(name, 60) AS name, motd, balance, creationdata FROM guilds")
            .fetch_all(old)
            .await?;
    for row in &guilds {
        sqlx::query(
            "INSERT INTO guilds (id, name, motto, bank, founded_at) \
             VALUES (?, ?, ?, ?, TIMESTAMPADD(SECOND, ?, '1970-01-01'))",
        )
        .bind(number::<u32>(row, "id")?)
        .bind(row.try_get::<String, _>("name")?)
        .bind(row.try_get::<String, _>("motd")?)
        .bind(number::<u64>(row, "balance")?)
        .bind(number::<i64>(row, "creationdata")?.max(0))
        .execute(&mut *new)
        .await?;
    }
    let ranks = sqlx::query(
        "SELECT r.id, r.guild_id, LEFT(r.name, 60) AS name, r.level FROM guild_ranks r \
         JOIN guilds g ON g.id = r.guild_id",
    )
    .fetch_all(old)
    .await?;
    for row in &ranks {
        sqlx::query("INSERT INTO guild_ranks (id, guild_id, name, level) VALUES (?, ?, ?, ?)")
            .bind(number::<u32>(row, "id")?)
            .bind(number::<u32>(row, "guild_id")?)
            .bind(row.try_get::<String, _>("name")?)
            .bind(number::<i64>(row, "level")?.clamp(1, 3))
            .execute(&mut *new)
            .await?;
    }
    let members = sqlx::query(
        "SELECT m.player_id, m.guild_id, m.rank_id, m.nick FROM guild_membership m \
         JOIN guilds g ON g.id = m.guild_id \
         JOIN guild_ranks r ON r.id = m.rank_id AND r.guild_id = m.guild_id",
    )
    .fetch_all(old)
    .await?;
    for row in &members {
        sqlx::query(
            "INSERT INTO guild_members (character_id, guild_id, rank_id, nick) \
             VALUES (?, ?, ?, ?)",
        )
        .bind(number::<u32>(row, "player_id")?)
        .bind(number::<u32>(row, "guild_id")?)
        .bind(number::<u32>(row, "rank_id")?)
        .bind(row.try_get::<String, _>("nick")?)
        .execute(&mut *new)
        .await?;
    }
    let invitations = sqlx::query(
        "SELECT i.player_id, i.guild_id FROM guild_invites i \
         JOIN guilds g ON g.id = i.guild_id",
    )
    .fetch_all(old)
    .await?;
    for row in &invitations {
        sqlx::query("INSERT INTO guild_invitations (character_id, guild_id) VALUES (?, ?)")
            .bind(number::<u32>(row, "player_id")?)
            .bind(number::<u32>(row, "guild_id")?)
            .execute(&mut *new)
            .await?;
    }
    bring_wars_over(old, new).await?;
    Ok(guilds.len())
}

async fn bring_wars_over(old: &MySqlPool, new: &mut MySqlConnection) -> Result<(), sqlx::Error> {
    // Until it is over, `ended` is when it will end; zero is never.
    let wars = sqlx::query(
        "SELECT w.id, w.guild1, w.guild2, w.started, w.ended, w.frags_limit FROM guild_wars w \
         JOIN guilds a ON a.id = w.guild1 JOIN guilds b ON b.id = w.guild2 WHERE w.status = 1",
    )
    .fetch_all(old)
    .await?;
    for row in &wars {
        let ends: i64 = number(row, "ended")?;
        sqlx::query(
            "INSERT INTO guild_wars (id, guild_id, enemy_id, started_at, ends_at, kill_limit) \
             VALUES (?, ?, ?, TIMESTAMPADD(SECOND, ?, '1970-01-01'), \
             TIMESTAMPADD(SECOND, ?, '1970-01-01'), ?)",
        )
        .bind(number::<u32>(row, "id")?)
        .bind(number::<u32>(row, "guild1")?)
        .bind(number::<u32>(row, "guild2")?)
        .bind(number::<i64>(row, "started")?.max(0))
        .bind(Some(ends).filter(|&ends| ends > 0))
        .bind(number::<u32>(row, "frags_limit")?)
        .execute(&mut *new)
        .await?;
    }
    let kills = sqlx::query(
        "SELECT k.warid, k.killerguild, k.killer, k.target, k.time FROM guildwar_kills k \
         JOIN guild_wars w ON w.id = k.warid JOIN guilds a ON a.id = w.guild1 \
         JOIN guilds b ON b.id = w.guild2 WHERE w.status = 1",
    )
    .fetch_all(old)
    .await?;
    for row in &kills {
        sqlx::query(
            "INSERT INTO guild_war_kills (war_id, guild_id, killer, victim, killed_at) \
             VALUES (?, ?, ?, ?, TIMESTAMPADD(SECOND, ?, '1970-01-01'))",
        )
        .bind(number::<u32>(row, "warid")?)
        .bind(number::<u32>(row, "killerguild")?)
        .bind(row.try_get::<String, _>("killer")?)
        .bind(row.try_get::<String, _>("target")?)
        .bind(number::<i64>(row, "time")?.max(0))
        .execute(&mut *new)
        .await?;
    }
    Ok(())
}
