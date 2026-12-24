// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::{Attribute, Attributes, ItemPlace, Position, StoredItem};
use serde_json::{Map, Number, Value};
use sqlx::{Row, mysql::MySqlRow};

use crate::character::{invalid, number};

pub const COLUMNS: &str = "id, character_id, house_id, container_id, kept_in, position, type_id, count, attributes, x, y, z";

/// Reads an item and its position.
pub fn item_from(row: &MySqlRow) -> Result<(StoredItem, i32), sqlx::Error> {
    let position: i32 = number(row, "position")?;
    let container = row.try_get::<Option<u64>, _>("container_id")?;
    let on_floor = row.try_get::<Option<u8>, _>("z")?.is_some();
    let place = match (container, row.try_get::<Option<u8>, _>("kept_in")?) {
        _ if on_floor => ItemPlace::Tile(Position::new(
            number(row, "x")?,
            number(row, "y")?,
            number(row, "z")?,
        )),
        (Some(container), _) => ItemPlace::Inside(container),
        (None, Some(kept)) => ItemPlace::Kept(kept),
        (None, None) => ItemPlace::Body(
            u8::try_from(position).map_err(|_| invalid("position", "not a body slot"))?,
        ),
    };
    let attributes = match row.try_get::<Option<Value>, _>("attributes")? {
        Some(json) => Some(Box::new(
            attributes_from(json).ok_or_else(|| invalid("attributes", "unsupported value"))?,
        )),
        None => None,
    };
    let item = StoredItem {
        id: number(row, "id")?,
        place,
        type_id: number(row, "type_id")?,
        count: number(row, "count")?,
        attributes,
    };
    Ok((item, position))
}

pub fn attributes_to_json(attributes: &Attributes) -> Value {
    let entries = attributes.iter().map(|(name, value)| {
        let value = match value {
            Attribute::Flag(flag) => Value::Bool(*flag),
            Attribute::Number(number) => Value::Number((*number).into()),
            // Infinities never get in: neither JSON nor the import has them.
            Attribute::Real(real) => Number::from_f64(*real).map_or(Value::Null, Value::Number),
            Attribute::Text(text) => Value::String(text.to_string()),
        };
        (name.to_owned(), value)
    });
    Value::Object(entries.collect::<Map<_, _>>())
}

fn attributes_from(json: Value) -> Option<Attributes> {
    let Value::Object(entries) = json else {
        return None;
    };
    let mut attributes = Attributes::default();
    for (name, value) in entries {
        let value = match value {
            Value::Bool(flag) => Attribute::Flag(flag),
            Value::Number(number) => match number.as_i64() {
                Some(whole) => Attribute::Number(whole),
                None if number.is_f64() => Attribute::Real(number.as_f64()?),
                None => return None,
            },
            Value::String(text) => Attribute::Text(text.into()),
            _ => return None,
        };
        attributes.set(name, value);
    }
    Some(attributes)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attributes_survive_json() {
        let mut attributes = Attributes::default();
        attributes.set("text", Attribute::Text("Olá \"mundo\"\n".into()));
        attributes.set("duration", Attribute::Number(-5));
        attributes.set("custom.half", Attribute::Real(0.5));
        attributes.set("custom.two", Attribute::Real(2.0));
        attributes.set("custom.seen", Attribute::Flag(true));
        let text = attributes_to_json(&attributes).to_string();
        let back = attributes_from(serde_json::from_str(&text).unwrap());
        assert_eq!(back, Some(attributes));
    }
}
