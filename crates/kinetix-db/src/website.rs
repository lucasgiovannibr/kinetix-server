// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The tables of accounts, which belong to the website and are shared with
//! it. In a new database either of the two may be the first to come: the
//! server creates what it cannot open without, just as the website would,
//! and the website adds the rest around it.

use sqlx::MySqlPool;
use tracing::info;

/// Every table of the file below.
const SHARED: [&str; 6] = [
    "accounts",
    "players",
    "account_sessions",
    "account_bans",
    "player_namelocks",
    "store_history",
];
const TABLES: &str = include_str!("website.sql");

/// Creates the tables of accounts in a database that is empty, or that an
/// interrupted start left with only some of them. One with anything else
/// belongs to somebody and is not touched. False if it has no accounts.
pub(crate) async fn prepare(website: &MySqlPool) -> Result<bool, sqlx::Error> {
    let known: Vec<String> = sqlx::query_scalar(
        "SELECT CAST(TABLE_NAME AS CHAR) FROM information_schema.TABLES \
         WHERE TABLE_SCHEMA = DATABASE()",
    )
    .fetch_all(website)
    .await?;
    if known.len() >= SHARED.len() || known.iter().any(|name| !SHARED.contains(&&**name)) {
        return Ok(known.iter().any(|name| name == SHARED[0]));
    }
    sqlx::raw_sql(TABLES).execute(website).await?;
    info!("created the tables of accounts: the website may now add its own");
    Ok(true)
}

/// Whether the website has a table, which it may create at any time.
pub(crate) async fn has(website: &MySqlPool, table: &str) -> Result<bool, sqlx::Error> {
    let known: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM information_schema.TABLES \
         WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = ?",
    )
    .bind(table)
    .fetch_one(website)
    .await?;
    Ok(known > 0)
}

/// What each player chose about their characters, to be joined in a query.
/// Without the table of the website, nobody chose anything.
pub(crate) async fn options(website: &MySqlPool) -> Result<&'static str, sqlx::Error> {
    Ok(if has(website, "character_options").await? {
        "character_options"
    } else {
        "(SELECT 0 AS player_id, 0 AS main, 0 AS hidden, 0 AS hide_account)"
    })
}
