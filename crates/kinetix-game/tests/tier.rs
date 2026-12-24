// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What equipment with tiers does in a fight.
#![allow(clippy::unwrap_used, clippy::cast_possible_truncation)]

use kinetix_core::{Attribute, Attributes, Element, ItemPlace, Position, StoredItem};
use kinetix_data::{
    gear::{Arm, FightSkill, Gear},
    items::{ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Ailment, Aim, Blow, Creature, CreatureId, CreatureKind, GameEvent, Heeds, Mark, MonsterKind,
    Player, Strike, TierPower, Trigger, World,
};

const GRASS: u16 = 1;
const HELMET: u16 = 2;
const ARMOR: u16 = 3;
const LEGS: u16 = 4;
const BOOTS: u16 = 5;
const SWORD: u16 = 6;
/// Only for higher levels than those of the tests.
const HIGH_ARMOR: u16 = 7;

/// Grass whose first column is a protection zone.
fn world() -> World {
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    let mut types = ItemTypes::default();
    types.insert(GRASS, ground);
    for (id, slot) in [
        (HELMET, 1),
        (ARMOR, 4),
        (LEGS, 7),
        (BOOTS, 8),
        (SWORD, 6),
        (HIGH_ARMOR, 4),
    ] {
        let kind = ItemType {
            takeable: true,
            classification: 4,
            wear: Some(Wear::Slot(slot)),
            ..ItemType::default()
        };
        types.insert(id, kind);
    }
    let sword = Gear {
        arm: Arm::Melee(FightSkill::Sword),
        ..Gear::default()
    };
    types.set_gear(SWORD, sword);
    let high = Gear {
        level: 500,
        ..Gear::default()
    };
    types.set_gear(HIGH_ARMOR, high);
    let tiles: Vec<_> = (0..60)
        .map(|n| RawTile {
            position: Position::new(100 + n % 12, 98 + n / 12, 7),
            flags: u32::from(n % 12 == 0),
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.choose_luck(7);
    world.set_time(10_000);
    world
}

/// A knight that wears these, by type, slot and tier.
fn knight(world: &mut World, x: u16, worn: &[(u16, u8, i64)]) -> CreatureId {
    let mut player = Player::default();
    player.level = 100;
    player.vocation = 8;
    let mut creature = Creature::new("Ana", Position::new(x, 100, 7), 1_000_000);
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    let items = (1..).zip(worn).map(|(number, &(type_id, slot, tier))| {
        let mut attributes = Attributes::default();
        attributes.set(Attributes::TIER, Attribute::Number(tier));
        StoredItem {
            id: number,
            place: ItemPlace::Body(slot),
            type_id,
            count: 1,
            attributes: Some(Box::new(attributes)),
        }
    });
    world.equip(id, items.collect());
    id
}

fn dummy(world: &mut World, x: u16) -> CreatureId {
    world.define_monster(MonsterKind {
        name: "Dummy".into(),
        max_health: 1_000_000,
        ..MonsterKind::default()
    });
    let place = Position::new(x, 100, 7);
    world.create_monster("Dummy", place, None, true).unwrap()
}

fn hit(world: &mut World, by: CreatureId, target: CreatureId) -> u32 {
    let before = world.creature(target).unwrap().health();
    let strike = Strike {
        blow: Blow {
            element: Element::Death,
            amount: Some((100, 100)),
            ..Blow::default()
        },
        ..Strike::default()
    };
    world.strike(Some(by), Aim::Creature(target), &strike);
    before - world.creature(target).unwrap().health()
}

/// How many of the events since the last time are like this.
fn count(world: &mut World, like: impl Fn(&GameEvent) -> bool) -> u32 {
    world
        .take_events()
        .iter()
        .filter(|event| like(event))
        .count() as u32
}

fn told(world: &mut World, what: &str) -> u32 {
    count(
        world,
        |event| matches!(event, GameEvent::Told { text, .. } if **text == *what),
    )
}

/// Fights for some seconds, with a hit in each.
fn fight(world: &mut World, by: CreatureId, target: CreatureId, seconds: u64) {
    for _ in 0..seconds {
        hit(world, by, target);
        let end = world.now() + 1000;
        while let Some(due) = world.next_due_at().filter(|&due| due <= end) {
            world.set_time(due);
            world.take_due(due);
        }
        world.set_time(end);
    }
}

#[test]
fn boots_make_the_others_more_likely() {
    let mut world = world();
    let plain = knight(&mut world, 102, &[(SWORD, 6, 10)]);
    assert_eq!(world.tier_chance(plain, TierPower::Onslaught), (905, 905));
    let id = knight(&mut world, 103, &[(SWORD, 6, 10), (BOOTS, 8, 10)]);
    // 9.05% more often by 57.4%.
    assert_eq!(world.tier_chance(id, TierPower::Onslaught), (905, 1_424));
    assert_eq!(
        world.tier_chance(id, TierPower::Amplification),
        (5_740, 5_740)
    );
    assert_eq!(world.tier_chance(id, TierPower::Ruse), (0, 0));
}

#[test]
fn a_tier_needs_the_player_to_meet_its_item() {
    let mut world = world();
    let id = knight(&mut world, 102, &[(HIGH_ARMOR, 4, 10)]);
    assert_eq!(world.tier_chance(id, TierPower::Ruse), (0, 0));
}

#[test]
fn onslaughts_hit_much_harder() {
    let mut world = world();
    let id = knight(&mut world, 102, &[(SWORD, 6, 10), (BOOTS, 8, 10)]);
    let target = dummy(&mut world, 103);
    let (mut strong, mut both) = (0, 0);
    for _ in 0..4_000 {
        world.take_events();
        let lost = hit(&mut world, id, target);
        let mut mark = Mark::default();
        for event in world.take_events() {
            if let GameEvent::Struck(dealt) = event {
                mark = dealt.mark;
            }
        }
        // Critical hits of a player without anything add 10%.
        let more = 10 * u32::from(mark.critical) + 60 * u32::from(mark.onslaught);
        assert_eq!(lost, 100 + more);
        both += u32::from(mark.critical && mark.onslaught);
        strong += u32::from(mark.onslaught);
    }
    // 14.24% of them.
    assert!((480..660).contains(&strong), "{strong}");
    assert!(both > 0, "no critical onslaught");
}

#[test]
fn scripts_that_ask_about_hits_do_not_hide_what_they_were() {
    let mut world = world();
    let id = knight(&mut world, 102, &[(SWORD, 6, 10), (BOOTS, 8, 10)]);
    let target = dummy(&mut world, 103);
    world.heed(target, Heeds::HURT, true);
    let mut strong = 0;
    for _ in 0..200 {
        hit(&mut world, id, target);
        while let Some(trigger) = world.take_trigger() {
            if let Trigger::Hurt {
                id,
                by,
                parts,
                mark,
                ..
            } = trigger
            {
                world.go_on_hurting(id, parts, by, mark);
            }
        }
        strong += count(
            &mut world,
            |event| matches!(event, GameEvent::Struck(dealt) if dealt.mark.onslaught),
        );
    }
    assert!(strong > 0);
}

#[test]
fn armors_avoid_some_attacks() {
    let mut world = world();
    let attacker = dummy(&mut world, 103);
    let id = knight(&mut world, 102, &[(ARMOR, 4, 10)]);
    let missed = (0..4_000)
        .filter(|_| hit(&mut world, attacker, id) == 0)
        .count() as u32;
    assert_eq!(told(&mut world, "You dodged an attack."), missed);
    // 7.51% of them.
    assert!((240..365).contains(&missed), "{missed}");
}

#[test]
fn helmets_shorten_waits_in_a_fight() {
    let mut world = world();
    let id = knight(&mut world, 102, &[(HELMET, 1, 10)]);
    let target = dummy(&mut world, 103);
    let momentum = "Momentum was triggered.";
    fight(&mut world, id, target, 600);
    let times = told(&mut world, momentum);
    // 24.05% of 300.
    assert!((48..98).contains(&times), "{times}");

    world.wait_spell(id, 1, 1_000_000);
    let ready = |world: &World| world.lasting_waits(id).first().unwrap().1;
    let before = ready(&world);
    fight(&mut world, id, target, 60);
    let times = u64::from(told(&mut world, momentum));
    assert!(times > 0);
    assert_eq!(before - ready(&world), 2 * times);
}

#[test]
fn avatars_come_as_often_as_told() {
    let mut world = world();
    let id = knight(&mut world, 102, &[(LEGS, 7, 10), (BOOTS, 8, 10)]);
    let target = dummy(&mut world, 103);
    fight(&mut world, id, target, 4_000);
    let times = told(&mut world, "Transcendence was triggered.");
    // 3.69% of 2,000, without the times it already was one.
    assert!((38..90).contains(&times), "{times}");
}

#[test]
fn legs_make_an_avatar_for_a_while() {
    let mut world = world();
    let id = knight(&mut world, 102, &[(LEGS, 7, 10), (BOOTS, 8, 10)]);
    let target = dummy(&mut world, 103);
    let transcends = "Transcendence was triggered.";
    while told(&mut world, transcends) == 0 {
        assert!(world.now() < 3_000_000, "never became one");
        fight(&mut world, id, target, 1);
    }
    let look = world.creature(id).unwrap().shown_outfit().look;
    assert_eq!(look, 1593);
    assert!(world.has_condition(id, Ailment::Outfit));
    // Always critical, with 15% above the 10% of everyone, and 15% less taken.
    assert!(world.edge(id).critical_chance >= 10_000);
    assert_eq!(hit(&mut world, id, target), 125);
    assert_eq!(hit(&mut world, target, id), 85);
    world.set_time(world.now() + 7_000);
    assert!(hit(&mut world, id, target) <= 110);
    assert_eq!(hit(&mut world, target, id), 100);
}
