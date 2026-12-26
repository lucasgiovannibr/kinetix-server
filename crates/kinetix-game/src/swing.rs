// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Players attacking with what they hold.

use kinetix_core::{Element, Position};
use kinetix_data::{
    gear::{Ammunition, Arm, FightSkill, Gear},
    proficiency::Gain,
};

use crate::{
    Creature, CreatureId, GameEvent, Moment, Origin, Refusal, Trigger, World,
    agenda::Due,
    combat::{Aim, Blow, Strike, effect},
    inventory::slot,
    item::Place,
};

/// Milliseconds between attacks.
pub(crate) const EVERY: u64 = 2000;
/// How soon an attack that was not possible is tried again.
const RETRY: u64 = 200;
/// Farthest target anyone can attack.
const FAR_X: u16 = 8;
const FAR_Y: u16 = 6;
const BARE_HANDS: u16 = 7;

/// What a player attacks with, worked out from what it holds.
struct Attack {
    strike: Strike,
    skill: FightSkill,
    range: u8,
    /// In a hundred; `None` never misses.
    hit_chance: Option<u32>,
    mana: u32,
    /// What is spent: slot, or the quiver, and the item type.
    spends: Option<(Place, u64)>,
    /// Lost now and then, in a hundred.
    breaks: u8,
    /// Flies to where it was aimed.
    thrown: bool,
    /// Types with a script of their own.
    type_id: u16,
}

/// What a player holds, as formulas see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WeaponFacts {
    /// Which skill it asks for.
    pub kind: FightSkill,
    /// Level of the skill it asks for.
    pub skill: u16,
    /// Of all kinds.
    pub attack: u16,
    /// How much of it is of an element.
    pub element: Option<(Element, u16)>,
}

impl World {
    /// Starts or stops attacking someone.
    pub fn attack(&mut self, id: CreatureId, target: Option<CreatureId>) {
        let result = match target {
            None => Ok(()),
            Some(target) if target == id => Err(Refusal::CannotAttackCreature),
            Some(target) => self
                .check_seen(id, target)
                .and_then(|()| self.may_harm(id, target))
                .and_then(|()| self.check_secure(id, target)),
        };
        if let Err(reason) = result {
            self.refuse(id, reason);
            return self.lose_target(id);
        }
        let Some(creature) = self.creatures.get_mut(id).filter(|it| it.health() > 0) else {
            return;
        };
        creature.target = target;
        let Some(player) = creature.player_mut() else {
            return;
        };
        let chases = player.tactics.chases;
        let ready = (player.swung_at + EVERY).max(self.now);
        creature.following = target.filter(|_| chases);
        if target.is_some() {
            self.expect_swing(id, ready);
            self.pursue(id);
        }
    }

    /// Starts or stops walking after someone.
    pub fn follow(&mut self, id: CreatureId, target: Option<CreatureId>) {
        if let Some(target) = target
            && let Err(reason) = self.check_seen(id, target)
        {
            self.refuse(id, reason);
            return self.lose_target(id);
        }
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.target = None;
            creature.following = target.filter(|&target| target != id);
            self.pursue(id);
        }
    }

    /// Stops attacking and tells the client so.
    pub(crate) fn lose_target(&mut self, id: CreatureId) {
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.target = None;
            creature.following = None;
            self.emit(GameEvent::TargetLost { id });
        }
    }

    pub(crate) fn check_seen(&self, id: CreatureId, target: CreatureId) -> Result<(), Refusal> {
        let here = self.creature(id).ok_or(Refusal::NotPossible)?.position;
        let other = self.creature(target).ok_or(Refusal::NotPossible)?;
        let there = other.position;
        let seen = here.z == there.z
            && here.x.abs_diff(there.x) <= FAR_X
            && here.y.abs_diff(there.y) <= FAR_Y
            && other.health() > 0
            && (!other.is_invisible() || other.player().is_none());
        seen.then_some(()).ok_or(Refusal::TargetLost)
    }

    fn expect_swing(&mut self, id: CreatureId, when: u64) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut)
            && !std::mem::replace(&mut player.swing_expected, true)
        {
            self.schedule(when, Due::Swing(id));
        }
    }

    /// Attacks if the time has come and the target is within reach.
    pub(crate) fn swing(&mut self, id: CreatureId) {
        let now = self.now;
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let target = creature.target.filter(|_| creature.health() > 0);
        let Some(player) = creature.player_mut() else {
            return;
        };
        player.swing_expected = false;
        let Some(target) = target else { return };
        let ready = player.swung_at + EVERY;
        if player.swung_at > 0 && now < ready {
            return self.expect_swing(id, ready);
        }
        if self.check_seen(id, target).is_err() {
            self.refuse(id, Refusal::TargetLost);
            return self.lose_target(id);
        }
        // Someone may have walked into a protection zone meanwhile.
        if self.may_harm(id, target).is_err() || !self.try_swing(id, target) {
            return self.expect_swing(id, now + RETRY);
        }
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.swung_at = now.max(1);
        }
        self.expect_swing(id, now + EVERY);
    }

    fn try_swing(&mut self, id: CreatureId, target: CreatureId) -> bool {
        if self.has_condition(id, crate::Ailment::Pacified) {
            return false;
        }
        let (Some(from), Some(to)) = (
            self.creature(id).map(Creature::position),
            self.creature(target).map(Creature::position),
        ) else {
            return false;
        };
        let distance = from.x.abs_diff(to.x).max(from.y.abs_diff(to.y));
        let shoots = self
            .weapon(id)
            .is_some_and(|(_, _, gear)| matches!(gear.arm, Arm::Launcher(_)));
        let Some(mut attack) = self.prepare(id, target, distance) else {
            if shoots && !self.has_ammunition(id) {
                self.advise(id, Moment::NoAmmunition);
            }
            return false;
        };
        if shoots && distance <= 1 {
            self.advise(id, Moment::TooClose);
        }
        if let Some(turns) = self.weapon_turns(id) {
            turn(&mut attack.strike.blow, turns);
        }
        if distance > attack.range.into() || !self.can_shoot(from, to) {
            return false;
        }
        if attack.mana > 0 && self.spend_mana(id, attack.mana).is_err() {
            return false;
        }
        if let Some((place, item)) = attack.spends {
            self.spend(place, item, attack.breaks, attack.thrown, to);
        }
        if self.scripted_weapons.contains(&attack.type_id) {
            // The script knows what it does; the cost is already paid.
            self.triggers.push_back(Trigger::Weapon {
                id,
                target,
                type_id: attack.type_id,
            });
            return true;
        }
        if let Some(chance) = attack.hit_chance
            && !self.chance.percent(chance)
        {
            self.miss(id, from, to, attack.strike.missile);
            return true;
        }
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.hit_counts = false;
        }
        // Those beside suffer a part of this same blow, so it is drawn first.
        let cleave = self.cleave(id, from, to);
        if cleave.is_some() {
            self.settle(&mut attack.strike.blow);
        }
        self.strike(Some(id), Aim::Creature(target), &attack.strike);
        let counts = self
            .creature(id)
            .and_then(Creature::player)
            .is_some_and(|player| player.hit_counts);
        if counts && attack.mana == 0 {
            // A shot that lands teaches as much as two blows.
            let tries = if attack.skill == FightSkill::Distance {
                2
            } else {
                1
            };
            self.train(id, attack.skill as usize, tries);
        }
        if let Some((beside, percent)) = cleave {
            attack.strike.blow.lessen(percent);
            for other in beside.into_iter().filter(|&other| other != target) {
                if self.sweeps(id, other) {
                    self.strike(Some(id), Aim::Creature(other), &attack.strike);
                }
            }
        }
        true
    }

    /// Who stands beside the target, within reach, and the part of a blow
    /// that what the player wears makes them suffer. `None` for no part.
    ///
    /// Two tiles count: those that touch both, on the arc of the weapon.
    fn cleave(
        &self,
        id: CreatureId,
        from: Position,
        to: Position,
    ) -> Option<(Vec<CreatureId>, u32)> {
        let player = self.creature(id)?.player()?;
        let worn = player.body.iter().flatten().filter(|item| {
            let gear = self.types.gear(item.type_id);
            gear.is_none_or(|gear| player.meets(gear))
        });
        let worn = worn.filter_map(|item| self.types.notes(item.type_id));
        let percent: i32 = worn.map(|notes| i32::from(notes.cleave)).sum();
        let percent = u32::try_from(percent).ok().filter(|&it| it > 0)?;
        if crate::path::distance(from, to) != 1 {
            return None;
        }
        let tiles = if from.x == to.x {
            [to.offset(1, 0, 0), to.offset(-1, 0, 0)]
        } else if from.y == to.y {
            [to.offset(0, 1, 0), to.offset(0, -1, 0)]
        } else {
            let one = Position::new(from.x, to.y, to.z);
            let other = Position::new(to.x, from.y, to.z);
            [Some(one), Some(other)]
        };
        let there = tiles.into_iter().flatten();
        let there = there.flat_map(|tile| self.creatures_at(tile)).collect();
        Some((there, percent))
    }

    /// Draws how much a blow does.
    fn settle(&mut self, blow: &mut Blow) {
        let mut draw = |(least, most)| {
            let drawn = self.chance.around_middle(least, most);
            (drawn, drawn)
        };
        blow.amount = blow.amount.map(&mut draw);
        blow.second = blow.second.map(|(element, amount)| (element, draw(amount)));
    }

    /// What the player would attack with now. `None` if it cannot.
    fn prepare(&self, id: CreatureId, target: CreatureId, distance: u16) -> Option<Attack> {
        let player = self.creature(id)?.player()?;
        let level = crate::flat_bonus(player.level);
        let Some((worn, type_id, gear)) = self.weapon(id) else {
            let skill = self.skill_level(id, 0);
            return Some(Attack {
                strike: common(BARE_HANDS, None, skill, level, 100, Origin::Melee),
                skill: FightSkill::Fist,
                range: 1,
                hit_chance: None,
                mana: 0,
                spends: None,
                breaks: 0,
                thrown: false,
                type_id: 0,
            });
        };
        let strength = self.strength_with(id, gear)?;
        let more = self.perk_attack(id);
        let reach = u8::try_from(self.perk(id, Gain::Range)).unwrap_or(0);
        let range = gear.range.max(1).saturating_add(reach);
        let sharp = self.perfect_shot(id, target) > 0;
        let aim = |chance: u32| {
            let chance = chance.saturating_add_signed(gear.hit_chance.into());
            let chance = chance.saturating_add(self.perk(id, Gain::HitChance) / 100);
            Some(if sharp { 100 } else { chance })
        };
        let number = self.worn_handle(id, worn)?.number;
        let place = Place::Body(id, worn);
        match gear.arm {
            Arm::Melee(skill) => {
                let known = self.skill_level(id, skill as usize);
                let attack = gear.attack.saturating_add(more);
                let from = Origin::Melee;
                Some(Attack {
                    strike: common(attack, gear.element, known, level, strength, from),
                    skill,
                    range,
                    hit_chance: None,
                    mana: gear.mana.into(),
                    spends: None,
                    breaks: 0,
                    thrown: false,
                    type_id,
                })
            }
            Arm::Launcher(kind) => {
                let (place, number, ammunition, shot) = self.ammunition(id, kind)?;
                let strength = strength.min(self.strength_with(id, shot)?);
                let attack = shot.attack.saturating_add(gear.attack).saturating_add(more);
                let skill = self.skill_level(id, FightSkill::Distance as usize);
                let chance =
                    hit_chance(Shot::of(shot.missile), shot.max_hit_chance, skill, distance);
                let element = shot.element.or(gear.element);
                Some(Attack {
                    strike: common(attack, element, skill, level, strength, Origin::Ranged)
                        .flying(shot.missile),
                    skill: FightSkill::Distance,
                    range,
                    hit_chance: aim(chance),
                    mana: 0,
                    spends: Some((place, number)),
                    breaks: 100,
                    thrown: false,
                    type_id: ammunition,
                })
            }
            Arm::Thrown => {
                let skill = self.skill_level(id, FightSkill::Distance as usize);
                let chance = hit_chance(Shot::Thrown, 0, skill, distance);
                Some(Attack {
                    strike: common(
                        gear.attack.saturating_add(more),
                        gear.element,
                        skill,
                        level,
                        strength,
                        Origin::Ranged,
                    )
                    .flying(gear.missile),
                    skill: FightSkill::Distance,
                    range,
                    hit_chance: aim(chance),
                    mana: 0,
                    spends: Some((place, number)),
                    breaks: gear.break_chance,
                    thrown: gear.break_chance > 0,
                    type_id,
                })
            }
            Arm::Wand => {
                let element = gear.element.map_or(Element::Energy, |(element, _)| element);
                let damage = (gear.damage.0.into(), gear.damage.1.into());
                let mut strike = blow(element, halve(damage, strength), None, 0);
                strike.blow.defended = false;
                strike.blow.armored = false;
                Some(Attack {
                    strike: strike.flying(gear.missile),
                    skill: FightSkill::Fist,
                    range,
                    hit_chance: None,
                    mana: gear.mana.into(),
                    spends: None,
                    breaks: 0,
                    thrown: false,
                    type_id,
                })
            }
            Arm::None | Arm::Ammunition(_) | Arm::Shield | Arm::Spellbook => None,
        }
    }

    /// What formulas of spells ask about the weapon a player holds.
    #[must_use]
    pub fn weapon_facts(&self, id: CreatureId) -> WeaponFacts {
        let bare = WeaponFacts {
            kind: FightSkill::Fist,
            skill: self.skill_level(id, 0),
            attack: BARE_HANDS,
            element: None,
        };
        let Some((_, _, gear)) = self.weapon(id) else {
            return bare;
        };
        let (skill, attack, element) = match gear.arm {
            Arm::Melee(skill) => (skill, gear.attack, gear.element),
            Arm::Launcher(kind) => {
                let shot = self.ammunition(id, kind).map(|(_, _, _, shot)| shot);
                (
                    FightSkill::Distance,
                    gear.attack
                        .saturating_add(shot.map_or(0, |shot| shot.attack)),
                    shot.and_then(|shot| shot.element).or(gear.element),
                )
            }
            Arm::Thrown => (FightSkill::Distance, gear.attack, gear.element),
            _ => return bare,
        };
        let attack = attack.saturating_add(self.perk_attack(id));
        let extra = element.map_or(0, |(_, attack)| attack);
        if let (0, Some((element, percent))) = (extra, self.weapon_turns(id)) {
            let part = u32::from(attack) * u32::from(percent) / 100;
            return WeaponFacts {
                kind: skill,
                skill: self.skill_level(id, skill as usize),
                attack,
                element: u16::try_from(part).ok().map(|part| (element, part)),
            };
        }
        WeaponFacts {
            kind: skill,
            skill: self.skill_level(id, skill as usize),
            attack: attack.saturating_add(extra),
            element: element.filter(|&(_, attack)| attack > 0),
        }
    }

    /// The least and the most damage a common attack with the weapon does to
    /// what has no defense.
    #[must_use]
    pub fn weapon_damage(&self, id: CreatureId) -> (u32, u32) {
        if let Some((_, _, gear)) = self.weapon(id)
            && gear.arm == Arm::Wand
        {
            return (gear.damage.0.into(), gear.damage.1.into());
        }
        let facts = self.weapon_facts(id);
        let level = self
            .creature(id)
            .and_then(Creature::player)
            .map_or(0, |player| crate::flat_bonus(player.level));
        damage_range(facts.attack, facts.skill, level)
    }

    /// What the client calls the attack value: the damage of a common attack
    /// on the average.
    #[must_use]
    pub fn attack_value(&self, id: CreatureId) -> u32 {
        let (least, most) = self.weapon_damage(id);
        least.midpoint(most)
    }

    /// Uses up a charge of the weapon, when it has any.
    pub fn wear_charge(&mut self, id: CreatureId) {
        if let Some((slot, _, _)) = self.weapon(id) {
            self.spend_charge(id, slot);
        }
    }

    /// Hundredths of the damage the player gets out of a weapon.
    fn strength_with(&self, id: CreatureId, gear: &Gear) -> Option<u32> {
        let player = self.creature(id)?.player()?;
        if player.meets(gear) {
            Some(100)
        } else if gear.unproperly {
            Some(50)
        } else {
            None
        }
    }

    fn has_ammunition(&self, id: CreatureId) -> bool {
        self.weapon(id).is_some_and(|(_, _, gear)| match gear.arm {
            Arm::Launcher(kind) => self.ammunition(id, kind).is_some(),
            _ => true,
        })
    }

    /// The first ammunition of a kind, in the quiver or in its slot.
    fn ammunition(&self, id: CreatureId, kind: Ammunition) -> Option<(Place, u64, u16, &Gear)> {
        let fits = |item: &crate::Item| {
            self.types
                .gear(item.type_id)
                .filter(|gear| gear.arm == Arm::Ammunition(kind))
        };
        let body = self.body(id)?;
        let quiver = body
            .get(usize::from(slot::RIGHT_HAND))?
            .as_ref()
            .filter(|item| self.types.get(item.type_id).is_some_and(|kind| kind.quiver))
            .and_then(|quiver| quiver.contents);
        if let Some(quiver) = quiver {
            let found = self.container(quiver)?.items.iter().find_map(|item| {
                let gear = fits(item)?;
                self.strength_with(id, gear)?;
                Some((Place::Inside(quiver), item.id, item.type_id, gear))
            });
            if found.is_some() {
                return found;
            }
        }
        let worn = body.get(usize::from(slot::EXTRA))?.as_ref()?;
        let gear = fits(worn)?;
        Some((Place::Body(id, slot::EXTRA), worn.id, worn.type_id, gear))
    }

    /// Uses up one unit, or drops it where it was thrown.
    fn spend(
        &mut self,
        place: Place,
        number: u64,
        breaks: u8,
        thrown: bool,
        to: kinetix_core::Position,
    ) {
        if breaks == 0 {
            return;
        }
        let owner = self.owner(place);
        if thrown && !self.chance.percent(breaks.into()) {
            self.transfer(place, number, 1, Place::Ground(to));
        } else if let Some(item) = self.take(place, number, 1) {
            let type_id = item.type_id;
            self.destroy(item);
            if let Some(owner) = owner {
                self.note_supply(owner, type_id);
            }
        }
        if let Some(owner) = owner {
            self.traders.insert(owner);
            self.tell_once(GameEvent::LoadChanged { id: owner });
        }
    }

    /// Shows a shot that lands beside the target.
    fn miss(
        &mut self,
        id: CreatureId,
        from: kinetix_core::Position,
        to: kinetix_core::Position,
        missile: u16,
    ) {
        let around: Vec<_> = (-1..=1)
            .flat_map(|x| (-1..=1).map(move |y| (x, y)))
            .filter(|&aside| aside != (0, 0))
            .filter_map(|(x, y)| to.offset(x, y, 0))
            .filter(|&tile| {
                let traits = self.traits(tile);
                traits.has_ground() && !traits.blocks() && tile != from
            })
            .collect();
        let landed = self.chance.pick(&around).copied().unwrap_or(to);
        self.shoot(from, landed, missile);
        self.show_effect(landed, effect::POFF);
        if let Some(target) = self.creature(id).and_then(Creature::target) {
            self.begin_fight(id, target);
        }
    }
}

impl Strike {
    fn flying(mut self, missile: u16) -> Self {
        self.missile = missile;
        self
    }
}

/// Turns part of the physical damage into an element. What already has some
/// of another stays as it is.
fn turn(blow: &mut Blow, (element, percent): (Element, u8)) {
    let Some(whole) = blow.amount.filter(|_| blow.element == Element::Physical) else {
        return;
    };
    let before = match blow.second {
        None => (0, 0),
        Some((_, (0, 0))) => (0, 0),
        Some((known, amount)) if known == element => amount,
        Some(_) => return,
    };
    let part = |amount| crate::combat::share(amount, percent.into());
    let turned = (part(whole.0), part(whole.1));
    blow.amount = Some((whole.0 - turned.0, whole.1 - turned.1));
    blow.second = Some((element, (before.0 + turned.0, before.1 + turned.1)));
}

fn blow(
    element: Element,
    amount: (u32, u32),
    second: Option<(Element, (u32, u32))>,
    effect: u16,
) -> Strike {
    Strike {
        blow: Blow {
            element,
            amount: Some(amount),
            second,
            defended: true,
            armored: true,
            effect,
            origin: crate::Origin::Melee,
            ..Blow::default()
        },
        ..Strike::default()
    }
}

/// A common attack, whose element takes its part of the damage.
fn common(
    attack: u16,
    element: Option<(Element, u16)>,
    skill: u16,
    level: u32,
    strength: u32,
    origin: Origin,
) -> Strike {
    let extra = element.map_or(0, |(_, attack)| attack);
    let total = attack.saturating_add(extra);
    let whole = halve(damage_range(total, skill, level), strength);
    let mut strike = blow(Element::Physical, whole, None, 0);
    if let Some((element, extra)) = element
        && extra > 0
    {
        let part = |amount: u32| {
            let share = u64::from(amount) * u64::from(extra) / u64::from(total.max(1));
            u32::try_from(share).unwrap_or(0)
        };
        let second = (part(whole.0), part(whole.1));
        strike.blow.amount = Some((whole.0 - second.0, whole.1 - second.1));
        strike.blow.second = Some((element, second));
    }
    strike.blow.origin = origin;
    strike
}

fn halve((least, most): (u32, u32), strength: u32) -> (u32, u32) {
    (
        crate::combat::share(least, strength),
        crate::combat::share(most, strength),
    )
}

/// The least and the most a common attack does. What the level gives is always
/// there; the rest goes from nothing to twice the average.
///
/// CipSoft gave every attack 20% more when the fighting modes ended (tibia.com,
/// news 8833).
/// ASSUMED(15.40): players worked out the average from what the client shows,
/// for blows and shots alike (the page of formulas of the wiki), but not how
/// far from it a blow may go.
fn damage_range(attack: u16, skill: u16, level: u32) -> (u32, u32) {
    let average = u32::from(attack) * (u32::from(skill) + 4) * 6 / (28 * 5);
    (level, level.saturating_add(average.saturating_mul(2)))
}

/// The most a monster does with this skill and attack.
#[must_use]
pub fn most_melee_damage(skill: u32, attack: u32) -> u32 {
    let (skill, attack) = (f64::from(skill), f64::from(attack));
    // Not negative, and the conversion stops at the limits of the type.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let most = (skill * attack * 0.05 + attack * 0.5).ceil() as u32;
    most
}

/// Kinds of shot, each with its own way of missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shot {
    Thrown,
    Common,
    Sniper,
}

impl Shot {
    /// The sniper arrow is known by how it looks when it flies.
    fn of(missile: u16) -> Self {
        const SNIPER_ARROW: u16 = 22;
        if missile == SNIPER_ARROW {
            Self::Sniper
        } else {
            Self::Common
        }
    }
}

/// Chance to hit in a hundred, never above `best` when that is not zero.
fn hit_chance(shot: Shot, best: u8, skill: u16, distance: u16) -> u32 {
    let (times, plus) = match (shot, distance) {
        (Shot::Thrown, 0 | 1 | 5) => (1.0, 1.0),
        (Shot::Thrown, 2) => (2.4, 8.0),
        (Shot::Thrown, 3) => (1.55, 6.0),
        (Shot::Thrown, 4) => (1.25, 3.0),
        (Shot::Thrown, 6) => (0.8, 3.0),
        (Shot::Thrown, _) => (0.7, 2.0),
        (Shot::Common, 0 | 1 | 5) => (1.2, 1.0),
        (Shot::Common, 2) => (3.2, 0.0),
        (Shot::Common, 3) => (2.0, 0.0),
        (Shot::Common, 4) => (1.55, 0.0),
        (Shot::Common, _) => (1.0, 0.0),
        (Shot::Sniper, 0 | 1 | 5) => (1.35, 1.0),
        (Shot::Sniper, 2) => (3.2, 5.0),
        (Shot::Sniper, 3) => (2.25, 2.0),
        (Shot::Sniper, 4) => (1.5, 2.0),
        (Shot::Sniper, 6) => (1.2, -4.0),
        (Shot::Sniper, _) => (1.1, 1.0),
    };
    let best = match (shot, best) {
        (Shot::Thrown, _) => 75,
        (Shot::Common, 0) => 90,
        (Shot::Sniper, 0) => 100,
        (_, best) => best,
    };
    let chance = (f64::from(skill) * times + plus).clamp(0.0, f64::from(best));
    // Between zero and a hundred.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let chance = chance as u32;
    chance
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn damage_follows_the_formula() {
        // A knight of level 100 with sword fighting 90 and an attack of 50.
        assert_eq!(damage_range(50, 90, 20), (20, 20 + 2 * 201));
        assert_eq!(damage_range(0, 90, 20), (20, 20));
    }

    #[test]
    fn hitting_depends_on_skill_and_distance() {
        assert_eq!(hit_chance(Shot::Common, 0, 10, 3), 20);
        assert_eq!(hit_chance(Shot::Common, 0, 200, 3), 90);
        assert_eq!(hit_chance(Shot::Common, 91, 200, 3), 91);
        assert_eq!(hit_chance(Shot::Thrown, 0, 200, 4), 75);
        assert_eq!(hit_chance(Shot::Sniper, 0, 0, 6), 0);
    }

    #[test]
    fn an_element_takes_its_part_of_an_attack() {
        for origin in [Origin::Melee, Origin::Ranged] {
            let strike = common(30, Some((Element::Fire, 10)), 101, 20, 100, origin);
            let first = strike.blow.amount.unwrap();
            let (element, second) = strike.blow.second.unwrap();
            assert_eq!(element, Element::Fire);
            // What the level gives counts once.
            assert_eq!((first.0 + second.0, first.1 + second.1), (20, 380));
            assert_eq!(second, (5, 95));
        }
    }
}
