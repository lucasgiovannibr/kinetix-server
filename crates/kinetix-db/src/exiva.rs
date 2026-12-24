// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Who may find a character with a spell.

use sqlx::{MySql, MySqlConnection, QueryBuilder};

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StoredExiva {
    /// One bit each: everyone, own guild, party, friends, listed characters
    /// and listed guilds.
    pub allowed: u8,
    pub characters: Vec<(u32, String)>,
    pub guilds: Vec<(u32, String)>,
}

impl Default for StoredExiva {
    fn default() -> Self {
        Self {
            allowed: 0b11_1110,
            characters: Vec::new(),
            guilds: Vec::new(),
        }
    }
}

pub(crate) async fn read(
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<StoredExiva, sqlx::Error> {
    let allowed = sqlx::query_scalar("SELECT allowed FROM character_exiva WHERE character_id = ?")
        .bind(id)
        .fetch_optional(&mut *connection)
        .await?;
    let Some(allowed) = allowed else {
        return Ok(StoredExiva::default());
    };
    // The name each has now, if it is known here.
    let names: Vec<(u8, u32, String)> = sqlx::query_as(
        "SELECT listed.kind, listed.number, COALESCE(characters.name, guilds.name, listed.name) \
         FROM character_exiva_names AS listed \
         LEFT JOIN characters ON listed.kind = 0 AND characters.id = listed.number \
         LEFT JOIN guilds ON listed.kind = 1 AND guilds.id = listed.number \
         WHERE listed.character_id = ? ORDER BY listed.kind, listed.number",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    let of = |kind| {
        let names = names.iter().filter(move |it| it.0 == kind);
        names.map(|(_, number, name)| (*number, name.clone()))
    };
    Ok(StoredExiva {
        allowed,
        characters: of(0).collect(),
        guilds: of(1).collect(),
    })
}

/// Puts these rules in the place of what a character had.
pub(crate) async fn write(
    connection: &mut MySqlConnection,
    id: u32,
    exiva: &StoredExiva,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM character_exiva WHERE character_id = ?")
        .bind(id)
        .execute(&mut *connection)
        .await?;
    if *exiva == StoredExiva::default() {
        return Ok(());
    }
    sqlx::query("INSERT INTO character_exiva (character_id, allowed) VALUES (?, ?)")
        .bind(id)
        .bind(exiva.allowed)
        .execute(&mut *connection)
        .await?;
    let characters = exiva.characters.iter().map(|it| (0_u8, it));
    let names: Vec<_> = characters
        .chain(exiva.guilds.iter().map(|it| (1, it)))
        .collect();
    if names.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO character_exiva_names (character_id, kind, number, name) ",
    );
    query.push_values(names, |mut row, (kind, (number, name))| {
        row.push_bind(id)
            .push_bind(kind)
            .push_bind(*number)
            .push_bind(name.clone());
    });
    query.build().execute(connection).await?;
    Ok(())
}
