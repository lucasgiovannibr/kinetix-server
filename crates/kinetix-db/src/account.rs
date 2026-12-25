// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What is known about an account, which belongs to the website.

use sqlx::AssertSqlSafe;

use crate::{Database, character::number};

/// Facts that loyalty and badges come from. Only read, never changed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AccountFacts {
    /// Unix time; zero when nobody knows.
    pub created_at: u64,
    /// Days of premium bought since then.
    pub premium_bought: u32,
    /// Vocation and experience of each character.
    pub characters: Vec<(u8, u64)>,
}

/// Those that already played here are told as they are now, not as the old
/// database had them.
pub(crate) async fn facts(database: &Database, account: u32) -> Result<AccountFacts, sqlx::Error> {
    let row = sqlx::query(
        "SELECT creation, GREATEST(premdays_purchased, 0) AS bought FROM accounts WHERE id = ?",
    )
    .bind(account)
    .fetch_optional(&database.website)
    .await?;
    let Some(row) = row else {
        return Ok(AccountFacts::default());
    };
    let game = &*database.game_name;
    let query = format!(
        "SELECT COALESCE(c.vocation, p.vocation) AS vocation, \
         COALESCE(c.experience, p.experience) AS experience FROM players p \
         LEFT JOIN {game}.characters c ON c.id = p.id \
         WHERE p.account_id = ? AND p.deletion = 0"
    );
    let characters = sqlx::query(AssertSqlSafe(query))
        .bind(account)
        .fetch_all(&database.website)
        .await?;
    let characters = characters
        .iter()
        .map(|row| Ok((number(row, "vocation")?, number(row, "experience")?)));
    Ok(AccountFacts {
        created_at: number(&row, "creation")?,
        premium_bought: number(&row, "bought")?,
        characters: characters.collect::<Result<_, sqlx::Error>>()?,
    })
}
