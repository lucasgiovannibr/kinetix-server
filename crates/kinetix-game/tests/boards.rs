// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the task board, the daily reward and the store change in the world.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Data, ItemPlace, Position, StoredItem};
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer, Role},
    map::BaseMap,
    otbm::{RawItem, RawTile, Town},
};
use kinetix_game::{
    Aim, Beast, Blow, Creature, CreatureId, CreatureKind, Elite, GameEvent, MonsterKind, Player,
    Quarry, Strike, Talisman, World, experience_for_level, slot,
};

const GRASS: u16 = 1;
const LOCKER: u16 = 2;
const CHARM: u16 = 3;
const SAFE: u32 = 1;
const RACE: u16 = 21;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// A meadow with three protection zones, each three tiles wide: around the
/// temple, beside a locker, and one with nothing.
fn world() -> World {
    let plain = ItemType::default();
    let mut types = ItemTypes::default();
    types.insert(
        GRASS,
        ItemType {
            layer: Layer::Ground,
            ground_speed: 150,
            ..plain
        },
    );
    types.insert(
        LOCKER,
        ItemType {
            role: Role::Depot,
            fixed: true,
            ..plain
        },
    );
    types.insert(
        CHARM,
        ItemType {
            takeable: true,
            ..plain
        },
    );
    let mut tiles = Vec::new();
    for y in 0..24 {
        for x in 0..24 {
            let safe = y < 3 && x % 8 < 3;
            let mut items = vec![GRASS];
            // Out of the zone, against its edge.
            if (x, y) == (11, 1) {
                items.push(LOCKER);
            }
            let raw = |type_id| RawItem {
                type_id,
                details: None,
            };
            tiles.push(RawTile {
                position: at(x, y),
                flags: if safe { SAFE } else { 0 },
                items: items.into_iter().map(raw).collect(),
                ..RawTile::default()
            });
        }
    }
    let mut map = BaseMap::from_tiles(&tiles, &types).unwrap();
    map.towns.push(Town {
        id: 1,
        name: "Meadow".into(),
        temple: at(1, 1),
    });
    // Away from every zone.
    for (id, name, x) in [(2, "Thais", 9), (3, "Rookgaard", 17)] {
        map.towns.push(Town {
            id,
            name: name.into(),
            temple: at(x, 20),
        });
    }
    let mut world = World::new(map, types);
    world.choose_luck(1);
    world.set_epoch(1_000_000_000);
    world.define_monster(MonsterKind {
        name: "Ogre".into(),
        key: "ogre".into(),
        max_health: 100_000,
        experience: 1_000,
        speed: 200,
        beast: Some(Box::new(Beast {
            race: RACE,
            ..Beast::default()
        })),
        ..MonsterKind::default()
    });
    world
}

fn hero(world: &mut World, at: Position) -> CreatureId {
    let mut player = Player::default();
    player.character = 1;
    player.level = 100;
    player.experience = experience_for_level(100);
    player.vocation = 4;
    player.max_mana = 10_000;
    player.town = 1;
    player.stamina_minutes = 2_000;
    player.capacity = 1_000_000;
    let mut creature = Creature::new("Hero", at, 10_000);
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

fn ogre(world: &mut World, at: Position) -> CreatureId {
    world.create_monster("Ogre", at, None, true).unwrap()
}

fn player(world: &mut World, id: CreatureId) -> &mut Player {
    world.creature_mut(id).unwrap().player_mut().unwrap()
}

fn pass(world: &mut World, seconds: u64) {
    let end = world.now() + seconds * 1_000;
    while let Some(when) = world.next_due_at().filter(|&when| when <= end) {
        world.take_due(when);
    }
    world.set_time(end);
}

/// What a blow of a thousand takes.
fn hit(world: &mut World, by: CreatureId, target: CreatureId) -> u32 {
    let before = world.creature(target).unwrap().health();
    let strike = Strike {
        blow: Blow {
            amount: Some((1_000, 1_000)),
            ..Blow::default()
        },
        ..Strike::default()
    };
    world.strike(Some(by), Aim::Creature(target), &strike);
    before - world.creature(target).unwrap().health()
}

fn task(marks: &[u8]) -> Quarry {
    Quarry {
        race: RACE,
        marks: marks.to_vec(),
        ..Quarry::default()
    }
}

#[test]
fn only_who_hunts_a_monster_sees_its_mark() {
    let mut world = world();
    let (one, other) = (hero(&mut world, at(5, 10)), hero(&mut world, at(6, 10)));
    let ogre = ogre(&mut world, at(8, 10));
    world.take_events();
    world.set_quarries(one, vec![task(&[9, 4])]);
    let told = |world: &mut World| {
        let events = world.take_events();
        let marks = |it: &&GameEvent| matches!(it, GameEvent::MarksChanged { id } if *id == one);
        events.iter().filter(marks).count()
    };
    assert_eq!(told(&mut world), 1);
    let icons = |world: &World, viewer| -> Vec<u8> {
        let seen = world.icons_seen(viewer, ogre);
        seen.iter().map(|icon| icon.icon).collect()
    };
    assert_eq!(icons(&world, one), [9, 4]);
    assert!(icons(&world, other).is_empty());
    // The same again is no news.
    world.set_quarries(one, vec![task(&[9, 4])]);
    assert_eq!(told(&mut world), 0);
    // The client shows three at most.
    world.set_quarries(one, vec![task(&[1, 2, 3, 4, 5])]);
    assert_eq!(icons(&world, one), [1, 2, 3]);
    world.set_quarries(one, Vec::new());
    assert!(icons(&world, one).is_empty());
}

#[test]
fn an_elite_task_makes_the_fight_harder_for_its_hunter_only() {
    let mut world = world();
    let (one, other) = (hero(&mut world, at(5, 10)), hero(&mut world, at(6, 10)));
    let ogre = ogre(&mut world, at(8, 10));
    let (given, taken) = (hit(&mut world, one, ogre), hit(&mut world, ogre, one));
    assert!(given > 0 && taken > 0);
    let elite = Some(Elite {
        hits_harder: 50,
        hurts_less: 25,
    });
    world.set_quarries(
        one,
        vec![Quarry {
            elite,
            ..task(&[9])
        }],
    );
    assert_eq!(hit(&mut world, one, ogre), given * 75 / 100);
    assert_eq!(hit(&mut world, ogre, one), taken * 150 / 100);
    assert_eq!(hit(&mut world, other, ogre), given);
    assert_eq!(hit(&mut world, ogre, other), taken);
}

#[test]
fn a_talisman_works_only_while_worn() {
    let mut world = world();
    let one = hero(&mut world, at(5, 10));
    let ogre = ogre(&mut world, at(8, 10));
    let given = hit(&mut world, one, ogre);
    let talisman = Some(Talisman {
        item: CHARM,
        damage: (2_500, 100),
        life_leech: (1_000, 100),
    });
    world.set_quarries(
        one,
        vec![Quarry {
            talisman,
            ..task(&[])
        }],
    );
    assert_eq!(hit(&mut world, one, ogre), given);
    world.equip(
        one,
        vec![StoredItem {
            id: 50,
            place: ItemPlace::Body(slot::EXTRA),
            type_id: CHARM,
            count: 1,
            attributes: Default::default(),
        }],
    );
    world.set_health(one, 5_000);
    assert_eq!(hit(&mut world, one, ogre), given * 125 / 100);
    assert!(world.creature(one).unwrap().health() > 5_000, "life leech");
}

#[test]
fn towns_have_places_to_rest() {
    let world = world();
    assert!(world.is_resting_area(at(0, 2)), "the temple");
    assert!(world.is_resting_area(at(8, 2)), "a locker at its edge");
    assert!(!world.is_resting_area(at(17, 1)), "only a protection zone");
    assert!(!world.is_resting_area(at(5, 10)), "the wilds");
    // Asked again, it answers the same.
    assert!(world.is_resting_area(at(1, 1)));
    assert!(!world.is_resting_area(at(18, 2)));
}

#[test]
fn food_keeps_working_where_players_rest() {
    let recovered = |place: Position, premium: bool| {
        let mut world = world();
        let me = hero(&mut world, place);
        player(&mut world, me).premium_until = if premium { u32::MAX } else { 0 };
        world.set_health(me, 1_000);
        assert!(world.feed(me, 600));
        pass(&mut world, 60);
        world.creature(me).unwrap().health() - 1_000
    };
    let wilds = recovered(at(5, 10), true);
    assert!(wilds > 0);
    assert_eq!(recovered(at(17, 1), true), 0);
    assert_eq!(recovered(at(1, 1), false), wilds);
    assert_eq!(recovered(at(1, 1), true), wilds * 2);
}

#[test]
fn boosts_multiply_what_a_hunt_teaches() {
    let taught = |boosted: bool| {
        let mut world = world();
        let me = hero(&mut world, at(5, 10));
        if boosted {
            world.set_store_boost(me, Some(50), Some(3_600));
            world.set_calendar_boost(me, 10);
            let daily = [("", 30), ("-percent", 25)];
            for (name, number) in daily {
                let name = format!("daily-reward-xp-boost{name}");
                player(&mut world, me)
                    .data
                    .set(&name, Some(Data::Whole(number)));
            }
        }
        let before = player(&mut world, me).experience;
        let ogre = ogre(&mut world, at(8, 10));
        for _ in 0..100 {
            if world.creature(ogre).is_some_and(|it| it.health() > 0) {
                hit(&mut world, me, ogre);
            }
        }
        pass(&mut world, 1);
        let boosts = player(&mut world, me).boosts();
        (player(&mut world, me).experience - before, boosts)
    };
    let (plain, _) = taught(false);
    let (more, boosts) = taught(true);
    assert!(plain > 0);
    assert_eq!(more, plain * 185 / 100);
    // Hunting takes the time of both, the calendar has none.
    assert_eq!((boosts.store, boosts.daily), ((50, 3_540), (25, 1_740)));
    assert_eq!(boosts.calendar, 10);
}

#[test]
fn who_comes_back_gets_a_gift_once() {
    let mut world = world();
    // Beginners stay where they were, and so does who has no town.
    let places = [1, 2, 3, 9].map(|town| world.homecoming_place(town));
    assert_eq!(places, [Some(at(9, 20)), Some(at(9, 20)), None, None]);

    let hero = hero(&mut world, at(1, 1));
    player(&mut world, hero).blessings = [0, 0, 1, 5, 9, 0, 0, 0];
    world.set_store_boost(hero, Some(50), Some(600));
    world.welcome_back(hero, 7);
    let back = player(&mut world, hero);
    assert_eq!(back.blessings, [0, 1, 2, 5, 9, 1, 1, 1]);
    assert_eq!(back.boosts().store, (50, 4_200));
    assert_eq!(back.take_homecoming(), Some(7));
    assert_eq!(back.take_homecoming(), None);
    assert_eq!(world.take_asked_saves(), [hero]);
}
