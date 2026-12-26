// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Blows: everything that hurts or heals goes through here, whether it comes
//! from a weapon, a monster, a spell or a script.

use std::sync::Arc;

use kinetix_core::{Direction, Element, Position};
use kinetix_data::items::Role;

use crate::{
    Charm, Creature, CreatureId, GameEvent, Refusal, World,
    area::Area,
    blame::Help,
    charm::Charms,
    condition::{Affliction, Ailment},
    event::{Dealt, Mark, Named},
    heed::{Heeds, Hurt, Origin},
    monster::Race,
    pvp::{PROTECTION_LEVEL, Skull},
    tier::ONSLAUGHT,
    wheel::Fervor,
};

/// What happens to each creature that is hit.
#[derive(Clone, Debug, PartialEq)]
pub struct Blow {
    pub element: Element,
    /// Least and most, before any defense. `None` for what only leaves
    /// conditions.
    pub amount: Option<(u32, u32)>,
    /// Damage of another element that comes along.
    pub second: Option<(Element, (u32, u32))>,
    /// Gives health, or mana when the element drains it.
    pub heals: bool,
    /// Whether a shield and an armor help against it.
    pub defended: bool,
    pub armored: bool,
    /// Shown on whoever is hit; zero for none.
    pub effect: u16,
    pub afflictions: Vec<Affliction>,
    pub cures: Vec<Ailment>,
    /// An attack, which has to be allowed and starts a fight.
    pub aggressive: bool,
    /// A spell with its own element, which a stance may make better.
    pub natural: bool,
    /// Number of the spell or rune it comes from; zero for none.
    pub spell: u16,
    pub rune: bool,
    pub origin: Origin,
}

impl Blow {
    /// Leaves only a part of what it does, in a hundred.
    pub(crate) fn lessen(&mut self, percent: u32) {
        let part = |(least, most)| (share(least, percent), share(most, percent));
        self.amount = self.amount.map(part);
        self.second = self.second.map(|(element, amount)| (element, part(amount)));
    }
}

impl Default for Blow {
    fn default() -> Self {
        Self {
            element: Element::Physical,
            amount: None,
            second: None,
            heals: false,
            defended: false,
            armored: false,
            effect: 0,
            afflictions: Vec::new(),
            cures: Vec::new(),
            aggressive: true,
            natural: false,
            spell: 0,
            rune: false,
            origin: Origin::Spell,
        }
    }
}

/// A blow and how it gets to its targets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Strike {
    pub blow: Blow,
    /// Without one it hits a single creature.
    pub area: Option<Arc<Area>>,
    /// Shown on each tile of the area.
    pub missile: u16,
    /// Item left on each tile, such as a field.
    pub leaves: Option<u16>,
    /// Hits only the caster on its tile, or whoever is on top.
    pub only_top: bool,
}

/// What a strike is pointed at.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Aim {
    Creature(CreatureId),
    Tile(Position),
}

/// What a strike reached.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Struck {
    pub tiles: Vec<Position>,
    pub creatures: Vec<CreatureId>,
}

/// What stopped a blow.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Block {
    Immunity,
    Defense,
    Armor,
}

/// What makes all the hits of a blow better.
#[derive(Clone, Copy, Debug, Default)]
struct Force {
    /// Hundredths a critical hit would add.
    fury: u32,
    /// Hundredths added by a critical hit; zero without one.
    critical: u32,
    /// The weapon made it much stronger.
    onslaught: bool,
    /// How many it hits.
    targets: u32,
    /// Hundredths of a percent of the damage given back.
    life: u32,
    mana: u32,
    fervor: Fervor,
}

/// Whether mantra helps against it: all direct damage that is magic, as the
/// official manual says (5.3.3).
fn stops_with_mantra(element: Element) -> bool {
    matches!(
        element,
        Element::Fire
            | Element::Earth
            | Element::Energy
            | Element::Ice
            | Element::Holy
            | Element::Death
            | Element::LifeDrain
            | Element::ManaDrain
    )
}

/// Defenses of a target that do not help it.
#[derive(Clone, Copy, Debug, Default)]
struct Pierce {
    /// In hundredths.
    resistance: i32,
    /// In hundredths of a percent of the armor.
    armor: u32,
}

/// Damage a creature took from one source.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Wound {
    pub by: CreatureId,
    pub amount: u64,
    pub at: u64,
}

/// Zones of the map file.
pub(crate) mod zone {
    pub const PROTECTION: u32 = 1;
    pub const NO_PVP: u32 = 1 << 2;
    pub const NO_LOGOUT: u32 = 1 << 3;
    pub const PVP: u32 = 1 << 4;
}

pub(crate) mod effect {
    pub const BLOOD: u16 = 1;
    pub const LOSE_ENERGY: u16 = 2;
    pub const POFF: u16 = 3;
    pub const SPARKS: u16 = 4;
    pub const HIT_AREA: u16 = 10;
    pub const TELEPORT: u16 = 11;
    pub const MAGIC_BLUE: u16 = 13;
    pub const CRITICAL: u16 = 173;
    pub const FATAL: u16 = 230;
}

/// Blocks a creature can save up, and how long one takes to come back.
const MOST_BLOCKS: u8 = 2;
/// Hits that still count for a skill after the last one that drew blood.
const LIVELY_HITS: u8 = 30;

/// Color of the number and effect of each kind of damage.
fn looks(element: Element, race: Race) -> (u8, u16) {
    match element {
        Element::Physical => match race {
            Race::Venom => (30, 17),
            Race::Blood => (180, effect::BLOOD),
            Race::Fire => (198, effect::BLOOD),
            Race::Energy => (154, 12),
            Race::Ink | Race::Undead => (129, effect::HIT_AREA),
            Race::Chocolate => (129, 260),
            Race::Candy => (108, 261),
            Race::None => (180, 0),
        },
        Element::Energy => (154, 12),
        Element::Earth => (30, 9),
        Element::Drown => (35, effect::LOSE_ENERGY),
        Element::Fire => (198, 16),
        Element::Ice => (143, 44),
        Element::Holy => (210, 40),
        Element::Death => (108, 39),
        Element::LifeDrain => (180, 14),
        Element::ManaDrain => (5, effect::LOSE_ENERGY),
        Element::Agony => (78, 249),
        Element::Neutral => (109, 0),
        Element::Pure | Element::Healing => (180, 0),
    }
}

impl World {
    /// Whether one creature may attack another now.
    ///
    /// # Errors
    /// Tells why not.
    pub fn may_harm(&self, by: CreatureId, target: CreatureId) -> Result<(), Refusal> {
        let attacker = self.creature(by).ok_or(Refusal::NotPossible)?;
        let victim = self.creature(target).ok_or(Refusal::NotPossible)?;
        if by == target {
            return Ok(());
        }
        if victim.health() == 0 {
            return Err(Refusal::NotPossible);
        }
        // Who a summon belongs to answers for what it does.
        let (one, other) = (self.leader(by), self.leader(target));
        let player = |id| self.creature(id).and_then(Creature::player);
        if let Some(kind) = victim.monster().map(|monster| &monster.kind)
            && !kind.attackable
        {
            return Err(Refusal::CannotAttackCreature);
        }
        if victim.monster().is_none() && victim.player().is_none() {
            return Err(Refusal::CannotAttackCreature);
        }
        // Monsters leave each other alone, unless they take sides.
        if player(one).is_none() && !self.has_quarrel(one, other) {
            return Err(Refusal::CannotAttackCreature);
        }
        if one == other {
            return Err(Refusal::CannotAttackCreature);
        }
        if self.is_safe_zone(victim.position) {
            return Err(if victim.player().is_some() {
                Refusal::TargetInProtectionZone
            } else {
                Refusal::ProtectionZone
            });
        }
        if self.is_safe_zone(attacker.position) {
            return Err(Refusal::AttackFromProtectionZone);
        }
        if let (Some(attacker_player), Some(victim_player)) = (player(one), player(other)) {
            let peaceful = |id| {
                self.creature(id)
                    .is_some_and(|it| self.tile_flags(it.position) & zone::NO_PVP != 0)
            };
            if peaceful(by) || peaceful(target) {
                return Err(Refusal::NoPvpZone);
            }
            if attacker_player.level < PROTECTION_LEVEL || victim_player.level < PROTECTION_LEVEL {
                return Err(Refusal::CannotAttackPlayer);
            }
            // ASSUMED(15.40): in optional PvP only a war lets players fight.
            if self.realm.is_peaceful() && !self.are_at_war(one, other) {
                return Err(Refusal::CannotAttackPlayer);
            }
            // Who has a black skull harms nobody who has no mark.
            if attacker_player.skull == Skull::Black
                && self.realm.has_skulls()
                && self.skull_seen(one, other) == Skull::None
                && !self.has_attacked(other, one)
                && !self.are_at_war(one, other)
            {
                return Err(Refusal::CannotAttackPlayer);
            }
        } else if victim
            .player()
            .is_some_and(|player| player.rank >= crate::player::STAFF)
        {
            return Err(Refusal::CannotAttackPlayer);
        }
        Ok(())
    }

    /// Whoever a creature obeys, or itself.
    #[must_use]
    pub fn leader(&self, id: CreatureId) -> CreatureId {
        self.creature(id)
            .and_then(|creature| creature.master)
            .filter(|&master| self.creatures.contains_key(master))
            .unwrap_or(id)
    }

    #[must_use]
    pub fn is_safe_zone(&self, position: Position) -> bool {
        self.tile_flags(position) & zone::PROTECTION != 0
    }

    /// Whether a shot from one tile gets to another.
    #[must_use]
    pub fn can_shoot(&self, from: Position, to: Position) -> bool {
        from.z == to.z && self.has_clear_line(from, to)
    }

    /// Carries out a strike. Who may not be harmed is left alone.
    pub fn strike(&mut self, by: Option<CreatureId>, aim: Aim, strike: &Strike) -> Struck {
        let from = by.and_then(|by| self.creature(by)).map(Creature::position);
        let center = match aim {
            Aim::Tile(position) => position,
            Aim::Creature(id) => match self.creature(id) {
                Some(creature) => creature.position,
                None => return Struck::default(),
            },
        };
        let Some(area) = &strike.area else {
            return match aim {
                Aim::Creature(target) => self.strike_one(by, target, strike),
                Aim::Tile(position) => self.strike_tiles(by, position, &[position], strike),
            };
        };
        if let Some(from) = from {
            self.shoot(from, center, strike.missile);
        }
        let direction = from
            .and_then(|from| direction_between(from, center))
            .or_else(|| Some(self.creature(by?)?.direction))
            .unwrap_or_default();
        // Nothing spreads from inside a wall.
        if self.traits(center).blocks_sight() {
            return Struck::default();
        }
        let tiles: Vec<_> = area
            .facing(direction)
            .filter_map(|(x, y)| center.offset(x, y, 0))
            .filter(|&tile| {
                let traits = self.traits(tile);
                traits.has_ground()
                    && !traits.blocks_sight()
                    && traits.floor_change.is_none()
                    && self.has_clear_line(center, tile)
                    && !(strike.blow.aggressive && self.is_safe_zone(tile))
            })
            .collect();
        let struck = self.strike_tiles(by, center, &tiles, strike);
        if let Some(by) = by {
            self.strike_beside(by, &struck, strike);
        }
        struck
    }

    /// The wheel makes some beams reach the tiles beside them too.
    fn strike_beside(&mut self, by: CreatureId, struck: &Struck, strike: &Strike) {
        self.follow_beam(by, strike, struck.creatures.len());
        let Some((tiles, percent)) = self.beside_beam(by, &strike.blow, &struck.tiles) else {
            return;
        };
        let mut blow = strike.blow.clone();
        blow.lessen(percent);
        let there = tiles.iter().flat_map(|&tile| self.creatures_at(tile));
        let there: Vec<_> = there
            .filter(|&target| {
                target != by && self.may_harm(by, target).is_ok() && self.sweeps(by, target)
            })
            .collect();
        let force = self.force(Some(by), &blow, 0);
        for target in there {
            self.land(Some(by), target, &blow, force);
        }
    }

    fn strike_one(
        &mut self,
        by: Option<CreatureId>,
        target: CreatureId,
        strike: &Strike,
    ) -> Struck {
        let Some(to) = self.creature(target).map(Creature::position) else {
            return Struck::default();
        };
        if strike.blow.aggressive
            && let Some(by) = by
            && (self.may_harm(by, target).is_err() || self.check_secure(by, target).is_err())
        {
            return Struck::default();
        }
        if let Some(from) = by.and_then(|by| self.creature(by)).map(Creature::position) {
            self.shoot(from, to, strike.missile);
        }
        if strike.blow.effect != 0 {
            self.show_effect(to, strike.blow.effect);
        }
        if let Some(item) = strike.leaves {
            self.leave(by, to, item);
        }
        let force = self.force(by, &strike.blow, 1);
        self.land(by, target, &strike.blow, force);
        Struck {
            tiles: vec![to],
            creatures: vec![target],
        }
    }

    fn strike_tiles(
        &mut self,
        by: Option<CreatureId>,
        center: Position,
        tiles: &[Position],
        strike: &Strike,
    ) -> Struck {
        if strike.area.is_none()
            && let Some(from) = by.and_then(|by| self.creature(by)).map(Creature::position)
        {
            self.shoot(from, center, strike.missile);
        }
        let mut struck = Struck::default();
        // Everyone is found first: a blow may move or end others.
        for &tile in tiles {
            struck.tiles.push(tile);
            if strike.blow.effect != 0 {
                self.show_effect(tile, strike.blow.effect);
            }
            if let Some(item) = strike.leaves {
                self.leave(by, tile, item);
            }
            let there: Vec<_> = self.creatures_at(tile).collect();
            let caster = by.filter(|by| there.contains(by));
            let chosen = if strike.only_top {
                caster.or(there.last().copied()).into_iter().collect()
            } else {
                there
            };
            struck
                .creatures
                .extend(chosen.into_iter().filter(|&target| {
                    !strike.blow.aggressive
                        || by != Some(target)
                            && by.is_none_or(|by| {
                                self.may_harm(by, target).is_ok() && self.sweeps(by, target)
                            })
                }));
        }
        let force = self.force(by, &strike.blow, struck.creatures.len());
        for &target in &struck.creatures {
            self.land(by, target, &strike.blow, force);
        }
        struck
    }

    pub(crate) fn shoot(&mut self, from: Position, to: Position, missile: u16) {
        if missile != 0 && from.z == to.z {
            self.emit(GameEvent::Missile { from, to, missile });
        }
    }

    pub(crate) fn show_effect(&mut self, position: Position, effect: u16) {
        self.emit(GameEvent::Effect {
            position,
            effect,
            only: None,
        });
    }

    /// Leaves an item of a strike on a tile, if it can be there.
    fn leave(&mut self, by: Option<CreatureId>, position: Position, mut type_id: u16) {
        let maker = by.map(|by| self.leader(by));
        let maker = maker.filter(|&it| self.creature(it).is_some_and(|it| it.player().is_some()));
        let is_calm = self.realm.is_peaceful() || self.tile_flags(position) & zone::NO_PVP != 0;
        if maker.is_some() && is_calm {
            type_id = crate::stance::harmless(type_id);
        }
        let Some(kind) = self.types.get(type_id).copied() else {
            return;
        };
        let traits = self.traits(position);
        if !traits.has_ground() || traits.blocks() || traits.floor_change.is_some() {
            return;
        }
        if self.is_safe_zone(position) || self.tile_flags(position) & zone::NO_LOGOUT != 0 {
            return;
        }
        let occupied = !self.is_free(position);
        if kind.blocks && occupied {
            return;
        }
        if kind.role == Role::Field {
            self.clear_fields(position);
        }
        let Some(item) = self.create_item(type_id, 1) else {
            return;
        };
        if let Some(by) = by {
            self.note_maker(item, by, !is_calm);
        }
        if self.lay_down(position, item).is_ok() && kind.role == Role::Field {
            for id in self.creatures_at(position).collect::<Vec<_>>() {
                self.enter_field(id);
            }
        }
    }

    /// Applies a blow to a creature that may receive it.
    fn land(&mut self, by: Option<CreatureId>, target: CreatureId, blow: &Blow, force: Force) {
        if self.creature(target).is_none_or(|it| it.health() == 0) {
            return;
        }
        if blow.aggressive
            && let Some(by) = by
            && by != target
        {
            self.begin_fight(by, target);
        }
        if let Some((least, most)) = blow.amount {
            let first = self.chance.around_middle(least, most);
            let second = blow
                .second
                .map(|(element, (least, most))| (element, self.chance.around_middle(least, most)));
            if blow.heals {
                match blow.element {
                    Element::ManaDrain => self.give_mana(target, first, by),
                    _ => {
                        let amount = by.map_or(first, |by| {
                            let amount = self.perk_healing(by, blow, first);
                            self.wheel_healing(by, target, blow, amount)
                        });
                        self.heal(target, amount, by, blow.origin);
                    }
                }
            } else {
                self.batter(by, target, blow, first, second, force);
            }
        }
        for &kind in &blow.cures {
            self.cure(target, kind);
        }
        for affliction in &blow.afflictions {
            if self.afflict(target, affliction, by)
                && blow.aggressive
                && let Some(by) = by
            {
                if affliction.kind == Ailment::Paralyze {
                    self.note_help(by, target, Help::Paralysed);
                    self.mark_paralyser(by, target);
                } else if blow.amount.is_none() {
                    self.note_help(by, target, Help::Weakened);
                }
            }
        }
    }

    /// Damage that a creature may still defend itself from.
    fn batter(
        &mut self,
        by: Option<CreatureId>,
        target: CreatureId,
        blow: &Blow,
        amount: u32,
        second: Option<(Element, u32)>,
        mut force: Force,
    ) {
        if let Some(by) = by.filter(|&by| by != target)
            && (self.dodges(target)
                || self.dodges_by_hazard(target, by)
                || self.dodges_by_echo(target))
        {
            return;
        }
        let charms = by.map_or_else(Charms::default, |by| self.charms_between(by, target));
        let mut helper = None;
        if charms.major.is_some() || charms.minor.is_some() {
            let chance = charms.strength(Charm::LowBlow);
            if force.critical == 0 && chance > 0 && self.chance.between(1, 10_000) <= chance {
                force.critical = force.fury;
                helper = Some(Charm::LowBlow);
            }
            if force.critical > 0 {
                if charms.strength(Charm::SavageBlow) > 0 {
                    helper = Some(Charm::SavageBlow);
                }
                force.critical += charms.strength(Charm::SavageBlow) / 100;
            }
            force.life += charms.strength(Charm::VampiricEmbrace);
            force.mana += charms.strength(Charm::VoidsCall);
        }
        let percent = by.map_or(100, |by| self.strength_dealt(by));
        // By CipSoft, an onslaught adds to what a critical hit does (tibia.com,
        // news 6427). Canary multiplies them.
        let fatal = if force.onslaught { ONSLAUGHT } else { 0 };
        let percent = share(percent, 100 + force.critical + fatal);
        let percent = by.map_or(percent, |by| share(percent, self.prey_damage(by, target)));
        let (quarry, leech) = by.map_or((10_000, 0), |by| self.quarry_fight(by, target));
        force.life += leech;
        let mut parts = [(blow.element, amount), second.unwrap_or_default()];
        for (element, amount) in &mut parts {
            *amount = share(share(*amount, percent), quarry) / 100;
            if let Some(by) = by {
                *amount = share(*amount, self.amplified(by, *element));
            }
            if by.is_some_and(|by| by != target && self.is_pvp(by, target)) {
                // Who has a black skull suffers the whole of it.
                let other = self
                    .creature(self.leader(target))
                    .and_then(Creature::player);
                if other.is_none_or(|it| it.skull != Skull::Black) {
                    *amount /= 2;
                }
            }
        }
        // What comes from skills is added once, to what the blow is made of.
        if let Some(by) = by
            && let Some((_, amount)) = parts.iter_mut().find(|it| it.1 > 0)
        {
            *amount = amount.saturating_add(self.perk_parts(by, blow));
        }
        if let Some(kind) = self.creature(target).and_then(Creature::monster) {
            let kind = &kind.kind;
            let healed = parts.iter().map(|&(element, amount)| {
                share(amount, u32::try_from(kind.heals.get(element)).unwrap_or(0))
            });
            let healed = healed.sum();
            if healed > 0 {
                self.heal(target, healed, None, blow.origin);
            }
        }
        let (mut block, mut wards) = (None, 0);
        let mantra = match blow.origin {
            Origin::Condition => 0,
            _ => self.shared_mantra(target),
        };
        for (order, (element, amount)) in parts.iter_mut().enumerate() {
            if stops_with_mantra(*element) {
                *amount = amount.saturating_sub(mantra);
            }
            if *amount == 0 {
                continue;
            }
            // A shield stops only the first part.
            let defended = blow.defended && order == 0;
            let pierce = by.map_or_else(Pierce::default, |by| Pierce {
                resistance: self.pierce(by, *element) + self.perk_pierce(by, *element),
                armor: self.perk_penetration(by),
            });
            let stops = (defended, blow.armored);
            match self.guard(target, *element, *amount, stops, pierce, &mut wards) {
                Ok(left) => *amount = left,
                Err(reason) => {
                    *amount = 0;
                    block = block.or(Some(reason));
                }
            }
        }
        self.spend_wards(target, wards);
        if let Some(by) = by {
            self.perk_damage(by, target, blow, &mut parts);
        }
        self.temper(by, target, blow, force.fervor, &mut parts);
        if let Some(by) = by {
            force.critical += self.worsen(by, target, force.critical > 0, &mut parts);
        }
        let total = parts.iter().map(|&(_, amount)| amount).sum::<u32>();
        self.learn_from_hit(by, target, block);
        if total == 0 {
            if let Some(at) = self.creature(target).map(Creature::position) {
                self.show_effect(
                    at,
                    match block {
                        Some(Block::Armor) => effect::SPARKS,
                        _ => effect::POFF,
                    },
                );
            }
            return;
        }
        // Charms of a player against the monster that hits it.
        if let Some(by) = by {
            if blow.element == Element::ManaDrain {
                let chance = self
                    .charms_between(target, by)
                    .strength(Charm::VoidInversion);
                if chance > 0 && self.chance.between(1, 10_000) <= chance {
                    return self.give_mana(target, total, None);
                }
            }
            if self.answer_hit(by, target, total) {
                return;
            }
            self.reflect(by, target, parts);
        }
        let mark = match force {
            Force {
                onslaught: true, ..
            } => effect::FATAL,
            Force { critical: 1.., .. } => effect::CRITICAL,
            _ => 0,
        };
        if mark != 0
            && let Some(at) = self.creature(target).map(Creature::position)
        {
            self.show_effect(at, mark);
        }
        let taken = total.min(self.creature(target).map_or(0, Creature::health));
        let mark = Mark {
            critical: force.critical > 0,
            onslaught: force.onslaught,
            charm: helper,
        };
        self.wound(target, parts, by, blow.origin, mark);
        if let Some(by) = by {
            self.leech(by, taken, force);
            if by != target {
                self.savor_hit(by, blow);
            }
            self.work_charms(by, target, charms);
        }
    }

    /// Gives back part of a blow to who dealt it. What comes back is not
    /// given back again.
    ///
    /// ASSUMED(15.40): never more than a hundredth of the health of who
    /// suffers it, as in Canary.
    fn reflect(&mut self, by: CreatureId, target: CreatureId, parts: Hurt) {
        let Some(creature) = self.creature(target).filter(|_| by != target) else {
            return;
        };
        let element = parts[0].0;
        let mut back: u32 = parts
            .iter()
            .map(|&(element, amount)| {
                let whole = u64::from(amount) * u64::from(creature.reflects(element));
                u32::try_from(whole.div_ceil(100)).unwrap_or(u32::MAX)
            })
            .fold(0, u32::saturating_add);
        let is_player = creature.player().is_some();
        if is_player && element == Element::Physical {
            back = back.saturating_add(self.flat_reflection(target));
        }
        let most = self.creature(by).map_or(0, Creature::max_health);
        let back = back.min(most.div_ceil(100));
        if back > 0 {
            let element = if is_player { Element::Pure } else { element };
            self.suffer(by, element, back, Some(target));
        }
    }

    /// What the equipment of a player gives back of each blow.
    fn flat_reflection(&self, id: CreatureId) -> u32 {
        let body = self.body(id).into_iter().flatten();
        let worn = body.take(usize::from(crate::slot::STORE_INBOX)).flatten();
        worn.filter_map(|item| self.types.notes(item.type_id))
            .map(|notes| u32::from(notes.reflect))
            .sum()
    }

    /// Draws what makes all the hits of a blow better.
    fn force(&mut self, by: Option<CreatureId>, blow: &Blow, targets: usize) -> Force {
        let Some(by) = by.filter(|_| blow.amount.is_some() && !blow.heals) else {
            return Force::default();
        };
        let targets = u32::try_from(targets).unwrap_or(u32::MAX);
        let mut fervor = self.fervor(by, blow, targets);
        self.perk_fervor(by, blow, &mut fervor);
        let mut edge = self.edge(by);
        // The common attacks of monsters have 1% (tibia.com, news 8421).
        // ASSUMED(15.40): for as much more as those of characters.
        if blow.origin == Origin::Melee
            && self.creature(by).is_some_and(|it| it.monster().is_some())
        {
            edge.critical_chance = edge.critical_chance.saturating_add(100);
            edge.critical_damage = edge.critical_damage.saturating_add(1_000);
        }
        let stance = self.creature(by).and_then(|it| it.player()?.stance);
        if blow.natural && stance == Some(blow.element) {
            match blow.element {
                Element::Energy => edge.critical_chance += 400,
                Element::Death => edge.critical_damage += 3_000,
                _ => {}
            }
        }
        let chance = u32::from(edge.critical_chance) + fervor.critical_chance;
        let fury = (u32::from(edge.critical_damage) + fervor.critical_damage) / 100;
        let critical = self.chance.between(1, 10_000) <= chance;
        let onslaught = self.onslaught(by);
        Force {
            fury,
            critical: if critical { fury } else { 0 },
            onslaught,
            targets: targets.max(1),
            life: u32::from(edge.life_leech) + fervor.life_leech,
            mana: u32::from(edge.mana_leech) + fervor.mana_leech,
            fervor,
        }
    }

    /// Gives back part of the damage dealt, less for each when many are hit.
    fn leech(&mut self, by: CreatureId, damage: u32, force: Force) {
        let part = |leech: u32| {
            let whole = u64::from(damage) * u64::from(leech) * u64::from(force.targets + 9);
            let part = whole.div_ceil(100_000 * u64::from(force.targets));
            u32::try_from(part).unwrap_or(u32::MAX).min(damage)
        };
        let (life, mana) = (part(force.life), part(force.mana));
        if life > 0 {
            self.heal(by, life, None, Origin::Spell);
        }
        if mana > 0 {
            self.give_mana(by, mana, None);
        }
    }

    /// What is left of some damage after every defense. Notes in `wards` what
    /// the target wears that wore out a little by stopping it.
    fn guard(
        &mut self,
        target: CreatureId,
        element: Element,
        amount: u32,
        (defended, armored): (bool, bool),
        pierce: Pierce,
        wards: &mut u16,
    ) -> Result<u32, Block> {
        let resistance = self.resistance(target, element);
        let immune = self.creature(target).is_some_and(Creature::is_immune);
        if immune || resistance >= 100 {
            return Err(Block::Immunity);
        }
        let mut left = amount;
        // Only what can be blocked takes one of the two blocks of a round.
        let blocks = defended
            && self.creatures.get_mut(target).is_some_and(|creature| {
                let ready = creature.blocks > 0;
                creature.blocks -= u8::from(ready);
                ready
            });
        if blocks {
            let defense = self.defense(target);
            left = left.saturating_sub(self.chance.between(defense / 2, defense));
            if left == 0 {
                return Err(Block::Defense);
            }
        }
        if armored {
            let armor = self.armor(target);
            let armor = armor - (armor * pierce.armor).div_ceil(10_000).min(armor);
            left = left.saturating_sub(match armor {
                0 => 0,
                1..=3 => 1,
                _ => self.chance.between(armor / 2, armor - (armor % 2 + 1)),
            });
            if left == 0 {
                return Err(Block::Armor);
            }
        }
        if element != Element::Pure {
            let mitigated = f64::from(left) * (1.0 - self.mitigation(target) / 100.0);
            // Smaller than what it comes from, and never negative.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let mitigated = mitigated.round().max(0.0) as u32;
            left = mitigated;
        }
        left = share(
            left,
            u32::try_from(100 - resistance + pierce.resistance).unwrap_or(0),
        );
        left = self.wheel_guard(target, element, left);
        left = share(left, self.strength_received(target));
        if left == 0 {
            return Err(Block::Armor);
        }
        // ASSUMED(15.40): what did no harm wears nothing, as players saw.
        *wards |= self.wards(target, element);
        Ok(left)
    }

    /// Damage that no defense stops but resistances do, as from a condition.
    pub(crate) fn suffer(
        &mut self,
        id: CreatureId,
        element: Element,
        amount: u32,
        by: Option<CreatureId>,
    ) {
        if self.creature(id).is_some_and(Creature::is_immune) {
            return;
        }
        let resistance = self.resistance(id, element).min(100);
        let left = share(amount, u32::try_from(100 - resistance).unwrap_or(0));
        let left = self.wheel_guard(id, element, left);
        if left > 0 {
            self.spend_wards(id, self.wards(id, element));
            let parts = [(element, left), Default::default()];
            self.wound(id, parts, by, Origin::Condition, Mark::default());
        }
    }

    /// Takes health, or mana when it drains that or a magic shield is up.
    /// Whoever takes [`Trigger::Dying`](crate::Trigger::Dying) calls this if
    /// nothing stops it.
    pub fn finish_wound(
        &mut self,
        id: CreatureId,
        parts: Hurt,
        by: Option<CreatureId>,
        mark: Mark,
    ) {
        let mut shield = match self.has_condition(id, Ailment::ManaShield) {
            true => self.magic_shield(id).map_or(u32::MAX, |(left, _)| left),
            false => 0,
        };
        let whole_shield = shield;
        let by = by.filter(|&by| by != id && self.creatures.contains_key(by));
        let source = by.and_then(|by| self.named(by));
        if let Some(by) = by {
            self.keep_busy(by);
        }
        let Some(victim) = self.named(id) else { return };
        let Some(creature) = self.creatures.get_mut(id).filter(|it| it.health() > 0) else {
            return;
        };
        let position = creature.position;
        let race = match &creature.kind {
            crate::CreatureKind::Monster(monster) => monster.kind.race,
            _ => Race::Blood,
        };
        let mut left = parts;
        let mut lost = parts.map(|(element, _)| (element, 0));
        let mut drained = 0;
        if let Some(player) = creature.player_mut() {
            for ((element, amount), (_, lost)) in left.iter_mut().zip(&mut lost) {
                let drains = *element == Element::ManaDrain;
                if shield > 0 || drains {
                    let most = if drains { u32::MAX } else { shield };
                    let taken = (*amount).min(player.mana).min(most);
                    if !drains {
                        shield -= taken;
                    }
                    player.mana -= taken;
                    drained += taken;
                    *lost += taken;
                    *amount -= taken;
                }
            }
        }
        // Without mana there is nothing to drain.
        for (element, amount) in &mut left {
            if *element == Element::ManaDrain {
                *amount = 0;
            }
        }
        if shield < whole_shield {
            self.wear_shield(id, whole_shield - shield);
        }
        if drained > 0 {
            self.show_effect(position, effect::LOSE_ENERGY);
            self.tell_once(GameEvent::StatsChanged { id });
            self.emit(GameEvent::Struck(Box::new(Dealt {
                position,
                victim: victim.clone(),
                by: source.clone(),
                amounts: [(drained, looks(Element::ManaDrain, race).0), (0, 0)],
                mana: true,
                mark,
            })));
        }
        let kept = self.save_by_gift(id, &left);
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        // Nobody loses more than there is, and who was saved keeps some.
        let mut room = creature.health().saturating_sub(kept);
        for (_, amount) in &mut left {
            *amount = (*amount).min(room);
            room -= *amount;
        }
        for (&(_, amount), (_, lost)) in left.iter().zip(&mut lost) {
            *lost += amount;
        }
        let total = left.iter().map(|&(_, amount)| amount).sum::<u32>();
        if let Some(by) = by
            && total + drained > 0
        {
            creature.remember_wound(by, total + drained, self.now);
        }
        creature.lose_health(total);
        let fell = creature.health() == 0;
        if let Some(by) = by
            && total + drained > 0
        {
            self.note_effort(id, by, total + drained);
        }
        self.note_blow(id, by, &lost);
        if total == 0 {
            return;
        }
        let mut amounts = [(0, 0); 2];
        for ((element, amount), shown) in left.into_iter().zip(&mut amounts) {
            if amount > 0 {
                let (color, effect) = looks(element, race);
                *shown = (amount, color);
                if effect != 0 {
                    self.show_effect(position, effect);
                }
                if element == Element::Physical {
                    self.spill(position, race);
                }
            }
        }
        if amounts[0].0 == 0 {
            amounts.swap(0, 1);
        }
        self.emit(GameEvent::HealthChanged { id });
        self.emit(GameEvent::Struck(Box::new(Dealt {
            position,
            victim,
            by: source,
            amounts,
            mana: false,
            mark,
        })));
        if fell {
            self.fall(id, by);
        } else {
            self.wake(id);
            if let Some(monster) = self.creatures.get_mut(id).and_then(Creature::monster_mut)
                && let Some(mind) = &mut monster.mind
            {
                mind.reckless = true;
            }
        }
    }

    /// Leaves a small pool under who bleeds.
    fn spill(&mut self, position: Position, race: Race) {
        const POOL: u16 = 2889;
        const BLOOD: u16 = 5;
        const SLIME: u16 = 6;
        const INK: u16 = 17;
        let fluid = match race {
            Race::Blood if !self.is_safe_zone(position) => BLOOD,
            Race::Venom => SLIME,
            Race::Ink => INK,
            _ => return,
        };
        self.remove_of_type(position, POOL);
        if let Some(pool) = self.create_item(POOL, fluid) {
            // Where there is no ground there is no pool either.
            let _ = self.lay_down(position, pool);
        }
    }

    pub(crate) fn named(&self, id: CreatureId) -> Option<Named> {
        let creature = self.creature(id)?;
        Some(Named {
            id,
            name: Arc::clone(&creature.name),
            described: creature.monster().map_or_else(
                || Arc::clone(&creature.name),
                |it| Arc::clone(&it.kind.description),
            ),
            is_player: creature.player().is_some(),
        })
    }

    /// Gives health back.
    pub fn heal(&mut self, id: CreatureId, amount: u32, by: Option<CreatureId>, origin: Origin) {
        let amount = self.healing(by, id, amount);
        let asks = self
            .creature(id)
            .is_some_and(|it| it.health() > 0 && it.heeds.has(Heeds::HURT));
        if asks && amount > 0 && origin != Origin::Script {
            let parts = [(Element::Healing, amount), Default::default()];
            self.triggers.push_back(crate::Trigger::Hurt {
                id,
                by,
                parts,
                origin,
                mark: Mark::default(),
            });
        } else {
            self.finish_healing(id, amount, by);
        }
    }

    pub(crate) fn finish_healing(&mut self, id: CreatureId, amount: u32, by: Option<CreatureId>) {
        let Some(creature) = self.creatures.get_mut(id).filter(|it| it.health() > 0) else {
            return;
        };
        let given = creature.gain_health(amount);
        if given > 0 {
            if let Some(by) = by.filter(|&by| by != id) {
                self.note_help(by, id, Help::Healed);
                self.note_care(id, by, given);
                self.keep_busy(by);
            }
            self.emit(GameEvent::HealthChanged { id });
            self.tell_given(id, given, false, by);
            self.note_healing(id, given, by);
        }
    }

    /// Gives mana back.
    pub fn give_mana(&mut self, id: CreatureId, amount: u32, by: Option<CreatureId>) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let given = amount.min(player.max_mana.saturating_sub(player.mana));
        player.mana += given;
        if given > 0 {
            self.tell_once(GameEvent::StatsChanged { id });
            self.tell_given(id, given, true, by);
        }
    }

    fn tell_given(&mut self, id: CreatureId, amount: u32, mana: bool, by: Option<CreatureId>) {
        const HEALTH_COLOR: u8 = 194;
        const MANA_COLOR: u8 = 95;
        if let Some(victim) = self.named(id)
            && let Some(position) = self.creature(id).map(Creature::position)
        {
            let color = if mana { MANA_COLOR } else { HEALTH_COLOR };
            let by = by.and_then(|by| self.named(by));
            self.emit(GameEvent::Healed(Box::new(Dealt {
                position,
                victim,
                by,
                amounts: [(amount, color), (0, 0)],
                mana,
                mark: Mark::default(),
            })));
        }
    }

    /// Health and mana that come back by themselves, without a word.
    pub(crate) fn recover(&mut self, id: CreatureId, health: u32, mana: u32) {
        let Some(creature) = self.creatures.get_mut(id).filter(|it| it.health() > 0) else {
            return;
        };
        if creature.gain_health(health) > 0 {
            self.emit(GameEvent::HealthChanged { id });
        }
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut)
            && mana > 0
            && player.mana < player.max_mana
        {
            player.mana = player.mana.saturating_add(mana).min(player.max_mana);
            self.tell_once(GameEvent::StatsChanged { id });
        }
    }

    /// Whether both sides are players or act for one.
    pub(crate) fn is_pvp(&self, one: CreatureId, other: CreatureId) -> bool {
        [one, other].into_iter().all(|id| {
            self.creature(self.leader(id))
                .is_some_and(|creature| creature.player().is_some())
        })
    }

    /// A chance to block comes back every second.
    pub(crate) fn regain_block(&mut self, id: CreatureId) {
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.blocks = MOST_BLOCKS.min(creature.blocks + 1);
        }
    }

    /// Skills grow with hits given and stopped, as long as some draw blood.
    fn learn_from_hit(&mut self, by: Option<CreatureId>, target: CreatureId, block: Option<Block>) {
        if block == Some(Block::Defense)
            && let Some(player) = self
                .creatures
                .get_mut(target)
                .and_then(Creature::player_mut)
            && player.lively_blocks > 0
        {
            player.lively_blocks -= 1;
            if self.has_shield(target) {
                const SHIELDING: usize = 5;
                self.train(target, SHIELDING, 1);
            }
        }
        if let Some(by) = by
            && let Some(player) = self.creatures.get_mut(by).and_then(Creature::player_mut)
        {
            player.hit_counts = match block {
                None => {
                    player.lively_hits = LIVELY_HITS;
                    player.lively_blocks = LIVELY_HITS;
                    true
                }
                Some(Block::Immunity) => false,
                Some(_) => {
                    let counts = player.lively_hits > 0;
                    player.lively_hits = player.lively_hits.saturating_sub(1);
                    counts
                }
            };
        }
    }
}

/// `percent` hundredths of an amount.
pub(crate) fn share(amount: u32, percent: u32) -> u32 {
    let part = (u64::from(amount) * u64::from(percent) + 50) / 100;
    u32::try_from(part).unwrap_or(u32::MAX)
}

/// Which way one tile is from another. `None` when they are the same.
pub(crate) fn direction_between(from: Position, to: Position) -> Option<Direction> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    Some(match (to.x.cmp(&from.x), to.y.cmp(&from.y)) {
        (Equal, Equal) => return None,
        (Equal, Less) => Direction::North,
        (Equal, Greater) => Direction::South,
        (Less, Equal) => Direction::West,
        (Greater, Equal) => Direction::East,
        (Less, Less) => Direction::NorthWest,
        (Less, Greater) => Direction::SouthWest,
        (Greater, Less) => Direction::NorthEast,
        (Greater, Greater) => Direction::SouthEast,
    })
}
