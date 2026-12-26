// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Moving items between the ground, the body and containers.

use kinetix_core::{GROUND_FLOOR, Position, Spot};
use kinetix_data::items::{ItemType, Layer, Weapon};

use crate::{
    Change, Creature, CreatureId, GameEvent, ItemHandle, Refusal, Trigger, UseOrder, World,
    barter::FASTENED,
    depot::Hold,
    inventory::slot,
    item::{ContainerId, FULL_STACK, Item, ItemRef, Place},
};

/// What a player asks to move, as the client describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveOrder {
    pub from: Spot,
    /// Place in the stack of the tile, when it comes from one.
    pub stack: u8,
    pub type_id: u16,
    pub to: Spot,
    pub count: u8,
}

/// Something to do as soon as the player is close enough.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Intent {
    Move(MoveOrder),
    Use(UseOrder),
    /// Packs furniture or puts it up: where, place in the stack and type.
    Pack(Spot, u8, u16),
    /// The same, for what is offered to another player.
    Offer(Spot, u8, u16, CreatureId),
    /// The same, for furniture to turn.
    Rotate(Spot, u8, u16),
    /// The same, for a corpse to empty, perhaps with all those around.
    Loot(Spot, u8, u16, bool),
    /// Looks into a tile.
    Browse(Position),
    /// Opens the window of a podium.
    OpenPodium(Spot, u8, u16),
    /// Puts something on it.
    SetPodium(Position, u8, u16, crate::Display),
}

impl Intent {
    fn spot(self) -> Spot {
        match self {
            Self::Move(order) => order.from,
            Self::Use(order) => order.spot,
            Self::Pack(spot, ..)
            | Self::Offer(spot, ..)
            | Self::Rotate(spot, ..)
            | Self::OpenPodium(spot, ..)
            | Self::Loot(spot, ..) => spot,
            Self::Browse(position) | Self::SetPodium(position, ..) => Spot::Tile(position),
        }
    }
}

/// Where a moved item ends up.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Destination {
    Ground(Position),
    /// Destroyed by what it falls on.
    Void,
    /// Sent to whom its label tells.
    Post,
    Body(u8),
    /// Added to the pile with this number.
    Merge(Place, u64),
    Front(ContainerId),
    /// Trades places with what is worn in a slot.
    Exchange(u8, u64),
}

/// Most items on a tile. A pile that stacks counts as one.
/// ASSUMED(15.40): players write of the same number, CipSoft of none.
const CROWDED_TILE: usize = 1000;
/// Most items, and most containers, inside an item at any depth.
pub(crate) const MOST_ITEMS: usize = 5000;
const MOST_CONTAINERS: usize = 500;
/// Players keep both limits also over everything they wear.
const WINDOW_UP: u8 = 254;

impl World {
    /// Moves an item for a player, walking to it first if needed.
    pub fn move_item(&mut self, id: CreatureId, order: MoveOrder, now: u64) {
        self.act(id, Intent::Move(order), now, true);
    }

    /// Does what a player asked, or tells why not.
    pub(crate) fn act(&mut self, id: CreatureId, intent: Intent, now: u64, may_walk: bool) {
        let result = self.reach(id, intent.spot()).and_then(|()| match intent {
            Intent::Move(order) => self.try_move(id, order),
            Intent::Use(order) => self.try_use(id, order, now, may_walk),
            Intent::Pack(spot, stack, type_id) => self.try_pack(id, (spot, stack, type_id)),
            Intent::Offer(spot, stack, type_id, other) => {
                self.try_offer(id, (spot, stack, type_id), other)
            }
            Intent::Browse(position) => self.try_browse(id, position),
            Intent::OpenPodium(spot, stack, type_id) => {
                self.try_open_podium(id, (spot, stack, type_id))
            }
            Intent::SetPodium(position, stack, type_id, display) => {
                self.try_set_podium(id, (Spot::Tile(position), stack, type_id), display)
            }
            Intent::Rotate(spot, stack, type_id) => self.try_rotate(id, (spot, stack, type_id)),
            Intent::Loot(spot, stack, type_id, around) => {
                self.try_quick_loot(id, around, (spot, stack, type_id))
            }
        });
        // By the news of CipSoft that brought the dummies (tibia.com, 4577),
        // moving, taking and using things ends training; windows do not.
        let is_window = matches!(
            intent,
            Intent::Offer(..) | Intent::Browse(_) | Intent::OpenPodium(..)
        );
        if result.is_ok() && !is_window {
            self.set_training(id, false);
        }
        let result = match (result, intent.spot()) {
            (Err(Refusal::TooFarAway), Spot::Tile(target)) if may_walk => {
                self.approach(id, target, intent, now)
            }
            (result, _) => result,
        };
        if let Err(reason) = result {
            self.emit(GameEvent::Refused { id, reason });
        }
    }

    pub(crate) fn reach(&self, id: CreatureId, spot: Spot) -> Result<(), Refusal> {
        let here = self.creature(id).ok_or(Refusal::NotPossible)?.position();
        match spot {
            Spot::Tile(target) if target.z < here.z => Err(Refusal::GoUpstairs),
            Spot::Tile(target) if target.z > here.z => Err(Refusal::GoDownstairs),
            Spot::Tile(target) if !is_beside(here, target) => Err(Refusal::TooFarAway),
            _ => Ok(()),
        }
    }

    /// Finds what a player points to, making it independent of the base map.
    /// `accept` looks at the type before that.
    pub(crate) fn find(
        &mut self,
        id: CreatureId,
        spot: Spot,
        stack: u8,
        type_id: u16,
        accept: impl FnOnce(&ItemType) -> Result<(), Refusal>,
    ) -> Result<(Place, u64), Refusal> {
        accept(self.types.get(type_id).ok_or(Refusal::NotPossible)?)?;
        match spot {
            Spot::Tile(position) => {
                let index = self
                    .pointed_index(position, usize::from(stack), type_id)
                    .ok_or(Refusal::NotPossible)?;
                let number = self
                    .own_ground_item(position, index)
                    .ok_or(Refusal::NotPossible)?;
                Ok((Place::Ground(position), number))
            }
            _ => self
                .carried_at(id, spot, type_id)
                .ok_or(Refusal::NotPossible),
        }
    }

    /// What a player points to on the body or in a window.
    pub(crate) fn carried_at(
        &self,
        id: CreatureId,
        spot: Spot,
        type_id: u16,
    ) -> Option<(Place, u64)> {
        // A key or the action bar says only what, and it is taken from anywhere.
        if spot == Spot::Body(0) {
            let mut there = self.carried_of(id, type_id, None);
            return there.next().map(|(place, number, _)| (place, number));
        }
        let (place, item) = self.at_spot(id, spot)?;
        (item.type_id == type_id).then_some((place, item.id))
    }

    /// Whatever is at a place that is not on the map.
    pub(crate) fn at_spot(&self, id: CreatureId, spot: Spot) -> Option<(Place, &crate::Item)> {
        Some(match spot {
            Spot::Tile(_) => return None,
            Spot::Body(slot) => {
                let worn = self.body(id)?.get(usize::from(slot))?.as_ref()?;
                (Place::Body(id, slot), worn)
            }
            Spot::Found { in_inbox, index } => self.found_item(id, in_inbox, index)?,
            Spot::Window { window, index } if self.field(id, window).is_some() => {
                self.browsed_item(id, window, index.into())?
            }
            Spot::Window { window, index } => {
                let shown = self.window(id, window)?;
                let index = usize::from(self.first_shown(id, window)) + usize::from(index);
                let item = self.container(shown)?.items.get(index)?;
                (Place::Inside(shown), item)
            }
        })
    }

    /// Place among the items of a tile, from the one that counts creatures.
    /// The tile may have changed on the way here, so the type decides.
    pub(crate) fn pointed_index(
        &self,
        position: Position,
        stack: usize,
        type_id: u16,
    ) -> Option<usize> {
        let below = self.items_below(position);
        let creatures = self.creatures_at(position).count();
        let index = if stack < below {
            Some(stack)
        } else {
            stack.checked_sub(creatures).filter(|&index| index >= below)
        };
        let is_it = |index: &usize| {
            self.stack(position)
                .and_then(|mut stack| stack.nth(*index))
                .is_some_and(|item| item.type_id() == type_id)
        };
        index.filter(is_it).or_else(|| {
            self.stack(position)?
                .position(|item| item.type_id() == type_id)
        })
    }

    pub(crate) fn item(&self, place: Place, number: u64) -> Option<&Item> {
        match place {
            Place::Ground(position) => {
                let index = self.ground_index(position, number)?;
                match self.stack(position)?.nth(index)? {
                    ItemRef::Own(item) => Some(item),
                    ItemRef::Map(_) => None,
                }
            }
            Place::Body(id, slot) => self
                .body(id)?
                .get(usize::from(slot))?
                .as_ref()
                .filter(|item| item.id == number),
            Place::Inside(container) => self
                .items
                .containers
                .get(container)?
                .items
                .iter()
                .find(|item| item.id == number),
            Place::Locker(_) => None,
            Place::Nowhere => self.nowhere.get(&number),
        }
    }

    fn try_move(&mut self, id: CreatureId, order: MoveOrder) -> Result<(), Refusal> {
        let (place, number) = self.find(id, order.from, order.stack, order.type_id, |kind| {
            if kind.fixed || kind.layer == Layer::Ground {
                Err(Refusal::CannotMove)
            } else {
                Ok(())
            }
        })?;
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        // Scripts count on what has a number of its own being where it is.
        let is_fixed = |place| match place {
            Place::Inside(container) => self
                .container(container)
                .is_some_and(|it| it.hold == Hold::Fixed),
            _ => false,
        };
        if is_fixed(place) || self.is_fastened(item) || self.is_claimed(number) {
            return Err(Refusal::CannotMove);
        }
        let kind = self.types.get(item.type_id).ok_or(Refusal::NotPossible)?;
        let count = if kind.stackable() {
            let count = u16::from(order.count);
            if count == 0 || count > item.count {
                return Err(Refusal::NotPossible);
            }
            count
        } else {
            item.count
        };
        let bound = self.is_bound(item);
        let Some(destination) = self.destination(id, place, number, count, order.to)? else {
            return Ok(());
        };
        let to = match destination {
            Destination::Ground(position) => Place::Ground(position),
            Destination::Body(slot) | Destination::Exchange(slot, _) => Place::Body(id, slot),
            Destination::Merge(place, _) => place,
            Destination::Front(container) => Place::Inside(container),
            // Who receives it does not get what is bound.
            Destination::Void | Destination::Post => Place::Nowhere,
        };
        self.may_carry(id, (place, to), bound)?;
        let corpses = (self.corpse_around(place), self.corpse_around(to));
        let mut cargo = match corpses {
            (None, None) => Vec::new(),
            _ => self.cargo(place, number, count),
        };
        let units = |world: &Self| world.item(place, number).map_or(0, |it| world.units_of(it));
        let before = units(self);
        self.carry_out(id, place, number, count, destination);
        if let Some((_, own)) = cargo.first_mut() {
            *own = (*own).min(before.saturating_sub(units(self)));
            self.note_carried(id, corpses, self.owner(to) == Some(id), &cargo);
        }
        Ok(())
    }

    /// Decides where an item goes, changing nothing that can be seen. `None`
    /// when it is already there.
    fn destination(
        &mut self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
        to: Spot,
    ) -> Result<Option<Destination>, Refusal> {
        match to {
            Spot::Tile(target) => self.ground_destination(id, place, number, target),
            Spot::Found { .. } => Err(Refusal::NotPossible),
            Spot::Window { window, index } if let Some(position) = self.field(id, window) => {
                let target = self.browsed_item(id, window, index.into());
                let inside = target.and_then(|(_, target)| target.contents);
                match inside.filter(|_| index != WINDOW_UP) {
                    Some(inside) => self.container_destination(id, place, number, count, inside),
                    None => self.ground_destination(id, place, number, position),
                }
            }
            Spot::Window { window, index } => {
                let shown = self.window(id, window).ok_or(Refusal::NotPossible)?;
                let container = self.container(shown).ok_or(Refusal::NotPossible)?;
                if index == WINDOW_UP {
                    let Place::Inside(parent) = container.place else {
                        return Err(Refusal::NotPossible);
                    };
                    return self.container_destination(id, place, number, count, parent);
                }
                let index = usize::from(self.first_shown(id, window)) + usize::from(index);
                let Some(target) = container.items.get(index) else {
                    return self.container_destination(id, place, number, count, shown);
                };
                if target.id == number {
                    return Ok(None);
                }
                if let Some(inside) = target.contents {
                    return self.container_destination(id, place, number, count, inside);
                }
                let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
                if target.count < FULL_STACK && target.merges_with(item, &self.types) {
                    let merge = Destination::Merge(Place::Inside(shown), target.id);
                    self.check_container(id, place, item, count, shown, false)?;
                    return Ok(Some(merge));
                }
                self.container_destination(id, place, number, count, shown)
            }
            Spot::Body(0) => self.anywhere(id, place, number, count).map(Some),
            Spot::Body(slot) => self.body_destination(id, place, number, count, slot),
        }
    }

    fn ground_destination(
        &mut self,
        id: CreatureId,
        place: Place,
        number: u64,
        target: Position,
    ) -> Result<Option<Destination>, Refusal> {
        const THROW_RANGE: u16 = 15;
        const PUSH_RANGE: u16 = 2;
        const FLOOR_COST: u16 = 4;
        let here = self.creature(id).ok_or(Refusal::NotPossible)?.position();
        let type_id = self
            .item(place, number)
            .ok_or(Refusal::NotPossible)?
            .type_id;
        let kind = *self.types.get(type_id).ok_or(Refusal::NotPossible)?;
        let range = if kind.takeable {
            THROW_RANGE
        } else {
            PUSH_RANGE
        };
        let floors = u16::from(here.z.abs_diff(target.z)) * FLOOR_COST;
        let far = here.x.abs_diff(target.x).max(here.y.abs_diff(target.y));
        if far.saturating_add(floors) > range {
            return Err(Refusal::OutOfReach);
        }
        if !self.can_throw(here, target) {
            return Err(Refusal::CannotThrow);
        }
        // Holes and stairs carry items as they carry whoever steps on them.
        let (_, landing) = self.carried_from(target);
        if place == Place::Ground(landing) {
            return Ok(None);
        }
        if self.takes_mail(landing) && self.receiver_of(place, number).is_some() {
            return Ok(Some(Destination::Post));
        }
        self.check_ground(landing, &kind)?;
        let swallowed = self.stack(landing).is_some_and(|mut stack| {
            stack.any(|item| {
                self.types
                    .get(item.type_id())
                    .is_some_and(|item| item.swallows())
            })
        });
        if swallowed {
            return Ok(Some(Destination::Void));
        }
        // Only the pile on top grows.
        let top = self.items_below(landing);
        let same = self
            .stack(landing)
            .and_then(|mut stack| stack.nth(top))
            .is_some_and(|item| item.type_id() == type_id);
        if same
            && kind.stackable()
            && let Some(pile) = self.own_ground_item(landing, top)
        {
            let pile_place = Place::Ground(landing);
            if let (Some(pile), Some(item)) =
                (self.item(pile_place, pile), self.item(place, number))
                && pile.count < FULL_STACK
                && pile.merges_with(item, &self.types)
            {
                return Ok(Some(Destination::Merge(pile_place, pile.id)));
            }
        }
        Ok(Some(Destination::Ground(landing)))
    }

    fn check_ground(&self, position: Position, kind: &ItemType) -> Result<(), Refusal> {
        if !self.traits(position).has_ground() {
            return Err(Refusal::NotPossible);
        }
        // ASSUMED(15.40): nothing covers an echo.
        if self.has_echo(position) || (kind.blocks && !self.is_free(position)) {
            return Err(Refusal::NoRoom);
        }
        let mut count = 0;
        for item in self.stack(position).into_iter().flatten() {
            count += 1;
            let Some(there) = self.types.get(item.type_id()) else {
                continue;
            };
            if !there.blocks || there.swallows() || (there.takeable && !kind.blocks) {
                continue;
            }
            // Things can be put on a table, but not on a wall.
            if !kind.takeable || !there.raised || there.takeable {
                return Err(Refusal::NoRoom);
            }
        }
        if count >= CROWDED_TILE {
            return Err(Refusal::NoRoom);
        }
        Ok(())
    }

    /// Whether something thrown at `from` gets to `to`.
    fn can_throw(&self, from: Position, to: Position) -> bool {
        // The surface and the underground never see each other.
        if (from.z <= GROUND_FLOOR) != (to.z <= GROUND_FLOOR) {
            return false;
        }
        let is_open = |x, y, z| {
            let traits = self.traits(Position::new(x, y, z));
            !traits.has_ground() && !traits.blocks_sight()
        };
        // One floor up, through the open air above; down, any number.
        if to.z < from.z && (from.z - to.z > 1 || !is_open(from.x, from.y, to.z)) {
            return false;
        }
        let level = from.z.min(to.z);
        self.has_clear_line(Position { z: level, ..from }, Position { z: level, ..to })
            && (level..to.z).all(|z| is_open(to.x, to.y, z))
    }

    /// Whether nothing blocks the sight between two tiles of a floor, not
    /// counting the two.
    #[must_use]
    pub fn has_clear_line(&self, from: Position, to: Position) -> bool {
        let (dx, dy) = (
            i32::from(to.x) - i32::from(from.x),
            i32::from(to.y) - i32::from(from.y),
        );
        let steps = dx.abs().max(dy.abs());
        // The closest tile to each point of the straight line.
        let along = |start: u16, delta: i32, step: i32| {
            let shift = (2 * delta * step + steps).div_euclid(2 * steps);
            u16::try_from(i32::from(start) + shift).unwrap_or(start)
        };
        (1..steps).all(|step| {
            let between = Position::new(along(from.x, dx, step), along(from.y, dy, step), from.z);
            !self.traits(between).blocks_sight()
        })
    }

    pub(crate) fn container_destination(
        &self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
        target: ContainerId,
    ) -> Result<Option<Destination>, Refusal> {
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        let container = self.container(target).ok_or(Refusal::NotPossible)?;
        // Inside the same container the player is putting things in order.
        if place != Place::Inside(target)
            && let Some(pile) = container
                .items
                .iter()
                .find(|pile| pile.count < FULL_STACK && pile.merges_with(item, &self.types))
        {
            self.check_container(id, place, item, count, target, false)?;
            return Ok(Some(Destination::Merge(Place::Inside(target), pile.id)));
        }
        let grows = place != Place::Inside(target) || count < item.count;
        self.check_container(id, place, item, count, target, grows)?;
        Ok(Some(Destination::Front(target)))
    }

    /// Whether an item may be put in a container. `grows` tells whether it
    /// takes another place in it.
    fn check_container(
        &self,
        id: CreatureId,
        place: Place,
        item: &Item,
        count: u16,
        target: ContainerId,
        grows: bool,
    ) -> Result<(), Refusal> {
        self.check_inside(item, target, grows)?;
        if self.is_store_inbox(Place::Inside(target)) {
            // What the store gave may go back; nothing else.
            return if self.is_bound(item) && self.owner(Place::Inside(target)) == Some(id) {
                Ok(())
            } else {
                Err(Refusal::NotPossible)
            };
        }
        match self.items.root(Place::Inside(target)) {
            Place::Body(owner, _) => self.check_weight(owner, place, item, count),
            Place::Locker(owner) if self.can_reach(id, target) => {
                if self
                    .container(target)
                    .is_some_and(|it| it.hold == Hold::Inbox)
                {
                    return Err(Refusal::ContainerFull);
                }
                self.check_depot(owner, place, item, grows, count < item.count)
            }
            // Opened from the ground, which has to be at hand.
            _ if self.can_reach(id, target) => Ok(()),
            _ => Err(Refusal::NotPossible),
        }
    }

    /// The same, whoever puts it there.
    pub(crate) fn check_inside(
        &self,
        item: &Item,
        target: ContainerId,
        grows: bool,
    ) -> Result<(), Refusal> {
        let kind = self.types.get(item.type_id).ok_or(Refusal::NotPossible)?;
        if !kind.takeable {
            return Err(Refusal::CannotTake);
        }
        let container = self.container(target).ok_or(Refusal::NotPossible)?;
        let into = self.types.get(container.type_id);
        if container.hold == Hold::Fixed {
            return Err(Refusal::NoRoom);
        }
        if into.is_some_and(|into| into.reserved()) {
            return Err(Refusal::NotPossible);
        }
        // Up to the outermost one, in case it is going inside itself.
        let mut outermost = target;
        loop {
            if item.contents == Some(outermost) {
                return Err(Refusal::Impossible);
            }
            match self.container(outermost).map(|container| container.place) {
                Some(Place::Inside(parent)) => outermost = parent,
                _ => break,
            }
        }
        if into.is_some_and(|into| into.quiver) && kind.weapon != Weapon::Ammunition {
            return Err(Refusal::OnlyAmmunition);
        }
        if grows
            && !container.has_pages()
            && container.items.len() >= usize::from(container.capacity)
        {
            return Err(Refusal::ContainerFull);
        }
        // The depot has a limit of its own.
        if grows && self.locker_owner(Place::Inside(target)).is_none() {
            let count = |id| {
                let tree = self.items.tree(id);
                let items: usize = tree
                    .iter()
                    .filter_map(|&id| self.container(id))
                    .map(|container| container.items.len())
                    .sum();
                (items, tree.len())
            };
            let (there, containers) = count(outermost);
            let (added, more) = item.contents.map_or((0, 0), count);
            if there + added + 1 > MOST_ITEMS || containers + more > MOST_CONTAINERS {
                return Err(Refusal::TooManyItems);
            }
        }
        Ok(())
    }

    fn check_weight(
        &self,
        id: CreatureId,
        place: Place,
        item: &Item,
        count: u16,
    ) -> Result<(), Refusal> {
        let carried = matches!(self.items.root(place), Place::Body(owner, _) if owner == id);
        let weight = self.items.weight(item, count, &self.types);
        if carried || weight <= u64::from(self.free_capacity(id)) {
            Ok(())
        } else {
            Err(Refusal::TooHeavy)
        }
    }

    fn body_destination(
        &self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
        slot: u8,
    ) -> Result<Option<Destination>, Refusal> {
        if place == Place::Body(id, slot) {
            return Ok(None);
        }
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        let kind = self.types.get(item.type_id).ok_or(Refusal::NotPossible)?;
        if !kind.takeable {
            return Err(Refusal::CannotTake);
        }
        let apart = match place {
            Place::Body(owner, slot) if owner == id && count == item.count => Some(slot),
            _ => None,
        };
        let worn = self
            .body(id)
            .and_then(|body| body.get(usize::from(slot))?.as_ref());
        if let Some(worn) = worn {
            if let Some(inside) = worn.contents {
                return self.container_destination(id, place, number, count, inside);
            }
            if worn.count < FULL_STACK && worn.merges_with(item, &self.types) {
                self.check_weight(id, place, item, count)?;
                return Ok(Some(Destination::Merge(Place::Body(id, slot), worn.id)));
            }
        }
        self.can_wear(id, item.type_id, slot, apart)?;
        self.check_weight(id, place, item, count)?;
        let Some(worn) = worn else {
            return Ok(Some(Destination::Body(slot)));
        };
        // What was worn has to fit where the new one comes from.
        if count < item.count {
            return Err(Refusal::NoRoom);
        }
        match place {
            Place::Ground(position) => {
                let kind = self.types.get(worn.type_id).ok_or(Refusal::NotPossible)?;
                self.check_ground(position, kind)?;
            }
            Place::Body(_, from) => self.can_wear(id, worn.type_id, from, Some(slot))?,
            Place::Inside(container) => {
                let from = Place::Body(id, slot);
                self.check_container(id, from, worn, worn.count, container, false)?;
            }
            Place::Locker(_) | Place::Nowhere => return Err(Refusal::NotPossible),
        }
        Ok(Some(Destination::Exchange(slot, worn.id)))
    }

    /// The first place on the body, or inside what is worn, that takes it.
    pub(crate) fn anywhere(
        &self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
    ) -> Result<Destination, Refusal> {
        self.room_on(id, place, number, count, true)
    }

    /// The same without putting it on, as a ring would start to wear off.
    pub(crate) fn in_a_bag(
        &self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
    ) -> Result<Destination, Refusal> {
        self.room_on(id, place, number, count, false)
    }

    fn room_on(
        &self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
        wears: bool,
    ) -> Result<Destination, Refusal> {
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        let kind = self.types.get(item.type_id).ok_or(Refusal::NotPossible)?;
        if !kind.takeable {
            return Err(Refusal::CannotTake);
        }
        self.check_weight(id, place, item, count)?;
        let body = self.body(id).ok_or(Refusal::NotPossible)?;
        let mut containers = Vec::new();
        let mut wears = wears;
        if !wears {
            // Who carries no container at all has only the body for it.
            wears = !body.iter().flatten().any(|worn| worn.contents.is_some());
        }
        for slot in 1..=slot::EXTRA {
            match body.get(usize::from(slot)).and_then(Option::as_ref) {
                None if wears && self.can_wear(id, item.type_id, slot, None).is_ok() => {
                    return Ok(Destination::Body(slot));
                }
                Some(worn)
                    if worn.id != number
                        && worn.count < FULL_STACK
                        && worn.merges_with(item, &self.types) =>
                {
                    return Ok(Destination::Merge(Place::Body(id, slot), worn.id));
                }
                worn => containers.extend(worn.and_then(|worn| worn.contents)),
            }
        }
        let mut room = None;
        for container in containers
            .into_iter()
            .flat_map(|id| self.items.tree(id))
            .filter(|&container| place != Place::Inside(container))
        {
            match self.container_destination(id, place, number, count, container) {
                Ok(Some(merge @ Destination::Merge(..))) => return Ok(merge),
                Ok(Some(front)) => room = room.or(Some(front)),
                _ => {}
            }
        }
        room.ok_or(Refusal::NoRoom)
    }

    pub(crate) fn carry_out(
        &mut self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
        destination: Destination,
    ) {
        let to = match destination {
            Destination::Ground(position) => Place::Ground(position),
            Destination::Body(slot) | Destination::Exchange(slot, _) => Place::Body(id, slot),
            Destination::Merge(place, _) => place,
            Destination::Front(container) => Place::Inside(container),
            Destination::Void | Destination::Post => Place::Nowhere,
        };
        let type_id = self.item(place, number).map(|item| item.type_id);
        let displaced = match destination {
            Destination::Exchange(_, worn) => Some(worn),
            _ => None,
        };
        let (before, after) = (self.keeper(place), self.keeper(to));
        let carriers = (self.owner(place), self.owner(to));
        match destination {
            Destination::Merge(target, pile) => {
                self.merge(id, place, number, count, target, pile);
            }
            Destination::Exchange(slot, worn) => {
                let body = Place::Body(id, slot);
                let taken = self.take(place, number, count);
                if let Some(worn) = self.take(body, worn, u16::MAX) {
                    self.put(place, worn);
                }
                if let Some(taken) = taken {
                    self.put(body, taken);
                }
            }
            Destination::Void => {
                if let Some(item) = self.take(place, number, count) {
                    self.destroy(item);
                }
            }
            Destination::Post => {
                self.post(id, place, number);
            }
            Destination::Ground(position) => {
                self.transfer(place, number, count, Place::Ground(position));
            }
            Destination::Body(slot) => {
                self.transfer(place, number, count, Place::Body(id, slot));
            }
            Destination::Front(container) => {
                self.transfer(place, number, count, Place::Inside(container));
            }
        }
        let pile = match destination {
            Destination::Merge(_, pile) => Some(pile),
            _ => None,
        };
        self.sense(id, (place, number), (to, pile), displaced, type_id);
        let exchanges = matches!(destination, Destination::Exchange(..));
        if before != after || exchanges {
            self.traders.extend(before.into_iter().chain(after));
        }
        if carriers.0 != carriers.1 || exchanges {
            for owner in carriers.0.into_iter().chain(carriers.1) {
                self.tell_load_changed(owner);
            }
        }
    }

    /// Tells scripts where something was put and from where it was taken.
    fn sense(
        &mut self,
        id: CreatureId,
        (from, number): (Place, u64),
        (to, pile): (Place, Option<u64>),
        displaced: Option<u64>,
        type_id: Option<u16>,
    ) {
        if from == to {
            return;
        }
        // Part of a pile, or what joined another, has another number.
        let moved = pile.or_else(|| self.item(to, number).map(|item| item.id));
        let moved = moved.or_else(|| match to {
            Place::Ground(position) => self.newest_on(position, type_id?),
            Place::Body(..) => self.worn_number(to),
            _ => None,
        });
        let moved = moved.map(|number| ItemHandle { number, place: to });
        if let (Place::Ground(at), Some(item)) = (from, moved) {
            self.triggers.push_back(Trigger::Lifted { item, at });
        }
        let worn = |place| match place {
            Place::Body(owner, slot) => Some((owner, slot)),
            _ => None,
        };
        let mut wear = |place, item: Option<ItemHandle>, on| {
            if let (Some((_, slot)), Some(item)) = (worn(place), item) {
                self.triggers
                    .push_back(Trigger::Worn { id, item, slot, on });
            }
        };
        let displaced = displaced.map(|number| ItemHandle {
            number,
            place: from,
        });
        wear(to, displaced, false);
        wear(from, moved, false);
        wear(to, moved, true);
        wear(from, displaced, true);
        if let (Place::Ground(at), Some(item)) = (to, moved) {
            self.triggers.push_back(Trigger::Laid { item, at });
        }
    }

    /// The item of a type that came last to a tile.
    fn newest_on(&self, position: Position, type_id: u16) -> Option<u64> {
        let own = self.stack(position)?.filter_map(|item| match item {
            ItemRef::Own(item) if item.type_id == type_id => Some(item.id),
            _ => None,
        });
        own.max()
    }

    fn worn_number(&self, place: Place) -> Option<u64> {
        let Place::Body(id, slot) = place else {
            return None;
        };
        let worn = self.body(id)?.get(usize::from(slot))?.as_ref()?;
        Some(worn.id)
    }

    /// Moves an item with all of its units.
    pub(crate) fn transfer_whole(&mut self, from: Place, number: u64, to: Place) {
        self.transfer(from, number, u16::MAX, to);
    }

    pub(crate) fn transfer(&mut self, from: Place, number: u64, count: u16, to: Place) {
        if let Some(item) = self.take(from, number, count) {
            self.put(to, item);
        }
    }

    fn merge(
        &mut self,
        id: CreatureId,
        place: Place,
        number: u64,
        count: u16,
        target: Place,
        pile: u64,
    ) {
        let there = self
            .item(target, pile)
            .map_or(FULL_STACK, |pile| pile.count);
        let moved = count.min(FULL_STACK.saturating_sub(there));
        // The item taken ends here: its units become part of the pile.
        if self.take(place, number, moved).is_none() {
            return;
        }
        self.recount(target, pile, |units| units + moved);
        let rest = count - moved;
        if rest == 0 {
            return;
        }
        let fits = match target {
            Place::Ground(_) => true,
            Place::Inside(container) => self.item(place, number).is_some_and(|item| {
                let grows = place != target || rest < item.count;
                self.check_container(id, place, item, rest, container, grows)
                    .is_ok()
            }),
            Place::Body(..) | Place::Locker(_) | Place::Nowhere => false,
        };
        if fits {
            self.transfer(place, number, rest, target);
        }
    }

    /// The player who carries whatever is at a place.
    pub(crate) fn owner(&self, place: Place) -> Option<CreatureId> {
        match self.items.root(place) {
            Place::Body(id, _) => Some(id),
            _ => None,
        }
    }

    /// The player whose save has whatever is at a place.
    pub(crate) fn keeper(&self, place: Place) -> Option<CreatureId> {
        match self.items.root(place) {
            Place::Body(id, _) | Place::Locker(id) => Some(id),
            _ => None,
        }
    }

    /// Whether it, or something inside it, was given by the store to stay with
    /// who bought it.
    pub(crate) fn is_bound(&self, item: &Item) -> bool {
        let bound = |item: &Item| {
            let attributes = item.attributes();
            attributes.is_some_and(|it| it.get(kinetix_core::Attributes::STORE_TIME).is_some())
        };
        bound(item)
            || item.contents.is_some_and(|inside| {
                let tree = self.items.tree(inside).into_iter();
                let inside = tree.filter_map(|id| self.container(id));
                inside.flat_map(|container| &container.items).any(bound)
            })
    }

    /// Whether it has to stay where it is: a script counts on it, or it is
    /// part of the map of a house and would be back at the next start.
    pub(crate) fn is_fastened(&self, item: &Item) -> bool {
        let marks = ItemRef::Own(item).marks();
        let fixture = kinetix_core::Attributes::FIXTURE;
        marks.unique_id != 0
            || marks.action_id == FASTENED
            || item
                .attributes()
                .is_some_and(|it| it.get(fixture).is_some())
            || self.types.get(item.type_id).is_some_and(|it| it.fixed)
    }

    pub(crate) fn is_store_inbox(&self, place: Place) -> bool {
        matches!(self.items.root(place), Place::Body(_, slot::STORE_INBOX))
    }

    /// Takes `count` units of an item, or all of it if there are not more.
    pub(crate) fn take(&mut self, place: Place, number: u64, count: u16) -> Option<Item> {
        let item = self.item(place, number)?;
        let stacks = self.types.get(item.type_id);
        let stacks = stacks.is_some_and(|kind| kind.stackable());
        if stacks && count == 0 {
            return None;
        }
        // Charges and fluids are not units: such an item goes whole.
        if stacks && count < item.count {
            let (type_id, attributes) = (item.type_id, item.attributes.clone());
            self.recount(place, number, |units| units - count);
            return Some(Item {
                id: self.items.new_id(),
                type_id,
                count,
                attributes,
                contents: None,
            });
        }
        match place {
            Place::Ground(position) => self.take_from_ground(position, number),
            Place::Body(id, slot) => {
                let mut item = self.body_mut(id, slot)?.take()?;
                self.emit(GameEvent::WornChanged { id, slot });
                self.after_wearing(id);
                item.type_id = self.types.kept_form(item.type_id);
                Some(item)
            }
            Place::Inside(id) => {
                let container = self.items.containers.get_mut(id)?;
                let index = container.items.iter().position(|item| item.id == number)?;
                let item = container.items.remove(index);
                self.tell_container(id, Change::Removed(index));
                Some(item)
            }
            Place::Locker(_) => None,
            Place::Nowhere => self.nowhere.remove(&number),
        }
    }

    /// Changes the amount of a pile, which must stay above zero.
    fn recount(&mut self, place: Place, number: u64, change: impl FnOnce(u16) -> u16) {
        match place {
            Place::Ground(position) => {
                let index = self.ground_index(position, number);
                if let Some(crate::item::Entry::Own(item)) =
                    index.and_then(|index| self.piles.get_mut(&position)?.entries.get_mut(index))
                {
                    item.count = change(item.count);
                    self.tell_ground_item_changed(position, number);
                }
            }
            Place::Body(id, slot) => {
                if let Some(Some(item)) = self.body_mut(id, slot) {
                    item.count = change(item.count);
                    self.emit(GameEvent::WornChanged { id, slot });
                }
            }
            Place::Inside(id) => {
                let container = self.items.containers.get_mut(id);
                let items = container.into_iter().flat_map(|found| &mut found.items);
                if let Some((index, item)) = items.enumerate().find(|(_, item)| item.id == number) {
                    item.count = change(item.count);
                    let look = ItemRef::Own(item).look();
                    self.tell_container(id, Change::Changed(index, look));
                }
            }
            Place::Locker(_) => {}
            Place::Nowhere => {
                if let Some(item) = self.nowhere.get_mut(&number) {
                    item.count = change(item.count);
                }
            }
        }
    }

    pub(crate) fn put(&mut self, place: Place, mut item: Item) {
        let contents = item.contents;
        self.moved.insert(item.id, place);
        if let Some(container) = contents.and_then(|id| self.items.containers.get_mut(id)) {
            container.place = place;
        }
        match place {
            Place::Ground(position) => self.put_on_ground(position, item),
            Place::Body(id, slot) => {
                item.type_id = self.types.worn_form(item.type_id);
                self.stop_clock(&mut item);
                if let Some(worn) = self.body_mut(id, slot) {
                    *worn = Some(item);
                }
                self.emit(GameEvent::WornChanged { id, slot });
                self.after_wearing(id);
            }
            Place::Inside(id) => {
                let look = ItemRef::Own(&item).look();
                let (number, type_id) = (item.id, item.type_id);
                if let Some(container) = self.items.containers.get_mut(id) {
                    container.items.insert(0, item);
                }
                self.begin_fading(place, number, type_id);
                self.tell_container(id, Change::Added(0, look));
            }
            // Nothing is ever sent straight to a locker.
            Place::Locker(_) | Place::Nowhere => {
                self.nowhere.insert(item.id, item);
            }
        }
        if let Some(contents) = contents {
            self.review_windows(contents);
        }
    }

    pub(crate) fn destroy(&mut self, item: Item) {
        self.forget_item(item.id);
        for id in item
            .contents
            .map(|id| self.items.tree(id))
            .unwrap_or_default()
        {
            self.close_for_all(id);
            self.put_back.remove(&id);
            self.drop_inside(id);
        }
    }

    fn drop_inside(&mut self, id: crate::ContainerId) {
        let gone = self.items.containers.remove(id);
        for item in gone.into_iter().flat_map(|container| container.items) {
            self.forget_item(item.id);
        }
    }

    /// Forgets everything a player who is gone had.
    pub(crate) fn discard_belongings(&mut self, creature: &mut Creature) {
        if let Some(player) = creature.player_mut() {
            for item in std::mem::take(&mut player.body).into_iter().flatten() {
                self.destroy(item);
            }
            if let Some(locker) = player.locker.take() {
                for root in [locker.root, locker.rewards] {
                    for id in self.items.tree(root) {
                        self.drop_inside(id);
                    }
                }
            }
        }
    }
}

pub(crate) fn is_beside(one: Position, other: Position) -> bool {
    one.z == other.z && one.x.abs_diff(other.x) <= 1 && one.y.abs_diff(other.y) <= 1
}

#[cfg(test)]
mod tests;
