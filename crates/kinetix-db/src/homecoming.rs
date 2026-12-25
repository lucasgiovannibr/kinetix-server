// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The gift for an account that was away for long, as the "Welcome back!"
//! window of the client promises.

use sqlx::{AssertSqlSafe, MySqlConnection, Row};

use crate::{Database, Pass, character::number, purchase};

const SECONDS_A_DAY: u64 = 86_400;
/// What the official window says.
const PREMIUM_DAYS: u16 = 7;

/// A gift that waits for the character.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Homecoming {
    /// To be told once the character is saved with it.
    pub number: u64,
    pub premium_until: u32,
}

/// Looks whether the account comes back now, and gives it premium if so. The
/// answer is there for as long as the character has not been saved with its
/// part.
pub(crate) async fn welcome(
    database: &Database,
    pass: &Pass,
) -> Result<Option<Homecoming>, sqlx::Error> {
    let away = u64::from(database.homecoming_days) * SECONDS_A_DAY;
    if away == 0 {
        return Ok(None);
    }
    let now: i64 = sqlx::query_scalar("SELECT CAST(UNIX_TIMESTAMP() AS SIGNED)")
        .fetch_one(&database.game)
        .await?;
    let now = u64::try_from(now).unwrap_or(0);
    let last = sqlx::query(
        "SELECT id, character_id, at, is_given FROM returns WHERE account_id = ? \
         ORDER BY id DESC LIMIT 1",
    )
    .bind(pass.account)
    .fetch_optional(&database.game)
    .await?;
    if let Some(last) = last {
        let character: u32 = number(&last, "character_id")?;
        if !last.try_get::<bool, _>("is_given")? && character == pass.character {
            return Ok(Some(Homecoming {
                number: number(&last, "id")?,
                premium_until: pass.premium_until,
            }));
        }
        let at: u64 = number(&last, "at")?;
        if now.saturating_sub(at) < away {
            return Ok(None);
        }
    }
    let seen = last_seen(database, pass.account).await?;
    // An account that never played is new.
    if seen == 0 || now.saturating_sub(seen) < away {
        return Ok(None);
    }
    let game = &*database.game_name;
    let mut transaction = database.website.begin().await?;
    let premium_until =
        purchase::extend_premium(&mut transaction, pass.account, PREMIUM_DAYS, false).await?;
    let query = format!(
        "INSERT INTO {game}.returns (account_id, character_id, last_seen_at, at, premium_days) \
         VALUES (?, ?, ?, ?, ?)"
    );
    let done = sqlx::query(AssertSqlSafe(query))
        .bind(pass.account)
        .bind(pass.character)
        .bind(seen)
        .bind(now)
        .bind(PREMIUM_DAYS)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok(Some(Homecoming {
        number: done.last_insert_id(),
        premium_until,
    }))
}

/// When any character of the account was last in the game, here or before it
/// was brought over. Zero if none ever was.
async fn last_seen(database: &Database, account: u32) -> Result<u64, sqlx::Error> {
    let here: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(MAX(GREATEST(\
         COALESCE(TIMESTAMPDIFF(SECOND, '1970-01-01', last_login_at), 0), \
         COALESCE(TIMESTAMPDIFF(SECOND, '1970-01-01', last_logout_at), 0))), 0) AS SIGNED) \
         FROM characters WHERE account_id = ?",
    )
    .bind(account)
    .fetch_one(&database.game)
    .await?;
    let before: i64 = sqlx::query_scalar(
        "SELECT CAST(COALESCE(MAX(GREATEST(lastlogin, lastlogout)), 0) AS SIGNED) \
         FROM players WHERE account_id = ?",
    )
    .bind(account)
    .fetch_one(&database.website)
    .await?;
    Ok(u64::try_from(here.max(before)).unwrap_or(0))
}

/// Notes that a character is saved with its part.
pub(crate) async fn deliver(
    connection: &mut MySqlConnection,
    numbers: impl Iterator<Item = u64>,
) -> Result<(), sqlx::Error> {
    for id in numbers {
        sqlx::query("UPDATE returns SET is_given = TRUE WHERE id = ?")
            .bind(id)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}
