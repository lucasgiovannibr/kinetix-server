// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Spells, runes and monsters of Canary, cast and hunted on the real map.
//! Needs its folder, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use std::{env, fs, fs::File, path::PathBuf};

use common::Game;
use kinetix_core::{Element, Position, Spot};
use kinetix_data::{items::ItemTypes, map::BaseMap};
use kinetix_game::{Creature, CreatureId, GameEvent, MoveOrder, Player, STAFF, UseOn, World};
use kinetix_lua::Folders;

/// Grass outside of any protection zone.
const FIELD: Position = Position::new(32_369, 32_160, 7);
const BACKPACK: u16 = 2854;
const KNIGHT: u8 = 8;
const SORCERER: u8 = 5;

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let map = File::open(canary.join("data-otservbr-global/world/otservbr.otbm")).unwrap();
    let mut world = World::new(BaseMap::load(map, &types).unwrap(), types);
    world.number_items_from(1_000);
    world.choose_luck(7);
    let field = open_field(&world);
    let game = Game::new(world, field);
    let nothing = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join("nothing");
    fs::create_dir_all(nothing.join("scripts")).unwrap();
    let folders = Folders {
        kinetix: nothing,
        canary: Some(canary),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    game
}

/// The center of a square of free tiles where fighting is allowed.
fn open_field(world: &World) -> Position {
    let mut places = (0..200).flat_map(|x| (0..200).map(move |y| (x, y)));
    let (x, y) = places
        .find(|&(x, y)| {
            (0..9).all(|by_x| {
                (0..9).all(|by_y| {
                    let at = Position::new(FIELD.x - 100 + x + by_x, FIELD.y - 100 + y + by_y, 7);
                    let traits = world.traits(at);
                    traits.has_ground() && !traits.blocks() && !world.is_safe_zone(at)
                })
            })
        })
        .unwrap();
    Position::new(FIELD.x - 96 + x, FIELD.y - 96 + y, 7)
}

impl Game {
    fn change(&self, change: impl FnOnce(&mut Player)) {
        let mut world = self.world.borrow_mut();
        change(
            world
                .creature_mut(self.player)
                .unwrap()
                .player_mut()
                .unwrap(),
        );
    }

    fn become_hunter(&self, vocation: u8, level: u32) {
        self.change(|player| {
            player.vocation = vocation;
            player.level = level;
            player.experience = kinetix_game::experience_for_level(level);
            player.magic.level = 30;
            player.premium_until = u32::MAX;
            player.soul = 100;
        });
        let mut world = self.world.borrow_mut();
        world.refresh_limits(self.player);
        world.set_health(self.player, 100_000);
        world.give_mana(self.player, 100_000, None);
        drop(world);
        self.engine.settle(self.now);
        self.events();
    }

    fn monster(&self, name: &str, x: i32, y: i32) -> CreatureId {
        let at = self.position();
        let place = Position::new(
            at.x.checked_add_signed(i16::try_from(x).unwrap()).unwrap(),
            at.y.checked_add_signed(i16::try_from(y).unwrap()).unwrap(),
            at.z,
        );
        let id = self
            .world
            .borrow_mut()
            .create_monster(name, place, None, false)
            .unwrap();
        self.engine.settle(self.now);
        id
    }

    fn say(&mut self, text: &str) -> bool {
        self.now += 10_000;
        self.world.borrow_mut().set_time(self.now);
        self.engine.say(self.player, text, self.now)
    }

    fn health(&self, id: CreatureId) -> Option<u32> {
        self.world.borrow().creature(id).map(Creature::health)
    }

    fn mana(&self) -> u32 {
        let world = self.world.borrow();
        world.creature(self.player).unwrap().player().unwrap().mana
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn spells_runes_and_monsters_of_canary_work() {
    let mut game = start();
    spells_of_a_sorcerer(&mut game);
    runes(&mut game);
    potions(&mut game);
    spells_of_a_knight(&mut game);
    monsters_fight_back(&mut game);
    scripts_add_to_loot(&mut game);
}

fn spells_of_a_sorcerer(game: &mut Game) {
    game.become_hunter(SORCERER, 100);
    let full = game.mana();
    game.world.borrow_mut().set_health(game.player, 50);
    assert!(game.say("exura"));
    assert!(game.health(game.player) > Some(50), "{:?}", game.told());
    assert_eq!(game.mana(), full - 20);
    assert!(!game.say("exura is nice"), "only talking");
    assert!(!game.say("hello"));

    // Not for this vocation: nothing is spent.
    game.told();
    assert!(game.say("exori"));
    assert_eq!(game.told(), ["Your vocation cannot use this spell."]);

    let rat = game.monster("Rat", 0, 1);
    game.world
        .borrow_mut()
        .turn(game.player, kinetix_core::Direction::South);
    assert!(game.say("exori flam"));
    assert_eq!(game.health(rat), None, "{:?}", game.events());

    // Haste comes and goes.
    let speed = |game: &Game| game.world.borrow().creature(game.player).unwrap().pace();
    let before = speed(game);
    assert!(game.say("utani hur"));
    assert!(speed(game) > before);
    game.live(60_000);
    assert_eq!(speed(game), before);
}

fn runes(game: &mut Game) {
    const SUDDEN_DEATH: u16 = 3155;
    game.become_hunter(SORCERER, 200);
    for item in [BACKPACK, SUDDEN_DEATH] {
        game.run(&format!("assert(world.players()[1]:give({item}, 1))"));
    }
    game.use_from(Spot::Body(3), 0, BACKPACK, UseOn::Itself { window: 0 });
    let dragon = game.monster("Dragon", 2, 0);
    let whole = game.health(dragon).unwrap();
    game.now += 10_000;
    game.use_from(
        Spot::Window {
            window: 0,
            index: 0,
        },
        0,
        SUDDEN_DEATH,
        UseOn::Creature(dragon),
    );
    let left = game.health(dragon).unwrap_or(0);
    let events = game.events();
    assert!(left < whole, "{events:?}");
    let wasted = GameEvent::Wasted {
        id: game.player,
        type_id: SUDDEN_DEATH,
    };
    assert!(events.contains(&wasted), "the analyser counts the rune");
    let world = &game.world;
    assert_eq!(
        world
            .borrow()
            .count_carried(game.player, SUDDEN_DEATH, None),
        0
    );
    world.borrow_mut().remove_creature(dragon);
}

fn potions(game: &mut Game) {
    const HEALTH_POTION: u16 = 266;
    const FLASK: u16 = 285;
    game.run(&format!(
        "assert(world.players()[1]:give({HEALTH_POTION}, 2))"
    ));
    game.now += 10_000;
    game.events();
    game.use_from(
        Spot::Window {
            window: 0,
            index: 0,
        },
        0,
        HEALTH_POTION,
        UseOn::Creature(game.player),
    );
    let events = game.events();
    let drank = |it: &GameEvent| matches!(it, GameEvent::Drank { .. });
    assert!(events.iter().any(drank), "{events:?}");
    let wasted = GameEvent::Wasted {
        id: game.player,
        type_id: HEALTH_POTION,
    };
    assert!(events.contains(&wasted));
    let world = game.world.borrow();
    let count = |type_id| world.count_carried(game.player, type_id, None);
    assert_eq!((count(HEALTH_POTION), count(FLASK)), (1, 1));
}

fn spells_of_a_knight(game: &mut Game) {
    const SWORD: u16 = 3264;
    game.become_hunter(KNIGHT, 100);
    game.told();
    game.say("exori");
    assert_eq!(
        game.told(),
        ["You need to equip a weapon to use this spell."]
    );
    game.run(&format!("assert(world.players()[1]:give({SWORD}, 1))"));
    let order = MoveOrder {
        from: Spot::Window {
            window: 0,
            index: 0,
        },
        stack: 0,
        type_id: SWORD,
        to: Spot::Body(6),
        count: 1,
    };
    game.world
        .borrow_mut()
        .move_item(game.player, order, game.now);
    game.engine.settle(game.now);
    let around = [game.monster("Rat", 1, 0), game.monster("Rat", -1, 0)];
    game.say("exori");
    for rat in around {
        assert_eq!(game.health(rat), None, "{:?}", game.told());
    }
}

/// What the scripts of Canary add to the bodies of monsters.
fn scripts_add_to_loot(game: &mut Game) {
    game.become_hunter(KNIGHT, 100);
    game.change(|player| player.stamina_minutes = 2_000);
    let boosted = {
        let mut world = game.world.borrow_mut();
        world.choose_boosted();
        let today = world.boosted().beast;
        let mut beasts = world.beasts();
        let (_, kind) = beasts.find(|(beast, _)| beast.race == today).unwrap();
        kind.key.to_string()
    };
    for (name, is_boosted) in [(&*boosted, true), ("Rat", boosted == "Rat")] {
        let monster = game.monster(name, 1, 0);
        game.told();
        let blow = [(Element::Physical, 1_000_000), Default::default()];
        game.world.borrow_mut().go_on_hurting(
            monster,
            blow,
            Some(game.player),
            kinetix_game::Mark::default(),
        );
        game.engine.settle(game.now);
        let told = game.told();
        let loot = told.iter().find(|text| text.starts_with("Loot of"));
        let loot = loot.cloned().unwrap_or_default();
        assert!(!loot.is_empty(), "{name}: {told:?}");
        assert_eq!(loot.contains("boosted loot"), is_boosted, "{loot}");
    }
}

fn monsters_fight_back(game: &mut Game) {
    let at = game.position();
    game.become_hunter(KNIGHT, 100);
    // With everything scripts ask to hear about a player.
    assert!(game.engine.login(game.player, game.now));
    let _ = game.monster("Dragon Lord", 2, 0);
    game.events();
    let whole = game.health(game.player);
    game.live(20_000);
    let events = game.events();
    assert!(game.health(game.player) < whole);
    assert!(
        events
            .iter()
            .any(|event| matches!(event, GameEvent::Missile { .. } | GameEvent::Effect { .. })),
    );
    assert_eq!(game.position(), at);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn monsters_of_two_sides_fight_each_other() {
    let mut game = start();
    game.become_hunter(KNIGHT, 1_000);
    // Monsters leave the staff alone, but wake when it comes.
    game.change(|player| player.rank = STAFF);
    for (one, other) in [
        ("Deepling Guard", "Deathling Scout"),
        ("Usurper Knight", "Lion Knight"),
        ("Efreet", "Marid"),
    ] {
        let pair = [game.monster(one, 2, 0), game.monster(other, 2, 1)];
        let whole = pair.map(|id| game.health(id));
        game.live(15_000);
        let left = pair.map(|id| game.health(id));
        assert!(left[0] < whole[0] && left[1] < whole[1], "{one}: {left:?}");
        for id in pair {
            game.world.borrow_mut().remove_creature(id);
        }
        game.events();
    }
}

/// Everything that follows `mark` between quotes, in the files of a folder.
fn quoted(folder: &str, mark: &str) -> Vec<String> {
    let mut found = Vec::new();
    let mut folders = vec![PathBuf::from(env::var_os("KINETIX_CANARY").unwrap()).join(folder)];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else if let Ok(text) = fs::read_to_string(&path) {
                let after = text.split(mark).skip(1);
                found.extend(after.filter_map(|rest| Some(rest.split_once('"')?.0.to_owned())));
            }
        }
    }
    found.sort();
    found.dedup();
    found
}

/// Script errors go to the log, which this prints.
#[test]
#[ignore = "needs the folder of Canary"]
fn every_monster_of_canary_fights() {
    let mut game = start();
    let names = quoted("data-otservbr-global/monster", "Game.createMonsterType(\"");
    assert!(names.len() > 1_600);
    for name in names {
        game.become_hunter(KNIGHT, 1_000);
        println!("fighting {name}");
        let world = &game.world;
        let place = game.position();
        let near = Position::new(place.x + 1, place.y, place.z);
        let born = world.borrow_mut().create_monster(&name, near, None, true);
        assert!(born.is_some(), "{name}");
        game.live(8_000);
        let there: Vec<_> = game
            .world
            .borrow()
            .creatures_around(place, 20, 0..=15)
            .filter(|&id| id != game.player)
            .collect();
        // They die by the hand of the player, with all that scripts add.
        for &id in &there {
            let blow = [(Element::Physical, 100_000_000), Default::default()];
            game.world.borrow_mut().go_on_hurting(
                id,
                blow,
                Some(game.player),
                kinetix_game::Mark::default(),
            );
            game.engine.settle(game.now);
        }
        for id in there {
            game.world.borrow_mut().remove_creature(id);
        }
        game.engine.settle(game.now);
        assert!(game.health(game.player).is_some());
        game.place(place);
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn every_spell_of_canary_can_be_cast() {
    let mut game = start();
    let place = game.position();
    for words in quoted("data/scripts/spells", ":words(\"") {
        for vocation in [5, 6, 7, 8, 10] {
            println!("casting {words}");
            game.become_hunter(vocation, 1_000);
            let dragon = game.monster("Dragon", 1, 0);
            game.world
                .borrow_mut()
                .set_target(game.player, Some(dragon));
            game.say(&words);
            game.live(3_000);
            game.world.borrow_mut().remove_creature(dragon);
            game.engine.settle(game.now);
            game.place(place);
        }
    }
}

/// Every slice full.
fn full_wheel() -> kinetix_game::Points {
    let quarter = |numbers: [usize; 9]| {
        numbers
            .into_iter()
            .zip([200, 150, 150, 100, 100, 100, 75, 75, 50])
    };
    let mut points = [0; kinetix_game::SLICES];
    for quarter in [
        quarter([1, 2, 7, 3, 8, 13, 9, 14, 15]),
        quarter([6, 5, 12, 4, 11, 18, 10, 17, 16]),
        quarter([31, 25, 32, 19, 26, 33, 20, 27, 21]),
        quarter([36, 30, 35, 24, 29, 34, 23, 28, 22]),
    ] {
        for (number, most) in quarter {
            points[number - 1] = most;
        }
    }
    points
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_wheel_teaches_spells_of_canary() {
    const TWO_HANDED: u16 = 3265;
    const BOW: u16 = 3350;
    const FISTS: u16 = 17_828;
    let mut game = start();
    let place = game.position();
    let slot = |item: u16, slot| kinetix_core::StoredItem {
        id: 900 + u64::from(item),
        place: kinetix_core::ItemPlace::Body(slot),
        type_id: item,
        count: 1,
        attributes: None,
    };
    for (vocation, weapon, spells) in [
        (
            8,
            TWO_HANDED,
            vec![(261, "exori amp kor"), (264, "uteta res eq")],
        ),
        (
            7,
            BOW,
            vec![
                (268, "utevo grav san"),
                (258, "exevo tempo mas san"),
                (265, "uteta res sac"),
            ],
        ),
        (
            5,
            3265,
            vec![(260, "exevo max mort"), (266, "uteta res ven")],
        ),
        (
            6,
            3265,
            vec![
                (263, "exevo ulus frigo"),
                (262, "exevo ulus tera"),
                (267, "uteta res dru"),
            ],
        ),
        (
            10,
            FISTS,
            vec![(295, "exori gran mas nia"), (283, "uteta res tio")],
        ),
    ] {
        game.become_hunter(vocation, 6_000);
        game.world
            .borrow_mut()
            .equip(game.player, vec![slot(weapon, 6)]);
        let known = |game: &Game, spell| {
            let world = game.world.borrow();
            world.known_spells(game.player).contains(&spell)
        };
        for (_, words) in &spells {
            game.told();
            game.say(words);
            assert_eq!(game.told(), ["You need to learn this spell first."]);
        }
        let points = full_wheel();
        game.world
            .borrow_mut()
            .apply_wheel(game.player, &points, [None; 8]);
        game.engine.settle(game.now);
        for (spell, words) in spells {
            assert!(known(&game, spell), "{words}");
            game.place(place);
            game.world.borrow_mut().set_health(game.player, 100_000);
            game.world
                .borrow_mut()
                .turn(game.player, kinetix_core::Direction::East);
            // Some of them share a wait.
            game.now += 60_000;
            let ox = game.monster("Dragon Lord", 2, 0);
            let whole = game.health(ox).unwrap();
            game.world.borrow_mut().set_target(game.player, Some(ox));
            game.told();
            let mana = game.mana();
            game.say(words);
            assert!(game.mana() < mana, "{words}: {:?}", game.told());
            game.live(3_500);
            let left = game.health(ox).unwrap_or(0);
            let world = &game.world;
            match spell {
                264..=267 | 283 => {
                    assert!(world.borrow().avatar_left(game.player) > 0);
                    game.live(15_000);
                    assert_eq!(game.world.borrow().avatar_left(game.player), 0);
                }
                268 => {}
                _ => assert!(left < whole, "{words} did nothing"),
            }
            game.world.borrow_mut().remove_creature(ox);
            game.engine.settle(game.now);
        }
        game.world
            .borrow_mut()
            .set_time(game.now + 10 * 3600 * 1000);
        game.now += 10 * 3600 * 1000;
        // Everything given back for the next one, which can be done anywhere
        // only like this.
        game.change(|player| {
            player.wheel = kinetix_game::Wheel::default();
        });
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_scroll_of_canary_gives_points_once() {
    const SCROLL: u16 = 43_947;
    let mut game = start();
    game.become_hunter(KNIGHT, 100);
    for item in [BACKPACK, SCROLL, SCROLL] {
        game.run(&format!("assert(world.players()[1]:give({item}, 1))"));
    }
    game.use_from(Spot::Body(3), 0, BACKPACK, UseOn::Itself { window: 0 });
    let from = Spot::Window {
        window: 0,
        index: 0,
    };
    for _ in 0..2 {
        game.now += 5_000;
        game.world.borrow_mut().set_time(game.now);
        game.use_from(from, 0, SCROLL, UseOn::Itself { window: 1 });
    }
    let world = game.world.borrow();
    assert_eq!(world.wheel_points(game.player), (50, 5));
    assert_eq!(world.count_carried(game.player, SCROLL, None), 1);
}
