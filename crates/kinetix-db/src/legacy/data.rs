// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts kept in the old database: numbered values and named ones,
//! these as Protocol Buffers.

use std::collections::BTreeSet;

use kinetix_core::Data;
use sqlx::MySqlPool;

use super::ImportError;

/// Names of all characters begin with this, followed by their number.
const CHARACTERS: &str = "player.";
/// What the old server noted about the updates of its own database.
const UPDATES: &str = "migrations.";

pub async fn of_character(old: &MySqlPool, id: u32) -> Result<Vec<(String, Data)>, ImportError> {
    let numbered: Vec<(u64, i64)> = sqlx::query_as(
        "SELECT CAST(`key` AS UNSIGNED), CAST(value AS SIGNED) FROM player_storage \
         WHERE player_id = ?",
    )
    .bind(id)
    .fetch_all(old)
    .await?;
    let mut data: Vec<_> = numbered
        .into_iter()
        .map(|(key, value)| (format!("storage.{key}"), Data::Whole(value)))
        .collect();
    let owner = format!("{CHARACTERS}{id}.");
    let named: Vec<(String, Vec<u8>)> =
        sqlx::query_as("SELECT key_name, value FROM kv_store WHERE key_name LIKE ?")
            .bind(format!("{owner}%"))
            .fetch_all(old)
            .await?;
    for (name, blob) in named {
        let short = name.strip_prefix(&owner).unwrap_or(&name).to_owned();
        data.push(named_value(short, &blob)?);
    }
    // Scripts of now keep these the same way.
    let spells: Vec<(String,)> =
        sqlx::query_as("SELECT name FROM player_spells WHERE player_id = ?")
            .bind(id)
            .fetch_all(old)
            .await?;
    let spells: BTreeSet<_> = spells
        .into_iter()
        .map(|(name,)| format!("spell.{}", name.to_lowercase()))
        .filter(|name| Data::is_name(name))
        .collect();
    data.extend(spells.into_iter().map(|name| (name, Data::Whole(1))));
    let points: Option<i64> = sqlx::query_scalar("SELECT task_points FROM players WHERE id = ?")
        .bind(id)
        .fetch_optional(old)
        .await?;
    if let Some(points) = points.filter(|&points| points > 0) {
        data.push(("task.points".to_owned(), Data::Whole(points)));
    }
    Ok(data)
}

pub async fn of_world(old: &MySqlPool) -> Result<Vec<(String, Data)>, ImportError> {
    let numbered: Vec<(String, String)> = sqlx::query_as("SELECT `key`, value FROM global_storage")
        .fetch_all(old)
        .await?;
    let mut data: Vec<_> = numbered
        .into_iter()
        .map(|(key, value)| {
            let value = value.parse().map_or(Data::Text(value), Data::Whole);
            (format!("storage.{key}"), value)
        })
        .collect();
    let named: Vec<(String, Vec<u8>)> = sqlx::query_as(
        "SELECT key_name, value FROM kv_store WHERE key_name NOT LIKE ? AND key_name NOT LIKE ?",
    )
    .bind(format!("{CHARACTERS}%"))
    .bind(format!("{UPDATES}%"))
    .fetch_all(old)
    .await?;
    for (name, blob) in named {
        data.push(named_value(name, &blob)?);
    }
    Ok(data)
}

fn named_value(name: String, blob: &[u8]) -> Result<(String, Data), ImportError> {
    match value(blob, Data::DEEPEST) {
        Some(value) if Data::is_name(&name) => Ok((name, value)),
        _ => Err(ImportError::DamagedData(name)),
    }
}

/// Reads a value: a message with a single field, whose number tells its kind.
fn value(blob: &[u8], deepest: usize) -> Option<Data> {
    let mut message = Message(blob);
    let (kind, field) = message.next()?;
    if !message.0.is_empty() {
        return None;
    }
    Some(match (kind, field) {
        (1, Field::Bytes(text)) => Data::Text(std::str::from_utf8(text).ok()?.to_owned()),
        // Negative numbers are stored with their sign extended to 64 bits.
        (2, Field::Number(number)) => Data::Whole(number.cast_signed()),
        (3, Field::Real(real)) if real.is_finite() => Data::Real(real),
        (4, Field::Bytes(list)) => {
            let deepest = deepest.checked_sub(1)?;
            let mut list = Message(list);
            let mut values = Vec::new();
            while !list.0.is_empty() {
                let (1, Field::Bytes(item)) = list.next()? else {
                    return None;
                };
                values.push(value(item, deepest)?);
            }
            Data::List(values)
        }
        (5, Field::Bytes(map)) => {
            let deepest = deepest.checked_sub(1)?;
            let mut map = Message(map);
            let mut values = std::collections::BTreeMap::new();
            while !map.0.is_empty() {
                let (1, Field::Bytes(entry)) = map.next()? else {
                    return None;
                };
                let mut entry = Message(entry);
                // An empty name is left out.
                let (mut name, mut kept) = ("", None);
                while !entry.0.is_empty() {
                    match entry.next()? {
                        (1, Field::Bytes(text)) => name = std::str::from_utf8(text).ok()?,
                        (2, Field::Bytes(item)) => kept = Some(value(item, deepest)?),
                        _ => return None,
                    }
                }
                values.insert(name.to_owned(), kept?);
            }
            Data::Map(values)
        }
        (6, Field::Number(flag)) => Data::Flag(flag != 0),
        _ => return None,
    })
}

enum Field<'a> {
    Number(u64),
    Real(f64),
    Bytes(&'a [u8]),
}

struct Message<'a>(&'a [u8]);

impl<'a> Message<'a> {
    /// The next field, with its number.
    fn next(&mut self) -> Option<(u64, Field<'a>)> {
        let tag = self.varint()?;
        let field = match tag & 7 {
            0 => Field::Number(self.varint()?),
            1 => {
                let (bytes, rest) = self.0.split_first_chunk()?;
                self.0 = rest;
                Field::Real(f64::from_le_bytes(*bytes))
            }
            2 => {
                let length = usize::try_from(self.varint()?).ok()?;
                let (bytes, rest) = self.0.split_at_checked(length)?;
                self.0 = rest;
                Field::Bytes(bytes)
            }
            _ => return None,
        };
        Some((tag >> 3, field))
    }

    fn varint(&mut self) -> Option<u64> {
        let mut number = 0;
        for shift in (0..64).step_by(7) {
            let (&byte, rest) = self.0.split_first()?;
            self.0 = rest;
            number |= u64::from(byte & 0x7F) << shift;
            if byte & 0x80 == 0 {
                return Some(number);
            }
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn reads_values_saved_by_canary() {
        let read = |blob: &[u8]| value(blob, Data::DEEPEST);
        assert_eq!(read(&[0x0A, 2, b'o', b'i']), Some(Data::Text("oi".into())));
        assert_eq!(read(&[0x10, 0x96, 0x01]), Some(Data::Whole(150)));
        let minus_one = [&[0x10][..], &[0xFF; 9], &[1]].concat();
        assert_eq!(read(&minus_one), Some(Data::Whole(-1)));
        assert_eq!(read(&[0x30, 1]), Some(Data::Flag(true)));
        let list = Data::List(vec![Data::Whole(1), Data::Flag(false)]);
        assert_eq!(
            read(&[0x22, 8, 0x0A, 2, 0x10, 1, 0x0A, 2, 0x30, 0]),
            Some(list)
        );
        let map = Data::Map([("a".into(), Data::Whole(7))].into());
        assert_eq!(
            read(&[0x2A, 9, 0x0A, 7, 0x0A, 1, b'a', 0x12, 2, 0x10, 7]),
            Some(map)
        );
        assert_eq!(read(&[]), None);
        assert_eq!(read(&[0x10, 1, 0x10, 2]), None);
    }

    proptest! {
        #[test]
        fn damaged_values_never_panic(blob in proptest::collection::vec(any::<u8>(), 0..60)) {
            let _ = value(&blob, Data::DEEPEST);
        }
    }
}
