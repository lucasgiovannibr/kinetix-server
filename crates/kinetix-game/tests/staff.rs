// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the staff does and the players do not notice.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Attribute, Attributes, Direction, Position};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, Demand, GameEvent, Gate, Player, Silence, World,
};

const GRASS: u16 = 1;
const COIN: u16 = 2;
const HOUSE: u32 = 3;

fn at(x: u16) -> Position {
    Position::new(100 + x, 100, 7)
}

fn world() -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(GRASS, ground);
    let coin = ItemType {
        takeable: true,
        extra: Extra::Count,
        ..ItemType::default()
    };
    types.insert(COIN, coin);
    let raw = |type_id| RawItem {
        type_id,
        details: None,
    };
    let tiles: Vec<_> = (0..8)
        .map(|x| RawTile {
            position: at(x),
            items: match x {
                // The map has a coin of its own here.
                6 => vec![raw(GRASS), raw(COIN)],
                _ => vec![raw(GRASS)],
            },
            house_id: if x == 7 { HOUSE } else { 0 },
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.set_epoch(1_000);
    world
}

fn player(world: &mut World, name: &str, rank: u8, x: u16) -> CreatureId {
    let mut player = Player::default();
    player.character = u32::from(x) + 1;
    player.rank = rank;
    player.level = 20;
    let mut creature = Creature::new(name, at(x), 100);
    creature.speed = 200;
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

#[test]
fn who_hides_is_there_only_for_the_staff() {
    let mut world = world();
    let keeper = player(&mut world, "Keeper", 4, 0);
    let other = player(&mut world, "Other Keeper", 4, 1);
    let guest = player(&mut world, "Guest", 1, 2);
    // Not everyone may.
    world.hide(guest, true);
    assert!(!world.is_hidden(guest));

    world.attack(guest, None);
    world.follow(guest, Some(keeper));
    world.take_events();
    world.hide(keeper, true);
    assert!(world.hides_from(keeper, guest));
    assert!(!world.hides_from(keeper, other) && !world.hides_from(keeper, keeper));
    let events = world.take_events();
    let hidden = |event: &GameEvent| matches!(event, GameEvent::Hidden { id, .. } if *id == keeper);
    let lost = |event: &GameEvent| matches!(event, GameEvent::TargetLost { id } if *id == guest);
    assert!(events.iter().any(hidden));
    assert!(events.iter().any(lost), "nobody follows what is not seen");

    world.hide(keeper, false);
    assert!(!world.hides_from(keeper, guest));
}

#[test]
fn who_is_hidden_is_in_nobodys_way_and_last_on_the_tile() {
    let mut world = world();
    // Where players stop each other.
    world.realm = kinetix_game::Realm::RetroOpen;
    let keeper = player(&mut world, "Keeper", 4, 1);
    let guest = player(&mut world, "Guest", 1, 0);
    world.follow_path(guest, [Direction::East], 1_000);
    assert_eq!(world.creature(guest).unwrap().position(), at(0), "taken");

    world.hide(keeper, true);
    world.follow_path(guest, [Direction::East], 5_000);
    assert_eq!(world.creature(guest).unwrap().position(), at(1));
    // Whoever does not see it counts the same.
    assert_eq!(world.stack_index(guest), Some(1));
    assert_eq!(world.stack_index(keeper), Some(2));

    // And it walks through others.
    player(&mut world, "Third", 1, 2);
    world.follow_path(keeper, [Direction::East], 10_000);
    assert_eq!(world.creature(keeper).unwrap().position(), at(2));
    assert_eq!(world.stack_index(keeper), Some(2));
}

#[test]
fn a_silence_lasts_what_it_should_and_spares_the_staff() {
    let mut world = world();
    let keeper = player(&mut world, "Keeper", 4, 0);
    let guest = player(&mut world, "Guest", 1, 1);
    assert!(!world.silence(keeper, Silence::Everywhere, 60));
    assert!(world.silence(guest, Silence::Everywhere, 60));
    assert_eq!(world.silent_for(guest, Silence::Everywhere), 60);
    assert_eq!(world.silent_for(guest, Silence::Help), 0);
    world.set_time(59_000);
    assert_eq!(world.silent_for(guest, Silence::Everywhere), 1);
    world.set_time(60_000);
    assert_eq!(world.silent_for(guest, Silence::Everywhere), 0);
    world.silence(guest, Silence::Help, 60);
    world.silence(guest, Silence::Help, 0);
    assert_eq!(world.silent_for(guest, Silence::Help), 0);
}

#[test]
fn cleaning_takes_only_what_players_left_outside() {
    let mut world = world();
    for x in [3, 4, 6, 7] {
        let item = world.create_item(COIN, 5).unwrap();
        world.lay_down(at(x), item).unwrap();
    }
    let marked = world.create_item(COIN, 1).unwrap();
    let number = Some(Attribute::Number(1_000));
    assert!(world.set_attribute(marked, Attributes::ACTION_ID, number));
    world.lay_down(at(5), marked).unwrap();
    let count = |world: &World, x| world.stack(at(x)).unwrap().count();
    let before = [5, 6, 7].map(|x| count(&world, x));
    assert_eq!(world.clean_map(), 2);
    assert_eq!([3, 4].map(|x| count(&world, x)), [1, 1]);
    assert_eq!([5, 6, 7].map(|x| count(&world, x)), before);
    assert_eq!(world.clean_map(), 0);
}

#[test]
fn a_closed_world_is_only_for_the_staff() {
    let mut world = world();
    assert_eq!(world.why_shut(1), None);
    world.set_gate(Gate::Closed);
    world.set_gate(Gate::Closed);
    assert!(world.why_shut(1).is_some() && world.why_shut(3).is_some());
    assert_eq!(world.why_shut(4), None);
    assert_eq!(world.take_demands(), [Demand::Close], "asked once");
    world.set_gate(Gate::Open);
    assert_eq!(world.why_shut(1), None);
    assert!(world.take_demands().is_empty());
}
