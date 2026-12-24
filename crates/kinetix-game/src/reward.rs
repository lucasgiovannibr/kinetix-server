// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What strong bosses leave: instead of one corpse, something for everyone
//! who fought, waiting in the reward chest of each one.

use kinetix_core::{Attribute, Attributes, ItemPlace};

use crate::{
    Creature, CreatureId, ItemHandle, MessageKind, MonsterKind, World,
    bosstiary::BOOSTED_BOSS_BONUS, item::ContainerId, monster::Drop,
};

/// The type of what holds the things of one boss.
const BAG: u16 = 19202;
/// ASSUMED(15.40): how long they wait, as in Canary.
const KEPT_SECONDS: u64 = 7 * 24 * 60 * 60;

/// Which of the things a boss may leave are drawn, and how likely.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draw {
    pub factor: f64,
    /// What only the best fighter may get.
    pub unique: bool,
    pub only_gear: bool,
    /// More of what is part of a creature, in hundredths of a percent.
    pub gut: u32,
}

impl Draw {
    pub(crate) const USUAL: Self = Self {
        factor: 1.0,
        unique: true,
        only_gear: false,
        gut: 0,
    };

    pub(crate) fn allows(self, drop: &Drop, is_gear: bool) -> bool {
        (self.unique || !drop.unique) && (!self.only_gear || (is_gear && !drop.unique))
    }
}

impl World {
    /// Gives everyone who fought a boss a share of what it leaves.
    ///
    /// ASSUMED(15.40): the shares follow the rules of Canary, except that
    /// healing others does not count and that who left the game gets nothing.
    pub(crate) fn give_rewards(&mut self, boss: CreatureId, kind: &MonsterKind) {
        let Some(creature) = self.creature(boss) else {
            return;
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
        for (order, (who, score)) in scores.into_iter().enumerate() {
            // More for whoever did more than what was to be expected.
            let factor = share * (1.0 + share).powf(score * count);
            self.reward_fighter(who, kind, factor, order == 0);
        }
    }

    fn reward_fighter(&mut self, id: CreatureId, kind: &MonsterKind, factor: f64, best: bool) {
        let Some(bag) = self.reward_bag(id) else {
            return;
        };
        let Some(inside) = self.item_of(bag).and_then(crate::Item::contents) else {
            return;
        };
        let bonus = self.extra_reward(id, kind);
        let mut draws = bonus / 100;
        draws += u32::from(self.chance.percent(bonus % 100));
        self.fill(
            inside,
            &kind.loot,
            0,
            Draw {
                factor,
                unique: best,
                only_gear: false,
                gut: 0,
            },
        );
        for _ in 0..draws {
            let draw = Draw {
                factor,
                unique: false,
                only_gear: true,
                gut: 0,
            };
            self.fill(inside, &kind.loot, 0, draw);
        }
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
        if self.put_inside(chest, bag).is_err() {
            let _ = self.remove_item(bag, None);
            return None;
        }
        self.close_bags(chest);
        Some(bag)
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
                place: crate::item::Place::Inside(chest),
            };
            let _ = self.remove_item(bag, None);
        }
        self.close_bags(chest);
    }
}
