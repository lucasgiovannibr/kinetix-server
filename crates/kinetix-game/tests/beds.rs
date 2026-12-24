// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Sleeping in the beds of houses, and training while away.

#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

use kinetix_core::{Attributes, Data, ItemPlace, Position, Spot, StoredItem, Tenant};
use kinetix_data::{
    houses::HousePlan,
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, GameEvent, HouseList, Player, Refusal, UseOn, UseOrder,
    World,
};

const NOW: u64 = 1_800_000_000;
const HOUR: u64 = 3600;
const FLOOR: u16 = 1;
const PILLOW: u16 = 10;
const BLANKET: u16 = 11;
const HER_PILLOW: u16 = 12;
const HER_BLANKET: u16 = 13;
const HIS_PILLOW: u16 = 14;
const HIS_BLANKET: u16 = 15;
const KIT: u16 = 23398;
const HOUSE: u32 = 7;

const FILE: &str = r#"<items>
<item id="10" name="log bed"><attribute key="type" value="bed"/><attribute key="bedpart" value="pillow"/>
 <attribute key="bedpartof" value="11"/><attribute key="partnerdirection" value="south"/>
 <attribute key="femaletransformto" value="12"/><attribute key="maletransformto" value="14"/>
 <attribute key="rotateto" value="10"/><attribute key="wrapableto" value="23398"/></item>
<item id="11" name="log bed"><attribute key="type" value="bed"/><attribute key="bedpart" value="blanket"/>
 <attribute key="bedpartof" value="10"/><attribute key="partnerdirection" value="north"/>
 <attribute key="maletransformto" value="15"/><attribute key="femaletransformto" value="13"/>
 <attribute key="wrapableto" value="23398"/></item>
<item id="12" name="log bed"><attribute key="type" value="bed"/><attribute key="bedpart" value="pillow"/>
 <attribute key="bedpartof" value="13"/><attribute key="partnerdirection" value="south"/>
 <attribute key="maletransformto" value="14"/><attribute key="rotateto" value="12"/>
 <attribute key="wrapableto" value="23398"/></item>
<item id="13" name="log bed"><attribute key="type" value="bed"/><attribute key="bedpart" value="blanket"/>
 <attribute key="bedpartof" value="12"/><attribute key="partnerdirection" value="north"/>
 <attribute key="maletransformto" value="15"/><attribute key="wrapableto" value="23398"/></item>
<item id="14" name="log bed"><attribute key="type" value="bed"/><attribute key="bedpart" value="pillow"/>
 <attribute key="bedpartof" value="15"/><attribute key="partnerdirection" value="south"/>
 <attribute key="maletransformto" value="10"/><attribute key="wrapableto" value="23398"/></item>
<item id="15" name="log bed"><attribute key="type" value="bed"/><attribute key="bedpart" value="blanket"/>
 <attribute key="bedpartof" value="14"/><attribute key="partnerdirection" value="north"/>
 <attribute key="maletransformto" value="11"/><attribute key="wrapableto" value="23398"/></item>
</items>"#;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// The house goes from (5, 5) to (9, 9), with the bed in a corner.
const HEAD: (u16, u16) = (5, 5);
const FEET: (u16, u16) = (5, 6);

fn world() -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        ground_speed: 150,
        layer: Layer::Ground,
        ..ItemType::default()
    };
    types.insert(FLOOR, ground);
    for id in PILLOW..=HIS_BLANKET {
        let bed = ItemType {
            blocks: true,
            packs: true,
            fixed: id >= HER_PILLOW,
            ..ItemType::default()
        };
        types.insert(id, bed);
    }
    let kit = ItemType {
        takeable: true,
        ..ItemType::default()
    };
    types.insert(KIT, kit);
    types.apply_xml(FILE.as_bytes()).unwrap();
    let tiles = (0..400).map(|n| {
        let (x, y) = (n % 20, n / 20);
        let inside = (5..10).contains(&x) && (5..10).contains(&y);
        RawTile {
            position: at(x, y),
            items: vec![RawItem {
                type_id: FLOOR,
                details: None,
            }],
            house_id: if inside { HOUSE } else { 0 },
            ..RawTile::default()
        }
    });
    let map = BaseMap::from_tiles(&tiles.collect::<Vec<_>>(), &types).unwrap();
    let mut world = World::new(map, types);
    world.set_epoch(NOW);
    world.load_houses(vec![HousePlan {
        id: HOUSE,
        client_id: 70,
        name: "Small House".into(),
        entry: at(2, 2),
        town: 1,
        rent: 100,
        size: 25,
        beds: 1,
        is_guildhall: false,
    }]);
    world.number_items_from(1_000_000);
    world
}

fn person(character: u32, name: &str) -> Creature {
    let mut player = Player::default();
    player.level = 50;
    player.vocation = 4;
    player.premium_until = u32::MAX;
    player.character = character;
    player.account = character;
    player.is_male = character == 1;
    player.max_mana = 10_000;
    player.soul = 10;
    let mut creature = Creature::new(name, at(6, 6), 10_000);
    creature.speed = 300;
    creature.kind = CreatureKind::Player(Box::new(player));
    creature.change_health(-9_900);
    creature
}

fn come(world: &mut World, character: u32, name: &str, place: Position) -> CreatureId {
    let id = world.enter(person(character, name), [place]).unwrap();
    world.get_up(id);
    id
}

/// Ari owns a house with a bed, and Bia is a guest there.
fn two() -> (World, CreatureId, CreatureId) {
    let mut world = world();
    let owner = Tenant {
        character: 1,
        account: 1,
        name: "Ari".into(),
    };
    world.set_house_owner(HOUSE, Some(owner));
    world.write_house_list(HOUSE, HouseList::Guests, "Bia");
    for (type_id, (x, y)) in [(PILLOW, HEAD), (BLANKET, FEET)] {
        let half = world.create_item(type_id, 1).unwrap();
        world.lay_down(at(x, y), half).unwrap();
    }
    let ari = come(&mut world, 1, "Ari", at(6, 6));
    let bia = come(&mut world, 2, "Bia", at(6, 5));
    world.take_events();
    (world, ari, bia)
}

fn beds(world: &World) -> [u16; 2] {
    [HEAD, FEET].map(|(x, y)| {
        let stack = world.stack(at(x, y)).unwrap();
        stack.map(|item| item.type_id()).last().unwrap()
    })
}

fn touch(world: &mut World, id: CreatureId, (x, y): (u16, u16)) -> Vec<GameEvent> {
    let type_id = beds(world)[usize::from((x, y) == FEET)];
    let order = UseOrder {
        spot: Spot::Tile(at(x, y)),
        type_id,
        stack: 1,
        on: UseOn::Itself { window: 0 },
    };
    world.use_by_default(id, order);
    world.take_events()
}

fn refused(events: &[GameEvent]) -> Option<Refusal> {
    events.iter().find_map(|event| match event {
        GameEvent::Refused { reason, .. } => Some(*reason),
        _ => None,
    })
}

/// Lies down to train with a sword, and leaves.
fn sleep(world: &mut World, id: CreatureId) {
    let events = touch(world, id, HEAD);
    let asked = |event: &GameEvent| matches!(event, GameEvent::TrainingOffered { .. });
    assert!(events.iter().any(asked));
    world.choose_training(id, 1).unwrap();
    assert_eq!(world.take_leavers(), [id]);
    assert_eq!(world.return_place(id), Some(at(HEAD.0, HEAD.1)));
    assert!(world.trains_away(id));
    world.remove_creature(id);
    world.take_events();
}

#[test]
fn who_sleeps_recovers_while_there_is_food() {
    let (mut world, _, bia) = two();
    sleep(&mut world, bia);
    assert_eq!(beds(&world), [HER_PILLOW, HER_BLANKET]);
    world.set_epoch(NOW + 2 * HOUR);
    // As it comes back it is still hungry or not as it left.
    let place = at(HEAD.0, HEAD.1);
    let bia = world.enter(person(2, "Bia"), [place]).unwrap();
    assert_eq!(world.creature(bia).unwrap().position(), place);
    // Ten minutes of food last fifty in a bed.
    assert!(world.feed(bia, 600));
    world.get_up(bia);
    assert_eq!(beds(&world), [PILLOW, BLANKET]);
    let creature = world.creature(bia).unwrap();
    assert_eq!(creature.health(), 100 + 200);
    let player = creature.player().unwrap();
    assert_eq!(player.mana, 200);
    assert_eq!(player.soul, 10 + 8);
    assert_eq!(world.food_left(bia), 0);
}

#[test]
fn food_that_was_not_needed_is_left() {
    let (mut world, ari, _) = two();
    sleep(&mut world, ari);
    assert_eq!(beds(&world), [HIS_PILLOW, HIS_BLANKET]);
    world.set_epoch(NOW + 600);
    let ari = world.enter(person(1, "Ari"), [at(5, 5)]).unwrap();
    assert!(world.feed(ari, 600));
    world.get_up(ari);
    assert_eq!(world.food_left(ari), 600 - 120);
    assert_eq!(world.creature(ari).unwrap().health(), 100 + 40);
    // It got up only once.
    world.get_up(ari);
    assert_eq!(world.creature(ari).unwrap().health(), 100 + 40);
}

#[test]
fn only_the_owner_puts_a_sleeper_out() {
    let (mut world, ari, bia) = two();
    sleep(&mut world, ari);
    assert_eq!(
        refused(&touch(&mut world, bia, HEAD)),
        Some(Refusal::CannotUse)
    );
    assert_eq!(beds(&world), [HIS_PILLOW, HIS_BLANKET]);

    let (mut world, ari, bia) = two();
    sleep(&mut world, bia);
    world.set_epoch(NOW + HOUR);
    assert_eq!(refused(&touch(&mut world, ari, FEET)), None);
    assert_eq!(beds(&world), [PILLOW, BLANKET]);
    // The hour she slept waits for her, but not the ones after it.
    world.set_epoch(NOW + 5 * HOUR);
    let bia = world.enter(person(2, "Bia"), [at(5, 5)]).unwrap();
    let place = world.creature(bia).unwrap().position();
    assert_eq!(world.house_at(place).map(|it| it.plan.id), Some(HOUSE));
    assert_ne!(place, at(5, 5));
    assert!(world.feed(bia, 1100));
    world.get_up(bia);
    assert_eq!(world.creature(bia).unwrap().health(), 100 + 240);
    assert_eq!(world.data.get("beds.slept.2"), None::<&Data>);
}

#[test]
fn beds_are_for_guests_with_premium() {
    let (mut world, _, bia) = two();
    let player = |world: &mut World, until| {
        let creature = world.creature_mut(bia).unwrap();
        creature.player_mut().unwrap().premium_until = until;
    };
    player(&mut world, 0);
    assert_eq!(
        refused(&touch(&mut world, bia, HEAD)),
        Some(Refusal::NeedsPremium)
    );
    player(&mut world, u32::MAX);
    assert_eq!(refused(&touch(&mut world, bia, FEET)), None);
    // It ended while she was choosing.
    player(&mut world, 0);
    assert_eq!(world.choose_training(bia, 1), Err(Refusal::NeedsPremium));
    assert!(!world.trains_away(bia));
    // And nobody answers twice, or without a question.
    player(&mut world, u32::MAX);
    assert_eq!(world.choose_training(bia, 1), Err(Refusal::NotPossible));
    assert!(world.take_leavers().is_empty());
}

#[test]
fn half_a_bed_is_no_bed() {
    let (mut world, ari, _) = two();
    let feet = world.point(ari, Spot::Tile(at(5, 6)), 1, BLANKET).unwrap();
    let feet = world.hold(&feet).unwrap();
    world.remove_item(feet, None).unwrap();
    let order = UseOrder {
        spot: Spot::Tile(at(5, 5)),
        type_id: PILLOW,
        stack: 1,
        on: UseOn::Itself { window: 0 },
    };
    world.take_events();
    world.use_by_default(ari, order);
    assert_eq!(refused(&world.take_events()), Some(Refusal::CannotUse));
}

#[test]
fn the_choice_is_made_beside_the_trainer() {
    let (mut world, ari, _) = two();
    for wrong in [0, 7, 255] {
        world.offer_training(ari, at(7, 7));
        assert_eq!(world.choose_training(ari, wrong), Err(Refusal::NotPossible));
    }
    world.offer_training(ari, at(8, 8));
    assert_eq!(world.choose_training(ari, 1), Err(Refusal::TooFarAway));
    // Magic, which comes after all skills.
    world.offer_training(ari, at(7, 7));
    assert_eq!(world.choose_training(ari, 5), Ok(()));
    let player = world.creature(ari).unwrap().player().unwrap();
    assert_eq!(
        player.data.get("offline_training_skill"),
        Some(&Data::Whole(7))
    );
    assert_eq!(world.take_leavers(), [ari]);
}

#[test]
fn a_bed_in_use_is_not_turned_and_wakes_who_is_in_it_when_packed() {
    let (mut world, ari, bia) = two();
    sleep(&mut world, bia);
    let spot = Spot::Tile(at(5, 5));
    world.rotate(ari, spot, 1, HER_PILLOW, 0);
    assert_eq!(refused(&world.take_events()), Some(Refusal::NotPossible));
    world.set_epoch(NOW + HOUR);
    world.pack_item(ari, (spot, 1, HER_PILLOW), 0);
    assert_eq!(beds(&world), [KIT, BLANKET]);
    assert_eq!(world.data.get("beds.slept.2"), Some(&Data::Whole(3600)));
}

#[test]
fn a_house_that_changes_hands_wakes_everyone() {
    let (mut world, _, bia) = two();
    sleep(&mut world, bia);
    world.set_epoch(NOW + HOUR);
    world.set_house_owner(HOUSE, None);
    assert_eq!(world.data.get("beds.slept.2"), Some(&Data::Whole(3600)));
    assert!(
        world
            .stack(at(5, 5))
            .unwrap()
            .all(|item| item.type_id() == FLOOR)
    );
}

fn restarted(world: &mut World, change: impl Fn(&mut StoredItem)) -> World {
    let mut states = world.take_house_changes();
    for item in states.iter_mut().flat_map(|state| &mut state.items) {
        assert!(matches!(item.place, ItemPlace::Tile(_)));
        change(item);
    }
    let mut next = self::world();
    assert_eq!(next.furnish_houses(states, Vec::new()), 0);
    next
}

#[test]
fn sleepers_are_still_there_after_a_restart() {
    let (mut world, _, bia) = two();
    sleep(&mut world, bia);
    let mut world = restarted(&mut world, |_| {});
    assert_eq!(beds(&world), [HER_PILLOW, HER_BLANKET]);
    world.set_epoch(NOW + HOUR);
    let bia = come(&mut world, 2, "Bia", at(5, 5));
    assert_eq!(world.creature(bia).unwrap().position(), at(5, 5));
    assert_eq!(beds(&world), [PILLOW, BLANKET]);
}

#[test]
fn a_bed_taken_by_nobody_is_free_after_a_restart() {
    let (mut world, _, bia) = two();
    sleep(&mut world, bia);
    let world = restarted(&mut world, |item| {
        if let Some(attributes) = &mut item.attributes {
            attributes.remove(Attributes::SLEEPER);
        }
    });
    assert_eq!(beds(&world), [PILLOW, BLANKET]);
}

#[test]
fn both_halves_of_the_only_bed_are_put_up() {
    let (mut world, ari, _) = two();
    let pack = |world: &mut World, (x, y), type_id| {
        world.pack_item(ari, (Spot::Tile(at(x, y)), 1, type_id), 0);
        refused(&world.take_events())
    };
    assert_eq!(pack(&mut world, HEAD, PILLOW), None);
    assert_eq!(pack(&mut world, FEET, BLANKET), None);
    assert_eq!(beds(&world), [KIT, KIT]);
    assert_eq!(pack(&mut world, HEAD, KIT), None);
    assert_eq!(pack(&mut world, FEET, KIT), None);
    assert_eq!(beds(&world), [PILLOW, BLANKET]);
    // A third half would begin another bed.
    let third = world.create_item(PILLOW, 1).unwrap();
    world.lay_down(at(7, 6), third).unwrap();
    assert_eq!(pack(&mut world, (7, 6), PILLOW), None);
    assert_eq!(pack(&mut world, (7, 6), KIT), Some(Refusal::TooManyBeds));
}
