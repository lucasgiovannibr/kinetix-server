// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Hirelings: one lamp, in one place, whatever happens to its master.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::collections::HashSet;

use kinetix_core::{
    Attributes, Data, HouseState, ItemPlace, Outfit, Position, Spot, StoredItem, Tenant,
};
use kinetix_data::{
    houses::HousePlan,
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, HIRELING_LAMP, Hireling, HouseList, ItemHandle, Job,
    MOST_HIRELINGS, NpcKind, Player, Profession, Refusal, Trigger, World, slot,
};

const FLOOR: u16 = 1;
const DOOR: u16 = 2;
const INBOX: u16 = 12902;
const STORE_INBOX: u16 = 23396;
const HOUSE: u32 = 7;
const OTHER: u32 = 8;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn types() -> ItemTypes {
    let base = ItemType::default();
    let mut types = ItemTypes::default();
    types.insert(
        FLOOR,
        ItemType {
            ground_speed: 150,
            layer: Layer::Ground,
            ..base
        },
    );
    types.insert(
        DOOR,
        ItemType {
            fixed: true,
            role: kinetix_data::items::Role::Door,
            ..base
        },
    );
    // As in the game: it cannot be moved.
    types.insert(
        HIRELING_LAMP,
        ItemType {
            fixed: true,
            takeable: true,
            weight: 1000,
            ..base
        },
    );
    let boxed = ItemType {
        fixed: true,
        extra: Extra::Container,
        capacity: 30,
        wear: Some(Wear::Slot(slot::STORE_INBOX)),
        ..base
    };
    types.insert(INBOX, boxed);
    types.insert(STORE_INBOX, boxed);
    types
}

/// Two houses: from (10, 10) to (14, 14) with a door at (9, 12), and three
/// tiles from (20, 20).
fn world() -> World {
    let types = types();
    let plain = |type_id| RawItem {
        type_id,
        details: None,
    };
    let mut tiles = Vec::new();
    for x in 0..40 {
        for y in 0..40 {
            let mut tile = RawTile {
                position: at(x, y),
                items: vec![plain(FLOOR)],
                ..RawTile::default()
            };
            if (10..15).contains(&x) && (10..15).contains(&y) || (x, y) == (9, 12) {
                tile.house_id = HOUSE;
            }
            if (20..23).contains(&x) && y == 20 {
                tile.house_id = OTHER;
            }
            if (x, y) == (9, 12) {
                let details = RawDetails {
                    door_or_depot_id: 1,
                    ..RawDetails::default()
                };
                tile.items.push(RawItem {
                    type_id: DOOR,
                    details: Some(Box::new(details)),
                });
            }
            tiles.push(tile);
        }
    }
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.set_epoch(1_000_000_000);
    let plan = |id, entry| HousePlan {
        id,
        client_id: id * 10,
        name: "Small House".into(),
        entry,
        town: 1,
        rent: 100,
        size: 25,
        beds: 1,
        is_guildhall: false,
    };
    world.load_houses(vec![plan(HOUSE, at(8, 12)), plan(OTHER, at(20, 21))]);
    world
}

/// As the scripts do, once they are loaded.
fn open(world: &mut World) -> usize {
    world.define_npc(NpcKind {
        key: "Hireling".into(),
        name: "Hireling".into(),
        bubble: 7,
        profession: Profession::Hireling,
        walks_within: 0,
        ..NpcKind::default()
    });
    world.settle_hirelings()
}

fn player(
    world: &mut World,
    character: u32,
    name: &str,
    at: Position,
    items: Vec<StoredItem>,
) -> CreatureId {
    let mut player = Player::default();
    player.level = 50;
    player.character = character;
    player.account = character;
    let mut creature = Creature::new(name, at, 500);
    creature.speed = 300;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    assert_eq!(world.equip(id, items), 0);
    id
}

fn tenant(character: u32, name: &str) -> Tenant {
    Tenant {
        character,
        account: character,
        name: name.into(),
    }
}

/// Ana owns the house and Bia stands at its entry.
fn two() -> (World, CreatureId, CreatureId) {
    let mut world = world();
    world.number_items_from(1_000);
    open(&mut world);
    let ana = player(&mut world, 1, "Ana", at(12, 12), Vec::new());
    let bia = player(&mut world, 2, "Bia", at(8, 12), Vec::new());
    world.set_house_owner(HOUSE, Some(tenant(1, "Ana")));
    world.take_events();
    (world, ana, bia)
}

/// The lamp of a hireling that is inside.
fn lamp(world: &World, id: CreatureId, number: u64) -> ItemHandle {
    let lamp = world.hireling_lamp(id, number);
    lamp.expect("it is not in its lamp")
}

fn summon(world: &mut World, id: CreatureId, number: u64) -> Result<CreatureId, Refusal> {
    let lamp = lamp(world, id, number);
    world.summon_hireling(id, lamp)?;
    Ok(world.npcs().map(|(id, _)| id).last().unwrap())
}

fn give(world: &mut World, id: CreatureId, name: &str, data: Data) {
    let player = world.creature_mut(id).unwrap().player_mut().unwrap();
    player.data.set(name, Some(data));
}

fn lamps(items: &[StoredItem]) -> Vec<u64> {
    let lamps = items.iter().filter(|it| it.type_id == HIRELING_LAMP);
    lamps.map(|it| it.id).collect()
}

fn own(states: &[HouseState]) -> &HouseState {
    states.iter().find(|it| it.record.id == HOUSE).unwrap()
}

#[test]
fn a_hireling_leaves_its_lamp_and_comes_back() {
    let (mut world, ana, bia) = two();
    let number = world.hire(ana, "Rosa", false).unwrap();
    assert_eq!(lamps(&world.belongings(ana)), [number]);
    let text = world.item_of(lamp(&world, ana, number)).unwrap();
    let text = text.attributes().unwrap().text("description").unwrap();
    assert!(text.ends_with("This magic lamp is the home of Rosa."));

    let rosa = summon(&mut world, ana, number).unwrap();
    let creature = world.creature(rosa).unwrap();
    assert_eq!((&*creature.name, creature.position()), ("Rosa", at(12, 12)));
    assert_eq!(creature.outfit.look, 1107);
    assert_eq!(world.describe_creature(ana, rosa).unwrap(), "Rosa.");
    // The lamp is with the house, and only there; both are to be saved.
    assert!(lamps(&world.belongings(ana)).is_empty());
    assert_eq!(world.take_traders(), [ana]);
    let states = world.take_house_changes();
    assert_eq!(lamps(&own(&states).items), [number]);
    assert_eq!(own(&states).items[0].place, ItemPlace::Tile(at(12, 12)));
    // Nobody sees it on the floor.
    assert_eq!(world.stack(at(12, 12)).unwrap().count(), 1);
    assert!(
        world
            .point(ana, Spot::Tile(at(12, 12)), 1, HIRELING_LAMP)
            .is_none()
    );

    assert_eq!(world.dismiss_hireling(bia, rosa), Err(Refusal::NotMaster));
    world.dismiss_hireling(ana, rosa).unwrap();
    assert!(world.creature(rosa).is_none());
    assert_eq!(world.dismiss_hireling(ana, rosa), Err(Refusal::NotMaster));
    assert_eq!(lamps(&world.belongings(ana)), [number]);
    assert_eq!(world.take_traders(), [ana]);
    assert!(own(&world.take_house_changes()).items.is_empty());
}

#[test]
fn it_only_stands_in_the_house_of_its_master() {
    let (mut world, ana, bia) = two();
    let first = world.hire(ana, "Rosa", false).unwrap();
    let second = world.hire(ana, "Otto", true).unwrap();
    let foreign = world.hire(bia, "Ivo", true).unwrap();
    let refused = |world: &mut World, id, number, place| {
        world.teleport(id, place).unwrap();
        summon(world, id, number).unwrap_err()
    };
    let inside = at(12, 12);
    assert_eq!(
        refused(&mut world, ana, first, at(8, 12)),
        Refusal::HirelingOnlyInHouse
    );
    assert_eq!(
        refused(&mut world, ana, first, at(9, 12)),
        Refusal::HirelingOnDoor
    );
    world.write_house_list(HOUSE, HouseList::Guests, "Bia");
    assert_eq!(
        refused(&mut world, bia, foreign, inside),
        Refusal::HirelingInOtherHouse
    );
    world.teleport(ana, inside).unwrap();
    summon(&mut world, ana, first).unwrap();
    assert_eq!(
        refused(&mut world, ana, second, inside),
        Refusal::HirelingThere
    );
    // The lamp of another player is of no use.
    let theirs = lamp(&world, bia, foreign);
    assert_eq!(
        world.summon_hireling(ana, theirs),
        Err(Refusal::NotPossible)
    );
    let all = world.hirelings(ana);
    assert_eq!(all.iter().filter(|it| it.is_working).count(), 1);
    assert_eq!(all.len(), 2);
}

#[test]
fn there_are_ten_at_most_wherever_they_are() {
    let (mut world, ana, _) = two();
    let numbers: Vec<_> = (0..MOST_HIRELINGS)
        .map(|turn| world.hire(ana, &format!("Rosa {turn}"), false).unwrap())
        .collect();
    summon(&mut world, ana, numbers[0]).unwrap();
    assert_eq!(
        world.hire(ana, "Eva", false),
        Err(Refusal::TooManyHirelings)
    );
    let distinct: HashSet<_> = world.hirelings(ana).iter().map(|it| it.number).collect();
    assert_eq!(distinct.len(), MOST_HIRELINGS);
}

#[test]
fn it_goes_back_to_work_after_a_restart() {
    let (mut world, ana, _) = two();
    give(&mut world, ana, "hireling-skills.banker", Data::Flag(true));
    give(&mut world, ana, "hireling-outfits.dragon", Data::Whole(1));
    let number = world.hire(ana, "Otto", true).unwrap();
    let otto = summon(&mut world, ana, number).unwrap();
    let wanted = Outfit {
        look: 1126,
        colors: [1, 2, 3, 255],
        ..Outfit::default()
    };
    world.dress_hireling(ana, otto, wanted).unwrap();
    let before = world.hireling(otto).unwrap();
    assert_eq!(before.outfit().colors, [1, 2, 3, 132]);
    let states = world.take_house_changes();

    let mut world = self::world();
    world.number_items_from(9_000);
    assert_eq!(world.furnish_houses(states, Vec::new()), 0);
    assert_eq!(world.npcs().count(), 0);
    assert_eq!(open(&mut world), 1);
    assert_eq!(world.settle_hirelings(), 0, "it already stands there");
    let (otto, creature) = world.npcs().next().unwrap();
    assert_eq!(
        (creature.outfit.look, creature.position()),
        (1126, at(12, 12))
    );
    // It knows its work, though its master is not in the world.
    assert_eq!(world.hireling(otto).unwrap(), before);
    assert!(before.knows(Job::Banker) && !before.knows(Job::Cook));
    let ana = player(&mut world, 1, "Ana", at(12, 12), Vec::new());
    assert!(world.is_master(ana, otto));
    world.dismiss_hireling(ana, otto).unwrap();
    assert_eq!(lamps(&world.belongings(ana)), [number]);
}

#[test]
fn who_loses_the_house_keeps_the_hireling() {
    let (mut world, ana, _) = two();
    let number = world.hire(ana, "Rosa", false).unwrap();
    summon(&mut world, ana, number).unwrap();
    world.set_house_owner(HOUSE, Some(tenant(2, "Bia")));
    assert_eq!(world.npcs().count(), 0);
    lamp(&world, ana, number);
    assert!(own(&world.take_house_changes()).items.is_empty());

    // The same for who is not in the world.
    world.set_house_owner(HOUSE, Some(tenant(1, "Ana")));
    world.teleport(ana, at(12, 12)).unwrap();
    summon(&mut world, ana, number).unwrap();
    world.remove_creature(ana);
    world.set_house_owner(HOUSE, None);
    let payments = world.take_payments();
    let [payment] = &payments[..] else {
        panic!("one is to be paid")
    };
    assert_eq!(payment.character, 1);
    assert_eq!(lamps(&payment.items), [number]);
    let ana = player(&mut world, 1, "Ana", at(8, 12), payment.items.clone());
    lamp(&world, ana, number);
}

#[test]
fn it_serves_only_who_is_in_the_house() {
    let (mut world, ana, bia) = two();
    world.teleport(ana, at(10, 12)).unwrap();
    let number = world.hire(ana, "Rosa", false).unwrap();
    let rosa = summon(&mut world, ana, number).unwrap();
    let heard = |world: &mut World, id| {
        while world.take_trigger().is_some() {}
        world.address(id, "hi", false);
        let mut count = 0;
        while let Some(trigger) = world.take_trigger() {
            count += usize::from(matches!(trigger, Trigger::Heard { id, .. } if id == rosa));
        }
        count
    };
    assert_eq!(heard(&mut world, ana), 1);
    // Two steps away, but on the other side of the door.
    assert_eq!(heard(&mut world, bia), 0);
    world.write_house_list(HOUSE, HouseList::Guests, "Bia");
    assert_eq!(heard(&mut world, bia), 0);
    world.teleport(bia, at(11, 12)).unwrap();
    assert_eq!(heard(&mut world, bia), 1);
    assert!(world.is_near_enough_to_talk(rosa, bia));
    world.teleport(bia, at(8, 12)).unwrap();
    assert!(!world.is_near_enough_to_talk(rosa, bia));
}

#[test]
fn each_dress_is_for_one_hireling() {
    let (mut world, ana, bia) = two();
    give(&mut world, ana, "hireling-outfits.hydra", Data::Flag(true));
    let look = |look| Outfit {
        look,
        ..Outfit::default()
    };
    let rosa = world.hire(ana, "Rosa", false).unwrap();
    let rosa = summon(&mut world, ana, rosa).unwrap();
    let otto = world.hire(ana, "Otto", true).unwrap();
    world.teleport(ana, at(12, 13)).unwrap();
    let otto = summon(&mut world, ana, otto).unwrap();
    world.dress_hireling(ana, rosa, look(1129)).unwrap();
    // It may put on again what it wears.
    world.dress_hireling(ana, rosa, look(1129)).unwrap();
    for (id, who, wanted, reason) in [
        (ana, otto, 1130, Refusal::NotPossible),
        // Of a woman, of nobody and of no hireling.
        (ana, otto, 1107, Refusal::NotPossible),
        (ana, otto, 1126, Refusal::NotPossible),
        (ana, otto, 0, Refusal::NotPossible),
        (bia, otto, 1108, Refusal::NotMaster),
    ] {
        assert_eq!(world.dress_hireling(id, who, look(wanted)), Err(reason));
    }
    give(&mut world, ana, "hireling-outfits.hydra", Data::Whole(2));
    world.dress_hireling(ana, otto, look(1130)).unwrap();
    assert_eq!(world.creature(otto).unwrap().outfit.look, 1130);
    world.teleport(ana, at(8, 12)).unwrap();
    assert_eq!(
        world.dress_hireling(ana, otto, look(1108)),
        Err(Refusal::NotPossible)
    );
}

#[test]
fn the_store_changes_only_who_is_in_the_lamp() {
    let (mut world, ana, bia) = two();
    let number = world.hire(ana, "Rosa", false).unwrap();
    assert!(!world.rename_hireling(bia, number, "Mine"));
    assert!(world.rename_hireling(ana, number, "Ruth"));
    assert!(world.change_hireling_sex(ana, number));
    let ruth = summon(&mut world, ana, number).unwrap();
    assert!(!world.rename_hireling(ana, number, "Rosa"));
    assert!(!world.change_hireling_sex(ana, number));
    let creature = world.creature(ruth).unwrap();
    assert_eq!((&*creature.name, creature.outfit.look), ("Ruth", 1108));
    // A job is for all of them, those at work too.
    assert!(!world.hireling(ruth).unwrap().knows(Job::Trader));
    give(&mut world, ana, "hireling-skills.trader", Data::Flag(true));
    world.teach_hirelings(ana);
    assert!(world.hireling(ruth).unwrap().knows(Job::Trader));
}

#[test]
fn a_damaged_lamp_is_as_a_new_one() {
    let mut attributes = Attributes::default();
    assert_eq!(Hireling::read(&attributes), None);
    Hireling::new("Rosa", false).write(&mut attributes);
    assert_eq!(
        Hireling::read(&attributes),
        Some(Hireling::new("Rosa", false))
    );
    let look = kinetix_core::Attribute::Number(-1);
    attributes.set("hireling.look", look);
    let read = Hireling::read(&attributes).unwrap();
    assert_eq!((read.outfit().look, read.outfit().colors), (1107, [132; 4]));
}
