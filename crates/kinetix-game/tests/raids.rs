// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids: when they come, what they bring and how they leave.
#![allow(clippy::unwrap_used)]

use kinetix_core::{Data, Position};
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
    raids::{Band, Happening, Raid, Rhythm, Step},
};
use kinetix_game::{
    Creature, CreatureKind, GameEvent, MessageKind, MonsterKind, RaidRefusal, World,
};

const SAFE: u32 = 1;
const SIZE: u16 = 24;
const MINUTE: u64 = 60;
const HOUR: u64 = 60 * MINUTE;
const DAY: u64 = 24 * HOUR;
/// The server save is at nine, and the world opens an hour later.
const SAVE: u64 = 9 * HOUR;
const OPENS: u64 = 20_000 * DAY + SAVE + HOUR;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// The first column is a protection zone.
fn world(opens: u64) -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(1, ground);
    let tiles: Vec<_> = (0..SIZE * SIZE)
        .map(|n| RawTile {
            position: at(n % SIZE, n / SIZE),
            flags: if n % SIZE == 0 { SAFE } else { 0 },
            items: vec![RawItem {
                type_id: 1,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.choose_luck(1);
    world.set_epoch(opens);
    world.set_server_save(SAVE);
    for name in ["Rat", "Wolf"] {
        world.define_monster(MonsterKind {
            name: name.into(),
            max_health: 20,
            ..MonsterKind::default()
        });
    }
    world
}

fn wave(after: u64, area: (Position, Position), name: &str, amount: u32) -> Step {
    Step {
        after: after.try_into().unwrap(),
        what: Happening::Wave {
            areas: vec![area],
            monsters: vec![Band {
                name: name.into(),
                least: amount,
                most: amount,
            }],
        },
    }
}

fn raid(name: &str, rhythm: Rhythm, lasts: u64, steps: Vec<Step>) -> Raid {
    Raid {
        name: name.into(),
        rhythm,
        lasts: lasts.try_into().unwrap(),
        steps,
    }
}

fn anywhere(after: u64, name: &str, amount: u32) -> Step {
    wave(after, (at(1, 1), at(20, 20)), name, amount)
}

/// Lets time pass until some seconds after the world opened.
fn live(world: &mut World, until: u64) {
    let until = until * 1000;
    while let Some(when) = world.next_due_at().filter(|&when| when <= until) {
        world.take_due(when);
        world.take_events();
    }
    world.set_time(until);
}

fn starts_in(world: &World, name: &str) -> Option<u64> {
    let news = world.raids().find(|news| &*news.raid.name == name);
    news.unwrap().starts_in
}

fn is_running(world: &World, name: &str) -> bool {
    let mut raids = world.raids();
    raids.any(|news| &*news.raid.name == name && news.is_running)
}

#[test]
fn they_stay_out_of_protection_zones() {
    let mut world = world(OPENS);
    let steps = vec![
        // Twice where monsters may not be, and once beside it.
        wave(0, (at(0, 3), at(0, 3)), "Rat", 1),
        wave(0, (at(0, 3), at(0, 4)), "Rat", 5),
        wave(0, (at(1, 4), at(1, 4)), "Rat", 6),
    ];
    world.load_raids(vec![raid("Rats", Rhythm::Called, HOUR, steps)]);
    world.start_raid("Rats").unwrap();
    while let Some(when) = world.next_due_at().filter(|&when| when < 1000) {
        world.take_due(when);
    }
    let rats: Vec<_> = world.creatures_around(at(1, 4), 5, 7..=7).collect();
    assert_eq!(rats.len(), 6, "one place is enough for all");
    for rat in rats {
        assert!(!world.is_safe_zone(world.creature(rat).unwrap().position()));
    }

    let region = world.add_region();
    let marked = world.region_mut(region).unwrap();
    marked.mark(at(0, 4), at(1, 4), true);
    assert_eq!(world.places_for_monsters(region, 3), [at(1, 4); 3]);
    let marked = world.region_mut(region).unwrap();
    marked.mark(at(1, 4), at(1, 4), false);
    assert!(world.places_for_monsters(region, 3).is_empty());
}

#[test]
fn they_warn_come_in_waves_and_leave() {
    let mut world = world(OPENS);
    let mut watcher = Creature::new("Ana", at(0, 0), 100);
    watcher.kind = CreatureKind::Player(Box::default());
    let watcher = world.add_creature(watcher);
    let warning = Step {
        after: 10,
        what: Happening::Warning("Rats!".into()),
    };
    let steps = vec![warning, anywhere(20, "Rat", 4), anywhere(30, "Rat", 2)];
    world.load_raids(vec![
        raid("Rats", Rhythm::Called, HOUR, steps),
        raid(
            "Wolves",
            Rhythm::Called,
            2 * HOUR,
            vec![anywhere(5, "Wolf", 3)],
        ),
    ]);
    assert_eq!(world.start_raid("nothing"), Err(RaidRefusal::Unknown));
    assert_eq!(world.start_raid("rats"), Ok(()));
    assert_eq!(world.start_raid("Rats"), Err(RaidRefusal::AlreadyComing));
    // One does not wait for the other.
    assert_eq!(world.start_raid("Wolves"), Ok(()));
    live(&mut world, 9);
    assert_eq!(world.monster_count(), 3);

    while let Some(when) = world.next_due_at().filter(|&when| when <= 10_000) {
        world.take_due(when);
    }
    let told = world.take_events().into_iter().filter(|event| {
        matches!(event, GameEvent::Told { id, kind: MessageKind::Event, text, .. }
            if *id == watcher && &**text == "Rats!")
    });
    assert_eq!(told.count(), 1);
    live(&mut world, 20);
    assert_eq!(world.monster_count(), 7);
    live(&mut world, 30);
    assert_eq!(world.monster_count(), 9);
    assert!(is_running(&world, "Rats"));
    live(&mut world, 30 + MINUTE);
    assert!(!is_running(&world, "Rats"), "all of it has come");

    // They leave together with those that serve them, each raid at its time.
    let near: Vec<_> = world.creatures_around(at(10, 10), 20, 7..=7).collect();
    let named = |world: &World, name: &str| {
        let mut near = near.iter().copied();
        near.find(|&id| &*world.creature(id).unwrap().name == name)
    };
    let (rat, wolf) = (named(&world, "Rat"), named(&world, "Wolf"));
    let servant = world.create_monster("Wolf", at(5, 5), None, true);
    world.set_master(servant.unwrap(), rat);
    live(&mut world, HOUR - 1);
    assert_eq!(world.monster_count(), 10);
    live(&mut world, HOUR);
    assert_eq!(world.monster_count(), 3);
    assert!(world.creature(wolf.unwrap()).is_some());
    live(&mut world, 2 * HOUR);
    assert_eq!(world.monster_count(), 0);
    assert!(world.creature(watcher).is_some());
}

#[test]
fn they_come_within_their_days_and_leave_before_the_save() {
    let mut world = world(OPENS);
    let rhythm = Rhythm::Days { least: 2, most: 4 };
    let lasts = 4 * HOUR;
    world.load_raids(vec![raid(
        "Rats",
        rhythm,
        lasts,
        vec![anywhere(0, "Rat", 1)],
    )]);
    assert_eq!(
        starts_in(&world, "Rats"),
        None,
        "the clock was not seen yet"
    );
    live(&mut world, MINUTE);
    let mut last = starts_in(&world, "Rats").unwrap() + MINUTE;
    assert!((HOUR..=4 * DAY + MINUTE).contains(&last));
    for _ in 0..40 {
        // The clock looks once a minute.
        live(&mut world, last - 1);
        assert!(!is_running(&world, "Rats"));
        live(&mut world, last + MINUTE);
        assert!(is_running(&world, "Rats"));
        let since_save = (OPENS + last - SAVE) % DAY;
        assert!(since_save + lasts <= DAY, "it would meet the save");
        let next = last + MINUTE + starts_in(&world, "Rats").unwrap();
        assert!((2 * DAY..=4 * DAY).contains(&(next - last)));
        last = next;
    }
}

#[test]
fn a_restart_changes_nothing_and_a_missed_one_is_gone() {
    let rhythm = Rhythm::Days { least: 5, most: 9 };
    let open = |opens, kept: Option<i64>| {
        let mut world = world(opens);
        world.data.set("raid.next.Rats", kept.map(Data::Whole));
        world.load_raids(vec![raid(
            "Rats",
            rhythm,
            HOUR,
            vec![anywhere(0, "Rat", 1)],
        )]);
        live(&mut world, MINUTE);
        let next = opens + MINUTE + starts_in(&world, "Rats").unwrap();
        let kept = i64::try_from(next).unwrap();
        assert_eq!(world.data.get("raid.next.Rats"), Some(&Data::Whole(kept)));
        (next, kept, world.monster_count())
    };
    let (next, kept, _) = open(OPENS, None);
    let (again, ..) = open(OPENS + HOUR / 2, Some(kept));
    assert_eq!(again, next);

    // The server was closed when it was to come, and for some of the next ones.
    for late in [DAY, 9 * DAY, 300 * DAY] {
        let opens = next + late;
        let (then, _, count) = open(opens, Some(kept));
        assert_eq!(count, 0);
        assert!(then > opens && then <= opens + 9 * DAY + MINUTE);
    }
    // What cannot be is drawn again.
    for wrong in [i64::MAX, -1, 0] {
        let (then, ..) = open(OPENS, Some(wrong));
        assert!(then > OPENS && then <= OPENS + 9 * DAY + MINUTE);
    }
}

#[test]
fn some_come_many_times_a_day() {
    // The save was an hour ago, so the next one is in two hours.
    let mut world = world(OPENS);
    let steps = vec![anywhere(0, "Rat", 2)];
    let (lasts, rhythm) = (HOUR, Rhythm::Hours(3));
    world.load_raids(vec![raid("Horses", rhythm, lasts, steps.clone())]);
    live(&mut world, MINUTE);
    assert_eq!(starts_in(&world, "Horses"), Some(2 * HOUR - MINUTE));
    for time in 0..10 {
        let start = 2 * HOUR + time * 3 * HOUR;
        live(&mut world, start - 1);
        assert_eq!(world.monster_count(), 0);
        live(&mut world, start + MINUTE);
        assert_eq!(world.monster_count(), 2);
    }
    assert_eq!(world.data.get("raid.next.Horses"), None);

    // The save closed the world for five minutes.
    let mut world = self::world(OPENS - HOUR + 5 * MINUTE);
    world.load_raids(vec![raid("Horses", rhythm, lasts, steps)]);
    live(&mut world, 3 * MINUTE);
    assert_eq!(world.monster_count(), 2);
}
