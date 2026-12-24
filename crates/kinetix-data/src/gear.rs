// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What items do in a fight, for the few types that do anything.

use kinetix_core::{Element, Resistances};

/// What a weapon is and which rules it follows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Arm {
    #[default]
    None,
    /// Hits who is beside, with this skill.
    Melee(FightSkill),
    /// Shoots ammunition of this kind.
    Launcher(Ammunition),
    /// Is itself thrown.
    Thrown,
    Ammunition(Ammunition),
    /// Spends mana.
    Wand,
    Shield,
    Spellbook,
}

/// Skills by their place among those of a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum FightSkill {
    Fist = 0,
    Club = 1,
    Sword = 2,
    Axe = 3,
    Distance = 4,
    Shielding = 5,
    Fishing = 6,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Ammunition {
    Arrow,
    Bolt,
}

/// Which vocations may use something, one bit for each number.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Vocations(pub u16);

impl Vocations {
    /// Nobody chosen means that everyone may.
    #[must_use]
    pub fn allow(self, vocation: u8) -> bool {
        self.0 == 0 || 1_u16.checked_shl(vocation.into()).unwrap_or(0) & self.0 != 0
    }

    pub fn add(&mut self, vocation: u8) {
        self.0 |= 1_u16.checked_shl(vocation.into()).unwrap_or(0);
    }

    /// Reads "Knight;true, Elite Knight"; what follows `;` is only for the
    /// text shown.
    pub(crate) fn parse(text: &str) -> Result<Self, String> {
        let mut vocations = Self::default();
        for part in text.split(',') {
            let name = part.split(';').next().unwrap_or_default().trim();
            let number = Self::numbered(name).ok_or_else(|| format!("no vocation {name:?}"))?;
            vocations.add(number);
        }
        Ok(vocations)
    }

    /// Number of a vocation from its name.
    #[must_use]
    pub fn numbered(name: &str) -> Option<u8> {
        const NAMES: [&str; 11] = [
            "none",
            "sorcerer",
            "druid",
            "paladin",
            "knight",
            "master sorcerer",
            "elder druid",
            "royal paladin",
            "elite knight",
            "monk",
            "exalted monk",
        ];
        (0..)
            .zip(NAMES)
            .find(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(number, _)| number)
    }
}

/// The damage of a field for whoever walks into it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Burn {
    pub element: Element,
    /// Of each time, or the sum of all when it fades away.
    pub damage: u16,
    /// Zero when it fades away.
    pub times: u16,
    pub every_ms: u32,
    pub first: u16,
}

/// What makes blows better, in hundredths of a percent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(default)]
pub struct Edge {
    pub critical_chance: u16,
    pub critical_damage: u16,
    pub life_leech: u16,
    pub mana_leech: u16,
}

impl Edge {
    pub fn add(&mut self, more: Self) {
        for (whole, extra) in [
            (&mut self.critical_chance, more.critical_chance),
            (&mut self.critical_damage, more.critical_damage),
            (&mut self.life_leech, more.life_leech),
            (&mut self.mana_leech, more.mana_leech),
        ] {
            *whole = whole.saturating_add(extra);
        }
    }
}

/// What something gives for as long as it is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gift {
    Invisibility,
    /// Mana takes the damage in the place of health.
    ManaShield,
    /// Drinks have no effect.
    Sobriety,
    /// Breathes under water.
    Breath,
}

/// Health or mana that comes back while something is worn.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Regain {
    pub amount: u32,
    pub every_ms: u32,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gear {
    pub arm: Arm,
    pub attack: u16,
    pub defense: u16,
    pub extra_defense: i16,
    pub armor: u16,
    /// Attack of another element, besides `attack`.
    pub element: Option<(Element, u16)>,
    /// Tiles; zero when nothing says it.
    pub range: u8,
    pub hit_chance: i8,
    pub max_hit_chance: u8,
    pub missile: u16,
    /// Of wands, least and most.
    pub damage: (u16, u16),
    pub mana: u16,
    /// In a hundred, for what is thrown.
    pub break_chance: u8,
    pub level: u16,
    pub magic_level: u16,
    pub vocations: Vocations,
    /// Whoever lacks the level still uses it, at half strength.
    pub unproperly: bool,
    pub resistances: Resistances,
    pub skills: [i8; 7],
    pub magic: i8,
    /// Magic levels that count only for one element, or for healing.
    pub element_magic: Resistances,
    pub edge: Edge,
    /// The element monks give to their spells with it.
    pub bond: Option<Element>,
    pub speed: i16,
    pub gifts: Vec<Gift>,
    pub health: Regain,
    pub mana_back: Regain,
    /// Hundredths of the fire on the ground that do nothing.
    pub fireproof: u8,
    pub burn: Option<Burn>,
}

impl Gear {
    /// Takes one line of `items.xml`. False if it is about something else.
    pub(crate) fn read(&mut self, key: &str, value: &str) -> Result<bool, String> {
        use crate::items::parse;
        let value = value.trim().to_ascii_lowercase();
        let skill = |skill: FightSkill| skill as usize;
        match key {
            "weapontype" => {
                self.arm = match value.as_str() {
                    "sword" => Arm::Melee(FightSkill::Sword),
                    "club" => Arm::Melee(FightSkill::Club),
                    "axe" => Arm::Melee(FightSkill::Axe),
                    "fist" => Arm::Melee(FightSkill::Fist),
                    "wand" => Arm::Wand,
                    "shield" => Arm::Shield,
                    "spellbook" => Arm::Spellbook,
                    "missile" => Arm::Thrown,
                    // Launchers tell what they shoot in another line.
                    "distance" => match self.arm {
                        Arm::Launcher(_) => self.arm,
                        _ => Arm::Thrown,
                    },
                    "ammunition" | "ammo" => match self.arm {
                        Arm::Ammunition(_) => self.arm,
                        _ => Arm::Ammunition(Ammunition::Arrow),
                    },
                    "quiver" => Arm::None,
                    _ => return Err(format!("unknown weapon {value:?}")),
                };
            }
            "ammotype" => {
                let kind = match value.as_str() {
                    "arrow" => Ammunition::Arrow,
                    "bolt" => Ammunition::Bolt,
                    _ => return Err(format!("unknown ammunition {value:?}")),
                };
                self.arm = match self.arm {
                    Arm::Ammunition(_) => Arm::Ammunition(kind),
                    _ => Arm::Launcher(kind),
                };
            }
            "attack" => self.attack = parse(&value)?,
            "defense" => self.defense = parse(&value)?,
            "extradef" => self.extra_defense = parse(&value)?,
            "armor" => self.armor = parse(&value)?,
            "range" => self.range = parse(&value)?,
            "hitchance" => self.hit_chance = parse(&value)?,
            "maxhitchance" => self.max_hit_chance = parse(&value)?,
            "shoottype" => self.missile = missile_named(&value),
            "fromdamage" => self.damage.0 = parse(&value)?,
            "todamage" => self.damage.1 = parse(&value)?,
            "wandtype" => {
                let element = Element::named(&value).ok_or("unknown element of a wand")?;
                self.element = Some((element, 0));
            }
            "mana" => self.mana = parse(&value)?,
            "breakchance" => self.break_chance = parse(&value)?,
            "level" => self.level = parse(&value)?,
            "maglevel" | "magiclevel" => self.magic_level = parse(&value)?,
            "vocation" => self.vocations = Vocations::parse(&value)?,
            "unproperly" => self.unproperly = matches!(value.as_str(), "true" | "1"),
            "speed" => self.speed = parse(&value)?,
            "invisible" | "manashield" | "suppressdrunk" | "suppressdrown" => {
                if !matches!(value.as_str(), "" | "0" | "false") {
                    self.gifts.push(match key {
                        "invisible" => Gift::Invisibility,
                        "manashield" => Gift::ManaShield,
                        "suppressdrunk" => Gift::Sobriety,
                        _ => Gift::Breath,
                    });
                }
            }
            "healthgain" => self.health.amount = parse(&value)?,
            "healthticks" => self.health.every_ms = parse(&value)?,
            "managain" => self.mana_back.amount = parse(&value)?,
            "manaticks" => self.mana_back.every_ms = parse(&value)?,
            "fieldabsorbpercentfire" => self.fireproof = parse(&value)?,
            "magiclevelpoints" => self.magic = parse(&value)?,
            "criticalhitchance" => self.edge.critical_chance = parse(&value)?,
            "criticalhitdamage" => self.edge.critical_damage = parse(&value)?,
            "lifeleechamount" => self.edge.life_leech = parse(&value)?,
            "manaleechamount" => self.edge.mana_leech = parse(&value)?,
            "elementalbond" => {
                self.bond = Some(Element::named(&value).ok_or("unknown element of a bond")?);
            }
            "skillshield" => {
                return Self::put(&mut self.skills, skill(FightSkill::Shielding), &value);
            }
            "skillfist" => return Self::put(&mut self.skills, skill(FightSkill::Fist), &value),
            "skillclub" => return Self::put(&mut self.skills, skill(FightSkill::Club), &value),
            "skillsword" => return Self::put(&mut self.skills, skill(FightSkill::Sword), &value),
            "skillaxe" => return Self::put(&mut self.skills, skill(FightSkill::Axe), &value),
            "skilldist" => return Self::put(&mut self.skills, skill(FightSkill::Distance), &value),
            "field" => {
                let element = Element::named(&value).ok_or("unknown element of a field")?;
                self.burn = Some(Burn {
                    element,
                    damage: 0,
                    times: 0,
                    every_ms: 0,
                    first: 0,
                });
            }
            "ticks" | "count" | "start" | "damage" => {
                let Some(burn) = &mut self.burn else {
                    return Ok(false);
                };
                match key {
                    "ticks" => burn.every_ms = parse(&value)?,
                    "count" => burn.times = parse(&value)?,
                    "start" => burn.first = parse(&value)?,
                    _ => burn.damage = parse(&value)?,
                }
            }
            _ => {
                if let Some(name) = key.strip_prefix("absorbpercent") {
                    let Some(element) = Element::named(name) else {
                        return Ok(false);
                    };
                    self.resistances.set(element, parse(&value)?);
                } else if let Some(element) = key.strip_prefix("element").and_then(Element::named) {
                    self.element = Some((element, parse(&value)?));
                } else if let Some(element) = key
                    .strip_suffix("magiclevelpoints")
                    .and_then(Element::named)
                {
                    self.element_magic.set(element, parse(&value)?);
                } else {
                    return Ok(false);
                }
            }
        }
        Ok(true)
    }

    fn put(skills: &mut [i8; 7], place: usize, value: &str) -> Result<bool, String> {
        if let Some(skill) = skills.get_mut(place) {
            *skill = crate::items::parse(value)?;
        }
        Ok(true)
    }
}

/// Number the client knows a missile by; zero for none.
fn missile_named(name: &str) -> u16 {
    match name {
        "arrow" => 3,
        "bolt" => 2,
        "burstarrow" => 7,
        "cake" => 42,
        "crystallinearrow" => 49,
        "death" => 11,
        "diamondarrow" => 57,
        "drillbolt" => 50,
        "earth" => 30,
        "eartharrow" => 40,
        "enchantedspear" => 18,
        "energy" => 5,
        "energyball" => 36,
        "envenomedarrow" => 51,
        "etherealspear" => 28,
        "explosion" => 41,
        "fire" => 4,
        "flammingarrow" => 34,
        "flasharrow" => 33,
        "gloothspear" => 53,
        "greenstar" => 20,
        "holy" => 31,
        "huntingspear" => 17,
        "ice" => 29,
        "infernalbolt" => 16,
        "largerock" => 12,
        "leafstar" => 56,
        "onyxarrow" => 23,
        "piercingbolt" => 24,
        "poison" => 15,
        "poisonarrow" => 6,
        "powerbolt" => 14,
        "prismaticbolt" => 48,
        "redstar" => 19,
        "royalspear" => 21,
        "royalstar" => 59,
        "shiverarrow" => 35,
        "simplearrow" => 54,
        "smallearth" => 39,
        "smallholy" => 38,
        "smallice" => 37,
        "smallstone" => 10,
        "sniperarrow" => 22,
        "snowball" => 13,
        "spear" => 1,
        "spectralbolt" => 58,
        "suddendeath" => 32,
        "tarsalarrow" => 44,
        "throwingknife" => 9,
        "throwingstar" => 8,
        "vortexbolt" => 45,
        "whirlwindaxe" => 26,
        "whirlwindclub" => 27,
        "whirlwindsword" => 25,
        _ => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(lines: &[(&str, &str)]) -> Gear {
        let mut gear = Gear::default();
        for (key, value) in lines {
            assert!(gear.read(key, value).unwrap(), "{key}");
        }
        gear
    }

    #[test]
    fn a_bow_a_spear_and_a_sword_are_told_apart() {
        let bow = read(&[
            ("weapontype", "distance"),
            ("ammotype", "arrow"),
            ("weapontype", "distance"),
        ]);
        assert_eq!(bow.arm, Arm::Launcher(Ammunition::Arrow));
        let spear = read(&[
            ("weapontype", "distance"),
            ("shoottype", "royalspear"),
            ("weapontype", "missile"),
        ]);
        assert_eq!((spear.arm, spear.missile), (Arm::Thrown, 21));
        let bolt = read(&[("weapontype", "ammunition"), ("ammotype", "bolt")]);
        assert_eq!(bolt.arm, Arm::Ammunition(Ammunition::Bolt));
        let sword = read(&[
            ("weapontype", "sword"),
            ("elementfire", "11"),
            ("vocation", "Knight;true, Elite Knight"),
        ]);
        assert_eq!(sword.element, Some((Element::Fire, 11)));
        assert!(sword.vocations.allow(4) && sword.vocations.allow(8));
        assert!(!sword.vocations.allow(1));
        assert!(Vocations::default().allow(1));
    }

    #[test]
    fn damage_without_a_field_is_about_something_else() {
        assert_eq!(Gear::default().read("damage", "5"), Ok(false));
        let field = read(&[("field", "fire"), ("ticks", "10000"), ("damage", "20")]);
        assert_eq!(field.burn.unwrap().damage, 20);
        assert!(Gear::default().read("attack", "strong").is_err());
    }
}
