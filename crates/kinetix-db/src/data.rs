// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts keep about characters and about the world.

use std::collections::HashMap;

use kinetix_core::Data;
use serde_json::{Number, Value};
use sqlx::{MySql, MySqlConnection, QueryBuilder};

use crate::character::invalid;

/// Rows written by one statement.
const BATCH: usize = 200;

/// New values by name; `None` for those that no longer exist.
pub type Changes = Vec<(String, Option<Data>)>;

/// Changes that wait to be written, the latest of each name.
pub type Pending = HashMap<String, Option<Data>>;

/// Whose the data is.
#[derive(Clone, Copy, Debug)]
pub enum Owner {
    World,
    Character(u32),
}

pub async fn read(
    connection: &mut MySqlConnection,
    owner: Owner,
) -> Result<Vec<(String, Data)>, sqlx::Error> {
    let rows: Vec<(String, Value)> = match owner {
        Owner::World => sqlx::query_as("SELECT name, value FROM world_data ORDER BY name"),
        Owner::Character(id) => sqlx::query_as(
            "SELECT name, value FROM character_data WHERE character_id = ? ORDER BY name",
        )
        .bind(id),
    }
    .fetch_all(connection)
    .await?;
    rows.into_iter()
        .map(|(name, value)| {
            let value = from_json(value).ok_or_else(|| invalid(&name, "unsupported value"))?;
            Ok((name, value))
        })
        .collect()
}

pub async fn write<'a>(
    connection: &mut MySqlConnection,
    owner: Owner,
    changes: impl Iterator<Item = (&'a String, Option<&'a Data>)>,
) -> Result<(), sqlx::Error> {
    let (kept, gone): (Vec<_>, Vec<_>) = changes.partition(|(_, value)| value.is_some());
    for batch in gone.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new(match owner {
            Owner::World => "DELETE FROM world_data WHERE ",
            Owner::Character(_) => "DELETE FROM character_data WHERE ",
        });
        if let Owner::Character(id) = owner {
            query.push("character_id = ").push_bind(id).push(" AND ");
        }
        query.push("name IN (");
        let mut list = query.separated(", ");
        for (name, _) in batch {
            list.push_bind(*name);
        }
        query.push(")").build().execute(&mut *connection).await?;
    }
    for batch in kept.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new(match owner {
            Owner::World => "INSERT INTO world_data (name, value) ",
            Owner::Character(_) => "INSERT INTO character_data (character_id, name, value) ",
        });
        query.push_values(batch, |mut row, (name, value)| {
            if let Owner::Character(id) = owner {
                row.push_bind(id);
            }
            row.push_bind(*name).push_bind(value.map(to_json));
        });
        query.push(" AS new ON DUPLICATE KEY UPDATE value = new.value");
        query.build().execute(&mut *connection).await?;
    }
    Ok(())
}

fn to_json(data: &Data) -> Value {
    match data {
        Data::Flag(flag) => Value::Bool(*flag),
        Data::Whole(number) => Value::Number((*number).into()),
        // Infinities never get in: neither scripts nor the import let them.
        Data::Real(real) => Number::from_f64(*real).map_or(Value::Null, Value::Number),
        Data::Text(text) => Value::String(text.clone()),
        Data::List(list) => Value::Array(list.iter().map(to_json).collect()),
        Data::Map(map) => map
            .iter()
            .map(|(name, value)| (name.clone(), to_json(value)))
            .collect(),
    }
}

fn from_json(json: Value) -> Option<Data> {
    Some(match json {
        Value::Null => return None,
        Value::Bool(flag) => Data::Flag(flag),
        Value::Number(number) => match number.as_i64() {
            Some(whole) => Data::Whole(whole),
            None if number.is_f64() => Data::Real(number.as_f64()?),
            None => return None,
        },
        Value::String(text) => Data::Text(text),
        Value::Array(list) => Data::List(list.into_iter().map(from_json).collect::<Option<_>>()?),
        Value::Object(map) => Data::Map(
            map.into_iter()
                .map(|(name, value)| Some((name, from_json(value)?)))
                .collect::<Option<_>>()?,
        ),
    })
}
