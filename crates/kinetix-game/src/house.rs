// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Houses: whose they are, who may come in and what stays on their floor.

mod auction;
pub(crate) mod beds;
mod guests;

use std::collections::{BTreeMap, BTreeSet};

use kinetix_core::{
    Attribute, Attributes, HouseRecord, HouseState, ItemPlace, Position, Spot, StoredItem, Tenant,
};
use kinetix_data::{
    houses::HousePlan,
    items::{ItemType, Role},
    map::HouseGround,
};

pub use auction::{AcceptAnswer, BidAnswer, MOST_GUILDHALLS, MOST_HOUSES, Payment, TransferAnswer};
use guests::GuestList;

use crate::{
    Creature, CreatureId, GameEvent, HIRELING_LAMP, Item, ItemHandle, Refusal, World,
    hireling::{self, Servant},
    item::{Entry, ItemRef, Place},
    moving::Intent,
};

/// Keeps something that was packed until it is put up again.
const DECORATION_KIT: u16 = 23398;
/// Under this name a kit keeps the type of what it has inside.
pub(crate) const PACKED: &str = "custom.unWrapId";
pub(crate) const DESCRIPTION: &str = "description";
const AMOUNT: &str = "amount";
const OWNER: &str = "owner";

const PUFF: u16 = 3;
const TELEPORT: u16 = 11;

/// How much a player may do in a house.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum HouseAccess {
    #[default]
    None,
    Guest,
    Subowner,
    Owner,
}

/// A list of who may do something.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HouseList {
    Guests,
    Subowners,
    Door(u8),
}

#[derive(Debug, Default)]
pub struct House {
    pub plan: HousePlan,
    ground: HouseGround,
    record: HouseRecord,
    guests: GuestList,
    subowners: GuestList,
    doors: BTreeMap<u8, GuestList>,
    /// Items that cannot exist in this world, saved again as they were.
    withheld: Vec<StoredItem>,
    /// The hirelings at work there.
    pub(crate) servants: Vec<Servant>,
}

impl House {
    #[must_use]
    pub fn record(&self) -> &HouseRecord {
        &self.record
    }

    #[must_use]
    pub fn owner(&self) -> Option<&Tenant> {
        self.record.owner.as_ref()
    }

    #[must_use]
    pub fn tiles(&self) -> &[Position] {
        &self.ground.tiles
    }

    /// The number and the place of each door.
    #[must_use]
    pub fn doors(&self) -> &[(u8, Position)] {
        &self.ground.doors
    }

    #[must_use]
    pub fn door_at(&self, position: Position) -> Option<u8> {
        let mut doors = self.ground.doors.iter();
        let (door, _) = doors.find(|(_, place)| *place == position)?;
        Some(*door)
    }

    /// A list, as it was written.
    #[must_use]
    pub fn list(&self, list: HouseList) -> &str {
        match list {
            HouseList::Guests => &self.record.guests,
            HouseList::Subowners => &self.record.subowners,
            HouseList::Door(door) => {
                let mut doors = self.record.doors.iter();
                doors
                    .find(|(known, _)| *known == door)
                    .map_or("", |(_, text)| text)
            }
        }
    }
}

/// Every house of the world.
#[derive(Debug, Default)]
pub(crate) struct Houses {
    all: BTreeMap<u32, House>,
    /// Those to be saved.
    changed: BTreeSet<u32>,
    /// Until when accounts that did not pay a rent cannot get another house.
    debts: BTreeMap<u32, u64>,
    new_debts: BTreeSet<u32>,
    /// Where who is not in the world sleeps, by character.
    sleepers: BTreeMap<u32, Position>,
    /// What characters who are not in the world have to get.
    pub(crate) payments: Vec<Payment>,
}

impl World {
    /// Tells the world which houses there are.
    pub fn load_houses(&mut self, plans: Vec<HousePlan>) {
        for plan in plans {
            let ground = self.map.house(plan.id).cloned().unwrap_or_default();
            let record = HouseRecord {
                id: plan.id,
                ..HouseRecord::default()
            };
            let house = House {
                ground,
                record,
                plan,
                ..House::default()
            };
            self.houses.all.insert(house.plan.id, house);
        }
    }

    /// Gives the houses what was saved about them. Returns how many things
    /// have no place in this world any more: whole houses, or parts of the
    /// map that players had only changed.
    pub fn furnish_houses(&mut self, states: Vec<HouseState>, debts: Vec<(u32, u64)>) -> usize {
        self.houses.debts = debts.into_iter().collect();
        let mut lost = 0;
        for state in states {
            let id = state.record.id;
            let Some(house) = self.houses.all.get_mut(&id) else {
                lost += 1;
                continue;
            };
            house.guests = GuestList::read(&state.record.guests);
            house.subowners = GuestList::read(&state.record.subowners);
            let doors = state.record.doors.iter();
            house.doors = doors
                .map(|(door, text)| (*door, GuestList::read(text)))
                .collect();
            house.record = state.record;
            let (withheld, gone) = self.furnish_floor(id, state.items);
            lost += gone;
            if let Some(house) = self.houses.all.get_mut(&id) {
                house.withheld = withheld;
            }
        }
        // Nothing of this is news.
        self.houses.changed.clear();
        self.events.clear();
        lost
    }

    fn furnish_floor(&mut self, house: u32, items: Vec<StoredItem>) -> (Vec<StoredItem>, usize) {
        let mut gone = 0;
        let is_lamp = |item: &StoredItem| {
            item.type_id == HIRELING_LAMP && matches!(item.place, ItemPlace::Tile(_))
        };
        let (lamps, items) = items.into_iter().partition(is_lamp);
        let withheld = self.materialize(items, |world, item| {
            let ItemPlace::Tile(position) = item.place else {
                return None;
            };
            let known = world.map.tile(position)?.house_id() == Some(house);
            known.then_some(Place::Ground(position))
        });
        let mut kept = self.furnish_servants(house, lamps);
        for item in withheld {
            // A changed part of the map that is not there any more is over.
            let kind = self.types.get(item.type_id);
            let of_map = kind.is_some_and(|kind| !stays(kind))
                || item
                    .attributes
                    .as_ref()
                    .is_some_and(|it| it.get(Attributes::FIXTURE).is_some());
            if of_map && matches!(item.place, ItemPlace::Tile(_)) {
                gone += 1;
            } else {
                kept.push(item);
            }
        }
        let ground = self.map.house(house).map(|ground| ground.tiles.clone());
        let ground = ground.unwrap_or_default();
        for &tile in &ground {
            self.sum_up(tile);
        }
        self.settle_beds(&ground);
        (kept, gone)
    }

    /// Gives a house the lamps of who works there. A place that is not in it
    /// any more becomes another one.
    fn furnish_servants(&mut self, house: u32, lamps: Vec<StoredItem>) -> Vec<StoredItem> {
        let is_known = self.types.get(HIRELING_LAMP).is_some();
        let Some(house) = self.houses.all.get_mut(&house).filter(|_| is_known) else {
            return lamps;
        };
        let mut kept = Vec::new();
        for lamp in lamps {
            let tiles = &house.ground.tiles;
            let place = tiles.iter().find(|&&it| lamp.place == ItemPlace::Tile(it));
            let Some(&place) = place.or(tiles.first()) else {
                kept.push(lamp);
                continue;
            };
            let lamp = Item {
                id: lamp.id,
                type_id: lamp.type_id,
                count: lamp.count,
                attributes: lamp.attributes,
                contents: None,
            };
            house.servants.push(Servant {
                lamp,
                place,
                npc: None,
            });
        }
        kept
    }

    /// Puts something saved on the tile of a house. What is part of the map
    /// takes the place it had there. Gives it back if there is none.
    pub(crate) fn restore_on_tile(
        &mut self,
        position: Position,
        mut item: crate::Item,
    ) -> Result<(), crate::Item> {
        let Some(kind) = self.types.get(item.type_id).copied() else {
            return Err(item);
        };
        let of_map = item
            .attributes
            .as_ref()
            .and_then(|it| it.number(Attributes::FIXTURE));
        let is_fixture = of_map.is_some() || !stays(&kind);
        let replaced = is_fixture.then(|| {
            self.stack(position)?.position(|there| match there {
                ItemRef::Own(_) => false,
                ItemRef::Map(_) => {
                    let type_id = there.type_id();
                    let is_door = |type_id| {
                        let kind = self.types.get(type_id);
                        kind.is_some_and(|kind| kind.role == Role::Door)
                    };
                    match of_map {
                        Some(original) => i64::from(type_id) == original,
                        // Brought from the old database, which does not tell.
                        None => {
                            type_id == item.type_id || is_door(type_id) && is_door(item.type_id)
                        }
                    }
                }
            })
        });
        let (number, type_id) = (item.id, item.type_id);
        let layer = self.layer(type_id);
        let index = match replaced {
            Some(None) => return Err(item),
            Some(Some(index)) => index,
            None => self.stack(position).map_or(0, |stack| {
                stack
                    .take_while(|there| self.layer(there.type_id()) <= layer)
                    .count()
            }),
        };
        if is_fixture && of_map.is_none() {
            let there = self.stack(position).and_then(|mut stack| stack.nth(index));
            if let Some(original) = there.map(|there| there.type_id()) {
                let attributes = item.attributes.get_or_insert_default();
                attributes.set(Attributes::FIXTURE, Attribute::Number(original.into()));
            }
        }
        let pile = self.pile_mut(position);
        match pile.entries.get_mut(index).filter(|_| is_fixture) {
            Some(entry) => *entry = Entry::Own(item),
            None => pile.entries.insert(index, Entry::Own(item)),
        }
        if !is_fixture {
            self.begin_fading(Place::Ground(position), number, type_id);
        }
        Ok(())
    }

    #[must_use]
    pub fn house(&self, id: u32) -> Option<&House> {
        self.houses.all.get(&id)
    }

    pub fn houses(&self) -> impl Iterator<Item = &House> {
        self.houses.all.values()
    }

    /// The same, to be changed and saved.
    pub(crate) fn house_mut(&mut self, id: u32) -> Option<&mut House> {
        let house = self.houses.all.get_mut(&id)?;
        self.houses.changed.insert(id);
        Some(house)
    }

    /// The house a tile belongs to.
    #[must_use]
    pub fn house_at(&self, position: Position) -> Option<&House> {
        self.house(self.map.tile(position)?.house_id()?)
    }

    /// The house whatever is at a place is lying in, inside other things or
    /// not.
    fn house_of(&self, place: Place) -> Option<&House> {
        match self.items.root(place) {
            Place::Ground(position) => self.house_at(position),
            _ => None,
        }
    }

    /// Has every house with something that changes with time saved again, so
    /// that it goes on from where it was. Call it when the world closes.
    pub fn note_fading_in_houses(&mut self) {
        let fades = |item: &crate::Item| {
            let inside = item.contents().into_iter();
            let inside = inside.flat_map(|id| self.items.tree(id));
            let inside = inside.filter_map(|id| self.items.containers.get(id));
            let mut all = std::iter::once(item).chain(inside.flat_map(|it| &it.items));
            all.any(|item| self.fading_left(item.id).is_some())
        };
        let mut found = Vec::new();
        for (&id, house) in &self.houses.all {
            let piles = house.ground.tiles.iter();
            let piles = piles.filter_map(|tile| self.piles.get(tile));
            let mut entries = piles.flat_map(|pile| &pile.entries);
            if entries.any(|entry| matches!(entry, Entry::Own(item) if fades(item))) {
                found.push(id);
            }
        }
        self.houses.changed.extend(found);
    }

    /// Takes note that something in a house is not as it was saved.
    pub(crate) fn note_house(&mut self, place: Place) {
        if let Some(id) = self.house_of(place).map(|house| house.plan.id) {
            self.houses.changed.insert(id);
        }
    }

    #[must_use]
    pub fn house_access(&self, id: CreatureId, house: &House) -> HouseAccess {
        let Some(creature) = self.creature(id) else {
            return HouseAccess::None;
        };
        let Some(player) = creature.player() else {
            // Whoever serves a player goes where the player may go.
            return match creature.master {
                Some(master) if master != id => self.house_access(master, house),
                _ => HouseAccess::None,
            };
        };
        let is_owner = house
            .owner()
            .is_some_and(|owner| owner.character == player.character);
        if is_owner || player.rank >= crate::player::STAFF {
            HouseAccess::Owner
        } else if house.owner().is_none() {
            HouseAccess::None
        } else if self.is_on_list(id, &house.subowners) {
            HouseAccess::Subowner
        } else if self.is_on_list(id, &house.guests) {
            HouseAccess::Guest
        } else {
            HouseAccess::None
        }
    }

    fn is_on_list(&self, id: CreatureId, list: &GuestList) -> bool {
        let Some(creature) = self.creature(id) else {
            return false;
        };
        let guild = self.guild_of(id).map(|guild| &*guild.name);
        let rank = self.guild_rank(id).map(|rank| &*rank.name);
        list.has(&creature.name, guild, rank)
    }

    /// Whether a creature may be on a tile, as far as houses go.
    pub(crate) fn may_come_in(&self, id: CreatureId, position: Position) -> bool {
        self.house_at(position)
            .is_none_or(|house| self.house_access(id, house) > HouseAccess::None)
    }

    /// Whether a player may use what is on a tile, or inside something there.
    pub(crate) fn may_use_there(
        &self,
        id: CreatureId,
        place: Place,
        kind: &ItemType,
    ) -> Result<(), Refusal> {
        let Place::Ground(position) = self.items.root(place) else {
            return Ok(());
        };
        let Some(house) = self.house_at(position) else {
            return Ok(());
        };
        let access = self.house_access(id, house);
        if place == Place::Ground(position) && kind.role == Role::Door {
            let Some(door) = house.door_at(position) else {
                return Ok(());
            };
            let listed = house.doors.get(&door);
            // Subowners need to be listed as well (tibia.com, manual, houses).
            return if access >= HouseAccess::Owner
                || listed.is_some_and(|list| self.is_on_list(id, list))
            {
                Ok(())
            } else {
                Err(Refusal::CannotUse)
            };
        }
        // ASSUMED(15.40): guests may only climb and sleep, as in Canary.
        let for_guests = matches!(kind.role, Role::Ladder | Role::Bed);
        match access {
            HouseAccess::Subowner | HouseAccess::Owner => Ok(()),
            HouseAccess::Guest if for_guests => Ok(()),
            _ => Err(Refusal::CannotUse),
        }
    }

    /// Whether a player may take an item from where it is to another place.
    /// `bound` tells whether it was bought in the store.
    pub(crate) fn may_carry(
        &self,
        id: CreatureId,
        (from, to): (Place, Place),
        bound: bool,
    ) -> Result<(), Refusal> {
        let (left, reached) = (self.house_of(from), self.house_of(to));
        // ASSUMED(15.40): guests only leave things there, as in Canary.
        if left.is_some_and(|house| self.house_access(id, house) < HouseAccess::Subowner) {
            return Err(Refusal::CannotMove);
        }
        if reached.is_some_and(|house| self.house_access(id, house) == HouseAccess::None) {
            return Err(Refusal::NotInvited);
        }
        if !bound {
            return Ok(());
        }
        // What the store gave stays with who bought it: at home, in the depot
        // or in the inbox of the store.
        let owns = |house: &House| self.house_access(id, house) == HouseAccess::Owner;
        if left.is_some_and(|house| !owns(house)) {
            return Err(Refusal::CannotMove);
        }
        let own_box = self.locker_owner(to) == Some(id)
            || self.is_store_inbox(to) && self.owner(to) == Some(id);
        match reached {
            _ if own_box => Ok(()),
            Some(house) if owns(house) => Ok(()),
            _ if left.is_some() => Err(Refusal::StaysInHouse),
            _ => Err(Refusal::CannotMove),
        }
    }

    #[must_use]
    pub fn may_edit(&self, id: CreatureId, house: u32, list: HouseList) -> bool {
        let Some(house) = self.house(house) else {
            return false;
        };
        let known = match list {
            HouseList::Door(door) => house.ground.doors.iter().any(|(known, _)| *known == door),
            _ => true,
        };
        known
            && match self.house_access(id, house) {
                // Only with premium (tibia.com, manual, houses).
                HouseAccess::Owner | HouseAccess::Subowner if list == HouseList::Guests => {
                    self.is_premium(id)
                }
                HouseAccess::Owner => true,
                _ => false,
            }
    }

    /// Shows a player a list of a house, to be changed.
    ///
    /// # Errors
    /// Fails for those who may not change it.
    pub fn show_house_list(
        &mut self,
        id: CreatureId,
        house: u32,
        list: HouseList,
    ) -> Result<(), Refusal> {
        if !self.may_edit(id, house, list) {
            return Err(Refusal::NotPossible);
        }
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.edits = Some((house, list));
        }
        self.emit(GameEvent::HouseListShown { id, house, list });
        Ok(())
    }

    /// Changes the list a player was last shown.
    ///
    /// # Errors
    /// Fails if there is none, or if the player may not change it any more.
    pub fn write_shown_list(
        &mut self,
        id: CreatureId,
        house: u32,
        text: &str,
    ) -> Result<(), Refusal> {
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        let shown = player.and_then(|player| player.edits.take());
        let shown = shown.filter(|(shown, _)| *shown == house);
        let (_, list) = shown.ok_or(Refusal::NotPossible)?;
        if !self.may_edit(id, house, list) {
            return Err(Refusal::NotPossible);
        }
        self.write_house_list(house, list, text);
        Ok(())
    }

    /// Changes a list. Whoever is not invited any more has to leave.
    /// ASSUMED(15.40): at once; the manual does not tell when.
    pub fn write_house_list(&mut self, house: u32, list: HouseList, text: &str) {
        let Some(found) = self.houses.all.get_mut(&house) else {
            return;
        };
        let text = guests::clean(text);
        let read = GuestList::read(&text);
        match list {
            HouseList::Guests => (found.guests, found.record.guests) = (read, text),
            HouseList::Subowners => (found.subowners, found.record.subowners) = (read, text),
            HouseList::Door(door) => {
                if !found.ground.doors.iter().any(|(known, _)| *known == door) {
                    return;
                }
                found.record.doors.retain(|(known, _)| *known != door);
                if !text.is_empty() {
                    found.record.doors.push((door, text));
                }
                found.doors.insert(door, read);
            }
        }
        self.houses.changed.insert(house);
        if !matches!(list, HouseList::Door(_)) {
            self.clear_uninvited(house);
        }
    }

    fn clear_uninvited(&mut self, house: u32) {
        let Some(house) = self.houses.all.get(&house) else {
            return;
        };
        let inside = house.ground.tiles.iter().flat_map(|&tile| {
            let there = self.creatures_at(tile);
            there.filter(|&id| self.creature(id).is_some_and(|it| it.player().is_some()))
        });
        let uninvited: Vec<_> = inside
            .filter(|&id| self.house_access(id, house) == HouseAccess::None)
            .collect();
        let entry = house.plan.entry;
        for id in uninvited {
            self.show_out(id, entry);
        }
    }

    /// Takes a player who has just arrived out of a house it may not be in.
    pub fn leave_foreign_house(&mut self, id: CreatureId) {
        let Some(position) = self.creature(id).map(Creature::position) else {
            return;
        };
        if !self.may_come_in(id, position) {
            // Which takes it to the entry instead.
            let _ = self.teleport(id, position);
        }
    }

    fn show_out(&mut self, id: CreatureId, entry: Position) {
        let from = self.creature(id).map(Creature::position);
        if self.teleport(id, entry).is_ok() {
            for (position, effect) in [(from, PUFF), (Some(entry), TELEPORT)] {
                if let Some(position) = position {
                    self.emit(GameEvent::Effect {
                        position,
                        effect,
                        only: None,
                    });
                }
            }
        }
    }

    /// Puts someone out of the house they are in.
    ///
    /// # Errors
    /// Fails if `other` is not in a house, or may do more there than `id`.
    pub fn kick(&mut self, id: CreatureId, other: CreatureId) -> Result<(), Refusal> {
        let there = self.creature(other).map(Creature::position);
        let house = there.and_then(|there| self.house_at(there));
        let house = house.ok_or(Refusal::NotPossible)?;
        let (own, theirs) = (
            self.house_access(id, house),
            self.house_access(other, house),
        );
        let is_staff = self
            .creature(other)
            .and_then(Creature::player)
            .is_some_and(|player| player.rank >= crate::player::STAFF);
        if own < HouseAccess::Subowner && id != other || own < theirs || is_staff {
            return Err(Refusal::NotPossible);
        }
        let entry = house.plan.entry;
        self.show_out(other, entry);
        Ok(())
    }

    /// Gives a house to a character, or to nobody. What the last owner had
    /// there goes to the own inbox.
    pub fn set_house_owner(&mut self, house: u32, owner: Option<Tenant>) {
        let Some(found) = self.houses.all.get(&house) else {
            return;
        };
        let same = |one: &Option<Tenant>| one.as_ref().map(|it| it.character);
        if same(&found.record.owner) == same(&owner) {
            return;
        }
        if let Some(last) = found.record.owner.clone() {
            self.clear_house(house, last.character);
        }
        if let Some(offer) = found_offer(&self.houses, house) {
            self.refund(house, &offer);
        }
        let paid_until = match owner {
            Some(_) => self.unix_time() + auction::RENT_PERIOD,
            None => 0,
        };
        if let Some(found) = self.houses.all.get_mut(&house) {
            found.record = HouseRecord {
                id: house,
                owner,
                paid_until,
                ..HouseRecord::default()
            };
            found.guests = GuestList::default();
            found.subowners = GuestList::default();
            found.doors.clear();
        }
        self.houses.changed.insert(house);
        self.clear_uninvited(house);
        self.emit(GameEvent::HousesChanged);
    }

    /// Hands a house over from its owner to another with all there is in it,
    /// but for what was bought in the store. The lists of the doors stay, and
    /// so does who sleeps there (tibia.com, manual, houses; support, 152; the
    /// client).
    ///
    /// ASSUMED(15.40): the rent stays due on the same day, as players tell.
    /// The client speaks only of the guests: those who could invite them are
    /// forgotten too, for the new owner to be safe.
    fn pass_house_on(&mut self, house: u32, to: Tenant) {
        let last = self.house(house).and_then(House::owner);
        let Some(last) = last.map(|owner| owner.character) else {
            return;
        };
        self.return_bought(house, last);
        if let Some(found) = self.houses.all.get_mut(&house) {
            found.record = HouseRecord {
                id: house,
                owner: Some(to),
                paid_until: found.record.paid_until,
                doors: std::mem::take(&mut found.record.doors),
                ..HouseRecord::default()
            };
            found.guests = GuestList::default();
            found.subowners = GuestList::default();
        }
        self.houses.changed.insert(house);
        self.clear_uninvited(house);
        self.emit(GameEvent::HousesChanged);
    }

    /// Sends what was bought in the store, wherever it is in a house, back to
    /// who had it. What is in such things and was not bought stays.
    fn return_bought(&mut self, house: u32, last: u32) {
        for lamp in self.dismiss_all(house) {
            self.send_lamp_home(lamp, last);
        }
        let tiles = self.house(house).map(|it| it.ground.tiles.clone());
        let mut found = Vec::new();
        for tile in tiles.into_iter().flatten() {
            let place = Place::Ground(tile);
            let pile = self.piles.get(&tile).into_iter();
            let own = pile.flat_map(|pile| &pile.entries);
            found.extend(own.filter_map(|entry| match entry {
                Entry::Own(Item { id: number, .. }) => {
                    let number = *number;
                    Some((ItemHandle { number, place }, tile, false))
                }
                Entry::Map(_) => None,
            }));
        }
        let (mut bought, mut spilt) = (Vec::new(), Vec::new());
        // Whether what an item is in goes away.
        while let Some((handle, tile, loose)) = found.pop() {
            let Some(item) = self.item_of(handle) else {
                continue;
            };
            let attributes = item.attributes();
            let has = |name| attributes.is_some_and(|it| it.get(name).is_some());
            let goes = !has(Attributes::FIXTURE) && (has(Attributes::STORE_TIME) || has(OWNER));
            if let Some(inside) = item.contents {
                found.extend(self.inside(inside).map(|it| (it, tile, goes)));
            }
            if goes {
                let sleeper = attributes.and_then(|it| it.number(Attributes::SLEEPER));
                bought.push((handle, tile, sleeper));
            } else if loose {
                spilt.push((handle, tile));
            }
        }
        for (handle, tile) in spilt {
            if let Some(item) = self.take(handle.place, handle.number, u16::MAX) {
                self.put(Place::Ground(tile), item);
            }
        }
        // What is inside goes before what it is in.
        for (handle, tile, sleeper) in bought.into_iter().rev() {
            if let Some(sleeper) = sleeper.and_then(|it| u32::try_from(it).ok()) {
                self.put_out_of_bed(sleeper, tile);
            }
            let kind = self.item_of(handle).map(|item| item.type_id);
            let kind = kind.and_then(|type_id| self.types.get(type_id));
            if kind.is_some_and(|kind| kind.packs) {
                self.pack(handle);
            }
            self.send_home(handle, last);
        }
    }

    /// Takes everything players put in a house to the inbox of its owner.
    fn clear_house(&mut self, house: u32, owner: u32) {
        self.wake_house(house);
        for lamp in self.dismiss_all(house) {
            self.send_lamp_home(lamp, owner);
        }
        let tiles = self.house(house).map(|it| it.ground.tiles.clone());
        let mut found = Vec::new();
        for position in tiles.into_iter().flatten() {
            let pile = self.piles.get(&position).into_iter();
            let own = pile.flat_map(|pile| &pile.entries);
            let own = own.filter_map(|entry| match entry {
                Entry::Own(item) => Some(ItemHandle {
                    number: item.id,
                    place: Place::Ground(position),
                }),
                Entry::Map(_) => None,
            });
            found.extend(own);
        }
        let mut leaving = Vec::new();
        while let Some(handle) = found.pop() {
            let Some(item) = self.item_of(handle) else {
                continue;
            };
            let Some(&kind) = self.types.get(item.type_id) else {
                continue;
            };
            let is_fixture = item
                .attributes()
                .is_some_and(|it| it.get(Attributes::FIXTURE).is_some());
            let goes = !is_fixture && (kind.takeable || kind.packs);
            if (!goes || kind.packs)
                && let Some(inside) = item.contents
            {
                // What is in it goes by itself.
                found.extend(self.inside(inside));
            }
            if goes {
                leaving.push((handle, kind.packs));
            }
        }
        for (handle, packs) in leaving {
            if packs {
                self.pack(handle);
            }
            self.send_home(handle, owner);
        }
    }

    /// Gives a hireling back to its master, in the world or not.
    fn send_lamp_home(&mut self, lamp: Item, master: u32) {
        if let Some(id) = self.player_of(master)
            && let Some(inbox) = self.store_inbox(id)
        {
            self.put(inbox, lamp);
            return self.note_change(Some(id));
        }
        let items = self.stored([(ItemPlace::Kept(ItemPlace::INBOX), &lamp)]);
        self.destroy(lamp);
        self.houses.payments.push(Payment {
            character: master,
            gold: 0,
            items,
        });
    }

    /// Sends an item to the inbox of its owner, in the world or not.
    fn send_home(&mut self, handle: ItemHandle, tenant: u32) {
        let owner = self.item_of(handle).and_then(|item| {
            let owner = item.attributes()?.number(OWNER)?;
            u32::try_from(owner).ok().filter(|&owner| owner != 0)
        });
        let owner = owner.unwrap_or(tenant);
        if let Some(id) = self.player_of(owner)
            && self.put_in_inbox(id, handle).is_ok()
        {
            return;
        }
        let Some(place) = self.whereabouts(handle) else {
            return;
        };
        let Some(item) = self.take(place, handle.number, u16::MAX) else {
            return;
        };
        let stored = self.stored([(ItemPlace::Kept(ItemPlace::INBOX), &item)]);
        self.destroy(item);
        self.houses.payments.push(Payment {
            character: owner,
            gold: 0,
            items: stored,
        });
    }

    /// Packs furniture for a player, or puts up what was packed, walking to it
    /// first if needed.
    pub fn pack_item(&mut self, id: CreatureId, what: (Spot, u8, u16), now: u64) {
        let (spot, stack, type_id) = what;
        self.act(id, Intent::Pack(spot, stack, type_id), now, true);
    }

    pub(crate) fn try_pack(
        &mut self,
        id: CreatureId,
        (spot, stack, type_id): (Spot, u8, u16),
    ) -> Result<(), Refusal> {
        if !matches!(spot, Spot::Tile(_)) {
            return Err(Refusal::OnlyOnFloor);
        }
        let (place, number) = self.find(id, spot, stack, type_id, |kind| {
            let packable = kind.packs || type_id == DECORATION_KIT;
            packable.then_some(()).ok_or(Refusal::NotPossible)
        })?;
        self.toggle_pack(id, ItemHandle { number, place })
    }

    /// Packs furniture into a kit, or puts up what a kit has inside.
    ///
    /// # Errors
    /// Fails outside of the own house and for what cannot be packed.
    pub fn toggle_pack(&mut self, id: CreatureId, handle: ItemHandle) -> Result<(), Refusal> {
        let place = self.whereabouts(handle).ok_or(Refusal::NotPossible)?;
        let item = self.item_of(handle).ok_or(Refusal::NotPossible)?;
        let kind = *self.types.get(item.type_id).ok_or(Refusal::NotPossible)?;
        let Place::Ground(position) = place else {
            return Err(Refusal::OnlyOnFloor);
        };
        let house = self.house_at(position).ok_or(Refusal::OnlyInHouse)?;
        if self.house_access(id, house) < HouseAccess::Owner {
            return Err(Refusal::CannotBuildHere);
        }
        let (house, most_beds) = (house.plan.id, house.plan.beds);
        let attribute = |name| item.attributes().and_then(|it| it.number(name));
        let character = self
            .creature(id)
            .and_then(Creature::player)
            .map(|it| it.character);
        if attribute(OWNER).is_some_and(|owner| Some(owner) != character.map(i64::from)) {
            return Err(Refusal::NotYours);
        }
        if attribute(Attributes::UNIQUE_ID).is_some() || attribute(Attributes::FIXTURE).is_some() {
            return Err(Refusal::NotPossible);
        }
        let is_full = item
            .contents
            .and_then(|inside| self.container(inside))
            .is_some_and(|inside| !inside.items.is_empty());
        if item.type_id != DECORATION_KIT {
            if !kind.packs || is_full {
                return Err(Refusal::NotPossible);
            }
            let sleeper = attribute(Attributes::SLEEPER);
            if let Some(sleeper) = sleeper.and_then(|sleeper| u32::try_from(sleeper).ok()) {
                self.put_out_of_bed(sleeper, position);
            }
            self.pack(handle);
        } else {
            let inside = attribute(PACKED).and_then(|inside| u16::try_from(inside).ok());
            let inside = inside.ok_or(Refusal::NotPossible)?;
            let kind = self.types.get(inside).ok_or(Refusal::NotPossible)?;
            // Anything else could be written there by mistake.
            if !kind.packs && kind.role != Role::Bed && kind.role != Role::Carpet {
                return Err(Refusal::NotPossible);
            }
            if kind.role == Role::Bed && self.bed_halves(house) >= usize::from(most_beds) * 2 {
                return Err(Refusal::TooManyBeds);
            }
            if kind.blocks && !self.is_free(position) {
                return Err(Refusal::NoRoom);
            }
            let amount = attribute(AMOUNT).and_then(|amount| u16::try_from(amount).ok());
            self.become_type(handle, inside, amount.filter(|&amount| amount > 0))?;
            for name in [PACKED, DESCRIPTION, AMOUNT] {
                self.set_attribute(handle, name, None);
            }
        }
        self.emit(GameEvent::Effect {
            position,
            effect: PUFF,
            only: None,
        });
        Ok(())
    }

    pub(crate) fn pack(&mut self, handle: ItemHandle) {
        let Some(item) = self.item_of(handle) else {
            return;
        };
        let (type_id, count) = (item.type_id, item.count);
        let text = format!(
            "You bought this item in the Store.\nUnwrap it in your own house to create a <{}>.",
            self.types.name(type_id)
        );
        if self.become_type(handle, DECORATION_KIT, Some(1)).is_err() {
            return;
        }
        let values = [
            (PACKED, Attribute::Number(type_id.into())),
            (AMOUNT, Attribute::Number(count.into())),
            (DESCRIPTION, Attribute::Text(text.into())),
        ];
        for (name, value) in values {
            self.set_attribute(handle, name, Some(value));
        }
        if let Some(place) = self.whereabouts(handle) {
            self.tell_item_changed(place, handle.number);
        }
    }

    /// Beds in a house. Each one takes two tiles.
    #[must_use]
    pub fn beds_in(&self, house: u32) -> usize {
        self.bed_halves(house).div_ceil(2)
    }

    fn bed_halves(&self, house: u32) -> usize {
        let tiles = self.house(house).into_iter();
        let tiles = tiles.flat_map(|house| &house.ground.tiles);
        let items = tiles.filter_map(|&tile| self.stack(tile)).flatten();
        let beds = items.filter(|item| {
            let kind = self.types.get(item.type_id());
            kind.is_some_and(|kind| kind.role == Role::Bed)
        });
        beds.count()
    }

    #[must_use]
    pub fn has_house_changes(&self) -> bool {
        !self.houses.changed.is_empty()
            || !self.houses.payments.is_empty()
            || !self.houses.new_debts.is_empty()
    }

    /// Houses that changed since the last call. They must be saved along
    /// with the [traders](Self::take_traders), who may have taken something
    /// from there.
    pub fn take_house_changes(&mut self) -> Vec<HouseState> {
        let changed = std::mem::take(&mut self.houses.changed);
        let world = &*self;
        let changed = changed.into_iter();
        let changed = changed.filter_map(|id| world.houses.all.get(&id));
        let states = changed.map(|house| {
            let tiles = house.ground.tiles.iter();
            let items = tiles.flat_map(|&tile| {
                let pile = world.piles.get(&tile).into_iter();
                let own = pile.flat_map(|pile| &pile.entries);
                own.filter_map(move |entry| match entry {
                    Entry::Own(item) if world.is_kept_in_house(item) => {
                        Some((ItemPlace::Tile(tile), item))
                    }
                    _ => None,
                })
            });
            let servants = house.servants.iter().map(hireling::saved);
            let mut items = world.stored(items.chain(servants));
            items.extend(house.withheld.iter().cloned());
            HouseState {
                record: house.record.clone(),
                items,
            }
        });
        states.collect()
    }

    fn is_kept_in_house(&self, item: &crate::Item) -> bool {
        let attributes = item.attributes();
        attributes.is_some_and(|it| it.get(Attributes::FIXTURE).is_some())
            || self.types.get(item.type_id).is_none_or(stays)
    }
}

fn found_offer(houses: &Houses, house: u32) -> Option<kinetix_core::HouseOffer> {
    houses.all.get(&house)?.record.offer.clone()
}

/// Whether something on the floor of a house was put there by a player, and
/// not by the map or for a moment, as a magic field.
fn stays(kind: &ItemType) -> bool {
    !kind.fixed || kind.packs || matches!(kind.role, Role::Bed | Role::Carpet)
}

fn by_client_id(houses: &Houses, client_id: u32) -> Option<u32> {
    let mut all = houses.all.values();
    let found = all.find(|house| client_id != 0 && house.plan.client_id == client_id)?;
    Some(found.plan.id)
}
