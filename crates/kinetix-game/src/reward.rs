// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What strong bosses leave: instead of one corpse, something for everyone
//! who fought, waiting in the reward chest of each one.

use std::sync::Arc;

use kinetix_core::{Attribute, Attributes, ItemPlace};
use kinetix_data::items::Extra;

use crate::{
    Creature, CreatureId, ItemHandle, MessageKind, MonsterKind, World,
    bosstiary::BOOSTED_BOSS_BONUS, item::ContainerId, item::Place, monster::Drop,
};

/// How much more likely some types of item are.
pub type Odds = Vec<(u16, f64)>;

/// The type of what holds the things of one boss.
const BAG: u16 = 19202;
/// ASSUMED(15.40): how long they wait, as in Canary.
const KEPT_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Which of the things a boss may leave are drawn, and how likely.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draw<'a> {
    pub factor: f64,
    /// What only the best fighter may get.
    pub unique: bool,
    pub only_gear: bool,
    /// More of what is part of a creature, in hundredths of a percent.
    pub gut: u32,
    pub odds: &'a [(u16, f64)],
}

impl Draw<'_> {
    pub(crate) const fn usual() -> Self {
        Self {
            factor: 1.0,
            unique: true,
            only_gear: false,
            gut: 0,
            odds: &[],
        }
    }

    /// How much more likely something is than what its monster says.
    pub(crate) fn odds_of(self, type_id: u16) -> f64 {
        let own = self.odds.iter().find(|(known, _)| *known == type_id);
        self.factor * own.map_or(1.0, |(_, times)| *times)
    }

    pub(crate) fn allows(self, drop: &Drop, is_gear: bool) -> bool {
        (self.unique || !drop.unique) && (!self.only_gear || (is_gear && !drop.unique))
    }
}

impl World {
    /// Whether a monster leaves nothing in its corpse.
    #[must_use]
    pub fn is_barren(&self, id: CreatureId) -> bool {
        let monster = self.creature(id).and_then(Creature::monster);
        monster.is_some_and(|monster| monster.is_barren)
    }

    /// Makes a monster leave nothing, or what it usually does.
    pub fn set_barren(&mut self, id: CreatureId, barren: bool) {
        if let Some(monster) = self.creatures.get_mut(id).and_then(Creature::monster_mut) {
            monster.is_barren = barren;
        }
    }

    /// Makes defeating a monster count for the bosstiary, or not.
    pub fn set_counted(&mut self, id: CreatureId, counted: bool) {
        if let Some(monster) = self.creatures.get_mut(id).and_then(Creature::monster_mut) {
            monster.is_uncounted = !counted;
        }
    }

    /// The players who hurt a creature, by themselves or through others.
    #[must_use]
    pub fn fighters(&self, id: CreatureId) -> Vec<CreatureId> {
        let mut found = Vec::new();
        for (by, _, _) in self.wounds(id) {
            let who = self.leader(by);
            let is_player = self.creature(who).is_some_and(|it| it.player().is_some());
            if is_player && !found.contains(&who) {
                found.push(who);
            }
        }
        found
    }

    /// Gives everyone who fought a boss that just died a share of what it
    /// leaves, once. Everything is `times` more likely, and some things have
    /// odds of their own for some players. Gives what each one got.
    pub fn share_spoils(
        &mut self,
        boss: CreatureId,
        times: f64,
        odds: &[(CreatureId, Odds)],
    ) -> Vec<(CreatureId, Vec<u16>)> {
        let Some(creature) = self.creatures.get_mut(boss) else {
            return Vec::new();
        };
        let has_fallen = creature.health() == 0 && creature.master.is_none();
        let Some(monster) = creature.monster_mut() else {
            return Vec::new();
        };
        let waits = has_fallen && monster.kind.reward_boss && !monster.is_barren;
        if !waits || std::mem::replace(&mut monster.is_shared, true) {
            return Vec::new();
        }
        let kind = Arc::clone(&monster.kind);
        self.give_rewards(boss, &kind, times, odds)
    }

    /// ASSUMED(15.40): the shares follow the rules of Canary, except that
    /// healing others does not count and that who left the game gets nothing.
    fn give_rewards(
        &mut self,
        boss: CreatureId,
        kind: &MonsterKind,
        times: f64,
        odds: &[(CreatureId, Odds)],
    ) -> Vec<(CreatureId, Vec<u16>)> {
        let Some(creature) = self.creature(boss) else {
            return Vec::new();
        };
        // What each one did to it and suffered from it.
        let mut fighters: Vec<(CreatureId, f64, f64)> = Vec::new();
        for wound in creature.wounds.clone() {
            let who = self.leader(wound.by);
            let Some(player) = self.creature(who).filter(|it| it.player().is_some()) else {
                continue;
            };
            let suffered = player.wounds.iter().find(|wound| wound.by == boss);
            let suffered = suffered.map_or(0, |wound| wound.amount);
            // Never more than what a fight can reach.
            #[allow(clippy::cast_precision_loss)]
            let (dealt, suffered) = (wound.amount as f64, suffered as f64);
            match fighters.iter_mut().find(|(known, _, _)| *known == who) {
                Some((_, all, _)) => *all += dealt,
                None => fighters.push((who, dealt, suffered)),
            }
        }
        let dealt: f64 = fighters.iter().map(|it| it.1).sum();
        let suffered: f64 = fighters.iter().map(|it| it.2).sum();
        let part = |amount: f64, all: f64| if all > 0.0 { amount / all } else { 0.0 };
        let mut scores: Vec<(CreatureId, f64)> = fighters
            .into_iter()
            .map(|(who, one, other)| (who, (part(one, dealt) + part(other, suffered)) / 2.0))
            .collect();
        scores.sort_by(|one, other| other.1.total_cmp(&one.1));
        let count = f64::from(u32::try_from(scores.len()).unwrap_or(u32::MAX));
        let share = count.cbrt().recip();
        let mut given = Vec::new();
        for (order, (who, score)) in scores.into_iter().enumerate() {
            // More for whoever did more than what was to be expected.
            let factor = times * share * (1.0 + share).powf(score * count);
            let own = odds.iter().find(|(it, _)| *it == who);
            let draw = Draw {
                // Double loot does not reach these bosses; they have an event
                // of their own.
                factor: factor * self.festivity.boss_loot(),
                unique: order == 0,
                odds: own.map_or(&[], |(_, odds)| odds),
                ..Draw::usual()
            };
            given.push((who, self.reward_fighter(who, kind, draw)));
        }
        given
    }

    /// Gives the types of what a player found.
    fn reward_fighter(&mut self, id: CreatureId, kind: &MonsterKind, draw: Draw<'_>) -> Vec<u16> {
        let Some(bag) = self.reward_bag(id) else {
            return Vec::new();
        };
        let Some(inside) = self.item_of(bag).and_then(crate::Item::contents) else {
            return Vec::new();
        };
        let bonus = self.extra_reward(id, kind);
        let mut draws = bonus / 100;
        draws += u32::from(self.chance.percent(bonus % 100));
        self.fill(inside, &kind.loot, 0, draw);
        let more = Draw {
            unique: false,
            only_gear: true,
            ..draw
        };
        for _ in 0..draws {
            self.fill(inside, &kind.loot, 0, more);
        }
        if let Some(boss) = kind.boss {
            for gem in crate::wheel::gems::of_a_boss(boss.rank, &mut self.chance) {
                if let Some(gem) = self.create_item(gem, 1) {
                    let _ = self.put_inside(inside, gem);
                }
            }
        }
        let units = self.units_inside(inside).into_iter();
        let mut types: Vec<_> = units.map(|it| it.0).collect();
        types.sort_unstable();
        types.dedup();
        let found = self.list_contents(inside);
        if found.is_empty() {
            let _ = self.remove_item(bag, None);
        }
        let found = match found.is_empty() {
            true => "nothing".to_owned(),
            false => found.join(", "),
        };
        let more = if draws > 0 { " (boss bonus)" } else { "" };
        let text = format!(
            "The following items dropped by {} are available in your reward chest: {found}{more}.",
            kind.name
        );
        self.tell(id, MessageKind::Loot, &text);
        types
    }

    /// What more a boss leaves for a player, in a hundred.
    fn extra_reward(&self, id: CreatureId, kind: &MonsterKind) -> u32 {
        let Some(boss) = kind.boss else { return 0 };
        if self.boosted().boss == boss.race {
            return BOOSTED_BOSS_BONUS.into();
        }
        let player = self.creature(id).and_then(Creature::player);
        let chosen = player.is_some_and(|it| it.boss_places.chosen.contains(&boss.race));
        match chosen {
            true => self.boss_place_bonus(id, boss.race).into(),
            false => 0,
        }
    }

    /// Another bag in the reward chest of a player, with the time it came.
    pub fn reward_bag(&mut self, id: CreatureId) -> Option<ItemHandle> {
        let chest = self.keeps(id, ItemPlace::REWARDS)?;
        let bag = self.create_item(BAG, 1)?;
        let now = i64::try_from(self.unix_time()).unwrap_or(i64::MAX);
        let _ = self.set_attribute(bag, Attributes::WRITTEN_AT, Some(Attribute::Number(now)));
        // Nobody could put it there by hand: it is made not to be moved.
        let to = Place::Inside(chest);
        self.transfer_whole(Place::Nowhere, bag.number, to);
        self.note_change(self.keeper(to));
        self.close_bags(chest);
        Some(bag)
    }

    /// Puts things for a player in a bag of its own in the reward chest.
    /// Gives how many there was place for.
    pub fn give_reward(&mut self, id: CreatureId, type_id: u16, count: u32) -> u32 {
        const MOST_STACKS: usize = 20;
        let Some(bag) = self.reward_bag(id) else {
            return 0;
        };
        let inside = self.item_of(bag).and_then(crate::Item::contents);
        let mut left = count;
        for _ in 0..MOST_STACKS {
            let units = match self.types.get(type_id).map(|kind| kind.extra) {
                Some(Extra::Count) => left.min(crate::item::FULL_STACK.into()),
                _ => left.min(1),
            };
            let Some(inside) = inside.filter(|_| units > 0) else {
                break;
            };
            let count = u16::try_from(units).unwrap_or(1);
            let Some(item) = self.create_item(type_id, count) else {
                break;
            };
            left -= units;
            self.transfer_whole(Place::Nowhere, item.number, Place::Inside(inside));
        }
        if left == count {
            let _ = self.remove_item(bag, None);
        }
        count - left
    }

    /// How many bosses left something that still waits for a player.
    #[must_use]
    pub fn rewards(&self, id: CreatureId) -> usize {
        let chest = self.keeps(id, ItemPlace::REWARDS);
        let chest = chest.and_then(|chest| self.items.containers.get(chest));
        chest.map_or(0, |chest| chest.items.len())
    }

    /// Lets nobody put things in the bags of a reward chest.
    fn close_bags(&mut self, chest: ContainerId) {
        let bags = self.items.containers.get(chest).into_iter();
        let bags: Vec<_> = bags
            .flat_map(|chest| chest.items.iter().filter_map(crate::Item::contents))
            .collect();
        for bag in bags {
            if let Some(bag) = self.items.containers.get_mut(bag) {
                bag.hold = crate::depot::Hold::Inbox;
            }
        }
    }

    /// Takes the bags that are empty or waited for too long out of the
    /// reward chest of a player who arrives.
    pub(crate) fn tidy_rewards(&mut self, id: CreatureId) {
        let Some(chest) = self.keeps(id, ItemPlace::REWARDS) else {
            return;
        };
        let now = self.unix_time();
        let bags = self.items.containers.get(chest).into_iter();
        let bags = bags.flat_map(|chest| &chest.items).filter(|bag| {
            let since = bag
                .attributes()
                .and_then(|own| own.number(Attributes::WRITTEN_AT));
            let since = since.and_then(|since| u64::try_from(since).ok());
            let old = since.is_some_and(|since| since + KEPT_SECONDS < now);
            let inside = bag.contents().and_then(|id| self.items.containers.get(id));
            old || inside.is_none_or(|inside| inside.items.is_empty())
        });
        let bags: Vec<_> = bags.map(|bag| bag.id).collect();
        for bag in bags {
            let bag = ItemHandle {
                number: bag,
                place: Place::Inside(chest),
            };
            let _ = self.remove_item(bag, None);
        }
        self.close_bags(chest);
    }
}
