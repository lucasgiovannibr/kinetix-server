// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Imbuements: paid once, never for nothing, and gone when their time ends.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Attribute, Attributes, ItemPlace, Position, Spot, StoredItem};
use kinetix_data::{
    imbuements,
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{Creature, CreatureId, CreatureKind, GameEvent, Imbuing, Player, World};

const GRASS: u16 = 1;
const BOOTS: u16 = 2;
const ROPE: u16 = 3;
const FEATHER: u16 = 4;
const SCROLL: u16 = 5;
const BACKPACK: u16 = 10;
const BLANK: u16 = kinetix_game::BLANK_SCROLL;

const ITEMS: &str = r#"<items>
<item id="2" name="boots"><attribute key="imbuementslot" value="2">
  <attribute key="increase speed" value="3"/><attribute key="increase capacity" value="1"/></attribute></item>
</items>"#;

const LIST: &str = r#"<imbuements>
<base id="1" name="Basic" price="5000" removecost="15000" duration="72000"/>
<base id="3" name="Powerful" price="200000" removecost="15000" duration="3"/>
<category id="3" name="Critical Hit" agressive="1"/>
<category id="10" name="Increase Speed" agressive="0"/>
<category id="17" name="Increase Capacity" agressive="0"/>
<imbuement name="Swiftness" base="3" category="10" iconid="1" premium="1">
  <attribute key="description" value="Fast."/><attribute key="effect" type="speed" value="30"/>
  <attribute key="item" value="4" count="15"/><attribute key="scroll" value="5"/></imbuement>
<imbuement name="Featherweight" base="1" category="17" iconid="2" premium="0">
  <attribute key="effect" type="capacity" value="10"/><attribute key="item" value="4" count="5"/></imbuement>
<imbuement name="Featherweight" base="3" category="17" iconid="2" premium="0">
  <attribute key="effect" type="capacity" value="30"/></imbuement>
<imbuement name="Strike" base="1" category="3" iconid="3" premium="0">
  <attribute key="effect" type="skill" value="critical" bonus="4000" chance="500"/></imbuement>
</imbuements>"#;

fn world() -> World {
    let plain = ItemType {
        takeable: true,
        weight: 100,
        ..ItemType::default()
    };
    let pile = ItemType {
        extra: Extra::Count,
        ..plain
    };
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    let wear = |place, kind| ItemType {
        wear: Some(Wear::Slot(place)),
        ..kind
    };
    let holder = ItemType {
        extra: Extra::Container,
        capacity: 20,
        ..plain
    };
    for (id, kind) in [
        (GRASS, ground),
        (BOOTS, wear(8, plain)),
        (ROPE, plain),
        (FEATHER, pile),
        (SCROLL, plain),
        (BLANK, pile),
        (BACKPACK, wear(3, holder)),
    ] {
        types.insert(id, kind);
    }
    types.apply_xml(ITEMS.as_bytes()).unwrap();
    let tiles: Vec<_> = (0..20 * 20)
        .map(|n| RawTile {
            position: Position::new(100 + n % 20, 100 + n / 20, 7),
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.imbuements = imbuements::read(LIST).unwrap();
    world.number_items_from(1);
    world.set_time(10_000);
    world
}

fn imbuer(world: &mut World, name: &str, premium: bool, gold: u64) -> CreatureId {
    let mut player = Player::default();
    player.level = 20;
    player.capacity = 1_000_000;
    player.premium_until = if premium { u32::MAX } else { 0 };
    let mut creature = Creature::new(name, Position::new(105, 105, 7), 100);
    creature.speed = 200;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.set_bank(id, gold);
    let stored = |id, place, type_id| StoredItem {
        id,
        place,
        type_id,
        count: 1,
        attributes: None,
    };
    world.equip(
        id,
        vec![
            stored(1001, ItemPlace::Body(3), BACKPACK),
            stored(1002, ItemPlace::Body(8), BOOTS),
        ],
    );
    id
}

/// Puts the boots on, or takes them off, as a key does.
fn change_boots(world: &mut World, id: CreatureId) {
    pass(world, 1);
    world.equip_by_key(id, BOOTS, None);
}

/// Takes the boots off and chooses them.
fn choose_boots(world: &mut World, id: CreatureId) {
    change_boots(world, id);
    assert!(world.worn_handle(id, 8).is_none());
    world.open_imbuing(id);
    world.choose_to_imbue(id, (Spot::Body(0), 0, BOOTS));
    assert!(matches!(world.imbuing(id), Some(Imbuing::Item(_))));
}

/// Name and seconds left of what the boots have.
fn on_boots(world: &World, id: CreatureId) -> Vec<Option<(String, u32)>> {
    let chosen = || match world.imbuing(id) {
        Some(Imbuing::Item(handle)) => Some(handle),
        _ => None,
    };
    let boots = world.item_of(world.worn_handle(id, 8).or_else(chosen).unwrap());
    let there = world.imbued(boots.unwrap());
    let known = there.map(|it| it.map(|(it, seconds)| (it.name.to_string(), seconds)));
    known.collect()
}

fn pass(world: &mut World, seconds: u64) -> Vec<GameEvent> {
    let end = world.now() + seconds * 1000;
    while let Some(when) = world.next_due_at().filter(|&when| when <= end) {
        world.take_due(when);
    }
    world.set_time(end);
    while world.take_trigger().is_some() {}
    world.take_events()
}

#[test]
fn a_player_pays_once_and_gets_it_until_it_ends() {
    let mut world = world();
    let me = imbuer(&mut world, "Ana", true, 200_000);
    world.give(me, FEATHER, 20).unwrap();
    let speed = |world: &World| world.creature(me).unwrap().pace();
    let before = speed(&world);

    // Without the window nothing happens.
    world.imbue(me, 0, 1);
    assert_eq!(on_boots(&world, me), [None, None]);

    choose_boots(&mut world, me);
    world.imbue(me, 0, 1);
    assert_eq!(world.bank(me), 0);
    assert_eq!(world.count_carried(me, FEATHER, None), 5);
    assert_eq!(
        on_boots(&world, me),
        [Some(("Powerful Swiftness".into(), 3)), None]
    );

    // The same kind twice, or a place that is taken, costs nothing.
    world.set_bank(me, 1_000_000);
    world.give(me, FEATHER, 50).unwrap();
    for place in [0, 1, 2, 9] {
        world.imbue(me, place, 1);
    }
    world.imbue(me, 0, 2);
    assert_eq!(world.bank(me), 1_000_000);
    assert_eq!(world.count_carried(me, FEATHER, None), 55);

    // It works and runs out only while worn, even without a fight.
    assert_eq!(speed(&world), before);
    change_boots(&mut world, me);
    assert_eq!(speed(&world), before + 30);
    pass(&mut world, 5);
    assert_eq!(on_boots(&world, me), [None, None]);
    assert_eq!(speed(&world), before);
}

#[test]
fn only_what_is_allowed_can_be_put_on() {
    let mut world = world();
    let free = imbuer(&mut world, "Bia", false, 1_000_000);
    world.give(free, FEATHER, 50).unwrap();
    choose_boots(&mut world, free);
    let what = world.imbuing(free).unwrap();
    // Not for premium, not too strong for the boots, and nothing they refuse.
    let offered = world.imbuements_for(free, what);
    let numbers: Vec<_> = offered.iter().map(|it| it.number).collect();
    assert_eq!(numbers, [2]);
    for number in [0, 1, 3, 4, 99] {
        world.imbue(free, 0, number);
    }
    assert_eq!(on_boots(&world, free), [None, None]);
    assert_eq!(world.bank(free), 1_000_000);

    let capacity = world.whole_capacity(free);
    world.imbue(free, 1, 2);
    assert_eq!(world.bank(free), 995_000);
    change_boots(&mut world, free);
    assert_eq!(world.whole_capacity(free), capacity + capacity / 10);

    // Taking it off costs too, and only if it can be paid.
    choose_boots(&mut world, free);
    world.set_bank(free, 14_999);
    world.take_imbuement(free, 1);
    assert!(on_boots(&world, free)[1].is_some());
    world.set_bank(free, 15_000);
    world.take_imbuement(free, 1);
    assert_eq!(on_boots(&world, free), [None, None]);
    assert_eq!(world.bank(free), 0);
}

#[test]
fn what_is_worn_cannot_be_chosen() {
    let mut world = world();
    let me = imbuer(&mut world, "Ana", true, 200_000);
    world.open_imbuing(me);
    world.choose_to_imbue(me, (Spot::Body(8), 0, BOOTS));
    assert_eq!(world.imbuing(me), Some(Imbuing::Choosing));
}

#[test]
fn what_cannot_be_paid_takes_nothing() {
    let mut world = world();
    let me = imbuer(&mut world, "Ana", true, 199_999);
    world.give(me, FEATHER, 20).unwrap();
    choose_boots(&mut world, me);
    world.imbue(me, 0, 1);
    assert_eq!(world.count_carried(me, FEATHER, None), 20);
    world.set_bank(me, 200_000);
    world.take_carried(me, FEATHER, 6, None).unwrap();
    world.imbue(me, 0, 1);
    assert_eq!(world.bank(me), 200_000);
    assert_eq!(on_boots(&world, me), [None, None]);
}

#[test]
fn a_scroll_is_written_and_used_once() {
    let mut world = world();
    let me = imbuer(&mut world, "Ana", true, 400_000);
    world.give(me, FEATHER, 30).unwrap();
    world.open_imbuing(me);
    world.choose_scrolls(me);
    world.imbue(me, 0, 1);
    assert_eq!(world.bank(me), 400_000, "there is nothing to write on");
    world.give(me, BLANK, 1).unwrap();
    world.imbue(me, 0, 1);
    let left = |world: &World, type_id| world.count_carried(me, type_id, None);
    assert_eq!((left(&world, BLANK), left(&world, SCROLL)), (0, 1));
    assert_eq!((left(&world, FEATHER), world.bank(me)), (15, 200_000));

    let boots = world.worn_handle(me, 8).unwrap();
    let scroll = world.create_item(SCROLL, 1).unwrap();
    assert!(world.use_imbuing_scroll(me, boots, scroll).is_err());
    world.take_carried(me, SCROLL, 1, None).unwrap();
    world.hand_over(me, scroll).unwrap();
    assert!(world.use_imbuing_scroll(me, scroll, scroll).is_err());
    world.use_imbuing_scroll(me, boots, scroll).unwrap();
    assert_eq!(left(&world, SCROLL), 0);
    assert!(world.use_imbuing_scroll(me, boots, scroll).is_err());
    assert_eq!(on_boots(&world, me).iter().flatten().count(), 1);

    assert!(world.clear_imbuements(me, boots));
    assert!(!world.clear_imbuements(me, boots));
}

#[test]
fn a_strange_number_does_no_harm() {
    let mut world = world();
    let me = imbuer(&mut world, "Ana", true, 0);
    let boots = world.worn_handle(me, 8).unwrap();
    for wrong in [
        i64::MIN,
        -1,
        i64::MAX,
        0,
        Attributes::pack_imbuement(999, 5),
        Attributes::pack_imbuement(1, 0),
    ] {
        world.set_attribute(
            boots,
            Attributes::IMBUEMENTS[0],
            Some(Attribute::Number(wrong)),
        );
        pass(&mut world, 2);
        assert_eq!(on_boots(&world, me), [None, None], "{wrong}");
    }
}
