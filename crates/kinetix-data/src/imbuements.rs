// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Powers that players put on their equipment for a while.

use std::{collections::HashMap, str::FromStr};

use kinetix_core::Element;
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use thiserror::Error;

use crate::gear::{FightSkill, Gear};

#[derive(Debug, Error)]
#[error("invalid list of imbuements at byte {position}: {reason}")]
pub struct ImbuementsError {
    position: u64,
    reason: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Imbuement {
    /// Its place in the list, from 1. Items keep it, so the order of the file
    /// cannot change.
    pub number: u16,
    /// With its strength, as "Powerful Strike".
    pub name: Box<str>,
    pub description: Box<str>,
    /// From 1, the weakest, to 3.
    pub strength: u8,
    pub category: u8,
    pub icon: u16,
    pub premium: bool,
    /// What a player has to have done to know it; zero for nothing.
    pub storage: u32,
    /// Types it is made of, with how many of each.
    pub parts: Vec<(u16, u16)>,
    /// The scroll that holds it; zero for none.
    pub scroll: u16,
    pub price: u32,
    pub removal_price: u32,
    /// How long it lasts.
    pub seconds: u32,
    /// Runs out all the time it is worn, and not only in fights.
    pub always_runs: bool,
    /// What it does as a piece of equipment would.
    pub gear: Gear,
    /// How much of the physical damage of a weapon turns into an element, in
    /// a hundred.
    pub turns: Option<(Element, u8)>,
    /// More weight, in a hundred.
    pub capacity: u8,
    /// How often it keeps a paralysis away, in a hundred.
    pub deflects: u8,
}

/// The name an item type gives to each category it takes.
const CATEGORIES: [(&str, u8); 22] = [
    ("elemental damage", 0),
    ("life leech", 1),
    ("mana leech", 2),
    ("critical hit", 3),
    ("elemental protection death", 4),
    ("elemental protection earth", 5),
    ("elemental protection fire", 6),
    ("elemental protection ice", 7),
    ("elemental protection energy", 8),
    ("elemental protection holy", 9),
    ("increase speed", 10),
    ("skillboost axe", 11),
    ("skillboost sword", 12),
    ("skillboost club", 13),
    ("skillboost shielding", 14),
    ("skillboost distance", 15),
    ("skillboost magic level", 16),
    ("increase capacity", 17),
    ("skillboost fist", 18),
    ("paralysis deflection", 19),
    ("paralysis removal", 19),
    ("vibrancy", 19),
];

pub(crate) fn category(name: &str) -> Option<u8> {
    let mut known = CATEGORIES.iter();
    known.find(|(known, _)| *known == name).map(|&(_, it)| it)
}

type Values = HashMap<String, String>;

/// What all imbuements of a strength have in common.
struct Base {
    name: String,
    price: u32,
    removal_price: u32,
    seconds: u32,
}

/// Reads the list.
///
/// # Errors
/// Fails on malformed XML and on an imbuement that cannot be understood.
pub fn read(text: &str) -> Result<Vec<Imbuement>, ImbuementsError> {
    let mut reader = Reader::from_str(text);
    let (mut bases, mut always) = (HashMap::new(), HashMap::new());
    let mut list: Vec<Imbuement> = Vec::new();
    loop {
        let event = reader.read_event().map_err(|error| ImbuementsError {
            position: reader.error_position(),
            reason: error.to_string(),
        })?;
        let (Event::Start(tag) | Event::Empty(tag)) = &event else {
            if matches!(event, Event::Eof) {
                return Ok(list);
            }
            continue;
        };
        let done = values(tag).and_then(|values| match tag.name().as_ref() {
            "base" => {
                bases.insert(number::<u8>(&values, "id")?, base(&values)?);
                Ok(())
            }
            "category" => {
                let runs = values.get("agressive").is_some_and(|it| it == "0");
                always.insert(number::<u8>(&values, "id")?, runs);
                Ok(())
            }
            "imbuement" => {
                let place = u16::try_from(list.len() + 1).map_err(|error| error.to_string())?;
                list.push(imbuement(place, &values, &bases, &always)?);
                Ok(())
            }
            "attribute" => {
                let last = list.last_mut().ok_or("something about no imbuement")?;
                attribute(last, &values)
            }
            _ => Ok(()),
        });
        done.map_err(|reason| ImbuementsError {
            position: reader.buffer_position(),
            reason,
        })?;
    }
}

fn values(tag: &BytesStart<'_>) -> Result<Values, String> {
    let values = tag.attributes().map(|attribute| {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let name = attribute.key.as_ref().to_lowercase();
        Ok((name, attribute.value.into_owned()))
    });
    values.collect()
}

fn text<'a>(values: &'a Values, key: &str) -> Result<&'a str, String> {
    let text = values.get(key).ok_or_else(|| format!("{key} is missing"))?;
    Ok(text.trim())
}

fn number<T: FromStr>(values: &Values, key: &str) -> Result<T, String> {
    let text = text(values, key)?;
    text.parse().map_err(|_| format!("invalid {key}: {text:?}"))
}

fn base(values: &Values) -> Result<Base, String> {
    Ok(Base {
        name: text(values, "name")?.to_owned(),
        price: number(values, "price")?,
        removal_price: number(values, "removecost")?,
        seconds: number(values, "duration")?,
    })
}

fn imbuement(
    place: u16,
    values: &Values,
    bases: &HashMap<u8, Base>,
    always: &HashMap<u8, bool>,
) -> Result<Imbuement, String> {
    let strength = number(values, "base")?;
    let base = bases.get(&strength).ok_or("an unknown strength")?;
    let category = number(values, "category")?;
    Ok(Imbuement {
        number: place,
        name: format!("{} {}", base.name, text(values, "name")?).into(),
        strength,
        category,
        icon: number(values, "iconid")?,
        premium: values.get("premium").is_some_and(|it| it != "0"),
        storage: match values.get("storage") {
            Some(_) => number(values, "storage")?,
            None => 0,
        },
        price: base.price,
        removal_price: base.removal_price,
        seconds: base.seconds,
        always_runs: *always.get(&category).ok_or("an unknown category")?,
        ..Imbuement::default()
    })
}

fn attribute(imbuement: &mut Imbuement, values: &Values) -> Result<(), String> {
    match text(values, "key")? {
        "description" => imbuement.description = text(values, "value")?.into(),
        "scroll" => imbuement.scroll = number(values, "value")?,
        "item" => {
            let part = number(values, "value")?;
            imbuement.parts.push((part, number(values, "count")?));
        }
        "effect" => effect(imbuement, values)?,
        other => return Err(format!("nothing is known about {other:?}")),
    }
    Ok(())
}

fn effect(imbuement: &mut Imbuement, values: &Values) -> Result<(), String> {
    let element = || {
        let name = text(values, "combat")?;
        Element::named(name).ok_or_else(|| format!("unknown element {name:?}"))
    };
    let gear = &mut imbuement.gear;
    match text(values, "type")? {
        "damage" => {
            let percent: u8 = number(values, "value")?;
            imbuement.turns = Some((element()?, percent.min(100)));
        }
        "reduction" => gear.resistances.set(element()?, number(values, "value")?),
        "speed" => gear.speed = number(values, "value")?,
        "capacity" => imbuement.capacity = number(values, "value")?,
        "paralysis" => imbuement.deflects = number(values, "chance")?,
        "skill" => {
            let skill = match text(values, "value")? {
                "magicpoints" => {
                    gear.magic = number(values, "bonus")?;
                    return Ok(());
                }
                "critical" => {
                    gear.edge.critical_damage = number(values, "bonus")?;
                    gear.edge.critical_chance = number(values, "chance")?;
                    return Ok(());
                }
                "lifeleech" => {
                    gear.edge.life_leech = number(values, "bonus")?;
                    return Ok(());
                }
                "manaleech" => {
                    gear.edge.mana_leech = number(values, "bonus")?;
                    return Ok(());
                }
                "fist" => FightSkill::Fist,
                "club" => FightSkill::Club,
                "sword" => FightSkill::Sword,
                "axe" => FightSkill::Axe,
                "distance" => FightSkill::Distance,
                "shield" => FightSkill::Shielding,
                other => return Err(format!("unknown skill {other:?}")),
            };
            if let Some(level) = gear.skills.get_mut(skill as usize) {
                *level = number(values, "bonus")?;
            }
        }
        other => return Err(format!("unknown effect {other:?}")),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const START: &str = r#"<imbuements>
        <base id="3" name="Powerful" price="200000" removecost="15000" duration="72000"/>
        <category id="0" name="Elemental Damage" agressive="1"/>
        <category id="3" name="Critical Hit" agressive="1"/>
        <category id="10" name="Increase Speed" agressive="0"/>"#;

    #[test]
    fn reads_what_each_one_does() {
        let text = format!(
            r#"{START}
            <imbuement name="Scorch" base="3" category="0" iconid="13" premium="1" storage="7">
                <attribute key="description" value="Hot."/>
                <attribute key="effect" type="damage" combat="fire" value="50"/>
                <attribute key="item" value="9636" count="25"/>
                <attribute key="scroll" value="51459"/>
            </imbuement>
            <imbuement name="Strike" base="3" category="3" iconid="1" premium="1">
                <attribute key="effect" type="skill" value="critical" bonus="4000" chance="500"/>
            </imbuement>
            <imbuement name="Swiftness" base="3" category="10" iconid="2" premium="1">
                <attribute key="effect" type="speed" value="30"/>
            </imbuement></imbuements>"#
        );
        let [scorch, strike, swiftness] = &read(&text).unwrap()[..] else {
            panic!("there are three")
        };
        assert_eq!((scorch.number, &*scorch.name), (1, "Powerful Scorch"));
        assert_eq!(scorch.turns, Some((Element::Fire, 50)));
        assert_eq!(
            (&scorch.parts[..], scorch.scroll),
            (&[(9636, 25)][..], 51_459)
        );
        assert_eq!((scorch.price, scorch.storage), (200_000, 7));
        assert!(!scorch.always_runs && scorch.premium);
        assert_eq!(strike.gear.edge.critical_damage, 4_000);
        assert_eq!(strike.gear.edge.critical_chance, 500);
        assert!(swiftness.always_runs && swiftness.gear.speed == 30);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        for wrong in [
            r#"<imbuement name="A" base="9" category="0" iconid="1"/>"#,
            r#"<imbuement name="A" base="3" category="0" iconid="1">
                <attribute key="effect" type="luck" value="1"/></imbuement>"#,
        ] {
            assert!(read(&format!("{START}{wrong}</imbuements>")).is_err());
        }
    }
}
