// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Echoes, the raids they call and the wardens that lead some of them.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::Position;
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
    spawns::Spawn,
};
use kinetix_game::{
    Aim, Beast, Blow, Creature, CreatureId, CreatureKind, EchoMark, Formation, ItemRef,
    MonsterKind, Player, Strike, World,
};

const RAT: u16 = 21;
const DRAGON: u16 = 34;
const BAG: u16 = 2;
const ECHO: u16 = 54_133;
const MINUTE: u64 = 60_000;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn kind(name: &str, race: u16, stars: u8) -> MonsterKind {
    MonsterKind {
        name: name.into(),
        description: name.to_lowercase().into(),
        max_health: 1_000,
        experience: 100,
        forgeable: true,
        corpse: BAG,
        beast: Some(Box::new(Beast {
            race,
            stars,
            steps: [1, 2, 3],
            ..Beast::default()
        })),
        ..MonsterKind::default()
    }
}

fn world() -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(1, ground);
    let bag = ItemType {
        extra: kinetix_data::items::Extra::Container,
        capacity: 20,
        ..ItemType::default()
    };
    types.insert(BAG, bag);
    types.insert(ECHO, ItemType::default());
    let small = ItemType {
        takeable: true,
        ..ItemType::default()
    };
    for scroll in 53_751..=53_774 {
        types.insert(scroll, small);
    }
    for catalyst in [54_266, 51_588, 51_589] {
        types.insert(catalyst, small);
    }
    let tiles: Vec<_> = (0..60 * 60)
        .map(|n| RawTile {
            position: at(n % 60, n / 60),
            items: vec![RawItem {
                type_id: 1,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.choose_luck(1);
    world.define_monster(kind("Rat", RAT, 1));
    world.define_monster(kind("Dragon", DRAGON, 3));
    world
}

fn player(world: &mut World, position: Position) -> CreatureId {
    let mut creature = Creature::new("Hero", position, 1_000_000);
    let mut player = Player::default();
    player.premium_until = u32::MAX;
    player.level = 1_000;
    player.experience = kinetix_game::experience_for_level(1_000);
    player.stamina_minutes = 2_000;
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

fn hit(world: &mut World, by: CreatureId, target: CreatureId, amount: u32) {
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
}

fn kill(world: &mut World, by: CreatureId, target: CreatureId) {
    while world.creature(target).is_some_and(|it| it.health() > 0) {
        hit(world, by, target, 100_000);
    }
    world.bury(target);
}

fn monsters(world: &World) -> Vec<CreatureId> {
    let around = world.creatures_around(at(30, 30), 60, 7..=7);
    around
        .filter(|&id| world.creature(id).unwrap().monster().is_some())
        .collect()
}

fn pass(world: &mut World, until: u64) {
    while world.next_due_at().is_some_and(|next| next <= until) {
        let next = world.next_due_at().unwrap();
        world.take_due(next);
    }
    world.set_time(until);
}

/// Has a player step on an echo and tells who came.
fn wake(world: &mut World, formation: Formation) -> (CreatureId, Vec<CreatureId>) {
    let hero = player(world, at(29, 30));
    assert!(world.place_echo(at(30, 30), RAT, Some(formation)));
    assert!(!world.place_echo(at(30, 30), RAT, None), "one on each tile");
    world.teleport(hero, at(30, 30)).unwrap();
    assert!(world.echoes().all(|(place, _)| place != at(30, 30)));
    assert!(!world.marks_at(at(30, 30)).any(|it| it.type_id == ECHO));
    (hero, monsters(world))
}

#[test]
fn a_player_wakes_a_raid_that_goes_away() {
    let mut world = world();
    assert!(!world.place_echo(at(5, 5), 999, None), "an unknown race");
    let rat = world.create_monster("rat", at(10, 10), None, true).unwrap();
    assert!(world.place_echo(at(11, 10), RAT, None));
    world.teleport(rat, at(11, 10)).unwrap();
    assert_eq!(world.echoes().count(), 1, "monsters walk over it");
    world.remove_creature(rat);

    let (_, came) = wake(&mut world, Formation::Normal);
    assert_eq!(came.len(), 8);
    assert!(came.iter().all(|&id| {
        let place = world.creature(id).unwrap().position();
        world.forge_stacks(id) == 0
            && place.x.abs_diff(at(30, 30).x) <= 3
            && place.y.abs_diff(at(30, 30).y) <= 3
    }));
    pass(&mut world, 10 * MINUTE - 1);
    assert_eq!(monsters(&world).len(), 8);
    pass(&mut world, 10 * MINUTE);
    assert!(monsters(&world).is_empty());
}

#[test]
fn hidden_staff_wakes_nothing() {
    let mut world = world();
    let hero = player(&mut world, at(29, 30));
    world.creature_mut(hero).unwrap().player_mut().unwrap().rank = 6;
    world.hide(hero, true);
    assert!(world.is_hidden(hero));
    assert!(world.place_echo(at(30, 30), RAT, None));
    world.teleport(hero, at(30, 30)).unwrap();
    assert!(monsters(&world).is_empty());
    assert!(world.echoes().any(|(place, _)| place == at(30, 30)));
}

#[test]
fn some_raids_are_of_influenced_monsters() {
    let mut world = world();
    let (_, came) = wake(&mut world, Formation::Influenced);
    assert_eq!(came.len(), 4);
    let stacks = |&id: &CreatureId| world.forge_stacks(id);
    assert!(came.iter().map(stacks).all(|it| (1..=5).contains(&it)));
}

#[test]
fn a_warden_makes_who_is_near_it_stronger() {
    let mut world = world();
    let (_, came) = wake(&mut world, Formation::Warden);
    assert_eq!(came.len(), 5);
    let marked = |world: &World, mark| {
        let all = monsters(world).into_iter();
        all.filter(|&id| world.echo_mark(id) == Some(mark))
            .collect::<Vec<_>>()
    };
    let wardens = marked(&world, EchoMark::Warden);
    let [warden] = wardens[..] else {
        panic!("one warden");
    };
    assert_eq!(world.creature(warden).unwrap().health(), 3_000);
    assert!(!world.influence(warden, None) && !world.make_warden(warden));
    assert_eq!(marked(&world, EchoMark::Empowered).len(), 4);

    // Another monster gets it when it comes near, and loses it far away.
    let here = world.creature(warden).unwrap().position();
    let near = here.offset(5, 0, 0).unwrap();
    let guest = world.create_monster("dragon", near, None, true).unwrap();
    pass(&mut world, 1_000);
    assert_eq!(world.echo_mark(guest), Some(EchoMark::Empowered));
    world.teleport(guest, at(1, 1)).unwrap();
    pass(&mut world, 2_000);
    assert_eq!(world.echo_mark(guest), None);

    // And nobody has it once the warden is gone.
    world.remove_creature(warden);
    pass(&mut world, 3_000);
    assert!(marked(&world, EchoMark::Empowered).is_empty());
}

/// Life each one loses by hits of 1000 on the other.
fn exchange(world: &mut World, monster: CreatureId, hero: CreatureId) -> (u32, u32, u32) {
    let health = |world: &World, id| world.creature(id).unwrap().health();
    let (mut most, mut back, mut dodged) = (0, 0, 0);
    for _ in 0..300 {
        world.set_health(monster, u32::MAX);
        let before = health(world, hero);
        hit(world, monster, hero, 1_000);
        most = most.max(before - health(world, hero));
        let (before, own) = (health(world, hero), health(world, monster));
        hit(world, hero, monster, 500);
        back = back.max(before - health(world, hero));
        dodged += u32::from(own == health(world, monster));
        world.set_health(hero, u32::MAX);
    }
    (most, back, dodged)
}

#[test]
fn what_is_near_a_warden_hits_harder_dodges_and_gives_back() {
    let mut world = world();
    let hero = player(&mut world, at(30, 30));
    let rat = world.create_monster("rat", at(31, 30), None, true).unwrap();
    let (plain, back, dodged) = exchange(&mut world, rat, hero);
    assert_eq!((back, dodged), (0, 0));
    let warden = world.create_monster("rat", at(32, 30), None, true).unwrap();
    assert!(world.make_warden(warden));
    pass(&mut world, 1_000);
    let (strong, back, dodged) = exchange(&mut world, rat, hero);
    assert_eq!(strong, plain * 120 / 100);
    // A little more of a critical hit.
    assert!((50..=55).contains(&back), "{back}");
    assert!((10..60).contains(&dodged), "{dodged}");
}

#[test]
fn a_warden_gives_dust_scroll_catalyst_and_points_once() {
    let mut world = world();
    let hero = player(&mut world, at(30, 30));
    let start = world.creature(hero).unwrap().player().unwrap().experience;
    for (round, points) in [(1_u16, 10), (2, 10)] {
        let place = at(31, 30 + round);
        let dragon = world.create_monster("dragon", place, None, true);
        let dragon = dragon.unwrap();
        assert!(world.make_warden(dragon));
        kill(&mut world, hero, dragon);
        assert!(world.has_defeated_warden(hero, DRAGON));
        assert_eq!(world.hunts(hero).unwrap().points, points);
        assert_eq!(world.forge(hero).unwrap().dust, 50 * round);
        let mut stack = world.stack(place).unwrap();
        let corpse = stack.find_map(|item| match item {
            ItemRef::Own(item) => item.contents(),
            ItemRef::Map(_) => None,
        });
        let inside = world.container(corpse.unwrap()).unwrap().items();
        let types: Vec<_> = inside.map(|it| it.type_id()).collect();
        assert_eq!(types.len(), 2, "{types:?}");
        assert!(types.iter().any(|it| (53_751..=53_774).contains(it)));
        assert!(types.iter().any(|it| [54_266, 51_588, 51_589].contains(it)));
    }
    let now = world.creature(hero).unwrap().player().unwrap().experience;
    assert_eq!((now - start) % 300, 0);
    assert!(now - start >= 600);
}

fn born_in(world: &mut World, name: &str, places: impl Iterator<Item = Position>) {
    let spawns = places.map(|position| Spawn {
        name: name.into(),
        position,
        seconds: 60,
    });
    let spawns: Vec<_> = spawns.collect();
    assert_eq!(world.populate(&spawns).0, spawns.len());
}

#[test]
fn each_part_of_the_map_has_one_echo_and_another_after_it() {
    let mut world = world();
    born_in(&mut world, "rat", (0..10).map(|n| at(2 * n, 1)));
    born_in(&mut world, "dragon", (0..10).map(|n| at(2 * n, 40)));
    // Too small a part, and a barred one.
    born_in(&mut world, "rat", (0..3).map(|n| at(2 * n, 20)));
    born_in(&mut world, "rat", (0..10).map(|n| at(2 * n, 55)));
    let parts = [[1_u16; 10].as_slice(), &[2; 10], &[3; 3], &[4; 10]].concat();
    world.note_echo_parts(0, &parts[..15]);
    world.note_echo_parts(15, &parts[15..]);
    world.bar_echoes(at(0, 50), at(59, 59));
    assert_eq!(world.start_echoes(), 2);
    let mut found: Vec<_> = world.echoes().collect();
    found.sort_by_key(|it| it.0.y);
    let [(first, RAT), (second, DRAGON)] = found[..] else {
        panic!("{found:?}");
    };
    assert_eq!((first.y, second.y), (101, 140));
    let turned = world.creatures_at(first).count();
    assert_eq!(turned, 0, "the monster became the echo");

    let hero = player(&mut world, at(50, 30));
    world.teleport(hero, first).unwrap();
    assert_eq!(world.echoes().count(), 1);
    world.teleport(hero, at(50, 30)).unwrap();
    pass(&mut world, 20 * MINUTE - 1);
    assert_eq!(world.echoes().count(), 1);
    pass(&mut world, 31 * MINUTE);
    assert_eq!(world.echoes().count(), 2);
}

#[test]
fn monsters_that_die_may_leave_one() {
    let mut world = world();
    let hero = player(&mut world, at(50, 50));
    for _ in 0..400 {
        let rat = world.create_monster("rat", at(30, 30), None, true).unwrap();
        kill(&mut world, hero, rat);
    }
    assert_eq!(world.echoes().count(), 0, "not those scripts bring");
    world.start_echoes();
    born_in(&mut world, "rat", (0..50).map(|n| at(n, 10)));
    let mut now = 0;
    for _ in 0..40 {
        for id in monsters(&world) {
            kill(&mut world, hero, id);
        }
        now += 2 * MINUTE;
        pass(&mut world, now);
    }
    let left = world.echoes().count();
    assert!((2..25).contains(&left), "{left}");
    assert!(
        world
            .echoes()
            .all(|(place, race)| place.y == 110 && race == RAT)
    );
}
