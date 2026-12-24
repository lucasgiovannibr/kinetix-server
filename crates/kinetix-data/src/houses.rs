// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The houses of the world, from the file the map editors write next to it.

use std::collections::HashMap;

use kinetix_core::{MAX_FLOOR, Position};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use thiserror::Error;

#[derive(Debug, Error)]
#[error("invalid houses file at byte {position}: {reason}")]
pub struct HousesError {
    position: u64,
    reason: String,
}

/// What does not change about a house.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HousePlan {
    /// The number the map gives its tiles.
    pub id: u32,
    /// The number the client knows it by; zero if it does not.
    pub client_id: u32,
    pub name: Box<str>,
    /// Right outside of its door.
    pub entry: Position,
    pub town: u32,
    /// In gold, for each month.
    pub rent: u32,
    pub size: u32,
    pub beds: u8,
    pub is_guildhall: bool,
}

/// Reads every house of a file.
///
/// # Errors
/// Fails on malformed XML, on a house without a number or place and on two
/// with the same number.
pub fn read(text: &str) -> Result<Vec<HousePlan>, HousesError> {
    let mut reader = Reader::from_str(text);
    let mut houses: Vec<HousePlan> = Vec::new();
    let mut known = std::collections::HashSet::new();
    loop {
        let event = reader.read_event().map_err(|error| HousesError {
            position: reader.error_position(),
            reason: error.to_string(),
        })?;
        let plan = match &event {
            Event::Eof => return Ok(houses),
            Event::Start(tag) | Event::Empty(tag) if tag.name().as_ref() == "house" => plan(tag),
            _ => continue,
        };
        let plan = plan.and_then(|plan| match known.insert(plan.id) {
            true => Ok(plan),
            false => Err(format!("house {} is there twice", plan.id)),
        });
        houses.push(plan.map_err(|reason| HousesError {
            position: reader.buffer_position(),
            reason,
        })?);
    }
}

fn plan(tag: &BytesStart<'_>) -> Result<HousePlan, String> {
    let mut values = HashMap::new();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|error| error.to_string())?;
        values.insert(attribute.key.as_ref().to_owned(), value.into_owned());
    }
    let number = |key: &str| match values.get(key) {
        None => Ok(None),
        Some(text) => match text.trim().parse::<u32>() {
            Ok(number) => Ok(Some(number)),
            Err(_) => Err(format!("invalid {key}: {text:?}")),
        },
    };
    let needed = |key: &str| number(key)?.ok_or_else(|| format!("{key} is missing"));
    let side = |key: &str| u16::try_from(needed(key)?).map_err(|_| format!("invalid {key}"));
    let floor = u8::try_from(needed("entryz")?).ok();
    let floor = floor.filter(|&floor| floor <= MAX_FLOOR);
    Ok(HousePlan {
        id: Some(needed("houseid")?)
            .filter(|&id| id != 0)
            .ok_or("a house with number zero")?,
        client_id: number("clientid")?.unwrap_or(0),
        name: values.get("name").map_or("", String::as_str).into(),
        entry: Position::new(
            side("entryx")?,
            side("entryy")?,
            floor.ok_or("no such floor")?,
        ),
        town: number("townid")?.unwrap_or(0),
        rent: number("rent")?.unwrap_or(0),
        size: number("size")?.unwrap_or(0),
        beds: u8::try_from(number("beds")?.unwrap_or(0)).unwrap_or(u8::MAX),
        is_guildhall: values
            .get("guildhall")
            .is_some_and(|text| matches!(text.as_str(), "true" | "1")),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOUSE: &str = r#"<house name="Ab&apos;Dendriel Hall" houseid="7" entryx="100"
        entryy="200" entryz="7" rent="250000" guildhall="true" townid="5" size="326"
        clientid="40111" beds="10" />"#;

    #[test]
    fn reads_a_house() {
        let houses = read(&format!("<houses>{HOUSE}</houses>")).unwrap();
        let expected = HousePlan {
            id: 7,
            client_id: 40111,
            name: "Ab'Dendriel Hall".into(),
            entry: Position::new(100, 200, 7),
            town: 5,
            rent: 250_000,
            size: 326,
            beds: 10,
            is_guildhall: true,
        };
        assert_eq!(houses, [expected]);
    }

    #[test]
    fn refuses_what_would_mix_houses_up() {
        for file in [
            format!("<houses>{HOUSE}{HOUSE}</houses>"),
            HOUSE.replace("houseid=\"7\"", "houseid=\"0\""),
            HOUSE.replace("entryz=\"7\"", "entryz=\"70\""),
            HOUSE.replace("entryx=\"100\"", ""),
        ] {
            assert!(read(&file).is_err(), "{file}");
        }
    }
}
