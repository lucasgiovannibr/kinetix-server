// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The monsters of the soulpit and what defeating them teaches.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::Position;
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Act, Aim, Attack, Beast, Blow, Creature, CreatureId, CreatureKind, GameEvent, Might,
    MonsterKind, Player, Strike, World,
};

const HEALTH: u32 = 1_000_000;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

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
    world.define_monster(MonsterKind {
        name: "Rat".into(),
        description: "a rat".into(),
        max_health: 1_000,
        experience: 100,
        beast: Some(Box::new(Beast {
            race: 21,
            ..Beast::default()
        })),
        ..MonsterKind::default()
    });
    world
}

fn player(world: &mut World, position: Position) -> CreatureId {
    let mut creature = Creature::new("Hero", position, HEALTH);
    let mut player = Player::default();
    player.level = 1_000;
    player.experience = kinetix_game::experience_for_level(1_000);
    player.stamina_minutes = 2_000;
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

fn rat(world: &mut World, position: Position) -> CreatureId {
    world.create_monster("rat", position, None, true).unwrap()
}

fn hit(world: &mut World, by: CreatureId, target: CreatureId, amount: u32) -> u32 {
    let health = |world: &World| world.creature(target).map_or(0, Creature::health);
    let before = health(world);
    let blow = Blow {
        amount: Some((amount, amount)),
        aggressive: true,
        ..Blow::default()
    };
    let strike = Strike {
        blow,
        ..Strike::default()
    };
    world.strike(Some(by), Aim::Creature(target), &strike);
    before - health(world)
}

/// What the player was told to have learned, with what mastery added.
fn learned(world: &mut World) -> Option<(u64, u16)> {
    world
        .take_events()
        .into_iter()
        .find_map(|event| match event {
            GameEvent::Learned {
                experience,
                mastery,
                ..
            } => Some((experience, mastery)),
            _ => None,
        })
}

fn kill(world: &mut World, by: CreatureId, target: CreatureId) -> Option<(u64, u16)> {
    world.take_events();
    while world.creature(target).is_some_and(|it| it.health() > 0) {
        hit(world, by, target, 100_000);
    }
    learned(world)
}

#[test]
fn stacks_make_them_stronger_and_worth_more() {
    let mut world = world();
    let hero = player(&mut world, at(5, 5));
    let usual = rat(&mut world, at(6, 5));
    let (plain, _) = kill(&mut world, hero, usual).unwrap();
    for (stacks, health, times) in [
        (1, 1_500, 1),
        (5, 2_100, 1),
        (15, 3_600, 2),
        (40, 7_350, 29),
    ] {
        let id = rat(&mut world, at(6, 5));
        assert!(world.embrace(id, stacks, None));
        assert!(!world.embrace(id, stacks, None), "only once");
        assert_eq!(world.creature(id).unwrap().health(), health);
        assert!(world.is_soul(id) && !world.influence(id, None));
        let (gained, _) = kill(&mut world, hero, id).unwrap();
        assert_eq!(gained, plain * times, "{stacks} stacks");
    }
    // Only the first one counted.
    assert_eq!(world.hunts(hero).unwrap().kills(21), 1);
}

#[test]
fn a_mastery_adds_to_the_experience_of_its_race() {
    let mut world = world();
    let hero = player(&mut world, at(5, 5));
    let id = rat(&mut world, at(6, 5));
    let (plain, bonus) = kill(&mut world, hero, id).unwrap();
    assert_eq!(bonus, 0);
    assert!(!world.set_animus(hero, 999, true), "no such race");
    world.master_soul(hero, 21);
    assert!(world.has_animus(hero, 21));
    assert_eq!(
        (world.animus_bonus(hero, 21), world.animus_count(hero)),
        (20, 1)
    );
    let id = rat(&mut world, at(6, 5));
    let (more, bonus) = kill(&mut world, hero, id).unwrap();
    assert_eq!((more, bonus), (plain * 102 / 100, 20));
    // It grows with how many there are, up to a limit.
    for race in 1_000..1_300 {
        world.define_monster(MonsterKind {
            name: format!("Beast {race}").into(),
            beast: Some(Box::new(Beast {
                race,
                ..Beast::default()
            })),
            ..MonsterKind::default()
        });
    }
    for (until, bonus) in [
        (1_008, 20),
        (1_009, 21),
        (1_099, 30),
        (1_199, 40),
        (1_300, 40),
    ] {
        for race in 1_000..until {
            world.set_animus(hero, race, true);
        }
        assert_eq!(world.animus_bonus(hero, 21), bonus, "{until}");
    }
    assert!(world.set_animus(hero, 21, false));
    assert_eq!(world.animus_bonus(hero, 21), 0);
    // A mastery alone is nothing to be tracked.
    world.track_beast(hero, 1_001, true);
    assert!(!world.hunts(hero).unwrap().tallies[&1_001].tracked);
}

#[test]
fn an_enraged_one_hits_harder_and_hurts_less() {
    let mut world = world();
    let hero = player(&mut world, at(5, 5));
    let id = rat(&mut world, at(6, 5));
    world.embrace(id, 40, Some(Might::Enrage));
    let calm = hit(&mut world, id, hero, 1_000);
    assert_eq!(calm, 5_250);
    let left = world.creature(id).unwrap().max_health() / 10;
    let hurt = world.creature(id).unwrap().health() - left;
    world.set_health(id, left);
    assert!(hurt > 0);
    assert_eq!(hit(&mut world, id, hero, 1_000), 5_250 * 160 / 100);
    // The player may have critical hits of its own.
    let dealt = hit(&mut world, hero, id, 100);
    assert!((40..=44).contains(&dealt), "{dealt}");
}

#[test]
fn an_overpowering_one_has_critical_hits() {
    let mut world = world();
    let hero = player(&mut world, at(5, 5));
    let id = rat(&mut world, at(6, 5));
    world.embrace(id, 40, Some(Might::Overpower));
    let hits: Vec<_> = (0..60).map(|_| hit(&mut world, id, hero, 1_000)).collect();
    let critical = hits.iter().filter(|&&it| it > 5_250).count();
    assert!((15..=45).contains(&critical), "{hits:?}");
}

#[test]
fn an_attack_is_taught_to_one_and_a_soul_has_no_master() {
    let mut world = world();
    let hero = player(&mut world, at(5, 5));
    let (one, other) = (rat(&mut world, at(6, 5)), rat(&mut world, at(7, 5)));
    let attack = Attack {
        every_ms: 2_000,
        chance: 100,
        range: 0,
        act: Act::Script {
            name: "roar".into(),
            amount: (0, 0),
        },
    };
    assert!(world.teach_attack(one, attack));
    let attacks = |id| {
        let creature = world.creature(id).unwrap();
        creature.monster().unwrap().kind.attacks.len()
    };
    assert_eq!((attacks(one), attacks(other)), (1, 0));
    world.embrace(one, 5, None);
    world.set_master(one, Some(hero));
    assert_eq!(world.creature(one).unwrap().master(), None);
}
