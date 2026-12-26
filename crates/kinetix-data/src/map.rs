// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The base map: compact, contiguous and never changed after loading.
//!
//! Most tiles repeat the same contents (a grass tile, a wall), so each distinct
//! content is stored once and a tile is only a 4-byte reference to it. Changes
//! made during the game belong to a separate layer in the world.

use std::hash::{Hash, Hasher};
use std::io::Read;

use hashbrown::{HashMap, HashTable, hash_table::Entry};
use kinetix_core::Position;
use rustc_hash::{FxBuildHasher, FxHasher};

use crate::items::{FloorChange, ItemType, ItemTypes, Layer, Role};
use crate::otbm::{self, MapHeader, MapVisitor, OtbmError, RawItem, RawTile, Town, Waypoint};

const CHUNK_BITS: u16 = 4;
const CHUNK_SIDE: usize = 1 << CHUNK_BITS;
const CHUNK_TILES: usize = CHUNK_SIDE * CHUNK_SIDE;
const NO_TILE: u32 = 0;

/// Tile references of a 16x16 area on one floor.
type Chunk = [u32; CHUNK_TILES];

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct TileContent {
    first_item: u32,
    house_id: u32,
    flags: u32,
    item_count: u16,
    traits: TileTraits,
}

/// What walking and seeing need to know about a stack of items, worked out
/// once so that a step does not go through the items again.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TileTraits {
    pub floor_change: Option<FloorChange>,
    bits: u8,
}

impl TileTraits {
    const GROUND: u8 = 1;
    const BLOCKS: u8 = 1 << 1;
    const AVOIDED: u8 = 1 << 2;
    const BLOCKS_SIGHT: u8 = 1 << 3;
    const CLIMBABLE: u8 = 1 << 4;
    const WALLED: u8 = 1 << 5;
    /// Raised items needed to reach the floor above.
    /// ASSUMED(15.40): the wiki of the official game asks for three parcels.
    const CLIMB_HEIGHT: usize = 3;

    /// Sums up a stack given from the bottom up.
    #[must_use]
    pub fn of<'a>(stack: impl IntoIterator<Item = &'a ItemType>) -> Self {
        let mut traits = Self::default();
        let mut raised = 0;
        for item in stack {
            // The first one decides, as in the community map tools.
            traits.floor_change = traits.floor_change.or(item.floor_change);
            raised += usize::from(item.raised);
            for (present, bit) in [
                (item.layer == Layer::Ground, Self::GROUND),
                (item.blocks, Self::BLOCKS),
                (item.blocks && item.fixed, Self::WALLED),
                (item.avoided, Self::AVOIDED),
                (item.blocks_sight, Self::BLOCKS_SIGHT),
                (raised >= Self::CLIMB_HEIGHT, Self::CLIMBABLE),
            ] {
                if present {
                    traits.bits |= bit;
                }
            }
        }
        traits
    }

    #[must_use]
    pub fn has_ground(self) -> bool {
        self.bits & Self::GROUND != 0
    }

    #[must_use]
    pub fn blocks(self) -> bool {
        self.bits & Self::BLOCKS != 0
    }

    /// Blocked by something that cannot be moved away.
    #[must_use]
    pub fn walled(self) -> bool {
        self.bits & Self::WALLED != 0
    }

    #[must_use]
    pub fn avoided(self) -> bool {
        self.bits & Self::AVOIDED != 0
    }

    #[must_use]
    pub fn blocks_sight(self) -> bool {
        self.bits & Self::BLOCKS_SIGHT != 0
    }

    /// Piled high enough to climb to the floor above.
    #[must_use]
    pub fn climbable(self) -> bool {
        self.bits & Self::CLIMBABLE != 0
    }
}

/// An item of the base map in 4 bytes: a plain type id, or, with the top bit
/// set, an index into the details table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PackedItem(u32);

impl PackedItem {
    const DETAILED: u32 = 1 << 31;
}

/// Data only a few items have.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ItemDetails {
    type_id: u16,
    pub amount: u16,
    pub action_id: u16,
    pub unique_id: u16,
    pub door_or_depot_id: u16,
    pub destination: Option<Position>,
    pub text: Option<Box<str>>,
    contents: Box<[PackedItem]>,
}

/// The loaded base map.
#[derive(Debug, Default)]
pub struct BaseMap {
    pub header: MapHeader,
    pub towns: Vec<Town>,
    pub waypoints: Vec<Waypoint>,
    /// Zone membership, in file order. Few tiles belong to a zone.
    pub zones: Vec<(Position, u16)>,
    /// Items left out because the client does not know their type.
    pub unknown_items: usize,
    chunk_index: HashMap<u32, u32, FxBuildHasher>,
    chunks: Vec<Chunk>,
    contents: Vec<TileContent>,
    items: Vec<PackedItem>,
    details: Vec<ItemDetails>,
    tile_count: usize,
    houses: HashMap<u32, HouseGround, FxBuildHasher>,
}

/// Where a house is.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HouseGround {
    pub tiles: Vec<Position>,
    /// The number and the place of each door.
    pub doors: Vec<(u8, Position)>,
}

impl BaseMap {
    /// Loads an OTBM map, putting each stack in the order the client shows.
    ///
    /// # Errors
    /// See [`otbm::read`].
    pub fn load<R: Read>(source: R, types: &ItemTypes) -> Result<Self, OtbmError> {
        let mut builder = MapBuilder::new(types);
        builder.read(source)?;
        Ok(builder.finish())
    }

    /// Builds a map from loose tiles, for tests and generated areas.
    ///
    /// # Errors
    /// Fails if there are more distinct contents than supported.
    pub fn from_tiles<'a>(
        tiles: impl IntoIterator<Item = &'a RawTile>,
        types: &ItemTypes,
    ) -> Result<Self, OtbmError> {
        let mut builder = MapBuilder::new(types);
        for tile in tiles {
            builder.tile(tile)?;
        }
        Ok(builder.finish())
    }

    #[must_use]
    pub fn tile(&self, position: Position) -> Option<Tile<'_>> {
        let chunk = *self.chunk_index.get(&chunk_key(position))?;
        let reference = *self
            .chunks
            .get(chunk as usize)?
            .get(slot_in_chunk(position))?;
        if reference == NO_TILE {
            return None;
        }
        let content = self.contents.get(reference as usize)?;
        Some(Tile { map: self, content })
    }

    /// Every tile, by no order in particular.
    pub fn tiles(&self) -> impl Iterator<Item = (Position, Tile<'_>)> {
        self.chunk_index.keys().flat_map(move |&key| {
            let [z, high, middle, low] = key.to_be_bytes();
            let column = (u16::from(middle) & 0xF) << 8 | u16::from(low);
            let row = u16::from(high) << 4 | u16::from(middle >> 4);
            let side = 0..1_u16 << CHUNK_BITS;
            let places = side
                .clone()
                .flat_map(move |y| side.clone().map(move |x| (x, y)));
            places.filter_map(move |(x, y)| {
                let position =
                    Position::new((column << CHUNK_BITS) + x, (row << CHUNK_BITS) + y, z);
                Some((position, self.tile(position)?))
            })
        })
    }

    /// Where the house with a number is.
    #[must_use]
    pub fn house(&self, id: u32) -> Option<&HouseGround> {
        self.houses.get(&id)
    }

    #[must_use]
    pub fn tile_count(&self) -> usize {
        self.tile_count
    }

    #[must_use]
    pub fn distinct_tile_count(&self) -> usize {
        self.contents.len().saturating_sub(1)
    }

    /// Heap memory held by the tiles and items, in bytes.
    #[must_use]
    pub fn heap_bytes(&self) -> usize {
        let details: usize = self
            .details
            .iter()
            .map(|d| d.text.as_deref().map_or(0, str::len) + size_of_val(&*d.contents))
            .sum();
        let houses: usize = self
            .houses
            .values()
            .map(|house| size_of_val(&*house.tiles) + size_of_val(&*house.doors))
            .sum();
        self.chunk_index.allocation_size()
            + self.chunks.capacity() * size_of::<Chunk>()
            + self.contents.capacity() * size_of::<TileContent>()
            + self.items.capacity() * size_of::<PackedItem>()
            + self.details.capacity() * size_of::<ItemDetails>()
            + self.zones.capacity() * size_of::<(Position, u16)>()
            + houses
            + details
    }

    fn resolve(&self, item: PackedItem) -> Option<Item<'_>> {
        if item.0 & PackedItem::DETAILED == 0 {
            let type_id = u16::try_from(item.0).ok()?;
            return Some(Item {
                map: self,
                type_id,
                details: None,
            });
        }
        let details = self
            .details
            .get((item.0 & !PackedItem::DETAILED) as usize)?;
        Some(Item {
            map: self,
            type_id: details.type_id,
            details: Some(details),
        })
    }
}

fn chunk_key(position: Position) -> u32 {
    let column = u32::from(position.x >> CHUNK_BITS);
    let row = u32::from(position.y >> CHUNK_BITS);
    u32::from(position.z) << 24 | row << 12 | column
}

fn slot_in_chunk(position: Position) -> usize {
    let mask = CHUNK_SIDE - 1;
    (usize::from(position.y) & mask) * CHUNK_SIDE + (usize::from(position.x) & mask)
}

/// A tile of the base map.
#[derive(Clone, Copy, Debug)]
pub struct Tile<'a> {
    map: &'a BaseMap,
    content: &'a TileContent,
}

impl<'a> Tile<'a> {
    /// Flags exactly as stored in the map file.
    #[must_use]
    pub fn flags(&self) -> u32 {
        self.content.flags
    }

    #[must_use]
    pub fn house_id(&self) -> Option<u32> {
        (self.content.house_id != 0).then_some(self.content.house_id)
    }

    #[must_use]
    pub fn traits(&self) -> TileTraits {
        self.content.traits
    }

    /// The item at this place of the stack.
    #[must_use]
    pub fn item(&self, index: usize) -> Option<Item<'a>> {
        if index >= usize::from(self.content.item_count) {
            return None;
        }
        let item = self
            .map
            .items
            .get(self.content.first_item as usize + index)?;
        self.map.resolve(*item)
    }

    /// Items in the order the client shows them: ground, borders, bottom and
    /// top items, then the loose ones from the latest to the oldest.
    pub fn items(&self) -> impl Iterator<Item = Item<'a>> + use<'a> {
        let first = self.content.first_item as usize;
        let last = first + usize::from(self.content.item_count);
        let map = self.map;
        map.items
            .get(first..last)
            .unwrap_or_default()
            .iter()
            .filter_map(move |&item| map.resolve(item))
    }
}

/// An item of the base map.
#[derive(Clone, Copy, Debug)]
pub struct Item<'a> {
    map: &'a BaseMap,
    pub type_id: u16,
    pub details: Option<&'a ItemDetails>,
}

impl<'a> Item<'a> {
    /// Items inside this one, when it is a container.
    pub fn contents(&self) -> impl Iterator<Item = Item<'a>> + use<'a> {
        let map = self.map;
        self.details
            .map(|details| &*details.contents)
            .unwrap_or_default()
            .iter()
            .filter_map(move |&item| map.resolve(item))
    }
}

/// Puts a map together from one file or several, with lookup tables that exist
/// only while loading.
pub struct MapBuilder<'a> {
    types: &'a ItemTypes,
    map: BaseMap,
    /// How many files were read.
    files: usize,
    known_contents: HashTable<u32>,
    known_details: HashTable<u32>,
    scratch: Vec<PackedItem>,
    /// Contents made of a single plain item, by its type. Most of the map is
    /// like that: sea, grass and rock.
    plain: HashMap<u16, u32, FxBuildHasher>,
}

/// Puts a stack written from the bottom up in the order the client shows.
/// Only one ground fits a tile: the last one written.
fn arrange<'a>(items: &'a [RawItem], types: &'a ItemTypes) -> Vec<(&'a RawItem, &'a ItemType)> {
    let mut stack: Vec<_> = items
        .iter()
        .rev()
        .filter_map(|item| Some((item, types.get(item.type_id)?)))
        .collect();
    let mut has_ground = false;
    stack.retain(|(_, item)| {
        item.layer != Layer::Ground || !std::mem::replace(&mut has_ground, true)
    });
    // Loose items stay reversed; the others go back to the written order.
    let fixed = stack.iter().filter(|(_, item)| item.layer != Layer::Loose);
    let mut arranged: Vec<_> = fixed.rev().copied().collect();
    arranged.sort_by_key(|(_, item)| item.layer);
    arranged.extend(stack.iter().filter(|(_, item)| item.layer == Layer::Loose));
    arranged
}

impl MapVisitor for MapBuilder<'_> {
    fn tile(&mut self, tile: &RawTile) -> Result<(), OtbmError> {
        let zones = tile.zones.iter().map(|&zone| (tile.position, zone));
        self.map.zones.extend(zones);
        if tile.items.is_empty() {
            return Ok(());
        }
        self.clear(tile.position);

        let plain = match tile.items.as_slice() {
            [only] if only.details.is_none() && tile.house_id == 0 && tile.flags == 0 => {
                Some(only.type_id)
            }
            _ => None,
        };
        if let Some(&reference) = plain.and_then(|type_id| self.plain.get(&type_id)) {
            return self.place(tile.position, reference);
        }

        let mut packed = std::mem::take(&mut self.scratch);
        packed.clear();
        self.map.unknown_items += tile.items.len() - self.known(&tile.items).count();
        let of_house;
        let items = if tile.house_id == 0 {
            &tile.items
        } else {
            of_house = self.furnish(tile);
            &of_house
        };
        let stack = arrange(items, self.types);
        for (item, _) in &stack {
            packed.push(self.pack(item)?);
        }
        let traits = TileTraits::of(stack.iter().map(|&(_, item)| item));
        let reference = if packed.is_empty() {
            NO_TILE
        } else {
            self.intern_content(&packed, traits, tile.house_id, tile.flags)?
        };
        self.scratch = packed;
        if reference == NO_TILE {
            return Ok(());
        }
        if let Some(type_id) = plain {
            self.plain.insert(type_id, reference);
        }
        self.place(tile.position, reference)
    }

    fn town(&mut self, town: Town) {
        // Those of the first file count.
        if self.map.towns.iter().all(|known| known.id != town.id) {
            self.map.towns.push(town);
        }
    }

    fn waypoint(&mut self, waypoint: Waypoint) {
        self.map.waypoints.push(waypoint);
    }
}

impl<'t> MapBuilder<'t> {
    #[must_use]
    pub fn new(types: &'t ItemTypes) -> Self {
        let mut map = BaseMap::default();
        // Reference 0 means "no tile", so the first slot is never used.
        map.contents.push(TileContent {
            first_item: 0,
            house_id: 0,
            flags: 0,
            item_count: 0,
            traits: TileTraits::default(),
        });
        Self {
            types,
            map,
            files: 0,
            known_contents: HashTable::new(),
            known_details: HashTable::new(),
            scratch: Vec::new(),
            plain: HashMap::default(),
        }
    }

    /// Adds a map file. Its tiles take the place of those already there, and
    /// the first one is what the whole map is known by.
    ///
    /// # Errors
    /// See [`otbm::read`].
    pub fn read<R: Read>(&mut self, source: R) -> Result<(), OtbmError> {
        let header = otbm::read(source, self)?;
        if self.files == 0 {
            self.map.header = header;
        }
        self.files += 1;
        Ok(())
    }

    /// Forgets that a tile about to be replaced belonged to a house.
    fn clear(&mut self, position: Position) {
        let house = self.map.tile(position).and_then(|tile| tile.house_id());
        if let Some(house) = house.and_then(|id| self.map.houses.get_mut(&id)) {
            house.tiles.retain(|&tile| tile != position);
            house.doors.retain(|&(_, door)| door != position);
        }
    }

    #[must_use]
    pub fn finish(self) -> BaseMap {
        let mut map = self.map;
        map.zones.shrink_to_fit();
        map.chunk_index.shrink_to_fit();
        map.chunks.shrink_to_fit();
        map.contents.shrink_to_fit();
        map.items.shrink_to_fit();
        map.details.shrink_to_fit();
        for house in map.houses.values_mut() {
            house.tiles.shrink_to_fit();
        }
        map
    }

    fn known<'a>(&self, items: &'a [RawItem]) -> impl Iterator<Item = &'a RawItem> + use<'a, 't> {
        let types = self.types;
        items
            .iter()
            .filter(|item| types.get(item.type_id).is_some())
    }

    /// Takes note of a tile of a house and leaves out what players could take
    /// from it: it would be there again after each start.
    fn furnish(&mut self, tile: &RawTile) -> Vec<RawItem> {
        let types = self.types;
        let known = tile.items.iter().filter_map(|item| {
            let kind = types.get(item.type_id)?;
            let stays = kind.fixed || kind.layer == Layer::Ground;
            (stays && !matches!(kind.role, Role::Bed | Role::Trash)).then_some((item, kind))
        });
        let ground = self.map.houses.entry(tile.house_id).or_default();
        ground.tiles.push(tile.position);
        let mut items = Vec::new();
        for (item, kind) in known {
            let mut item = item.clone();
            if let Some(details) = &mut item.details {
                details.contents.clear();
                if let (Role::Door, Ok(door @ 1..)) =
                    (kind.role, u8::try_from(details.door_or_depot_id))
                {
                    ground.doors.push((door, tile.position));
                }
            }
            items.push(item);
        }
        items
    }

    fn place(&mut self, position: Position, reference: u32) -> Result<(), OtbmError> {
        let next = index(self.map.chunks.len())?;
        let chunk = *self
            .map
            .chunk_index
            .entry(chunk_key(position))
            .or_insert(next);
        if chunk == next {
            self.map.chunks.push([NO_TILE; CHUNK_TILES]);
        }
        let slot = self
            .map
            .chunks
            .get_mut(chunk as usize)
            .and_then(|chunk| chunk.get_mut(slot_in_chunk(position)))
            .ok_or(OtbmError::TooLarge)?;
        if *slot == NO_TILE {
            self.map.tile_count += 1;
        }
        *slot = reference;
        Ok(())
    }

    fn pack(&mut self, item: &RawItem) -> Result<PackedItem, OtbmError> {
        let Some(raw) = &item.details else {
            return Ok(PackedItem(u32::from(item.type_id)));
        };
        let contents = self
            .known(&raw.contents)
            .map(|inner| self.pack(inner))
            .collect::<Result<Box<[_]>, _>>()?;
        self.map.unknown_items += raw.contents.len() - contents.len();
        let details = ItemDetails {
            type_id: item.type_id,
            amount: raw.amount,
            action_id: raw.action_id,
            unique_id: raw.unique_id,
            door_or_depot_id: raw.door_or_depot_id,
            destination: raw.destination,
            text: (!raw.text.is_empty()).then(|| raw.text.as_str().into()),
            contents,
        };

        let stored = &mut self.map.details;
        let entry = self.known_details.entry(
            hash_of(&details),
            |&known| stored.get(known as usize) == Some(&details),
            |&known| stored.get(known as usize).map_or(0, hash_of),
        );
        let known = match entry {
            Entry::Occupied(entry) => *entry.get(),
            Entry::Vacant(entry) => {
                let new = index(stored.len())?;
                entry.insert(new);
                stored.push(details);
                new
            }
        };
        if known & PackedItem::DETAILED != 0 {
            return Err(OtbmError::TooLarge);
        }
        Ok(PackedItem(known | PackedItem::DETAILED))
    }

    fn intern_content(
        &mut self,
        packed: &[PackedItem],
        traits: TileTraits,
        house_id: u32,
        flags: u32,
    ) -> Result<u32, OtbmError> {
        let BaseMap {
            contents, items, ..
        } = &mut self.map;
        let key_of = |reference: u32| {
            let content = contents.get(reference as usize)?;
            let first = content.first_item as usize;
            let stack = items.get(first..first + usize::from(content.item_count))?;
            Some((stack, content.house_id, content.flags))
        };
        let key = (packed, house_id, flags);
        let entry = self.known_contents.entry(
            hash_of(&key),
            |&known| key_of(known) == Some(key),
            |&known| key_of(known).map_or(0, |key| hash_of(&key)),
        );
        match entry {
            Entry::Occupied(entry) => Ok(*entry.get()),
            Entry::Vacant(entry) => {
                let new = index(contents.len())?;
                entry.insert(new);
                contents.push(TileContent {
                    first_item: index(items.len())?,
                    house_id,
                    flags,
                    item_count: u16::try_from(packed.len()).map_err(|_| OtbmError::TooLarge)?,
                    traits,
                });
                items.extend_from_slice(packed);
                Ok(new)
            }
        }
    }
}

fn index(value: usize) -> Result<u32, OtbmError> {
    u32::try_from(value).map_err(|_| OtbmError::TooLarge)
}

fn hash_of(value: &impl Hash) -> u64 {
    let mut hasher = FxHasher::default();
    value.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// These exist in the hundreds of thousands: a new field here must be a choice.
    #[test]
    fn numerous_types_stay_small() {
        assert_eq!(size_of::<PackedItem>(), 4);
        assert_eq!(size_of::<TileContent>(), 16);
        assert!(size_of::<ItemDetails>() <= 56);
    }
}
