// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::{BTreeMap, HashSet};

use kinetix_core::{Attribute, Attributes, ItemPlace, StoredItem};
use kinetix_data::{
    items::{Extra, FloorChange, ItemTypes, Wear},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use proptest::prelude::*;

use super::*;
use crate::{CreatureKind, Player, Purpose, SortKey, Sorting, Trigger, UseOn};

const GRASS: u16 = 1;
const WALL: u16 = 2;
const HOLE: u16 = 3;
const COIN: u16 = 10;
const BAG: u16 = 11;
const BOW: u16 = 12;
const QUIVER: u16 = 13;
const ARROW: u16 = 14;
const SHIELD: u16 = 15;
const HELMET: u16 = 16;
const CRATE: u16 = 17;
const FIRE: u16 = 18;
const SWORD: u16 = 19;
const CORPSE: u16 = 20;
const BACKPACK: u8 = 3;

fn types() -> ItemTypes {
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    let light = ItemType {
        takeable: true,
        weight: 10,
        ..ItemType::default()
    };
    let holder = ItemType {
        extra: Extra::Container,
        capacity: 4,
        ..light
    };
    let mut types = ItemTypes::default();
    for (id, item) in [
        (GRASS, ground),
        (
            WALL,
            ItemType {
                blocks: true,
                blocks_sight: true,
                fixed: true,
                layer: Layer::Bottom,
                ..ItemType::default()
            },
        ),
        (
            HOLE,
            ItemType {
                floor_change: Some(FloorChange::Down),
                ..ground
            },
        ),
        (
            COIN,
            ItemType {
                extra: Extra::Count,
                ..light
            },
        ),
        (
            BAG,
            ItemType {
                wear: Some(Wear::Slot(BACKPACK)),
                ..holder
            },
        ),
        (
            BOW,
            ItemType {
                wear: Some(Wear::BothHands),
                weapon: Weapon::Distance,
                ..light
            },
        ),
        (
            QUIVER,
            ItemType {
                wear: Some(Wear::Slot(slot::RIGHT_HAND)),
                quiver: true,
                ..holder
            },
        ),
        (
            ARROW,
            ItemType {
                extra: Extra::Count,
                weapon: Weapon::Ammunition,
                ..light
            },
        ),
        (
            SHIELD,
            ItemType {
                wear: Some(Wear::Slot(slot::RIGHT_HAND)),
                weight: 5_000,
                ..light
            },
        ),
        (
            HELMET,
            ItemType {
                wear: Some(Wear::Slot(1)),
                ..light
            },
        ),
        (
            CRATE,
            ItemType {
                blocks: true,
                raised: true,
                ..ItemType::default()
            },
        ),
        (
            FIRE,
            ItemType {
                role: kinetix_data::items::Role::Trash,
                fixed: true,
                ..ItemType::default()
            },
        ),
        (
            CORPSE,
            ItemType {
                role: kinetix_data::items::Role::Corpse,
                takeable: false,
                ..holder
            },
        ),
        (
            SWORD,
            ItemType {
                wear: Some(Wear::Slot(slot::LEFT_HAND)),
                weapon: Weapon::Other,
                ..light
            },
        ),
    ] {
        types.insert(id, item);
    }
    types
}

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn pile(type_id: u16, amount: u16) -> RawItem {
    RawItem {
        type_id,
        details: Some(Box::new(RawDetails {
            amount,
            ..RawDetails::default()
        })),
    }
}

/// Two floors of 7 x 7 tiles, with `things` lying on the upper one.
fn world(things: impl IntoIterator<Item = (Position, RawItem)>) -> World {
    let mut tiles: Vec<_> = (0..98)
        .map(|n| RawTile {
            position: Position {
                z: if n < 49 { 7 } else { 8 },
                ..at(n % 7, n % 49 / 7)
            },
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    for (position, item) in things {
        let tile = tiles.iter_mut().find(|tile| tile.position == position);
        let items = &mut tile.unwrap().items;
        if item.type_id == HOLE {
            items.clear();
        }
        items.push(item);
    }
    let types = types();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    world
}

/// Uses something, with no script to answer.
fn open(
    world: &mut World,
    id: CreatureId,
    spot: Spot,
    stack: u8,
    type_id: u16,
    window: u8,
    now: u64,
) {
    let order = UseOrder {
        spot,
        stack,
        type_id,
        on: UseOn::Itself { window },
    };
    world.use_item(id, order, now);
    answer(world);
}

fn answer(world: &mut World) {
    while let Some(trigger) = world.take_trigger() {
        if let Trigger::Use { id, order, .. } = trigger {
            world.use_by_default(id, order);
        }
    }
}

fn player(world: &mut World, position: Position) -> CreatureId {
    let mut creature = Creature::new("Tester", position, 100);
    creature.speed = 110;
    let player = Player {
        capacity: 3_000,
        ..Player::default()
    };
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.take_events();
    id
}

fn order(from: Spot, type_id: u16, to: Spot, count: u8) -> MoveOrder {
    MoveOrder {
        from,
        stack: 1,
        type_id,
        to,
        count,
    }
}

/// Moves and returns the refusal, if there was one.
fn go(
    world: &mut World,
    id: CreatureId,
    from: Spot,
    type_id: u16,
    to: Spot,
    count: u8,
) -> Option<Refusal> {
    world.take_events();
    world.move_item(id, order(from, type_id, to, count), 0);
    world.events.iter().find_map(|event| match event {
        GameEvent::Refused { reason, .. } => Some(*reason),
        _ => None,
    })
}

fn worn(world: &World, id: CreatureId, slot: u8) -> Option<(u16, u16)> {
    world.worn(id, slot).map(|look| (look.type_id, look.count))
}

/// Type and amount of what is on a tile, without the ground.
fn ground(world: &World, position: Position) -> Vec<(u16, u16)> {
    let stack = world.stack(position).unwrap().skip(1);
    stack
        .map(|item| (item.type_id(), item.look().count))
        .collect()
}

const HERE: Position = Position::new(103, 103, 7);

#[test]
fn piles_split_and_join() {
    let near = at(3, 2);
    let mut world = world([(near, pile(COIN, 100))]);
    let id = player(&mut world, HERE);
    let (tile, other) = (Spot::Tile(near), Spot::Tile(at(4, 3)));
    assert_eq!(go(&mut world, id, tile, COIN, other, 30), None);
    assert_eq!(ground(&world, near), [(COIN, 70)]);
    assert_eq!(ground(&world, at(4, 3)), [(COIN, 30)]);
    // Only 70 of them fit in the pile; there are no more to move.
    assert_eq!(go(&mut world, id, other, COIN, tile, 30), None);
    assert_eq!(ground(&world, near), [(COIN, 100)]);
    assert_eq!(ground(&world, at(4, 3)), []);
    // More than there is, or nothing at all.
    for count in [0, 101] {
        let refused = go(&mut world, id, tile, COIN, other, count);
        assert_eq!(refused, Some(Refusal::NotPossible));
    }
}

#[test]
fn a_full_pile_leaves_the_rest_beside_it() {
    let (near, target) = (at(3, 2), at(4, 3));
    let mut world = world([(near, pile(COIN, 60)), (target, pile(COIN, 70))]);
    let id = player(&mut world, HERE);
    let refused = go(
        &mut world,
        id,
        Spot::Tile(near),
        COIN,
        Spot::Tile(target),
        60,
    );
    assert_eq!(refused, None);
    assert_eq!(ground(&world, target), [(COIN, 30), (COIN, 100)]);
    assert_eq!(ground(&world, near), []);
}

#[test]
fn hands_follow_the_rules_of_weapons() {
    let near = at(3, 2);
    let things = [BOW, QUIVER, SHIELD, SWORD, HELMET].map(|id| (near, pile(id, 1)));
    let mut world = world(things);
    let id = player(&mut world, HERE);
    let (tile, left, right) = (
        Spot::Tile(near),
        Spot::Body(slot::LEFT_HAND),
        Spot::Body(slot::RIGHT_HAND),
    );
    let mut wear = |type_id, to| go(&mut world, id, tile, type_id, to, 1);
    assert_eq!(wear(HELMET, left), Some(Refusal::CannotWearThere));
    assert_eq!(wear(BOW, right), Some(Refusal::PutInBothHands));
    assert_eq!(wear(SHIELD, right), Some(Refusal::TooHeavy));
    assert_eq!(wear(BOW, left), None);
    assert_eq!(wear(QUIVER, right), None);
    // A sword takes the place of the bow, which goes back to the ground.
    assert_eq!(wear(SWORD, left), None);
    assert_eq!(worn(&world, id, slot::LEFT_HAND), Some((SWORD, 1)));
    assert!(ground(&world, near).contains(&(BOW, 1)));
    // Only ammunition goes in a quiver.
    let refused = go(&mut world, id, tile, HELMET, right, 1);
    assert_eq!(refused, Some(Refusal::OnlyAmmunition));
}

#[test]
fn a_bow_leaves_no_room_for_a_shield() {
    let near = at(3, 2);
    let mut world = world([BOW, SHIELD].map(|id| (near, pile(id, 1))));
    let id = player(&mut world, HERE);
    let kind = world.creature_mut(id).unwrap().player_mut().unwrap();
    kind.capacity = 100_000;
    let (tile, left, right) = (
        Spot::Tile(near),
        Spot::Body(slot::LEFT_HAND),
        Spot::Body(slot::RIGHT_HAND),
    );
    assert_eq!(go(&mut world, id, tile, BOW, left, 1), None);
    let refused = go(&mut world, id, tile, SHIELD, right, 1);
    assert_eq!(refused, Some(Refusal::BothHandsNeeded));
}

#[test]
fn containers_never_go_inside_themselves() {
    let near = at(3, 2);
    let mut world = world([(near, pile(BAG, 1)), (at(2, 3), pile(BAG, 1))]);
    let id = player(&mut world, HERE);
    let back = Spot::Body(BACKPACK);
    assert_eq!(go(&mut world, id, Spot::Tile(near), BAG, back, 1), None);
    // The second one goes inside the one worn.
    let second = Spot::Tile(at(2, 3));
    assert_eq!(go(&mut world, id, second, BAG, back, 1), None);
    open(&mut world, id, back, 0, BAG, 0, 0);
    let inner = Spot::Window {
        window: 0,
        index: 0,
    };
    open(&mut world, id, inner, 0, BAG, 1, 0);
    let deep = Spot::Window {
        window: 1,
        index: 255,
    };
    assert_eq!(
        go(&mut world, id, back, BAG, deep, 1),
        Some(Refusal::Impossible)
    );
    assert_eq!(
        go(&mut world, id, inner, BAG, deep, 1),
        Some(Refusal::Impossible)
    );
    // Thrown away, the window of the outer one closes with the inner one.
    let far = Spot::Tile(at(6, 3));
    assert_eq!(go(&mut world, id, back, BAG, far, 1), None);
    assert_eq!((world.window(id, 0), world.window(id, 1)), (None, None));
}

#[test]
fn a_full_container_refuses_and_a_far_one_closes() {
    let near = at(3, 2);
    let things = [BAG, HELMET, SWORD, BOW, SHIELD, QUIVER].map(|id| (near, pile(id, 1)));
    let mut world = world(things);
    let id = player(&mut world, HERE);
    open(&mut world, id, Spot::Tile(near), 6, BAG, 0, 0);
    assert!(world.window(id, 0).is_some());
    let inside = Spot::Window {
        window: 0,
        index: 255,
    };
    for type_id in [HELMET, SWORD, BOW, SHIELD] {
        assert_eq!(
            go(&mut world, id, Spot::Tile(near), type_id, inside, 1),
            None
        );
    }
    assert_eq!(
        go(&mut world, id, Spot::Tile(near), QUIVER, inside, 1),
        Some(Refusal::ContainerFull)
    );
    world.follow_path(id, [kinetix_core::Direction::South], 0);
    assert_eq!(world.window(id, 0), None);
}

#[test]
fn walls_stop_throws_and_holes_take_things_down() {
    let things = [
        (at(3, 2), pile(COIN, 5)),
        (at(4, 3), pile(WALL, 0)),
        (at(2, 3), pile(HOLE, 0)),
        (at(3, 4), pile(FIRE, 0)),
        (at(4, 4), pile(CRATE, 0)),
    ];
    let mut world = world(things);
    let id = player(&mut world, HERE);
    let coins = Spot::Tile(at(3, 2));
    let mut throw = |type_id, from, to| go(&mut world, id, from, type_id, Spot::Tile(to), 1);
    assert_eq!(throw(COIN, coins, at(5, 3)), Some(Refusal::CannotThrow));
    assert_eq!(throw(COIN, coins, at(4, 3)), Some(Refusal::NoRoom));
    assert_eq!(throw(COIN, coins, at(2, 3)), None);
    assert_eq!(throw(COIN, coins, at(3, 4)), None);
    let crate_ = Spot::Tile(at(4, 4));
    assert_eq!(throw(CRATE, crate_, at(6, 6)), Some(Refusal::OutOfReach));
    assert_eq!(throw(CRATE, crate_, HERE), Some(Refusal::NoRoom));
    assert_eq!(
        throw(FIRE, Spot::Tile(at(3, 4)), at(4, 4)),
        Some(Refusal::CannotMove)
    );
    let below = Position { z: 8, ..at(2, 3) };
    assert_eq!(ground(&world, below), [(COIN, 1)]);
    // The fire kept nothing.
    assert_eq!(ground(&world, at(3, 4)).len(), 1);
    assert_eq!(ground(&world, at(3, 2)), [(COIN, 3)]);
}

#[test]
fn walks_to_what_is_far_before_taking_it() {
    let far = at(6, 6);
    let mut world = world([(far, pile(HELMET, 1))]);
    let id = player(&mut world, at(0, 0));
    let refused = go(&mut world, id, Spot::Tile(far), HELMET, Spot::Body(0), 1);
    assert_eq!(refused, None);
    let end = world.now() + 60_000;
    while let Some(when) = world.next_due_at().filter(|&when| when < end) {
        while world.take_due(when) {}
    }
    assert!(is_beside(world.creature(id).unwrap().position(), far));
    assert_eq!(worn(&world, id, 1), Some((HELMET, 1)));
}

#[test]
fn goes_around_who_steps_in_the_way() {
    let far = at(6, 6);
    // With one way left, and with none.
    for closed in [false, true] {
        let mut world = world([(far, pile(HELMET, 1))]);
        let id = player(&mut world, at(0, 0));
        go(&mut world, id, Spot::Tile(far), HELMET, Spot::Body(0), 1);
        let here = world.creature(id).unwrap().position();
        assert_ne!(here, at(0, 0), "it went at once");
        let near = (0..9).map(|n| Position::new(here.x + n % 3 - 1, here.y + n / 3 - 1, 7));
        let left = Position::new(here.x + 1, here.y + 1, here.z);
        for place in near {
            if place != here && (closed || place != left) {
                world.add_creature(Creature::new("Rat", place, 100));
            }
        }
        world.take_events();
        let end = world.now() + 60_000;
        while let Some(when) = world.next_due_at().filter(|&when| when < end) {
            while world.take_due(when) {}
        }
        let taken = worn(&world, id, 1) == Some((HELMET, 1));
        assert_eq!(taken, !closed);
        let no_way = |event: &GameEvent| {
            matches!(
                event,
                GameEvent::Refused {
                    reason: Refusal::NoWay,
                    ..
                }
            )
        };
        assert_eq!(world.take_events().iter().any(no_way), closed);
    }
}

#[test]
fn what_the_world_does_not_know_is_saved_as_it_was() {
    let mut world = world([]);
    let id = player(&mut world, HERE);
    let mut attributes = Attributes::default();
    attributes.set(Attributes::ACTION_ID, Attribute::Number(7));
    let stored = |id, place, type_id| StoredItem {
        id,
        place,
        type_id,
        count: 1,
        attributes: Some(Box::new(attributes.clone())),
    };
    let mut items = vec![
        stored(1, ItemPlace::Body(BACKPACK), BAG),
        stored(2, ItemPlace::Inside(1), 999),
        stored(3, ItemPlace::Inside(2), COIN),
        stored(4, ItemPlace::Inside(1), HELMET),
        stored(5, ItemPlace::Body(200), HELMET),
        stored(6, ItemPlace::Body(BACKPACK), HELMET),
    ];
    assert_eq!(world.equip(id, items.clone()), 4);
    let mut saved = world.belongings(id);
    saved.sort_by_key(|item| item.id);
    items.sort_by_key(|item| item.id);
    assert_eq!(saved, items);
}

/// Every unit of every item there is, and a check that each item is where it
/// says it is.
fn count_everything(world: &World, away: &[StoredItem]) -> BTreeMap<u16, u64> {
    let mut units = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut add = |type_id, count: u16| *units.entry(type_id).or_default() += u64::from(count);
    let mut containers = 0;
    let mut visit = |item: &Item, place: Place| {
        let mut pending = vec![(item, place)];
        while let Some((item, place)) = pending.pop() {
            assert!(seen.insert(item.id), "item {} is in two places", item.id);
            assert!(item.count > 0 && item.count <= FULL_STACK);
            add(item.type_id, item.count);
            if let Some(contents) = item.contents {
                containers += 1;
                let container = world.container(contents).unwrap();
                assert_eq!(container.place, place);
                for viewer in &container.viewers {
                    assert!(world.window_showing(*viewer, contents).is_some());
                    assert!(world.can_reach(*viewer, contents));
                }
                let within = Place::Inside(contents);
                pending.extend(container.items.iter().map(|item| (item, within)));
            }
        }
    };
    for (&position, pile) in &world.piles {
        for entry in &pile.entries {
            if let crate::item::Entry::Own(item) = entry {
                visit(item, Place::Ground(position));
            }
        }
    }
    for (id, creature) in &world.creatures {
        for (slot, item) in (0..).zip(&creature.player().unwrap().body) {
            if let Some(item) = item {
                visit(item, Place::Body(id, slot));
            }
        }
    }
    // Each player has a locker, still empty.
    let lockers = world.creatures.keys().filter_map(|id| world.locker(id));
    containers += lockers
        .flat_map(|locker| [locker.root, locker.rewards])
        .map(|root| world.items.tree(root).len())
        .sum::<usize>();
    assert_eq!(containers, world.items.containers.len(), "lost containers");
    for item in away {
        assert!(seen.insert(item.id), "item {} was duplicated", item.id);
        *units.entry(item.type_id).or_default() += u64::from(item.count);
    }
    for z in [7, 8] {
        for n in 0..49 {
            let position = Position {
                z,
                ..at(n % 7, n / 7)
            };
            for item in world.stack(position).unwrap() {
                if let ItemRef::Map(_) = item {
                    let look = item.look();
                    *units.entry(look.type_id).or_default() += u64::from(look.count.max(1));
                }
            }
        }
    }
    units
}

#[derive(Clone, Debug)]
enum Action {
    Move(usize, Spot, u8, Spot, u8),
    Open(usize, Spot, u8, u8),
    Up(usize, u8),
    Close(usize, u8),
    Walk(usize, u8),
    Script(usize, Spot, u8, u8, u16),
    Equip(usize, u16),
    Sort(usize, u8, u8),
    Browse(usize, Position),
    Loot(usize, Spot, bool),
    Choose(usize, Spot, u8),
    Spread(usize, u8),
    Leave(usize),
}

fn spot() -> impl Strategy<Value = Spot> {
    prop_oneof![
        4 => (1_u16..6, 1_u16..6).prop_map(|(x, y)| Spot::Tile(at(x, y))),
        2 => (0_u8..12).prop_map(Spot::Body),
        3 => (0_u8..3, prop_oneof![0_u8..5, Just(254), Just(255)])
            .prop_map(|(window, index)| Spot::Window { window, index }),
        2 => (7_u8..16, 0_u8..4).prop_map(|(window, index)| Spot::Window { window, index }),
    ]
}

fn action() -> impl Strategy<Value = Action> {
    let who = 0_usize..3;
    prop_oneof![
        12 => (who.clone(), spot(), 0_u8..4, spot(), 1_u8..=100)
            .prop_map(|(who, from, stack, to, count)| Action::Move(who, from, stack, to, count)),
        4 => (who.clone(), spot(), 0_u8..4, 0_u8..3)
            .prop_map(|(who, spot, stack, window)| Action::Open(who, spot, stack, window)),
        1 => (who.clone(), 0_u8..3).prop_map(|(who, window)| Action::Up(who, window)),
        1 => (who.clone(), 0_u8..3).prop_map(|(who, window)| Action::Close(who, window)),
        2 => (who.clone(), 0_u8..8).prop_map(|(who, way)| Action::Walk(who, way)),
        4 => (who.clone(), spot(), 0_u8..4, 0_u8..4, 1_u16..200)
            .prop_map(|(who, spot, stack, way, count)| Action::Script(who, spot, stack, way, count)),
        2 => (who.clone(), prop::sample::select(vec![BAG, BOW, QUIVER, ARROW, HELMET, SWORD]))
            .prop_map(|(who, type_id)| Action::Equip(who, type_id)),
        1 => (who.clone(), 0_u8..3, 0_u8..16)
            .prop_map(|(who, window, way)| Action::Sort(who, window, way)),
        3 => (who.clone(), 1_u16..6, 1_u16..6)
            .prop_map(|(who, x, y)| Action::Browse(who, at(x, y))),
        2 => (who.clone(), spot(), any::<bool>())
            .prop_map(|(who, spot, around)| Action::Loot(who, spot, around)),
        2 => (who.clone(), spot(), 0_u8..4)
            .prop_map(|(who, spot, way)| Action::Choose(who, spot, way)),
        1 => (who.clone(), 0_u8..3).prop_map(|(who, window)| Action::Spread(who, window)),
        1 => who.prop_map(Action::Leave),
    ]
}

/// The type of what is at a spot, so that most orders make sense.
fn type_at(world: &World, id: CreatureId, spot: Spot, stack: u8) -> (u16, u16) {
    let look = match spot {
        Spot::Tile(position) => world
            .stack(position)
            .and_then(|mut items| items.nth(usize::from(stack)))
            .map(|item| item.look()),
        Spot::Body(slot) => world.worn(id, slot),
        Spot::Found { .. } => None,
        Spot::Window { window, index } if let Some(position) = world.field(id, window) => {
            let looks = world.field_looks(position);
            looks.get(usize::from(index)).copied()
        }
        Spot::Window { window, index } => world
            .window(id, window)
            .and_then(|shown| world.container(shown))
            .and_then(|container| container.items().nth(usize::from(index)))
            .map(|item| item.look()),
    };
    look.map_or((COIN, 1), |look| (look.type_id, look.count.max(1)))
}

/// What a script could do with an item, leaving as much as there was.
fn script(world: &mut World, id: CreatureId, target: (Spot, u8, u16), way: u8, count: u16) {
    let (spot, stack, type_id) = target;
    let here = world.creature(id).unwrap().position();
    if way == 0 {
        // Pays and gets back: what does not fit any longer falls down.
        let count = u32::from(count);
        if world.take_carried(id, type_id, count, None).is_ok()
            && world.give(id, type_id, count).is_err()
        {
            for _ in 0..count {
                let item = world.create_item(type_id, 1).unwrap();
                world.lay_down(here, item).unwrap();
            }
        }
        return;
    }
    let Some(pointed) = world.point(id, spot, stack, type_id) else {
        return;
    };
    if pointed.marks.type_id == GRASS || pointed.marks.type_id == HOLE {
        return;
    }
    let item = world.hold(&pointed).unwrap();
    let _ = match way {
        1 => world.hand_over(id, item).map(|_| ()),
        2 => world.lay_down(here, item),
        _ => match world.window(id, 0) {
            Some(shown) => world.put_inside(shown, item),
            None => Ok(()),
        },
    };
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(400))]

    /// Three players move things around at random, leaving and coming back.
    /// Nothing may appear, vanish or be in two places.
    #[test]
    fn nothing_is_ever_lost_or_duplicated(actions in prop::collection::vec(action(), 1..120)) {
        use kinetix_core::Direction as D;
        const WAYS: [D; 8] = [
            D::North, D::East, D::South, D::West,
            D::NorthEast, D::SouthEast, D::SouthWest, D::NorthWest,
        ];
        let full_bag = RawItem {
            type_id: BAG,
            details: Some(Box::new(RawDetails {
                contents: vec![pile(COIN, 40), pile(BAG, 1), pile(ARROW, 90)],
                amount: 1,
                ..RawDetails::default()
            })),
        };
        let mut world = world([
            (at(2, 2), full_bag.clone()),
            (at(3, 2), pile(COIN, 100)),
            (at(3, 2), pile(COIN, 70)),
            (at(4, 2), pile(BOW, 1)),
            (at(4, 3), pile(QUIVER, 1)),
            (at(2, 4), pile(BAG, 1)),
            (at(3, 4), pile(HELMET, 1)),
            (at(3, 4), pile(SWORD, 1)),
            (at(4, 4), pile(CRATE, 1)),
            (at(5, 5), pile(HOLE, 1)),
            (at(2, 3), pile(ARROW, 30)),
            (at(3, 3), RawItem { type_id: CORPSE, ..full_bag.clone() }),
        ]);
        // Opening the bag of the map once makes its contents countable.
        let mut ids = [(); 3].map(|()| player(&mut world, HERE));
        world.own_ground_item(at(2, 2), 1).unwrap();
        world.own_ground_item(at(3, 3), 1).unwrap();
        let expected = count_everything(&world, &[]);
        prop_assert_eq!(expected[&COIN], 250);
        for (now, action) in (0..).step_by(5_000).zip(actions) {
            match action {
                Action::Move(who, from, stack, to, count) => {
                    let (type_id, there) = type_at(&world, ids[who], from, stack);
                    let count = u16::from(count).min(there);
                    let order = MoveOrder {
                        from, stack, type_id, to,
                        count: u8::try_from(count).unwrap(),
                    };
                    world.move_item(ids[who], order, now);
                }
                Action::Open(who, spot, stack, window) => {
                    let (type_id, _) = type_at(&world, ids[who], spot, stack);
                    open(&mut world, ids[who], spot, stack, type_id, window, now);
                }
                Action::Up(who, window) => world.open_parent(ids[who], window),
                Action::Close(who, window) => world.close(ids[who], window),
                Action::Walk(who, way) => {
                    world.follow_path(ids[who], [WAYS[usize::from(way)]], now);
                }
                Action::Script(who, spot, stack, way, count) => {
                    let id = ids[who];
                    let (type_id, _) = type_at(&world, id, spot, stack);
                    script(&mut world, id, (spot, stack, type_id), way, count);
                    world.forget_loose_items();
                }
                Action::Equip(who, type_id) => {
                    world.set_time(now);
                    world.equip_by_key(ids[who], type_id, None);
                }
                Action::Sort(who, window, way) => {
                    world.set_time(now);
                    let by = [SortKey::Name, SortKey::Weight, SortKey::Expiry, SortKey::Units];
                    let sorting = Sorting {
                        by: by[usize::from(way / 4)],
                        descending: way % 2 == 1,
                        containers_first: way % 3 == 1,
                        nested: way % 4 > 1,
                    };
                    world.sort_window(ids[who], window, sorting);
                }
                Action::Browse(who, position) => world.browse(ids[who], position, now),
                Action::Loot(who, spot, around) => {
                    world.set_time(now);
                    let type_id = match spot {
                        Spot::Tile(_) => CORPSE,
                        spot => type_at(&world, ids[who], spot, 0).0,
                    };
                    world.set_gathering_fallback(ids[who], true);
                    world.quick_loot(ids[who], around, (spot, 1, type_id), now);
                }
                Action::Choose(who, spot, way) => {
                    let (type_id, _) = type_at(&world, ids[who], spot, 0);
                    let purpose = [Purpose::Loot, Purpose::Obtain][usize::from(way % 2)];
                    let category = 30 + way / 2;
                    world.choose_container(ids[who], category, purpose, Some((spot, 0, type_id)));
                }
                Action::Spread(who, window) => {
                    world.set_time(now);
                    world.distribute(ids[who], window, true);
                }
                Action::Leave(who) => {
                    let saved = world.belongings(ids[who]);
                    let place = world.creature(ids[who]).unwrap().position();
                    world.remove_creature(ids[who]);
                    prop_assert_eq!(&count_everything(&world, &saved), &expected);
                    ids[who] = player(&mut world, place);
                    prop_assert_eq!(world.equip(ids[who], saved.clone()), 0);
                    prop_assert_eq!(world.belongings(ids[who]), saved);
                }
            }
            while world.take_due(now + 4_000) {
 answer(&mut world);
 }
            prop_assert_eq!(&count_everything(&world, &[]), &expected);
        }
    }
}

/// A player with a worn bag of 4 places.
fn carrier(world: &mut World) -> CreatureId {
    let id = player(world, HERE);
    world.give(id, BAG, 1).unwrap();
    id
}

#[test]
fn gifts_come_whole_or_not_at_all() {
    let mut world = world([]);
    let id = carrier(&mut world);
    // 10 weighs each and 3000 fit: 290 coins, for instance.
    assert_eq!(world.give(id, COIN, 300).unwrap_err(), Refusal::TooHeavy);
    let given = world.give_all(id, &[(COIN, 150), (BAG, 1)]).unwrap();
    assert_eq!(given.len(), 2);
    assert_eq!(world.count_carried(id, COIN, None), 150);
    // Fifty go to the open pile. One bag is worn and one inside, with four
    // places of its own.
    world.give(id, COIN, 50).unwrap();
    assert_eq!(world.free_places(id), 5);
    let six = world.give_all(id, &[(SWORD, 1), (BOW, 6)]);
    assert_eq!(six.unwrap_err(), Refusal::NoRoom);
    assert_eq!(world.count_carried(id, SWORD, None), 0);
    // The sword goes to the hand.
    world.give_all(id, &[(SWORD, 1), (BOW, 5)]).unwrap();
    assert_eq!(world.worn(id, slot::LEFT_HAND).unwrap().type_id, SWORD);
    assert_eq!(world.give(id, HELMET, 1).map(|_| ()), Ok(()));
    assert_eq!(world.give(id, HELMET, 1).unwrap_err(), Refusal::NoRoom);

    assert!(world.take_carried(id, COIN, 201, None).is_err());
    world.take_carried(id, COIN, 120, None).unwrap();
    assert_eq!(world.count_carried(id, COIN, None), 80);
    // A bag with things inside is not taken as a mere bag.
    assert!(world.take_carried(id, BAG, 1, None).is_err());
}

#[test]
fn a_bag_on_someone_takes_no_more_than_they_can_carry() {
    let mut world = world([]);
    let id = carrier(&mut world);
    let bag = world.give(id, BAG, 1).unwrap();
    let inside = world.item_of(bag).unwrap().contents().unwrap();
    let coins = |world: &mut World| world.create_item(COIN, 5).unwrap();
    let few = coins(&mut world);
    assert_eq!(world.put_inside(inside, few), Ok(()));
    let player = world.creature_mut(id).unwrap().player_mut().unwrap();
    player.capacity = 0;
    let more = coins(&mut world);
    assert_eq!(world.put_inside(inside, more), Err(Refusal::TooHeavy));
}

#[test]
fn what_no_one_got_disappears() {
    let mut world = world([]);
    let bag = world.create_item(BAG, 1).unwrap();
    let inside = world.item_of(bag).unwrap().contents().unwrap();
    let coins = world.create_item(COIN, 500).unwrap();
    world.put_inside(inside, coins).unwrap();
    assert_eq!(world.item_of(coins).unwrap().count(), 100);
    assert_eq!(world.put_inside(inside, bag), Err(Refusal::Impossible));
    assert_eq!(world.holder_of(inside), Some(bag));
    world.forget_loose_items();
    assert!(world.item_of(bag).is_none() && world.item_of(coins).is_none());
    assert!(world.container(inside).is_none());
}

#[test]
fn a_door_opens_and_a_handle_follows_its_item() {
    let mut world = world([(at(3, 2), pile(WALL, 1)), (at(3, 2), pile(COIN, 7))]);
    let id = carrier(&mut world);
    let wall = world.point_at(at(3, 2), 1).unwrap();
    let wall = world.hold(&wall).unwrap();
    assert!(world.traits(at(3, 2)).blocks());
    world.become_type(wall, BOW, None).unwrap();
    assert!(!world.traits(at(3, 2)).blocks());
    assert_eq!(
        world.become_type(wall, 9_999, None),
        Err(Refusal::NotPossible)
    );
    world.become_type(wall, WALL, None).unwrap();
    assert_eq!(world.point_at(at(3, 2), 1).unwrap().marks.type_id, WALL);

    let coins = world.point_at(at(3, 2), 2).unwrap();
    let coins = world.hold(&coins).unwrap();
    world.hand_over(id, coins).unwrap();
    assert_eq!(world.carrier_of(coins), Some(id));
    assert_eq!(world.position_of(coins), Some(HERE));
    assert!(world.has_traded(id));
    assert!(world.remove_item(coins, Some(8)).is_err());
    world.remove_item(coins, Some(3)).unwrap();
    assert_eq!(world.item_of(coins).unwrap().count(), 4);
    world.remove_item(coins, None).unwrap();
    assert!(world.item_of(coins).is_none());
}

#[test]
fn what_is_marked_neither_opens_nor_moves() {
    let chest = RawItem {
        type_id: BAG,
        details: Some(Box::new(RawDetails {
            unique_id: 5_000,
            contents: vec![pile(COIN, 100)],
            amount: 1,
            ..RawDetails::default()
        })),
    };
    let mut world = world([(at(3, 2), chest)]);
    let id = player(&mut world, HERE);
    let spot = Spot::Tile(at(3, 2));
    let pointed = world.point(id, spot, 1, BAG).unwrap();
    assert_eq!(pointed.marks.unique_id, 5_000);
    open(&mut world, id, spot, 1, BAG, 0, 0);
    assert_eq!(world.window(id, 0), None);
    let refused = go(&mut world, id, spot, BAG, Spot::Body(BACKPACK), 1);
    assert_eq!(refused, Some(Refusal::CannotMove));
}

#[test]
fn a_mark_put_on_an_item_can_be_taken_off() {
    let mut world = world([]);
    let item = world.create_item(SWORD, 1).unwrap();
    let mark = Some(Attribute::Number(77));
    assert!(world.set_attribute(item, Attributes::ACTION_ID, mark));
    let marks = |world: &World| ItemRef::Own(world.item_of(item).unwrap()).marks();
    assert_eq!(marks(&world).action_id, 77);
    world.set_attribute(item, Attributes::ACTION_ID, None);
    assert_eq!(marks(&world).action_id, 0);
    assert!(world.item_of(item).unwrap().attributes().is_none());
}
