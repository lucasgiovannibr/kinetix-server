// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Fusions, transfers and conversions, with what they take and give.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use std::sync::Arc;

use kinetix_core::{Attributes, ItemPlace, Position, StoredItem};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Aim, Beast, Blow, Creature, CreatureId, CreatureKind, ForgeOrder, GameEvent, Luck, MonsterKind,
    Player, Strike, World,
};

const GRASS: u16 = 1;
const BACKPACK: u16 = 2;
const SWORD: u16 = 3;
const HELMET: u16 = 4;
const CHAIN: u16 = 5;
const SLIVER: u16 = 37_109;
const CORE: u16 = 37_110;
const CHEST: u16 = 37_561;
const RICH: u64 = 1_000_000_000_000;

fn world(seed: u64) -> World {
    let plain = ItemType {
        takeable: true,
        weight: 100,
        ..ItemType::default()
    };
    let gear = |class, place| ItemType {
        classification: class,
        wear: Some(Wear::Slot(place)),
        ..plain
    };
    let holder = |capacity| ItemType {
        extra: Extra::Container,
        capacity,
        ..plain
    };
    let pile = ItemType {
        extra: Extra::Count,
        ..plain
    };
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    let mut types = ItemTypes::default();
    for (id, kind) in [
        (GRASS, ground),
        (
            BACKPACK,
            ItemType {
                wear: Some(Wear::Slot(3)),
                ..holder(20)
            },
        ),
        (SWORD, gear(4, 6)),
        (HELMET, gear(4, 1)),
        (CHAIN, gear(1, 4)),
        (SLIVER, pile),
        (CORE, pile),
        (CHEST, holder(5)),
        (3031, pile),
        (3035, pile),
        (3043, pile),
    ] {
        types.insert(id, kind);
    }
    let tiles: Vec<_> = (0..40 * 40)
        .map(|n| RawTile {
            position: Position::new(100 + n % 40, 100 + n / 40, 7),
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(5_000);
    world.set_time(10_000);
    world.choose_luck(seed);
    world
}

/// A player beside a forge with these items, by type, tier and count.
fn smith(world: &mut World, has: &[(u16, i64, u16)]) -> CreatureId {
    let mut player = Player::default();
    player.level = 200;
    player.capacity = 1_000_000;
    player.forge.limit = 1_000;
    player.forge.dust = 500;
    let mut creature = Creature::new("Ana", Position::new(105, 105, 7), 100);
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.set_bank(id, RICH);
    let backpack = StoredItem {
        id: 1,
        place: ItemPlace::Body(3),
        type_id: BACKPACK,
        count: 1,
        attributes: None,
    };
    let inside = (2..).zip(has).map(|(number, &(type_id, tier, count))| {
        let mut attributes = Attributes::default();
        attributes.set(Attributes::TIER, kinetix_core::Attribute::Number(tier));
        StoredItem {
            id: number,
            place: ItemPlace::Inside(1),
            type_id,
            count,
            attributes: (tier > 0).then(|| Box::new(attributes)),
        }
    });
    world.equip(id, std::iter::once(backpack).chain(inside).collect());
    world.open_forge(id);
    id
}

/// Type and tier of everything of the forge the player has.
fn has(world: &World, id: CreatureId) -> Vec<(u16, u8, u16)> {
    let stock = world.forge_stock(id).into_iter();
    stock.map(|it| (it.type_id, it.tier, it.units)).collect()
}

fn fuse(first: u16, second: u16, tier: u8, converges: bool, cores: bool) -> ForgeOrder {
    ForgeOrder::Fuse {
        first,
        tier,
        second,
        luck_core: cores,
        safety_core: cores,
        converges,
    }
}

#[test]
fn a_fusion_never_loses_more_than_it_says() {
    let (mut worked, mut kept) = (0, 0);
    for seed in 0..400 {
        let mut world = world(seed);
        let me = smith(&mut world, &[(SWORD, 2, 1), (SWORD, 2, 1), (CORE, 0, 5)]);
        world.use_forge(me, fuse(SWORD, SWORD, 2, false, true));
        let done = *world.forge(me).unwrap().history.last().unwrap();
        let after = has(&world, me);
        let cores = u32::from(done.cores);
        assert_eq!(world.has_at_hand(me, CORE), 5 - cores);
        assert_eq!(world.bank(me), RICH - done.gold);
        // What was made is in a chest: only empty ones are counted.
        assert_eq!(world.count_carried(me, CHEST, None), 0);
        let dust = world.forge(me).unwrap().dust;
        match done.luck {
            Luck::DustRefilled => assert_eq!(dust, 1_000),
            _ => assert_eq!(dust, 500 - done.dust),
        }
        let expected: &[(u16, u8, u16)] = match (done.worked, done.luck) {
            (true, Luck::SecondLower) => &[(SWORD, 1, 1), (SWORD, 3, 1)],
            (true, Luck::SecondKept) => &[(SWORD, 2, 1), (SWORD, 3, 1)],
            (true, Luck::SecondHigher) => &[(SWORD, 3, 2)],
            (true, Luck::TwoTiers) => &[(SWORD, 4, 1)],
            (true, _) => &[(SWORD, 3, 1)],
            (false, Luck::NothingLost) => &[(SWORD, 2, 2)],
            (false, _) => &[(SWORD, 1, 1), (SWORD, 2, 1)],
        };
        assert_eq!(after, expected, "{done:?}");
        worked += u32::from(done.worked);
        kept += u32::from(done.luck == Luck::NothingLost);
    }
    assert!((230..=290).contains(&worked), "{worked}");
    assert!((45..=95).contains(&kept), "{kept}");
}

#[test]
fn what_cannot_be_done_takes_nothing() {
    let all = [
        (SWORD, 0, 1),
        (SWORD, 0, 1),
        (HELMET, 0, 1),
        (CHAIN, 1, 1),
        (CHAIN, 1, 1),
        (SWORD, 10, 1),
        (SWORD, 10, 1),
    ];
    let orders = [
        // Others, in different places, at the end, that are not there.
        fuse(SWORD, HELMET, 0, false, false),
        fuse(SWORD, HELMET, 0, true, false),
        fuse(CHAIN, CHAIN, 1, false, false),
        fuse(SWORD, SWORD, 10, false, false),
        fuse(HELMET, HELMET, 0, false, false),
        fuse(SWORD, SWORD, 3, false, false),
        fuse(SWORD, SWORD, u8::MAX, true, false),
        // Without cores.
        fuse(SWORD, SWORD, 0, false, true),
        ForgeOrder::MakeCore,
        ForgeOrder::Transfer {
            from: SWORD,
            tier: 0,
            to: HELMET,
            converges: false,
        },
        ForgeOrder::Transfer {
            from: CHAIN,
            tier: 1,
            to: HELMET,
            converges: false,
        },
    ];
    let mut world = world(1);
    let me = smith(&mut world, &all);
    let before = has(&world, me);
    for order in orders {
        world.set_time(world.now() + 1_000);
        world.use_forge(me, order);
        assert_eq!(has(&world, me), before, "{order:?}");
        assert_eq!((world.bank(me), world.forge(me).unwrap().dust), (RICH, 500));
        assert!(world.forge(me).unwrap().history.is_empty());
        assert_eq!(world.count_carried(me, CHEST, None), 0);
    }
    // Neither poor, nor away from the forge.
    world.set_bank(me, 5);
    world.set_time(world.now() + 1_000);
    world.use_forge(me, fuse(SWORD, SWORD, 0, false, false));
    world.set_bank(me, RICH);
    world.teleport(me, Position::new(110, 110, 7)).unwrap();
    world.set_time(world.now() + 1_000);
    world.take_events();
    world.use_forge(me, fuse(SWORD, SWORD, 0, false, false));
    assert_eq!(has(&world, me), before);
    assert!(
        world
            .take_events()
            .contains(&GameEvent::ForgeClosed { id: me })
    );
}

#[test]
fn a_tier_goes_to_another_item() {
    let mut world = world(1);
    let me = smith(&mut world, &[(SWORD, 3, 1), (HELMET, 0, 1), (CORE, 0, 50)]);
    world.use_forge(
        me,
        ForgeOrder::Transfer {
            from: SWORD,
            tier: 3,
            to: HELMET,
            converges: false,
        },
    );
    assert_eq!(has(&world, me), [(HELMET, 2, 1)]);
    assert_eq!(world.bank(me), RICH - 40_000_000);
    assert_eq!(world.has_at_hand(me, CORE), 48);
    assert_eq!(world.forge(me).unwrap().dust, 400);
    let done = *world.forge(me).unwrap().history.last().unwrap();
    assert!(world.tell_forging(&done).contains("40,000,000 gold"));
}

#[test]
fn dust_becomes_slivers_cores_and_room() {
    let mut world = world(1);
    let me = smith(&mut world, &[(SLIVER, 0, 60)]);
    for order in [
        ForgeOrder::MakeSlivers,
        ForgeOrder::MakeCore,
        ForgeOrder::RaiseLimit,
    ] {
        world.set_time(world.now() + 1_000);
        world.use_forge(me, order);
    }
    assert_eq!(world.has_at_hand(me, SLIVER), 13);
    assert_eq!(world.has_at_hand(me, CORE), 1);
    let forge = world.forge(me).unwrap();
    // Forty five steps were taken before.
    assert_eq!((forge.limit, forge.dust), (1_020, 500 - 60 - 25 - 45));
    assert_eq!(forge.history.len(), 3);
    assert_eq!(world.add_dust(me, 5_000), 1_020 - 370);
}

#[test]
fn monsters_are_touched_and_leave_dust() {
    let mut world = world(3);
    let kind = MonsterKind {
        key: "rat".into(),
        name: "Rat".into(),
        max_health: 200,
        experience: 10,
        corpse: CHEST,
        beast: Some(Box::new(Beast {
            race: 21,
            ..Beast::default()
        })),
        ..MonsterKind::default()
    };
    world.define_monster(kind);
    let spawns: Vec<_> = (0..100)
        .map(|n| kinetix_data::spawns::Spawn {
            name: Arc::from("Rat"),
            position: Position::new(100 + n % 20, 120 + n / 20, 7),
            seconds: 60,
        })
        .collect();
    world.populate(&spawns);
    world.start_influence();
    let me = smith(&mut world, &[]);
    // Several rounds, which must not touch more and more of them.
    let end = world.now() + 61_000;
    while let Some(when) = world.next_due_at().filter(|&when| when <= end) {
        world.take_due(when);
    }
    world.set_time(end);
    assert_eq!(world.fiendish().count(), 3);
    assert_eq!(world.influenced().count(), 10);
    let (fiend, left) = world.fiendish().next().unwrap();
    assert!(left > 3_400_000);
    let stronger = world.creature(fiend).unwrap();
    assert_eq!((world.forge_stacks(fiend), stronger.health()), (15, 720));
    assert_eq!(stronger.icons().count(), 1);
    let weak = world.influenced().next().unwrap();
    let stacks = u32::from(world.forge_stacks(weak));
    assert!((1..=5).contains(&stacks));
    assert!(!world.influence(weak, None), "only once");
    world.release(weak);
    assert_eq!(world.creature(weak).unwrap().max_health(), 200);
    let blow = Blow {
        amount: Some((90_000, 90_000)),
        aggressive: true,
        ..Blow::default()
    };
    let strike = Strike {
        blow,
        ..Strike::default()
    };
    world.strike(Some(me), Aim::Creature(fiend), &strike);
    while world.take_trigger().is_some() {}
    let dust = world.forge(me).unwrap().dust;
    assert!((515..=545).contains(&dust), "{dust}");
}
