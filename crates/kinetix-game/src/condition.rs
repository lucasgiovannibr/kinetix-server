// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What stays on a creature for a while: burning, haste, a fight.

use kinetix_core::{Element, Outfit, Resistances};
use kinetix_data::gear::Edge;
use serde::{Deserialize, Serialize};

use crate::{CreatureId, GameEvent, World, chance::Chance};

/// Kinds of condition, numbered as scripts number them.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[repr(u8)]
pub enum Ailment {
    Poison = 1,
    Fire = 2,
    Energy = 3,
    Bleeding = 4,
    Haste = 5,
    Paralyze = 6,
    Outfit = 7,
    Invisible = 8,
    Light = 9,
    ManaShield = 10,
    InFight = 11,
    Drunk = 12,
    Regeneration = 14,
    Soul = 15,
    Drown = 16,
    Muted = 17,
    Attributes = 20,
    Freezing = 21,
    Dazzled = 22,
    Cursed = 23,
    Pacified = 26,
    Rooted = 29,
    Feared = 30,
    LesserHex = 31,
    IntenseHex = 32,
    GreaterHex = 33,
    Bakragore = 34,
    GoshnarTaint = 35,
    Powerless = 36,
    Agony = 37,
    Serene = 38,
    MentorOther = 39,
}

impl Ailment {
    const ALL: [Self; 32] = [
        Self::Poison,
        Self::Fire,
        Self::Energy,
        Self::Bleeding,
        Self::Haste,
        Self::Paralyze,
        Self::Outfit,
        Self::Invisible,
        Self::Light,
        Self::ManaShield,
        Self::InFight,
        Self::Drunk,
        Self::Regeneration,
        Self::Soul,
        Self::Drown,
        Self::Muted,
        Self::Attributes,
        Self::Freezing,
        Self::Dazzled,
        Self::Cursed,
        Self::Pacified,
        Self::Rooted,
        Self::Feared,
        Self::LesserHex,
        Self::IntenseHex,
        Self::GreaterHex,
        Self::Bakragore,
        Self::GoshnarTaint,
        Self::Powerless,
        Self::Agony,
        Self::Serene,
        Self::MentorOther,
    ];

    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|&ailment| ailment as u8 == number)
    }

    /// The damage of a condition of this kind.
    #[must_use]
    pub fn element(self) -> Option<Element> {
        Some(match self {
            Self::Poison => Element::Earth,
            Self::Fire => Element::Fire,
            Self::Energy => Element::Energy,
            Self::Bleeding => Element::Physical,
            Self::Drown => Element::Drown,
            Self::Freezing => Element::Ice,
            Self::Dazzled => Element::Holy,
            Self::Cursed => Element::Death,
            Self::Agony => Element::Agony,
            _ => return None,
        })
    }

    /// The condition a magic field of an element leaves.
    #[must_use]
    pub fn of(element: Element) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|ailment| ailment.element() == Some(element))
    }

    /// Whether it does harm, so that casting it is an attack.
    #[must_use]
    pub fn is_harmful(self) -> bool {
        self.element().is_some()
            || matches!(
                self,
                Self::Paralyze
                    | Self::Drunk
                    | Self::Rooted
                    | Self::Feared
                    | Self::Pacified
                    | Self::Powerless
            )
    }
}

/// How a condition hurts over time.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Dose {
    /// These amounts, one each time.
    Rounds(Vec<u32>),
    /// An amount in all, drawn between the two, fading from `first` to 1.
    Fading { total: (u32, u32), first: u32 },
}

impl Dose {
    /// Amounts still to come, the next one last.
    fn draw(&self, chance: &mut Chance) -> Vec<u32> {
        let mut rounds = match self {
            Self::Rounds(rounds) => rounds.clone(),
            Self::Fading { total, first } => fading(chance.between(total.0, total.1), *first),
        };
        rounds.reverse();
        rounds
    }
}

/// Most times one condition can hurt.
const MOST_ROUNDS: usize = 10_000;

/// Splits an amount in hits that get weaker, as evenly as whole numbers allow.
fn fading(amount: u32, first: u32) -> Vec<u32> {
    let first = match first {
        0 => amount.div_ceil(20).max(1),
        first => first,
    };
    let mut hits = Vec::new();
    let mut sum = 0_u32;
    for hit in (1..=first).rev() {
        // What should have been dealt once this strength is over.
        let goal = f64::from(first + 1 - hit) * f64::from(amount) / f64::from(first);
        loop {
            sum = sum.saturating_add(hit);
            hits.push(hit);
            let miss = |sum: u32| (1.0 - f64::from(sum) / goal).abs();
            if miss(sum.saturating_add(hit)) >= miss(sum) || hits.len() >= MOST_ROUNDS {
                break;
            }
        }
        if hits.len() >= MOST_ROUNDS {
            break;
        }
    }
    hits
}

/// Changes to what a creature can do.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Strength {
    pub skills: [i16; 7],
    /// In hundredths; 100 changes nothing.
    pub skills_percent: [u16; 7],
    pub magic: i16,
    pub magic_percent: u16,
    pub max_health: i32,
    pub max_health_percent: u16,
    pub max_mana: i32,
    pub max_mana_percent: u16,
    pub resistances: Resistances,
    /// How much more damage of each element it deals, in a hundred.
    pub amplified: Resistances,
    /// Added to the chance of charms, in hundredths of a percent.
    pub charm_chance: u16,
    /// Damage dealt and received, in hundredths.
    pub dealt_percent: u16,
    pub received_percent: u16,
    /// Healing given and received, in hundredths.
    pub heals_percent: u16,
    pub healed_percent: u16,
    pub edge: Edge,
}

impl Default for Strength {
    fn default() -> Self {
        Self {
            skills: [0; 7],
            skills_percent: [100; 7],
            magic: 0,
            magic_percent: 100,
            max_health: 0,
            max_health_percent: 100,
            max_mana: 0,
            max_mana_percent: 100,
            resistances: Resistances::default(),
            amplified: Resistances::default(),
            charm_chance: 0,
            dealt_percent: 100,
            received_percent: 100,
            heals_percent: 100,
            healed_percent: 100,
            edge: Edge::default(),
        }
    }
}

/// What a condition does.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Work {
    /// Its presence is enough.
    Nothing,
    Damage {
        dose: Dose,
        every_ms: u32,
        /// Whether the first time also waits.
        delayed: bool,
    },
    /// Speed added: between `low` and `high` times what the creature has above
    /// 40, plus a fixed part.
    Speed {
        low: (f64, f64),
        high: (f64, f64),
    },
    Outfit(Outfit),
    /// Looks like a monster of this name, or like an item.
    Disguise {
        monster: Option<Box<str>>,
        item: u16,
    },
    Light {
        level: u8,
        color: u8,
    },
    /// Health and mana given back, and every how many milliseconds.
    Regeneration {
        health: (u32, u32),
        mana: (u32, u32),
    },
    Strength(Box<Strength>),
    /// Mana takes this much damage in the place of health.
    Shield(u32),
}

/// A condition someone may get.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Affliction {
    pub kind: Ailment,
    /// Two of one kind live together if these are not the same.
    pub slot: i8,
    pub variant: u32,
    /// Forever, when nothing says otherwise. Those that hurt end by
    /// themselves.
    pub lasts_ms: Option<u32>,
    pub work: Work,
    pub is_buff: bool,
}

impl Affliction {
    /// One that only has to be there.
    #[must_use]
    pub fn simple(kind: Ailment, lasts_ms: Option<u32>) -> Self {
        Self {
            kind,
            slot: 0,
            variant: 0,
            lasts_ms,
            work: Work::Nothing,
            is_buff: false,
        }
    }
}

/// A condition on a creature.
#[derive(Clone, Debug)]
pub struct Condition {
    pub kind: Ailment,
    pub slot: i8,
    pub variant: u32,
    /// [`u64::MAX`] for those that do not end by themselves.
    pub ends_at: u64,
    pub by: Option<CreatureId>,
    pub is_buff: bool,
    pub(crate) state: State,
}

#[derive(Clone, Debug)]
pub(crate) enum State {
    Nothing,
    /// Amounts to come, the next one last.
    Damage {
        rounds: Vec<u32>,
        every_ms: u32,
        next_at: u64,
    },
    Speed(i32),
    Outfit(Outfit),
    Light {
        level: u8,
        color: u8,
        fades_every_ms: u32,
        next_at: u64,
    },
    Regeneration {
        health: Recovery,
        mana: Recovery,
    },
    Strength(Box<Strength>),
    Shield {
        left: u32,
        whole: u32,
    },
}

/// Something that comes back little by little.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Recovery {
    amount: u32,
    every_ms: u32,
    next_at: u64,
}

impl Recovery {
    fn new((amount, every_ms): (u32, u32), now: u64) -> Self {
        Self {
            amount,
            every_ms,
            next_at: now + u64::from(every_ms),
        }
    }

    fn take(&mut self, now: u64) -> u32 {
        if self.amount == 0 || self.every_ms == 0 || self.next_at > now {
            return 0;
        }
        let times = (now - self.next_at) / u64::from(self.every_ms) + 1;
        self.next_at += times * u64::from(self.every_ms);
        let times = u32::try_from(times).unwrap_or(u32::MAX);
        self.amount.saturating_mul(times)
    }
}

impl Condition {
    /// What to put on the creature for it to go on as it is, with this much
    /// time left. `speed` is the one the creature has by itself.
    fn rest(&self, lasts_ms: u32, speed: u16) -> Affliction {
        let pair = |recovery: &Recovery| (recovery.amount, recovery.every_ms);
        let work = match &self.state {
            State::Nothing => Work::Nothing,
            State::Damage {
                rounds, every_ms, ..
            } => Work::Damage {
                dose: Dose::Rounds(rounds.iter().rev().copied().collect()),
                every_ms: *every_ms,
                delayed: true,
            },
            State::Speed(change) => {
                let whole = (0.0, f64::from(speed) + f64::from(*change));
                Work::Speed {
                    low: whole,
                    high: whole,
                }
            }
            State::Outfit(outfit) => Work::Outfit(*outfit),
            State::Light { level, color, .. } => Work::Light {
                level: *level,
                color: *color,
            },
            State::Regeneration { health, mana } => Work::Regeneration {
                health: pair(health),
                mana: pair(mana),
            },
            State::Strength(strength) => Work::Strength(strength.clone()),
            State::Shield { left, .. } => Work::Shield(*left),
        };
        Affliction {
            kind: self.kind,
            slot: self.slot,
            variant: self.variant,
            lasts_ms: Some(lasts_ms),
            work,
            is_buff: self.is_buff,
        }
    }

    /// Damage still to come.
    fn damage_left(&self) -> u64 {
        match &self.state {
            State::Damage { rounds, .. } => rounds.iter().map(|&hit| u64::from(hit)).sum(),
            _ => 0,
        }
    }

    /// Whether this one should take the place of an equal one.
    fn outdoes(&self, other: &Self) -> bool {
        match self.state {
            State::Damage { .. } => self.damage_left() > other.damage_left(),
            _ => self.ends_at >= other.ends_at,
        }
    }
}

/// Slowest and fastest a condition can make anyone.
const SPEED_FLOOR: f64 = 40.0;

impl World {
    /// Puts a condition on a creature. False if nothing changed, because it
    /// is immune or already has a stronger one.
    pub fn afflict(&mut self, id: CreatureId, what: &Affliction, by: Option<CreatureId>) -> bool {
        if self.is_immune(id, what.kind) || self.deflects(id, what, by) {
            return false;
        }
        let now = self.now;
        let Some(creature) = self.creatures.get(id).filter(|it| it.health() > 0) else {
            return false;
        };
        let cleansed = creature.player().and_then(|player| player.hunts.cleansed);
        if cleansed.is_some_and(|(kind, until)| kind == what.kind && until > now) {
            return false;
        }
        let lasts = what.lasts_ms.map_or(u64::MAX, u64::from);
        let state = match &what.work {
            Work::Nothing => State::Nothing,
            Work::Damage {
                dose,
                every_ms,
                delayed,
            } => State::Damage {
                rounds: dose.draw(&mut self.chance),
                every_ms: (*every_ms).max(1),
                next_at: now + if *delayed { u64::from(*every_ms) } else { 0 },
            },
            Work::Speed { low, high } => {
                let base = f64::from(creature.speed);
                let above = (base - SPEED_FLOOR).max(0.0);
                let part = |(times, plus): (f64, f64)| (times * above + plus - base).round();
                let (low, high) = (part(*low), part(*high));
                let share = f64::from(self.chance.between(0, 1000)) / 1000.0;
                // Rounded values far below the limits of the type.
                #[allow(clippy::cast_possible_truncation)]
                let change = (low + (high - low) * share) as i32;
                State::Speed(change)
            }
            Work::Outfit(outfit) => State::Outfit(*outfit),
            Work::Disguise { monster, item } => {
                let look = match monster {
                    Some(name) => match self.monster_kind(name) {
                        Some(kind) => kind.outfit,
                        None => return false,
                    },
                    None => Outfit {
                        item: *item,
                        ..Outfit::default()
                    },
                };
                State::Outfit(look)
            }
            Work::Light { level, color } => {
                let every = lasts.min(u64::from(u32::MAX)) / u64::from((*level).max(1));
                State::Light {
                    level: *level,
                    color: *color,
                    fades_every_ms: u32::try_from(every).unwrap_or(u32::MAX).max(1),
                    next_at: now + every.max(1),
                }
            }
            Work::Regeneration { health, mana } => State::Regeneration {
                health: Recovery::new(*health, now),
                mana: Recovery::new(*mana, now),
            },
            Work::Strength(strength) => State::Strength(strength.clone()),
            Work::Shield(whole) => State::Shield {
                left: *whole,
                whole: *whole,
            },
        };
        let condition = Condition {
            kind: what.kind,
            slot: what.slot,
            variant: what.variant,
            ends_at: now.saturating_add(lasts),
            by,
            is_buff: what.is_buff,
            state,
        };
        self.put_condition(id, condition)
    }

    fn put_condition(&mut self, id: CreatureId, condition: Condition) -> bool {
        let Some(creature) = self.creatures.get_mut(id) else {
            return false;
        };
        let kind = condition.kind;
        // One is the opposite of the other.
        let opposite = match kind {
            Ailment::Haste => Some(Ailment::Paralyze),
            Ailment::Paralyze => Some(Ailment::Haste),
            _ => None,
        };
        creature
            .conditions
            .retain(|other| Some(other.kind) != opposite);
        let same = |other: &&mut Condition| {
            (other.kind, other.slot, other.variant)
                == (condition.kind, condition.slot, condition.variant)
        };
        match creature.conditions.iter_mut().find(same) {
            Some(other) if !condition.outdoes(other) => return false,
            Some(other) => *other = condition,
            None => {
                creature.conditions.push(condition);
                if kind == Ailment::InFight {
                    self.show_mantra(id);
                }
            }
        }
        self.after_condition(id, kind);
        self.wake(id);
        true
    }

    /// Ends the conditions of a kind, whoever caused them. What comes from
    /// something worn stays until that is taken off.
    pub fn cure(&mut self, id: CreatureId, kind: Ailment) -> bool {
        self.end_conditions(id, |condition| {
            condition.kind == kind && condition.variant != crate::wearing::WORN
        })
    }

    pub fn end_conditions(
        &mut self,
        id: CreatureId,
        mut which: impl FnMut(&Condition) -> bool,
    ) -> bool {
        let Some(creature) = self.creatures.get_mut(id) else {
            return false;
        };
        let mut ended = Vec::new();
        creature.conditions.retain(|condition| {
            let ends = which(condition);
            if ends {
                ended.push(condition.kind);
            }
            !ends
        });
        for &kind in &ended {
            self.after_condition(id, kind);
        }
        if ended.contains(&Ailment::InFight) {
            self.show_mantra(id);
        }
        !ended.is_empty()
    }

    /// The condition of a kind that lasts the longest.
    #[must_use]
    pub fn condition(&self, id: CreatureId, kind: Ailment) -> Option<&Condition> {
        self.creature(id)?
            .conditions
            .iter()
            .filter(|condition| condition.kind == kind)
            .max_by_key(|condition| condition.ends_at)
    }

    /// The conditions a player takes along when it leaves: all that end by
    /// themselves.
    #[must_use]
    pub fn lasting_conditions(&self, id: CreatureId) -> Vec<Affliction> {
        let Some(creature) = self.creature(id) else {
            return Vec::new();
        };
        let conditions = creature.conditions.iter();
        conditions
            .filter(|condition| condition.ends_at != u64::MAX || condition.damage_left() > 0)
            .filter_map(|condition| {
                let left = u32::try_from(self.time_left(condition)).unwrap_or(u32::MAX);
                (left > 0).then(|| condition.rest(left, creature.speed))
            })
            .collect()
    }

    /// What is left of a magic shield and all it had; nothing for one that
    /// has no limit.
    #[must_use]
    pub fn magic_shield(&self, id: CreatureId) -> Option<(u32, u32)> {
        match self.condition(id, Ailment::ManaShield)?.state {
            State::Shield { left, whole } => Some((left, whole)),
            _ => None,
        }
    }

    /// Wears a magic shield out by this much.
    pub(crate) fn wear_shield(&mut self, id: CreatureId, amount: u32) {
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let mut over = false;
        for condition in &mut creature.conditions {
            if let State::Shield { left, .. } = &mut condition.state {
                *left = left.saturating_sub(amount);
                over = *left == 0;
            }
        }
        if over {
            self.cure(id, Ailment::ManaShield);
        }
    }

    #[must_use]
    pub fn has_condition(&self, id: CreatureId, kind: Ailment) -> bool {
        self.condition(id, kind).is_some()
    }

    /// Milliseconds until a condition ends.
    #[must_use]
    pub fn time_left(&self, condition: &Condition) -> u64 {
        condition.ends_at.saturating_sub(self.now)
    }

    /// Makes what depends on a kind of condition agree with those there are.
    fn after_condition(&mut self, id: CreatureId, kind: Ailment) {
        match kind {
            Ailment::Haste | Ailment::Paralyze => self.refresh_speed(id),
            Ailment::Outfit | Ailment::Invisible => self.emit(GameEvent::OutfitChanged { id }),
            Ailment::Light => self.emit(GameEvent::LightChanged { id }),
            Ailment::Attributes => {
                self.refresh_limits(id);
                self.emit(GameEvent::SkillsChanged { id });
            }
            _ => {}
        }
        self.tell_once(GameEvent::ConditionsChanged { id });
    }

    /// Lets time pass for the conditions of a creature.
    pub(crate) fn run_conditions(&mut self, id: CreatureId) {
        let now = self.now;
        let (mut harm, mut given) = (Vec::new(), (0_u32, 0_u32));
        let mut dimmed = false;
        let unix = self.unix_time();
        let here = self.creature(id).map(|creature| {
            let premium = creature
                .player()
                .map(|it| u64::from(it.premium_until) > unix);
            (creature.position(), premium)
        });
        // Nobody recovers from food in a protection zone, unless it is one to
        // rest in.
        let food = match here {
            Some((at, _)) if !self.is_safe_zone(at) => 1,
            Some((at, Some(premium))) if self.is_resting_area(at) => 1 + u32::from(premium),
            _ => 0,
        };
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        for condition in &mut creature.conditions {
            match &mut condition.state {
                State::Damage {
                    rounds,
                    every_ms,
                    next_at,
                } => {
                    if *next_at <= now {
                        *next_at = now + u64::from(*every_ms);
                        if let (Some(hit), Some(element)) = (rounds.pop(), condition.kind.element())
                        {
                            harm.push((element, hit, condition.by));
                        }
                        if rounds.is_empty() {
                            condition.ends_at = now;
                        }
                    }
                }
                State::Light {
                    level,
                    fades_every_ms,
                    next_at,
                    ..
                } => {
                    while *next_at <= now && *level > 0 {
                        *next_at += u64::from(*fades_every_ms);
                        *level -= 1;
                        dimmed = true;
                    }
                }
                State::Regeneration { health, mana } => {
                    let (more_health, more_mana) = (health.take(now), mana.take(now));
                    let is_food = condition.kind == Ailment::Regeneration && condition.slot == 0;
                    let times = if is_food { food } else { 1 };
                    given.0 = given.0.saturating_add(more_health * times);
                    given.1 = given.1.saturating_add(more_mana * times);
                }
                _ => {}
            }
        }
        if dimmed {
            self.emit(GameEvent::LightChanged { id });
        }
        self.end_conditions(id, |condition| condition.ends_at <= now);
        self.recover(id, given.0, given.1);
        for (element, hit, by) in harm {
            self.suffer(id, element, hit, by);
        }
    }

    /// Speed with what the creature wears and has on it.
    pub(crate) fn refresh_speed(&mut self, id: CreatureId) {
        let worn = self.gear_speed(id) + self.mount_speed(id);
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let changes = creature.conditions.iter().map(|it| match it.state {
            State::Speed(change) => change,
            _ => 0,
        });
        // What slows down leaves some speed to who had any.
        let floor = i32::from(creature.speed > 0);
        let total = (i32::from(creature.speed) + worn + changes.sum::<i32>()).max(floor);
        let total = total.saturating_add(creature.given_speed).max(0);
        let total = u16::try_from(total).unwrap_or(u16::MAX);
        if std::mem::replace(&mut creature.pace, total) != total {
            self.emit(GameEvent::SpeedChanged { id });
        }
    }

    /// What a magic field does to who enters it.
    pub(crate) fn enter_field(&mut self, id: CreatureId) {
        let Some(position) = self.creature(id).map(crate::Creature::position) else {
            return;
        };
        let burn = self.stack(position).and_then(|mut stack| {
            stack.find_map(|item| {
                let burn = self.types.gear(item.type_id())?.burn?;
                Some((burn, self.maker_of(&item)))
            })
        });
        self.dissolve_walls(id, position);
        let Some((burn, maker)) = burn else { return };
        let by = maker.map(|it| it.id);
        let Some(kind) = Ailment::of(burn.element) else {
            return;
        };
        if burn.damage == 0
            || by == Some(id)
                && !self.realm.field_burns_owner()
                && (burn.element != Element::Fire || self.realm.is_peaceful())
        {
            return;
        }
        let damage = match burn.element {
            Element::Fire => self.fire_through(id, burn.damage.into()),
            _ => burn.damage.into(),
        };
        if damage == 0 {
            return;
        }
        let dose = if burn.times > 0 {
            Dose::Rounds(vec![damage; burn.times.into()])
        } else {
            Dose::Fading {
                total: (damage, damage),
                first: burn.first.into(),
            }
        };
        let affliction = Affliction {
            work: Work::Damage {
                dose,
                every_ms: burn.every_ms,
                delayed: false,
            },
            ..Affliction::simple(kind, None)
        };
        let by = by.filter(|&by| self.creatures.contains_key(by));
        // In some worlds what a player leaves soon stops harming others.
        if let Some(maker) = maker
            && let Some(lasts) = self.realm.field_burns_for()
            && maker.id != id
            && self.is_pvp(maker.id, id)
            && self.now > maker.at + lasts
        {
            return;
        }
        let Some(by) = by else {
            self.afflict(id, &affliction, None);
            return;
        };
        let is_pvp = by != id && self.is_pvp(by, id);
        let reaches = !is_pvp || maker.is_some_and(|it| self.field_reaches(it, id));
        if reaches && self.may_harm(by, id).is_ok() {
            if is_pvp {
                self.begin_fight(by, id);
            }
            self.afflict(id, &affliction, Some(by));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fading_damage_adds_up_to_about_the_amount() {
        for (amount, first) in [(100, 5), (100, 0), (20, 3), (1, 0), (1000, 20)] {
            let hits = fading(amount, first);
            let sum: u32 = hits.iter().sum();
            assert!(sum.abs_diff(amount) <= amount / 5 + 1, "{amount}: {sum}");
            assert!(hits.is_sorted_by(|one, next| one >= next));
            assert_eq!(hits.last(), Some(&1));
        }
        assert!(fading(u32::MAX, 1).len() <= MOST_ROUNDS);
    }

    #[test]
    fn kinds_and_numbers_agree() {
        for kind in Ailment::ALL {
            assert_eq!(Ailment::numbered(kind as u8), Some(kind));
        }
        assert_eq!(Ailment::numbered(0), None);
        assert_eq!(Ailment::of(Element::Earth), Some(Ailment::Poison));
        assert_eq!(Ailment::of(Element::Healing), None);
    }

    #[test]
    fn recovery_does_not_lose_time() {
        let mut recovery = Recovery::new((2, 300), 0);
        assert_eq!(recovery.take(299), 0);
        assert_eq!(recovery.take(1000), 6);
        assert_eq!(recovery.take(1100), 0);
        assert_eq!(recovery.take(1200), 2);
    }
}
