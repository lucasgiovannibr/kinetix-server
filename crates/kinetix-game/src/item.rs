// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Items that exist by themselves, apart from the base map.

use kinetix_core::{Attributes, Position};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Role},
    map,
};
use rustc_hash::FxHashMap;
use slotmap::{SlotMap, new_key_type};

use crate::{CreatureId, depot::Hold};

/// Most units of an item in one pile.
pub(crate) const FULL_STACK: u16 = 100;

new_key_type! {
    /// Identifies what is inside a container item.
    pub struct ContainerId;
}

/// An item with an identity. It cannot be cloned, only moved: a copy would be
/// a duplicated item.
#[derive(Debug)]
pub struct Item {
    /// Never given to another item, not even after a restart.
    pub(crate) id: u64,
    pub(crate) type_id: u16,
    /// Amount, fluid or charges, depending on the type.
    pub(crate) count: u16,
    pub(crate) attributes: Option<Box<Attributes>>,
    pub(crate) contents: Option<ContainerId>,
}

impl Item {
    #[must_use]
    pub fn type_id(&self) -> u16 {
        self.type_id
    }

    /// Amount, fluid or charges, depending on the type.
    #[must_use]
    pub fn count(&self) -> u16 {
        self.count
    }

    #[must_use]
    pub fn attributes(&self) -> Option<&Attributes> {
        self.attributes.as_deref()
    }

    #[must_use]
    pub fn contents(&self) -> Option<ContainerId> {
        self.contents
    }

    /// Whether two piles can become one.
    pub(crate) fn merges_with(&self, other: &Self, types: &ItemTypes) -> bool {
        self.type_id == other.type_id
            && self.attributes == other.attributes
            && types.get(self.type_id).is_some_and(ItemType::stackable)
    }

    pub(crate) fn weight(&self, types: &ItemTypes) -> u64 {
        types.get(self.type_id).map_or(0, |item| {
            let units = if item.stackable() { self.count } else { 1 };
            u64::from(item.weight) * u64::from(units)
        })
    }
}

/// Where an item is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Place {
    Ground(Position),
    /// Worn by a player.
    Body(CreatureId, u8),
    Inside(ContainerId),
    /// The locker of a player, which is everywhere there is one.
    Locker(CreatureId),
    /// Created and not put anywhere yet.
    Nowhere,
}

#[derive(Debug)]
pub struct Container {
    /// Type of the item this is the inside of.
    pub(crate) type_id: u16,
    pub(crate) capacity: u8,
    pub(crate) hold: Hold,
    /// Where that item is.
    pub(crate) place: Place,
    /// The latest one put in comes first.
    pub(crate) items: Vec<Item>,
    /// Players with a window showing it.
    pub(crate) viewers: Vec<CreatureId>,
}

impl Container {
    #[must_use]
    pub fn type_id(&self) -> u16 {
        self.type_id
    }

    #[must_use]
    pub fn capacity(&self) -> u8 {
        self.capacity
    }

    /// Whether it is itself inside another container.
    #[must_use]
    pub fn has_parent(&self) -> bool {
        matches!(self.place, Place::Inside(_))
    }

    /// Whether it shows its things in pages.
    #[must_use]
    pub fn has_pages(&self) -> bool {
        self.hold.has_pages()
    }

    #[must_use]
    pub fn viewers(&self) -> &[CreatureId] {
        &self.viewers
    }

    pub fn items(&self) -> impl ExactSizeIterator<Item = ItemRef<'_>> {
        self.items.iter().map(ItemRef::Own)
    }
}

/// An item to look at, wherever it comes from.
#[derive(Clone, Copy, Debug)]
pub enum ItemRef<'a> {
    /// Still as the base map has it.
    Map(map::Item<'a>),
    Own(&'a Item),
}

impl ItemRef<'_> {
    #[must_use]
    pub fn type_id(&self) -> u16 {
        match self {
            Self::Map(item) => item.type_id,
            Self::Own(item) => item.type_id,
        }
    }

    #[must_use]
    pub fn look(&self) -> Look {
        let attributes = match self {
            Self::Map(item) => {
                return Look {
                    type_id: item.type_id,
                    count: item.details.map_or(0, |details| details.amount),
                    ..Look::default()
                };
            }
            Self::Own(item) => item.attributes.as_deref(),
        };
        let number = |name| attributes.and_then(|attributes| attributes.number(name));
        Look {
            type_id: self.type_id(),
            count: match self {
                Self::Map(_) => 0,
                Self::Own(item) => item.count,
            },
            tier: number(Attributes::TIER)
                .and_then(|tier| u8::try_from(tier).ok())
                .unwrap_or(0),
            duration_ms: number(Attributes::DURATION)
                .and_then(|left| u32::try_from(left).ok())
                .unwrap_or(0),
            packed: number(crate::house::PACKED)
                .and_then(|inside| u16::try_from(inside).ok())
                .unwrap_or(0),
            stand: attributes.and_then(kinetix_core::Stand::read),
        }
    }
}

/// What can be seen of an item, copied so that it can be told later.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Look {
    pub type_id: u16,
    pub count: u16,
    pub tier: u8,
    pub duration_ms: u32,
    /// What a decoration kit has inside; zero for anything else.
    pub packed: u16,
    /// What a podium has on it.
    pub stand: Option<kinetix_core::Stand>,
}

/// The containers of the world and the numbers of its items.
#[derive(Debug, Default)]
pub(crate) struct Items {
    pub containers: SlotMap<ContainerId, Container>,
    next: u64,
}

impl Items {
    /// `first` must be above the number of any item that ever existed.
    pub fn number_from(&mut self, first: u64) {
        self.next = first;
    }

    pub fn new_id(&mut self) -> u64 {
        let id = self.next;
        self.next += 1;
        id
    }

    /// Makes the inside of a container item, empty.
    pub fn new_container(&mut self, type_id: u16, types: &ItemTypes, place: Place) -> ContainerId {
        self.containers.insert(Container {
            type_id,
            capacity: types.get(type_id).map_or(0, |item| item.capacity),
            hold: Hold::Plain,
            place,
            items: Vec::new(),
            viewers: Vec::new(),
        })
    }

    /// Makes an item of the base map independent of it, with its contents.
    pub fn adopt(&mut self, source: map::Item<'_>, types: &ItemTypes, place: Place) -> Item {
        let root = self.adopt_one(source, types, place);
        let mut pending = vec![(source, root.contents)];
        while let Some((source, contents)) = pending.pop() {
            let Some(id) = contents else { continue };
            for inner in source.contents() {
                let item = self.adopt_one(inner, types, Place::Inside(id));
                pending.push((inner, item.contents));
                if let Some(container) = self.containers.get_mut(id) {
                    container.items.push(item);
                }
            }
        }
        root
    }

    fn adopt_one(&mut self, source: map::Item<'_>, types: &ItemTypes, place: Place) -> Item {
        use kinetix_core::Attribute;
        let kind = types.get(source.type_id).copied().unwrap_or_default();
        let amount = source.details.map_or(0, |details| details.amount);
        let mut attributes = Attributes::default();
        if let Some(details) = source.details {
            if details.action_id != 0 {
                let action = Attribute::Number(details.action_id.into());
                attributes.set(Attributes::ACTION_ID, action);
            }
            if details.unique_id != 0 {
                let unique = Attribute::Number(details.unique_id.into());
                attributes.set(Attributes::UNIQUE_ID, unique);
            }
            if let Some(destination) = details.destination {
                let packed = Attribute::Number(Attributes::pack_position(destination));
                attributes.set(Attributes::DESTINATION, packed);
            }
            if kind.role == Role::Door && details.door_or_depot_id != 0 {
                let door = Attribute::Number(details.door_or_depot_id.into());
                attributes.set(Attributes::DOOR, door);
            }
            if let Some(text) = &details.text {
                attributes.set(Attributes::TEXT, Attribute::Text(text.clone()));
            }
        }
        let holds = kind.is_container() || source.contents().next().is_some();
        Item {
            id: self.new_id(),
            type_id: source.type_id,
            // A vessel may be empty; anything else is at least one.
            count: amount.max(u16::from(kind.extra != Extra::Fluid)),
            attributes: (!attributes.is_empty()).then(|| Box::new(attributes)),
            contents: holds.then(|| self.new_container(source.type_id, types, place)),
        }
    }

    /// A container and every other one inside it, at any depth.
    pub fn tree(&self, root: ContainerId) -> Vec<ContainerId> {
        let mut found = vec![root];
        let mut next = 0;
        while let Some(&id) = found.get(next) {
            next += 1;
            if let Some(container) = self.containers.get(id) {
                found.extend(container.items.iter().filter_map(|item| item.contents));
            }
        }
        found
    }

    /// The place of the outermost item that holds this place.
    pub fn root(&self, mut place: Place) -> Place {
        while let Place::Inside(id) = place {
            match self.containers.get(id) {
                Some(container) => place = container.place,
                None => break,
            }
        }
        place
    }

    /// Weight with everything inside, for `count` units of the item.
    pub fn weight(&self, item: &Item, count: u16, types: &ItemTypes) -> u64 {
        let one = item.weight(types);
        let own = if count < item.count {
            one * u64::from(count) / u64::from(item.count)
        } else {
            one
        };
        let inside = item.contents.map(|id| self.tree(id)).unwrap_or_default();
        own + inside
            .iter()
            .filter_map(|&id| self.containers.get(id))
            .flat_map(|container| &container.items)
            .map(|item| item.weight(types))
            .sum::<u64>()
    }
}

/// A tile that is no longer as the base map has it.
#[derive(Debug, Default)]
pub(crate) struct Pile {
    pub entries: Vec<Entry>,
    pub traits: map::TileTraits,
}

#[derive(Debug)]
pub(crate) enum Entry {
    /// Place in the stack of the base map.
    Map(u16),
    Own(Item),
}

pub(crate) type Piles = FxHashMap<Position, Pile>;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stays_small() {
        assert!(size_of::<Item>() <= 32);
        // Only for tiles that changed.
        assert!(size_of::<Entry>() <= 40);
    }
}
