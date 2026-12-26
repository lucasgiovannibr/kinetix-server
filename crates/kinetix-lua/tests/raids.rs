// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids on the real map, with its houses and temples:
//!
//! `cargo test --release -p kinetix-lua --test raids -- --ignored`
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{fs, fs::File};

use common::Game;
use kinetix_core::Position;
use kinetix_data::{
    houses,
    items::ItemTypes,
    map::BaseMap,
    raids::{self, Happening, Raid},
};
use kinetix_game::World;
use kinetix_lua::Folders;

const TEMPLE: Position = Position::new(32_369, 32_241, 7);

fn listed_raids() -> Vec<Raid> {
    let folder = common::content().join("raids");
    let read = |file: &str| fs::read_to_string(folder.join(file)).unwrap();
    let list = raids::read_list(&read("raids.xml")).unwrap();
    let raids = list.into_iter().map(|listed| Raid {
        steps: raids::read_steps(&read(&listed.file)).unwrap(),
        name: listed.name,
        every: listed.every,
        rest: listed.rest,
        repeats: listed.repeats,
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
    world.load_raids(listed_raids());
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
    game.old("assert(Raid.registry['thais.rats']:tryStart(true))");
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
    let game = start();
    game.old(
        r#"
        local raids = CyclopediaMap.getRaids()
        assert(raids["thais.rats"].announced and raids["Orc Backpack"])
        assert(raids["OrcsThais"].announced and not raids["darashia.tyrn"].announced)
        local marks = {}
        CyclopediaMap.sendActiveRaid = function(_, position)
            marks[#marks + 1] = position
        end
        Raid.registry["darashia.tyrn"]:tryStart(true)
        CyclopediaMap.updateRaids()
        assert(#marks == 0)
        Raid.registry["thais.rats"]:tryStart(true)
        CyclopediaMap.updateRaids()
        assert(#marks == 1)
        "#,
    );
}

#[test]
#[ignore = "needs the content and the map"]
fn every_raid_has_room_outside_of_protection_zones() {
    let game = start();
    let mut wrong = Vec::new();
    for raid in listed_raids() {
        for step in &raid.steps {
            let Happening::Arrival { area, monsters } = &step.what else {
                continue;
            };
            let world = game.world.borrow();
            if open_places(&world, *area) == 0 {
                wrong.push(format!("{}: no room at {area:?}", raid.name));
            }
            for band in monsters {
                if world.monster_kind(&band.name).is_none() {
                    wrong.push(format!("{}: no monster {}", raid.name, band.name));
                }
            }
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
    game.old(
        r#"
        local wrong, seen = {}, 0
        local spawn = Encounter.spawnMonsters
        for name, raid in pairs(Raid.registry) do
            seen = seen + 1
            local zone = raid:getSpawnZone()
            Encounter.spawnMonsters = function(_, config)
                if not MonsterType(config.name) then
                    wrong[#wrong + 1] = name .. ": no monster " .. config.name
                end
                local at = config.position
                local tile = at and Tile(at)
                if at and not (tile and tile:isWalkable(true, false, false, false, true)) then
                    wrong[#wrong + 1] = name .. ": " .. config.name .. " cannot be at its place"
                elseif not at and #zone:monsterPlaces(config.amount) < config.amount then
                    wrong[#wrong + 1] = name .. ": no room for " .. config.name
                end
            end
            raid.timeToSpawnMonsters = 0
            for _, stage in ipairs(raid.stages) do
                raid.addEvent = function() end
                stage.start()
            end
        end
        Encounter.spawnMonsters = spawn
        assert(seen > 15, seen)
        assert(#wrong == 0, table.concat(wrong, "\n"))
        "#,
    );
}
