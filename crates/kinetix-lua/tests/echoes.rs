// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Echo raids on the real map, with its monsters. Needs the folder of Canary,
//! as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{collections::BTreeSet, env, fs, fs::File, path::PathBuf};

use common::Game;
use kinetix_core::Position;
use kinetix_data::{items::ItemTypes, map::BaseMap, spawns};
use kinetix_game::{Aim, Blow, CreatureId, EchoMark, GameEvent, Strike, UseOn, World};
use kinetix_lua::Folders;

const START: Position = Position::new(32_375, 31_158, 8);
const ECHO: u16 = 54_133;
const RAT: u16 = 21;

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let map = File::open(canary.join("data-otservbr-global/world/otservbr.otbm")).unwrap();
    let mut world = World::new(BaseMap::load(map, &types).unwrap(), types);
    world.number_items_from(1_000);
    world.choose_luck(5);
    let game = Game::new(world, START);
    let monsters = read("data-otservbr-global/world/otservbr-monster.xml");
    let monsters = spawns::read(&String::from_utf8(monsters).unwrap()).unwrap();
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    assert!(game.world.borrow_mut().populate(&monsters).0 > 50_000);
    game.engine.startup(game.now);
    game.world.borrow_mut().equip(game.player, Vec::new());
    assert!(game.engine.login(game.player, game.now));
    game.world
        .borrow_mut()
        .set_max_health(game.player, 1_000_000);
    game.world.borrow_mut().set_health(game.player, 1_000_000);
    if let Some(player) = game.world.borrow_mut().creature_mut(game.player) {
        player.player_mut().unwrap().stamina_minutes = 2_000;
    }
    game
}

impl Game {
    /// Runs a script written for Canary.
    fn old(&self, source: &str) {
        self.engine.run_old("test", source).unwrap();
        self.engine.settle(self.now);
    }

    fn echoes(&self) -> Vec<(Position, u16)> {
        self.world.borrow().echoes().collect()
    }

    fn marked(&self, mark: EchoMark) -> Vec<CreatureId> {
        let world = self.world.borrow();
        let near = world.creatures_around(self.position(), 10, 0..=15);
        near.filter(|&id| world.echo_mark(id) == Some(mark))
            .collect()
    }

    fn kill(&self, id: CreatureId) {
        let blow = Blow {
            amount: Some((9_000_000, 9_000_000)),
            aggressive: true,
            ..Blow::default()
        };
        let strike = Strike {
            blow,
            ..Strike::default()
        };
        let lives = |world: &World| world.creature(id).is_some_and(|it| it.health() > 0);
        let mut world = self.world.borrow_mut();
        // A hit may be avoided.
        while lives(&world) {
            world.strike(Some(self.player), Aim::Creature(id), &strike);
        }
        drop(world);
        self.engine.settle(self.now);
    }

    fn command(&self, text: &str) -> Vec<String> {
        self.events();
        let _ = self.engine.say(self.player, text, self.now);
        self.engine.settle(self.now);
        self.told()
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn every_part_of_the_map_gets_one_where_players_go() {
    let mut game = start();
    let echoes = game.echoes();
    assert!((150..200).contains(&echoes.len()), "{}", echoes.len());
    let races: BTreeSet<_> = echoes.iter().map(|it| it.1).collect();
    assert!(races.len() > 80, "{}", races.len());
    for &(at, _) in &echoes {
        assert!(game.types_at(at).contains(&ECHO));
        let rookgaard = (31_956..32_191).contains(&at.x) && (32_078..32_300).contains(&at.y);
        assert!(!rookgaard, "{at:?}");
    }
    // Each one lies in another part of the map, and in no room of a boss.
    let places: Vec<_> = echoes
        .iter()
        .map(|(at, _)| format!("{{ x = {}, y = {}, z = {} }}", at.x, at.y, at.z))
        .collect();
    game.old(&format!(
        r#"
        local seen = {{}}
        for _, place in ipairs({{ {} }}) do
            local part = CyclopediaMap.subareaAt(place)
            assert(part and not seen[part])
            seen[part] = true
            for _, zone in ipairs(Position(place):getZones()) do
                assert(zone:getName():sub(1, 5) ~= "boss.")
            end
        end
    "#,
        places.join(", ")
    ));
    // A used one comes back later, somewhere in the same part.
    let (at, _) = echoes[0];
    game.place(at);
    assert_eq!(game.echoes().len(), echoes.len() - 1);
    game.place(START);
    game.live(31 * 60_000);
    assert!(game.echoes().len() >= echoes.len());
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_warden_is_defeated_for_points_and_progress() {
    let mut game = start();
    game.old(
        r#"
        local player = Player("Tester")
        assert(not player:hasAchievement("Echo Initiate"))
    "#,
    );
    let ahead = Position::new(START.x, START.y + 1, START.z);
    let all = game.echoes().len();
    assert!(
        game.world
            .borrow_mut()
            .place_echo(ahead, RAT, Some(kinetix_game::Formation::Warden))
    );
    game.use_at(ahead, ECHO, UseOn::Itself { window: 0 });
    assert_eq!(game.echoes().len(), all, "using it wakes it too");
    let wardens = game.marked(EchoMark::Warden);
    assert_eq!(wardens.len(), 1);
    assert_eq!(game.marked(EchoMark::Empowered).len(), 4);
    game.old(
        r#"
        local player = Player("Tester")
        assert(player:hasAchievement("Echo Initiate"))
        local wardens, others = 0, 0
        for _, creature in ipairs(Game.getSpectators(player:getPosition(), false, false, 7, 7, 5, 5)) do
            if creature:isMonster() then
                wardens = wardens + (creature:isEchoWarden() and 1 or 0)
                others = others + (creature:isEchoEmpowered() and 1 or 0)
            end
        end
        assert(wardens == 1 and others == 4, wardens .. " and " .. others)
    "#,
    );
    game.events();
    game.kill(wardens[0]);
    let events = game.events();
    // A rat is a trivial one: two points.
    let notice = [0x75, 14, 21, 0, 2, 0, 0, 0];
    let is_notice =
        |event: &GameEvent| matches!(event, GameEvent::Sent { message, .. } if **message == notice);
    assert!(events.iter().any(is_notice), "the client is told");
    let texts: Vec<_> = events
        .iter()
        .filter_map(|event| match event {
            GameEvent::Told { text, .. } => Some(text.to_string()),
            _ => None,
        })
        .collect();
    let loot = texts.iter().find(|text| text.starts_with("Loot of a rat"));
    let loot = loot.unwrap();
    assert!(loot.contains("basic ") && loot.contains("scroll"), "{loot}");
    assert!(loot.contains("proficiency catalyst"), "{loot}");
    let world = game.world.borrow();
    assert!(world.has_defeated_warden(game.player, RAT));
    assert_eq!(world.hunts(game.player).unwrap().points, 2);
    assert_eq!(world.forge(game.player).unwrap().dust, 50);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_staff_tries_it_with_a_command() {
    let mut game = start();
    let all = game.echoes().len();
    game.command("/echo create, normal, rat");
    assert_eq!(game.echoes().len(), all, "not for players");
    let set_rank = |rank| {
        let mut world = game.world.borrow_mut();
        let player = world.creature_mut(game.player).unwrap();
        player.player_mut().unwrap().rank = rank;
    };
    set_rank(6);
    game.command("/echo create, normal, rat");
    assert_eq!(game.echoes().len(), all + 1);
    let told = game.command("/echo create, normal, rat");
    assert!(told[0].starts_with("There is no room"), "{told:?}");
    let told = game.command("/echo create, strange");
    assert!(told[0].starts_with("The formation is"), "{told:?}");
    let told = game.command("/echo list");
    assert!(told[0].contains(&format!("{} echoes", all + 1)), "{told:?}");
    let told = game.command("/echo next");
    assert!(told.iter().any(|text| text == "Echo of Rat."), "{told:?}");
    assert_eq!(game.echoes().len(), all + 1);
    game.command("/echo killed, rat");
    assert!(game.world.borrow().has_defeated_warden(game.player, RAT));
    game.command("/echo forget, rat");
    assert!(!game.world.borrow().has_defeated_warden(game.player, RAT));
    let told = game.command("/echo");
    assert!(told[0].starts_with("Usage"), "{told:?}");
    game.live(1_000);
}
