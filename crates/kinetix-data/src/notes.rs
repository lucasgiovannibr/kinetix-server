// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What is only told about a type to whoever looks at it, or asks the market.

use crate::items::parse;

/// Makes a spell better while something is worn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Augment {
    /// In lower case.
    pub spell: Box<str>,
    /// What gets better, such as "base damage".
    pub what: Box<str>,
    /// Hundredths, or milliseconds for "cooldown". Nothing when only the name
    /// is told.
    pub amount: Option<i32>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Notes {
    pub description: Box<str>,
    /// Words of a rune.
    pub spell: Box<str>,
    /// Who can use it, as "knights and paladins".
    pub wielders: Box<str>,
    /// How many imbuements it takes, and the strongest of each category.
    pub imbuements: u8,
    pub imbuable: Vec<(u8, u8)>,
    pub mantra: u16,
    /// In a hundred.
    pub cleave: i16,
    pub reflect: u16,
    /// Damage and the distance it happens at.
    pub perfect_shot: (u16, u8),
    /// Flat and in a hundred.
    pub magic_shield: (u16, u8),
    pub shows_charges: bool,
    pub shows_duration: bool,
    /// Tells what it does even without any armor.
    pub shows_all: bool,
    /// The text on it is read by looking.
    pub readable: bool,
    /// What a machete or a scythe turns it into.
    pub destroyed: u16,
    /// What turning it makes of it; zero for what does not turn.
    pub rotates: u16,
    /// What a ring does, as "invisibility".
    pub power: &'static str,
    pub augments: Vec<Augment>,
    /// What an empty vial used on it is filled with; zero for nothing.
    pub fluid: u8,
    /// Part of a creature, taken from its corpse.
    pub product: bool,
}

/// All that spells can get from items.
const AUGMENTS: [&str; 7] = [
    "base damage",
    "base healing",
    "cooldown",
    "life leech",
    "mana leech",
    "critical extra damage",
    "critical hit chance",
];

/// The number of a fluid, as clients and scripts know it.
fn fluid(name: &str) -> Result<u8, String> {
    const FLUIDS: [&str; 20] = [
        "water",
        "wine",
        "beer",
        "mud",
        "blood",
        "slime",
        "oil",
        "urine",
        "milk",
        "mana",
        "life",
        "lemonade",
        "rum",
        "fruitjuice",
        "coconutmilk",
        "mead",
        "tea",
        "ink",
        "candy",
        "chocolate",
    ];
    let name = name.trim().to_ascii_lowercase();
    let mut fluids = (1..).zip(FLUIDS);
    let known = fluids.find(|&(_, fluid)| fluid == name);
    known
        .map(|(number, _)| number)
        .ok_or_else(|| format!("there is no fluid '{name}'"))
}

impl Notes {
    /// Takes one line of `items.xml`, with its key in lower case.
    pub(crate) fn read(&mut self, key: &str, value: &str) -> Result<(), String> {
        let is_set = || !matches!(value.trim(), "" | "0" | "false");
        match key {
            "description" => self.description = value.trim().into(),
            "runespellname" => self.spell = value.trim().into(),
            "vocation" => self.wielders = wielders(value).into(),
            "imbuementslot" => self.imbuements = parse(value)?,
            "primarytype" => {
                self.product = value.trim().eq_ignore_ascii_case("creature products");
            }
            "fluidsource" => self.fluid = fluid(value)?,
            "rotateto" => self.rotates = parse(value)?,
            "destroyto" => self.destroyed = parse(value)?,
            "mantra" => self.mantra = parse(value)?,
            "cleavepercent" => self.cleave = parse(value)?,
            "reflectdamage" => self.reflect = parse(value)?,
            "perfectshotdamage" => self.perfect_shot.0 = parse(value)?,
            "perfectshotrange" => self.perfect_shot.1 = parse(value)?,
            "magicshieldcapacityflat" => self.magic_shield.0 = parse(value)?,
            "magicshieldcapacitypercent" => self.magic_shield.1 = parse(value)?,
            "showcharges" => self.shows_charges = is_set(),
            "showduration" => self.shows_duration = is_set(),
            "showattributes" => self.shows_all = is_set(),
            "allowdistread" => self.readable = is_set(),
            "suppressdrunk" if is_set() => self.power = "hard drinking",
            "invisible" if is_set() => self.power = "invisibility",
            "manashield" if is_set() => self.power = "mana shield",
            "healthgain" | "managain" => self.power = "faster regeneration",
            // The amount comes in a line of its own, after the spell.
            "value" => {
                if let Some(last) = self.augments.last_mut().filter(|it| it.amount.is_none()) {
                    last.amount = Some(parse(value)?);
                }
            }
            _ if crate::imbuements::category(key).is_some() => {
                self.imbuable
                    .extend(crate::imbuements::category(key).zip(parse(value).ok()));
            }
            _ if AUGMENTS.contains(&value) => self.augments.push(Augment {
                spell: key.into(),
                what: value.into(),
                amount: None,
            }),
            _ => {}
        }
        Ok(())
    }
}

/// "Knight;true, Paladin;true, Elite Knight" as "knights and paladins".
fn wielders(value: &str) -> String {
    let shown = value.split(',').filter_map(|part| {
        let (name, shows) = part.split_once(';')?;
        (shows.trim() == "true").then(|| name.trim().to_ascii_lowercase())
    });
    let mut names: Vec<_> = shown
        .map(|name| match name.as_str() {
            "none" => "players without vocations".to_owned(),
            _ => format!("{name}s"),
        })
        .collect();
    let last = names.pop().unwrap_or_default();
    if names.is_empty() {
        last
    } else {
        format!("{} and {last}", names.join(", "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_wields_is_told_once() {
        let text = "Sorcerer;true, Druid;true, Master Sorcerer, Elder Druid";
        assert_eq!(wielders(text), "sorcerers and druids");
        assert_eq!(wielders("Knight;true, Elite Knight"), "knights");
        assert_eq!(wielders("a;true,b;true,c;true"), "as, bs and cs");
        assert_eq!(wielders("Knight"), "");
    }

    #[test]
    fn augments_come_in_two_lines() {
        let mut notes = Notes::default();
        let lines = [
            ("augments", "1"),
            ("fierce berserk", "base damage"),
            ("value", "4"),
            ("value", "9"),
        ];
        for (key, value) in lines {
            notes.read(key, value).unwrap();
        }
        assert_eq!(notes.augments.len(), 1);
        assert_eq!(notes.augments[0].amount, Some(4));
        assert!(notes.read("mantra", "x").is_err());
    }
}
