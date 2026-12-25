// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What creatures do by themselves, once a second while someone is around.

use kinetix_core::{Direction, Element, Position};
use kinetix_data::items::Role;

use crate::{
    Ailment, Creature, CreatureId, GameEvent, Refusal, Trigger, World,
    agenda::Due,
    combat::{Aim, Strike, direction_between, effect},
    heed::Heeds,
    item::Place,
    monster::{Act, Attack, Mind},
    path::{DIRECTIONS, Reach, distance},
};

const BEAT: u64 = 1000;
const BEAT_MS: u32 = 1000;
/// Farthest a monster notices anyone.
pub(crate) const SIGHT: u16 = 10;
/// How long a monster stays awake after the last one left.
const DROWSY_MS: u64 = 10_000;
/// Farthest a summon stays from its master.
const LEASH: u16 = 15;
/// Farthest a monster strolls from home with nobody to chase.
const STROLL: u16 = 6;

impl World {
    /// Starts the clock of a creature.
    pub(crate) fn wake(&mut self, id: CreatureId) {
        let now = self.now;
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        if let Some(monster) = creature.monster_mut() {
            let mind = monster.mind.get_or_insert_default();
            mind.seen_at = now;
        }
        if std::mem::replace(&mut creature.awake, true) {
            return;
        }
        creature.blocks = creature.blocks.max(1);
        // Spread out, so that a crowd does not think all at once.
        let when = now + u64::from(self.chance.between(1, BEAT_MS));
        self.schedule(when, Due::Beat(id));
    }

    pub(crate) fn beat(&mut self, id: CreatureId) {
        self.regain_block(id);
        self.run_conditions(id);
        let Some(creature) = self.creature(id).filter(|it| it.health() > 0) else {
            return;
        };
        let stays = if creature.monster().is_some() {
            self.think(id)
        } else if creature.npc().is_some() {
            self.attend(id, BEAT_MS)
        } else if creature.player().is_some() {
            self.upkeep(id);
            self.wear_imbuements(id);
            self.wear_out(id);
            self.watch_trade(id);
            self.mind_idleness(id);
            self.review_target(id);
            self.review_party(id);
            self.review_team(id);
            self.review_wheel(id);
            // The level or the weapon itself may not be the same any more.
            self.refresh_perks(id);
            self.review_tiers(id);
            if self
                .creature(id)
                .is_some_and(|it| it.heeds.has(Heeds::THINKS))
            {
                self.triggers.push_back(Trigger::Think { id });
            }
            true
        } else {
            !creature.conditions.is_empty()
        };
        if stays {
            self.schedule(self.now + BEAT, Due::Beat(id));
        } else if let Some(creature) = self.creatures.get_mut(id) {
            creature.awake = false;
            creature.target = None;
            creature.following = None;
            if let Some(monster) = creature.monster_mut() {
                monster.mind = None;
            }
        }
    }

    /// A player loses who is out of sight.
    fn review_target(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        if let Some(target) = creature.target.or(creature.following)
            && self.check_seen(id, target).is_err()
        {
            self.refuse(id, Refusal::TargetLost);
            self.lose_target(id);
        }
    }

    /// Wakes the monsters that can notice whoever is at a tile, and tells
    /// those after it to look for a new way.
    pub(crate) fn stir(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let position = creature.position;
        let is_player = creature.player().is_some();
        if !is_player && !creature.chased {
            return;
        }
        let around: Vec<_> = self
            .creatures_around(position, SIGHT + 2, position.z..=position.z)
            .filter(|&other| other != id)
            .collect();
        let mut chased = false;
        for other in around {
            let Some(creature) = self.creature(other) else {
                continue;
            };
            if creature.following == Some(id) {
                chased = true;
                self.pursue(other);
            } else if is_player
                && creature.player().is_none()
                && !creature.awake
                && distance(position, creature.position) <= SIGHT
            {
                self.wake(other);
            }
        }
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.chased = chased;
        }
    }

    /// One second in the life of a monster. False when it falls asleep.
    fn think(&mut self, id: CreatureId) -> bool {
        let now = self.now;
        let Some(creature) = self.creature(id) else {
            return false;
        };
        let position = creature.position;
        if let Some(master) = creature.master {
            let master = self.creature(master).filter(|master| {
                master.health() > 0
                    && master.position.z == position.z
                    && distance(master.position, position) <= LEASH
            });
            if master.is_none() {
                self.show_effect(position, effect::POFF);
                self.remove_creature(id);
                return false;
            }
        } else {
            let watched = self
                .creatures_around(position, SIGHT, position.z..=position.z)
                .any(|other| {
                    self.creature(other)
                        .is_some_and(|other| other.player().is_some())
                });
            let busy = !creature.conditions.is_empty();
            let Some(mind) = self.mind(id) else {
                return false;
            };
            if watched {
                mind.seen_at = now;
            } else if !busy && mind.seen_at + DROWSY_MS <= now {
                self.go_home(id);
                return false;
            }
        }
        if self
            .creature(id)
            .is_some_and(|it| it.heeds.has(Heeds::THINKS))
        {
            self.triggers.push_back(Trigger::Think { id });
        }
        self.choose_target(id);
        let afraid = self.has_condition(id, Ailment::Feared);
        if !afraid {
            self.act_out(id, true);
            self.act_out(id, false);
            self.call_help(id);
        }
        self.speak(id);
        if self.creature(id).is_none_or(|it| it.health() == 0) {
            // It may have hurt itself.
            return false;
        }
        self.pursue(id);
        true
    }

    pub(crate) fn mind(&mut self, id: CreatureId) -> Option<&mut Mind> {
        let mind = &mut self.creatures.get_mut(id)?.monster_mut()?.mind;
        Some(mind.get_or_insert_default())
    }

    /// Goes back to where it was born, now that nobody sees it.
    fn go_home(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let Some(monster) = creature.monster() else {
            return;
        };
        let home = monster.home;
        if creature.position != home
            && monster.spawn.is_some()
            && self.is_resting_place(home)
            && !self.is_watched(home)
        {
            self.abandon_walk(id);
            self.relocate(id, home);
        }
    }

    /// Makes a monster turn on someone.
    pub fn set_target(&mut self, id: CreatureId, target: Option<CreatureId>) {
        let is_monster = self
            .creature(id)
            .is_some_and(|creature| creature.monster().is_some());
        if !is_monster {
            return self.attack(id, target);
        }
        let target = target.filter(|&target| self.may_harm(id, target).is_ok());
        self.aim_at(id, target, target);
        self.wake(id);
        self.pursue(id);
    }

    /// Whether a monster could attack someone where it is.
    fn is_prey(&self, id: CreatureId, target: CreatureId) -> bool {
        let (Some(hunter), Some(prey)) = (self.creature(id), self.creature(target)) else {
            return false;
        };
        let Some(monster) = hunter.monster() else {
            return false;
        };
        let near = hunter.position.z == prey.position.z
            && distance(hunter.position, prey.position) <= SIGHT;
        let seen = !prey.is_invisible() || monster.kind.immunities.contains(&Ailment::Invisible);
        // Peaceful ones only answer to who hurts them.
        let provoked = || hunter.wounds.iter().any(|wound| wound.by == target);
        near && seen && (monster.kind.hostile || provoked()) && self.may_harm(id, target).is_ok()
    }

    fn choose_target(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let current = creature.target;
        let position = creature.position;
        if let Some(master) = creature.master {
            let target = self
                .creature(master)
                .and_then(|master| master.target)
                .filter(|&target| target != id && self.may_harm(id, target).is_ok());
            return self.aim_at(id, target, Some(master));
        }
        let Some(kind) = creature.monster().map(|monster| monster.kind.clone()) else {
            return;
        };
        let keeps = current.is_some_and(|target| self.is_prey(id, target));
        if keeps {
            if kind.retarget_ms == 0 || self.is_challenged(id) {
                return;
            }
            let Some(mind) = self.mind(id) else { return };
            mind.retarget += BEAT_MS;
            if mind.retarget < kind.retarget_ms {
                return;
            }
            mind.retarget = 0;
            if !self.chance.percent(kind.retarget_chance.into()) {
                return;
            }
        }
        let prey: Vec<_> = self
            .creatures_around(position, SIGHT, position.z..=position.z)
            .filter(|&other| other != id && self.is_prey(id, other))
            .collect();
        // ASSUMED(15.40): those who take sides turn on players before other
        // monsters, as in Canary.
        let kinds: Vec<_> = prey
            .iter()
            .filter(|&&one| self.creature(one).is_none_or(|it| it.monster().is_some()))
            .copied()
            .collect();
        let beast = |one| kinds.contains(&one);
        let near = |&one: &CreatureId| {
            let far = self
                .creature(one)
                .map_or(u16::MAX, |it| distance(it.position, position));
            (beast(one), far)
        };
        let nearest = prey.iter().min_by_key(|one| near(one)).copied();
        let preference = kind.preference;
        let weights = [
            preference.nearest,
            preference.weakest,
            preference.most_harmful,
            preference.random,
        ];
        let total: u32 = weights.iter().map(|&weight| u32::from(weight)).sum();
        let target = if !keeps || total == 0 {
            nearest
        } else {
            let mut draw = self.chance.between(1, total);
            let mut choice = 0;
            for weight in weights {
                if draw <= weight.into() {
                    break;
                }
                draw -= u32::from(weight);
                choice += 1;
            }
            let harm = |&one: &CreatureId| {
                let wounds = self.creature(id).map(|it| it.wounds.as_slice());
                let mut wounds = wounds.unwrap_or_default().iter();
                wounds.find(|wound| wound.by == one).map(|it| it.amount)
            };
            match choice {
                0 => nearest,
                1 => prey
                    .iter()
                    .min_by_key(|&&one| (beast(one), self.creature(one).map(Creature::health)))
                    .copied(),
                2 => prey
                    .iter()
                    .max_by_key(|one| (!beast(**one), harm(one)))
                    .copied(),
                _ => self.chance.pick(&prey).copied(),
            }
        };
        self.aim_at(id, target, target);
    }

    fn aim_at(
        &mut self,
        id: CreatureId,
        target: Option<CreatureId>,
        otherwise: Option<CreatureId>,
    ) {
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.target = target;
            creature.following = target.or(otherwise);
        }
    }

    /// Everything of its attacks, or defenses, whose time has come.
    fn act_out(&mut self, id: CreatureId, attacking: bool) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let Some(kind) = creature.monster().map(|monster| monster.kind.clone()) else {
            return;
        };
        let target = creature.target;
        if attacking && target.is_none() {
            return;
        }
        let acts = if attacking {
            &kind.attacks
        } else {
            &kind.defenses
        };
        for (index, attack) in acts.iter().enumerate() {
            let Some(mind) = self.mind(id) else { return };
            let gathered = if attacking {
                &mut mind.attacks
            } else {
                &mut mind.defenses
            };
            if gathered.len() <= index {
                gathered.resize(acts.len(), 0);
            }
            let Some(gathered) = gathered.get_mut(index) else {
                continue;
            };
            *gathered += BEAT_MS;
            if *gathered < attack.every_ms {
                continue;
            }
            let ready = *gathered;
            *gathered = 0;
            if !self.in_reach(id, target, attack) {
                // It will be ready when the target gets close.
                if let Some(mind) = self.mind(id)
                    && let Some(kept) = mind.attacks.get_mut(index)
                    && attacking
                {
                    *kept = ready.min(attack.every_ms);
                }
                continue;
            }
            if self.chance.percent(attack.chance.into()) {
                self.perform(id, target, &attack.act);
            }
            if self.creature(id).is_none_or(|it| it.health() == 0) {
                return;
            }
        }
    }

    fn in_reach(&self, id: CreatureId, target: Option<CreatureId>, attack: &Attack) -> bool {
        let Some(from) = self.creature(id).map(Creature::position) else {
            return false;
        };
        let to = target
            .and_then(|target| self.creature(target))
            .map(Creature::position);
        let range = match attack.act {
            Act::Melee(_) => 1,
            _ if attack.range > 0 => attack.range.into(),
            _ => SIGHT,
        };
        match (&attack.act, to) {
            (Act::AtSelf(_) | Act::Script { .. }, None) => true,
            (_, None) => false,
            (_, Some(to)) => distance(from, to) <= range && self.can_shoot(from, to),
        }
    }

    fn perform(&mut self, id: CreatureId, target: Option<CreatureId>, act: &Act) {
        let Some(from) = self.creature(id).map(Creature::position) else {
            return;
        };
        let to = target
            .and_then(|target| self.creature(target))
            .map(Creature::position);
        if let Some(direction) = to.and_then(|to| direction_between(from, to))
            && !matches!(act, Act::AtSelf(_))
        {
            self.turn(id, direction);
        }
        let at_target = |world: &mut Self, strike: &Strike| {
            if let Some(target) = target {
                world.strike(Some(id), Aim::Creature(target), strike);
            }
        };
        match act {
            Act::Melee(strike) | Act::AtTarget(strike) => at_target(self, strike),
            Act::AtSelf(strike) => {
                self.strike(Some(id), Aim::Creature(id), strike);
            }
            Act::Ahead(strike) => {
                let ahead = self
                    .creature(id)
                    .and_then(|creature| from.step(creature.direction));
                if let Some(ahead) = ahead {
                    self.strike(Some(id), Aim::Tile(ahead), strike);
                }
            }
            Act::Script { name, amount } => self.triggers.push_back(Trigger::Cast {
                id,
                target,
                name: name.clone(),
                amount: *amount,
            }),
        }
    }

    fn call_help(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let (position, has_target) = (creature.position, creature.target.is_some());
        let Some(monster) = creature.monster() else {
            return;
        };
        if !has_target || monster.kind.callings.is_empty() || creature.master.is_some() {
            return;
        }
        let kind = monster.kind.clone();
        for (index, calling) in kind.callings.iter().enumerate() {
            let Some(mind) = self.mind(id) else { return };
            if mind.callings.len() <= index {
                mind.callings.resize(kind.callings.len(), 0);
            }
            let Some(gathered) = mind.callings.get_mut(index) else {
                continue;
            };
            *gathered += BEAT_MS;
            if *gathered < calling.every_ms {
                continue;
            }
            *gathered = 0;
            let mut helpers = std::mem::take(&mut mind.helpers);
            helpers.retain(|&helper| self.creatures.contains_key(helper));
            let alike = helpers
                .iter()
                .filter_map(|&helper| self.creature(helper))
                .filter(|helper| helper.name.eq_ignore_ascii_case(&calling.name))
                .count();
            if helpers.len() < kind.most_summons.into()
                && alike < calling.most.into()
                && self.chance.percent(calling.chance.into())
                && let Some(helper) = self.create_monster(&calling.name, position, Some(id), false)
            {
                // Whoever a soul calls is as strong as it is.
                if self.is_soul(id) {
                    self.embrace(helper, self.forge_stacks(id), None);
                }
                helpers.push(helper);
                self.show_effect(position, effect::MAGIC_BLUE);
                if let Some(place) = self.creature(helper).map(Creature::position) {
                    self.show_effect(place, effect::TELEPORT);
                }
            }
            if let Some(mind) = self.mind(id) {
                mind.helpers = helpers;
            }
        }
    }

    fn speak(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let position = creature.position;
        let Some(kind) = creature.monster().map(|monster| monster.kind.clone()) else {
            return;
        };
        let Some(voices) = &kind.voices else { return };
        let Some(mind) = self.mind(id) else { return };
        mind.voice += BEAT_MS;
        if mind.voice < voices.every_ms {
            return;
        }
        mind.voice = 0;
        if self.chance.percent(voices.chance.into())
            && let Some((text, yells)) = self.chance.pick(&voices.lines).cloned()
        {
            self.emit(GameEvent::Growled {
                id,
                position,
                text,
                yells,
            });
        }
    }

    /// Looks for a new way to whoever a creature is after, very soon.
    pub(crate) fn pursue(&mut self, id: CreatureId) {
        let now = self.now;
        if let Some(creature) = self.creatures.get_mut(id)
            && !std::mem::replace(&mut creature.chasing, true)
        {
            self.schedule(now, Due::Chase(id));
        }
    }

    pub(crate) fn chase(&mut self, id: CreatureId) {
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        creature.chasing = false;
        if creature.health() == 0 {
            return;
        }
        let (from, following) = (creature.position, creature.following);
        let is_monster = creature.monster().is_some();
        let goal = following
            .and_then(|other| self.creatures.get_mut(other))
            .map(|other| {
                other.chased = true;
                other.position
            });
        if is_monster {
            return self.prowl(id, from, goal);
        }
        let Some(to) = goal else { return };
        let now = self.now;
        match self.find_path(id, from, to, Reach::BESIDE) {
            Some(path) if path.is_empty() => self.abandon_walk(id),
            Some(path) => self.follow_path(id, path, now),
            None => {
                self.refuse(id, Refusal::NoWay);
                if let Some(creature) = self.creatures.get_mut(id) {
                    creature.following = None;
                    if creature.target.is_none() {
                        self.emit(GameEvent::TargetLost { id });
                    }
                }
            }
        }
    }

    /// Where a monster goes next.
    fn prowl(&mut self, id: CreatureId, from: Position, goal: Option<Position>) {
        let now = self.now;
        let Some(creature) = self.creature(id) else {
            return;
        };
        if creature.speed == 0 || creature.walk.is_stepping(now) {
            return;
        }
        let Some(monster) = creature.monster() else {
            return;
        };
        let kind = monster.kind.clone();
        let attacks = creature.target.is_some();
        let home = monster.home;
        let summoned = creature.master.is_some();
        let flees = self.has_condition(id, Ailment::Feared)
            || !summoned
                && creature.health() <= kind.flees_below
                && monster
                    .mind
                    .as_ref()
                    .is_none_or(|mind| mind.held_until <= now);
        let Some(to) = goal.filter(|to| to.z == from.z) else {
            // A step now and then, not far from home.
            if !summoned {
                self.step_aside(id, from, now, |tile| distance(tile, home) <= STROLL);
            }
            return;
        };
        let away = distance(from, to);
        if flees {
            return self.step_aside(id, from, now, |tile| distance(tile, to) > away);
        }
        let keeps = if attacks {
            u16::from(creature.distance_kept(now))
        } else {
            1
        };
        let sees = self.can_shoot(from, to);
        if away < keeps {
            return self.step_aside(id, from, now, |tile| distance(tile, to) > away);
        }
        if away == keeps && sees {
            self.abandon_walk(id);
            if attacks && !self.chance.percent(kind.steady.into()) {
                self.step_aside(id, from, now, |tile| distance(tile, to) == keeps);
            }
            return;
        }
        let reach = Reach {
            near: keeps,
            far: keeps,
            sight: keeps > 1,
        };
        let path = self
            .find_path(id, from, to, reach)
            // Closer than it would like is better than not at all.
            .or_else(|| (keeps > 1).then(|| self.find_path(id, from, to, Reach::BESIDE))?);
        if let Some(path) = path {
            self.follow_path(id, path, now);
        } else {
            self.step_aside(id, from, now, |tile| distance(tile, to) <= away + 1);
        }
    }

    /// Takes one step to any tile around that will do.
    pub(crate) fn step_aside(
        &mut self,
        id: CreatureId,
        from: Position,
        now: u64,
        will_do: impl Fn(Position) -> bool,
    ) {
        let mut ways = [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ];
        self.chance.shuffle(&mut ways);
        let way = ways.into_iter().find(|&way| {
            from.step(way)
                .is_some_and(|tile| will_do(tile) && self.may_enter(id, tile))
        });
        if let Some(way) = way {
            self.follow_path(id, [way], now);
        }
    }

    /// Whether a creature looking for its own way would go through a tile.
    pub(crate) fn may_enter(&self, id: CreatureId, tile: Position) -> bool {
        let Some(monster) = self.creature(id).and_then(Creature::monster) else {
            return !self.traits(tile).avoided()
                && !self.leads_away(tile)
                && self.is_resting_place(tile);
        };
        let traits = self.traits(tile);
        if !traits.has_ground()
            || traits.walled()
            || self.is_safe_zone(tile)
            || !self.regions_allow(id, tile)
        {
            return false;
        }
        if traits.blocks() && !monster.kind.pushes_items {
            return false;
        }
        if traits.avoided() && !self.braves(id, monster, tile) {
            return false;
        }
        let pushes = |other| {
            monster.kind.pushes_creatures
                && self
                    .creature(other)
                    .and_then(Creature::monster)
                    .is_some_and(|other| other.kind.pushable)
        };
        !self.leads_away(tile)
            && self
                .creatures_at(tile)
                .all(|id| pushes(id) || self.is_hidden(id))
    }

    /// Whether a monster goes through a tile that others avoid.
    fn braves(&self, id: CreatureId, monster: &crate::monster::Monster, tile: Position) -> bool {
        if monster.mind.as_ref().is_some_and(|mind| mind.reckless) {
            return true;
        }
        self.stack(tile).into_iter().flatten().all(|item| {
            let type_id = item.type_id();
            if !self.types.get(type_id).is_some_and(|kind| kind.avoided) {
                return true;
            }
            let element = self
                .types
                .gear(type_id)
                .and_then(|gear| gear.burn)
                .map_or(Element::Neutral, |burn| burn.element);
            monster.kind.crosses.get(element) > 0 || self.resistance(id, element) >= 100
        })
    }

    /// Pushes away whatever a strong monster finds in its way.
    pub(crate) fn make_way(&mut self, id: CreatureId, tile: Position) {
        /// Most things pushed for one step.
        const MOST: usize = 20;
        let Some(monster) = self.creature(id).and_then(Creature::monster) else {
            return;
        };
        let (items, creatures) = (monster.kind.pushes_items, monster.kind.pushes_creatures);
        let around: Vec<_> = DIRECTIONS
            .into_iter()
            .filter_map(|way| tile.step(way))
            .collect();
        if items && self.traits(tile).blocks() {
            let blocking: Vec<_> = self
                .stack(tile)
                .into_iter()
                .flatten()
                .enumerate()
                .filter(|(_, item)| {
                    self.types
                        .get(item.type_id())
                        .is_some_and(|kind| kind.blocks && !kind.fixed && kind.role != Role::Field)
                })
                .map(|(index, _)| index)
                .take(MOST)
                .collect();
            // From the top, so that the places of the others stay the same.
            for index in blocking.into_iter().rev() {
                let Some(number) = self.own_ground_item(tile, index) else {
                    continue;
                };
                let free: Vec<_> = around
                    .iter()
                    .copied()
                    .filter(|&aside| self.is_resting_place(aside) && !self.is_safe_zone(aside))
                    .collect();
                let place = Place::Ground(tile);
                if let Some(&aside) = self.chance.pick(&free) {
                    self.transfer(place, number, u16::MAX, Place::Ground(aside));
                } else if let Some(item) = self.take(place, number, u16::MAX) {
                    self.destroy(item);
                    self.show_effect(tile, effect::POFF);
                }
            }
        }
        if creatures {
            let there: Vec<_> = self.creatures_at(tile).collect();
            for other in there {
                let may_push = self
                    .creature(other)
                    .and_then(Creature::monster)
                    .is_some_and(|other| other.kind.pushable);
                if !may_push {
                    continue;
                }
                let aside = around
                    .iter()
                    .copied()
                    .find(|&aside| self.may_enter(other, aside));
                if let Some(aside) = aside {
                    self.abandon_walk(other);
                    self.relocate(other, aside);
                }
            }
        }
    }
}
