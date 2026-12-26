// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Taking what monsters leave with one click, each kind of thing to the
//! container the player chose for it.

use kinetix_core::{ItemPlace, Position, Spot};
use kinetix_data::items::Role;

use crate::{
    Creature, CreatureId, GameEvent, ItemHandle, ItemRef, MessageKind, Place, Refusal, World,
    item::ContainerId, moving::Intent,
};

/// Milliseconds until the next one.
const PAUSE: u64 = 200;
/// Corpses of a tile taken care of at once, as the options of the client say.
const MOST_CORPSES: usize = 30;
/// Most types in the list of what to take or leave.
pub const MOST_LISTED: usize = 2000;

/// Categories as the client numbers them.
const GOLD: u8 = 30;
/// For whatever has no container of its own.
const REST: u8 = 31;

/// What a container is chosen for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Purpose {
    /// For what corpses had in them.
    Loot,
    /// For what comes from anywhere else.
    Obtain,
}

/// How a player wants its loot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Gathering {
    /// Takes only what is listed, instead of everything else.
    pub only_listed: bool,
    /// In order.
    pub listed: Vec<u16>,
    /// The main backpack takes what no other container does.
    pub uses_main: bool,
    /// Containers chosen, by category and purpose, with the number of each
    /// item. In order.
    pub chosen: Vec<(u8, Purpose, u64)>,
}

impl Gathering {
    fn wants(&self, type_id: u16) -> bool {
        self.listed.binary_search(&type_id).is_ok() == self.only_listed
    }
}

/// What came of taking several things.
#[derive(Default)]
struct Yield {
    gold: u64,
    items: u32,
    missed_gold: bool,
    missed_items: bool,
    too_heavy: bool,
    full: Option<u8>,
}

impl Yield {
    /// ASSUMED(15.40): the sentences are those of Canary.
    fn told(&self) -> String {
        let (gold, items) = (self.gold, self.items);
        match (gold, self.missed_gold, items, self.missed_items) {
            (0, false, 0, false) => "No loot.".into(),
            (1.., false, 0, false) => format!("You looted {gold} gold."),
            (1.., false, 1.., false) => {
                format!("You looted the complete {gold} gold and all dropped items.")
            }
            (1.., false, 1.., true) => format!(
                "You looted the complete {gold} gold, but you only looted some of the items."
            ),
            (1.., false, 0, true) => {
                format!("You looted the complete {gold} gold but none of the dropped items.")
            }
            (0, false, 1, false) => "You looted 1 item.".into(),
            (0, false, _, false) => "You looted all items.".into(),
            (1.., true, 1.., false) => format!(
                "You looted all of the dropped items, but you only looted {gold} of the dropped \
                 gold."
            ),
            (0, true, 1.., false) => {
                "You looted all of the dropped items but none of the dropped gold.".into()
            }
            (1.., true, 0, false) => format!("You only looted {gold} of the dropped gold."),
            (1.., true, 1.., true) => {
                format!("You only looted {gold} of the dropped gold and some of the dropped items.")
            }
            (1.., true, 0, true) => {
                format!("You only looted {gold} of the dropped gold but none of the dropped items.")
            }
            (0, false, 1.., true) => "You looted some of the dropped items.".into(),
            (0, true, 1.., true) => {
                "You looted some of the dropped items but none of the dropped gold.".into()
            }
            (0, true, 0, false) => "You looted none of the dropped gold.".into(),
            (0, true, 0, true) => {
                "You looted none of the dropped gold and none of the items.".into()
            }
            (0, false, 0, true) => "You looted none of the dropped items.".into(),
        }
    }
}

fn category_name(category: u8) -> &'static str {
    match category {
        1 => "Armors",
        2 => "Amulets",
        3 => "Boots",
        4 => "Containers",
        5 => "Decoration",
        6 => "Food",
        7 => "Helmets",
        8 => "Legs",
        9 => "Others",
        10 => "Potions",
        11 => "Rings",
        12 => "Runes",
        13 => "Shields",
        14 => "Tools",
        15 => "Valuables",
        16 => "Weapons: Ammunition",
        17 => "Weapons: Axes",
        18 => "Weapons: Clubs",
        19 => "Weapons: Distance",
        20 => "Weapons: Swords",
        21 => "Weapons: Wands",
        24 => "Creature Products",
        25 => "Quiver",
        27 => "Fist Weapons",
        GOLD => "Gold",
        _ => "Unassigned Loot",
    }
}

impl World {
    fn gathering(&self, id: CreatureId) -> Option<&Gathering> {
        Some(&self.creature(id)?.player()?.gathering)
    }

    fn category_of(&self, type_id: u16) -> u8 {
        if crate::money::worth(type_id) > 0 {
            return GOLD;
        }
        let category = self.types.get(type_id).map_or(0, |kind| kind.category);
        if category == 0 { REST } else { category }
    }

    /// A container the player carries, by the number of its item.
    fn own_container(&self, id: CreatureId, number: u64) -> Option<(ContainerId, u16)> {
        let body = self.body(id)?.iter().flatten();
        let mut pending: Vec<_> = body
            .filter_map(|item| Some((item, item.contents?)))
            .collect();
        while let Some((item, inside)) = pending.pop() {
            if item.id == number {
                return Some((inside, item.type_id));
            }
            let items = self.container(inside).into_iter().flat_map(|it| &it.items);
            pending.extend(items.filter_map(|item| Some((item, item.contents?))));
        }
        None
    }

    /// Containers chosen, by category, with the type of the one for loot and
    /// of the one for everything else. Zero for none.
    #[must_use]
    pub fn chosen_containers(&self, id: CreatureId) -> Vec<(u8, u16, u16)> {
        let mut list: Vec<(u8, u16, u16)> = Vec::new();
        let chosen = self.gathering(id).map_or(&[][..], |it| &it.chosen);
        for &(category, purpose, number) in chosen {
            let Some((_, type_id)) = self.own_container(id, number) else {
                continue;
            };
            if list.last().is_none_or(|last| last.0 != category) {
                list.push((category, 0, 0));
            }
            if let Some(last) = list.last_mut() {
                match purpose {
                    Purpose::Loot => last.1 = type_id,
                    Purpose::Obtain => last.2 = type_id,
                }
            }
        }
        list
    }

    /// The choices whose containers the player still has, with the number of
    /// the purpose and of the item.
    #[must_use]
    pub fn lasting_containers(&self, id: CreatureId) -> Vec<(u8, u8, u64)> {
        let chosen = self.gathering(id).map_or(&[][..], |it| &it.chosen);
        let chosen = chosen
            .iter()
            .filter(|it| self.own_container(id, it.2).is_some());
        chosen
            .map(|&(category, purpose, number)| {
                (category, u8::from(purpose == Purpose::Obtain), number)
            })
            .collect()
    }

    /// Chooses a container the player carries for a category, or none.
    pub fn choose_container(
        &mut self,
        id: CreatureId,
        category: u8,
        purpose: Purpose,
        spot: Option<(Spot, u8, u16)>,
    ) {
        if !(1..=REST).contains(&category) {
            return;
        }
        let number = match spot {
            None => None,
            Some((spot, _, type_id)) => {
                let found = self.carried_at(id, spot, type_id);
                let found = found.filter(|&(place, number)| {
                    self.owner(place) == Some(id)
                        && !self.is_store_inbox(place)
                        && self
                            .item(place, number)
                            .is_some_and(|item| item.contents.is_some())
                });
                let Some((_, number)) = found else {
                    return self.refuse(id, Refusal::NotPossible);
                };
                Some(number)
            }
        };
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            let chosen = &mut player.gathering.chosen;
            chosen.retain(|it| (it.0, it.1) != (category, purpose));
            chosen.extend(number.map(|number| (category, purpose, number)));
            chosen.sort_unstable();
        }
        self.emit(GameEvent::GatheringChanged { id });
    }

    /// Opens a container that was chosen.
    pub fn open_chosen(&mut self, id: CreatureId, category: u8, purpose: Purpose) {
        let chosen = self.gathering(id).map_or(&[][..], |it| &it.chosen);
        let number = chosen.iter().find(|it| (it.0, it.1) == (category, purpose));
        let found = number.and_then(|&(_, _, number)| self.own_container(id, number));
        let Some((container, _)) = found else {
            return self.refuse(id, Refusal::NotPossible);
        };
        if self.window_showing(id, container).is_some() {
            return;
        }
        if let Some(window) = self.free_window(id) {
            let _ = self.show(id, window, container);
        }
    }

    pub fn set_gathering_fallback(&mut self, id: CreatureId, uses_main: bool) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.gathering.uses_main = uses_main;
        }
    }

    /// Says which types to take, or to leave.
    pub fn list_loot(&mut self, id: CreatureId, only_listed: bool, mut listed: Vec<u16>) {
        listed.truncate(MOST_LISTED);
        listed.sort_unstable();
        listed.dedup();
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.gathering.only_listed = only_listed;
            player.gathering.listed = listed;
        }
    }

    /// Puts an item in the container chosen for it. Returns how many units
    /// found a place.
    fn stow_away(
        &mut self,
        id: CreatureId,
        (from, number): (Place, u64),
        purpose: Purpose,
    ) -> Result<u16, Refusal> {
        let item = self.item(from, number).ok_or(Refusal::NotPossible)?;
        let (type_id, before) = (item.type_id, item.count);
        let category = self.category_of(type_id);
        let gathering = self.gathering(id).ok_or(Refusal::NotPossible)?;
        let chosen = |category| {
            let mut chosen = gathering.chosen.iter();
            let found = chosen.find(|it| (it.0, it.1) == (category, purpose));
            found.and_then(|it| self.own_container(id, it.2))
        };
        let main = || {
            let worn = self.worn_item(id, MAIN, None)?;
            Some((worn.contents()?, worn.type_id))
        };
        let chosen = chosen(category).or_else(|| chosen(REST));
        let targets = [chosen, main().filter(|_| gathering.uses_main)];
        let targets: Vec<_> = targets.into_iter().flatten().map(|it| it.0).collect();
        if targets.is_empty() {
            return Err(Refusal::NotPossible);
        }
        let mut problem = Refusal::NoRoom;
        for target in targets {
            match self.pour(id, (from, number), target) {
                Ok(()) => {}
                Err(reason) => problem = reason,
            }
            if self.item(from, number).is_none() {
                return Ok(before);
            }
        }
        let left = self.item(from, number).map_or(0, |item| item.count);
        if left < before {
            return Ok(before - left);
        }
        Err(problem)
    }

    /// Moves as much of an item as fits into a container and those inside it.
    pub(crate) fn pour(
        &mut self,
        id: CreatureId,
        (from, number): (Place, u64),
        target: ContainerId,
    ) -> Result<(), Refusal> {
        let mut problem = None;
        for container in self.items.tree(target) {
            while let Some(item) = self.item(from, number) {
                let units = item.count;
                match self.container_destination(id, from, number, units, container) {
                    Ok(Some(destination)) => {
                        self.carry_out(id, from, number, units, destination);
                        let left = self.item(from, number).map_or(0, |item| item.count);
                        if left == units {
                            break;
                        }
                    }
                    Ok(None) => return Ok(()),
                    Err(reason) => {
                        problem = problem.or(Some(reason));
                        break;
                    }
                }
            }
            if self.item(from, number).is_none() {
                return Ok(());
            }
        }
        Err(problem.unwrap_or(Refusal::NoRoom))
    }

    /// Takes what a player wants out of a container.
    fn empty(&mut self, id: CreatureId, container: ContainerId, taken: &mut Yield) {
        let inside: Vec<_> = self
            .items
            .tree(container)
            .into_iter()
            .filter_map(|id| Some((Place::Inside(id), self.container(id)?)))
            .flat_map(|(place, it)| {
                let items = it.items.iter();
                items.map(move |item| (place, item.id, item.type_id, item.count))
            })
            .collect();
        for (place, number, type_id, count) in inside {
            // It may have left with the bag it was in.
            if self.item(place, number).is_none()
                || self.items.root(place) != self.items.root(Place::Inside(container))
            {
                continue;
            }
            let worth = crate::money::worth(type_id);
            let cargo = self.cargo(place, number, count);
            let result = match self.gathering(id).is_some_and(|it| it.wants(type_id)) {
                true => self.stow_away(id, (place, number), Purpose::Loot),
                false => Ok(0),
            };
            let moved = *result.as_ref().unwrap_or(&0);
            match result {
                Err(Refusal::TooHeavy) => taken.too_heavy = true,
                Err(Refusal::NoRoom | Refusal::ContainerFull | Refusal::TooManyItems) => {
                    taken.full = Some(self.category_of(type_id));
                }
                _ => {}
            }
            if worth > 0 {
                taken.gold += worth * u64::from(moved);
                taken.missed_gold |= moved < count;
            } else {
                taken.items += u32::from(moved > 0);
                taken.missed_items |= moved < count;
            }
            self.note_taken(id, Some(container), cargo, moved);
        }
    }

    /// Takes what is wanted from a corpse, from those all around, or a single
    /// item from an open window.
    pub fn quick_loot(
        &mut self,
        id: CreatureId,
        around: bool,
        (spot, stack, type_id): (Spot, u8, u16),
        now: u64,
    ) {
        self.act(id, Intent::Loot(spot, stack, type_id, around), now, true);
    }

    pub(crate) fn try_quick_loot(
        &mut self,
        id: CreatureId,
        around: bool,
        (spot, stack, type_id): (Spot, u8, u16),
    ) -> Result<(), Refusal> {
        if !self.is_rested(id, PAUSE) {
            return Err(Refusal::Exhausted);
        }
        let mut taken = Yield::default();
        let Spot::Tile(position) = spot else {
            return self.loot_one(id, spot, type_id);
        };
        if self
            .types
            .get(type_id)
            .is_some_and(|kind| kind.role == Role::RewardChest)
        {
            self.pointed_index(position, stack.into(), type_id)
                .ok_or(Refusal::NotPossible)?;
            return self.collect_rewards(id);
        }
        let mut corpses = 0;
        if around {
            let here = self.creature(id).ok_or(Refusal::NotPossible)?.position();
            for (x, y) in (0..9).map(|n| (n % 3, n / 3)) {
                let near = Position::new(
                    (here.x + x).saturating_sub(1),
                    (here.y + y).saturating_sub(1),
                    here.z,
                );
                for corpse in self.corpses_at(id, near) {
                    self.empty(id, corpse, &mut taken);
                    corpses += 1;
                }
            }
        } else {
            let (place, number) = self.find(id, spot, stack, type_id, |_| Ok(()))?;
            let corpse = self.lootable(id, place, number);
            let corpse = corpse.or_else(|| self.corpses_at(id, position).first().copied());
            self.empty(id, corpse.ok_or(Refusal::NotPossible)?, &mut taken);
            corpses = 1;
        }
        self.tell(id, MessageKind::Status, &taken.told());
        if corpses > 1 {
            let text = format!("You looted {corpses} corpses.");
            self.tell(id, MessageKind::Loot, &text);
        }
        self.warn_about_room(id, &taken);
        Ok(())
    }

    fn warn_about_room(&mut self, id: CreatureId, taken: &Yield) {
        let text = match (taken.too_heavy, taken.full) {
            (true, _) => {
                "Attention! The loot you are trying to pick up is too heavy for you to carry."
                    .to_owned()
            }
            (false, Some(category)) => {
                let name = category_name(category);
                format!("Attention! The container assigned to category {name} is full.")
            }
            _ => return,
        };
        self.tell(id, MessageKind::Highlight, &text);
    }

    /// The inside of a corpse, if the player may take from it.
    fn lootable(&self, id: CreatureId, place: Place, number: u64) -> Option<ContainerId> {
        let item = self.item(place, number)?;
        let marks = ItemRef::Own(item).marks();
        let is_corpse = self.types.get(item.type_id)?.role == Role::Corpse;
        let is_free = marks.action_id == 0 && marks.unique_id == 0;
        let allowed = is_corpse && is_free && self.may_open(id, number);
        // Of a boss, each one takes what is its own.
        let contents = match self.own_spoils(id, number) {
            Some(own) => own,
            None => item.contents,
        };
        contents.filter(|_| allowed)
    }

    fn corpses_at(&self, id: CreatureId, position: Position) -> Vec<ContainerId> {
        let numbers = self.stack(position).into_iter().flatten();
        let numbers = numbers.filter_map(|item| match item {
            ItemRef::Own(item) => Some(item.id),
            ItemRef::Map(_) => None,
        });
        let place = Place::Ground(position);
        let corpses = numbers.filter_map(|number| self.lootable(id, place, number));
        corpses.take(MOST_CORPSES).collect()
    }

    /// Takes a single thing from the open window of a corpse.
    fn loot_one(&mut self, id: CreatureId, spot: Spot, type_id: u16) -> Result<(), Refusal> {
        let found = self.carried_at(id, spot, type_id);
        let (place, number) = found.ok_or(Refusal::NotPossible)?;
        let Place::Ground(_) = self.items.root(place) else {
            return Err(Refusal::NotPossible);
        };
        self.may_carry(id, (place, Place::Nowhere), false)?;
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        if self.is_bound(item) || self.is_fastened(item) {
            return Err(Refusal::CannotTake);
        }
        let corpse = self.corpse_around(place);
        let cargo = self.cargo(place, number, item.count);
        let moved = self.stow_away(id, (place, number), Purpose::Loot)?;
        self.note_taken(id, corpse, cargo, moved);
        let text = match crate::money::worth(type_id) * u64::from(moved) {
            0 => "You looted 1 item.".to_owned(),
            gold => format!("You looted {gold} gold."),
        };
        self.tell(id, MessageKind::Loot, &text);
        Ok(())
    }

    /// Takes everything that waits in the reward chest.
    fn collect_rewards(&mut self, id: CreatureId) -> Result<(), Refusal> {
        self.tidy_rewards(id);
        let chest = self
            .keeps(id, ItemPlace::REWARDS)
            .filter(|_| self.rewards(id) > 0)
            .ok_or(Refusal::NoRewards)?;
        let bags: Vec<_> = self.inside(chest).collect();
        let mut taken = Yield::default();
        for bag in bags {
            let Some(inside) = self.item_of(bag).and_then(crate::Item::contents) else {
                continue;
            };
            self.empty(id, inside, &mut taken);
            if self.container(inside).is_some_and(|it| it.items.is_empty()) {
                let _ = self.remove_item(bag, None);
            }
        }
        self.tell(id, MessageKind::Status, &taken.told());
        self.warn_about_room(id, &taken);
        Ok(())
    }

    /// Sends what a window shows to the containers chosen for each kind of
    /// thing.
    pub fn distribute(&mut self, id: CreatureId, window: u8, nested: bool) {
        const PAUSE_DISTRIBUTING: u64 = 500;
        let shown = self.window(id, window);
        let Some(shown) = shown.filter(|&it| self.owner(Place::Inside(it)) == Some(id)) else {
            return self.refuse(id, Refusal::NotPossible);
        };
        if self.is_store_inbox(Place::Inside(shown)) {
            return self.refuse(id, Refusal::NotPossible);
        }
        if !self.is_rested(id, PAUSE_DISTRIBUTING) {
            return self.refuse(id, Refusal::Exhausted);
        }
        let containers = match nested {
            true => self.items.tree(shown),
            false => vec![shown],
        };
        let gathering = self.gathering(id).cloned().unwrap_or_default();
        let target_of = |world: &Self, category| {
            let mut chosen = gathering.chosen.iter();
            let found = chosen.find(|it| (it.0, it.1) == (category, Purpose::Obtain));
            found.and_then(|it| world.own_container(id, it.2))
        };
        let mut moved = 0;
        for container in containers {
            let place = Place::Inside(container);
            let items: Vec<ItemHandle> = self.inside(container).collect();
            for item in items {
                let Some(found) = self.item(place, item.number()) else {
                    continue;
                };
                // Bags stay where they are.
                if found.contents.is_some() {
                    continue;
                }
                let category = self.category_of(found.type_id);
                let target = target_of(self, category).or_else(|| target_of(self, REST));
                if let Some((target, _)) = target
                    && target != container
                    && self.pour(id, (place, item.number()), target).is_ok()
                {
                    moved += 1;
                }
            }
        }
        if moved == 0 {
            self.refuse(id, Refusal::NotPossible);
        }
    }
}

/// The slot of the backpack.
const MAIN: u8 = 3;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_says_what_to_take_or_to_leave() {
        let mut gathering = Gathering {
            listed: vec![5, 9],
            ..Gathering::default()
        };
        assert!(gathering.wants(4) && !gathering.wants(5));
        gathering.only_listed = true;
        assert!(!gathering.wants(4) && gathering.wants(9));
    }
}
