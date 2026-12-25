// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Monsters as dangerous as each player chooses.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::Position;
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Aim, Blow, Creature, CreatureId, CreatureKind, GameEvent, MonsterKind, Player, Strike, World,
};

const HEALTH: u32 = 1_000_000;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// A meadow that is a hazard from its tenth column on.
fn world() -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(1, ground);
    let tiles: Vec<_> = (0..30 * 30)
        .map(|n| RawTile {
            position: at(n % 30, n / 30),
            items: vec![RawItem {
                type_id: 1,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.choose_luck(1);
    let area = world.add_region();
    let region = world.region_mut(area).unwrap();
    region.mark(at(10, 0), at(29, 29), true);
    region.is_hazardous = true;
    world.define_monster(MonsterKind {
        name: "Ripptor".into(),
        description: "a ripptor".into(),
        max_health: HEALTH,
        experience: 1_000,
        ..MonsterKind::default()
    });
    world
}

fn player(world: &mut World, name: &str, level: u16, position: Position) -> CreatureId {
    let mut creature = Creature::new(name, position, HEALTH);
    let mut player = Player::default();
    player.level = 1_000;
    player.experience = kinetix_game::experience_for_level(1_000);
    player.stamina_minutes = 2_000;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.set_hazard(id, level);
    id
}

fn ripptor(world: &mut World, position: Position) -> CreatureId {
    world
        .create_monster("ripptor", position, None, true)
        .unwrap()
}

fn join(world: &mut World, leader: CreatureId, other: CreatureId) {
    world.invite(leader, other);
    world.join_party(other, leader);
}

/// The number in the icon beside a name.
fn shown(world: &World, id: CreatureId) -> Option<u16> {
    Some(world.creature(id)?.icon("hazard")?.count)
}

fn health(world: &World, id: CreatureId) -> u32 {
    world.creature(id).unwrap().health()
}

/// What each of many hits of a hundred took. `wait` is the time between them.
fn hits(world: &mut World, by: CreatureId, on: CreatureId, wait: u64) -> Vec<u32> {
    let strike = Strike {
        blow: Blow {
            amount: Some((100, 100)),
            ..Blow::default()
        },
        ..Strike::default()
    };
    let mut taken = Vec::new();
    for _ in 0..2_000 {
        let before = health(world, on);
        world.strike(Some(by), Aim::Creature(on), &strike);
        taken.push(before - health(world, on));
        world.set_time(world.now() + wait);
    }
    taken
}

#[test]
fn the_level_counts_only_inside() {
    let mut world = world();
    let hero = player(&mut world, "Hero", 5, at(9, 5));
    assert_eq!((world.hazard_of(hero), shown(&world, hero)), (0, None));
    world.teleport(hero, at(10, 5)).unwrap();
    assert_eq!((world.hazard_of(hero), shown(&world, hero)), (5, Some(5)));
    world.set_hazard(hero, 7);
    assert_eq!(shown(&world, hero), Some(7));
    // Who never chose is at the first.
    world.set_hazard(hero, 0);
    assert_eq!(shown(&world, hero), Some(1));
    world.teleport(hero, at(9, 5)).unwrap();
    assert_eq!((world.hazard_of(hero), shown(&world, hero)), (0, None));
}

#[test]
fn the_lowest_of_the_party_counts_for_all() {
    let mut world = world();
    let hero = player(&mut world, "Hero", 9, at(12, 5));
    let friend = player(&mut world, "Friend", 4, at(13, 5));
    let far = player(&mut world, "Far", 2, at(2, 5));
    join(&mut world, hero, friend);
    assert_eq!([hero, friend].map(|id| shown(&world, id)), [Some(4); 2]);
    // One who stays outside counts too, but has no hazard itself.
    join(&mut world, hero, far);
    let all = [hero, friend, far];
    assert_eq!(all.map(|id| shown(&world, id)), [Some(2), Some(2), None]);
    world.set_hazard(far, 6);
    assert_eq!(all.map(|id| shown(&world, id)), [Some(4), Some(4), None]);
    world.leave_party(friend).unwrap();
    assert_eq!(all.map(|id| shown(&world, id)), [Some(6), Some(4), None]);
    world.leave_party(far).unwrap();
    assert_eq!(all.map(|id| shown(&world, id)), [Some(9), Some(4), None]);
}

#[test]
fn a_disbanded_party_leaves_each_with_its_own() {
    let mut world = world();
    let hero = player(&mut world, "Hero", 9, at(12, 5));
    let friend = player(&mut world, "Friend", 4, at(13, 5));
    let third = player(&mut world, "Third", 3, at(14, 5));
    join(&mut world, hero, friend);
    join(&mut world, hero, third);
    let all = [hero, friend, third];
    assert_eq!(all.map(|id| shown(&world, id)), [Some(3); 3]);
    world.disband(world.party_of(hero).unwrap());
    assert_eq!(all.map(|id| shown(&world, id)), [Some(9), Some(4), Some(3)]);
}

#[test]
fn monsters_hit_harder_and_at_times_much_harder() {
    let mut world = world();
    let hero = player(&mut world, "Hero", 11, at(12, 5));
    let beast = ripptor(&mut world, at(13, 5));
    let taken = hits(&mut world, beast, hero, 2_000);
    // 22% more, and after what a critical hit adds: 50% and 0.25% ten times.
    let critical = taken.iter().filter(|&&it| it == 187).count();
    let usual = taken.iter().filter(|&&it| it == 122).count();
    assert_eq!(critical + usual, taken.len(), "{taken:?}");
    assert!((110..190).contains(&critical), "{critical} of 2000");

    // One critical hit does not follow the other.
    let taken = hits(&mut world, beast, hero, 1);
    assert!(taken.iter().filter(|&&it| it == 187).count() <= 1);
}

#[test]
fn monsters_dodge_more_with_each_level() {
    let mut world = world();
    let hero = player(&mut world, "Hero", 1, at(12, 5));
    let beast = ripptor(&mut world, at(13, 5));
    let missed = |world: &mut World| {
        let taken = hits(world, hero, beast, 1);
        taken.iter().filter(|&&it| it == 0).count()
    };
    let first = missed(&mut world);
    assert!((5..35).contains(&first), "{first} of 2000");
    world.take_events();
    world.set_hazard(hero, 12);
    let twelfth = missed(&mut world);
    assert!((150..260).contains(&twelfth), "{twelfth} of 2000");
    let told = world.take_events().into_iter().any(|event| {
        matches!(event, GameEvent::Told { text, .. }
            if &*text == "A ripptor has dodged your attack. (Hazard)")
    });
    assert!(told);
    world.set_hazard(hero, 118);
    assert_eq!(missed(&mut world), 2_000);
    assert_eq!(world.hazard_faced(beast), Some(1), "the lowest is kept");
}

#[test]
fn nothing_changes_outside_or_with_a_spared_one() {
    let mut world = world();
    let hero = player(&mut world, "Hero", 118, at(12, 5));
    let beast = ripptor(&mut world, at(13, 5));
    world.spare_hazard(beast, true);
    let same = |world: &mut World| {
        // Players have critical hits of their own, of a tenth more.
        for (by, on, critical) in [(hero, beast, 110), (beast, hero, 100)] {
            let taken = hits(world, by, on, 2_000);
            let odd: Vec<_> = taken
                .iter()
                .filter(|&&it| it != 100 && it != critical)
                .collect();
            assert!(odd.is_empty(), "{odd:?}");
        }
    };
    same(&mut world);
    world.spare_hazard(beast, false);
    world.teleport(hero, at(8, 5)).unwrap();
    same(&mut world);
    assert_eq!(world.hazard_faced(beast), None);
}

#[test]
fn each_level_teaches_more() {
    let gained = |level, spared| {
        let mut world = world();
        let hero = player(&mut world, "Hero", level, at(12, 5));
        let beast = ripptor(&mut world, at(13, 5));
        world.spare_hazard(beast, spared);
        let strike = Strike {
            blow: Blow {
                amount: Some((HEALTH, HEALTH)),
                ..Blow::default()
            },
            ..Strike::default()
        };
        let learned = |world: &World| world.creature(hero).unwrap().player().unwrap().experience;
        let before = learned(&world);
        while health(&world, beast) > 0 {
            world.strike(Some(hero), Aim::Creature(beast), &strike);
        }
        learned(&world) - before
    };
    let usual = gained(10, true);
    assert_eq!(gained(10, false), usual * 135 / 100);
    assert_eq!(gained(20, false), usual * 170 / 100);
}
