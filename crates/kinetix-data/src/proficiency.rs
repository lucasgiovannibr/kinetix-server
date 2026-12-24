// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What mastering each weapon teaches, from the list of the client.

use hashbrown::HashMap;
use kinetix_core::Element;
use rustc_hash::FxBuildHasher;
use serde::Deserialize;
use thiserror::Error;

use crate::gear::FightSkill;

/// Most levels a weapon has, and most perks to choose from in each.
pub const MOST_LEVELS: usize = 7;
pub const MOST_PERKS: usize = 8;

#[derive(Debug, Error)]
pub enum ProficiencyError {
    #[error("invalid list of proficiencies")]
    Json(#[from] serde_json::Error),
    #[error("proficiency {0} has too many levels or perks")]
    TooLarge(u16),
    #[error("proficiency {id}: {value} is out of range")]
    OutOfRange { id: u16, value: f64 },
}

/// What a skill of a player is worth for a perk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Talent {
    Magic,
    Skill(FightSkill),
    /// The best of those used to attack.
    Best,
}

/// Where a part of a skill is added.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Use {
    Attack = 0,
    Spell = 1,
    Healing = 2,
}

/// What gets better in a spell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Augment {
    Damage,
    Healing,
    /// Milliseconds less to wait.
    Cooldown,
    LifeLeech,
    ManaLeech,
    CriticalDamage,
    CriticalChance,
}

impl Augment {
    /// As the client numbers it.
    #[must_use]
    pub fn number(self) -> u8 {
        match self {
            Self::Damage => 2,
            Self::Healing => 3,
            Self::Cooldown => 6,
            Self::LifeLeech => 14,
            Self::ManaLeech => 15,
            Self::CriticalDamage => 16,
            Self::CriticalChance => 17,
        }
    }

    fn numbered(number: u8) -> Option<Self> {
        [
            Self::Damage,
            Self::Healing,
            Self::Cooldown,
            Self::LifeLeech,
            Self::ManaLeech,
            Self::CriticalDamage,
            Self::CriticalChance,
        ]
        .into_iter()
        .find(|it| it.number() == number)
    }
}

/// What a perk makes better.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gain {
    /// Something this server does not know. It keeps its place in the list.
    Unknown,
    Attack,
    Defense,
    ShieldModifier,
    Skill(FightSkill),
    Magic,
    ElementMagic(Element),
    Spell(u16, Augment),
    /// Damage to a group of the bestiary.
    Beasts(u8),
    /// Damage to bosses and to creatures the forge made stronger.
    PowerfulFoes,
    CriticalChance,
    CriticalDamage,
    /// Only for spells and runes of an element.
    ElementCriticalChance(Element),
    ElementCriticalDamage(Element),
    RuneCriticalChance,
    RuneCriticalDamage,
    /// Only for common attacks.
    AttackCriticalChance,
    AttackCriticalDamage,
    LifeLeech,
    ManaLeech,
    LifeOnHit,
    ManaOnHit,
    LifeOnKill,
    ManaOnKill,
    /// Damage of common attacks from exactly this far.
    PerfectShot(u8),
    HitChance,
    Range,
    /// Part of a skill as more damage or healing.
    Part(Use, Talent),
    /// Damage to those who are almost unhurt, and to those almost dead.
    AlphaStrike,
    OmegaStrike,
    ArmorPenetration,
    Pierce(Element),
    /// Something that flies at a target when a spell is cast. The amount is
    /// how often; `times` is hundredths of the level it does as damage.
    Homing {
        element: Element,
        missile: u16,
        times: u16,
    },
}

/// One of the perks of a level.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Perk {
    pub gain: Gain,
    /// Units, milliseconds or hundredths of a percent, as `gain` asks.
    pub amount: u32,
}

pub type Level = Box<[Perk]>;

/// The levels of each kind of weapon, by the number items have for it.
#[derive(Clone, Debug, Default)]
pub struct Proficiencies(HashMap<u16, Box<[Level]>, FxBuildHasher>);

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawTree {
    proficiency_id: u16,
    levels: Vec<RawLevel>,
}

#[derive(Deserialize)]
#[serde(rename_all = "PascalCase")]
struct RawLevel {
    perks: Vec<RawPerk>,
}

#[derive(Default, Deserialize)]
#[serde(rename_all = "PascalCase", default)]
struct RawPerk {
    #[serde(rename = "Type")]
    kind: u8,
    value: f64,
    skill_id: u8,
    /// One bit for the element.
    damage_type: u64,
    element_id: u64,
    spell_id: u16,
    augment_type: u8,
    bestiary_id: u8,
    range: u8,
    multiplier: f64,
    probability: f64,
    missile_id: u16,
}

impl Proficiencies {
    /// Reads the list of the client.
    ///
    /// # Errors
    /// Fails if it is not that list, or on a value that makes no sense.
    pub fn read(file: &[u8]) -> Result<Self, ProficiencyError> {
        let raw: Vec<RawTree> = serde_json::from_slice(file)?;
        let mut trees = Self::default();
        for tree in raw {
            let id = tree.proficiency_id;
            let too_large = tree.levels.len() > MOST_LEVELS
                || tree.levels.iter().any(|it| it.perks.len() > MOST_PERKS);
            if too_large {
                return Err(ProficiencyError::TooLarge(id));
            }
            let levels = tree.levels.iter().map(|level| {
                let perks = level.perks.iter().map(|perk| {
                    perk.read()
                        .map_err(|value| ProficiencyError::OutOfRange { id, value })
                });
                perks.collect::<Result<Level, _>>()
            });
            trees.insert(id, levels.collect::<Result<_, _>>()?);
        }
        Ok(trees)
    }

    pub fn insert(&mut self, id: u16, levels: Vec<Level>) {
        self.0.insert(id, levels.into());
    }

    #[must_use]
    pub fn levels(&self, id: u16) -> &[Level] {
        self.0.get(&id).map_or(&[], |levels| levels)
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.0.len()
    }

    /// Perks this server cannot apply.
    #[must_use]
    pub fn unknown(&self) -> usize {
        let perks = self.0.values().flat_map(|it| it.iter().flatten());
        perks.filter(|perk| perk.gain == Gain::Unknown).count()
    }
}

impl RawPerk {
    fn read(&self) -> Result<Perk, f64> {
        const SECOND_MS: f64 = 1_000.0;
        /// Hundredths of a percent.
        const PART: f64 = 10_000.0;
        let skill = |number| match number {
            1 => Some(Talent::Magic),
            number => fight_skill(number).map(Talent::Skill),
        };
        let part = |of, talent: Option<Talent>| {
            (talent.map_or(Gain::Unknown, |it| Gain::Part(of, it)), PART)
        };
        let of_element = |mask, make: fn(Element) -> Gain| {
            let element = element_of(mask);
            (element.map_or(Gain::Unknown, make), PART)
        };
        let (gain, scale) = match self.kind {
            0 => (Gain::Attack, 1.0),
            1 => (Gain::Defense, 1.0),
            2 => (Gain::ShieldModifier, 1.0),
            3 => match skill(self.skill_id) {
                Some(Talent::Magic) => (Gain::Magic, 1.0),
                Some(Talent::Skill(skill)) => (Gain::Skill(skill), 1.0),
                _ => (Gain::Unknown, 1.0),
            },
            4 => (of_element(self.damage_type, Gain::ElementMagic).0, 1.0),
            5 => match Augment::numbered(self.augment_type) {
                // The file says by how much the wait changes.
                Some(Augment::Cooldown) => {
                    (Gain::Spell(self.spell_id, Augment::Cooldown), -SECOND_MS)
                }
                Some(augment) => (Gain::Spell(self.spell_id, augment), PART),
                None => (Gain::Unknown, 1.0),
            },
            6 => (Gain::Beasts(self.bestiary_id), PART),
            7 => (Gain::PowerfulFoes, PART),
            8 => (Gain::CriticalChance, PART),
            9 => of_element(self.element_id, Gain::ElementCriticalChance),
            10 => (Gain::RuneCriticalChance, PART),
            11 => (Gain::AttackCriticalChance, PART),
            12 => (Gain::CriticalDamage, PART),
            13 => of_element(self.element_id, Gain::ElementCriticalDamage),
            14 => (Gain::RuneCriticalDamage, PART),
            15 => (Gain::AttackCriticalDamage, PART),
            16 => (Gain::ManaLeech, PART),
            17 => (Gain::LifeLeech, PART),
            18 => (Gain::ManaOnHit, 1.0),
            19 => (Gain::LifeOnHit, 1.0),
            20 => (Gain::ManaOnKill, 1.0),
            21 => (Gain::LifeOnKill, 1.0),
            22 => (Gain::PerfectShot(self.range), 1.0),
            23 => (Gain::HitChance, PART),
            24 => (Gain::Range, 1.0),
            25 => part(Use::Attack, skill(self.skill_id)),
            26 => part(Use::Spell, skill(self.skill_id)),
            27 => part(Use::Healing, skill(self.skill_id)),
            28 => (Gain::AlphaStrike, PART),
            29 => (Gain::OmegaStrike, PART),
            30 => (Gain::ArmorPenetration, PART),
            31 => of_element(self.element_id, Gain::Pierce),
            32 => {
                let gain = match element_of(self.element_id) {
                    Some(element) => Gain::Homing {
                        element,
                        missile: self.missile_id,
                        times: u16::try_from(whole(self.multiplier * 100.0)?)
                            .map_err(|_| self.multiplier)?,
                    },
                    None => Gain::Unknown,
                };
                let amount = whole(self.probability * PART)?;
                return Ok(Perk { gain, amount });
            }
            33 => part(Use::Attack, Some(Talent::Best)),
            34 => part(Use::Spell, Some(Talent::Best)),
            35 => part(Use::Healing, Some(Talent::Best)),
            _ => (Gain::Unknown, 0.0),
        };
        Ok(Perk {
            gain,
            amount: whole(self.value * scale)?,
        })
    }
}

fn whole(value: f64) -> Result<u32, f64> {
    const MOST: f64 = 100_000_000.0;
    if !(0.0..=MOST).contains(&value) {
        return Err(value);
    }
    // Just checked.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = value.round() as u32;
    Ok(whole)
}

/// Skills as the client numbers them.
fn fight_skill(number: u8) -> Option<FightSkill> {
    Some(match number {
        6 => FightSkill::Shielding,
        7 => FightSkill::Distance,
        8 => FightSkill::Sword,
        9 => FightSkill::Club,
        10 => FightSkill::Axe,
        11 => FightSkill::Fist,
        13 => FightSkill::Fishing,
        _ => return None,
    })
}

/// The element of a bit. Physical is the first one and the others come two
/// places after their number in the client.
fn element_of(mask: u64) -> Option<Element> {
    Some(match mask.trailing_zeros() {
        0 | 2 => Element::Physical,
        3 => Element::Fire,
        4 => Element::Earth,
        5 => Element::Energy,
        6 => Element::Ice,
        7 => Element::Holy,
        8 => Element::Death,
        9 | 20 => Element::Healing,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn perks_are_read_with_their_units() {
        let file = br#"[{"ProficiencyId": 7, "Name": "x", "Version": 1, "Levels": [
            {"Perks": [
                {"Type": 0, "Value": 2.0},
                {"Type": 5, "SpellId": 264, "AugmentType": 6, "Value": -3600.0},
                {"Type": 99, "Value": 1.0}]},
            {"Perks": [
                {"Type": 9, "ElementId": 128, "Value": 0.015},
                {"Type": 25, "SkillId": 8, "Value": 0.0666},
                {"Type": 32, "ElementId": 16, "MissileId": 71, "Multiplier": 2.0,
                 "Probability": 0.01}]}]}]"#;
        let trees = Proficiencies::read(file).unwrap();
        let perk = |gain, amount| Perk { gain, amount };
        assert_eq!(
            *trees.levels(7)[0],
            [
                perk(Gain::Attack, 2),
                perk(Gain::Spell(264, Augment::Cooldown), 3_600_000),
                perk(Gain::Unknown, 0),
            ]
        );
        let homing = Gain::Homing {
            element: Element::Earth,
            missile: 71,
            times: 200,
        };
        assert_eq!(
            *trees.levels(7)[1],
            [
                perk(Gain::ElementCriticalChance(Element::Holy), 150),
                perk(
                    Gain::Part(Use::Attack, Talent::Skill(FightSkill::Sword)),
                    666
                ),
                perk(homing, 100),
            ]
        );
        assert_eq!((trees.count(), trees.unknown()), (1, 1));
        assert!(trees.levels(8).is_empty());
    }

    #[test]
    fn a_damaged_list_is_refused() {
        let tree = |value: &str, levels: usize| {
            let level = format!(r#"{{"Perks": [{{"Type": 0, "Value": {value}}}]}}"#);
            let levels = vec![level; levels].join(",");
            format!(r#"[{{"ProficiencyId": 1, "Levels": [{levels}]}}]"#)
        };
        assert!(Proficiencies::read(tree("1.0", 7).as_bytes()).is_ok());
        assert!(Proficiencies::read(tree("-1.0", 1).as_bytes()).is_err());
        assert!(Proficiencies::read(tree("1.0", 8).as_bytes()).is_err());
        assert!(Proficiencies::read(b"{}").is_err());
    }
}
