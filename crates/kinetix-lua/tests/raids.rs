// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids on the real map, with its houses and temples:
//!
//! `cargo test --release -p kinetix-lua --test raids -- --ignored`
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{collections::HashSet, fs, fs::File};

use common::Game;
use kinetix_core::Position;
use kinetix_data::{
    houses,
    items::ItemTypes,
    map::BaseMap,
    raids::{self, Happening, Raid},
};
use kinetix_game::{GameEvent, World};
use kinetix_lua::Folders;

const TEMPLE: Position = Position::new(32_369, 32_241, 7);

fn raids_of_each_file() -> Vec<Raid> {
    let files = fs::read_dir(common::content().join("raids")).unwrap();
    let paths = files.map(|file| file.unwrap().path());
    let paths = paths.filter(|path| path.extension().is_some_and(|it| it == "xml"));
    let raids = paths.flat_map(|path| {
        let read = raids::read(&fs::read_to_string(&path).unwrap());
        read.unwrap_or_else(|error| panic!("{}: {error}", path.display()))
    });
    raids.collect()
}

fn start() -> Game {
    let content = common::content();
    let read = |path: &str| fs::read(content.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("items/appearances.dat")).unwrap();
    types.apply_xml(&read("items/items.xml")).unwrap();
    let map = File::open(content.join("world/otservbr.otbm")).unwrap();
    let mut world = World::new(BaseMap::load(map, &types).unwrap(), types);
    let plans = String::from_utf8(read("world/otservbr-house.xml")).unwrap();
    world.load_houses(houses::read(&plans).unwrap());
    world.number_items_from(1_000);
    world.choose_luck(5);
    world.load_raids(raids_of_each_file());
    let game = Game::new(world, TEMPLE);
    let folders = Folders {
        own: common::own_scripts(),
        ported: Some(content),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    game
}

impl Game {
    /// Runs a script written for Canary.
    fn old(&self, source: &str) {
        self.engine.run_old("test", source).unwrap();
        self.engine.settle(self.now);
    }
}

/// Places outside of protection zones where someone can stand.
fn open_places(world: &World, (from, to): (Position, Position)) -> usize {
    let floors = from.z..=to.z;
    let all = floors.flat_map(|z| {
        (from.y..=to.y).flat_map(move |y| (from.x..=to.x).map(move |x| Position::new(x, y, z)))
    });
    let open = |&at: &Position| {
        let traits = world.traits(at);
        traits.has_ground() && !traits.blocks() && !world.is_safe_zone(at)
    };
    all.filter(open).count()
}

#[test]
#[ignore = "needs the content and the map"]
fn rats_do_not_come_to_the_temple_nor_to_houses() {
    let mut game = start();
    let corners = (
        Position::new(32_331, 32_182, 7),
        Position::new(32_426, 32_261, 7),
    );
    {
        let world = game.world.borrow();
        assert!(world.is_safe_zone(TEMPLE));
        let houses = (corners.0.x..=corners.1.x)
            .flat_map(|x| (corners.0.y..=corners.1.y).map(move |y| Position::new(x, y, 7)))
            .filter(|&at| world.house_at(at).is_some());
        assert!(houses.count() > 100, "there are houses to stay out of");
    }
    game.old("assert(Game.startRaid('Rats in Thais') == RETURNVALUE_NOERROR)");
    let (mut most, mut warnings) = (0, Vec::new());
    // Until after its last wave.
    for _ in 0..34 * 6 {
        game.live(10_000);
        warnings.extend(game.told());
        let world = game.world.borrow();
        let middle = Position::new(32_378, 32_221, 7);
        let rats: Vec<_> = world
            .creatures_around(middle, 80, 0..=15)
            .filter_map(|id| world.creature(id))
            .filter(|creature| creature.monster().is_some())
            .map(|rat| rat.position())
            .collect();
        for &rat in &rats {
            assert!(
                !world.is_safe_zone(rat),
                "at {rat:?}, {:?}",
                world.house_at(rat).map(|it| &it.plan.name)
            );
        }
        most = most.max(rats.len());
    }
    assert_eq!(most, 120);
    warnings.retain(|text| text.contains("Rat"));
    assert_eq!(warnings, ["Rat Plague in Thais!"; 2]);
}

#[test]
#[ignore = "needs the content and the map"]
fn the_map_tells_only_about_raids_with_a_warning() {
    let mut game = start();
    game.old(
        r#"
        local raids = CyclopediaMap.getRaids()
        assert(raids["Rats in Thais"].announced and not raids["Tyrn"].announced)
        assert(raids["Rats in Thais"].area and raids["Rats in Thais"].subarea)
        marks = {}
        CyclopediaMap.sendActiveRaid = function(_, position)
            marks[#marks + 1] = position
        end
        Game.startRaid("Tyrn")
        CyclopediaMap.updateRaids()
        assert(#marks == 0)
        Game.startRaid("Rats in Thais")
        CyclopediaMap.updateRaids()
        assert(#marks == 1)
        "#,
    );
    // By now it is known when each one comes, but for those only called.
    game.live(61_000);
    game.old(
        r#"
        local called = { Chayenne = true, Morshabaal = true }
        for _, raid in ipairs(Game.getRaids()) do
            assert((raid.startsIn == nil) == (called[raid.name] == true), raid.name)
        end
        "#,
    );
}

#[test]
#[ignore = "needs the content and the map"]
fn the_staff_calls_raids_and_sees_when_they_come() {
    let mut game = start();
    game.live(61_000);
    if let Some(tester) = game.world.borrow_mut().creature_mut(game.player) {
        tester.player_mut().unwrap().rank = 6;
    }
    let say = |text: &str| {
        game.events();
        assert!(game.engine.say(game.player, text, game.now), "{text}");
        game.engine.settle(game.now);
        game.events()
    };
    let told = |events: &[GameEvent], what: &str| {
        let mut events = events.iter();
        events.any(|event| matches!(event, GameEvent::Told { text, .. } if text.contains(what)))
    };
    let page = |events: &[GameEvent]| {
        let page = events.iter().find_map(|event| match event {
            GameEvent::PageShown { page, .. } => Some(page.text.to_string()),
            _ => None,
        });
        page.unwrap()
    };
    assert!(told(&say("/raid nothing"), "No such raid exists."));
    assert!(told(&say("/raid rats in thais"), "Raid started."));
    assert!(told(
        &say("/raid Rats in Thais"),
        "This raid is still coming."
    ));
    let all = page(&say("/listraid"));
    assert_eq!(all.lines().count(), raids_of_each_file().len());
    assert!(all.contains("Rats in Thais: now") && all.contains("Chayenne: only when called"));
    let some = page(&say("/listraid ferumbras"));
    assert!(
        some.starts_with("Ferumbras: 20") && some.lines().count() == 1,
        "{some}"
    );
}

#[test]
#[ignore = "needs the content and the map"]
fn every_raid_has_room_outside_of_protection_zones() {
    let game = start();
    let world = game.world.borrow();
    let raids = raids_of_each_file();
    assert!(raids.len() > 100);
    let (mut wrong, mut names) = (Vec::new(), HashSet::new());
    for raid in &raids {
        if !names.insert(raid.name.to_lowercase()) {
            wrong.push(format!("{}: twice", raid.name));
        }
        for step in &raid.steps {
            let Happening::Wave { areas, monsters } = &step.what else {
                continue;
            };
            let amount: u32 = monsters.iter().map(|band| band.most).sum();
            for &area in areas {
                // Whoever is called to one place finds another beside it.
                let needed = if area.0 == area.1 { 1 } else { amount as usize };
                let places = open_places(&world, area);
                if places < needed {
                    wrong.push(format!(
                        "{}: {places} places for {amount} at {area:?}",
                        raid.name
                    ));
                }
            }
            for band in monsters {
                if world.monster_kind(&band.name).is_none() {
                    wrong.push(format!("{}: no monster {}", raid.name, band.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "needs the content and the map"]
fn all_monsters_of_each_raid_come() {
    let mut game = start();
    let mut wrong = Vec::new();
    for mut raid in raids_of_each_file() {
        // All at once, so that nothing has time to happen to them.
        raid.steps.iter_mut().for_each(|step| step.after = 0);
        let (name, mut least) = (raid.name.clone(), 0);
        for step in &raid.steps {
            if let Happening::Wave { monsters, .. } = &step.what {
                least += monsters
                    .iter()
                    .map(|band| band.least as usize)
                    .sum::<usize>();
            }
        }
        let before = {
            let mut world = game.world.borrow_mut();
            world.load_raids(vec![raid]);
            world.start_raid(&name).unwrap();
            world.monster_count()
        };
        game.live(1);
        let came = game.world.borrow().monster_count() - before;
        if came < least {
            wrong.push(format!("{name}: {came} of {least}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
