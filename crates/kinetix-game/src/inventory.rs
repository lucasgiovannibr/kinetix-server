// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a player wears and carries.

use std::collections::{HashMap, VecDeque};

use kinetix_core::{ItemPlace, StoredItem};
use kinetix_data::items::{Weapon, Wear};

use crate::{
    Creature, CreatureId, GameEvent, Look, Refusal, World,
    depot::Hold,
    item::{Item, ItemRef, Place},
};

/// Body slots, as the client numbers them.
pub mod slot {
    pub const RIGHT_HAND: u8 = 5;
    pub const LEFT_HAND: u8 = 6;
    /// The last one players fill by themselves.
    pub const EXTRA: u8 = 10;
    /// What was bought in the store. Only the store moves things there.
    pub const STORE_INBOX: u8 = 11;
}

/// Items worn, by slot. The first place is never used.
pub(crate) type Body = [Option<Item>; slot::STORE_INBOX as usize + 1];

impl World {
    pub(crate) fn body(&self, id: CreatureId) -> Option<&Body> {
        Some(&self.creature(id)?.player()?.body)
    }

    pub(crate) fn body_mut(&mut self, id: CreatureId, slot: u8) -> Option<&mut Option<Item>> {
        let player = self.creature_mut(id)?.player_mut()?;
        player.body.get_mut(usize::from(slot)).filter(|_| slot != 0)
    }

    /// What is worn in a slot.
    #[must_use]
    pub fn worn(&self, id: CreatureId, slot: u8) -> Option<Look> {
        let item = self.worn_item(id, slot, None)?;
        Some(ItemRef::Own(item).look())
    }

    /// `apart` is a slot to be taken as empty.
    pub(crate) fn worn_item(&self, id: CreatureId, slot: u8, apart: Option<u8>) -> Option<&Item> {
        self.body(id)?
            .get(usize::from(slot))?
            .as_ref()
            .filter(|_| apart != Some(slot))
    }

    /// Whether a type of item can be worn in a slot, taking the slot itself
    /// and `apart` as empty.
    pub(crate) fn can_wear(
        &self,
        id: CreatureId,
        type_id: u16,
        slot: u8,
        apart: Option<u8>,
    ) -> Result<(), Refusal> {
        let kind = self.types.get(type_id).ok_or(Refusal::NotPossible)?;
        let other = |slot| {
            self.worn_item(id, slot, apart)
                .and_then(|item| self.types.get(item.type_id))
        };
        // A bow takes both hands but leaves room for a quiver.
        match (slot, kind.wear) {
            (slot::LEFT_HAND, Some(Wear::BothHands)) => match other(slot::RIGHT_HAND) {
                Some(held) if !(held.quiver && kind.weapon == Weapon::Distance) => {
                    Err(Refusal::BothHandsNeeded)
                }
                _ => Ok(()),
            },
            (slot::RIGHT_HAND, Some(Wear::Slot(slot::RIGHT_HAND))) => {
                match other(slot::LEFT_HAND) {
                    Some(held)
                        if held.wear == Some(Wear::BothHands)
                            && !(kind.quiver && held.weapon == Weapon::Distance) =>
                    {
                        Err(Refusal::BothHandsNeeded)
                    }
                    _ => Ok(()),
                }
            }
            (slot, Some(Wear::Slot(fits))) if slot == fits && slot <= slot::EXTRA => Ok(()),
            (_, Some(Wear::BothHands)) => Err(Refusal::PutInBothHands),
            _ => Err(Refusal::CannotWearThere),
        }
    }

    /// Weight of everything a player has, in hundredths of an ounce.
    #[must_use]
    pub fn carried_weight(&self, id: CreatureId) -> u64 {
        let worn = self.body(id).into_iter().flatten().flatten();
        worn.map(|item| self.items.weight(item, item.count, &self.types))
            .sum()
    }

    /// Weight a player can still take, in hundredths of an ounce.
    #[must_use]
    pub fn free_capacity(&self, id: CreatureId) -> u32 {
        let free = u64::from(self.whole_capacity(id)).saturating_sub(self.carried_weight(id));
        u32::try_from(free).unwrap_or(u32::MAX)
    }

    /// Everything a player wears and carries, except what the store keeps.
    pub fn carried(&self, id: CreatureId) -> impl Iterator<Item = Look> + '_ {
        let worn = self
            .body(id)
            .into_iter()
            .flat_map(|body| body.iter().take(usize::from(slot::STORE_INBOX)).flatten());
        worn.flat_map(|item| {
            let inside = item.contents.map(|id| self.items.tree(id));
            let inside = inside.into_iter().flatten();
            let inside = inside.filter_map(|id| self.items.containers.get(id));
            std::iter::once(item).chain(inside.flat_map(|container| &container.items))
        })
        .map(|item| ItemRef::Own(item).look())
    }

    /// Copies everything a player has, in the depot too, to be saved. Containers come before
    /// what is inside them.
    #[must_use]
    pub fn belongings(&self, id: CreatureId) -> Vec<StoredItem> {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return Vec::new();
        };
        let worn = (0..).zip(&player.body);
        let worn = worn.filter_map(|(slot, item)| Some((ItemPlace::Body(slot), item.as_ref()?)));
        let kept = self.kept(id).flat_map(|(number, container)| {
            let items = self.items.containers.get(container).into_iter();
            let items = items.flat_map(|container| &container.items);
            items.map(move |item| (ItemPlace::Kept(number), item))
        });
        let mut saved = self.stored(worn.chain(kept));
        saved.extend(player.withheld.iter().cloned());
        saved
    }

    /// Copies items with everything inside them. Containers come before what
    /// is in them.
    pub(crate) fn stored<'a>(
        &'a self,
        outermost: impl IntoIterator<Item = (ItemPlace, &'a Item)>,
    ) -> Vec<StoredItem> {
        let mut saved = Vec::new();
        let mut containers = VecDeque::new();
        let mut save = |item: &Item, place, containers: &mut VecDeque<_>| {
            containers.extend(item.contents.map(|contents| (item.id, contents)));
            let mut attributes = item.attributes.clone();
            if let Some(left) = self.fading_left(item.id) {
                crate::wearing::set_left(&mut attributes, Some(left));
            }
            saved.push(StoredItem {
                id: item.id,
                place,
                type_id: item.type_id,
                count: item.count,
                attributes,
            });
        };
        for (place, item) in outermost {
            save(item, place, &mut containers);
        }
        while let Some((id, contents)) = containers.pop_front() {
            if let Some(container) = self.items.containers.get(contents) {
                for item in &container.items {
                    save(item, ItemPlace::Inside(id), &mut containers);
                }
            }
        }
        saved
    }

    /// Gives a player what was saved. Items that cannot exist in this world,
    /// such as those of a type the client does not know, are kept aside and
    /// saved again as they were. Returns how many.
    pub fn equip(&mut self, id: CreatureId, items: Vec<StoredItem>) -> usize {
        self.furnish(id);
        let withheld = self.materialize(items, |world, item| match item.place {
            ItemPlace::Body(slot) => Some(Place::Body(id, slot)),
            ItemPlace::Kept(number) => world.keeps(id, number).map(Place::Inside),
            ItemPlace::Inside(_) | ItemPlace::Tile(_) => None,
        });
        self.furnish_store_inbox(id);
        self.tidy_rewards(id);
        self.collect_lamps(id);
        self.teach_hirelings(id);
        let count = withheld.len();
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.withheld = withheld;
        }
        self.after_wearing(id);
        self.mind_depot(id);
        count
    }

    /// Turns what was saved into items of the world. `find` tells where each
    /// outermost one goes. Gives back those that cannot exist here, with
    /// everything inside them.
    pub(crate) fn materialize(
        &mut self,
        items: Vec<StoredItem>,
        find: impl Fn(&Self, &StoredItem) -> Option<Place>,
    ) -> Vec<StoredItem> {
        let mut inside: HashMap<u64, Vec<StoredItem>> = HashMap::new();
        let mut placed = VecDeque::new();
        for item in items {
            match item.place {
                ItemPlace::Inside(container) => inside.entry(container).or_default().push(item),
                _ => placed.push_back((find(self, &item), item)),
            }
        }
        let mut withheld = Vec::new();
        while let Some((place, stored)) = placed.pop_front() {
            let contents = inside.remove(&stored.id).unwrap_or_default();
            let room = match place {
                Some(Place::Body(id, slot)) => {
                    self.body_mut(id, slot).is_some_and(|worn| worn.is_none())
                }
                Some(_) => true,
                None => false,
            };
            let kind = self.types.get(stored.type_id).copied();
            let Some((kind, place)) = kind.zip(place).filter(|_| room) else {
                placed.extend(contents.into_iter().map(|item| (None, item)));
                withheld.push(stored);
                continue;
            };
            // One that was worn may come back anywhere else, and the other way.
            let type_id = match place {
                Place::Body(..) => self.types.worn_form(stored.type_id),
                _ => self.types.kept_form(stored.type_id),
            };
            let holds = kind.is_container() || !contents.is_empty();
            let container =
                holds.then(|| self.items.new_container(stored.type_id, &self.types, place));
            let saved_place = stored.place;
            let item = Item {
                id: stored.id,
                type_id,
                count: stored.count,
                attributes: stored.attributes,
                contents: container,
            };
            let mut within = container.map(Place::Inside);
            match place {
                Place::Body(id, slot) => {
                    if let Some(worn) = self.body_mut(id, slot) {
                        *worn = Some(item);
                    }
                }
                Place::Inside(container) => {
                    if let Some(container) = self.items.containers.get_mut(container) {
                        container.items.push(item);
                    }
                    self.begin_fading(place, stored.id, type_id);
                }
                Place::Ground(position) => {
                    if let Err(item) = self.restore_on_tile(position, item) {
                        if let Some(container) = container {
                            self.items.containers.remove(container);
                        }
                        within = None;
                        withheld.push(StoredItem {
                            id: item.id,
                            place: saved_place,
                            type_id: item.type_id,
                            count: item.count,
                            attributes: item.attributes,
                        });
                    }
                }
                Place::Locker(_) | Place::Nowhere => {}
            }
            placed.extend(contents.into_iter().map(|item| (within, item)));
        }
        // Whatever no other item led to.
        withheld.extend(inside.into_values().flatten());
        withheld
    }

    /// Everyone has an inbox of the store, with as many pages as needed.
    fn furnish_store_inbox(&mut self, id: CreatureId) {
        const STORE_INBOX: u16 = 23396;
        let slot = slot::STORE_INBOX;
        let place = Place::Body(id, slot);
        if self.types.get(STORE_INBOX).is_none() {
            return;
        }
        let worn = self.body(id).and_then(|body| body.get(usize::from(slot)));
        let inside = match worn {
            Some(Some(worn)) => worn.contents,
            _ => {
                let inside = self.items.new_container(STORE_INBOX, &self.types, place);
                let item = Item {
                    id: self.items.new_id(),
                    type_id: STORE_INBOX,
                    count: 1,
                    attributes: None,
                    contents: Some(inside),
                };
                if let Some(worn) = self.body_mut(id, slot) {
                    *worn = Some(item);
                }
                Some(inside)
            }
        };
        if let Some(container) = inside.and_then(|id| self.items.containers.get_mut(id)) {
            container.hold = Hold::Inbox;
        }
    }

    pub(crate) fn tell_load_changed(&mut self, id: CreatureId) {
        let event = GameEvent::LoadChanged { id };
        if !self.events.contains(&event) {
            self.emit(event);
        }
    }

    /// Whether a player exchanged items with the ground since the last call to
    /// [`take_traders`](Self::take_traders).
    #[must_use]
    pub fn has_traded(&self, id: CreatureId) -> bool {
        self.traders.contains(&id)
    }

    /// Players who exchanged items with the ground, and so maybe with each
    /// other, since the last call. Saving one of them without the others could
    /// leave an item with both or with none.
    pub fn take_traders(&mut self) -> Vec<CreatureId> {
        self.traders.drain().collect()
    }
}
