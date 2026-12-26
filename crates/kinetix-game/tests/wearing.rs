// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Rings and amulets: they work only while worn, last what they should and
//! never give their time or charges back.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Attribute, Attributes, Element, ItemPlace, Position, StoredItem};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Affliction, Ailment, Aim, Blow, Creature, CreatureId, CreatureKind, Dose, GameEvent, Player,
    Strike, Work, World,
};

const GRASS: u16 = 1;
const SWORD_RING: u16 = 2;
const SWORD_RING_WORN: u16 = 3;
const STEALTH: u16 = 4;
const STEALTH_WORN: u16 = 5;
const LIFE: u16 = 6;
const LIFE_WORN: u16 = 7;
const AMULET: u16 = 8;
const BOOTS: u16 = 9;
const BOOTS_WORN: u16 = 10;
const BOOTS_SPENT: u16 = 11;
const ENERGY: u16 = 12;
const ENERGY_WORN: u16 = 13;
const DWARVEN: u16 = 14;
const DWARVEN_WORN: u16 = 15;
const TORCH: u16 = 16;
const STUB: u16 = 17;
const HIGH_AMULET: u16 = 18;
const TERRA_BOOTS: u16 = 19;
const BACKPACK: u16 = 20;

const NECKLACE: u8 = 2;
const HAND: u8 = 6;
const FEET: u8 = 8;
const RING: u8 = 9;

const ITEMS: &str = r#"<items>
<item id="2" name="sword ring"><attribute key="transformequipto" value="3"/>
  <attribute key="stopduration" value="1"/><attribute key="showduration" value="1"/></item>
<item id="3" name="sword ring"><attribute key="skillsword" value="4"/><attribute key="duration" value="10"/>
  <attribute key="transformdeequipto" value="2"/><attribute key="decayto" value="0"/>
  <attribute key="showduration" value="1"/></item>
<item id="4" name="stealth ring"><attribute key="transformequipto" value="5"/>
  <attribute key="stopduration" value="1"/></item>
<item id="5" name="stealth ring"><attribute key="invisible" value="1"/>
  <attribute key="duration" value="600"/><attribute key="decayto" value="0"/></item>
<item id="6" name="life ring"><attribute key="transformequipto" value="7"/>
  <attribute key="stopduration" value="1"/></item>
<item id="7" name="life ring"><attribute key="healthgain" value="2"/><attribute key="healthticks" value="6000"/>
  <attribute key="duration" value="1200"/><attribute key="decayto" value="0"/></item>
<item id="8" name="stone skin amulet"><attribute key="absorbpercentphysical" value="80"/>
  <attribute key="absorbpercentfire" value="-10"/><attribute key="charges" value="5"/></item>
<item id="9" name="soft boots"><attribute key="transformequipto" value="10"/>
  <attribute key="stopduration" value="1"/></item>
<item id="10" name="soft boots"><attribute key="speed" value="30"/><attribute key="duration" value="3"/>
  <attribute key="transformdeequipto" value="9"/><attribute key="decayto" value="11"/></item>
<item id="11" name="worn soft boots"/>
<item id="12" name="energy ring"><attribute key="transformequipto" value="13"/>
  <attribute key="stopduration" value="1"/></item>
<item id="13" name="energy ring"><attribute key="manashield" value="1"/><attribute key="level" value="10"/>
  <attribute key="duration" value="600"/><attribute key="decayto" value="0"/></item>
<item id="14" name="dwarven ring"><attribute key="transformequipto" value="15"/>
  <attribute key="stopduration" value="1"/></item>
<item id="15" name="dwarven ring"><attribute key="suppressdrunk" value="1"/>
  <attribute key="duration" value="3600"/><attribute key="decayto" value="0"/></item>
<item id="16" name="torch"><attribute key="duration" value="60"/><attribute key="decayto" value="17"/></item>
<item id="18" name="high amulet"><attribute key="absorbpercentearth" value="50"/>
  <attribute key="charges" value="5"/><attribute key="level" value="50"/></item>
<item id="19" name="terra boots"><attribute key="absorbpercentearth" value="50"/></item>
</items>"#;

fn world() -> World {
    let plain = ItemType {
        takeable: true,
        weight: 100,
        ..ItemType::default()
    };
    let timed = |place| ItemType {
        extra: Extra::Duration,
        wear: Some(Wear::Slot(place)),
        ..plain
    };
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(GRASS, ground);
    for ring in [
        SWORD_RING,
        SWORD_RING_WORN,
        STEALTH,
        STEALTH_WORN,
        LIFE,
        LIFE_WORN,
        ENERGY,
        ENERGY_WORN,
        DWARVEN,
        DWARVEN_WORN,
    ] {
        types.insert(ring, timed(RING));
    }
    for boots in [BOOTS, BOOTS_WORN, BOOTS_SPENT, TERRA_BOOTS] {
        types.insert(boots, timed(FEET));
    }
    let amulet = ItemType {
        extra: Extra::Charges,
        ..timed(NECKLACE)
    };
    types.insert(AMULET, amulet);
    types.insert(HIGH_AMULET, amulet);
    types.insert(TORCH, plain);
    types.insert(STUB, plain);
    let backpack = ItemType {
        extra: Extra::Container,
        capacity: 20,
        ..timed(3)
    };
    types.insert(BACKPACK, backpack);
    types.apply_xml(ITEMS.as_bytes()).unwrap();
    let tiles: Vec<_> = (0..20 * 20)
        .map(|n| RawTile {
            position: Position::new(100 + n % 20, 100 + n / 20, 7),
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            // The first tile is a protection zone.
            flags: u32::from(n == 0),
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1);
    world.set_time(10_000);
    world
}

fn stored(id: u64, place: ItemPlace, type_id: u16, count: u16) -> StoredItem {
    StoredItem {
        id,
        place,
        type_id,
        count,
        attributes: None,
    }
}

fn wearer(world: &mut World, name: &str, mut items: Vec<StoredItem>) -> CreatureId {
    let mut player = Player::default();
    player.level = 20;
    player.capacity = 1_000_000;
    player.mana = 500;
    player.max_mana = 500;
    let mut creature = Creature::new(name, Position::new(105, 105, 7), 1_000);
    creature.speed = 200;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    items.insert(0, stored(1_001, ItemPlace::Body(3), BACKPACK, 1));
    assert_eq!(world.equip(id, items), 0);
    id
}

/// One with something in the backpack.
fn owner(world: &mut World, type_id: u16) -> CreatureId {
    let inside = stored(1_002, ItemPlace::Inside(1_001), type_id, 1);
    wearer(world, "Ana", vec![inside])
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

/// Puts on, or takes off, as a key does. Waits for the pause of it.
fn press(world: &mut World, id: CreatureId, type_id: u16) {
    pass(world, 1);
    world.equip_by_key(id, type_id, None);
}

fn worn(world: &World, id: CreatureId, slot: u8) -> Option<u16> {
    world.worn(id, slot).map(|look| look.type_id)
}

/// Type, amount and time left of everything but the backpack.
fn things(world: &World, id: CreatureId) -> Vec<(u16, u16, Option<i64>)> {
    let own = world.belongings(id).into_iter();
    own.filter(|item| item.type_id != BACKPACK)
        .map(|item| {
            let left = item.attributes.as_ref();
            let left = left.and_then(|it| it.number(Attributes::DURATION));
            (item.type_id, item.count, left)
        })
        .collect()
}

fn hit(world: &mut World, id: CreatureId, element: Element, amount: u32) {
    let strike = Strike {
        blow: Blow {
            element,
            amount: Some((amount, amount)),
            ..Blow::default()
        },
        ..Strike::default()
    };
    world.strike(None, Aim::Creature(id), &strike);
    while world.take_trigger().is_some() {}
}

#[test]
fn a_ring_works_while_worn_and_keeps_its_time_when_taken_off() {
    let mut world = world();
    let me = owner(&mut world, SWORD_RING);
    let sword = |world: &World| world.skill_level(me, 2);
    let before = sword(&world);
    press(&mut world, me, SWORD_RING);
    assert_eq!(worn(&world, me, RING), Some(SWORD_RING_WORN));
    assert_eq!(sword(&world), before + 4);

    pass(&mut world, 4);
    // The key may have the type of the worn one.
    world.equip_by_key(me, SWORD_RING_WORN, None);
    assert_eq!(sword(&world), before);
    assert_eq!(things(&world, me), [(SWORD_RING, 1, Some(6_000))]);
    pass(&mut world, 100);
    assert_eq!(things(&world, me), [(SWORD_RING, 1, Some(6_000))]);

    // It goes on from there, and leaves nothing.
    press(&mut world, me, SWORD_RING);
    let events = pass(&mut world, 5);
    assert_eq!(worn(&world, me, RING), Some(SWORD_RING_WORN));
    assert!(
        !events
            .iter()
            .any(|it| matches!(it, GameEvent::Wasted { .. }))
    );
    let events = pass(&mut world, 1);
    assert_eq!(things(&world, me), []);
    assert_eq!(sword(&world), before);
    let used = |it: &&GameEvent| {
        matches!(
            it,
            GameEvent::Wasted {
                type_id: SWORD_RING,
                ..
            }
        )
    };
    assert_eq!(events.iter().filter(used).count(), 1);
}

#[test]
fn the_time_is_saved_and_an_old_save_is_put_right() {
    let mut world = world();
    // Saved before rings changed when put on.
    let old = vec![
        stored(1_002, ItemPlace::Body(RING), SWORD_RING, 1),
        stored(1_003, ItemPlace::Inside(1_001), STEALTH_WORN, 1),
    ];
    let me = wearer(&mut world, "Ana", old);
    let mut all = things(&world, me);
    all.sort_unstable();
    assert_eq!(all, [(SWORD_RING_WORN, 1, None), (STEALTH, 1, None)]);
    pass(&mut world, 3);
    let saved = world.belongings(me);
    world.remove_creature(me);
    pass(&mut world, 500);

    let again = wearer(&mut world, "Ana", saved.into_iter().skip(1).collect());
    let left = |world: &World| things(world, again).iter().find_map(|it| it.2);
    let before = left(&world).unwrap();
    assert!((6_000..=8_000).contains(&before), "{before}");
    pass(&mut world, 2);
    assert_eq!(left(&world), Some(before - 2_000));
}

#[test]
fn what_a_ring_gives_ends_with_it() {
    let mut world = world();
    let me = owner(&mut world, STEALTH);
    press(&mut world, me, STEALTH);
    assert!(world.creature(me).unwrap().is_invisible());
    // Only taking it off shows its owner again.
    world.cure(me, Ailment::Invisible);
    assert!(world.creature(me).unwrap().is_invisible());
    assert_eq!(world.lasting_conditions(me), []);
    press(&mut world, me, STEALTH);
    assert!(!world.creature(me).unwrap().is_invisible());

    // Without the level it only wastes time.
    let me = owner(&mut world, ENERGY);
    press(&mut world, me, ENERGY);
    assert!(world.has_condition(me, Ailment::ManaShield));
    hit(&mut world, me, Element::Fire, 100);
    let player = world.creature(me).unwrap();
    assert_eq!(
        (player.health(), player.player().unwrap().mana),
        (1_000, 400)
    );
    let player = world.creature_mut(me).unwrap().player_mut().unwrap();
    player.level = 9;
    pass(&mut world, 2);
    assert!(!world.has_condition(me, Ailment::ManaShield));
}

#[test]
fn a_life_ring_heals_without_being_food() {
    let mut world = world();
    let me = owner(&mut world, LIFE);
    press(&mut world, me, LIFE);
    hit(&mut world, me, Element::Fire, 100);
    let hurt = world.creature(me).unwrap().health();
    pass(&mut world, 31);
    assert_eq!(world.creature(me).unwrap().health(), hurt + 10);
    assert_eq!(world.food_left(me), 0);
    assert!(world.feed(me, 60), "its owner may still eat");
    assert_eq!(world.food_left(me), 60);
    press(&mut world, me, LIFE);
    assert!(world.has_condition(me, Ailment::Regeneration), "the food");
}

#[test]
fn a_dwarven_ring_makes_drinks_harmless() {
    let mut world = world();
    let me = owner(&mut world, DWARVEN);
    let drink = Affliction::simple(Ailment::Drunk, Some(60_000));
    assert!(world.afflict(me, &drink, None));
    press(&mut world, me, DWARVEN);
    assert!(!world.has_condition(me, Ailment::Drunk));
    assert!(!world.afflict(me, &drink, None));
    press(&mut world, me, DWARVEN);
    assert!(world.afflict(me, &drink, None));
}

#[test]
fn boots_turn_into_worn_ones() {
    let mut world = world();
    let me = owner(&mut world, BOOTS);
    let pace = world.creature(me).unwrap().pace();
    press(&mut world, me, BOOTS);
    assert_eq!(world.creature(me).unwrap().pace(), pace + 30);
    pass(&mut world, 5);
    assert_eq!(things(&world, me), [(BOOTS_SPENT, 1, None)]);
    assert_eq!(worn(&world, me, FEET), Some(BOOTS_SPENT));
    assert_eq!(world.creature(me).unwrap().pace(), pace);
}

#[test]
fn an_amulet_loses_a_charge_only_for_what_it_stops() {
    let mut world = world();
    let amulet = stored(1_002, ItemPlace::Body(NECKLACE), AMULET, 3);
    let me = wearer(&mut world, "Ana", vec![amulet]);
    let left = |world: &World| world.worn(me, NECKLACE).map(|look| look.count);
    let health = |world: &World| world.creature(me).unwrap().health();

    hit(&mut world, me, Element::Fire, 10);
    hit(&mut world, me, Element::Ice, 10);
    assert_eq!(left(&world), Some(3), "nothing it protects from");
    let before = health(&world);
    hit(&mut world, me, Element::Physical, 100);
    assert_eq!((left(&world), health(&world)), (Some(2), before - 20));

    hit(&mut world, me, Element::Physical, 1);
    assert_eq!(left(&world), Some(2), "what does no harm wears nothing");

    // Bleeding counts each time, and the last charge ends it.
    let bleeding = Affliction {
        work: Work::Damage {
            dose: Dose::Rounds(vec![10; 2]),
            every_ms: 1_000,
            delayed: false,
        },
        ..Affliction::simple(Ailment::Bleeding, None)
    };
    world.afflict(me, &bleeding, None);
    let events = pass(&mut world, 4);
    assert_eq!(left(&world), None);
    let used = |it: &GameEvent| {
        matches!(
            it,
            GameEvent::Wasted {
                type_id: AMULET,
                ..
            }
        )
    };
    assert!(events.iter().any(used));
    let before = health(&world);
    hit(&mut world, me, Element::Physical, 100);
    assert_eq!(health(&world), before - 100);
}

#[test]
fn time_passes_in_a_protection_zone_too() {
    let mut world = world();
    let me = owner(&mut world, STEALTH);
    let zone = Position::new(100, 100, 7);
    world.teleport(me, zone).unwrap();
    assert!(world.is_safe_zone(zone));
    press(&mut world, me, STEALTH);
    pass(&mut world, 5);
    assert_eq!(things(&world, me), [(STEALTH_WORN, 1, Some(595_000))]);
}

#[test]
fn what_is_too_good_for_its_wearer_loses_time_but_no_charges() {
    let mut world = world();
    let items = vec![
        stored(1_002, ItemPlace::Body(NECKLACE), HIGH_AMULET, 3),
        stored(1_003, ItemPlace::Inside(1_001), ENERGY, 1),
        stored(1_004, ItemPlace::Body(FEET), TERRA_BOOTS, 1),
    ];
    let me = wearer(&mut world, "Ana", items);
    let left = |world: &World| world.worn(me, NECKLACE).map(|look| look.count);
    let set_level = |world: &mut World, level| {
        let creature = world.creature_mut(me).unwrap();
        creature.player_mut().unwrap().level = level;
    };

    set_level(&mut world, 9);
    let before = world.creature(me).unwrap().health();
    hit(&mut world, me, Element::Earth, 100);
    assert_eq!(world.creature(me).unwrap().health(), before - 50);
    assert_eq!(left(&world), Some(3), "it protected from nothing");

    press(&mut world, me, ENERGY);
    pass(&mut world, 4);
    assert!(!world.has_condition(me, Ailment::ManaShield));
    let ring = |it: &(u16, u16, Option<i64>)| it.0 == ENERGY_WORN;
    let ring = things(&world, me).into_iter().find(ring).unwrap();
    assert_eq!(ring.2, Some(596_000));

    set_level(&mut world, 50);
    let before = world.creature(me).unwrap().health();
    hit(&mut world, me, Element::Earth, 100);
    assert!(world.creature(me).unwrap().health() > before - 50);
    assert_eq!(left(&world), Some(2));
}

#[test]
fn a_torch_goes_on_from_the_hand_to_the_ground_and_back() {
    let mut world = world();
    let mut torch = stored(1_002, ItemPlace::Body(HAND), TORCH, 1);
    let mut left = Attributes::default();
    left.set(Attributes::DURATION, Attribute::Number(30_000));
    torch.attributes = Some(Box::new(left));
    let me = wearer(&mut world, "Ana", vec![torch]);
    pass(&mut world, 10);
    let handle = world.worn_handle(me, HAND).unwrap();
    let at = Position::new(106, 105, 7);
    world.lay_down(at, handle).unwrap();
    pass(&mut world, 15);
    assert_eq!(world.item_of(handle).unwrap().type_id(), TORCH);
    pass(&mut world, 6);
    let on_tile: Vec<_> = world.stack(at).unwrap().map(|it| it.type_id()).collect();
    assert_eq!(on_tile, [GRASS, STUB]);
}

#[test]
fn time_passes_inside_bags_too() {
    let mut world = world();
    let id = owner(&mut world, TORCH);
    pass(&mut world, 20);
    assert_eq!(things(&world, id), [(TORCH, 1, Some(40_000))]);

    // Who leaves keeps the time that was left, and it does not pass meanwhile.
    let mut kept = world.belongings(id);
    kept.retain(|item| item.type_id == TORCH);
    world.remove_creature(id);
    pass(&mut world, 1_000);
    let id = wearer(&mut world, "Ana", kept);
    pass(&mut world, 39);
    assert_eq!(things(&world, id), [(TORCH, 1, Some(1_000))]);
    pass(&mut world, 1);
    assert_eq!(things(&world, id), [(STUB, 1, None)]);
}
