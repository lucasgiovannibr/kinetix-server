// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Builds small OTBM files by hand, and checks the real map when it is available.
#![allow(clippy::unwrap_used)]

use std::fs::File;

use kinetix_core::Position;
use kinetix_data::items::{FloorChange, ItemType, ItemTypes, Layer};
use kinetix_data::map::{BaseMap, Item, MapBuilder};
use kinetix_data::otbm::{self, MapVisitor, OtbmError, RawItem, RawTile};
use proptest::prelude::*;

fn types() -> ItemTypes {
    let mut types = ItemTypes::default();
    let of = |layer| ItemType {
        layer,
        ..ItemType::default()
    };
    for id in [1, 255, 3031] {
        types.insert(id, of(Layer::Loose));
    }
    types.insert(10_000, of(Layer::Ground));
    types.insert(10_001, of(Layer::Ground));
    types.insert(20, of(Layer::Top));
    types.insert(21, of(Layer::Border));
    types.insert(
        22,
        ItemType {
            floor_change: Some(FloorChange::Down),
            blocks: true,
            ..of(Layer::Bottom)
        },
    );
    types
}

fn load(file: &[u8]) -> Result<BaseMap, OtbmError> {
    BaseMap::load(file, &types())
}

/// Writes a node; `body` is escaped, `children` are already encoded.
fn node(kind: u8, body: &[u8], children: &[Vec<u8>]) -> Vec<u8> {
    let mut out = vec![0xFE, kind];
    for &byte in body {
        if byte >= 0xFD {
            out.push(0xFD);
        }
        out.push(byte);
    }
    out.extend(children.concat());
    out.push(0xFF);
    out
}

fn map_file(areas: &[Vec<u8>]) -> Vec<u8> {
    let mut root = Vec::new();
    root.extend(4u32.to_le_bytes());
    root.extend(100u16.to_le_bytes());
    root.extend(200u16.to_le_bytes());
    root.extend(3u32.to_le_bytes());
    root.extend(57u32.to_le_bytes());
    let data = node(2, &[], areas);
    let mut file = b"OTBM".to_vec();
    file.extend(node(0, &root, &[data]));
    file
}

/// An area starting at (1000, 0xFDFE, 7): the row needs escaping.
fn area(tiles: &[Vec<u8>]) -> Vec<u8> {
    node(4, &[0xE8, 0x03, 0xFE, 0xFD, 7], tiles)
}

fn at(dx: u16, dy: u16) -> Position {
    Position::new(1000 + dx, 0xFDFE + dy, 7)
}

#[test]
fn reads_plain_tiles_and_shares_equal_contents() {
    let grass = |x| node(5, &[x, 0, 9, 0x10, 0x27], &[]);
    let map = load(&map_file(&[area(&[grass(0), grass(1), grass(255)])])).unwrap();

    assert_eq!(map.tile_count(), 3);
    assert_eq!(map.distinct_tile_count(), 1);
    assert_eq!((map.header.width, map.header.height), (100, 200));
    let types: Vec<_> = map
        .tile(at(255, 0))
        .unwrap()
        .items()
        .map(|i| i.type_id)
        .collect();
    assert_eq!(types, [10_000]);
    assert!(map.tile(at(2, 0)).is_none());
    assert!(map.tile(Position::new(0, 0, 0)).is_none());
}

#[test]
fn a_second_file_lies_over_the_first() {
    let plain = |x, ground: u16| {
        let [low, high] = ground.to_le_bytes();
        node(5, &[x, 0, 9, low, high], &[])
    };
    // Two tiles of house 7, of which only the first one is replaced.
    let home = |x| node(14, &[x, 0, 7, 0, 0, 0, 9, 0x10, 0x27], &[]);
    let types = types();
    let mut builder = MapBuilder::new(&types);
    let first = map_file(&[area(&[plain(0, 10_000), home(1), home(2)])]);
    let second = map_file(&[area(&[plain(1, 10_001), plain(9, 10_001)])]);
    builder.read(&*first).unwrap();
    builder.read(&*second).unwrap();
    let map = builder.finish();
    let ground = |x| {
        let mut items = map.tile(at(x, 0)).unwrap().items();
        items.next().unwrap().type_id
    };
    assert_eq!([0, 1, 2, 9].map(ground), [10_000, 10_001, 10_000, 10_001]);
    assert_eq!(map.tile_count(), 4);
    assert_eq!(map.house(7).unwrap().tiles, [at(2, 0)]);
}

#[test]
fn reads_flags_details_containers_and_zones() {
    let coin = node(6, &[0xD7, 0x0B, 15, 100], &[]);
    let chest = node(6, &[0xFF, 0x00, 4, 0xFE, 0xFF, 5, 1, 0], &[coin]);
    let teleport = node(6, &[1, 0, 8, 1, 0, 2, 0, 3, 6, 2, 0, b'h', b'i'], &[]);
    let zone = node(19, &[2, 0, 5, 0, 6, 0], &[]);
    let tile = node(5, &[3, 4, 3, 1, 0, 0, 0], &[chest, teleport, zone]);
    let map = load(&map_file(&[area(&[tile])])).unwrap();

    let tile = map.tile(at(3, 4)).unwrap();
    assert_eq!((tile.house_id(), tile.flags()), (None, 1));
    // Loose items show the latest first.
    let items: Vec<_> = tile.items().collect();
    let chest = items[1];
    let details = chest.details.unwrap();
    assert_eq!(
        (chest.type_id, details.action_id, details.unique_id),
        (255, 0xFFFE, 1)
    );
    let coin = chest.contents().next().unwrap();
    assert_eq!((coin.type_id, coin.details.unwrap().amount), (3031, 100));
    let teleport = items[0].details.unwrap();
    assert_eq!(teleport.destination, Some(Position::new(1, 2, 3)));
    assert_eq!(teleport.text.as_deref(), Some("hi"));
    assert_eq!(map.zones, [(at(3, 4), 5), (at(3, 4), 6)]);
}

#[test]
fn a_house_starts_without_loose_items() {
    let ground = node(6, &10_000_u16.to_le_bytes(), &[]);
    let coin = node(6, &[0xD7, 0x0B, 15, 100], &[]);
    let tile = node(14, &[3, 4, 9, 0, 0, 0, 3, 1, 0, 0, 0], &[ground, coin]);
    let map = load(&map_file(&[area(&[tile])])).unwrap();

    let tile = map.tile(at(3, 4)).unwrap();
    assert_eq!((tile.house_id(), tile.flags()), (Some(9), 1));
    let types: Vec<_> = tile.items().map(|item| item.type_id).collect();
    assert_eq!(types, [10_000]);
    let house = map.house(9).unwrap();
    assert_eq!(house.tiles, [at(3, 4)]);
    assert!(house.doors.is_empty() && map.house(8).is_none());
}

#[test]
fn stacks_follow_the_order_the_client_shows() {
    let plain = |id: u16| node(6, &id.to_le_bytes(), &[]);
    let stack = [1, 10_000, 20, 255, 21, 999, 10_001, 22].map(plain);
    let map = load(&map_file(&[area(&[node(5, &[0, 0], &stack)])])).unwrap();

    let tile = map.tile(at(0, 0)).unwrap();
    let shown: Vec<_> = tile.items().map(|item| item.type_id).collect();
    assert_eq!(shown, [10_001, 21, 22, 20, 255, 1]);
    assert_eq!(map.unknown_items, 1);
    let traits = tile.traits();
    assert!(traits.has_ground() && traits.blocks() && !traits.climbable());
    assert_eq!(traits.floor_change, Some(FloorChange::Down));
}

#[test]
fn refuses_what_it_does_not_understand() {
    let bad_attribute = node(5, &[0, 0, 200], &[]);
    let error = load(&map_file(&[area(&[bad_attribute])])).unwrap_err();
    assert!(matches!(error, OtbmError::UnknownAttribute { id: 200, .. }));

    let outside = node(4, &[0, 0, 0xFE, 0xFF, 7], &[node(5, &[0, 9], &[])]);
    let error = load(&map_file(&[outside])).unwrap_err();
    assert!(matches!(error, OtbmError::OutsideWorld { .. }));

    assert!(matches!(load(b"PNG!....").unwrap_err(), OtbmError::NotOtbm));
}

#[test]
fn a_file_cut_anywhere_is_an_error() {
    let file = map_file(&[area(&[node(5, &[0, 0, 9, 1, 0], &[])])]);
    for length in 0..file.len() {
        assert!(load(&file[..length]).is_err(), "cut at byte {length}");
    }
}

proptest! {
    #[test]
    fn random_bytes_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..400)) {
        let mut file = b"OTBM".to_vec();
        file.extend(bytes);
        let _ = load(&file);
    }
}

/// Compares every tile of the file with what the compact map returns.
struct Compare<'a> {
    types: &'a ItemTypes,
    map: &'a BaseMap,
    tiles: usize,
    items: usize,
}

impl<'a> Compare<'a> {
    fn known<'r>(&self, items: &'r [RawItem]) -> impl Iterator<Item = &'r RawItem> + use<'r, 'a> {
        let types = self.types;
        items
            .iter()
            .filter(|item| types.get(item.type_id).is_some())
    }

    fn layer(&self, item: &RawItem) -> Layer {
        self.types.get(item.type_id).unwrap().layer
    }

    fn check(&mut self, raw: &RawItem, item: Item<'_>) {
        self.items += 1;
        assert_eq!(raw.type_id, item.type_id);
        let Some(expected) = &raw.details else {
            assert!(item.details.is_none());
            return;
        };
        let found = item.details.unwrap();
        assert_eq!(expected.amount, found.amount);
        assert_eq!(expected.action_id, found.action_id);
        assert_eq!(expected.unique_id, found.unique_id);
        assert_eq!(expected.door_or_depot_id, found.door_or_depot_id);
        assert_eq!(expected.destination, found.destination);
        assert_eq!(expected.text, found.text.as_deref().unwrap_or_default());
        let known: Vec<_> = self.known(&expected.contents).collect();
        assert_eq!(known.len(), item.contents().count());
        for (raw, item) in known.into_iter().zip(item.contents()) {
            self.check(raw, item);
        }
    }
}

impl MapVisitor for Compare<'_> {
    fn tile(&mut self, raw: &RawTile) -> Result<(), OtbmError> {
        // Written independently from the loader: layer by layer.
        let mut expected = Vec::new();
        expected.extend(
            self.known(&raw.items)
                .filter(|item| self.layer(item) == Layer::Ground)
                .last(),
        );
        for layer in [Layer::Border, Layer::Bottom, Layer::Top] {
            expected.extend(
                self.known(&raw.items)
                    .filter(|item| self.layer(item) == layer),
            );
        }
        let loose: Vec<_> = self
            .known(&raw.items)
            .filter(|item| self.layer(item) == Layer::Loose)
            .collect();
        expected.extend(loose.into_iter().rev());
        if expected.is_empty() {
            return Ok(());
        }
        self.tiles += 1;
        let tile = self.map.tile(raw.position).unwrap();
        assert_eq!(raw.flags, tile.flags());
        assert_eq!(raw.house_id, tile.house_id().unwrap_or(0));
        if raw.house_id != 0 {
            // Loose items are left out there.
            assert!(tile.items().count() <= expected.len());
            return Ok(());
        }
        assert_eq!(expected.len(), tile.items().count());
        for (raw, item) in expected.into_iter().zip(tile.items()) {
            self.check(raw, item);
        }
        Ok(())
    }
}

/// Run with `KINETIX_TEST_MAP=<file.otbm> KINETIX_TEST_ITEMS=<items folder> cargo test --release -p kinetix-data -- --ignored`.
#[test]
#[ignore = "needs a real map file"]
fn the_real_map_survives_compaction() {
    let path = std::env::var_os("KINETIX_TEST_MAP").expect("set KINETIX_TEST_MAP");
    let folder = std::env::var_os("KINETIX_TEST_ITEMS").expect("set KINETIX_TEST_ITEMS");
    let folder = std::path::PathBuf::from(folder);
    let appearances = std::fs::read(folder.join("appearances.dat")).unwrap();
    let mut types = ItemTypes::from_appearances(&appearances).unwrap();
    types
        .apply_xml(&std::fs::read(folder.join("items.xml")).unwrap())
        .unwrap();
    let map = BaseMap::load(File::open(&path).unwrap(), &types).unwrap();
    let mut compare = Compare {
        types: &types,
        map: &map,
        tiles: 0,
        items: 0,
    };
    otbm::read(File::open(&path).unwrap(), &mut compare).unwrap();
    assert_eq!(compare.tiles, map.tile_count());
    println!(
        "{} tiles and {} items match; {} unknown items left out; {} item types",
        compare.tiles,
        compare.items,
        map.unknown_items,
        types.count()
    );
}
