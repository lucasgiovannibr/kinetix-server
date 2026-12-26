// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Houses: who comes in, what stays there, and how they change hands.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use std::collections::HashMap;

use kinetix_core::{
    Funds, GuildRank, GuildRecord, GuildSeat, HouseRecord, HouseState, ItemPlace, Position, Spot,
    StoredItem, Tenant,
};
use kinetix_data::{
    houses::HousePlan,
    items::{Extra, ItemType, ItemTypes, Layer, Role, Wear},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use kinetix_game::{
    AcceptAnswer, BidAnswer, Creature, CreatureId, CreatureKind, GameEvent, HouseAccess, HouseList,
    MoveOrder, Payment, Player, Refusal, TransferAnswer, UseOn, UseOrder, World,
};

const FLOOR: u16 = 1;
const CLOSED: u16 = 2;
const OPEN: u16 = 3;
const COIN: u16 = 4;
const CHEST: u16 = 5;
const BED: u16 = 6;
const LAMP: u16 = 7;
const WALL: u16 = 8;
const KIT: u16 = 23398;
const BAG: u16 = 9;
const CANDLE: u16 = 10;
const INBOX: u16 = 12902;

const HOUSE: u32 = 7;
const HALL: u32 = 8;
const NOW: u64 = 1_000_000_000;
const DAY: u64 = 24 * 60 * 60;
const RENT: u32 = 100;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// The house goes from (10, 10) to (14, 14), with a door at (9, 12). Its
/// entry is at (8, 12).
const DOOR: (u16, u16) = (9, 12);

fn types() -> ItemTypes {
    let mut types = ItemTypes::default();
    let base = ItemType::default();
    let of_layer = |layer| ItemType { layer, ..base };
    let ground = ItemType {
        ground_speed: 150,
        ..of_layer(Layer::Ground)
    };
    types.insert(FLOOR, ground);
    let door = ItemType {
        fixed: true,
        role: Role::Door,
        ..of_layer(Layer::Bottom)
    };
    let closed = ItemType {
        blocks: true,
        ..door
    };
    types.insert(CLOSED, closed);
    types.insert(OPEN, door);
    let thing = ItemType {
        takeable: true,
        weight: 10,
        ..base
    };
    let coin = ItemType {
        extra: Extra::Count,
        ..thing
    };
    types.insert(COIN, coin);
    let chest = ItemType {
        extra: Extra::Container,
        capacity: 10,
        packs: true,
        ..base
    };
    types.insert(CHEST, chest);
    let bed = ItemType {
        fixed: true,
        packs: true,
        role: Role::Bed,
        ..base
    };
    types.insert(BED, bed);
    types.insert(
        LAMP,
        ItemType {
            packs: true,
            ..base
        },
    );
    types.insert(
        WALL,
        ItemType {
            fixed: true,
            ..base
        },
    );
    types.insert(KIT, thing);
    let bag = ItemType {
        extra: Extra::Container,
        capacity: 20,
        wear: Some(Wear::Slot(3)),
        ..thing
    };
    types.insert(BAG, bag);
    let inbox = ItemType {
        fixed: true,
        extra: Extra::Container,
        capacity: 30,
        ..base
    };
    types.insert(INBOX, inbox);
    types.insert(CANDLE, thing);
    let xml = r#"<items><item id="10" name="candle"><attribute key="duration" value="60"/>
        <attribute key="decayto" value="4"/></item></items>"#;
    types.apply_xml(xml.as_bytes()).unwrap();
    types
}

fn map(types: &ItemTypes) -> BaseMap {
    let mut tiles = Vec::new();
    for x in 0..40 {
        for y in 0..40 {
            let plain = |type_id| RawItem {
                type_id,
                details: None,
            };
            let mut tile = RawTile {
                position: at(x, y),
                items: vec![plain(FLOOR)],
                ..RawTile::default()
            };
            if (10..15).contains(&x) && (10..15).contains(&y) || (x, y) == DOOR {
                tile.house_id = HOUSE;
                // The map would give this one again at each start.
                tile.items.push(plain(COIN));
            }
            if (x, y) == (14, 10) {
                tile.items.push(plain(LAMP));
            }
            if (20..23).contains(&x) && y == 20 {
                tile.house_id = HALL;
            }
            if (x, y) == DOOR {
                let details = RawDetails {
                    door_or_depot_id: 1,
                    ..RawDetails::default()
                };
                tile.items.push(RawItem {
                    type_id: CLOSED,
                    details: Some(Box::new(details)),
                });
            }
            tiles.push(tile);
        }
    }
    BaseMap::from_tiles(&tiles, types).unwrap()
}

fn plans() -> Vec<HousePlan> {
    let house = HousePlan {
        id: HOUSE,
        client_id: 70,
        name: "Small House".into(),
        entry: at(8, 12),
        town: 1,
        rent: RENT,
        size: 25,
        beds: 1,
        is_guildhall: false,
    };
    let hall = HousePlan {
        id: HALL,
        client_id: 80,
        name: "Great Hall".into(),
        entry: at(20, 21),
        is_guildhall: true,
        ..house.clone()
    };
    vec![house, hall]
}

fn world() -> World {
    let types = types();
    let mut world = World::new(map(&types), types);
    world.set_epoch(NOW);
    world.load_houses(plans());
    world
}

fn tenant(character: u32, name: &str) -> Tenant {
    Tenant {
        character,
        account: character,
        name: name.into(),
    }
}

fn player(world: &mut World, character: u32, name: &str, at: Position) -> CreatureId {
    let mut player = Player::default().with_bank(100_000);
    player.level = 50;
    player.vocation = 4;
    player.capacity = 100_000;
    player.premium_until = u32::MAX;
    player.character = character;
    player.account = character;
    let mut creature = Creature::new(name, at, 500);
    creature.speed = 300;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    let bag = StoredItem {
        id: 1000 * u64::from(character),
        place: ItemPlace::Body(3),
        type_id: BAG,
        count: 1,
        attributes: None,
    };
    world.equip(id, vec![bag]);
    id
}

/// Ana owns the house and Bia is only passing by.
fn two() -> (World, CreatureId, CreatureId) {
    let mut world = world();
    world.number_items_from(1_000_000);
    let ana = player(&mut world, 1, "Ana", at(12, 12));
    let bia = player(&mut world, 2, "Bia", at(8, 12));
    world.set_house_owner(HOUSE, Some(tenant(1, "Ana")));
    world.take_events();
    (world, ana, bia)
}

fn refusals(world: &mut World) -> Vec<Refusal> {
    let events = world.take_events().into_iter();
    let refusals = events.filter_map(|event| match event {
        GameEvent::Refused { reason, .. } => Some(reason),
        _ => None,
    });
    refusals.collect()
}

fn walk(world: &mut World, id: CreatureId, direction: kinetix_core::Direction) -> Position {
    let now = world.now() + 10_000;
    while world.take_due(now) {}
    world.follow_path(id, [direction], now);
    while world.take_due(now) {}
    world.creature(id).unwrap().position()
}

fn throw(world: &mut World, id: CreatureId, type_id: u16, from: Position, to: Position) {
    let order = MoveOrder {
        from: Spot::Tile(from),
        stack: 1,
        type_id,
        count: 1,
        to: Spot::Tile(to),
    };
    world.move_item(id, order, world.now());
}

fn drop_item(world: &mut World, type_id: u16, position: Position) -> kinetix_game::ItemHandle {
    let item = world.create_item(type_id, 1).unwrap();
    world.lay_down(position, item).unwrap();
    item
}

fn found(world: &World, position: Position) -> Vec<u16> {
    let stack = world.stack(position).unwrap();
    stack.map(|item| item.type_id()).collect()
}

#[test]
fn only_who_is_invited_comes_in() {
    use kinetix_core::Direction::{East, West};
    let (mut world, ana, bia) = two();
    assert_eq!(found(&world, at(12, 12)), [FLOOR], "no coins from the map");
    let house = |world: &World, id| world.house_access(id, world.house(HOUSE).unwrap());
    assert_eq!(house(&world, ana), HouseAccess::Owner);
    assert_eq!(house(&world, bia), HouseAccess::None);
    assert!(world.is_safe_zone(at(12, 12)));

    // Someone left the door open.
    let door = world.point(ana, Spot::Tile(at(9, 12)), 1, CLOSED).unwrap();
    let door = world.hold(&door).unwrap();
    world.become_type(door, OPEN, None).unwrap();
    assert_eq!(walk(&mut world, bia, East), at(8, 12));
    assert_eq!(refusals(&mut world), [Refusal::NotInvited]);
    // A script that takes her there leaves her at the entry.
    world.teleport(bia, at(11, 11)).unwrap();
    assert_eq!(world.creature(bia).unwrap().position(), at(8, 12));

    world
        .show_house_list(ana, HOUSE, HouseList::Guests)
        .unwrap();
    world.write_shown_list(ana, HOUSE, "BIA\n").unwrap();
    assert_eq!(house(&world, bia), HouseAccess::Guest);
    assert_eq!(walk(&mut world, bia, East), at(9, 12));
    // Guests change no list and kick nobody.
    let guests = HouseList::Guests;
    assert!(world.show_house_list(bia, HOUSE, guests).is_err());
    assert!(world.kick(bia, ana).is_err());
    world.kick(ana, bia).unwrap();
    assert_eq!(world.creature(bia).unwrap().position(), at(8, 12));

    walk(&mut world, bia, East);
    world.write_house_list(HOUSE, HouseList::Guests, "");
    assert_eq!(world.creature(bia).unwrap().position(), at(8, 12));
    assert_eq!(walk(&mut world, bia, West), at(7, 12));
}

#[test]
fn subowners_invite_guests_only() {
    let (mut world, _, bia) = two();
    world.write_house_list(HOUSE, HouseList::Subowners, "Bia");
    let may = |world: &World, list| world.may_edit(bia, HOUSE, list);
    assert!(may(&world, HouseList::Guests));
    assert!(!may(&world, HouseList::Subowners) && !may(&world, HouseList::Door(1)));
    let premium = |world: &mut World, until| {
        if let CreatureKind::Player(player) = &mut world.creature_mut(bia).unwrap().kind {
            player.premium_until = until;
        }
    };
    premium(&mut world, 0);
    assert!(!may(&world, HouseList::Guests));
    premium(&mut world, u32::MAX);
    // What was shown is worth nothing once the right to change it is gone.
    world
        .show_house_list(bia, HOUSE, HouseList::Guests)
        .unwrap();
    world.write_house_list(HOUSE, HouseList::Subowners, "");
    assert!(world.write_shown_list(bia, HOUSE, "Bia").is_err());
}

#[test]
fn doors_open_for_who_is_on_their_list() {
    let (mut world, _, bia) = two();
    let order = UseOrder {
        spot: Spot::Tile(at(9, 12)),
        stack: 1,
        type_id: CLOSED,
        on: UseOn::Itself { window: 0 },
    };
    let tries = |world: &mut World| {
        let now = world.now();
        world.use_item(bia, order, now);
        refusals(world)
    };
    assert_eq!(tries(&mut world), [Refusal::CannotUse]);
    world.write_house_list(HOUSE, HouseList::Guests, "Bia");
    assert_eq!(tries(&mut world), [Refusal::CannotUse]);
    world.write_house_list(HOUSE, HouseList::Door(1), "Bia");
    assert_eq!(tries(&mut world), []);
    // A subowner needs it as well.
    world.write_house_list(HOUSE, HouseList::Subowners, "Bia");
    world.write_house_list(HOUSE, HouseList::Door(1), "Caio");
    assert_eq!(tries(&mut world), [Refusal::CannotUse]);
    // There is no such door.
    world.write_house_list(HOUSE, HouseList::Door(9), "Bia");
    assert_eq!(world.house(HOUSE).unwrap().record().doors.len(), 1);
}

#[test]
fn strangers_and_guests_take_nothing() {
    let (mut world, ana, bia) = two();
    drop_item(&mut world, COIN, at(10, 12));
    throw(&mut world, bia, COIN, at(10, 12), at(8, 11));
    world.write_house_list(HOUSE, HouseList::Guests, "Bia");
    world.teleport(bia, at(11, 12)).unwrap();
    world.take_events();
    throw(&mut world, bia, COIN, at(10, 12), at(11, 13));
    assert_eq!(refusals(&mut world), [Refusal::CannotMove]);
    assert_eq!(found(&world, at(10, 12)), [FLOOR, COIN]);
    world.teleport(ana, at(11, 11)).unwrap();
    throw(&mut world, ana, COIN, at(10, 12), at(11, 13));
    assert_eq!(found(&world, at(11, 13)), [FLOOR, COIN]);
}

/// What is saved, put in another world as after a restart.
fn restarted(world: &mut World) -> (World, usize) {
    let states = world.take_house_changes();
    let mut other = self::world();
    other.number_items_from(9_000_000);
    let lost = other.furnish_houses(states, Vec::new());
    (other, lost)
}

#[test]
fn what_is_on_the_floor_is_there_after_a_restart() {
    let (mut world, ana, _) = two();
    world.write_house_list(HOUSE, HouseList::Door(1), "Bia");
    let chest = drop_item(&mut world, CHEST, at(12, 11));
    let inside = world.item_of(chest).unwrap().contents().unwrap();
    for _ in 0..2 {
        let coin = world.create_item(COIN, 1).unwrap();
        world.put_inside(inside, coin).unwrap();
    }
    drop_item(&mut world, COIN, at(12, 11));
    // Not of a player: it would not be there for long.
    drop_item(&mut world, WALL, at(13, 13));
    let door = world.point(ana, Spot::Tile(at(9, 12)), 1, CLOSED).unwrap();
    let door = world.hold(&door).unwrap();
    world.become_type(door, OPEN, None).unwrap();

    let (mut world, lost) = restarted(&mut world);
    assert_eq!(lost, 0);
    assert!(!world.has_house_changes());
    assert_eq!(found(&world, at(9, 12)), [FLOOR, OPEN]);
    assert_eq!(found(&world, at(13, 13)), [FLOOR]);
    assert_eq!(found(&world, at(12, 11)), [FLOOR, COIN, CHEST]);
    let mut stack = world.stack(at(12, 11)).unwrap();
    let kinetix_game::ItemRef::Own(chest) = stack.nth(2).unwrap() else {
        panic!("not an item of its own");
    };
    let inside = world.container(chest.contents().unwrap()).unwrap();
    assert_eq!(inside.items().len(), 2);
    drop(stack);
    let house = world.house(HOUSE).unwrap();
    assert_eq!(house.owner().unwrap().name.as_ref(), "Ana");
    assert_eq!(house.list(HouseList::Door(1)), "Bia");
    assert!(!world.traits(at(9, 12)).blocks());

    // Any change means the whole house is saved again, just as it is.
    drop_item(&mut world, COIN, at(14, 14));
    let states = world.take_house_changes();
    assert_eq!(states[0].items.len(), 6);
}

#[test]
fn what_burns_in_a_house_goes_on_from_where_it_was() {
    let (mut world, _, _) = two();
    let chest = drop_item(&mut world, CHEST, at(12, 11));
    let inside = world.item_of(chest).unwrap().contents().unwrap();
    let candle = world.create_item(CANDLE, 1).unwrap();
    world.put_inside(inside, candle).unwrap();
    world.take_house_changes();
    let start = world.now();
    world.set_time(start + 45_000);
    assert!(!world.has_house_changes());
    world.note_fading_in_houses();

    let (mut world, _) = restarted(&mut world);
    let burns = |world: &World| {
        let mut stack = world.stack(at(12, 11)).unwrap();
        let Some(kinetix_game::ItemRef::Own(chest)) = stack.nth(1) else {
            panic!("no chest");
        };
        let inside = world.container(chest.contents().unwrap()).unwrap();
        inside.items().next().unwrap().type_id() == CANDLE
    };
    let start = world.now();
    world.take_due(start + 14_000);
    assert!(burns(&world));
    while world.take_due(start + 15_000) {}
    assert!(!burns(&world));
}

#[test]
fn what_the_map_has_no_more_is_counted() {
    let mut world = world();
    let item = |id, type_id, position| StoredItem {
        id,
        place: ItemPlace::Tile(position),
        type_id,
        count: 1,
        attributes: None,
    };
    let record = HouseRecord {
        id: HOUSE,
        ..HouseRecord::default()
    };
    // A wall that was there once, a door that changed and an unknown thing.
    let items = vec![
        item(1, WALL, at(12, 12)),
        item(2, OPEN, at(9, 12)),
        item(3, 9_999, at(12, 12)),
    ];
    let state = HouseState { record, items };
    let elsewhere = HouseState {
        record: HouseRecord {
            id: 99,
            ..HouseRecord::default()
        },
        items: Vec::new(),
    };
    assert_eq!(world.furnish_houses(vec![state, elsewhere], Vec::new()), 2);
    assert_eq!(found(&world, at(9, 12)), [FLOOR, OPEN]);
    // The unknown one is not lost.
    world.write_house_list(HOUSE, HouseList::Guests, "x");
    let saved = world.take_house_changes();
    let ids: Vec<_> = saved[0].items.iter().map(|item| item.id).collect();
    assert_eq!(ids, [2, 3]);
}

#[test]
fn furniture_is_packed_and_put_up_again() {
    let (mut world, ana, bia) = two();
    let lamp = drop_item(&mut world, LAMP, at(12, 11));
    world.write_house_list(HOUSE, HouseList::Subowners, "Bia");
    let refused = world.toggle_pack(bia, lamp);
    assert_eq!(refused, Err(Refusal::CannotBuildHere));
    world.toggle_pack(ana, lamp).unwrap();
    assert_eq!(found(&world, at(12, 11)), [FLOOR, KIT]);
    assert_eq!(
        world
            .item_of(lamp)
            .unwrap()
            .attributes()
            .unwrap()
            .number("custom.unWrapId"),
        Some(LAMP.into())
    );
    world.toggle_pack(ana, lamp).unwrap();
    assert_eq!(found(&world, at(12, 11)), [FLOOR, LAMP]);
    assert!(world.item_of(lamp).unwrap().attributes().is_none());
    // One bed, in two parts, is all that fits.
    drop_item(&mut world, BED, at(13, 11));
    drop_item(&mut world, BED, at(13, 12));
    let bed = drop_item(&mut world, BED, at(14, 12));
    assert_eq!(world.beds_in(HOUSE), 2);
    world.toggle_pack(ana, bed).unwrap();
    assert_eq!(world.toggle_pack(ana, bed), Err(Refusal::TooManyBeds));
    let outside = drop_item(&mut world, LAMP, at(8, 11));
    let refused = world.toggle_pack(ana, outside);
    assert_eq!(refused, Err(Refusal::OnlyInHouse));
    let coin = drop_item(&mut world, COIN, at(12, 13));
    assert!(world.toggle_pack(ana, coin).is_err());
}

#[test]
fn who_leaves_gets_everything_in_the_inbox() {
    let (mut world, ana, _) = two();
    let chest = drop_item(&mut world, CHEST, at(12, 11));
    let inside = world.item_of(chest).unwrap().contents().unwrap();
    let coin = world.create_item(COIN, 1).unwrap();
    world.put_inside(inside, coin).unwrap();
    drop_item(&mut world, COIN, at(13, 13));
    world.write_house_list(HOUSE, HouseList::Guests, "Bia");
    world.set_house_owner(HOUSE, None);
    assert_eq!(world.creature(ana).unwrap().position(), at(8, 12));
    assert_eq!(world.house(HOUSE).unwrap().list(HouseList::Guests), "");
    let kept = world.belongings(ana).into_iter();
    let mut kept: Vec<_> = kept
        .filter(|item| item.place == ItemPlace::Kept(ItemPlace::INBOX))
        .map(|item| item.type_id)
        .collect();
    kept.sort_unstable();
    assert_eq!(kept, [COIN, COIN, KIT]);
    let saved = world.take_house_changes();
    assert!(saved[0].items.is_empty() && saved[0].record.owner.is_none());
    assert!(world.take_payments().is_empty());
}

#[test]
fn who_leaves_from_afar_gets_it_too() {
    let mut world = world();
    world.number_items_from(1_000);
    world.set_house_owner(HOUSE, Some(tenant(5, "Eva")));
    drop_item(&mut world, COIN, at(13, 13));
    world.set_house_owner(HOUSE, None);
    let payments = world.take_payments();
    assert_eq!(payments.len(), 1);
    assert_eq!((payments[0].character, payments[0].gold), (5, 0));
    assert_eq!(payments[0].items[0].type_id, COIN);
}

fn bank(world: &World, id: CreatureId) -> u64 {
    world.bank(id)
}

#[test]
fn the_highest_limit_wins_for_as_little_as_needed() {
    let mut world = world();
    let ana = player(&mut world, 1, "Ana", at(5, 5));
    let bia = player(&mut world, 2, "Bia", at(6, 5));
    assert_eq!(world.bid(ana, 70, 1_000), (BidAnswer::Fine, true));
    // The limit and the first rent are kept apart.
    assert_eq!(bank(&world, ana), 100_000 - 1_100);
    assert_eq!(world.bid(bia, 70, 600), (BidAnswer::Fine, false));
    assert_eq!(bank(&world, bia), 100_000);
    assert_eq!(world.bid(bia, 70, 600), (BidAnswer::TooLow, false));
    assert_eq!(world.bid(bia, 70, 5_000), (BidAnswer::Fine, true));
    assert_eq!((bank(&world, ana), bank(&world, bia)), (100_000, 94_900));
    // Lowering the own limit gives the rest back.
    assert_eq!(world.bid(bia, 70, 1_001), (BidAnswer::Fine, true));
    assert_eq!(bank(&world, bia), 100_000 - 1_101);
    assert_eq!(world.bid(bia, 70, 1_000), (BidAnswer::TooLow, false));
    assert_eq!(world.bid(ana, 70, 99_901).0, BidAnswer::NotEnoughMoney);
    assert_eq!(world.bid(ana, 70, u64::MAX).0, BidAnswer::Internal);
    assert_eq!(world.bid(ana, 71, 5_000).0, BidAnswer::Internal);
    assert_eq!(world.bid(ana, 80, 5_000).0, BidAnswer::NotGuildLeader);
    let offer = world.house(HOUSE).unwrap().record().offer.clone().unwrap();
    assert_eq!((offer.price, offer.limit), (1_001, 1_001));
    assert_eq!(world.bid(bia, 70, 3_000), (BidAnswer::Fine, true));

    // It ends a week later, with both of them away.
    let (states, due) = (
        world.take_house_changes(),
        world.house(HOUSE).unwrap().record().due,
    );
    assert!(due > NOW + 5 * DAY && due <= NOW + 8 * DAY);
    let mut world = self::world();
    world.set_epoch(due);
    world.furnish_houses(states, Vec::new());
    world.settle_houses(HashMap::new(), &HashMap::new());
    let record = world.house(HOUSE).unwrap().record().clone();
    assert_eq!(record.owner, Some(tenant(2, "Bia")));
    assert_eq!((record.offer, record.due), (None, 0));
    assert_eq!(record.paid_until, due + 30 * DAY);
    let rest = Payment {
        character: 2,
        gold: 1_999,
        items: Vec::new(),
    };
    assert_eq!(world.take_payments(), [rest]);
}

#[test]
fn only_one_bid_at_a_time_and_not_without_premium() {
    let mut world = world();
    let ana = player(&mut world, 1, "Ana", at(5, 5));
    let free = player(&mut world, 3, "Caio", at(6, 6));
    let account = |world: &mut World, id, premium_until| {
        if let CreatureKind::Player(player) = &mut world.creature_mut(id).unwrap().kind {
            player.premium_until = premium_until;
        }
    };
    account(&mut world, free, 0);
    assert_eq!(world.bid(free, 70, 500).0, BidAnswer::Premium);
    account(&mut world, free, u32::MAX);
    world.furnish_houses(Vec::new(), vec![(3, NOW + 5)]);
    assert_eq!(world.bid(free, 70, 500).0, BidAnswer::RentDebt);
    let mut plans = plans();
    plans[1].is_guildhall = false;
    world.load_houses(plans);
    assert_eq!(world.bid(ana, 70, 500).0, BidAnswer::Fine);
    assert_eq!(world.bid(ana, 80, 500).0, BidAnswer::OnlyOneBid);
}

fn knights(world: &mut World, leader: CreatureId, bank: u64) {
    let guild = GuildRecord {
        id: 1,
        name: "Knights".into(),
        bank,
        members: 1,
        ranks: vec![GuildRank {
            id: 3,
            name: "Leader".into(),
            level: 3,
        }],
        ..GuildRecord::default()
    };
    world.load_guilds(vec![guild], Vec::new());
    let seat = GuildSeat {
        guild: 1,
        rank: 3,
        nick: "".into(),
    };
    world.set_guild(leader, Some(seat));
}

#[test]
fn a_guild_pays_for_its_hall() {
    let mut world = world();
    let ana = player(&mut world, 1, "Ana", at(5, 5));
    knights(&mut world, ana, 1_000);
    let guild = |world: &World| world.guild(1).unwrap().bank;
    assert_eq!(world.bid(ana, 80, 500), (BidAnswer::Fine, true));
    assert_eq!((guild(&world), bank(&world, ana)), (400, 100_000));
    // Too much for the guild: the leader pays, and the guild gets it back.
    assert_eq!(world.bid(ana, 80, 5_000), (BidAnswer::Fine, true));
    assert_eq!((guild(&world), bank(&world, ana)), (1_000, 94_900));
}

#[test]
fn a_house_is_handed_over_for_a_price() {
    let (mut world, ana, bia) = two();
    let date = NOW + 2 * DAY;
    let to = |character, name| tenant(character, name);
    let give = |world: &mut World, id, to, date| world.transfer_house(id, 70, to, 700, date);
    let own = give(&mut world, ana, to(1, "Ana"), date);
    assert_eq!(own, Err(TransferAnswer::AlreadyTheOwner));
    let stranger = give(&mut world, bia, to(1, "Ana"), date);
    assert_eq!(stranger, Err(TransferAnswer::NotOwner));
    let late = give(&mut world, ana, to(2, "Bia"), NOW);
    assert_eq!(late, Err(TransferAnswer::DateInThePast));
    let far = give(&mut world, ana, to(2, "Bia"), NOW + 30 * DAY + 60);
    assert_eq!(far, Err(TransferAnswer::DateTooFar));
    give(&mut world, ana, to(2, "Bia"), date).unwrap();
    assert_eq!(world.accept_house(ana, 70), AcceptAnswer::NotNewOwner);
    assert_eq!(world.accept_house(bia, 70), AcceptAnswer::Fine);
    assert_eq!(world.accept_house(bia, 70), AcceptAnswer::AlreadyAccepted);
    assert_eq!(bank(&world, bia), 100_000 - 700);
    // Either of them may still give up.
    world.reject_house(bia, 70).unwrap();
    assert_eq!(bank(&world, bia), 100_000);
    give(&mut world, ana, to(2, "Bia"), date).unwrap();
    world.accept_house(bia, 70);
    world.keep_house(ana, 70, true).unwrap();
    assert_eq!(bank(&world, bia), 100_000);
    assert!(world.keep_house(ana, 70, true).is_err());

    give(&mut world, ana, to(2, "Bia"), date).unwrap();
    world.accept_house(bia, 70);
    // A coin of the house, and a chest of the store with a coin in it.
    drop_item(&mut world, COIN, at(13, 13));
    let chest = drop_item(&mut world, CHEST, at(12, 11));
    let bought = Some(kinetix_core::Attribute::Number(1));
    world.set_attribute(chest, kinetix_core::Attributes::STORE_TIME, bought);
    let inside = world.item_of(chest).unwrap().contents().unwrap();
    let coin = world.create_item(COIN, 1).unwrap();
    world.put_inside(inside, coin).unwrap();
    world.write_house_list(HOUSE, HouseList::Guests, "Caio");
    world.write_house_list(HOUSE, HouseList::Subowners, "Davi");
    world.write_house_list(HOUSE, HouseList::Door(1), "Caio");
    let states = world.take_house_changes();
    let rent = states[0].record.paid_until;
    let mut world = self::world();
    world.set_epoch(date);
    world.furnish_houses(states, Vec::new());
    world.settle_houses(HashMap::new(), &HashMap::new());
    let house = world.house(HOUSE).unwrap();
    assert_eq!(house.owner(), Some(&tenant(2, "Bia")));
    assert_eq!(house.record().paid_until, rent);
    let lists = [HouseList::Guests, HouseList::Subowners, HouseList::Door(1)];
    assert_eq!(lists.map(|list| house.list(list)), ["", "", "Caio"]);
    assert_eq!(found(&world, at(13, 13)), [FLOOR, COIN]);
    assert_eq!(found(&world, at(12, 11)), [FLOOR, COIN]);
    let payments = world.take_payments();
    assert!(payments.iter().all(|payment| payment.character == 1));
    assert_eq!(
        payments.iter().map(|payment| payment.gold).sum::<i64>(),
        700
    );
    let items = payments.iter().flat_map(|payment| &payment.items);
    assert_eq!(items.map(|item| item.type_id).collect::<Vec<_>>(), [KIT]);
}

#[test]
fn a_house_is_lost_with_the_premium() {
    let (mut world, _, _) = two();
    drop_item(&mut world, COIN, at(13, 13));
    let states = world.take_house_changes();
    let start = |premium_until| {
        let mut world = self::world();
        world.furnish_houses(states.clone(), Vec::new());
        let own = Funds {
            premium_until,
            ..Funds::default()
        };
        world.settle_houses(HashMap::from([(1, own)]), &HashMap::new());
        world
    };
    // What is not known takes nothing from anyone.
    for kept in [None, Some(NOW + 1)] {
        assert!(start(kept).house(HOUSE).unwrap().owner().is_some());
    }
    let mut world = start(Some(NOW));
    assert!(world.house(HOUSE).unwrap().owner().is_none());
    assert_eq!(world.rent_debt(1), 0);
    let payments = world.take_payments();
    assert_eq!(payments[0].character, 1);
    assert_eq!(payments[0].items[0].type_id, COIN);
}

#[test]
fn an_offer_without_answer_changes_nothing() {
    let (mut world, ana, _) = two();
    let date = NOW + DAY;
    let to = tenant(2, "Bia");
    world.transfer_house(ana, 70, to, 700, date).unwrap();
    let states = world.take_house_changes();
    let mut world = self::world();
    world.set_epoch(date);
    world.furnish_houses(states, Vec::new());
    world.settle_houses(HashMap::new(), &HashMap::new());
    let record = world.house(HOUSE).unwrap().record();
    assert_eq!(record.owner, Some(tenant(1, "Ana")));
    assert_eq!((&record.offer, record.due), (&None, 0));
}

#[test]
fn an_unpaid_rent_costs_the_house_after_a_week_of_letters() {
    let (mut world, _, _) = two();
    let mut states = world.take_house_changes();
    let first = NOW + 30 * DAY;
    let funds = |bank| {
        let own = Funds {
            bank,
            ..Funds::default()
        };
        HashMap::from([(1, own)])
    };
    let start = |states: Vec<HouseState>, now, bank| {
        let mut world = self::world();
        world.number_items_from(now);
        world.set_epoch(now);
        world.furnish_houses(states, Vec::new());
        world.settle_houses(funds(bank), &HashMap::new());
        world
    };
    let early = start(states.clone(), first - 1, 0);
    assert!(!early.has_house_changes());
    let mut paid = start(states.clone(), first, 100);
    assert_eq!(paid.take_payments()[0].gold, -100);
    assert_eq!(
        paid.house(HOUSE).unwrap().record().paid_until,
        first + 30 * DAY
    );

    for day in 0..7 {
        let mut world = start(states.clone(), first + day * DAY, 99);
        let letters = world.take_payments();
        assert_eq!(letters[0].gold, 0);
        let text = format!("{:?}", letters[0].items[0].attributes);
        assert!(text.contains(&format!("within {} days", 7 - day)), "{text}");
        states = world.take_house_changes();
        // Another start on the same day sends nothing.
        let again = start(states.clone(), first + day * DAY + 60, 99);
        assert!(!again.has_house_changes());
    }
    let mut world = start(states, first + 7 * DAY, 99);
    assert!(world.house(HOUSE).unwrap().owner().is_none());
    assert_eq!(world.take_debts(), [(1, first + 37 * DAY)]);
    assert_ne!(world.rent_debt(1), 0);
}

#[test]
fn a_guildhall_follows_the_leader() {
    let start = |record: HouseRecord, leaders: &[(u32, Tenant)]| {
        let mut world = world();
        world.set_epoch(NOW);
        let items = Vec::new();
        world.furnish_houses(vec![HouseState { record, items }], Vec::new());
        world.settle_houses(HashMap::new(), &leaders.iter().cloned().collect());
        world.house(HALL).unwrap().record().clone()
    };
    let record = HouseRecord {
        id: HALL,
        owner: Some(tenant(1, "Ana")),
        paid_until: NOW + DAY,
        ..HouseRecord::default()
    };
    let known = start(record.clone(), &[(4, tenant(1, "Ana"))]);
    assert_eq!(known.guild, 4);
    let next = start(known.clone(), &[(4, tenant(2, "Bia"))]);
    assert_eq!(next.owner, Some(tenant(2, "Bia")));
    assert_eq!((next.guild, next.paid_until), (4, NOW + DAY));
    assert_eq!(start(known, &[]).owner, None);
    // Given by the staff to someone without a guild.
    assert_eq!(start(record, &[]).owner, Some(tenant(1, "Ana")));
    // Characters that were deleted have nothing.
    let deleted = HouseRecord {
        id: HALL,
        owner: Some(tenant(9, "")),
        ..HouseRecord::default()
    };
    assert_eq!(start(deleted, &[]).owner, None);
}

#[test]
fn what_the_map_put_in_a_house_stays_there() {
    let (mut world, ana, _) = two();
    world.teleport(ana, at(13, 11)).unwrap();
    refusals(&mut world);
    let before = found(&world, at(14, 10));
    throw(&mut world, ana, LAMP, at(14, 10), at(13, 11));
    assert_eq!(refusals(&mut world).len(), 1);
    assert_eq!(found(&world, at(14, 10)), before);
    // One that a player put there goes wherever the player wants.
    drop_item(&mut world, LAMP, at(13, 12));
    throw(&mut world, ana, LAMP, at(13, 12), at(13, 11));
    assert!(refusals(&mut world).is_empty());
    assert_eq!(found(&world, at(13, 11)), [FLOOR, LAMP]);
}
