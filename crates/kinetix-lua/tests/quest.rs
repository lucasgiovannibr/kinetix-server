// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! A whole quest of Canary, from its first lever to its last chest, on the
//! real map. Needs its folder, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{
    collections::{HashMap, VecDeque},
    env, fs,
    fs::File,
    path::PathBuf,
};

use common::Game;
use kinetix_core::{Direction, Position, Spot};
use kinetix_data::{items::ItemTypes, map::BaseMap, spawns};
use kinetix_game::{GameEvent, MoveOrder, UseOn, World};
use kinetix_lua::Folders;

const BAG: Spot = Spot::Window {
    window: 0,
    index: 0,
};
/// Straight ways first, as people walk.
const WAYS: [Direction; 8] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
    Direction::NorthEast,
    Direction::SouthEast,
    Direction::SouthWest,
    Direction::NorthWest,
];

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let map = File::open(canary.join("data-otservbr-global/world/otservbr.otbm")).unwrap();
    let mut world = World::new(BaseMap::load(map, &types).unwrap(), types);
    world.number_items_from(1_000);
    let game = Game::new(world, Position::new(32_369, 32_241, 7));
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary.clone()),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    let places = fs::read_to_string(canary.join("data-otservbr-global/world/otservbr-npc.xml"));
    let places = spawns::read(&places.unwrap()).unwrap();
    game.world.borrow_mut().settle_npcs(&places);
    game.engine.startup(game.now);
    game
}

impl Game {
    /// Walks as a player does: tile by tile, over fields and all. Gives where
    /// that led to, which holes and teleports decide.
    fn go(&mut self, x: u16, y: u16) -> Position {
        let from = self.position();
        let to = Position::new(x, y, from.z);
        let steps = self.route(from, to);
        for step in steps {
            let before = self.position();
            self.events();
            // What waits there is not what this is about.
            self.world.borrow_mut().set_health(self.player, 100_000);
            let world = &self.world;
            world
                .borrow_mut()
                .follow_path(self.player, [step], self.now);
            self.engine.settle(self.now);
            self.live(3_000);
            let went = self
                .events()
                .into_iter()
                .any(|event| matches!(event, GameEvent::Moved { id, .. } if id == self.player));
            assert!(went, "{step:?} of {before}, going to {to}");
        }
        self.position()
    }

    /// The shortest way over the free tiles of a floor, however long.
    fn route(&self, from: Position, to: Position) -> Vec<Direction> {
        let world = self.world.borrow();
        let mut came = HashMap::from([(from, None)]);
        let mut open = VecDeque::from([from]);
        while let Some(here) = open.pop_front() {
            if here == to {
                break;
            }
            for way in WAYS {
                let Some(next) = here.step(way) else { continue };
                // Teleports and holes only as the end of the way.
                let leads_away = world
                    .marks_at(next)
                    .any(|it| [1949, 385].contains(&it.type_id));
                let traits = world.traits(next);
                let free = traits.has_ground() && !traits.blocks() && !leads_away;
                if (free || next == to) && !came.contains_key(&next) {
                    came.insert(next, Some((here, way)));
                    open.push_back(next);
                }
            }
        }
        assert!(came.contains_key(&to), "no way from {from} to {to}");
        let mut steps = Vec::new();
        let mut here = to;
        while let Some(Some((before, way))) = came.get(&here) {
            steps.push(*way);
            here = *before;
        }
        steps.reverse();
        steps
    }

    fn pull(&mut self, x: u16, y: u16, z: u8) {
        let place = Position::new(x, y, z);
        let lever = *self.types_at(place).last().unwrap();
        self.use_at(place, lever, UseOn::Itself { window: 1 });
        self.live(500);
    }

    fn give(&self, item: u16, count: u16) {
        self.engine
            .run_old(
                "gift",
                &format!("assert(Game.getPlayers()[1]:addItem({item}, {count}))"),
            )
            .unwrap();
        self.engine.settle(self.now);
    }

    /// Uses the newest thing of the backpack on the top of a tile.
    fn use_on(&mut self, item: u16, place: Position) {
        let types = self.types_at(place);
        let on = UseOn::Thing {
            spot: Spot::Tile(place),
            stack: u8::try_from(types.len() - 1).unwrap(),
            type_id: *types.last().unwrap(),
        };
        self.now += 2_000;
        self.use_from(BAG, 0, item, on);
        self.live(500);
    }

    /// Throws the newest thing of the backpack on a tile.
    fn throw(&mut self, item: u16, to: Position) {
        let order = MoveOrder {
            from: BAG,
            stack: 0,
            type_id: item,
            to: Spot::Tile(to),
            count: 1,
        };
        let world = &self.world;
        world.borrow_mut().move_item(self.player, order, self.now);
        self.engine.settle(self.now);
        self.live(500);
    }

    fn talk(&mut self, text: &str) -> String {
        self.world.borrow_mut().address(self.player, text, true);
        self.engine.settle(self.now);
        self.live(4_000);
        let answers = self.events().into_iter().filter_map(|event| match event {
            GameEvent::Answered { text, .. } => Some(text.to_string()),
            _ => None,
        });
        answers.collect::<Vec<_>>().join(" ")
    }

    fn script(&self, source: &str) {
        self.engine.run_old("test", source).unwrap();
    }

    /// Asserts what the quest keeps about the player.
    fn check(&self, name: &str, value: i32) {
        let source = format!(
            "local quest = Storage.Quest.U7_2.TheQueenOfTheBanshees
            local kept = Game.getPlayers()[1]:getStorageValue(assert(quest.{name}))
            assert(kept == {value}, '{name} is ' .. kept)"
        );
        self.engine.run_old("check", &source).unwrap();
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_queen_of_the_banshees_from_the_first_lever_to_the_last_chest() {
    let mut game = start();
    {
        let mut world = game.world.borrow_mut();
        let tester = world.creature_mut(game.player).unwrap();
        tester.player_mut().unwrap().vocation = 8;
    }
    let experience = kinetix_game::experience_for_level(100);
    let grow = format!("Game.getPlayers()[1]:addExperience({experience})");
    game.engine.run_old("grow", &grow).unwrap();
    game.run("assert(world.players()[1]:give(2854))");
    game.use_from(Spot::Body(3), 0, 2854, UseOn::Itself { window: 0 });

    // Who did nothing yet does not get to the chests.
    game.place(Position::new(32_223, 31_871, 14));
    no_entry(&mut game);
    hidden_seal(&mut game);
    plague_seal(&mut game);
    seal_of_demonrage(&mut game);
    seal_of_sacrifice(&mut game);
    seal_of_the_true_path(&mut game);
    seal_of_logic(&mut game);
    kiss_of_the_queen(&mut game);
    chests(&mut game);
}

fn hidden_seal(game: &mut Game) {
    game.place(Position::new(32_314, 31_911, 12));
    game.pull(32_315, 31_910, 12);
    game.place(Position::new(32_212, 31_889, 12));
    game.pull(32_212, 31_888, 12);
    game.place(Position::new(32_259, 31_893, 10));
    assert_eq!(game.go(32_262, 31_887), Position::new(32_262, 31_887, 11));
    game.go(32_265, 31_862);
    game.pull(32_266, 31_861, 11);
    assert_eq!(game.go(32_266, 31_860), Position::new(32_266, 31_860, 12));
    assert_eq!(game.go(32_266, 31_857), Position::new(32_266, 31_864, 12));
    game.go(32_266, 31_891);
    game.give(3456, 1);
    game.use_on(3456, Position::new(32_266, 31_892, 12));
    let below = Position::new(32_266, 31_892, 13);
    assert_eq!(game.go(32_266, 31_892), below);
    assert_eq!(game.go(32_278, 31_903), Position::new(32_266, 31_849, 15));
    game.check("FirstSeal", 1);
}

fn plague_seal(game: &mut Game) {
    game.place(Position::new(32_177, 31_877, 15));
    // Without the pearls nobody passes.
    assert_eq!(game.go(32_176, 31_869).y, 31_870);
    for (pearl, beside, altar) in [(3026, 32_174, 32_173), (3027, 32_179, 32_180)] {
        game.go(beside, 31_871);
        game.give(pearl, 1);
        game.throw(pearl, Position::new(altar, 31_871, 15));
    }
    let passed = game.go(32_176, 31_869);
    assert_eq!(passed, Position::new(32_176, 31_863, 15));
    assert_eq!(game.go(32_171, 31_853), Position::new(32_272, 31_849, 15));
    game.check("SecondSeal", 1);
}

fn seal_of_demonrage(game: &mut Game) {
    game.place(Position::new(32_223, 31_831, 15));
    game.go(32_215, 31_838);
    game.check("ThirdSealWarlocks", 1);
    // Both came. Fighting them is for other tests.
    let clear = "local came = {}
        for _, it in ipairs(Game.getSpectators(Position(32215, 31838, 15), false, false, 9, 9, 9, 9)) do
            -- One may have called a golem, which serves no one once it is gone.
            if it:isMonster() and not it:getMaster() then came[#came + 1] = it end
        end
        assert(#came == 2, #came)
        for _, it in ipairs(came) do it:remove() end";
    game.engine.run_old("clear", clear).unwrap();
    game.engine.settle(game.now);
    // The script counts from the second pull on, in a world that never had one.
    for y in [31_843, 31_843, 31_845, 31_844, 31_842, 31_846] {
        game.go(32_219, y);
        game.pull(32_220, y, 15);
    }
    assert_eq!(game.go(32_215, 31_849), Position::new(32_271, 31_857, 15));
    game.check("ThirdSeal", 1);
}

fn seal_of_sacrifice(game: &mut Game) {
    game.place(Position::new(32_247, 31_886, 14));
    assert_eq!(game.go(32_250, 31_892).x, 32_249);
    game.go(32_244, 31_892);
    // A vial of blood.
    game.give(2874, 5);
    game.use_on(2874, Position::new(32_243, 31_892, 14));
    assert_eq!(game.go(32_250, 31_892), Position::new(32_261, 31_849, 15));
    game.check("FourthSeal", 1);
}

fn seal_of_the_true_path(game: &mut Game) {
    let entrance = Position::new(32_185, 31_939, 14);
    game.place(entrance);
    assert_eq!(game.go(32_192, 31_938), entrance);
    game.go(32_187, 31_936);
    for (x, y) in [
        (32_187, 31_937),
        (32_188, 31_937),
        (32_188, 31_938),
        (32_189, 31_938),
        (32_189, 31_939),
        (32_190, 31_940),
        (32_191, 31_939),
        (32_191, 31_938),
    ] {
        game.go(x, y);
    }
    game.check("FifthSealTile", 9);
    assert_eq!(game.go(32_192, 31_938), Position::new(32_268, 31_856, 15));
    game.check("FifthSeal", 1);
}

fn seal_of_logic(game: &mut Game) {
    game.place(Position::new(32_311, 31_970, 13));
    for (x, burns) in [(32_309, true), (32_311, true), (32_313, false)] {
        for (y, from) in [(31_975, 31_974), (31_976, 31_977)] {
            let fire = Position::new(x, y, 13);
            let wanted = if burns { 1996 } else { 1998 };
            if !game.types_at(fire).contains(&wanted) {
                game.go(x, from);
                game.pull(x + 1, y, 13);
            }
            assert!(game.types_at(fire).contains(&wanted), "{fire}");
        }
    }
    assert_eq!(game.go(32_311, 31_978), Position::new(32_261, 31_856, 15));
    game.check("SixthSeal", 1);
}

fn kiss_of_the_queen(game: &mut Game) {
    game.place(Position::new(32_259, 31_865, 14));
    for text in [
        "hi",
        "seventh seal",
        "yes",
        "yes",
        "yes",
        "yes",
        "yes",
        "yes",
        "kiss",
        "yes",
    ] {
        let answer = game.talk(text);
        assert!(!answer.is_empty(), "no answer to {text}");
    }
    assert_eq!(game.position(), Position::new(32_202, 31_812, 8));
    game.check("LastSeal", 1);
}

fn chests(game: &mut Game) {
    game.place(Position::new(32_223, 31_868, 14));
    for y in [
        31_869, 31_872, 31_875, 31_878, 31_881, 31_884, 31_887, 31_890,
    ] {
        game.go(32_223, y - 1);
        game.pull(32_223, y, 14);
        assert_eq!(game.position(), Position::new(32_223, y, 14));
        game.go(32_223, y + 1);
    }
    let below = game.go(32_219, 31_894);
    assert_eq!(below, Position::new(32_219, 31_895, 15));
    for (x, y, item, count, name) in [
        (32_212, 31_896, 3081, 1, "StoneSkinAmulet"),
        (32_226, 31_896, 3049, 1, "StealthRing"),
        (32_212, 31_910, 3428, 1, "TowerShield"),
        (32_226, 31_910, 3281, 1, "GiantSword"),
        (32_218, 31_912, 3079, 1, "BootsOfHaste"),
        (32_220, 31_912, 3035, 100, "PlatinumCoin"),
    ] {
        // From the side of the middle of the room.
        let beside = if x < 32_219 { x + 1 } else { x - 1 };
        game.go(beside, if y < 31_900 { y + 1 } else { y - 1 });
        for told in ["You have found", "is empty"] {
            game.events();
            game.pull(x, y, 15);
            let texts = game.told();
            assert!(
                texts.iter().any(|it| it.contains(told)),
                "{name}: {texts:?}"
            );
        }
        let world = game.world.borrow();
        let count_of = |item| world.count_carried(game.player, item, None);
        // The ring goes to the finger, where it is another type.
        let worn = world.item_types().worn_form(item);
        let carried = if worn == item { 0 } else { count_of(worn) } + count_of(item);
        assert_eq!(carried, count, "{name}");
        drop(world);
        game.check(&format!("Reward.{name}"), 1);
    }
    assert_eq!(game.go(32_219, 31_913), Position::new(32_269, 31_853, 15));
    game.check("FinalBattle", 1);
    // The way out, and the doors never open again.
    let outside = Position::new(32_201, 31_845, 7);
    assert_eq!(game.go(32_264, 31_853), outside);
    game.place(Position::new(32_223, 31_871, 14));
    no_entry(game);
}

/// The first door of the seals stays shut.
fn no_entry(game: &mut Game) {
    let before = game.position();
    game.events();
    game.pull(32_223, 31_872, 14);
    assert_eq!(game.position(), before);
    let told = game.told();
    assert!(told.iter().any(|it| it.contains("sealed")), "{told:?}");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn taints_of_the_soul_war_make_its_monsters_hit_harder() {
    let mut game = start();
    // The first place of the furious crater where someone can stand.
    let place = (33_830..33_900).find_map(|x| {
        let place = Position::new(x, 31_870, 5);
        game.world.borrow_mut().teleport(game.player, place).ok()?;
        (game.position() == place).then_some(place)
    });
    assert!(place.is_some(), "nowhere to stand");
    let hurt = |game: &Game| {
        let mut world = game.world.borrow_mut();
        world.set_health(game.player, u32::MAX);
        let before = world.creature(game.player).unwrap().health();
        drop(world);
        game.script(
            "local player = Player('Tester')
             monster = monster or Game.createMonster('Rat', player:getPosition(), true, true)
             monster:setMaxHealth(1000000)
             monster:addHealth(1000000)
             doTargetCombatHealth(monster, player, COMBAT_LIFEDRAIN, -20, -20, 0, ORIGIN_MELEE)",
        );
        game.engine.settle(game.now);
        before - game.world.borrow().creature(game.player).unwrap().health()
    };
    assert_eq!(hurt(&game), 20);
    game.script("for _ = 1, 3 do Player('Tester'):addNextTaint() end");
    assert_eq!(hurt(&game), 23);
    // The second one calls another monster, about once in 200 blows.
    game.script("known = #Game.getSpectators(Player('Tester'):getPosition())");
    for _ in 0..3_000 {
        game.script("doTargetCombatHealth(Player('Tester'), monster, COMBAT_LIFEDRAIN, -1, -1)");
        game.engine.settle(game.now);
    }
    game.live(5_000);
    game.script("assert(#Game.getSpectators(Player('Tester'):getPosition()) > known)");
    game.script("Player('Tester'):resetTaints()");
    assert_eq!(hurt(&game), 20);
}
