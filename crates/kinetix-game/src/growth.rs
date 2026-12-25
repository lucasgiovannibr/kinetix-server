// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a player can do with its level, skills and equipment, and how they
//! grow.

use kinetix_core::Element;
use kinetix_data::{
    gear::{Arm, Edge, FightSkill, Gear, Gift},
    proficiency::Gain,
};

use crate::{
    Creature, CreatureId, Feat, GameEvent, MessageKind, Player, Skill, Vocation, World,
    condition::State,
    inventory::slot,
    player::{level_for_experience, level_progress},
    vocation::FIRST_SKILL_LEVEL,
};

/// How much faster than usual players grow in this world.
#[derive(Clone, Debug, PartialEq)]
pub struct Rates {
    /// From each level on, in rising order.
    pub experience: Vec<(u32, f64)>,
    pub skill: f64,
    pub magic: f64,
    pub loot: f64,
    /// What each monster killed counts for in the bestiary.
    pub bestiary: u32,
    /// Of what kills teach about the weapon held.
    pub proficiency: f64,
    /// Whether the first levels learn faster.
    pub helps_beginners: bool,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            experience: Vec::new(),
            skill: 1.0,
            magic: 1.0,
            loot: 1.0,
            bestiary: 1,
            proficiency: 1.0,
            helps_beginners: false,
        }
    }
}

impl Rates {
    /// What is added to the experience of a level, in a hundred: twice as much
    /// for the first two, and a little less at each one until there is none.
    /// ASSUMED(15.40): the client only shows the number; the line between both
    /// ends is what players wrote down.
    fn head_start(&self, level: u32) -> u16 {
        const LAST: u32 = 50;
        let left = LAST - level.clamp(2, LAST);
        let percent = if self.helps_beginners {
            left * 100 / (LAST - 2)
        } else {
            0
        };
        u16::try_from(percent).unwrap_or(0)
    }

    fn experience_at(&self, level: u32) -> f64 {
        let steps = self.experience.iter().rev();
        steps
            .copied()
            .find_map(|(from, rate)| (from <= level).then_some(rate))
            .unwrap_or(1.0)
    }
}

/// Slots whose armor counts.
const ARMOR_SLOTS: [u8; 7] = [1, 2, 4, 7, 8, 9, 10];
const SKILL_NAMES: [&str; 7] = [
    "fist fighting",
    "club fighting",
    "sword fighting",
    "axe fighting",
    "distance fighting",
    "shielding",
    "fishing",
];
/// Speed of anyone at level 1.
const BASE_SPEED: u32 = 110;
/// Minutes of stamina above which premium players learn more.
const RESTED: u16 = 39 * 60;
/// Below these, everyone learns less.
pub(crate) const TIRED: u16 = 14 * 60;

/// What makes the experience of a kill worth more.
#[derive(Clone, Copy, Debug, Default)]
pub struct Prized {
    /// Number of the kind in the bestiary, or zero.
    pub race: u16,
    /// Whether it was a danger as a hazard says.
    pub is_hazardous: bool,
}

fn times(amount: u64, rate: f64) -> u64 {
    // Large amounts lose nothing that matters, and the result stops at the
    // limits of the type.
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        clippy::cast_precision_loss
    )]
    let result = (amount as f64 * rate).round() as u64;
    result
}

impl Player {
    /// Whether the level, magic level and vocation are enough to use something
    /// at full strength.
    #[must_use]
    pub fn meets(&self, gear: &Gear) -> bool {
        self.level >= gear.level.into()
            && self.magic.level >= gear.magic_level
            && gear.vocations.allow(self.vocation)
    }

    /// The element whose spells its stance makes better.
    #[must_use]
    pub fn stance(&self) -> Option<Element> {
        self.stance
    }

    /// How much stamina changes the experience of a hunt.
    fn restedness(&self, unix: u64) -> f64 {
        let premium = u64::from(self.premium_until) > unix;
        match self.stamina_minutes {
            minutes if minutes > RESTED && premium => 1.5,
            minutes if minutes > TIRED => 1.0,
            _ => 0.5,
        }
    }

    /// Progress to the next level of a skill, in hundredths of a percent.
    #[must_use]
    pub fn skill_progress(&self, skill: usize) -> u16 {
        let vocation = Vocation::get(self.vocation);
        self.skills.get(skill).map_or(0, |known| {
            progress(
                known.tries,
                vocation.tries_for(skill, known.level.saturating_add(1)),
            )
        })
    }

    #[must_use]
    pub fn magic_progress(&self) -> u16 {
        let next = Vocation::get(self.vocation).mana_for(self.magic.level.saturating_add(1));
        progress(self.magic.tries, next)
    }
}

fn progress(done: u64, needed: u64) -> u16 {
    const WHOLE: u128 = 10_000;
    let part = u128::from(done) * WHOLE / u128::from(needed.max(1));
    u16::try_from(part.min(WHOLE)).unwrap_or(0)
}

impl World {
    pub(crate) fn gear_in(&self, id: CreatureId, slot: u8) -> Option<(u16, &Gear)> {
        let type_id = self.body(id)?.get(usize::from(slot))?.as_ref()?.type_id;
        Some((type_id, self.types.gear(type_id)?))
    }

    /// Everything worn that the player is able to benefit from.
    pub(crate) fn worn_gear(&self, id: CreatureId) -> impl Iterator<Item = &Gear> + '_ {
        let imbued = self.worn_imbuements(id).map(|imbuement| &imbuement.gear);
        self.bare_gear(id).chain(imbued)
    }

    /// The same, without what was put on it.
    fn bare_gear(&self, id: CreatureId) -> impl Iterator<Item = &Gear> + '_ {
        let player = self.creature(id).and_then(Creature::player);
        (1..=slot::EXTRA)
            .filter_map(move |slot| self.gear_in(id, slot))
            .map(|(_, gear)| gear)
            .filter(move |gear| {
                player.is_some_and(|player| player.meets(gear))
                    && !matches!(gear.arm, Arm::Ammunition(_))
            })
    }

    /// The weapon in either hand.
    pub(crate) fn weapon(&self, id: CreatureId) -> Option<(u8, u16, &Gear)> {
        [slot::LEFT_HAND, slot::RIGHT_HAND]
            .into_iter()
            .filter_map(|slot| {
                self.gear_in(id, slot)
                    .map(|(item, gear)| (slot, item, gear))
            })
            .find(|(_, _, gear)| {
                matches!(
                    gear.arm,
                    Arm::Melee(_) | Arm::Launcher(_) | Arm::Thrown | Arm::Wand
                )
            })
    }

    fn shield(&self, id: CreatureId) -> Option<&Gear> {
        [slot::RIGHT_HAND, slot::LEFT_HAND]
            .into_iter()
            .filter_map(|slot| self.gear_in(id, slot))
            .map(|(_, gear)| gear)
            .find(|gear| matches!(gear.arm, Arm::Shield | Arm::Spellbook))
    }

    pub(crate) fn has_shield(&self, id: CreatureId) -> bool {
        self.shield(id)
            .is_some_and(|gear| gear.arm == Arm::Shield || gear.defense > 0)
    }

    fn strengths(&self, id: CreatureId) -> impl Iterator<Item = &crate::condition::Strength> + '_ {
        self.creature(id)
            .into_iter()
            .flat_map(|creature| &creature.conditions)
            .filter_map(|condition| match &condition.state {
                State::Strength(strength) => Some(&**strength),
                _ => None,
            })
    }

    /// Level of a skill with everything that changes it.
    #[must_use]
    pub fn skill_level(&self, id: CreatureId, skill: usize) -> u16 {
        let base = self
            .creature(id)
            .and_then(Creature::player)
            .and_then(|player| player.skills.get(skill))
            .map_or(0, |skill| skill.level);
        let player = self.creature(id).and_then(Creature::player);
        let loyal = player.map_or(0, |player| player.loyal_skill(skill));
        let worn = self.worn_gear(id).filter_map(|gear| gear.skills.get(skill));
        let mut level = i64::from(loyal) + worn.map(|&extra| i64::from(extra)).sum::<i64>();
        for strength in self.strengths(id) {
            let percent = strength.skills_percent.get(skill).copied().unwrap_or(100);
            let extra = strength.skills.get(skill).copied().unwrap_or(0);
            level += i64::from(extra) + i64::from(base) * (i64::from(percent) - 100) / 100;
        }
        level += self.wheel_skill(id, skill) + self.perk_skill(id, skill);
        u16::try_from(level.max(0)).unwrap_or(u16::MAX)
    }

    /// Magic level with everything that changes it.
    #[must_use]
    pub fn magic_level(&self, id: CreatureId) -> u16 {
        let base = self
            .creature(id)
            .and_then(Creature::player)
            .map_or(0, |player| player.magic.level);
        let player = self.creature(id).and_then(Creature::player);
        let loyal = player.map_or(0, Player::loyal_magic);
        let worn = self.worn_gear(id).map(|gear| i64::from(gear.magic));
        let mut level = i64::from(loyal) + worn.sum::<i64>();
        for strength in self.strengths(id) {
            level += i64::from(strength.magic)
                + i64::from(base) * (i64::from(strength.magic_percent) - 100) / 100;
        }
        level += self.wheel_magic(id) + i64::from(self.perk(id, Gain::Magic));
        u16::try_from(level.max(0)).unwrap_or(u16::MAX)
    }

    /// Magic level for damage of an element, or for healing.
    #[must_use]
    pub fn magic_level_of(&self, id: CreatureId, element: Element) -> u16 {
        let worn = self.worn_gear(id);
        let extra: i32 = worn
            .map(|gear| i32::from(gear.element_magic.get(element)))
            .sum();
        let perks = self.perk(id, Gain::ElementMagic(element));
        let extra = extra + i32::try_from(perks).unwrap_or(0) + self.wheel_magic_of(id, element);
        let whole = i32::from(self.magic_level(id)) + extra;
        u16::try_from(whole.max(0)).unwrap_or(u16::MAX)
    }

    /// The element the weapon of a monk gives to spells.
    #[must_use]
    pub fn weapon_bond(&self, id: CreatureId) -> Option<Element> {
        self.weapon(id).and_then(|(_, _, gear)| gear.bond)
    }

    /// Where the edge of a player comes from: itself, what it wears, the
    /// imbuements it has, its wheel and the perks of its weapon.
    #[must_use]
    pub fn edge_sources(&self, id: CreatureId) -> [Edge; 5] {
        let gear = self.bare_gear(id).map(|gear| gear.edge);
        let mut worn = Edge::default();
        for more in gear {
            worn.add(more);
        }
        let mut imbued = Edge::default();
        for more in self.worn_imbuements(id) {
            imbued.add(more.gear.edge);
        }
        [
            Self::OWN_EDGE,
            worn,
            imbued,
            self.wheel_edge(id),
            self.perk_edge(id),
        ]
    }

    /// ASSUMED(15.40): every character has 5% for 10% more.
    const OWN_EDGE: Edge = Edge {
        critical_chance: 500,
        critical_damage: 1_000,
        life_leech: 0,
        mana_leech: 0,
    };

    /// What makes the blows of a creature better.
    #[must_use]
    pub fn edge(&self, id: CreatureId) -> Edge {
        let Some(creature) = self.creature(id) else {
            return Edge::default();
        };
        if let Some(monster) = creature.monster() {
            let more = match self.might(id) {
                Some(crate::Might::Overpower) => crate::soul::OVERPOWER,
                _ => (0, 0),
            };
            return Edge {
                critical_chance: monster.kind.critical_chance.saturating_add(more.0),
                critical_damage: more.1,
                ..Edge::default()
            };
        }
        let mut edge = Self::OWN_EDGE;
        let worn = self.worn_gear(id).map(|gear| gear.edge);
        for more in worn.chain(self.strengths(id).map(|strength| strength.edge)) {
            edge.add(more);
        }
        edge.add(self.wheel_edge(id));
        edge.add(self.perk_edge(id));
        edge
    }

    /// Hundredths of its damage a creature deals.
    pub(crate) fn strength_dealt(&self, id: CreatureId) -> u32 {
        let own = self.enraged(id, self.forge_attack(id), true);
        let own = own * self.echo_attack(id) / 100;
        self.strengths(id).fold(own, |percent, strength| {
            percent * u32::from(strength.dealt_percent) / 100
        })
    }

    /// Hundredths of its damage of an element, for what makes it stronger.
    pub(crate) fn amplified(&self, id: CreatureId, element: kinetix_core::Element) -> u32 {
        self.strengths(id).fold(100, |percent, strength| {
            let more = 100 + i32::from(strength.amplified.get(element));
            percent * u32::try_from(more).unwrap_or(0) / 100
        })
    }

    pub(crate) fn lucky_charms(&self, id: CreatureId) -> u32 {
        let strengths = self.strengths(id);
        strengths.map(|it| u32::from(it.charm_chance)).sum()
    }

    pub(crate) fn strength_received(&self, id: CreatureId) -> u32 {
        let own = self.enraged(id, 100, false);
        self.strengths(id).fold(own, |percent, strength| {
            percent * u32::from(strength.received_percent) / 100
        })
    }

    /// Healing between two creatures, with all that changes it.
    pub(crate) fn healing(&self, by: Option<CreatureId>, id: CreatureId, amount: u32) -> u32 {
        let given = by.map_or(100, |by| {
            self.strengths(by).fold(100, |percent, strength| {
                percent * u32::from(strength.heals_percent) / 100
            })
        });
        let received = self.strengths(id).fold(100, |percent, strength| {
            percent * u32::from(strength.healed_percent) / 100
        });
        let sustained = by
            .filter(|&by| self.is_monk(by))
            .and_then(|by| Some((by, self.creature(by)?.player()?.virtue)))
            .filter(|&(_, virtue)| virtue == crate::Virtue::Sustain)
            .map_or(100, |(by, _)| if self.is_serene(by) { 170 } else { 135 });
        let share = crate::combat::share;
        share(share(share(amount, given), received), sustained)
    }

    pub(crate) fn gear_speed(&self, id: CreatureId) -> i32 {
        self.worn_gear(id).map(|gear| i32::from(gear.speed)).sum()
    }

    #[must_use]
    pub fn armor(&self, id: CreatureId) -> u32 {
        match self.creature(id).and_then(Creature::monster) {
            Some(monster) => crate::combat::share(monster.kind.armor, self.forge_defense(id)),
            None => ARMOR_SLOTS
                .into_iter()
                .filter_map(|slot| self.gear_in(id, slot))
                .map(|(_, gear)| u32::from(gear.armor))
                .sum(),
        }
    }

    /// The most a block can stop.
    #[must_use]
    pub fn defense(&self, id: CreatureId) -> u32 {
        const BARE_HANDS: f64 = 7.0;
        if let Some(creature) = self.creature(id)
            && let Some(monster) = creature.monster()
        {
            let defense = crate::combat::share(monster.kind.defense, self.forge_defense(id));
            return defense.saturating_add_signed(creature.extra_defense());
        }
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return 0;
        };
        let weapon = self.weapon(id).map(|(_, _, gear)| gear);
        let extra = weapon.map_or(0.0, |gear| f64::from(gear.extra_defense));
        let extra = extra + self.perk_defense(id);
        let (value, skill, scale) = if let Some(shield) = self.shield(id) {
            (
                f64::from(shield.defense) + extra,
                FightSkill::Shielding,
                0.16,
            )
        } else if let Some(weapon) = weapon {
            let skill = match weapon.arm {
                Arm::Melee(skill) => skill,
                Arm::Launcher(_) | Arm::Thrown => FightSkill::Distance,
                _ => FightSkill::Fist,
            };
            let scale = if weapon.defense > 0 { 0.146 } else { 0.15 };
            (f64::from(weapon.defense) + extra, skill, scale)
        } else {
            (BARE_HANDS, FightSkill::Fist, 0.15)
        };
        // Who is busy attacking defends half as well.
        let attacking = self.now < player.swung_at + crate::swing::EVERY && player.swung_at > 0;
        let factor = if attacking { 0.5 } else { 1.0 };
        let skill = f64::from(self.skill_level(id, skill as usize));
        let defense = (skill / 4.0 + 2.23) * value * factor * scale;
        // Small and not negative by construction.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let defense = defense.max(0.0) as u32;
        defense
    }

    /// Percentage of any damage that shielding takes away.
    #[must_use]
    pub fn mitigation(&self, id: CreatureId) -> f64 {
        let Some(creature) = self.creature(id) else {
            return 0.0;
        };
        if let Some(monster) = creature.monster() {
            return monster.kind.mitigation * f64::from(self.forge_defense(id)) / 100.0;
        }
        let Some(player) = creature.player() else {
            return 0.0;
        };
        // ASSUMED(15.40): there is no fighting mode any more and Canary keeps
        // the numbers of the attacking one.
        const FIGHTING: f64 = 0.8;
        let rules = Vocation::get(player.vocation).mitigation;
        let weapon = self.weapon(id).map(|(_, _, gear)| gear);
        let shield = self.shield(id);
        let ranged = weapon.is_some_and(|gear| matches!(gear.arm, Arm::Launcher(_)))
            || shield.is_some_and(|gear| gear.arm == Arm::Spellbook);
        let (factor, defense) = match (shield, weapon) {
            (Some(shield), weapon) => (
                rules.shield,
                f64::from(shield.defense)
                    + weapon.map_or(0.0, |gear| f64::from(gear.extra_defense)),
            ),
            (None, Some(weapon)) => (
                rules.weapon,
                f64::from(weapon.defense) + f64::from(weapon.extra_defense),
            ),
            (None, None) => (rules.shield, 0.0),
        };
        let defense = defense + self.perk_defense(id);
        let skill =
            f64::from(self.skill_level(id, FightSkill::Shielding as usize)) * rules.skill / 100.0;
        let distance = if ranged { rules.weapon } else { 1.0 };
        let more = self.powers(id).map_or(0, |powers| powers.mitigation);
        let whole = (skill + factor * defense / 100.0) * FIGHTING * distance;
        let whole = whole * (1.0 + f64::from(more) / 10_000.0);
        (whole * 100.0).ceil() / 100.0
    }

    /// Percentage of an element that does nothing to a creature.
    #[must_use]
    pub fn resistance(&self, id: CreatureId, element: Element) -> i32 {
        let own = match self.creature(id).and_then(Creature::monster) {
            Some(monster) => i32::from(monster.kind.resistances.get(element)),
            None => {
                // Each piece takes its part of what the others let through.
                let through = self.worn_gear(id).fold(100.0, |through: f64, gear| {
                    through * (1.0 - f64::from(gear.resistances.get(element)) / 100.0)
                });
                // Between -100 and 100 by far.
                #[allow(clippy::cast_possible_truncation)]
                let resistance = (100.0 - through).round() as i32;
                resistance
            }
        };
        let strengths = self.strengths(id);
        own + strengths
            .map(|strength| i32::from(strength.resistances.get(element)))
            .sum::<i32>()
    }

    /// Whether a kind of condition never gets hold of a creature.
    #[must_use]
    pub fn is_immune(&self, id: CreatureId, kind: crate::Ailment) -> bool {
        if let Some(monster) = self.creature(id).and_then(Creature::monster)
            && monster.kind.immunities.contains(&kind)
        {
            return true;
        }
        let gift = match kind {
            crate::Ailment::Drunk => Some(Gift::Sobriety),
            crate::Ailment::Drown => Some(Gift::Breath),
            _ => None,
        };
        gift.is_some_and(|gift| self.has_gift(id, gift))
            || kind
                .element()
                .is_some_and(|element| self.resistance(id, element) >= 100)
    }

    /// What a player learns at its level and what stamina makes of it, both in
    /// hundredths of the usual.
    #[must_use]
    pub fn experience_rates(&self, id: CreatureId) -> (u16, u16) {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return (100, 100);
        };
        let hundredths = |rate: f64| u16::try_from(times(100, rate)).unwrap_or(u16::MAX);
        let rest = player.restedness(self.unix_time());
        (
            hundredths(self.rates.experience_at(player.level) * self.feast()),
            hundredths(rest),
        )
    }

    /// How much more everyone learns while an event lasts.
    fn feast(&self) -> f64 {
        f64::from(self.event_experience.unwrap_or(100)) / 100.0
    }

    /// Changes what everyone learns, in hundredths of the usual.
    pub fn set_event_experience(&mut self, percent: u16) {
        let event = Some(percent).filter(|&percent| percent != 100);
        if event != self.event_experience {
            self.event_experience = event;
            let players = self
                .creatures
                .iter()
                .filter(|(_, it)| it.player().is_some());
            let players: Vec<_> = players.map(|(id, _)| id).collect();
            for id in players {
                self.tell_once(GameEvent::StatsChanged { id });
            }
        }
    }

    /// What a player learns more for being of a low level, in a hundred.
    #[must_use]
    pub fn head_start(&self, id: CreatureId) -> u16 {
        let player = self.creature(id).and_then(Creature::player);
        player.map_or(0, |player| self.rates.head_start(player.level))
    }

    /// Gives experience as it is, without any rate.
    pub fn add_experience(&mut self, id: CreatureId, amount: u64) {
        self.gain_experience(id, amount, 0);
    }

    /// Experience with what a mastery added to it, in thousandths.
    pub(crate) fn gain_experience(&mut self, id: CreatureId, amount: u64, mastery: u16) {
        self.set_experience(id, |experience| experience.saturating_add(amount));
        if amount == 0 {
            return;
        }
        const COLOR: u8 = 215;
        if let Some(victim) = self.named(id)
            && let Some(position) = self.creature(id).map(Creature::position)
        {
            self.emit(GameEvent::Learned {
                who: victim,
                position,
                experience: amount,
                mastery,
                color: COLOR,
            });
        }
    }

    /// Experience of a monster, with the rates of the world and of the player.
    pub(crate) fn learn(&mut self, id: CreatureId, amount: u64, from: Prized) {
        let race = from.race;
        let unix = self.unix_time();
        let prey = self.prey_bonus(id, race, crate::PreyBonus::Experience);
        let boosted = race != 0 && race == self.boosted.beast;
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return;
        };
        let rest = player.restedness(unix);
        let rate = self.rates.experience_at(player.level) * self.feast() * rest;
        let rate = rate * f64::from(100 + prey) / 100.0;
        let more = player.boosts().percent() + u32::from(self.rates.head_start(player.level));
        let rate = rate * f64::from(100 + more) / 100.0;
        let hazard = match from.is_hazardous {
            true => self.hazard_experience(id),
            false => 1_000,
        };
        let rate = rate * f64::from(hazard) / 1_000.0;
        let mastery = self.animus_bonus(id, race);
        let rate = rate * f64::from(1_000 + u32::from(mastery)) / 1_000.0;
        let gained = times(amount, if boosted { rate * 2.0 } else { rate });
        // Earning as much as the level brings the soul back for a while.
        const SOUL_MS: u64 = 4 * 60_000;
        let now = self.now;
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut)
            && gained >= player.level.into()
        {
            if player.soul_until <= now {
                player.soul_at = now + u64::from(Vocation::get(player.vocation).soul_every());
            }
            player.soul_until = now + SOUL_MS;
        }
        self.gain_experience(id, gained, mastery);
        self.tire(id);
    }

    /// Hunting takes a minute of stamina each minute.
    fn tire(&mut self, id: CreatureId) {
        const MINUTE: u64 = 60_000;
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if player.hunted_at > 0 && now < player.hunted_at + MINUTE {
            return;
        }
        let minutes = match player.hunted_at {
            0 => 1,
            before => u16::try_from((now - before) / MINUTE).map_or(2, |passed| passed.min(2)),
        };
        player.hunted_at = now.max(1);
        player.pass_boosts(minutes);
        player.stamina_minutes = player.stamina_minutes.saturating_sub(minutes);
        self.tell_once(GameEvent::StatsChanged { id });
        self.pass_prey_time(id, minutes * 60);
    }

    pub(crate) fn set_experience(&mut self, id: CreatureId, change: impl FnOnce(u64) -> u64) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        player.experience = change(player.experience);
        let before = player.level;
        let level = level_for_experience(player.experience);
        player.level = level;
        self.tell_once(GameEvent::StatsChanged { id });
        if level == before {
            return;
        }
        self.outgrow_blessing(id, before, level);
        self.refresh_limits(id);
        if let Some(creature) = self.creatures.get_mut(id) {
            let speed = BASE_SPEED + level - 1;
            creature.speed = u16::try_from(speed).unwrap_or(u16::MAX);
            if level > before {
                creature.gain_health(u32::MAX);
                if let Some(player) = creature.player_mut() {
                    player.mana = player.max_mana;
                }
            }
        }
        self.refresh_speed(id);
        self.emit(GameEvent::HealthChanged { id });
        self.emit(GameEvent::SkillsChanged { id });
        let verb = if level > before {
            "advanced"
        } else {
            "were downgraded"
        };
        let text = format!("You {verb} from Level {before} to Level {level}.");
        self.tell(id, MessageKind::Event, &text);
        if level > before {
            self.celebrate_feat(id, Feat::Level(level));
            self.triggers.push_back(crate::Trigger::Advance {
                id,
                skill: None,
                from: before,
                to: level,
            });
        }
    }

    /// Makes the limits of health, mana and weight agree with the level.
    pub fn refresh_limits(&mut self, id: CreatureId) {
        let (mut health, mut mana) = ((0_i64, 100_i64), (0_i64, 100_i64));
        for strength in self.strengths(id) {
            health.0 += i64::from(strength.max_health);
            health.1 += i64::from(strength.max_health_percent) - 100;
            mana.0 += i64::from(strength.max_mana);
            mana.1 += i64::from(strength.max_mana_percent) - 100;
        }
        let mut capacity = 0;
        if let Some(powers) = self.powers(id) {
            health.0 += i64::from(powers.health);
            mana.0 += i64::from(powers.mana);
            capacity = powers.capacity;
        }
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let Some(player) = creature.player_mut() else {
            return;
        };
        let vocation = Vocation::get(player.vocation);
        let changed = |base: u32, (extra, percent): (i64, i64)| {
            let total = i64::from(base) * percent.max(1) / 100 + extra;
            u32::try_from(total.max(1)).unwrap_or(u32::MAX)
        };
        player.max_mana = changed(vocation.max_mana(player.level), mana);
        player.mana = player.mana.min(player.max_mana);
        player.capacity = (vocation.capacity(player.level) + capacity).saturating_mul(100);
        let max_health = changed(vocation.max_health(player.level), health);
        creature.set_max_health(max_health);
        self.tell_once(GameEvent::StatsChanged { id });
    }

    /// Counts tries towards the next level of a skill.
    pub fn train(&mut self, id: CreatureId, skill: usize, tries: u64) {
        let tries = times(tries, self.rates.skill * self.festivity.skill());
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let vocation = Vocation::get(player.vocation);
        let Some(known) = player.skills.get_mut(skill) else {
            return;
        };
        let before = known.level;
        climb(known, tries, |level| vocation.tries_for(skill, level));
        let after = known.level;
        self.tell_once(GameEvent::SkillsChanged { id });
        if after > before {
            let name = SKILL_NAMES.get(skill).copied().unwrap_or_default();
            let text = format!("You advanced to {name} level {after}.");
            self.tell(id, MessageKind::Event, &text);
            self.celebrate_feat(id, Feat::Skill(Some(skill), after));
            self.triggers.push_back(crate::Trigger::Advance {
                id,
                skill: u8::try_from(skill).ok(),
                from: before.into(),
                to: after.into(),
            });
        }
    }

    /// Counts what was trained while away, up to a level, and tells the
    /// result. Magic is the one after all skills. False if nothing changed.
    pub fn train_away(&mut self, id: CreatureId, skill: usize, tries: u64, most: u16) -> bool {
        const MAGIC: u8 = 13;
        // What counts is the event of when it comes back.
        let tries = times(tries, self.festivity.skill());
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let vocation = Vocation::get(player.vocation);
        let is_magic = skill == player.skills.len();
        let known = if is_magic {
            Some(&mut player.magic)
        } else {
            player.skills.get_mut(skill)
        };
        let needed = |level| match is_magic {
            true => vocation.mana_for(level),
            false => vocation.tries_for(skill, level),
        };
        let Some(known) = known.filter(|known| known.level < most && tries > 0) else {
            return false;
        };
        let before = *known;
        climb(known, tries, needed);
        if known.level >= most {
            *known = Skill {
                level: most,
                tries: 0,
            };
        }
        let after = *known;
        if after == before {
            return false;
        }
        self.tell_once(GameEvent::StatsChanged { id });
        self.tell_once(GameEvent::SkillsChanged { id });
        let name = SKILL_NAMES.get(skill).copied().unwrap_or("magic");
        let mut capital = name.to_owned();
        if let Some(first) = capital.get_mut(..1) {
            first.make_ascii_uppercase();
        }
        let progress = |skill: Skill| {
            let hundredths = u128::from(skill.tries) * 10_000
                / u128::from(needed(skill.level.saturating_add(1)).max(1));
            let (whole, rest) = (hundredths / 100, hundredths % 100);
            let next = skill.level.saturating_add(1);
            format!(
                "level {} (with {whole}.{rest:02}% progress towards level {next})",
                skill.level
            )
        };
        let text = format!(
            "Your {capital} skill changed from {} to {}.",
            progress(before),
            progress(after)
        );
        if after.level > before.level {
            self.triggers.push_back(crate::Trigger::Advance {
                id,
                skill: match is_magic {
                    true => Some(MAGIC),
                    false => u8::try_from(skill).ok(),
                },
                from: before.level.into(),
                to: after.level.into(),
            });
        }
        self.tell(id, MessageKind::Event, &text);
        true
    }

    /// Changes for how many minutes it may still train while away.
    pub fn change_training_time(&mut self, id: CreatureId, minutes: i32) {
        /// Twelve hours.
        const MOST: u16 = 720;
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            let left = i32::from(player.offline_training_minutes).saturating_add(minutes);
            let left = left.clamp(0, MOST.into());
            player.offline_training_minutes = u16::try_from(left).unwrap_or(MOST);
        }
        self.tell_once(GameEvent::StatsChanged { id });
    }

    /// Gives a skill a level, with part of the way to the next one. The magic
    /// level is the one after all skills.
    pub fn set_skill(&mut self, id: CreatureId, skill: usize, level: u16, tries: u64) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let known = if skill == player.skills.len() {
            Some(&mut player.magic)
        } else {
            player.skills.get_mut(skill)
        };
        if let Some(known) = known {
            *known = Skill { level, tries };
        }
        self.tell_once(GameEvent::StatsChanged { id });
        self.tell_once(GameEvent::SkillsChanged { id });
    }

    /// Changes the most mana until the level or what is worn changes.
    pub fn set_max_mana(&mut self, id: CreatureId, most: u32) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.max_mana = most;
            player.mana = player.mana.min(most);
        }
        self.tell_once(GameEvent::StatsChanged { id });
    }

    /// The same for the weight it can carry, in hundredths of an ounce.
    pub fn set_capacity(&mut self, id: CreatureId, most: u32) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.capacity = most;
        }
        self.tell_once(GameEvent::StatsChanged { id });
    }

    /// Spends mana; what is spent teaches magic.
    ///
    /// # Errors
    /// Fails if there is not enough.
    pub fn spend_mana(&mut self, id: CreatureId, amount: u32) -> Result<(), crate::Refusal> {
        let player = self
            .creatures
            .get_mut(id)
            .and_then(Creature::player_mut)
            .ok_or(crate::Refusal::NotPossible)?;
        player.mana = player
            .mana
            .checked_sub(amount)
            .ok_or(crate::Refusal::NotEnoughMana)?;
        if amount > 0 {
            self.study(id, amount.into());
        }
        Ok(())
    }

    /// Counts mana as if it had been spent on spells.
    pub fn study(&mut self, id: CreatureId, mana: u64) {
        let rate = self.rates.magic * self.festivity.skill();
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let vocation = Vocation::get(player.vocation);
        let before = player.magic.level;
        climb(&mut player.magic, times(mana, rate), |level| {
            vocation.mana_for(level)
        });
        let after = player.magic.level;
        self.tell_once(GameEvent::StatsChanged { id });
        self.tell_once(GameEvent::SkillsChanged { id });
        if after > before {
            const MAGIC: u8 = 13;
            let text = format!("You advanced to magic level {after}.");
            self.tell(id, MessageKind::Event, &text);
            self.celebrate_feat(id, Feat::Skill(None, after));
            self.triggers.push_back(crate::Trigger::Advance {
                id,
                skill: Some(MAGIC),
                from: before.into(),
                to: after.into(),
            });
        }
    }

    /// Takes part of everything learned, in hundredths of a percent.
    pub(crate) fn unlearn(&mut self, id: CreatureId, hundredths: u32) {
        let part = f64::from(hundredths.min(10_000)) / 10_000.0;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let vocation = Vocation::get(player.vocation);
        for (index, skill) in player.skills.iter_mut().enumerate() {
            fall_back(skill, FIRST_SKILL_LEVEL, part, |level| {
                vocation.tries_for(index, level)
            });
        }
        fall_back(&mut player.magic, 0, part, |level| vocation.mana_for(level));
        let lost = times(player.experience, part);
        self.set_experience(id, |experience| experience.saturating_sub(lost));
        self.tell_once(GameEvent::SkillsChanged { id });
    }

    /// What goes on by itself for a player, each second.
    pub(crate) fn upkeep(&mut self, id: CreatureId) {
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let vocation = Vocation::get(player.vocation);
        player.waits.retain(|&(_, until)| until > now);
        if player.soul_until > now && now >= player.soul_at {
            player.soul_at = now + u64::from(vocation.soul_every());
            if player.soul < vocation.max_soul() {
                player.soul += 1;
                self.tell_once(GameEvent::StatsChanged { id });
            }
        }
        self.review_fight(id);
    }

    /// Seconds for which what was eaten still gives strength.
    #[must_use]
    pub fn food_left(&self, id: CreatureId) -> u64 {
        let conditions = self.creature(id).map_or(&[][..], |it| &it.conditions);
        let food = conditions
            .iter()
            .find(|it| it.kind == crate::Ailment::Regeneration && it.slot == 0);
        food.map_or(0, |food| self.time_left(food) / 1000)
    }

    /// Eating gives strength for a while.
    pub fn feed(&mut self, id: CreatureId, seconds: u32) -> bool {
        const MOST: u64 = 1200;
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return false;
        };
        let vocation = Vocation::get(player.vocation);
        let total = self.food_left(id) + u64::from(seconds);
        if total >= MOST {
            return false;
        }
        let lasts = u32::try_from(total * 1000).ok();
        self.end_conditions(id, |it| {
            it.kind == crate::Ailment::Regeneration && it.slot == 0
        });
        let food = crate::Affliction {
            work: crate::Work::Regeneration {
                health: (1, vocation.health_every),
                mana: (2, vocation.mana_every),
            },
            ..crate::Affliction::simple(crate::Ailment::Regeneration, lasts)
        };
        self.afflict(id, &food, None)
    }

    pub(crate) fn tell(&mut self, id: CreatureId, kind: MessageKind, text: &str) {
        self.emit(GameEvent::Told {
            id,
            kind,
            text: text.into(),
        });
    }

    /// The level and how far the next one is, in hundredths of a percent.
    #[must_use]
    pub fn level_of(&self, id: CreatureId) -> Option<(u32, u16)> {
        let player = self.creature(id)?.player()?;
        Some((
            player.level,
            level_progress(player.level, player.experience),
        ))
    }
}

pub(crate) fn climb(skill: &mut Skill, tries: u64, needed: impl Fn(u16) -> u64) {
    skill.tries = skill.tries.saturating_add(tries);
    loop {
        let Some(next) = skill.level.checked_add(1) else {
            return;
        };
        let cost = needed(next);
        if cost == u64::MAX || skill.tries < cost {
            return;
        }
        skill.tries -= cost;
        skill.level = next;
    }
}

/// Everything it took to get this far.
pub(crate) fn worth(skill: Skill, least: u16, needed: impl Fn(u16) -> u64) -> u64 {
    let steps = (least..=skill.level).skip(1).map(needed);
    steps.fold(skill.tries, u64::saturating_add)
}

fn fall_back(skill: &mut Skill, least: u16, part: f64, needed: impl Fn(u16) -> u64) {
    let all = worth(*skill, least, &needed);
    let mut lost = times(all, part).min(all);
    while lost > skill.tries && skill.level > least {
        lost -= skill.tries;
        skill.tries = needed(skill.level);
        skill.level -= 1;
    }
    skill.tries = skill.tries.saturating_sub(lost);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skills_climb_and_fall_by_the_same_table() {
        let knight = Vocation::get(4);
        let needed = |level| knight.tries_for(2, level);
        let mut skill = Skill {
            level: 10,
            tries: 0,
        };
        climb(&mut skill, 50 + 55 + 10, needed);
        assert_eq!((skill.level, skill.tries), (12, 10));
        // Everything learned was worth 115 tries.
        fall_back(&mut skill, 10, 0.5, needed);
        assert_eq!((skill.level, skill.tries), (11, 7));
        fall_back(&mut skill, 10, 1.0, needed);
        assert_eq!((skill.level, skill.tries), (10, 0));
    }

    #[test]
    fn experience_rates_change_with_the_level() {
        let rates = Rates {
            experience: vec![(1, 7.0), (50, 3.0)],
            ..Rates::default()
        };
        assert_eq!(
            (rates.experience_at(49), rates.experience_at(50)),
            (7.0, 3.0)
        );
        assert_eq!(Rates::default().experience_at(8), 1.0);
    }

    #[test]
    fn beginners_learn_faster_until_level_fifty() {
        let rates = Rates {
            helps_beginners: true,
            ..Rates::default()
        };
        let percents = [1, 2, 3, 6, 14, 15, 49, 50, 900].map(|level| rates.head_start(level));
        assert_eq!(percents, [100, 100, 97, 91, 75, 72, 2, 0, 0]);
        assert_eq!(Rates::default().head_start(1), 0);
    }
}
