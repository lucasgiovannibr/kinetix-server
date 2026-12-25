// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Keys and buttons that handle many things at once.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::field_reassign_with_default
)]

use kinetix_core::{Position, Spot};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Role, Weapon, Wear},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, GameEvent, MoveOrder, Player, Purpose, Refusal, SortKey,
    Sorting, World,
};

const GRASS: u16 = 1;
const ROPE: u16 = 3;
const BACKPACK: u16 = 10;
const POUCH: u16 = 11;
const SWORD: u16 = 12;
const GREATSWORD: u16 = 13;
const SHIELD: u16 = 14;
const CORPSE: u16 = 15;
const CHAIR: u16 = 16;
const TURNED: u16 = 17;
const GOLD: u16 = 3031;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn world() -> World {
    let plain = ItemType {
        takeable: true,
        weight: 100,
        ..ItemType::default()
    };
    let holder = ItemType {
        extra: Extra::Container,
        capacity: 4,
        ..plain
    };
    let held = |wear, category| ItemType {
        wear: Some(wear),
        weapon: Weapon::Other,
        category,
        ..plain
    };
    let mut types = ItemTypes::default();
    for (id, item) in [
        (
            GRASS,
            ItemType {
                layer: Layer::Ground,
                ground_speed: 150,
                ..ItemType::default()
            },
        ),
        (
            ROPE,
            ItemType {
                category: 14,
                ..plain
            },
        ),
        (
            BACKPACK,
            ItemType {
                wear: Some(Wear::Slot(3)),
                ..holder
            },
        ),
        (POUCH, holder),
        (SWORD, held(Wear::Slot(6), 20)),
        (GREATSWORD, held(Wear::BothHands, 20)),
        (
            SHIELD,
            ItemType {
                weapon: Weapon::None,
                ..held(Wear::Slot(5), 13)
            },
        ),
        (
            CORPSE,
            ItemType {
                role: Role::Corpse,
                takeable: false,
                ..holder
            },
        ),
        (CHAIR, plain),
        (TURNED, plain),
        (
            GOLD,
            ItemType {
                extra: Extra::Count,
                weight: 10,
                ..plain
            },
        ),
    ] {
        types.insert(id, item);
    }
    let xml = format!(
        r#"<items><item id="{CHAIR}" name="chair"><attribute key="rotateTo" value="{TURNED}"/></item>
        <item id="{ROPE}" name="rope"/><item id="{SWORD}" name="sword"/>
        <item id="{GOLD}" name="gold coin"/></items>"#
    );
    types.apply_xml(xml.as_bytes()).unwrap();
    let item = |type_id, amount, contents| RawItem {
        type_id,
        details: Some(Box::new(RawDetails {
            amount,
            contents,
            ..RawDetails::default()
        })),
    };
    let tiles: Vec<_> = (0..100)
        .map(|n| {
            let position = at(n % 10, n / 10);
            let mut items = vec![item(GRASS, 1, Vec::new())];
            if position == at(5, 4) {
                let loot = vec![
                    item(GOLD, 60, vec![]),
                    item(ROPE, 1, vec![]),
                    item(SWORD, 1, vec![]),
                ];
                items.push(item(CORPSE, 1, loot));
            }
            if position == at(3, 4) {
                items.push(item(CHAIR, 1, Vec::new()));
                items.push(item(ROPE, 1, Vec::new()));
            }
            RawTile {
                position,
                items,
                ..RawTile::default()
            }
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1);
    world.set_time(10_000);
    world
}

fn player(world: &mut World) -> CreatureId {
    let mut creature = Creature::new("Ana", at(4, 4), 100);
    let mut player = Player::default();
    player.character = 7;
    player.level = 20;
    player.capacity = 100_000;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.give(id, BACKPACK, 1).unwrap();
    id
}

fn refusals(world: &mut World) -> Vec<Refusal> {
    let events = world.take_events().into_iter();
    let refused = events.filter_map(|event| match event {
        GameEvent::Refused { reason, .. } => Some(reason),
        _ => None,
    });
    refused.collect()
}

fn told(world: &mut World) -> Vec<String> {
    let events = world.take_events().into_iter();
    let told = events.filter_map(|event| match event {
        GameEvent::Told { text, .. } => Some(text.to_string()),
        _ => None,
    });
    told.collect()
}

fn hand(world: &World, id: CreatureId, slot: u8) -> Option<u16> {
    world.worn(id, slot).map(|look| look.type_id)
}

#[test]
fn a_key_puts_on_and_takes_off() {
    let mut world = world();
    let id = player(&mut world);
    world.give(id, SWORD, 1).unwrap();
    world.give(id, SHIELD, 1).unwrap();
    assert_eq!(
        (hand(&world, id, 6), hand(&world, id, 5)),
        (Some(SWORD), Some(SHIELD))
    );
    world.give(id, GREATSWORD, 1).unwrap();
    world.equip_by_key(id, GREATSWORD, None);
    assert_eq!(
        (hand(&world, id, 6), hand(&world, id, 5)),
        (Some(GREATSWORD), None)
    );
    assert_eq!(world.count_carried(id, SWORD, None), 1);
    // Too soon.
    world.equip_by_key(id, SHIELD, None);
    assert_eq!(refusals(&mut world), [Refusal::Exhausted]);
    world.set_time(11_000);
    world.equip_by_key(id, SHIELD, None);
    assert_eq!(
        (hand(&world, id, 6), hand(&world, id, 5)),
        (None, Some(SHIELD))
    );
    world.set_time(12_000);
    world.equip_by_key(id, SHIELD, None);
    assert_eq!(hand(&world, id, 5), None);
    world.set_time(13_000);
    world.equip_by_key(id, ROPE, None);
    assert_eq!(refusals(&mut world), [Refusal::CannotWearThere]);
    assert_eq!(world.count_carried(id, SHIELD, None), 1);
}

/// Neither the key nor the action bar says where the thing is.
#[test]
fn a_key_uses_what_is_in_a_backpack() {
    let mut world = world();
    let id = player(&mut world);
    world.give(id, GOLD, 7).unwrap();
    let mut order = kinetix_game::UseOrder {
        spot: Spot::Body(0),
        stack: 0,
        type_id: GOLD,
        on: kinetix_game::UseOn::Itself { window: 0 },
    };
    world.use_item(id, order, 20_000);
    let told = told(&mut world).join(" ");
    assert!(told.starts_with("Using one of 7 "), "{told}");
    assert!(world.take_trigger().is_some());
    let found = world.used(id, &order).unwrap();
    assert_eq!(found.marks.type_id, GOLD);
    // What the player does not have is not found.
    order.type_id = ROPE;
    assert!(world.used(id, &order).is_none());
}

#[test]
fn a_chair_turns() {
    let mut world = world();
    let id = player(&mut world);
    world.rotate(id, Spot::Tile(at(3, 4)), 1, CHAIR, 10_000);
    assert!(refusals(&mut world).is_empty());
    let types: Vec<_> = world
        .stack(at(3, 4))
        .unwrap()
        .map(|it| it.type_id())
        .collect();
    assert!(
        types.contains(&TURNED) && !types.contains(&CHAIR),
        "{types:?}"
    );
    world.rotate(id, Spot::Tile(at(3, 4)), 1, ROPE, 10_000);
    assert_eq!(refusals(&mut world), [Refusal::NotPossible]);
}

#[test]
fn a_backpack_is_put_in_order() {
    let mut world = world();
    let id = player(&mut world);
    for (type_id, count) in [(SWORD, 1), (GOLD, 7), (POUCH, 1), (ROPE, 1)] {
        let item = world.create_item(type_id, count).unwrap();
        let inside = world.item_of(world.worn_handle(id, 3).unwrap()).unwrap();
        let inside = inside.contents().unwrap();
        world.put_inside(inside, item).unwrap();
    }
    let order = kinetix_game::UseOrder {
        spot: Spot::Body(3),
        stack: 0,
        type_id: BACKPACK,
        on: kinetix_game::UseOn::Itself { window: 0 },
    };
    world.use_by_default(id, order);
    world.set_time(20_000);
    let sorting = Sorting {
        by: SortKey::Name,
        descending: false,
        containers_first: true,
        nested: false,
    };
    world.sort_window(id, 0, sorting);
    let shown = world.container(world.window(id, 0).unwrap()).unwrap();
    let types: Vec<_> = shown.items().map(|item| item.type_id()).collect();
    assert_eq!(types, [POUCH, GOLD, ROPE, SWORD]);
}

#[test]
fn loot_goes_where_the_player_chose() {
    let mut world = world();
    let id = player(&mut world);
    world.give(id, POUCH, 1).unwrap();
    let order = kinetix_game::UseOrder {
        spot: Spot::Body(3),
        stack: 0,
        type_id: BACKPACK,
        on: kinetix_game::UseOn::Itself { window: 0 },
    };
    world.use_by_default(id, order);
    let pouch = Spot::Window {
        window: 0,
        index: 0,
    };
    world.choose_container(id, 30, Purpose::Loot, Some((pouch, 0, POUCH)));
    assert_eq!(world.chosen_containers(id), [(30, POUCH, 0)]);
    // Ropes stay, and the sword has nowhere to go.
    world.list_loot(id, false, vec![ROPE]);
    world.take_events();
    let corpse = (Spot::Tile(at(5, 4)), 1, CORPSE);
    world.quick_loot(id, false, corpse, 10_000);
    assert_eq!(
        told(&mut world),
        ["You looted the complete 60 gold but none of the dropped items."]
    );
    assert_eq!(world.purse(id), 60);
    world.set_gathering_fallback(id, true);
    world.set_time(11_000);
    world.quick_loot(id, true, corpse, 11_000);
    assert_eq!(world.count_carried(id, SWORD, None), 1);
    assert_eq!(world.count_carried(id, ROPE, None), 0);
    // Choosing nothing forgets the pouch.
    world.choose_container(id, 30, Purpose::Loot, None);
    assert!(world.chosen_containers(id).is_empty());
}

#[test]
fn what_lies_under_other_things_can_be_taken() {
    let mut world = world();
    let id = player(&mut world);
    let field = at(3, 4);
    world.browse(id, field, 10_000);
    let window = (0..16).find(|&it| world.field(id, it).is_some()).unwrap();
    let types: Vec<_> = world
        .field_looks(field)
        .iter()
        .map(|it| it.type_id)
        .collect();
    assert_eq!(types.len(), 2);
    let index = types.iter().position(|&it| it == ROPE).unwrap();
    let order = MoveOrder {
        from: Spot::Window {
            window,
            index: u8::try_from(index).unwrap(),
        },
        stack: 0,
        type_id: ROPE,
        to: Spot::Body(3),
        count: 1,
    };
    world.move_item(id, order, 10_000);
    assert!(refusals(&mut world).is_empty());
    assert_eq!(world.count_carried(id, ROPE, None), 1);
    assert_eq!(world.field_looks(field).len(), 1);
    // Again, and it closes.
    world.browse(id, field, 11_000);
    assert_eq!(world.field(id, window), None);
    world.browse(id, field, 12_000);
    world.teleport(id, at(8, 8)).unwrap();
    assert_eq!(world.field(id, window), None);
}

#[test]
fn a_party_counts_what_monsters_leave_only_once() {
    let mut world = world();
    let id = player(&mut world);
    let mut friend = Creature::new("Bia", at(4, 5), 100);
    let mut player = Player::default();
    player.character = 8;
    friend.kind = CreatureKind::Player(Box::new(player));
    let friend = world.add_creature(friend);
    world.invite(id, friend);
    world.join_party(friend, id);
    let party = world.party_of(id).unwrap();
    let loot = |world: &World| world.hunt(party).unwrap().hunters[0].loot;
    let opened = [
        (Spot::Body(3), 0, BACKPACK, 0),
        (Spot::Tile(at(5, 4)), 1, CORPSE, 1),
    ];
    for (spot, stack, type_id, window) in opened {
        let order = kinetix_game::UseOrder {
            spot,
            stack,
            type_id,
            on: kinetix_game::UseOn::Itself { window },
        };
        world.use_by_default(id, order);
    }
    let [bag, corpse] = [0, 1].map(|window| Spot::Window { window, index: 0 });
    let carry = |world: &mut World, from, to, count| {
        let order = MoveOrder {
            from,
            stack: 0,
            type_id: GOLD,
            to,
            count,
        };
        world.move_item(id, order, 10_000);
        assert_eq!(refusals(world), []);
    };
    carry(&mut world, corpse, Spot::Body(3), 40);
    assert_eq!(loot(&world), 40);
    // Putting some back and taking it all again gives only what was left.
    carry(&mut world, bag, corpse, 30);
    assert_eq!(loot(&world), 40);
    carry(&mut world, corpse, Spot::Body(3), 50);
    assert_eq!(loot(&world), 60);
    // From the ground it is nobody's loot.
    carry(&mut world, bag, Spot::Tile(at(4, 5)), 10);
    carry(&mut world, Spot::Tile(at(4, 5)), Spot::Body(3), 10);
    assert_eq!(loot(&world), 60);
    // With one click the rest comes, which the leader says what is worth.
    world.set_hunt_prices(id, &[(SWORD, 500), (ROPE, u64::MAX), (9999, 1)]);
    world.set_time(12_000);
    let near = (Spot::Tile(at(5, 4)), 1, CORPSE);
    world.set_gathering_fallback(id, true);
    world.quick_loot(id, false, near, 12_000);
    assert_eq!(loot(&world), 60);
    world.price_hunt_by_leader(friend, true);
    assert_eq!(loot(&world), 60, "only the leader chooses");
    world.price_hunt_by_leader(id, true);
    assert_eq!(
        loot(&world),
        u64::MAX,
        "a sum that is too large stops there"
    );
    world.set_hunt_prices(id, &[(SWORD, 500)]);
    assert_eq!(loot(&world), 560);
}
