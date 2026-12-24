// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players tell the staff about.

use kinetix_core::Position;
use sqlx::MySqlPool;

use crate::legacy;

/// Most reports of one character in an hour.
const MOST_AN_HOUR: i64 = 20;
/// Kinds from this one on accuse someone.
const FIRST_ACCUSATION: u8 = 5;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Report {
    /// As the table numbers them.
    pub kind: u8,
    pub reason: u8,
    /// Who reports, by number and name.
    pub reporter: (u32, String),
    /// Who is accused; without the number, it is looked for by the name.
    pub accused: Option<u32>,
    pub accused_name: String,
    /// What was said or written.
    pub words: String,
    pub comment: String,
    pub translation: String,
    pub position: Position,
}

/// What became of a report.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    Filed,
    /// The same was reported before and nobody looked at it yet.
    Known,
    TooMany,
    /// No character has the name accused.
    Nobody,
}

pub(crate) async fn file(
    game: &MySqlPool,
    website: &MySqlPool,
    mut report: Report,
) -> Result<Answer, sqlx::Error> {
    let recent: i64 = sqlx::query_scalar(
        "SELECT COUNT(*) FROM reports WHERE reporter_id = ? \
         AND created_at > UTC_TIMESTAMP() - INTERVAL 1 HOUR",
    )
    .bind(report.reporter.0)
    .fetch_one(game)
    .await?;
    if recent >= MOST_AN_HOUR {
        return Ok(Answer::TooMany);
    }
    if report.kind >= FIRST_ACCUSATION {
        if report.accused.is_none() && !report.accused_name.is_empty() {
            let known = sqlx::query_scalar("SELECT id FROM characters WHERE name = ?")
                .bind(&report.accused_name)
                .fetch_optional(game)
                .await?;
            report.accused = match known {
                Some(known) => Some(known),
                None => legacy::find(website, &report.accused_name).await?,
            };
            if report.accused.is_none() {
                return Ok(Answer::Nobody);
            }
        }
        let waiting: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM reports WHERE reporter_id = ? AND handled_at IS NULL \
             AND kind = ? AND accused_id <=> ? AND words = ?",
        )
        .bind(report.reporter.0)
        .bind(report.kind)
        .bind(report.accused)
        .bind(&report.words)
        .fetch_one(game)
        .await?;
        if waiting > 0 {
            return Ok(Answer::Known);
        }
    }
    sqlx::query(
        "INSERT INTO reports (kind, reason, reporter_id, reporter_name, accused_id, \
         accused_name, words, comment, translation, x, y, z) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
    )
    .bind(report.kind)
    .bind(report.reason)
    .bind(report.reporter.0)
    .bind(report.reporter.1)
    .bind(report.accused)
    .bind(report.accused_name)
    .bind(report.words)
    .bind(report.comment)
    .bind(report.translation)
    .bind(report.position.x)
    .bind(report.position.y)
    .bind(report.position.z)
    .execute(game)
    .await?;
    Ok(Answer::Filed)
}
