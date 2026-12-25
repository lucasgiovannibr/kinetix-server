// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The scripts of Canary on the real map. Needs its folder:
//!
//! `KINETIX_CANARY=<folder> cargo test --release -p kinetix-lua --test datapack -- --ignored`
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use std::{env, fs, fs::File, path::PathBuf};

use common::{Game, own_scripts};
use kinetix_core::{Attribute, Data, Position};
use kinetix_data::{items::ItemTypes, map::BaseMap};
use kinetix_game::{UseOn, World};
use kinetix_lua::Folders;

const ITSELF: UseOn = UseOn::Itself { window: 0 };
const BACKPACK: u32 = 2854;

/// Position of the first door of a type with nothing special about it.
fn plain_door(game: &Game, type_id: u16) -> Position {
    let world = game.world.borrow();
    let mut places = (32_000..33_200)
        .flat_map(|x| (31_600..32_400).map(move |y| Position::new(x, y, 7)))
        .filter(|&at| world.marks_at(at).any(|marks| marks.type_id == type_id));
    places.next().unwrap()
}

#[test]
#[ignore = "needs the folder of Canary"]
fn levers_chests_and_doors_of_canary_work() {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let map = canary.join("data-otservbr-global/world/otservbr.otbm");

    for with_own_doors in [false, true] {
        let mut world = World::new(
            BaseMap::load(File::open(&map).unwrap(), &types).unwrap(),
            types.clone(),
        );
        world.number_items_from(1_000);
        let mut game = Game::new(world, Position::new(32_369, 32_241, 7));
        let nothing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nothing");
        fs::create_dir_all(nothing.join("scripts")).unwrap();
        let folders = Folders {
            kinetix: if with_own_doors {
                own_scripts()
            } else {
                nothing
            },
            canary: Some(canary.clone()),
            festivals: false,
        };
        let report = game.engine.load(&folders).unwrap();
        assert!(report.broken.len() < 5, "{:#?}", report.broken);
        assert!(report.ready > 900, "{}", report.ready);
        game.engine.startup(game.now);
        game.run(&format!("assert(world.players()[1]:give({BACKPACK}))"));
        game.told();

        dawnport_lever(&mut game);
        sewer_lever(&mut game);
        chest(&mut game);
        door(&mut game);
    }
}

fn dawnport_lever(game: &mut Game) {
    let (lever, bridge) = (
        Position::new(32_107, 31_901, 7),
        Position::new(32_106, 31_903, 7),
    );
    game.place(Position::new(32_107, 31_902, 7));
    assert!(game.types_at(bridge).contains(&4_598));
    game.use_at(lever, 9_125, ITSELF);
    assert!(game.types_at(bridge).contains(&5_769), "the bridge is up");
    assert!(game.types_at(lever).contains(&21_290));
    game.wait(8_000);
    game.use_at(lever, 9_125, ITSELF);
    assert!(game.types_at(bridge).contains(&4_598), "and down again");
}

fn sewer_lever(game: &mut Game) {
    let lever = Position::new(32_098, 32_204, 8);
    let bridge = Position::new(32_100, 32_205, 8);
    let start = game.types_at(bridge);
    game.place(Position::new(32_098, 32_205, 8));
    let (left, right) = (2_772, 2_773);
    let first = if game.types_at(lever).contains(&left) {
        left
    } else {
        right
    };
    game.use_at(lever, first, ITSELF);
    assert_ne!(game.types_at(bridge), start);
    game.use_at(lever, left + right - first, ITSELF);
    assert_eq!(game.types_at(bridge)[0], start[0]);
}

/// A chest with a bag, a key and cookies; it gives them once.
fn chest(game: &mut Game) {
    let (key, cookie) = (2_970, 3_598);
    let chest = Position::new(32_648, 31_905, 3);
    let beside = (0..9).map(|n| Position::new(chest.x + n % 3 - 1, chest.y + n / 3 - 1, 3));
    let free = |&at: &Position| {
        let world = game.world.borrow();
        world.traits(at).has_ground() && !world.traits(at).blocks()
    };
    let mut beside = beside;
    let beside = beside.find(free).unwrap();
    game.place(beside);
    game.told();
    game.use_at(chest, 2_472, ITSELF);
    let told = game.told();
    assert!(told[0].starts_with("You have found a bag"), "{told:?}");
    game.use_at(chest, 2_472, ITSELF);
    assert_eq!(game.told(), ["The chest is empty."]);
    let world = game.world.borrow();
    assert_eq!(world.count_carried(game.player, cookie, None), 27);
    assert_eq!(world.count_carried(game.player, key, None), 1);
    let player = world.creature(game.player).unwrap().player().unwrap();
    let mut done = player.data.names("storage.");
    assert!(done.any(|name| player.data.get(name) == Some(&Data::Whole(1))));
}

fn door(game: &mut Game) {
    let at = plain_door(game, 1_629);
    game.place(at);
    let mark = |game: &Game, id: i64| {
        let mut world = game.world.borrow_mut();
        let index = usize::from(game_index(&world, at, 1_629));
        let door = world.point_at(at, index).unwrap();
        let door = world.hold(&door).unwrap();
        world.set_attribute(door, "action_id", Some(Attribute::Number(id)));
    };
    mark(game, 1_001);
    game.told();
    game.use_at(at, 1_629, ITSELF);
    assert_eq!(game.told(), ["It is locked."]);
    mark(game, 0);
    game.use_at(at, 1_629, ITSELF);
    assert!(game.types_at(at).contains(&1_630), "open");
    game.use_at(at, 1_630, ITSELF);
    assert!(game.types_at(at).contains(&1_629), "closed");
    assert_ne!(game.position(), at, "with no one inside");
}

fn game_index(world: &World, at: Position, type_id: u16) -> u8 {
    let index = world
        .marks_at(at)
        .position(|marks| marks.type_id == type_id);
    u8::try_from(index.unwrap()).unwrap()
}

/// Not a test: lists what the scripts of Canary still ask for.
#[test]
#[ignore = "needs the folder of Canary"]
fn what_scripts_wait_for() {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let world = World::new(BaseMap::default(), types);
    let game = Game::new(world, Position::new(32_369, 32_241, 7));
    let folders = Folders {
        kinetix: own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    let report = game.engine.load(&folders).unwrap();
    for reason in report.broken.iter().chain(&report.waiting) {
        println!("{reason}");
    }
    println!("{:?}\n{:?}", report.missing, report.unheard);
}
