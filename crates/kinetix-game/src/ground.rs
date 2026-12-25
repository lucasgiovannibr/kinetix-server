// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What lies on each tile: the base map plus what changed since.

use kinetix_core::{Attribute, Attributes, Position};
use kinetix_data::{items::Layer, map::TileTraits};

use crate::{
    Change, GameEvent, World,
    item::{Entry, Item, ItemRef, Pile, Place},
};

impl World {
    /// Items of a tile in the order the client shows them, without the
    /// creatures. `None` where there is no tile.
    pub fn stack(&self, position: Position) -> Option<impl Iterator<Item = ItemRef<'_>>> {
        let tile = self.map.tile(position);
        let pile = self.piles.get(&position);
        if tile.is_none() && pile.is_none() {
            return None;
        }
        let untouched = tile.filter(|_| pile.is_none());
        let changed = pile.into_iter().flat_map(|pile| &pile.entries);
        Some(
            untouched
                .into_iter()
                .flat_map(|tile| tile.items())
                .map(ItemRef::Map)
                .chain(changed.filter_map(move |entry| match entry {
                    Entry::Map(index) => tile?.item(usize::from(*index)).map(ItemRef::Map),
                    Entry::Own(item) => Some(ItemRef::Own(item)),
                })),
        )
    }

    #[must_use]
    pub fn traits(&self, position: Position) -> TileTraits {
        match self.piles.get(&position) {
            Some(pile) => pile.traits,
            None => self
                .map
                .tile(position)
                .map_or_else(TileTraits::default, |tile| tile.traits()),
        }
    }

    /// Zone flags of a tile, as the map file has them. Every house is a
    /// protection zone.
    #[must_use]
    pub fn tile_flags(&self, position: Position) -> u32 {
        self.map
            .tile(position)
            .map_or(0, |tile| match tile.house_id() {
                Some(_) => tile.flags() | crate::combat::zone::PROTECTION,
                None => tile.flags(),
            })
    }

    pub(crate) fn layer(&self, type_id: u16) -> Layer {
        self.types
            .get(type_id)
            .map_or(Layer::Loose, |item| item.layer)
    }

    /// Items of a tile that stay below the creatures.
    pub(crate) fn items_below(&self, position: Position) -> usize {
        self.stack(position).map_or(0, |stack| {
            stack
                .take_while(|item| self.layer(item.type_id()) != Layer::Loose)
                .count()
        })
    }

    pub(crate) fn pile_mut(&mut self, position: Position) -> &mut Pile {
        let tile = self.map.tile(position);
        self.piles.entry(position).or_insert_with(|| {
            let count = tile.map_or(0, |tile| tile.items().count());
            Pile {
                entries: (0..count)
                    .filter_map(|index| u16::try_from(index).ok())
                    .map(Entry::Map)
                    .collect(),
                traits: tile.map_or_else(TileTraits::default, |tile| tile.traits()),
            }
        })
    }

    /// Makes an item of a tile independent of the base map and tells its
    /// number. Nothing visible changes.
    pub(crate) fn own_ground_item(&mut self, position: Position, index: usize) -> Option<u64> {
        let source = match self.piles.get(&position) {
            Some(pile) => match pile.entries.get(index)? {
                Entry::Own(item) => return Some(item.id),
                Entry::Map(index) => usize::from(*index),
            },
            None => index,
        };
        let tile = self.map.tile(position)?;
        let source = tile.item(source)?;
        let mut item = self
            .items
            .adopt(source, &self.types, Place::Ground(position));
        if tile.house_id().is_some() {
            let original = Attribute::Number(source.type_id.into());
            let attributes = item.attributes.get_or_insert_default();
            attributes.set(Attributes::FIXTURE, original);
        }
        let id = item.id;
        *self.pile_mut(position).entries.get_mut(index)? = Entry::Own(item);
        Some(id)
    }

    pub(crate) fn put_on_ground(&mut self, position: Position, item: Item) {
        let layer = self.layer(item.type_id);
        let look = ItemRef::Own(&item).look();
        let (number, type_id) = (item.id, item.type_id);
        let creatures = self.creatures_at(position).count();
        // The latest loose item goes on top of the others, and any other one
        // after those of its own kind.
        let index = self.stack(position).map_or(0, |stack| {
            stack
                .take_while(|other| match self.layer(other.type_id()) {
                    Layer::Loose => false,
                    other => other <= layer,
                })
                .count()
        });
        self.pile_mut(position)
            .entries
            .insert(index, Entry::Own(item));
        self.sum_up(position);
        let shown = if layer == Layer::Loose {
            index + creatures
        } else {
            index
        };
        self.tell_ground(position, Change::Added(shown, look), 0);
        self.begin_fading(Place::Ground(position), number, type_id);
    }

    /// Takes a whole item off a tile.
    pub(crate) fn take_from_ground(&mut self, position: Position, id: u64) -> Option<Item> {
        let index = self.ground_index(position, id)?;
        let shown = self.shown_index(position, index);
        let pile = self.piles.get_mut(&position)?;
        let Entry::Own(item) = pile.entries.remove(index) else {
            return None;
        };
        self.sum_up(position);
        self.tell_ground(position, Change::Removed(shown), 1);
        Some(item)
    }

    pub(crate) fn tell_ground_item_changed(&mut self, position: Position, id: u64) {
        if let Some(index) = self.ground_index(position, id)
            && let Some(look) = self
                .stack(position)
                .and_then(|mut stack| stack.nth(index))
                .map(|item| item.look())
        {
            let shown = self.shown_index(position, index);
            self.tell_ground(position, Change::Changed(shown, look), 0);
        }
    }

    pub(crate) fn ground_index(&self, position: Position, id: u64) -> Option<usize> {
        self.piles
            .get(&position)?
            .entries
            .iter()
            .position(|entry| matches!(entry, Entry::Own(item) if item.id == id))
    }

    /// Place in the stack counting the creatures.
    fn shown_index(&self, position: Position, index: usize) -> usize {
        if index < self.items_below(position) {
            index
        } else {
            index + self.creatures_at(position).count()
        }
    }

    pub(crate) fn sum_up(&mut self, position: Position) {
        let traits = self
            .stack(position)
            .map(|stack| TileTraits::of(stack.filter_map(|item| self.types.get(item.type_id()))));
        if let (Some(traits), Some(pile)) = (traits, self.piles.get_mut(&position)) {
            pile.traits = traits;
        }
    }

    fn tell_ground(&mut self, position: Position, change: Change, removed: usize) {
        self.note_house(Place::Ground(position));
        let items = self.stack(position).map_or(0, Iterator::count);
        let things = items + self.creatures_at(position).count() + removed;
        self.emit(GameEvent::GroundChanged {
            position,
            change,
            things,
        });
        self.tell_browsers(position);
    }
}
