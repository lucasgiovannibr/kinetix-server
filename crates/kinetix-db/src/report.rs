// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players tell the staff about.

use kinetix_core::Position;
use sqlx::{MySqlPool, Row, ValueRef};

use crate::{character::number, legacy};

/// Most reports of mistakes in the game from one character in an hour.
const MOST_AN_HOUR: i64 = 20;
/// Most accusations of one account that wait for the staff, as the official
/// manual says.
const MOST_WAITING: i64 = 20;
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

/// A report nobody of the staff was done with yet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waiting {
    pub number: u32,
    /// Seconds since it was made.
    pub age: u64,
    /// How many wait against the same character, this one included.
    pub against: u32,
    pub report: Report,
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
    let accuses = report.kind >= FIRST_ACCUSATION;
    let (count, most) = match accuses {
        true => (
            "SELECT COUNT(*) FROM reports \
             JOIN characters reporter ON reporter.id = reports.reporter_id \
             JOIN characters own ON own.account_id = reporter.account_id \
             WHERE own.id = ? AND reports.handled_at IS NULL AND reports.kind >= 5",
            MOST_WAITING,
        ),
        false => (
            "SELECT COUNT(*) FROM reports WHERE reporter_id = ? AND kind < 5 \
             AND created_at > UTC_TIMESTAMP() - INTERVAL 1 HOUR",
            MOST_AN_HOUR,
        ),
    };
    let count: i64 = sqlx::query_scalar(count)
        .bind(report.reporter.0)
        .fetch_one(game)
        .await?;
    if count >= most {
        return Ok(Answer::TooMany);
    }
    if accuses {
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

/// The oldest reports waiting after the one with this number, and how many
/// wait in all.
pub(crate) async fn waiting(
    game: &MySqlPool,
    after: u32,
    most: u8,
) -> Result<(Vec<Waiting>, u32), sqlx::Error> {
    let total = sqlx::query("SELECT COUNT(*) AS total FROM reports WHERE handled_at IS NULL")
        .fetch_one(game)
        .await?;
    let total = number(&total, "total")?;
    if most == 0 {
        return Ok((Vec::new(), total));
    }
    let rows = sqlx::query(
        "SELECT id, kind, reason, reporter_id, reporter_name, accused_id, accused_name, words, \
         comment, translation, x, y, z, \
         GREATEST(TIMESTAMPDIFF(SECOND, created_at, UTC_TIMESTAMP()), 0) AS age, \
         (SELECT COUNT(*) FROM reports AS other WHERE other.handled_at IS NULL \
         AND other.accused_id = reports.accused_id) AS against \
         FROM reports WHERE handled_at IS NULL AND id > ? ORDER BY id LIMIT ?",
    )
    .bind(after)
    .bind(most)
    .fetch_all(game)
    .await?;
    let reports = rows.iter().map(|row| {
        let accused = match row.try_get_raw("accused_id")?.is_null() {
            true => None,
            false => Some(number(row, "accused_id")?),
        };
        Ok(Waiting {
            number: number(row, "id")?,
            age: number(row, "age")?,
            against: number(row, "against")?,
            report: Report {
                kind: number(row, "kind")?,
                reason: number(row, "reason")?,
                reporter: (number(row, "reporter_id")?, row.try_get("reporter_name")?),
                accused,
                accused_name: row.try_get("accused_name")?,
                words: row.try_get("words")?,
                comment: row.try_get("comment")?,
                translation: row.try_get("translation")?,
                position: Position::new(number(row, "x")?, number(row, "y")?, number(row, "z")?),
            },
        })
    });
    Ok((reports.collect::<Result<_, sqlx::Error>>()?, total))
}

/// Notes who was done with a report. False if someone had been before.
pub(crate) async fn settle(
    game: &MySqlPool,
    number: u32,
    by: (u32, String),
) -> Result<bool, sqlx::Error> {
    let done = sqlx::query(
        "UPDATE reports SET handled_at = UTC_TIMESTAMP(), handled_by_id = ?, \
         handled_by_name = ? WHERE id = ? AND handled_at IS NULL",
    )
    .bind(by.0)
    .bind(by.1)
    .bind(number)
    .execute(game)
    .await?;
    Ok(done.rows_affected() > 0)
}
