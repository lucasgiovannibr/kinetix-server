// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Echoes: something that waits on the ground and calls a small raid of one
//! kind of monster once a player steps on it. Sometimes an echo warden leads
//! it and makes the monsters around it stronger.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use kinetix_core::Position;

use crate::{
    Creature, CreatureId, ItemHandle, ItemRef, MonsterKind, Refusal, Trigger, World,
    agenda::Due,
    combat::{effect, zone},
    item::{ContainerId, Place},
};

pub(crate) const ECHO: u16 = 54_133;

/// How often it is seen whether some part of the map waits for an echo.
const EVERY_MS: u64 = 15_000;
/// How long after one was used another comes to the same part.
const RETURNS_MS: (u32, u32) = (20 * 60_000, 30 * 60_000);
/// ASSUMED(15.40): small parts of the map have none; how small is not told.
const FEWEST_PLACES: u32 = 8;
/// ASSUMED(15.40): it must be somewhere players get to. A place from where so
/// few tiles are reached is taken as closed.
const OPEN_TILES: usize = 30;
const TRIES: usize = 12;
/// ASSUMED(15.40): how many monsters leave one as they die, in a thousand,
/// comes from Canary.
const LEFT_BY: u32 = 5;
/// They stay until used, but not without end.
const MOST: usize = 10_000;
/// Rare monsters have none.
const RAREST: u8 = 1;

/// How long the monsters of a raid stay.
const RAID_MS: u64 = 10 * 60_000;
/// How likely a warden is, in a hundred: usually, and for a player who knows
/// all about its kind.
const WARDEN_CHANCE: (u32, u32) = (10, 20);
/// ASSUMED(15.40): how many of the other raids are of influenced monsters.
const INFLUENCED_CHANCE: u32 = 50;
/// How far from the echo the monsters come, and how many tiles they choose
/// from.
const REACH: u16 = 3;
const CHOICES: usize = 24;

const WARDEN_HEALTH: u32 = 3;
/// ASSUMED(15.40): it gives more experience; how much is not told.
const WARDEN_EXPERIENCE: u64 = 3;
const WARDEN_DUST: u16 = 50;
/// Charm points for the first warden of a kind, by the stars of the kind.
const POINTS: [u32; 6] = [1, 2, 5, 10, 15, 30];
/// One for each basic imbuement.
const SCROLLS: (u32, u32) = (53_751, 53_774);
/// ASSUMED(15.40): how likely each catalyst is, in a hundred.
const CATALYSTS: [(u16, u32); 3] = [(51_589, 2), (51_588, 18), (54_266, 100)];

const AURA_EVERY_MS: u64 = 1_000;
/// ASSUMED(15.40): how far it goes, how often monsters dodge and how much of
/// the damage they give back come from Canary; players tell that they do.
const AURA_REACH: u16 = 7;
const AURA_DODGE: u32 = 10;
pub(crate) const AURA_REFLECTION: u32 = 10;
/// Hundredths of the damage of the monsters around a warden.
const AURA_DAMAGE: u32 = 120;

/// What an echo made of a monster.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EchoMark {
    Warden,
    /// Near one.
    Empowered,
}

/// What comes out of an echo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Formation {
    Normal,
    Influenced,
    Warden,
}

impl Formation {
    /// Monsters that come, besides the warden.
    fn size(self) -> usize {
        match self {
            Self::Normal => 8,
            Self::Influenced | Self::Warden => 4,
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Echo {
    race: u16,
    /// The part of the map it fills.
    part: Option<u16>,
    /// Chosen before, for tests of the staff.
    formation: Option<Formation>,
}

/// A part of the map, which has one echo at a time besides those left by
/// monsters that died.
#[derive(Debug, Default)]
struct Part {
    /// How many monsters are born there.
    births: u32,
    /// Those that can turn into an echo.
    cradles: Vec<u32>,
    /// When the next one comes, unless one waits there now.
    next: Option<u64>,
}

#[derive(Debug, Default)]
pub(crate) struct Echoes {
    is_on: bool,
    waiting: HashMap<Position, Echo>,
    parts: BTreeMap<u16, Part>,
    /// Corners of where there are none, on any floor.
    barred: Vec<(Position, Position)>,
    /// When each raid ends and who came with it.
    raids: Vec<(u64, Vec<CreatureId>)>,
    wardens: Vec<CreatureId>,
    empowered: Vec<CreatureId>,
    /// Whether the aura is being looked at.
    is_glowing: bool,
}

impl MonsterKind {
    fn has_echoes(&self) -> bool {
        let known = |beast: &crate::Beast| beast.race > 0 && beast.occurrence <= RAREST;
        self.forgeable && !self.reward_boss && self.beast.as_deref().is_some_and(known)
    }
}

impl Creature {
    /// What an echo made of it.
    #[must_use]
    pub fn echo_mark(&self) -> Option<EchoMark> {
        self.quirks.as_ref()?.echo
    }

    fn came_with_echo(&self) -> bool {
        self.quirks.as_ref().is_some_and(|it| it.in_echo_raid)
    }
}

impl World {
    /// Tells which part of the map each birthplace of
    /// [`birthplaces`](Self::birthplaces) is in, from the one numbered
    /// `first` on. Zero is for none.
    pub fn note_echo_parts(&mut self, first: usize, parts: &[u16]) {
        let births = (0_u32..).zip(&self.cradles);
        let births = births.filter(|(_, cradle)| cradle.kind.beast.is_some());
        for ((number, cradle), &part) in births.skip(first).zip(parts) {
            if part == 0 {
                continue;
            }
            let part = self.echoes.parts.entry(part).or_default();
            part.births += 1;
            if cradle.kind.has_echoes() {
                part.cradles.push(number);
            }
        }
    }

    /// Lets no echo come between two corners, whatever the floor.
    pub fn bar_echoes(&mut self, low: Position, high: Position) {
        self.echoes.barred.push((low, high));
    }

    /// Puts an echo in each part of the map and, from now on, others in the
    /// place of those that are used. Tells how many there are.
    pub fn start_echoes(&mut self) -> usize {
        if std::mem::replace(&mut self.echoes.is_on, true) {
            return self.echoes.waiting.len();
        }
        self.echoes
            .parts
            .retain(|_, part| part.births >= FEWEST_PLACES && !part.cradles.is_empty());
        for part in self.echoes.parts.values_mut() {
            part.next = Some(0);
        }
        self.renew_echoes();
        self.echoes.waiting.len()
    }

    /// Where echoes wait now, and the race of each.
    pub fn echoes(&self) -> impl Iterator<Item = (Position, u16)> + '_ {
        let waiting = self.echoes.waiting.iter();
        waiting.map(|(&position, echo)| (position, echo.race))
    }

    #[must_use]
    pub fn echo_mark(&self, id: CreatureId) -> Option<EchoMark> {
        self.creature(id)?.echo_mark()
    }

    pub(crate) fn is_warden(&self, id: CreatureId) -> bool {
        self.echo_mark(id) == Some(EchoMark::Warden)
    }

    pub(crate) fn renew_echoes(&mut self) {
        let now = self.now;
        self.schedule(now + EVERY_MS, Due::Echoes);
        // One may be gone in other ways, such as by a command of the staff.
        let lost = self.echoes.waiting.keys().copied();
        let lost: Vec<_> = lost.filter(|&at| self.echo_item(at).is_none()).collect();
        for at in lost {
            self.forget_echo(at);
        }
        let parts = self.echoes.parts.iter();
        let due = parts.filter(|(_, part)| part.next.is_some_and(|next| next <= now));
        let due: Vec<_> = due.map(|(&part, _)| part).collect();
        for part in due {
            let next = match self.fill_part(part) {
                true => None,
                false => Some(self.next_echo()),
            };
            if let Some(part) = self.echoes.parts.get_mut(&part) {
                part.next = next;
            }
        }
    }

    fn next_echo(&mut self) -> u64 {
        self.now + u64::from(self.chance.between(RETURNS_MS.0, RETURNS_MS.1))
    }

    /// Turns a monster of a part of the map, or the place it is born in, into
    /// an echo.
    fn fill_part(&mut self, part: u16) -> bool {
        for _ in 0..TRIES {
            let Some(cradles) = self.echoes.parts.get(&part).map(|part| &part.cradles) else {
                return false;
            };
            let cradle = self.chance.pick(cradles).copied();
            let cradle = cradle.and_then(|it| self.cradles.get(it as usize));
            let Some(cradle) = cradle else {
                return false;
            };
            let race = cradle.kind.beast.as_ref().map_or(0, |beast| beast.race);
            let at = cradle.position;
            if !self.may_echo(at)
                || self.tile_flags(at) & zone::NO_LOGOUT != 0
                || self.reached_from(at, OPEN_TILES, u16::MAX).len() < OPEN_TILES
            {
                continue;
            }
            let there: Vec<_> = self.creatures_at(at).collect();
            let own = there.iter().copied().find(|&id| {
                self.creature(id)
                    .and_then(Creature::monster)
                    .is_some_and(|it| it.kind.beast.as_ref().is_some_and(|it| it.race == race))
            });
            // Neither who is there nor what is being fought is disturbed.
            let is_calm = |&id: &CreatureId| {
                self.creature(id).is_some_and(|it| {
                    it.monster().is_some_and(|it| it.stacks == 0)
                        && it.master.is_none()
                        && it.wounds.is_empty()
                })
            };
            if !there.iter().all(is_calm) {
                continue;
            }
            if let Some(own) = own {
                self.remove_creature(own);
            }
            return self.lay_echo(at, race, Some(part), None);
        }
        false
    }

    /// Whether an echo could be on a tile.
    fn may_echo(&self, at: Position) -> bool {
        let is_barred = self.echoes.barred.iter().any(|(low, high)| {
            (low.x..=high.x).contains(&at.x) && (low.y..=high.y).contains(&at.y)
        });
        !is_barred
            && self.is_echo_ground(at)
            && !self.echoes.waiting.contains_key(&at)
            && !self.regions_at(at).any(|region| {
                let region = self.regions.get(region);
                region.is_some_and(|region| region.bars_echoes)
            })
    }

    fn is_echo_ground(&self, at: Position) -> bool {
        self.is_stand(at) && self.tile_flags(at) & zone::PROTECTION == 0
    }

    /// Tiles someone gets to on foot, the nearest first.
    fn reached_from(&self, from: Position, most: usize, reach: u16) -> Vec<Position> {
        let mut seen = HashSet::from([from]);
        let mut queue = VecDeque::from([from]);
        let mut found = Vec::new();
        while let Some(here) = queue.pop_front() {
            let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
            for at in around.filter_map(|(dx, dy)| here.offset(dx, dy, 0)) {
                let is_near = at.x.abs_diff(from.x).max(at.y.abs_diff(from.y)) <= reach;
                if !is_near || !seen.insert(at) || !self.is_echo_ground(at) {
                    continue;
                }
                if found.len() == most {
                    return found;
                }
                found.push(at);
                queue.push_back(at);
            }
        }
        found
    }

    /// Puts an echo of a race on a tile, for the staff.
    pub fn place_echo(&mut self, at: Position, race: u16, formation: Option<Formation>) -> bool {
        self.beast(race).is_some()
            && self.is_echo_ground(at)
            && !self.echoes.waiting.contains_key(&at)
            && self.lay_echo(at, race, None, formation)
    }

    fn lay_echo(
        &mut self,
        at: Position,
        race: u16,
        part: Option<u16>,
        formation: Option<Formation>,
    ) -> bool {
        let Some(item) = self.create_item(ECHO, 1) else {
            return false;
        };
        if self.lay_down(at, item).is_err() {
            return false;
        }
        let echo = Echo {
            race,
            part,
            formation,
        };
        self.echoes.waiting.insert(at, echo);
        true
    }

    fn echo_item(&self, at: Position) -> Option<ItemHandle> {
        let number = self.stack(at)?.find_map(|item| match item {
            ItemRef::Own(item) if item.type_id == ECHO => Some(item.id),
            _ => None,
        })?;
        let place = Place::Ground(at);
        Some(ItemHandle { number, place })
    }

    /// Another one will come to the same part of the map.
    fn forget_echo(&mut self, at: Position) -> Option<Echo> {
        let echo = self.echoes.waiting.remove(&at)?;
        let next = self.next_echo();
        if let Some(part) = echo.part.and_then(|it| self.echoes.parts.get_mut(&it)) {
            part.next = Some(next);
        }
        Some(echo)
    }

    /// What a monster that died may leave on its corpse.
    pub(crate) fn leave_echo(&mut self, id: CreatureId) {
        if !self.echoes.is_on || self.echoes.waiting.len() >= MOST {
            return;
        }
        let Some(creature) = self.creature(id).filter(|it| it.master.is_none()) else {
            return;
        };
        let at = creature.position;
        let in_raid = creature.came_with_echo();
        let Some(monster) = creature.monster().filter(|it| it.kind.has_echoes()) else {
            return;
        };
        // What scripts and other raids brought leaves none.
        if monster.spawn.is_none() && !in_raid {
            return;
        }
        let race = monster.kind.beast.as_ref().map_or(0, |beast| beast.race);
        if self.chance.one_in(LEFT_BY, 1_000) && self.may_echo(at) {
            self.lay_echo(at, race, None, None);
        }
    }

    /// A player stepped on a tile. Staff that hides does not wake anything.
    pub(crate) fn tread(&mut self, id: CreatureId, at: Position) {
        if self.echoes.waiting.contains_key(&at)
            && self
                .creature(id)
                .is_some_and(|it| it.player().is_some() && !it.is_hidden())
        {
            self.wake_echo(id, at);
        }
    }

    pub(crate) fn use_echo(&mut self, id: CreatureId, at: Position) -> Result<(), Refusal> {
        match self.wake_echo(id, at) {
            true => Ok(()),
            false => Err(Refusal::CannotUse),
        }
    }

    /// Calls what an echo holds.
    fn wake_echo(&mut self, id: CreatureId, at: Position) -> bool {
        let Some(echo) = self.forget_echo(at) else {
            return false;
        };
        let Some(item) = self.echo_item(at) else {
            return false;
        };
        if self.remove_item(item, None).is_err() {
            return false;
        }
        let fallen = None;
        self.triggers.push_back(Trigger::Echo { id, fallen });
        let formation = echo.formation;
        let formation = formation.unwrap_or_else(|| self.draw_formation(id, echo.race));
        self.call_raid(at, echo.race, formation);
        true
    }

    fn draw_formation(&mut self, id: CreatureId, race: u16) -> Formation {
        const ALL_KNOWN: u8 = 4;
        let chance = match self.beast_stage(id, race) {
            ALL_KNOWN => WARDEN_CHANCE.1,
            _ => WARDEN_CHANCE.0,
        };
        if self.chance.percent(chance) {
            Formation::Warden
        } else if self.chance.percent(INFLUENCED_CHANCE) {
            Formation::Influenced
        } else {
            Formation::Normal
        }
    }

    fn call_raid(&mut self, at: Position, race: u16, formation: Formation) {
        const NEAREST: usize = 8;
        let Some(name) = self.beast(race).map(|kind| kind.key.clone()) else {
            return;
        };
        let mut places = self.reached_from(at, CHOICES, REACH);
        places.retain(|&place| self.is_resting_place(place));
        let with_warden = formation == Formation::Warden;
        let mut members = Vec::new();
        for number in 0..formation.size() + usize::from(with_warden) {
            let nearest = u32::try_from(places.len().min(NEAREST)).unwrap_or(1);
            let place = match nearest {
                0 => at,
                _ => places.remove(self.chance.between(0, nearest - 1) as usize),
            };
            let Some(id) = self.create_monster(&name, place, None, false) else {
                continue;
            };
            members.push(id);
            if let Some(quirks) = self.quirks(id) {
                quirks.in_echo_raid = true;
            }
            if with_warden && number == 0 {
                self.make_warden(id);
            } else if formation == Formation::Influenced {
                self.influence(id, None);
            }
            if let Some(here) = self.creature(id).map(Creature::position) {
                self.show_effect(here, effect::TELEPORT);
            }
        }
        let until = self.now + RAID_MS;
        self.echoes.raids.push((until, members));
        self.schedule(until, Due::EchoRaid);
        self.spread_aura();
    }

    /// Takes away the monsters of the raids whose time is over.
    pub(crate) fn end_echo_raids(&mut self) {
        let now = self.now;
        let raids = std::mem::take(&mut self.echoes.raids);
        let (over, others) = raids.into_iter().partition(|(until, _)| *until <= now);
        self.echoes.raids = others;
        let over: Vec<(u64, Vec<CreatureId>)> = over;
        for id in over.into_iter().flat_map(|(_, members)| members) {
            let Some(creature) = self.creature(id).filter(|it| it.health() > 0) else {
                continue;
            };
            self.show_effect(creature.position, effect::POFF);
            self.remove_creature(id);
        }
    }

    /// Makes a monster an echo warden.
    pub fn make_warden(&mut self, id: CreatureId) -> bool {
        let Some(creature) = self.creatures.get_mut(id) else {
            return false;
        };
        let is_plain = creature.monster().is_some_and(|it| it.stacks == 0);
        if !is_plain || creature.echo_mark() == Some(EchoMark::Warden) {
            return false;
        }
        creature.set_max_health(creature.max_health().saturating_mul(WARDEN_HEALTH));
        creature.gain_health(u32::MAX);
        self.mark_echo(id, Some(EchoMark::Warden));
        self.emit(crate::GameEvent::HealthChanged { id });
        self.echoes.wardens.push(id);
        if !std::mem::replace(&mut self.echoes.is_glowing, true) {
            self.schedule(self.now + AURA_EVERY_MS, Due::EchoAura);
        }
        true
    }

    fn mark_echo(&mut self, id: CreatureId, mark: Option<EchoMark>) {
        let Some(quirks) = self.quirks(id) else {
            return;
        };
        if std::mem::replace(&mut quirks.echo, mark) != mark {
            self.emit(crate::GameEvent::EchoChanged { id });
        }
    }

    pub(crate) fn glow(&mut self) {
        self.spread_aura();
        let echoes = &mut self.echoes;
        echoes.is_glowing = !echoes.wardens.is_empty() || !echoes.empowered.is_empty();
        if echoes.is_glowing {
            self.schedule(self.now + AURA_EVERY_MS, Due::EchoAura);
        }
    }

    /// Finds out which monsters are near a warden now.
    fn spread_aura(&mut self) {
        let is_alive = |id: CreatureId| self.creature(id).is_some_and(|it| it.health() > 0);
        let mut wardens = self.echoes.wardens.clone();
        wardens.retain(|&id| is_alive(id));
        let mut near = Vec::new();
        for here in wardens.iter().filter_map(|&id| self.creature(id)) {
            let here = here.position;
            for id in self.creatures_around(here, AURA_REACH, here.z..=here.z) {
                let is_monster = self.creature(id).is_some_and(|it| it.monster().is_some());
                let leader = self.creature(self.leader(id));
                let serves = leader.is_some_and(|it| it.player().is_some());
                if is_monster && !serves && is_alive(id) && !self.is_warden(id) {
                    near.push(id);
                }
            }
        }
        near.sort_unstable();
        near.dedup();
        self.echoes.wardens = wardens;
        for id in std::mem::replace(&mut self.echoes.empowered, near.clone()) {
            if near.binary_search(&id).is_err() && !self.is_warden(id) {
                self.mark_echo(id, None);
            }
        }
        for id in near {
            self.mark_echo(id, Some(EchoMark::Empowered));
        }
    }

    /// Hundredths of its damage a monster deals because of a warden.
    pub(crate) fn echo_attack(&self, id: CreatureId) -> u32 {
        match self.echo_mark(id) {
            Some(EchoMark::Empowered) => AURA_DAMAGE,
            _ => 100,
        }
    }

    /// Times the experience of a monster is given.
    pub(crate) fn echo_experience(&self, id: CreatureId) -> u64 {
        if self.is_warden(id) {
            WARDEN_EXPERIENCE
        } else {
            1
        }
    }

    /// Whether a monster near a warden avoids an attack.
    pub(crate) fn dodges_by_echo(&mut self, id: CreatureId) -> bool {
        let is_empowered = self.echo_mark(id) == Some(EchoMark::Empowered);
        let dodges = is_empowered && self.chance.percent(AURA_DODGE);
        if dodges && let Some(here) = self.creature(id).map(Creature::position) {
            self.show_effect(here, crate::tier::shown::DODGE);
        }
        dodges
    }

    /// What everyone who hurt a warden gets for its end.
    pub(crate) fn praise_for_warden(&mut self, id: CreatureId, kind: &MonsterKind) {
        if !self.is_warden(id) {
            return;
        }
        let (race, stars) = kind
            .beast
            .as_ref()
            .map_or((0, 0), |beast| (beast.race, beast.stars));
        for who in self.fighters(id) {
            let mut points = 0;
            if self.set_warden_defeated(who, race, true) {
                points = POINTS.get(usize::from(stars)).copied().unwrap_or(0);
                self.add_charm_points(who, points, 0);
            }
            // ASSUMED(15.40): the dust is for the same players.
            self.offer_dust(who, WARDEN_DUST);
            let fallen = Some((race, points));
            self.triggers.push_back(Trigger::Echo { id: who, fallen });
        }
    }

    /// What a warden leaves besides what others of its kind do.
    pub(crate) fn fill_from_warden(&mut self, id: CreatureId, corpse: ContainerId) {
        if !self.is_warden(id) {
            return;
        }
        let scroll = self.chance.between(SCROLLS.0, SCROLLS.1);
        let scroll = u16::try_from(scroll).unwrap_or(0);
        let mut luck = self.chance.between(1, 100);
        let catalyst = CATALYSTS.iter().find(|(_, chance)| {
            let is_it = luck <= *chance;
            luck = luck.saturating_sub(*chance);
            is_it
        });
        for type_id in [scroll, catalyst.map_or(0, |it| it.0)] {
            if let Some(item) = self.create_item(type_id, 1) {
                let _ = self.put_inside(corpse, item);
            }
        }
    }

    /// Whether an echo waits on a tile. Nothing is thrown there.
    pub(crate) fn has_echo(&self, at: Position) -> bool {
        self.echoes.waiting.contains_key(&at)
    }

    /// Whether a player defeated a warden of a race.
    #[must_use]
    pub fn has_defeated_warden(&self, id: CreatureId, race: u16) -> bool {
        let tally = self.hunts(id).and_then(|hunts| hunts.tallies.get(&race));
        tally.is_some_and(|tally| tally.warden)
    }

    /// Notes it, or forgets it. Tells whether that changed anything.
    pub fn set_warden_defeated(&mut self, id: CreatureId, race: u16, defeated: bool) -> bool {
        if !self.beasts.contains_key(&race) || self.has_defeated_warden(id, race) == defeated {
            return false;
        }
        let Some(hunts) = self.hunts_mut(id) else {
            return false;
        };
        hunts.tallies.entry(race).or_default().warden = defeated;
        true
    }
}
