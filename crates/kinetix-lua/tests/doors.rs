// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The doors of the server's own scripts.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use common::{Game, own_scripts};
use kinetix_core::{Attribute, Attributes, Position, Spot};
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use kinetix_game::{UseOn, World};
use kinetix_lua::Folders;

const GRASS: u16 = 100;
const BACKPACK: u16 = 101;
const STONE: u16 = 102;
const KEY: u16 = 2970;
// Rows of data/lib/doors.lua.
const PLAIN: (u16, u16) = (1638, 1639);
const LOCK: (u16, u16, u16) = (1629, 1630, 1628);
const QUEST: u16 = 1642;
const LEVEL: u16 = 1646;

const ITSELF: UseOn = UseOn::Itself { window: 0 };

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

const DOOR: (u16, u16) = (3, 3);

/// A field with a door of a type and a mark at `DOOR`; the player is north of it.
fn game(door: u16, action_id: u16) -> Game {
    let loose = ItemType::default();
    let mut types = ItemTypes::default();
    types.insert(
        GRASS,
        ItemType {
            layer: Layer::Ground,
            ground_speed: 150,
            ..loose
        },
    );
    let carried = ItemType {
        takeable: true,
        ..loose
    };
    types.insert(BACKPACK, carried);
    types.insert(STONE, carried);
    types.insert(
        KEY,
        ItemType {
            aimed: true,
            ..carried
        },
    );
    let closed = [PLAIN.0, LOCK.0, LOCK.2, QUEST, LEVEL];
    for id in 1600..1700 {
        types.insert(
            id,
            ItemType {
                layer: Layer::Bottom,
                fixed: true,
                blocks: closed.contains(&id),
                ..loose
            },
        );
    }
    let ground = RawItem {
        type_id: GRASS,
        details: None,
    };
    let tiles: Vec<_> = (0..49)
        .map(|n| {
            let position = at(n % 7, n / 7);
            let mut items = vec![ground.clone()];
            if position == at(DOOR.0, DOOR.1) {
                items.push(RawItem {
                    type_id: door,
                    details: Some(Box::new(RawDetails {
                        action_id,
                        ..RawDetails::default()
                    })),
                });
            }
            RawTile {
                position,
                items,
                ..RawTile::default()
            }
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    let game = Game::new(world, at(3, 2));
    let report = game.load(&Folders {
        kinetix: own_scripts(),
        canary: None,
        festivals: false,
    });
    assert!(report.ready > 5 && report.waiting.is_empty());
    game
}

fn door_of(game: &Game) -> u16 {
    game.types_at(at(3, 3))[1]
}

#[test]
fn a_plain_door_opens_and_closes() {
    let mut game = game(PLAIN.0, 0);
    game.use_at(at(3, 3), PLAIN.0, ITSELF);
    assert_eq!(door_of(&game), PLAIN.1);
    game.use_at(at(3, 3), PLAIN.1, ITSELF);
    assert_eq!(door_of(&game), PLAIN.0);
}

#[test]
fn closing_moves_aside_who_and_what_is_in_the_way() {
    let mut game = game(PLAIN.0, 0);
    game.use_at(at(3, 3), PLAIN.0, ITSELF);
    game.run("assert(world.create(102, 1, world.position(103, 103, 7)))");
    game.place(at(3, 3));
    game.use_at(at(3, 3), PLAIN.1, ITSELF);
    assert_eq!(door_of(&game), PLAIN.0);
    assert_eq!(game.position(), at(4, 3));
    assert_eq!(game.types_at(at(4, 3)), [GRASS, STONE], "nothing is lost");
}

#[test]
fn a_locked_door_needs_its_own_key() {
    let mut game = game(LOCK.2, 3_001);
    game.use_at(at(3, 3), LOCK.2, ITSELF);
    assert_eq!(door_of(&game), LOCK.2);
    assert_eq!(game.told(), ["It is locked."]);

    let key = |game: &Game, x: u16, mark: i64| {
        let mut world = game.world.borrow_mut();
        let key = world.create_item(KEY, 1).unwrap();
        world.set_attribute(key, Attributes::ACTION_ID, Some(Attribute::Number(mark)));
        world.lay_down(at(x, 2), key).unwrap();
    };
    let on_door = |type_id| UseOn::Thing {
        spot: Spot::Tile(at(3, 3)),
        stack: 1,
        type_id,
    };
    key(&game, 2, 3_002);
    game.use_at(at(2, 2), KEY, on_door(LOCK.2));
    assert_eq!(door_of(&game), LOCK.2);
    assert_eq!(game.told(), ["The key does not match."]);

    key(&game, 4, 3_001);
    game.use_at(at(4, 2), KEY, on_door(LOCK.2));
    assert_eq!(door_of(&game), LOCK.1, "the right key opens it");
    game.use_at(at(4, 2), KEY, on_door(LOCK.1));
    assert_eq!(door_of(&game), LOCK.2, "and locks it again");
    assert_eq!(game.told(), Vec::<String>::new());
}

#[test]
fn a_level_door_lets_one_through_and_closes_behind() {
    let mut game = game(LEVEL, 1_021);
    game.use_at(at(3, 3), LEVEL, ITSELF);
    assert_eq!((door_of(&game), game.position()), (LEVEL, at(3, 2)));
    assert_eq!(game.told(), ["Only the worthy may pass."]);

    let id = game.player;
    let mut world = game.world.borrow_mut();
    world.creature_mut(id).unwrap().player_mut().unwrap().level = 21;
    drop(world);
    game.use_at(at(3, 3), LEVEL, ITSELF);
    assert_ne!(door_of(&game), LEVEL);
    assert_eq!(game.position(), at(3, 3));
    game.place(at(3, 4));
    assert_eq!(door_of(&game), LEVEL);
}

#[test]
fn a_quest_door_asks_for_the_quest() {
    let mut game = game(QUEST, 5_050);
    game.use_at(at(3, 3), QUEST, ITSELF);
    assert_eq!(door_of(&game), QUEST);
    assert_eq!(game.told().len(), 1);
    game.run("world.players()[1]:set_data('storage.5050', 1)");
    game.use_at(at(3, 3), QUEST, ITSELF);
    assert_eq!(game.position(), at(3, 3));

    // Someone else cannot walk in while it is open.
    game.run("world.players()[1]:set_data('storage.5050', nil)");
    game.place(at(3, 4));
    assert_eq!(door_of(&game), QUEST);
}
