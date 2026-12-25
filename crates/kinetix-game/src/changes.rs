// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts do to the world. Each function does one whole thing and
//! checks its own values, so that no script can leave an item half given.

use kinetix_core::{Attribute, Attributes, Position};
use kinetix_data::items::Extra;

use crate::{
    Creature, CreatureId, GameEvent, Refusal, World,
    item::{ContainerId, Entry, FULL_STACK, Item, ItemRef, Place},
    moving::{Destination, MOST_ITEMS},
};

/// Refers to an item for a while. It finds nothing once the item is gone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemHandle {
    pub(crate) number: u64,
    /// Where it was when the handle was made.
    pub(crate) place: Place,
}

impl ItemHandle {
    /// The number that tells the item from every other.
    #[must_use]
    pub fn number(self) -> u64 {
        self.number
    }
}

/// Most units one call may give or take.
const MOST_UNITS: u32 = 100_000;

impl World {
    /// Where an item is now.
    pub(crate) fn whereabouts(&self, handle: ItemHandle) -> Option<Place> {
        let moved = self.moved.get(&handle.number).copied();
        [moved, Some(handle.place)]
            .into_iter()
            .flatten()
            .find(|&place| self.item(place, handle.number).is_some())
    }

    #[must_use]
    pub fn item_of(&self, handle: ItemHandle) -> Option<&Item> {
        self.item(self.whereabouts(handle)?, handle.number)
    }

    /// The tile an item is on, the player who carries it or the container it
    /// is directly in.
    #[must_use]
    pub fn place_of(&self, handle: ItemHandle) -> Option<Place> {
        self.whereabouts(handle)
    }

    /// The tile of an item or of whoever carries it.
    #[must_use]
    pub fn position_of(&self, handle: ItemHandle) -> Option<Position> {
        match self.items.root(self.whereabouts(handle)?) {
            Place::Ground(position) => Some(position),
            Place::Body(id, _) | Place::Locker(id) => Some(self.creature(id)?.position()),
            Place::Inside(_) | Place::Nowhere => None,
        }
    }

    /// The player who carries an item, at any depth.
    #[must_use]
    pub fn carrier_of(&self, handle: ItemHandle) -> Option<CreatureId> {
        self.owner(self.whereabouts(handle)?)
    }

    /// Weight with everything inside, in hundredths of an ounce.
    #[must_use]
    pub fn weight_of(&self, handle: ItemHandle) -> Option<u64> {
        let item = self.item_of(handle)?;
        Some(self.items.weight(item, item.count, &self.types))
    }

    /// Makes an item that is nowhere yet. It disappears unless it is put
    /// somewhere before [`forget_loose_items`](Self::forget_loose_items).
    pub fn create_item(&mut self, type_id: u16, count: u16) -> Option<ItemHandle> {
        let type_id = self.types.kept_form(type_id);
        let kind = self.types.get(type_id)?;
        let count = match kind.extra {
            Extra::Count => count.clamp(1, FULL_STACK),
            Extra::Fluid => count,
            _ => count.max(1),
        };
        let holds = kind.is_container();
        let number = self.items.new_id();
        let place = Place::Nowhere;
        let contents = holds.then(|| self.items.new_container(type_id, &self.types, place));
        let item = Item {
            id: number,
            type_id,
            count,
            attributes: None,
            contents,
        };
        self.nowhere.insert(number, item);
        Some(ItemHandle { number, place })
    }

    /// Makes one more of an item, with what is written on it, that is nowhere
    /// yet. Nothing that holds other items can be copied.
    pub fn copy_item(&mut self, item: ItemHandle) -> Option<ItemHandle> {
        let source = self.item_of(item)?;
        if source.contents.is_some() {
            return None;
        }
        let (type_id, count) = (source.type_id, source.count);
        let attributes = source.attributes.clone();
        let copy = self.create_item(type_id, count)?;
        self.edit(copy.place, copy.number, |item| item.attributes = attributes);
        Some(copy)
    }

    /// Ends what was created and never put anywhere, and stops following the
    /// items that moved. Call it when no script is running.
    pub fn forget_loose_items(&mut self) {
        for (_, item) in std::mem::take(&mut self.nowhere) {
            self.destroy(item);
        }
        self.moved.clear();
    }

    /// Puts an item where the player has room for it. What it becomes part of
    /// may be another item.
    ///
    /// # Errors
    /// Tells why there is no place; nothing changes.
    pub fn hand_over(&mut self, id: CreatureId, item: ItemHandle) -> Result<ItemHandle, Refusal> {
        let from = self.whereabouts(item).ok_or(Refusal::NotPossible)?;
        self.check_movable(from)?;
        self.check_places(id, from, item.number)?;
        let mut last = item;
        while let Some(rest) = self.item(from, item.number) {
            let count = rest.count;
            let destination = self.anywhere(id, from, item.number, count)?;
            last = match destination {
                Destination::Merge(place, number) => ItemHandle { number, place },
                Destination::Body(slot) => ItemHandle {
                    place: Place::Body(id, slot),
                    ..item
                },
                Destination::Front(container) => ItemHandle {
                    place: Place::Inside(container),
                    ..item
                },
                Destination::Ground(_)
                | Destination::Void
                | Destination::Post
                | Destination::Exchange(..) => {
                    return Err(Refusal::NotPossible);
                }
            };
            self.carry_out(id, from, item.number, count, destination);
            let left = self.item(from, item.number).map(|left| left.count);
            if left == Some(count) {
                // It went nowhere, and would not the next time either.
                return Err(Refusal::NotPossible);
            }
        }
        Ok(last)
    }

    fn check_places(&self, id: CreatureId, from: Place, number: u64) -> Result<(), Refusal> {
        let found = self.item(from, number).ok_or(Refusal::NotPossible)?;
        let stacks = self.types.get(found.type_id);
        let stacks = stacks.is_some_and(|kind| kind.stackable());
        // Charges take no places.
        let units = if stacks { found.count.into() } else { 1 };
        if self.piles_needed(id, found.type_id, units, found.attributes())
            > self.places_for(id, found.type_id)
        {
            return Err(Refusal::NoRoom);
        }
        Ok(())
    }

    /// Whether an item that is nowhere could be handed over to a player.
    pub(crate) fn can_receive(&self, id: CreatureId, number: u64) -> Result<(), Refusal> {
        let from = Place::Nowhere;
        self.check_places(id, from, number)?;
        let count = self.item(from, number).map_or(0, |item| item.count);
        self.anywhere(id, from, number, count).map(drop)
    }

    /// Whoever has a place is saved with the others who took part.
    pub(crate) fn note_trader(&mut self, place: Place) {
        self.note_change(self.keeper(place));
    }

    /// Puts an item on a tile, whatever is there.
    ///
    /// # Errors
    /// Fails where there is no ground.
    pub fn lay_down(&mut self, position: Position, item: ItemHandle) -> Result<(), Refusal> {
        let from = self.whereabouts(item).ok_or(Refusal::NotPossible)?;
        self.check_movable(from)?;
        let is_ground = self
            .item(from, item.number)
            .is_some_and(|item| self.layer(item.type_id) == kinetix_data::items::Layer::Ground);
        if !is_ground && !self.traits(position).has_ground() {
            return Err(Refusal::NotPossible);
        }
        self.change_hands(from, |world| {
            world.transfer(from, item.number, u16::MAX, Place::Ground(position));
        });
        Ok(())
    }

    /// Puts an item in a container, first of all.
    ///
    /// # Errors
    /// Tells why it does not fit; nothing changes.
    pub fn put_inside(&mut self, container: ContainerId, item: ItemHandle) -> Result<(), Refusal> {
        let from = self.whereabouts(item).ok_or(Refusal::NotPossible)?;
        self.check_movable(from)?;
        let to = Place::Inside(container);
        if from == to {
            return Ok(());
        }
        let found = self.item(from, item.number).ok_or(Refusal::NotPossible)?;
        self.check_inside(found, container, true)?;
        let owner = self.owner(to);
        let keeper = self.keeper(to);
        if let Some(owner) = owner
            && self.owner(from) != Some(owner)
            // What the store keeps weighs nothing.
            && !self.is_store_inbox(to)
            && self.weight_of(item) > Some(self.free_capacity(owner).into())
        {
            return Err(Refusal::TooHeavy);
        }
        self.change_hands(from, |world| {
            world.transfer(from, item.number, u16::MAX, to);
        });
        self.note_change(keeper);
        Ok(())
    }

    /// The items of the store never leave its inbox by themselves.
    fn check_movable(&self, from: Place) -> Result<(), Refusal> {
        if self.is_store_inbox(from) {
            Err(Refusal::CannotMove)
        } else {
            Ok(())
        }
    }

    pub(crate) fn change_hands(&mut self, from: Place, change: impl FnOnce(&mut Self)) {
        let owner = self.keeper(from);
        change(self);
        self.note_change(owner);
    }

    /// What a player has is another: tell the weight and save it along with
    /// whoever else took part.
    pub(crate) fn note_change(&mut self, owner: Option<CreatureId>) {
        if let Some(owner) = owner {
            self.traders.insert(owner);
            self.tell_load_changed(owner);
        }
    }

    /// Gives a player items of one type: all of them or none. Returns the
    /// last pile.
    ///
    /// # Errors
    /// Tells why they do not fit.
    pub fn give(
        &mut self,
        id: CreatureId,
        type_id: u16,
        count: u32,
    ) -> Result<ItemHandle, Refusal> {
        self.give_all(id, &[(type_id, count)])?
            .pop()
            .ok_or(Refusal::NotPossible)
    }

    /// Gives a player several items: all of them or none. Returns the last
    /// pile of each.
    ///
    /// # Errors
    /// Tells why they do not fit.
    pub fn give_all(
        &mut self,
        id: CreatureId,
        items: &[(u16, u32)],
    ) -> Result<Vec<ItemHandle>, Refusal> {
        // Before the first one is put: there is no way back after it.
        self.check_room(id, items, None)?;
        let mut given = Vec::with_capacity(items.len());
        for &(type_id, count) in items {
            let stackable = self.types.get(type_id).is_some_and(|kind| kind.stackable());
            let mut left = count;
            let mut last = None;
            while left > 0 {
                let units = if stackable {
                    u16::try_from(left).unwrap_or(FULL_STACK).min(FULL_STACK)
                } else {
                    self.types.charges(type_id).max(1)
                };
                let item = self
                    .create_item(type_id, units)
                    .ok_or(Refusal::NotPossible)?;
                last = Some(self.hand_over(id, item)?);
                left -= if stackable { u32::from(units) } else { 1 };
            }
            given.extend(last);
        }
        Ok(given)
    }

    /// Whether a player has places and strength for new items, which may
    /// weigh more than by themselves.
    pub(crate) fn check_room(
        &self,
        id: CreatureId,
        items: &[(u16, u32)],
        whole_weight: Option<u64>,
    ) -> Result<(), Refusal> {
        let mut weight = 0;
        let (mut piles, mut places) = (0, 0);
        for &(type_id, count) in items {
            let kind = self.types.get(type_id).ok_or(Refusal::NotPossible)?;
            if !kind.takeable {
                return Err(Refusal::CannotTake);
            }
            if count == 0 || count > MOST_UNITS {
                return Err(Refusal::NotPossible);
            }
            weight += u64::from(kind.weight) * u64::from(count);
            piles += self.piles_needed(id, type_id, count, None);
            places = places.max(self.places_for(id, type_id));
        }
        if whole_weight.unwrap_or(weight) > self.free_capacity(id).into() {
            return Err(Refusal::TooHeavy);
        }
        if piles > places {
            return Err(Refusal::NoRoom);
        }
        Ok(())
    }

    /// Places units of a type take besides the piles a player already has.
    fn piles_needed(
        &self,
        id: CreatureId,
        type_id: u16,
        count: u32,
        attributes: Option<&Attributes>,
    ) -> u32 {
        if !self.types.get(type_id).is_some_and(|kind| kind.stackable()) {
            return count;
        }
        let room: u32 = self
            .carried_of(id, type_id, None)
            .filter(|&(place, number, _)| {
                self.item(place, number)
                    .is_some_and(|pile| pile.attributes() == attributes)
            })
            .map(|(_, _, units)| u32::from(FULL_STACK.saturating_sub(units)))
            .sum();
        count.saturating_sub(room).div_ceil(FULL_STACK.into())
    }

    /// Free places for a type: inside containers, and one more if the player
    /// can wear it.
    fn places_for(&self, id: CreatureId, type_id: u16) -> u32 {
        let wearable = (1..=crate::slot::EXTRA).any(|slot| {
            self.worn(id, slot).is_none() && self.can_wear(id, type_id, slot, None).is_ok()
        });
        self.free_places(id).saturating_add(wearable.into())
    }

    /// Free places in the containers a player wears that take anything.
    #[must_use]
    pub fn free_places(&self, id: CreatureId) -> u32 {
        let worn = self.body(id).into_iter().flat_map(|body| {
            body.iter()
                .take(usize::from(crate::slot::STORE_INBOX))
                .flatten()
        });
        let free: usize = worn
            .filter_map(|item| item.contents)
            .map(|container| self.free_inside(container))
            .sum();
        u32::try_from(free).unwrap_or(u32::MAX)
    }

    /// Free places in a container and in those inside it.
    #[must_use]
    pub fn free_inside(&self, container: ContainerId) -> usize {
        let mut held = 0;
        let free: usize = self
            .items
            .tree(container)
            .into_iter()
            .filter_map(|container| self.container(container))
            .map(|container| {
                held += container.items.len();
                let kind = self.types.get(container.type_id);
                let open = kind.is_some_and(|kind| !kind.quiver && !kind.reserved());
                let capacity = usize::from(container.capacity) * usize::from(open);
                capacity.saturating_sub(container.items.len())
            })
            .sum();
        free.min(MOST_ITEMS.saturating_sub(held))
    }

    /// How many units of a type a player has. Without `count`, of any amount;
    /// with it, only of fluids or charges of that amount.
    #[must_use]
    pub fn count_carried(&self, id: CreatureId, type_id: u16, amount: Option<u16>) -> u32 {
        self.carried_of(id, type_id, amount)
            .map(|(_, _, units)| u32::from(units))
            .sum()
    }

    pub(crate) fn carried_of(
        &self,
        id: CreatureId,
        type_id: u16,
        amount: Option<u16>,
    ) -> impl Iterator<Item = (Place, u64, u16)> + '_ {
        let stackable = self.types.get(type_id).is_some_and(|kind| kind.stackable());
        let body = self.body(id).into_iter().flat_map(|body| {
            body.iter()
                .take(usize::from(crate::slot::STORE_INBOX))
                .flatten()
        });
        let worn = body
            .clone()
            .zip(self.worn_slots(id))
            .map(move |(item, slot)| (Place::Body(id, slot), item));
        let inside = body
            .filter_map(|item| item.contents)
            .flat_map(|container| self.items.tree(container))
            .filter_map(|id| Some((id, self.container(id)?)))
            .flat_map(|(id, container)| {
                container
                    .items
                    .iter()
                    .map(move |item| (Place::Inside(id), item))
            });
        worn.chain(inside)
            .filter(move |(_, item)| {
                item.type_id == type_id
                    // One with something inside is not just another one.
                    && item
                        .contents
                        .and_then(|inside| self.container(inside))
                        .is_none_or(|inside| inside.items.is_empty())
                    && (stackable || amount.is_none_or(|amount| item.count == amount))
            })
            .map(move |(place, item)| (place, item.id, if stackable { item.count } else { 1 }))
    }

    fn worn_slots(&self, id: CreatureId) -> impl Iterator<Item = u8> + '_ {
        let body = self.body(id).into_iter().flatten();
        (0..)
            .zip(body)
            .filter_map(|(slot, item)| item.is_some().then_some(slot))
    }

    /// Takes units of a type from a player: all of them or none.
    ///
    /// # Errors
    /// Fails if the player does not have that many.
    pub fn take_carried(
        &mut self,
        id: CreatureId,
        type_id: u16,
        count: u32,
        amount: Option<u16>,
    ) -> Result<(), Refusal> {
        if count == 0 || self.count_carried(id, type_id, amount) < count {
            return Err(Refusal::NotPossible);
        }
        let stackable = self.types.get(type_id).is_some_and(|kind| kind.stackable());
        let mut left = count;
        let found: Vec<_> = self.carried_of(id, type_id, amount).collect();
        for (place, number, units) in found {
            if left == 0 {
                break;
            }
            let taken = u16::try_from(left).unwrap_or(u16::MAX).min(units);
            let whole = if stackable { taken } else { u16::MAX };
            if let Some(item) = self.take(place, number, whole) {
                self.destroy(item);
            }
            left -= u32::from(taken);
        }
        self.note_change(Some(id));
        Ok(())
    }

    /// Ends an item, or some units of it.
    ///
    /// # Errors
    /// Fails if it does not have that many units.
    pub fn remove_item(&mut self, handle: ItemHandle, units: Option<u16>) -> Result<(), Refusal> {
        let place = self.whereabouts(handle).ok_or(Refusal::NotPossible)?;
        let item = self
            .item(place, handle.number)
            .ok_or(Refusal::NotPossible)?;
        let stackable = self
            .types
            .get(item.type_id)
            .is_some_and(|kind| kind.stackable());
        let units = match units {
            Some(units) if stackable && (units == 0 || units > item.count) => {
                return Err(Refusal::NotPossible);
            }
            Some(units) if stackable => units,
            _ => u16::MAX,
        };
        self.change_hands(place, |world| {
            if let Some(item) = world.take(place, handle.number, units) {
                world.destroy(item);
            }
        });
        Ok(())
    }

    /// Turns an item into one of another type, or of another amount, keeping
    /// everything else about it.
    ///
    /// # Errors
    /// Fails if the type does not exist.
    pub fn become_type(
        &mut self,
        handle: ItemHandle,
        type_id: u16,
        count: Option<u16>,
    ) -> Result<(), Refusal> {
        let place = self.whereabouts(handle).ok_or(Refusal::NotPossible)?;
        let kind = *self.types.get(type_id).ok_or(Refusal::NotPossible)?;
        let item = self
            .item(place, handle.number)
            .ok_or(Refusal::NotPossible)?;
        let before = item.type_id;
        let same_extra = self
            .types
            .get(before)
            .is_some_and(|before| before.extra == kind.extra);
        let count = match (count, kind.extra) {
            (Some(0), Extra::Count) => return Err(Refusal::NotPossible),
            (Some(count), Extra::Count) => count.min(FULL_STACK),
            (Some(count), _) => count,
            (None, _) if same_extra => item.count,
            (None, extra) => u16::from(extra != Extra::Fluid),
        };
        let contents = item.contents;
        // What stands still keeps the time that was left; the others start.
        let is_new = before != type_id;
        let left = is_new.then(|| self.fading.remove(&handle.number)).flatten();
        let left = left.map(|when| when.saturating_sub(self.now));
        let pauses = self.types.pauses(type_id);
        let resets = is_new && !pauses && !self.types.pauses(before);
        if contents.is_none() && kind.is_container() {
            let made = self.items.new_container(type_id, &self.types, place);
            self.edit(place, handle.number, |item| item.contents = Some(made));
        }
        if let Some(container) = contents.and_then(|id| self.items.containers.get_mut(id)) {
            container.type_id = type_id;
            container.capacity = kind.capacity;
        }
        let change = |item: &mut Item| {
            item.type_id = type_id;
            item.count = count;
            if resets {
                crate::wearing::set_left(&mut item.attributes, None);
            } else if let Some(left) = left {
                crate::wearing::set_left(&mut item.attributes, Some(left));
            }
        };
        match place {
            // Another layer means another place in the stack.
            Place::Ground(position) if self.layer(before) != kind.layer => {
                if let Some(mut item) = self.take_from_ground(position, handle.number) {
                    change(&mut item);
                    self.put(place, item);
                }
            }
            _ => {
                self.edit(place, handle.number, change);
                self.tell_item_changed(place, handle.number);
                if let Place::Ground(position) = place {
                    self.sum_up(position);
                }
                if let Some(contents) = contents {
                    self.review_windows(contents);
                }
            }
        }
        if is_new {
            match place {
                Place::Ground(_) | Place::Inside(_) => {
                    self.begin_fading(place, handle.number, type_id);
                }
                Place::Body(id, _) => self.after_wearing(id),
                _ => {}
            }
        }
        let owner = self.owner(place);
        self.note_change(owner);
        Ok(())
    }

    /// Sets, or removes, something an item keeps about itself.
    pub fn set_attribute(
        &mut self,
        handle: ItemHandle,
        name: &str,
        value: Option<Attribute>,
    ) -> bool {
        let Some(place) = self.whereabouts(handle) else {
            return false;
        };
        let name = name.to_owned();
        let shows = [Attributes::TIER, Attributes::DURATION].contains(&name.as_str());
        self.edit(place, handle.number, |item| {
            let mut attributes = item.attributes.take().unwrap_or_default();
            match value {
                Some(value) => attributes.set(name, value),
                None => drop(attributes.remove(&name)),
            }
            item.attributes = (!attributes.is_empty()).then_some(attributes);
        });
        if shows {
            self.tell_item_changed(place, handle.number);
        }
        true
    }

    pub(crate) fn edit(&mut self, place: Place, number: u64, change: impl FnOnce(&mut Item)) {
        self.note_house(place);
        let item =
            match place {
                Place::Ground(position) => {
                    let index = self.ground_index(position, number);
                    let pile = self.piles.get_mut(&position);
                    match index
                        .zip(pile)
                        .and_then(|(index, pile)| pile.entries.get_mut(index))
                    {
                        Some(Entry::Own(item)) => Some(item),
                        _ => None,
                    }
                }
                Place::Body(id, slot) => self.body_mut(id, slot).and_then(Option::as_mut),
                Place::Inside(id) => self.items.containers.get_mut(id).and_then(|container| {
                    container.items.iter_mut().find(|item| item.id == number)
                }),
                Place::Locker(_) => None,
                Place::Nowhere => self.nowhere.get_mut(&number),
            };
        if let Some(item) = item {
            change(item);
        }
    }

    pub(crate) fn tell_item_changed(&mut self, place: Place, number: u64) {
        match place {
            Place::Ground(position) => self.tell_ground_item_changed(position, number),
            Place::Body(id, slot) => self.emit(GameEvent::WornChanged { id, slot }),
            Place::Inside(id) => {
                let found = self.container(id).and_then(|container| {
                    let index = container.items.iter().position(|item| item.id == number)?;
                    let look = ItemRef::Own(container.items.get(index)?).look();
                    Some(crate::Change::Changed(index, look))
                });
                if let Some(change) = found {
                    self.tell_container(id, change);
                }
            }
            Place::Locker(_) | Place::Nowhere => {}
        }
    }

    /// Takes a creature to a tile at once, whoever is there. Who may not come
    /// in a house stays at its entry.
    ///
    /// # Errors
    /// Fails where there is no ground.
    pub fn teleport(&mut self, id: CreatureId, to: Position) -> Result<(), Refusal> {
        let to = match self.house_at(to) {
            Some(house) if !self.may_come_in(id, to) => house.plan.entry,
            _ => to,
        };
        if !self.traits(to).has_ground() {
            return Err(Refusal::NotPossible);
        }
        let from = self.creature(id).ok_or(Refusal::NotPossible)?.position();
        self.abandon_walk(id);
        if from != to {
            self.relocate(id, to);
        }
        Ok(())
    }

    /// What is worn in a slot.
    #[must_use]
    pub fn worn_handle(&self, id: CreatureId, slot: u8) -> Option<ItemHandle> {
        let number = self.body(id)?.get(usize::from(slot))?.as_ref()?.id;
        let place = Place::Body(id, slot);
        Some(ItemHandle { number, place })
    }

    /// The items inside a container, the first one on top.
    pub fn inside(&self, container: ContainerId) -> impl Iterator<Item = ItemHandle> + '_ {
        let place = Place::Inside(container);
        self.container(container)
            .into_iter()
            .flat_map(|container| &container.items)
            .map(move |item| ItemHandle {
                number: item.id,
                place,
            })
    }

    /// The item that has this inside.
    #[must_use]
    pub fn holder_of(&self, container: ContainerId) -> Option<ItemHandle> {
        let place = self.container(container)?.place;
        let has_it = |item: &Item| item.contents == Some(container);
        let number = match place {
            Place::Ground(position) => self.stack(position)?.find_map(|item| match item {
                ItemRef::Own(item) if has_it(item) => Some(item.id),
                _ => None,
            }),
            Place::Body(id, slot) => {
                let item = self.body(id)?.get(usize::from(slot))?.as_ref();
                item.filter(|item| has_it(item)).map(|item| item.id)
            }
            Place::Inside(parent) => {
                let mut items = self.container(parent)?.items.iter();
                items.find(|item| has_it(item)).map(|item| item.id)
            }
            Place::Locker(_) => None,
            Place::Nowhere => self
                .nowhere
                .values()
                .find(|item| has_it(item))
                .map(|item| item.id),
        }?;
        Some(ItemHandle { number, place })
    }

    /// Everyone playing.
    pub fn players(&self) -> impl Iterator<Item = (CreatureId, &Creature)> {
        self.creatures
            .iter()
            .filter(|(_, creature)| creature.player().is_some())
    }

    /// Tells something for others to translate, such as an effect.
    pub fn announce(&mut self, event: GameEvent) {
        self.emit(event);
    }
}
