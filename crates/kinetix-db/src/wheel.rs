// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The wheel of destiny of a character and its gems.

use sqlx::{MySql, MySqlConnection, QueryBuilder};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredWheel {
    /// One bit for each scroll read.
    pub scrolls: u8,
    /// Whether it got the first gems.
    pub began: bool,
    /// Seconds of fighting until the gift of life works again.
    pub gift_left: u32,
    /// Slices with points, from 1 on, in order.
    pub points: Vec<(u8, u16)>,
    /// In the order of their numbers.
    pub gems: Vec<StoredGem>,
    /// Mods with a grade: whether they are supreme, their number and it.
    pub grades: Vec<(u8, u8, u8)>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct StoredGem {
    pub number: u16,
    pub quality: u8,
    pub first_mod: u8,
    pub second_mod: u8,
    pub supreme_mod: u8,
    pub is_locked: u8,
    /// From 1 on; zero for none.
    pub vessel: u8,
}

/// Reads what is in its own tables.
pub async fn read(
    wheel: &mut StoredWheel,
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<(), sqlx::Error> {
    wheel.points = sqlx::query_as(
        "SELECT slice, points FROM character_wheel WHERE character_id = ? ORDER BY slice",
    )
    .bind(id)
    .fetch_all(&mut *connection)
    .await?;
    wheel.gems = sqlx::query_as(
        "SELECT number, quality, first_mod, second_mod, supreme_mod, is_locked, vessel \
         FROM character_gems WHERE character_id = ? ORDER BY number",
    )
    .bind(id)
    .fetch_all(&mut *connection)
    .await?;
    wheel.grades = sqlx::query_as(
        "SELECT is_supreme, number, grade FROM character_mods WHERE character_id = ? \
         ORDER BY is_supreme, number",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    Ok(())
}

/// Writes what is not as before.
pub async fn write(
    wheel: &StoredWheel,
    before: Option<&StoredWheel>,
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<(), sqlx::Error> {
    let nothing = StoredWheel::default();
    let before = before.unwrap_or(&nothing);
    if before.points != wheel.points {
        sqlx::query("DELETE FROM character_wheel WHERE character_id = ?")
            .bind(id)
            .execute(&mut *connection)
            .await?;
        if !wheel.points.is_empty() {
            let mut query = QueryBuilder::<MySql>::new(
                "INSERT INTO character_wheel (character_id, slice, points) ",
            );
            query.push_values(&wheel.points, |mut row, &(slice, points)| {
                row.push_bind(id).push_bind(slice).push_bind(points);
            });
            query.build().execute(&mut *connection).await?;
        }
    }
    write_gems(&wheel.gems, &before.gems, connection, id).await?;
    let grades = wheel.grades.iter();
    let grades: Vec<_> = grades.filter(|it| !before.grades.contains(it)).collect();
    if !grades.is_empty() {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO character_mods (character_id, is_supreme, number, grade) ",
        );
        query.push_values(grades, |mut row, &(supreme, number, grade)| {
            row.push_bind(id).push_bind(supreme);
            row.push_bind(number).push_bind(grade);
        });
        query.push(" AS new ON DUPLICATE KEY UPDATE grade = new.grade");
        query.build().execute(&mut *connection).await?;
    }
    Ok(())
}

async fn write_gems(
    now: &[StoredGem],
    before: &[StoredGem],
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<(), sqlx::Error> {
    let find = |list: &[StoredGem], number: u16| {
        let place = list.binary_search_by_key(&number, |gem| gem.number);
        place.ok().and_then(|place| list.get(place).copied())
    };
    let gone = before.iter().map(|gem| gem.number);
    let gone: Vec<_> = gone.filter(|&it| find(now, it).is_none()).collect();
    if !gone.is_empty() {
        let mut query =
            QueryBuilder::<MySql>::new("DELETE FROM character_gems WHERE character_id = ");
        query.push_bind(id).push(" AND number IN (");
        let mut numbers = query.separated(", ");
        for number in gone {
            numbers.push_bind(number);
        }
        query.push(")");
        query.build().execute(&mut *connection).await?;
    }
    let changed = now.iter();
    let changed: Vec<_> = changed
        .filter(|gem| find(before, gem.number).as_ref() != Some(*gem))
        .collect();
    if changed.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO character_gems (character_id, number, quality, first_mod, second_mod, \
         supreme_mod, is_locked, vessel) ",
    );
    query.push_values(changed, |mut row, gem| {
        row.push_bind(id).push_bind(gem.number);
        row.push_bind(gem.quality).push_bind(gem.first_mod);
        row.push_bind(gem.second_mod).push_bind(gem.supreme_mod);
        row.push_bind(gem.is_locked).push_bind(gem.vessel);
    });
    query.push(
        " AS new ON DUPLICATE KEY UPDATE quality = new.quality, first_mod = new.first_mod, \
         second_mod = new.second_mod, supreme_mod = new.supreme_mod, \
         is_locked = new.is_locked, vessel = new.vessel",
    );
    query.build().execute(connection).await?;
    Ok(())
}
