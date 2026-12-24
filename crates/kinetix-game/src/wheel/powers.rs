// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Everything a wheel gives, added up once each time it changes, so that a
//! fight only has to read it.

// Every index here is an enum or a grade, and the tables have a place for
// each of them.
#![allow(clippy::indexing_slicing)]

use kinetix_core::Element;

use super::{
    Wheel,
    board::{self, BOARD, Domain, Gain, Perk},
    gems::{self, Effect, LAST_GRADE, graded},
};

/// The five wheels there are.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Path {
    Knight = 0,
    Paladin = 1,
    Sorcerer = 2,
    Druid = 3,
    Monk = 4,
}

impl Path {
    pub const ALL: [Self; 5] = [
        Self::Knight,
        Self::Paladin,
        Self::Sorcerer,
        Self::Druid,
        Self::Monk,
    ];

    /// The wheel of a vocation, promoted or not.
    #[must_use]
    pub fn of(vocation: u8) -> Option<Self> {
        Some(match crate::Vocation::base_of(vocation) {
            1 => Self::Sorcerer,
            2 => Self::Druid,
            3 => Self::Paladin,
            4 => Self::Knight,
            9 => Self::Monk,
            _ => return None,
        })
    }

    /// The spells that the five perks of spells make better.
    fn augments(self) -> &'static [Augment; 5] {
        &AUGMENTS[self as usize]
    }

    /// Spells learned with the first stage of each domain, from green on.
    fn lessons(self) -> [&'static [u16]; 4] {
        match self {
            Self::Knight => [&[], &[261], &[], &[264]],
            Self::Paladin => [&[], &[258], &[268], &[265]],
            Self::Sorcerer => [&[], &[260], &[], &[266]],
            Self::Druid => [&[], &[], &[262, 263], &[267]],
            Self::Monk => [&[], &[295], &[], &[283]],
        }
    }
}

/// What makes a spell better. Shares are in hundredths of a percent.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boost {
    pub damage: u32,
    pub heal: u32,
    pub critical_chance: u32,
    pub critical_damage: u32,
    pub life_leech: u32,
    /// Milliseconds less to wait.
    pub cooldown: u32,
    /// Mana it does not cost.
    pub mana: u32,
    pub widens: bool,
    pub targets: u8,
    pub range: u8,
    /// Seconds.
    pub lasts: u8,
}

const NOTHING: Boost = Boost {
    damage: 0,
    heal: 0,
    critical_chance: 0,
    critical_damage: 0,
    life_leech: 0,
    cooldown: 0,
    mana: 0,
    widens: false,
    targets: 0,
    range: 0,
    lasts: 0,
};

impl Boost {
    fn add(&mut self, more: Self) {
        self.damage += more.damage;
        self.heal += more.heal;
        self.critical_chance += more.critical_chance;
        self.critical_damage += more.critical_damage;
        self.life_leech += more.life_leech;
        self.cooldown += more.cooldown;
        self.mana += more.mana;
        self.widens |= more.widens;
        self.targets += more.targets;
        self.range += more.range;
        self.lasts += more.lasts;
    }
}

/// The spells of a perk, and what each of its two slices adds.
type Augment = (&'static [u16], Boost, Boost);

const fn damage(damage: u32) -> Boost {
    Boost { damage, ..NOTHING }
}
const fn heal(heal: u32) -> Boost {
    Boost { heal, ..NOTHING }
}
const fn sooner(seconds: u32) -> Boost {
    Boost {
        cooldown: seconds * 1000,
        ..NOTHING
    }
}
const fn cheaper(mana: u32) -> Boost {
    Boost { mana, ..NOTHING }
}
const fn leech(life_leech: u32) -> Boost {
    Boost {
        life_leech,
        ..NOTHING
    }
}
const fn targets(targets: u8) -> Boost {
    Boost { targets, ..NOTHING }
}
const WIDER: Boost = Boost {
    widens: true,
    ..NOTHING
};

const AUGMENTS: [[Augment; 5]; 5] = [
    [
        // Front Sweep.
        (&[59], damage(4000), WIDER),
        // Shield Slam: its second part is in the script.
        (&[316], leech(1500), NOTHING),
        // Groundshaker.
        (&[106], sooner(2), damage(1250)),
        // Intense Wound Cleansing.
        (&[158], heal(12_500), sooner(60)),
        // Fierce Berserk.
        (&[105], cheaper(30), damage(1000)),
    ],
    [
        // Ethereal Barrage.
        (
            &[303],
            leech(1000),
            Boost {
                critical_chance: 1000,
                ..NOTHING
            },
        ),
        // Strong Ethereal Spear.
        (&[57], sooner(2), damage(38_000)),
        // Divine Dazzle.
        (
            &[238],
            targets(2),
            Boost {
                lasts: 4,
                cooldown: 8000,
                ..NOTHING
            },
        ),
        // Divine Barrage.
        (&[302], damage(800), damage(1200)),
        // Divine Caldera.
        (&[124], cheaper(20), damage(1000)),
    ],
    [
        // Hell's Core and Rage of the Skies.
        (&[24, 119], damage(500), sooner(4)),
        // Lightning, Strong Energy Strike and Strong Flame Strike.
        (&[149, 151, 150], sooner(4), damage(5000)),
        // Death Echo.
        (&[310], sooner(2), damage(1200)),
        // Energy Wave.
        (&[13], WIDER, damage(1000)),
        // Great Fire Wave.
        (
            &[240],
            Boost {
                critical_damage: 1500,
                ..NOTHING
            },
            damage(500),
        ),
    ],
    [
        // Forked Thorns and Forked Glacier.
        (&[318, 317], sooner(2), targets(1)),
        // Mass Healing.
        (&[82], heal(400), WIDER),
        // Heal Friend.
        (&[84], heal(400), heal(600)),
        // Terra Wave.
        (&[120], damage(650), leech(1000)),
        // Strong Ice Wave.
        (&[43], damage(600), WIDER),
    ],
    [
        // Chained Penance.
        (&[288], targets(1), damage(1800)),
        // Mass Spirit Mend.
        (&[296], heal(800), sooner(4)),
        // Mystic Repulse.
        (&[290], sooner(4), damage(6000)),
        // Flurry of Blows.
        (&[287], WIDER, damage(1500)),
        // Thousand Fist Blows.
        (
            &[301],
            Boost {
                critical_damage: 4000,
                ..NOTHING
            },
            sooner(4),
        ),
    ],
];

/// Milliseconds each stage after the first takes from the wait of the spells
/// it taught.
const STAGE_COOLDOWNS: [(u16, u32); 11] = [
    (261, 4_000),
    (260, 2_000),
    (258, 6_000),
    (295, 4_000),
    (268, 4_000),
    (262, 4_000),
    (263, 4_000),
    (264, 1_800_000),
    (265, 1_800_000),
    (266, 1_800_000),
    (267, 1_800_000),
];
const LAST_AVATAR: (u16, u32) = (283, 1_800_000);

/// Points of a domain for each of its stages, and what they add to every
/// blow and cure.
const STAGES: [(u32, u16); 3] = [(250, 4), (500, 9), (1000, 20)];
/// Points a full slice of mastery counts as.
const MASTERY: u32 = 125;
/// The most that gems protect from each element.
/// ASSUMED(15.40): the client does not say whether it is of each or of all.
const MOST_RESISTANCE: i16 = 3000;
/// Health, mana and ounces that each grade of any mod gives besides.
const EACH_GRADE: u32 = 5;

/// What a wheel gives its owner. Shares are in hundredths of a percent.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Powers {
    pub path: Option<Path>,
    pub health: u32,
    pub mana: u32,
    /// In ounces.
    pub capacity: u32,
    /// How much of its mitigation is added to it.
    pub mitigation: u32,
    /// Levels for the skill of the vocation, or magic levels.
    pub skill: u16,
    pub life_leech: u16,
    pub mana_leech: u16,
    pub critical_damage: u16,
    pub dodge: u16,
    pub momentum: u16,
    /// Added to every blow and cure.
    pub flat: u16,
    /// Points that count for each domain, and the stage they are enough for.
    pub reached: [u32; 4],
    stages: [u8; 4],
    /// The two perks only this vocation has.
    pub(super) first: bool,
    pub(super) second: bool,
    /// Full slices of each spell perk.
    augments: [u8; 5],
    resistances: [i16; Element::ALL.len()],
    boosts: Vec<(u16, Boost)>,
    /// Vessels that are open.
    pub vessels: u8,
}

impl Powers {
    /// The stage of a domain, up to 3.
    #[must_use]
    pub fn stage(&self, domain: Domain) -> u8 {
        self.stages[domain as usize]
    }

    /// The stage of a domain, if this is the wheel of `path`.
    pub(super) fn stage_as(&self, path: Path, domain: Domain) -> u8 {
        if self.path == Some(path) {
            self.stage(domain)
        } else {
            0
        }
    }

    /// Whether the first perk of a vocation works.
    pub(super) fn first_as(&self, path: Path) -> bool {
        self.first && self.path == Some(path)
    }

    pub(super) fn second_as(&self, path: Path) -> bool {
        self.second && self.path == Some(path)
    }

    #[must_use]
    pub fn resistance(&self, element: Element) -> i16 {
        let own = self.resistances.get(element as usize);
        own.copied().unwrap_or(0).min(MOST_RESISTANCE)
    }

    #[must_use]
    pub fn boost(&self, spell: u16) -> Boost {
        let known = self.boosts.iter().find(|(known, _)| *known == spell);
        known.map_or(NOTHING, |&(_, boost)| boost)
    }

    /// How many of the two slices of a spell are full.
    #[must_use]
    pub fn augment(&self, spell: u16) -> u8 {
        let Some(path) = self.path else { return 0 };
        let perks = path.augments().iter().zip(self.augments);
        let mut perks = perks.filter(|((spells, _, _), _)| spells.contains(&spell));
        perks.next().map_or(0, |(_, slices)| slices)
    }

    /// The stage that taught a spell; `None` when no wheel teaches it.
    #[must_use]
    pub fn lesson(spell: u16) -> Option<(Path, Domain)> {
        Path::ALL.into_iter().find_map(|path| {
            let mut domains = Domain::ALL.into_iter().zip(path.lessons());
            domains
                .find(|(_, spells)| spells.contains(&spell))
                .map(|(domain, _)| (path, domain))
        })
    }

    /// The stage of the domain that taught a spell, zero for all others.
    #[must_use]
    pub fn mastery_of(&self, spell: u16) -> u8 {
        Self::lesson(spell).map_or(0, |(path, domain)| self.stage_as(path, domain))
    }

    /// Milliseconds the stage that taught a spell takes from its wait.
    #[must_use]
    pub fn stage_cooldown(&self, spell: u16) -> u32 {
        let mut known = STAGE_COOLDOWNS.iter().chain([&LAST_AVATAR]);
        let each = known.find(|(known, _)| *known == spell);
        let further = u32::from(self.mastery_of(spell).saturating_sub(1));
        each.map_or(0, |&(_, each)| each * further)
    }

    fn boost_mut(&mut self, spell: u16) -> &mut Boost {
        let known = self.boosts.iter().position(|(known, _)| *known == spell);
        let place = known.unwrap_or_else(|| {
            self.boosts.push((spell, NOTHING));
            self.boosts.len() - 1
        });
        &mut self.boosts[place].1
    }

    pub(super) fn of(path: Path, wheel: &Wheel) -> Self {
        const HEALTH: [u32; 5] = [3, 2, 1, 1, 2];
        const MANA: [u32; 5] = [1, 3, 6, 6, 2];
        const CAPACITY: [u32; 5] = [5, 4, 2, 2, 5];
        let own = path as usize;
        let mut powers = Self {
            path: Some(path),
            ..Self::default()
        };
        let mut mitigation = 0;
        for (slice, &points) in BOARD.iter().zip(&wheel.points) {
            let points = u32::from(points);
            powers.reached[slice.domain as usize] += points;
            match slice.gain {
                Gain::Health => powers.health += points * HEALTH[own],
                Gain::Mana => powers.mana += points * MANA[own],
                Gain::HealthAndMana => {
                    powers.health += points * HEALTH[own];
                    powers.mana += points * MANA[own];
                }
                Gain::Capacity => powers.capacity += points * CAPACITY[own],
                Gain::Mitigation => mitigation += points,
            }
        }
        // Each point is worth 0.075%.
        powers.mitigation = mitigation * 15 / 2;
        for slice in board::full(&wheel.points) {
            match slice.perk {
                Perk::First => powers.first = true,
                Perk::Second => powers.second = true,
                Perk::LifeLeech => powers.life_leech += 75,
                Perk::ManaLeech => powers.mana_leech += 25,
                Perk::Skill => powers.skill += 1,
                Perk::Vessel => powers.vessels += 1,
                Perk::Mastery => powers.reached[slice.domain as usize] += MASTERY,
                Perk::Spell(spell) => {
                    if let Some(slices) = powers.augments.get_mut(spell) {
                        *slices += 1;
                    }
                }
            }
        }
        for ((spells, first, second), slices) in path.augments().iter().zip(powers.augments) {
            for &spell in *spells {
                let boost = powers.boost_mut(spell);
                if slices > 0 {
                    boost.add(*first);
                }
                if slices > 1 {
                    boost.add(*second);
                }
            }
        }
        for gem in &wheel.gems {
            if gem.vessel.is_some_and(|vessel| vessel < powers.vessels) {
                for (number, supreme) in gem.mods() {
                    powers.add_mod(path, number, supreme, wheel.grade(number, supreme));
                }
            }
        }
        let grades = wheel.basic_grades.iter().chain(&wheel.supreme_grades);
        let grades: u32 = grades.map(|&grade| u32::from(grade)).sum();
        powers.health += grades * EACH_GRADE;
        powers.mana += grades * EACH_GRADE;
        powers.capacity += grades * EACH_GRADE;
        powers.flat = powers.vessels.into();
        for (stage, &reached) in powers.stages.iter_mut().zip(&powers.reached) {
            for (number, (points, flat)) in (1..).zip(STAGES) {
                if reached >= points {
                    *stage = number;
                    // Each stage stands in the place of the one before.
                    let before = STAGES.get(usize::from(number).wrapping_sub(2));
                    powers.flat += flat - before.map_or(0, |&(_, flat)| flat);
                }
            }
        }
        powers
    }

    fn add_mod(&mut self, path: Path, number: u8, supreme: bool, grade: u8) {
        let own = path as usize;
        let grow = |value: u16| u16::try_from(graded(value.into(), grade)).unwrap_or(u16::MAX);
        let part = |values: [u32; 5], whole: bool| {
            let value = graded(values[own], grade);
            if whole { value } else { value / 2 }
        };
        let effects = match supreme {
            true => [gems::supreme_effect(number), None],
            false => gems::basic_effects(number),
        };
        for effect in effects.into_iter().flatten() {
            match effect {
                Effect::Resistance(element, share) => {
                    // Only what protects grows.
                    let share = match u16::try_from(share) {
                        Ok(share) => i16::try_from(grow(share)).unwrap_or(i16::MAX),
                        Err(_) => share,
                    };
                    if let Some(own) = self.resistances.get_mut(element as usize) {
                        *own += share;
                    }
                }
                Effect::Health(whole) => self.health += part([300, 200, 100, 100, 200], whole),
                Effect::Mana(whole) => self.mana += part([100, 300, 600, 600, 200], whole),
                Effect::Capacity(whole) => self.capacity += part([500, 400, 200, 200, 500], whole),
                Effect::Mitigation(share) => self.mitigation += graded(share, grade),
                Effect::Dodge(share) => self.dodge += grow(share),
                Effect::CriticalDamage(share) => self.critical_damage += grow(share),
                Effect::LifeLeech(share) => self.life_leech += grow(share),
                Effect::ManaLeech(share) => self.mana_leech += grow(share),
                Effect::Mastery(domain, points) => {
                    self.reached[domain as usize] += u32::from(grow(points));
                }
                Effect::Spell(spell, boost) => self.boost_mut(spell).add(Boost {
                    damage: graded(boost.damage, grade),
                    heal: graded(boost.heal, grade),
                    critical_damage: graded(boost.critical_damage, grade),
                    ..NOTHING
                }),
                Effect::Cooldown(spell, cooldown) => {
                    self.boost_mut(spell).add(Boost {
                        cooldown,
                        ..NOTHING
                    });
                    self.momentum += [0, 33, 66, 100][usize::from(grade.min(LAST_GRADE))];
                }
                Effect::Chain(spell) => {
                    let grade = usize::from(grade.min(LAST_GRADE));
                    self.boost_mut(spell).add(Boost {
                        range: [0, 1, 2, 2][grade],
                        targets: [1, 1, 1, 2][grade],
                        ..NOTHING
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wheel::{Gem, Quality};

    fn with(slices: &[(usize, u16)]) -> Wheel {
        let mut wheel = Wheel::default();
        for &(slice, amount) in slices {
            wheel.points[slice - 1] = amount;
        }
        wheel
    }

    #[test]
    fn points_give_as_the_vocation_does() {
        let wheel = with(&[(22, 50), (21, 10), (15, 20), (16, 40)]);
        let knight = Powers::of(Path::Knight, &wheel);
        assert_eq!(
            (knight.health, knight.mana, knight.capacity),
            (150, 10, 100)
        );
        assert_eq!(knight.mitigation, 300);
        let druid = Powers::of(Path::Druid, &wheel);
        assert_eq!((druid.health, druid.mana, druid.capacity), (50, 60, 40));
        // Slice 22 opened a vessel, which adds one by itself.
        assert_eq!((druid.vessels, druid.flat), (1, 1));
        assert_eq!(druid.reached, [20, 40, 10, 50]);
    }

    #[test]
    fn a_whole_wheel_has_everything() {
        let mut wheel = Wheel::default();
        for (points, slice) in wheel.points.iter_mut().zip(&BOARD) {
            *points = slice.most;
        }
        let powers = Powers::of(Path::Sorcerer, &wheel);
        assert_eq!(Domain::ALL.map(|domain| powers.stage(domain)), [3; 4]);
        assert_eq!(powers.reached, [1125; 4]);
        assert_eq!(powers.flat, 4 * 20 + 8);
        assert_eq!((powers.life_leech, powers.mana_leech), (300, 100));
        assert_eq!(powers.skill, 4);
        assert!(powers.first_as(Path::Sorcerer) && !powers.first_as(Path::Druid));
        let core = powers.boost(24);
        assert_eq!((core.damage, core.cooldown), (500, 4000));
        assert_eq!((powers.augment(24), powers.augment(105)), (2, 0));
        assert_eq!((powers.mastery_of(266), powers.mastery_of(264)), (3, 0));
        assert_eq!(powers.stage_cooldown(266), 3_600_000);
    }

    #[test]
    fn stages_come_with_the_points_of_the_domain() {
        // 50 + 50 + 75 + 75 + 0 is just enough for the first.
        let below = with(&[(15, 50), (14, 75), (9, 74), (8, 50)]);
        assert_eq!(Powers::of(Path::Knight, &below).stage(Domain::Green), 0);
        let there = with(&[(15, 50), (14, 75), (9, 75)]);
        let powers = Powers::of(Path::Knight, &there);
        // 200 points and the mastery of slice 9.
        assert_eq!(powers.reached[0], 325);
        assert_eq!((powers.stage(Domain::Green), powers.flat), (1, 4 + 1));
    }

    #[test]
    fn gems_only_work_in_open_vessels() {
        let gem = |vessel| Gem {
            number: 1,
            quality: Quality::Greater,
            mods: [31, 7, 3],
            locked: false,
            vessel,
        };
        let mut wheel = with(&[(22, 50)]);
        wheel.gems = vec![gem(Some(1))];
        assert_eq!(Powers::of(Path::Knight, &wheel).mana_leech, 0);
        wheel.gems = vec![gem(Some(0))];
        wheel.supreme_grades[3] = 1;
        wheel.basic_grades[7] = 3;
        let powers = Powers::of(Path::Knight, &wheel);
        assert_eq!(powers.mana_leech, 88);
        assert_eq!(powers.health, 150 + 300 + 4 * 5);
        assert_eq!(powers.resistance(Element::Holy), 225);
        assert_eq!(powers.resistance(Element::Death), -100, "does not grow");
    }

    #[test]
    fn gems_protect_only_so_much() {
        let gems = (0..8).map(|vessel| Gem {
            number: vessel.into(),
            quality: Quality::Regular,
            mods: [3, 15, 0],
            locked: false,
            vessel: Some(vessel),
        });
        let mut wheel = Wheel {
            gems: gems.collect(),
            ..Wheel::default()
        };
        for slice in [5, 7, 10, 15, 22, 27, 30, 32] {
            wheel.points[slice - 1] = BOARD[slice - 1].most;
        }
        let powers = Powers::of(Path::Monk, &wheel);
        assert_eq!(powers.vessels, 8);
        assert_eq!(powers.resistance(Element::Fire), 3000);
        assert_eq!(powers.resistance(Element::Earth), -1600);
    }
}
