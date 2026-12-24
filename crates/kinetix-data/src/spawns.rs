// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Where monsters are born and NPCs stay, from the files the map editors write.

use std::{collections::HashMap, str::FromStr, sync::Arc};

use kinetix_core::{MAX_FLOOR, Position};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use thiserror::Error;

#[derive(Debug, Error)]
#[error("invalid spawns file at byte {position}: {reason}")]
pub struct SpawnsError {
    position: u64,
    reason: String,
}

/// One creature and where it is born, again and again.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Spawn {
    pub name: Arc<str>,
    pub position: Position,
    /// From one death to the next birth.
    pub seconds: u32,
}

/// Reads a spawns file: groups with a center, whose monsters are placed
/// relative to it.
///
/// # Errors
/// Fails on malformed XML or on a monster without a valid place.
pub fn read(text: &str) -> Result<Vec<Spawn>, SpawnsError> {
    let mut reader = Reader::from_str(text);
    let mut spawns = Vec::new();
    let mut names: HashMap<String, Arc<str>> = HashMap::new();
    let mut center = None;
    loop {
        let event = reader.read_event().map_err(|error| SpawnsError {
            position: reader.error_position(),
            reason: error.to_string(),
        })?;
        let tag = match &event {
            Event::Eof => {
                spawns.shrink_to_fit();
                return Ok(spawns);
            }
            Event::Start(tag) | Event::Empty(tag)
                if matches!(tag.name().as_ref(), "monster" | "npc") =>
            {
                tag
            }
            _ => continue,
        };
        read_tag(tag, &mut center, &mut names, &mut spawns).map_err(|reason| SpawnsError {
            position: reader.buffer_position(),
            reason,
        })?;
    }
}

fn read_tag(
    tag: &BytesStart<'_>,
    center: &mut Option<Position>,
    names: &mut HashMap<String, Arc<str>>,
    spawns: &mut Vec<Spawn>,
) -> Result<(), String> {
    /// When the file does not tell.
    const USUAL_SECONDS: u32 = 60;
    let mut values = HashMap::new();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        values.insert(
            attribute.key.as_ref().to_owned(),
            attribute.value.into_owned(),
        );
    }
    if values.contains_key("centerx") {
        let place = Position::new(
            number(&values, "centerx")?,
            number(&values, "centery")?,
            number(&values, "centerz")?,
        );
        if place.z > MAX_FLOOR {
            return Err("a group outside of the world".into());
        }
        *center = Some(place);
        return Ok(());
    }
    let center = center.ok_or("a monster outside of any group")?;
    let name = values.get("name").ok_or("a monster without a name")?;
    let position = center
        .offset(number(&values, "x")?, number(&values, "y")?, 0)
        .ok_or("a monster outside of the world")?;
    let seconds = match values.get("spawntime") {
        Some(_) => number(&values, "spawntime")?,
        None => USUAL_SECONDS,
    };
    let name = match names.get(name) {
        Some(known) => Arc::clone(known),
        None => {
            let shared: Arc<str> = name.as_str().into();
            names.insert(name.clone(), Arc::clone(&shared));
            shared
        }
    };
    spawns.push(Spawn {
        name,
        position,
        seconds: seconds.max(1),
    });
    Ok(())
}

fn number<T: FromStr>(values: &HashMap<String, String>, key: &str) -> Result<T, String> {
    let text = values.get(key).ok_or_else(|| format!("{key} is missing"))?;
    text.trim()
        .parse()
        .map_err(|_| format!("invalid {key}: {text:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn places_are_relative_to_the_group() {
        let file = r#"<?xml version="1.0"?><monsters>
            <monster centerx="100" centery="200" centerz="7" radius="2">
                <monster name="Rat" x="0" y="-1" z="7" spawntime="90"/>
                <monster name="Rat" x="2" y="1" z="7"/>
            </monster></monsters>"#;
        let spawns = read(file).unwrap();
        assert_eq!(spawns.len(), 2);
        assert_eq!(spawns[0].position, Position::new(100, 199, 7));
        assert_eq!((spawns[0].seconds, spawns[1].seconds), (90, 60));
        assert!(Arc::ptr_eq(&spawns[0].name, &spawns[1].name));
    }

    #[test]
    fn a_monster_without_a_place_is_an_error() {
        for file in [
            r#"<monsters><monster name="Rat" x="0" y="0"/></monsters>"#,
            r#"<monsters><monster centerx="1" centery="1" centerz="99"/></monsters>"#,
            r#"<monsters><monster centerx="1" centery="1" centerz="7"><monster name="Rat" x="-2" y="0"/></monster></monsters>"#,
        ] {
            assert!(read(file).is_err(), "{file}");
        }
    }
}
