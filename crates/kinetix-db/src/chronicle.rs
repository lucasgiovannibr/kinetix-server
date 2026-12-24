// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What happened to characters and how they compare to each other.

use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredFall {
    pub at: u64,
    pub level: u32,
    pub by: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredVictim {
    pub at: u64,
    pub name: String,
    pub fair: bool,
}

/// The latest last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredChronicle {
    pub falls: Vec<StoredFall>,
    pub victims: Vec<StoredVictim>,
}

pub(crate) async fn read(
    connection: &mut MySqlConnection,
    character: u32,
) -> Result<StoredChronicle, sqlx::Error> {
    let falls: Vec<(u64, u32, String)> = sqlx::query_as(
        "SELECT fell_at, level, fell_by FROM character_falls WHERE character_id = ? \
         ORDER BY position",
    )
    .bind(character)
    .fetch_all(&mut *connection)
    .await?;
    let victims: Vec<(u64, String, bool)> = sqlx::query_as(
        "SELECT killed_at, name, fair <> 0 FROM character_victims WHERE character_id = ? \
         ORDER BY position",
    )
    .bind(character)
    .fetch_all(connection)
    .await?;
    let falls = falls.into_iter();
    let victims = victims.into_iter();
    Ok(StoredChronicle {
        falls: falls
            .map(|(at, level, by)| StoredFall { at, level, by })
            .collect(),
        victims: victims
            .map(|(at, name, fair)| StoredVictim { at, name, fair })
            .collect(),
    })
}

/// Writes what is not as in `before`.
pub(crate) async fn write(
    connection: &mut MySqlConnection,
    character: u32,
    now: &StoredChronicle,
    before: Option<&StoredChronicle>,
) -> Result<(), sqlx::Error> {
    if before.map_or(&[][..], |old| &old.falls) != now.falls {
        sqlx::query("DELETE FROM character_falls WHERE character_id = ?")
            .bind(character)
            .execute(&mut *connection)
            .await?;
        if !now.falls.is_empty() {
            let mut query = QueryBuilder::<MySql>::new(
                "INSERT INTO character_falls (character_id, position, fell_at, level, fell_by) ",
            );
            let falls: Vec<_> = (0_u16..).zip(&now.falls).collect();
            query.push_values(falls, |mut row, (position, fall)| {
                row.push_bind(character)
                    .push_bind(position)
                    .push_bind(fall.at)
                    .push_bind(fall.level)
                    .push_bind(cut(&fall.by, 255));
            });
            query.build().execute(&mut *connection).await?;
        }
    }
    if before.map_or(&[][..], |old| &old.victims) != now.victims {
        sqlx::query("DELETE FROM character_victims WHERE character_id = ?")
            .bind(character)
            .execute(&mut *connection)
            .await?;
        if !now.victims.is_empty() {
            let mut query = QueryBuilder::<MySql>::new(
                "INSERT INTO character_victims (character_id, position, killed_at, name, fair) ",
            );
            let victims: Vec<_> = (0_u16..).zip(&now.victims).collect();
            query.push_values(victims, |mut row, (position, victim)| {
                row.push_bind(character)
                    .push_bind(position)
                    .push_bind(victim.at)
                    .push_bind(cut(&victim.name, 64))
                    .push_bind(victim.fair);
            });
            query.build().execute(&mut *connection).await?;
        }
    }
    Ok(())
}

/// The beginning of a text, so that it always fits.
fn cut(text: &str, most: usize) -> String {
    text.chars().take(most).collect()
}

/// A character in a ranking.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ranked {
    pub character: u32,
    pub name: Box<str>,
    pub vocation: u8,
    pub experience: u64,
    pub points: u64,
}

/// What a ranking compares.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Measure {
    Experience,
    /// As in the table of skills: 0 magic, 1 fist and so on.
    Skill(u8),
    /// As in the table of scores.
    Score(u8),
}

/// The best characters, the first one first. Only these vocations, if any.
pub(crate) async fn best(
    pool: &MySqlPool,
    measure: Measure,
    vocations: &[u8],
    most: u32,
) -> Result<Vec<Ranked>, sqlx::Error> {
    let (points, joined, order) = match measure {
        Measure::Experience => ("c.experience", "", "c.experience DESC"),
        Measure::Skill(_) => (
            "CAST(it.level AS UNSIGNED)",
            "JOIN character_skills AS it ON it.character_id = c.id AND it.skill = ",
            "it.level DESC, it.tries DESC",
        ),
        Measure::Score(_) => (
            "it.points",
            "JOIN character_scores AS it ON it.character_id = c.id AND it.points > 0 \
             AND it.ranking = ",
            "it.points DESC",
        ),
    };
    let mut query = QueryBuilder::<MySql>::new("SELECT c.id, c.name, c.vocation, c.experience, ");
    query
        .push(points)
        .push(" FROM characters AS c ")
        .push(joined);
    if let Measure::Skill(number) | Measure::Score(number) = measure {
        query.push_bind(number);
    }
    query.push(" WHERE c.is_staff = 0");
    if !vocations.is_empty() {
        query.push(" AND c.vocation IN (");
        let mut list = query.separated(", ");
        for &vocation in vocations {
            list.push_bind(vocation);
        }
        query.push(")");
    }
    query.push(" ORDER BY ").push(order).push(", c.id LIMIT ");
    query.push_bind(most);
    type Row = (u32, String, u8, u64, u64);
    let rows: Vec<Row> = query.build_query_as().fetch_all(pool).await?;
    let rows = rows.into_iter();
    let ranked = rows.map(|(character, name, vocation, experience, points)| Ranked {
        character,
        name: name.into(),
        vocation,
        experience,
        points,
    });
    Ok(ranked.collect())
}
