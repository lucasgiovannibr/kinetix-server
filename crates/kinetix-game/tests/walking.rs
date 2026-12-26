// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Walks creatures over small hand-made maps.
#![allow(clippy::unwrap_used)]

use kinetix_core::{Direction, Position};
use kinetix_data::{
    items::{FloorChange, ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use kinetix_game::{Creature, CreatureId, CreatureKind, GameEvent, World, step_duration};

const GRASS: u16 = 1;
const WALL: u16 = 2;
const HOLE: u16 = 3;
const STAIRS_NORTH: u16 = 4;
const CRATE: u16 = 5;
const TELEPORT: u16 = 6;
const STAIRS_WIDE: u16 = 7;

const SPEED: u16 = 110;

fn types() -> ItemTypes {
    let loose = ItemType::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..loose
    };
    let stairs = |change| ItemType {
        floor_change: Some(change),
        ..ground
    };
    let mut types = ItemTypes::default();
    types.insert(GRASS, ground);
    types.insert(
        WALL,
        ItemType {
            blocks: true,
            fixed: true,
            layer: Layer::Bottom,
            ..loose
        },
    );
    types.insert(HOLE, stairs(FloorChange::Down));
    types.insert(STAIRS_NORTH, stairs(FloorChange::North));
    types.insert(STAIRS_WIDE, stairs(FloorChange::SouthAlt));
    types.insert(
        CRATE,
        ItemType {
            blocks: true,
            raised: true,
            ..loose
        },
    );
    types.insert(TELEPORT, loose);
    types
}

fn at(x: u16, y: u16, z: u8) -> Position {
    Position::new(100 + x, 100 + y, z)
}

fn tile(position: Position, items: &[u16]) -> RawTile {
    let items = items.iter().map(|&type_id| RawItem {
        type_id,
        details: None,
    });
    RawTile {
        position,
        items: items.collect(),
        ..RawTile::default()
    }
}

/// Grass from (0, 0) to (4, 4) on a floor.
fn meadow(z: u8) -> impl Iterator<Item = RawTile> {
    (0..25).map(move |n| tile(at(n % 5, n / 5, z), &[GRASS]))
}

/// A world made of `tiles`, later ones replacing the earlier, and a walker.
fn world(tiles: impl IntoIterator<Item = RawTile>, start: Position) -> (World, CreatureId) {
    let types = types();
    let tiles: Vec<_> = tiles.into_iter().collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    let mut walker = Creature::new("Walker", start, 100);
    walker.speed = SPEED;
    let id = world.add_creature(walker);
    world.take_events();
    (world, id)
}

fn position(world: &World, id: CreatureId) -> Position {
    world.creature(id).unwrap().position()
}

#[test]
fn a_path_takes_the_time_each_step_costs() {
    let (mut world, id) = world(meadow(7), at(0, 0, 7));
    let straight = step_duration(SPEED, 150);
    world.follow_path(
        id,
        [Direction::East, Direction::SouthEast, Direction::South],
        1_000,
    );
    assert_eq!(
        position(&world, id),
        at(1, 0, 7),
        "the first step is at once"
    );
    assert_eq!(world.next_due_at(), Some(1_000 + straight));

    while world.take_due(1_000 + straight - 1) {}
    assert_eq!(position(&world, id), at(1, 0, 7));
    while world.take_due(1_000 + straight) {}
    assert_eq!(position(&world, id), at(2, 1, 7));
    // A diagonal costs three straight steps.
    assert_eq!(world.next_due_at(), Some(1_000 + straight * 4));
    while world.take_due(1_000 + straight * 4) {}
    assert_eq!(position(&world, id), at(2, 2, 7));
    assert_eq!(world.next_due_at(), None);
    assert_eq!(world.creature(id).unwrap().direction(), Direction::South);
}

#[test]
fn asking_faster_does_not_walk_faster() {
    let (mut world, id) = world(meadow(7), at(0, 0, 7));
    for now in 0..step_duration(SPEED, 150) {
        world.follow_path(id, [Direction::East], now);
        while world.take_due(now) {}
    }
    assert_eq!(position(&world, id), at(1, 0, 7));
}

#[test]
fn walls_creatures_and_missing_ground_refuse_the_step() {
    let walls = [tile(at(1, 0, 7), &[GRASS, WALL])];
    let (mut world, id) = world(meadow(7).chain(walls), at(0, 0, 7));
    world.add_creature(Creature::new("Rat", at(0, 1, 7), 20));
    world.take_events();
    for direction in [Direction::East, Direction::South, Direction::North] {
        world.follow_path(id, [direction, Direction::SouthEast], 0);
        assert_eq!(position(&world, id), at(0, 0, 7));
        assert_eq!(
            world.take_events(),
            [GameEvent::Stopped { id, refused: true }]
        );
        assert_eq!(world.next_due_at(), None, "the rest of the path is dropped");
    }
}

#[test]
fn stopping_only_answers_a_walk_in_progress() {
    let (mut world, id) = world(meadow(7), at(0, 0, 7));
    world.stop_walking(id);
    assert!(world.take_events().is_empty());
    world.follow_path(id, [Direction::East, Direction::East], 0);
    world.take_events();
    world.stop_walking(id);
    assert_eq!(
        world.take_events(),
        [GameEvent::Stopped { id, refused: false }]
    );
    while world.take_due(u64::MAX) {}
    assert_eq!(position(&world, id), at(1, 0, 7));
}

#[test]
fn a_hole_drops_beside_the_stairs_that_lead_back() {
    let special = [
        tile(at(1, 1, 7), &[HOLE]),
        tile(at(1, 1, 8), &[STAIRS_NORTH]),
    ];
    let (mut world, id) = world(meadow(7).chain(meadow(8)).chain(special), at(0, 1, 7));
    world.follow_path(id, [Direction::East], 0);
    assert_eq!(position(&world, id), at(1, 2, 8));
    assert_eq!(
        world.take_events(),
        [GameEvent::Moved {
            id,
            from: at(0, 1, 7),
            index: 1,
            to: at(1, 2, 8),
        }]
    );
    // And back up: the stairs lead one tile north of themselves.
    world.follow_path(id, [Direction::North], 60_000);
    assert_eq!(position(&world, id), at(1, 0, 7));
    assert_eq!(world.creature(id).unwrap().direction(), Direction::North);
}

#[test]
fn wide_stairs_move_two_tiles_both_ways() {
    let special = [
        tile(at(1, 2, 7), &[HOLE]),
        tile(at(1, 1, 8), &[STAIRS_WIDE]),
    ];
    let (mut world, id) = world(meadow(7).chain(meadow(8)).chain(special), at(1, 3, 7));
    world.follow_path(id, [Direction::North], 0);
    assert_eq!(position(&world, id), at(1, 0, 8));
    world.follow_path(id, [Direction::South], 60_000);
    assert_eq!(position(&world, id), at(1, 3, 7));
}

#[test]
fn a_pile_of_three_reaches_the_floor_above_and_back() {
    let pile = tile(at(0, 0, 6), &[GRASS, CRATE, CRATE, CRATE]);
    let above = tile(at(1, 0, 5), &[GRASS]);
    let (mut world, id) = world(meadow(6).chain([pile, above]), at(0, 0, 6));
    world.follow_path(id, [Direction::East], 0);
    assert_eq!(position(&world, id), at(1, 0, 5));
    world.follow_path(id, [Direction::West], 60_000);
    assert_eq!(position(&world, id), at(0, 0, 6));

    let short = tile(at(0, 0, 6), &[GRASS, CRATE, CRATE]);
    let above = tile(at(1, 0, 5), &[GRASS]);
    let (mut world, id) = self::world(meadow(6).chain([short, above]), at(0, 0, 6));
    world.follow_path(id, [Direction::East], 0);
    assert_eq!(position(&world, id), at(1, 0, 6));
}

#[test]
fn teleports_work_and_a_loop_of_them_ends() {
    let teleport = |from, to| RawTile {
        position: from,
        items: vec![
            RawItem {
                type_id: GRASS,
                details: None,
            },
            RawItem {
                type_id: TELEPORT,
                details: Some(Box::new(RawDetails {
                    destination: Some(to),
                    ..RawDetails::default()
                })),
            },
        ],
        ..RawTile::default()
    };
    let special = [
        teleport(at(1, 0, 7), at(4, 4, 7)),
        teleport(at(0, 1, 7), at(3, 3, 7)),
        teleport(at(3, 3, 7), at(0, 1, 7)),
        teleport(at(1, 1, 7), Position::default()),
    ];
    let start = at(0, 0, 7);
    for (direction, expected) in [
        (Direction::East, vec![at(4, 4, 7)]),
        (Direction::South, vec![at(0, 1, 7), at(3, 3, 7)]),
        // Nowhere to go: the teleport is just a decoration.
        (Direction::SouthEast, vec![at(1, 1, 7)]),
    ] {
        let (mut world, id) = world(meadow(7).chain(special.clone()), start);
        world.follow_path(id, [direction], 0);
        assert!(expected.contains(&position(&world, id)));
    }
}

#[test]
fn entering_a_taken_place_lands_right_beside_it() {
    let (mut world, _) = world(meadow(7), at(2, 2, 7));
    let nowhere = Position::new(9, 9, 7);
    let newcomer = || Creature::new("New", Position::default(), 100);
    let id = world.enter(newcomer(), [nowhere, at(2, 2, 7)]).unwrap();
    let place = position(&world, id);
    assert_ne!(place, at(2, 2, 7));
    assert!(place.x.abs_diff(102) <= 1 && place.y.abs_diff(102) <= 1);
    assert!(world.enter(newcomer(), [nowhere]).is_none());
}

#[test]
fn a_crowd_makes_room_as_far_as_someone_could_walk() {
    // A wall parts the last column from the others.
    let wall = (0..5).map(|y| tile(at(3, y, 7), &[GRASS, WALL]));
    let (mut world, _) = world(meadow(7).chain(wall), at(0, 0, 7));
    let newcomer = || Creature::new("New", Position::default(), 100);
    let mut inside = 1;
    while let Some(id) = world.enter(newcomer(), [at(0, 0, 7)]) {
        assert!(position(&world, id).x < 103, "through the wall");
        inside += 1;
    }
    assert_eq!(inside, 3 * 5);
}

#[test]
fn faster_creatures_and_better_grounds_take_less_time() {
    // By hand: pace 278, so 539 ms, up to the next beat.
    assert_eq!(step_duration(110, 150), 550);
    assert!(step_duration(500, 150) < step_duration(110, 150));
    assert!(step_duration(110, 100) < step_duration(110, 150));
    assert_eq!(step_duration(110, 0), step_duration(110, 150));
    assert!(step_duration(1, u16::MAX) > 0 && step_duration(u16::MAX, 1) == 50);
}

#[test]
fn who_moves_stops_training() {
    let (mut world, _) = world(meadow(7), at(0, 0, 7));
    let mut creature = Creature::new("Trainee", at(2, 2, 7), 100);
    creature.kind = CreatureKind::Player(Box::default());
    let id = world.add_creature(creature);
    world.set_training(id, true);
    world.turn(id, Direction::East);
    assert!(world.is_training(id));
    world.teleport(id, at(3, 3, 7)).unwrap();
    assert!(!world.is_training(id));
}
