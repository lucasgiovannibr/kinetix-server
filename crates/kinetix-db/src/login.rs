// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::fmt::Write;

use sha2::{Digest, Sha256};
use sqlx::Row;
use thiserror::Error;

use crate::{Database, character::number};

/// Proof that a client may play a character.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Pass {
    pub character: u32,
    pub account: u32,
    pub name: String,
    /// Unix time when premium ends; in the past, or zero, without premium.
    pub premium_until: u32,
    /// What the account may do: 1 is any player, 6 has every command.
    pub rank: u8,
}

/// Why a character cannot enter the world.
#[derive(Debug, Error)]
pub enum LoginError {
    #[error("unknown or expired session")]
    InvalidSession,
    #[error("the character does not belong to this account")]
    NoSuchCharacter,
    /// `until` is a unix time; zero means forever.
    #[error("the account is banned")]
    Banned { reason: String, until: i64 },
    #[error("the character name is locked")]
    NameLocked,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

impl Database {
    /// Asks the website whether a session may play a character.
    ///
    /// `now` is the unix time the session and the ban are checked against.
    ///
    /// # Errors
    /// Tells why the character cannot enter.
    pub async fn authorize(&self, token: &str, name: &str, now: i64) -> Result<Pass, LoginError> {
        // The website stores only the hash, so a leaked table opens no account.
        let session = hash(token);
        let account: Option<(u32,)> = sqlx::query_as(
            "SELECT account_id FROM account_sessions \
             WHERE id = ? AND CAST(expires AS SIGNED) >= ?",
        )
        .bind(&session)
        .bind(now)
        .fetch_optional(&self.website)
        .await?;
        let (account,) = account.ok_or(LoginError::InvalidSession)?;

        let ban: Option<(String, i64)> = sqlx::query_as(
            "SELECT reason, expires_at FROM account_bans \
             WHERE account_id = ? AND (expires_at = 0 OR expires_at >= ?)",
        )
        .bind(account)
        .bind(now)
        .fetch_optional(&self.website)
        .await?;
        if let Some((reason, until)) = ban {
            return Err(LoginError::Banned { reason, until });
        }

        let row = sqlx::query(
            "SELECT p.id, p.account_id, p.name, a.lastday, a.type \
             FROM players p JOIN accounts a ON a.id = p.account_id \
             WHERE p.account_id = ? AND p.name = ? AND p.deletion = 0",
        )
        .bind(account)
        .bind(name)
        .fetch_optional(&self.website)
        .await?
        .ok_or(LoginError::NoSuchCharacter)?;
        let pass = Pass {
            character: number(&row, "id")?,
            account: number(&row, "account_id")?,
            name: row.try_get("name")?,
            premium_until: number(&row, "lastday")?,
            rank: number(&row, "type")?,
        };

        let locked = sqlx::query("SELECT 1 FROM player_namelocks WHERE player_id = ?")
            .bind(pass.character)
            .fetch_optional(&self.website)
            .await?;
        if locked.is_some() {
            return Err(LoginError::NameLocked);
        }
        Ok(pass)
    }
}

fn hash(token: &str) -> String {
    let mut text = String::with_capacity(64);
    for byte in Sha256::digest(token) {
        // Writing to a String cannot fail.
        let _ = write!(text, "{byte:02x}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_like_the_website() {
        assert_eq!(
            hash("abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }
}
