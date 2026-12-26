// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Beds, and training while away: who lies down leaves the world, recovers
//! and learns until it comes back.

use kinetix_core::{Attribute, Attributes, Data, Position};
use kinetix_data::items::Role;

use super::{DESCRIPTION, HouseAccess, PUFF};
use crate::{
    Ailment, Creature, CreatureId, GameEvent, ItemHandle, Refusal, Vocation, World,
    item::{Entry, Place},
};

const SLEEP: u16 = 33;

/// Under this name a player keeps the skill it trains while away. The magic
/// level comes after the seven skills.
const TRAINS: &str = "offline_training_skill";
/// Under this name, with its character, the world keeps for how many seconds
/// someone slept before being put out of a bed.
const SLEPT: &str = "beds.slept.";

/// The skills in the order the client lists them: sword, axe, club, distance,
/// magic and fist.
const CHOICES: [u8; 6] = [2, 3, 1, 4, 7, 0];

/// A point of soul each quarter of an hour, and health and mana slower than
/// awake, only while there is food (tibia.com, manual, houses).
/// ASSUMED(15.40): 240 points of them in an hour, and food that lasts five
/// times longer, as TibiaWiki tells.
const SECONDS_PER_POINT: u64 = 15;
const FOOD_LASTS: u64 = 5;
const SECONDS_PER_SOUL: u64 = 15 * 60;

/// What let a player choose a skill to train.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Trainer {
    at: Position,
    /// The type of the bed; nothing for a statue.
    bed: Option<u16>,
}

/// Half of a bed on the floor of a house.
#[derive(Clone, Copy, Debug)]
struct Half {
    at: Position,
    handle: ItemHandle,
    type_id: u16,
    sleeper: Option<u32>,
}

impl World {
    /// Asks a player what to train while away, next to a statue.
    pub fn offer_training(&mut self, id: CreatureId, at: Position) {
        self.offer(id, Trainer { at, bed: None });
    }

    fn offer(&mut self, id: CreatureId, trainer: Trainer) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.trainer = Some(trainer);
            self.emit(GameEvent::TrainingOffered { id });
        }
    }

    /// Takes a player to train what it chose, if it was asked and is still
    /// there. It leaves the world.
    ///
    /// # Errors
    /// Tells why it stays.
    pub fn choose_training(&mut self, id: CreatureId, choice: u8) -> Result<(), Refusal> {
        let creature = self.creature_mut(id).ok_or(Refusal::NotPossible)?;
        let here = creature.position();
        let player = creature.player_mut().ok_or(Refusal::NotPossible)?;
        // One answer for each question.
        let trainer = player.trainer.take().ok_or(Refusal::NotPossible)?;
        let locked = player.locked;
        let skill = usize::from(choice).checked_sub(1);
        let skill = skill.and_then(|index| CHOICES.get(index));
        let skill = *skill.ok_or(Refusal::NotPossible)?;
        let there = trainer.at;
        if there.z != here.z || there.x.abs_diff(here.x) > 1 || there.y.abs_diff(here.y) > 1 {
            return Err(Refusal::TooFarAway);
        }
        if locked {
            return Err(Refusal::CannotLogoutFighting);
        }
        if let Some(type_id) = trainer.bed {
            // Much may have happened since the question.
            let halves = self.free_bed(id, there, type_id)?;
            self.lie_down(id, halves)?;
        }
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.data.set(TRAINS, Some(Data::Whole(skill.into())));
        }
        self.send_away(id);
        Ok(())
    }

    /// Whether a player is about to train while away.
    #[must_use]
    pub fn trains_away(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.data.get(TRAINS).is_some())
    }

    /// Lets a player lie down on a bed, or put out of it who sleeps there.
    pub(crate) fn use_bed(
        &mut self,
        id: CreatureId,
        at: Position,
        type_id: u16,
    ) -> Result<(), Refusal> {
        let half = self.bed_half(at, |half| half.type_id == type_id);
        if let Some(sleeper) = half.and_then(|half| half.sleeper) {
            // The owner may (tibia.com, support, 152).
            // ASSUMED(15.40): nobody else, as TibiaWiki tells.
            let house = self.house_at(at).ok_or(Refusal::CannotUse)?;
            if self.house_access(id, house) < HouseAccess::Owner {
                return Err(Refusal::CannotUse);
            }
            self.put_out_of_bed(sleeper, at);
            self.show_effect(at, PUFF);
            return Ok(());
        }
        self.free_bed(id, at, type_id)?;
        let bed = Some(type_id);
        self.offer(id, Trainer { at, bed });
        Ok(())
    }

    /// Both halves of a bed a player may lie down on, the one for the head
    /// first. ASSUMED(15.40): either half can be used.
    fn free_bed(&self, id: CreatureId, at: Position, type_id: u16) -> Result<[Half; 2], Refusal> {
        let house = self.house_at(at).ok_or(Refusal::CannotUse)?;
        if self.house_access(id, house) < HouseAccess::Guest {
            return Err(Refusal::CannotUse);
        }
        let half = self.bed_half(at, |half| half.type_id == type_id);
        let halves = half.and_then(|half| self.whole_bed(half));
        let halves = halves.ok_or(Refusal::CannotUse)?;
        let is_free = |half: &Half| {
            let kind = self.types.get(half.type_id);
            half.sleeper.is_none() && kind.is_some_and(|kind| !kind.fixed)
        };
        if !halves.iter().all(is_free) {
            return Err(Refusal::CannotUse);
        }
        if !self.is_premium(id) {
            return Err(Refusal::NeedsPremium);
        }
        Ok(halves)
    }

    fn lie_down(&mut self, id: CreatureId, halves: [Half; 2]) -> Result<(), Refusal> {
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        let player = creature.player().ok_or(Refusal::NotPossible)?;
        let (character, is_male) = (player.character, player.is_male);
        let text: Box<str> = format!("{} is sleeping there.", creature.name).into();
        let since = i64::try_from(self.unix_time()).unwrap_or(i64::MAX);
        let [pillow, _] = halves;
        let others = self.creatures_at(pillow.at).any(|other| other != id);
        let looks = halves.map(|half| {
            let bed = self.types.bed(half.type_id)?;
            let look = bed.taken.get(usize::from(is_male)).copied()?;
            // One that cannot be told apart from a free bed would stay taken.
            let back = self.types.bed(look)?.free?;
            (back == half.type_id).then_some((half.handle, look))
        });
        let [Some(head), Some(feet)] = looks else {
            return Err(Refusal::CannotUse);
        };
        if others {
            return Err(Refusal::NoRoom);
        }
        self.teleport(id, pillow.at)?;
        for (handle, look) in [head, feet] {
            self.become_type(handle, look, None)?;
            for (name, value) in [
                (Attributes::SLEEPER, Attribute::Number(character.into())),
                (Attributes::SLEEPING_SINCE, Attribute::Number(since)),
                (DESCRIPTION, Attribute::Text(text.clone())),
            ] {
                self.set_attribute(handle, name, Some(value));
            }
        }
        self.houses.sleepers.insert(character, pillow.at);
        self.show_effect(pillow.at, SLEEP);
        let name = self.types.name(pillow.type_id);
        // Rock Me to Sleep, Modest Guest and Mister Sandman.
        let (achievement, times) = match name {
            name if name.contains("hammock") => (106, 100),
            name if name.contains("straw mat") => (107, 100),
            _ => (105, 500),
        };
        self.strive(id, achievement, times);
        Ok(())
    }

    /// The bed a character lies in, by the half for the head.
    pub(crate) fn bed_of(&self, character: u32) -> Option<Position> {
        self.houses.sleepers.get(&character).copied()
    }

    /// Takes a player who has just come back out of its bed, and gives it what
    /// it recovered there.
    pub fn get_up(&mut self, id: CreatureId) {
        let player = self.creature(id).and_then(Creature::player);
        let Some(character) = player.map(|player| player.character) else {
            return;
        };
        let here = self.bed_of(character);
        let slept = here.map_or(0, |at| self.free_from(character, at));
        let name = format!("{SLEPT}{character}");
        let before = match self.data.get(&name) {
            Some(&Data::Whole(before)) => u64::try_from(before).unwrap_or(0),
            _ => 0,
        };
        self.data.set(&name, None);
        self.rest(id, slept.saturating_add(before));
    }

    fn rest(&mut self, id: CreatureId, slept: u64) {
        let fed = slept.min(self.food_left(id) * FOOD_LASTS);
        if fed > 0 {
            let eaten = fed.div_ceil(FOOD_LASTS) * 1000;
            let now = self.now;
            let is_food = |it: &crate::Condition| it.kind == Ailment::Regeneration && it.slot == 0;
            if let Some(creature) = self.creature_mut(id) {
                let food = creature.conditions.iter_mut().find(|it| is_food(it));
                if let Some(food) = food {
                    food.ends_at = food.ends_at.saturating_sub(eaten);
                }
            }
            self.end_conditions(id, |it| is_food(it) && it.ends_at <= now);
            let points = u32::try_from(fed / SECONDS_PER_POINT).unwrap_or(u32::MAX);
            self.recover(id, points, points);
        }
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let most = Vocation::get(player.vocation).max_soul();
        let soul = u8::try_from(slept / SECONDS_PER_SOUL).unwrap_or(u8::MAX);
        if soul > 0 && player.soul < most {
            player.soul = player.soul.saturating_add(soul).min(most);
            self.tell_once(GameEvent::StatsChanged { id });
        }
    }

    /// Frees a bed of who sleeps there. It is not in the world, so what it
    /// recovered waits for it.
    pub(crate) fn put_out_of_bed(&mut self, sleeper: u32, at: Position) {
        let slept = self.free_from(sleeper, at);
        if slept > 0 {
            let slept = i64::try_from(slept).unwrap_or(i64::MAX);
            let name = format!("{SLEPT}{sleeper}");
            self.data.set(&name, Some(Data::Whole(slept)));
        }
    }

    /// Frees every bed of a house.
    pub(super) fn wake_house(&mut self, house: u32) {
        let sleepers = self.houses.sleepers.iter();
        let there: Vec<_> = sleepers
            .filter(|&(_, &at)| self.house_at(at).is_some_and(|it| it.plan.id == house))
            .map(|(&character, &at)| (character, at))
            .collect();
        for (character, at) in there {
            self.put_out_of_bed(character, at);
        }
    }

    /// Frees a bed. Returns for how many seconds it was slept in.
    fn free_from(&mut self, character: u32, at: Position) -> u64 {
        self.houses.sleepers.remove(&character);
        let Some(half) = self.bed_half(at, |half| half.sleeper == Some(character)) else {
            return 0;
        };
        let since = self.item_of(half.handle).and_then(|item| {
            let since = item.attributes()?.number(Attributes::SLEEPING_SINCE)?;
            u64::try_from(since).ok()
        });
        let halves = self.whole_bed(half).unwrap_or([half, half]);
        for half in halves {
            if half.sleeper == Some(character) {
                self.make_bed(half);
            }
        }
        since.map_or(0, |since| self.unix_time().saturating_sub(since))
    }

    fn make_bed(&mut self, half: Half) {
        for name in [Attributes::SLEEPER, Attributes::SLEEPING_SINCE, DESCRIPTION] {
            self.set_attribute(half.handle, name, None);
        }
        let free = self.types.bed(half.type_id).and_then(|bed| bed.free);
        if let Some(free) = free {
            let _ = self.become_type(half.handle, free, None);
        }
    }

    /// Learns who sleeps in a house that was just furnished, and frees the
    /// beds that look taken without anyone in them.
    pub(super) fn settle_beds(&mut self, tiles: &[Position]) {
        for &at in tiles {
            let Some(half) = self.bed_half(at, |_| true) else {
                continue;
            };
            let Some(bed) = self
                .types
                .bed(half.type_id)
                .filter(|bed| bed.free.is_some())
            else {
                continue;
            };
            let together = self
                .whole_bed(half)
                .is_some_and(|halves| halves.iter().all(|other| other.sleeper == half.sleeper));
            match half.sleeper {
                Some(sleeper) if together => {
                    if bed.is_pillow {
                        self.houses.sleepers.insert(sleeper, at);
                    }
                }
                _ => self.make_bed(half),
            }
        }
    }

    fn bed_half(&self, at: Position, wanted: impl Fn(&Half) -> bool) -> Option<Half> {
        self.house_at(at)?;
        let place = Place::Ground(at);
        let halves = self.piles.get(&at)?.entries.iter().filter_map(|entry| {
            let Entry::Own(item) = entry else {
                return None;
            };
            let is_bed = self.types.get(item.type_id)?.role == Role::Bed;
            let sleeper = item
                .attributes()
                .and_then(|it| it.number(Attributes::SLEEPER));
            is_bed.then_some(Half {
                at,
                handle: ItemHandle {
                    number: item.id,
                    place,
                },
                type_id: item.type_id,
                sleeper: sleeper
                    .and_then(|sleeper| u32::try_from(sleeper).ok())
                    .filter(|&sleeper| sleeper != 0),
            })
        });
        let mut halves = halves;
        halves.find(wanted)
    }

    /// Both halves of a bed, the one for the head first.
    fn whole_bed(&self, half: Half) -> Option<[Half; 2]> {
        let bed = self.types.bed(half.type_id)?;
        let (dx, dy) = bed.toward.offset();
        let there = half.at.offset(dx, dy, 0)?;
        let other = self.bed_half(there, |other| other.type_id == bed.partner)?;
        Some(if bed.is_pillow {
            [half, other]
        } else {
            [other, half]
        })
    }
}
