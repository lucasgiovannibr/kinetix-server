// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Bosses whose lever opens the window of difficulties, in their own rooms.
//! Needs the folder of Canary, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::{env, fs, fs::File, path::PathBuf};

use common::Game;
use kinetix_core::{Data, Position};
use kinetix_data::{items::ItemTypes, map::BaseMap};
use kinetix_game::{Creature, CreatureId, CreatureKind, GameEvent, Player, UseOn, World};
use kinetix_lua::Folders;

const WINDOW: u8 = 0x2F;
const ANSWER: u8 = 0xC2;
const START: u8 = 0;
const CANCEL: u8 = 1;
const SELECT: u8 = 2;

/// Mimar Haffar: number, lever and the places before it, from the first on.
const HAFFAR: u16 = 2812;
const LEVER: Position = Position::new(34_331, 32_360, 10);
const FIRST: Position = Position::new(34_330, 32_360, 10);
const SECOND: Position = Position::new(34_329, 32_360, 10);
const ROOM: Position = Position::new(34_400, 32_347, 10);

/// What the window tells.
#[derive(Debug, PartialEq, Eq)]
struct Window {
    is_leader: bool,
    group_cap: u16,
    own_cap: u16,
    luck: u32,
    names: Vec<String>,
    level: u16,
    against: Vec<String>,
    favor: Vec<String>,
}

/// The packets of the window and the texts, each with who got it.
type Heard = (Vec<(CreatureId, Vec<u8>)>, Vec<(CreatureId, String)>);

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn number(&mut self, size: usize) -> u32 {
        let (now, rest) = self.0.split_at(size);
        self.0 = rest;
        let bytes = now.iter().rev();
        bytes.fold(0, |sum, &byte| sum << 8 | u32::from(byte))
    }

    fn short(&mut self) -> u16 {
        self.number(2).try_into().unwrap()
    }

    fn text(&mut self) -> String {
        let size = self.short().into();
        let (now, rest) = self.0.split_at(size);
        self.0 = rest;
        String::from_utf8(now.to_vec()).unwrap()
    }

    fn texts(&mut self) -> Vec<String> {
        (0..self.number(1)).map(|_| self.text()).collect()
    }
}

/// Reads a whole window as the client does, to the last byte.
fn window(message: &[u8]) -> Window {
    let mut bytes = Bytes(message);
    assert_eq!(bytes.number(1), u32::from(WINDOW));
    assert_eq!(bytes.number(1), 0, "a whole window");
    assert_eq!(bytes.number(4), u32::from(HAFFAR));
    let is_leader = bytes.number(1) == 0;
    assert_eq!(bytes.short(), HAFFAR);
    assert_eq!(bytes.short(), 0, "the lowest difficulty");
    let read = Window {
        is_leader,
        group_cap: bytes.short(),
        own_cap: bytes.short(),
        luck: bytes.number(4),
        names: (0..5).map(|_| bytes.text()).collect(),
        level: bytes.short(),
        against: bytes.texts(),
        favor: bytes.texts(),
    };
    assert!(bytes.0.is_empty(), "{:?}", bytes.0);
    read
}

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let rooms = canary.join("data-otservbr-global/world/custom/make-believe.otbm");
    let map = BaseMap::load(File::open(rooms).unwrap(), &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1_000);
    let mut game = Game::new(world, FIRST);
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    game.enter(game.player);
    game
}

impl Game {
    fn enter(&mut self, id: CreatureId) {
        self.world.borrow_mut().equip(id, Vec::new());
        assert!(self.engine.login(id, self.now));
        self.wait(3_000);
        self.events();
    }

    fn friend(&mut self) -> CreatureId {
        let mut player = Player::default();
        player.character = 8;
        player.rank = 1;
        player.level = 300;
        let mut creature = Creature::new("Friend", SECOND, 100);
        creature.kind = CreatureKind::Player(Box::new(player));
        let id = self.world.borrow_mut().add_creature(creature);
        self.enter(id);
        id
    }

    fn pull(&mut self) {
        let lever = *self.types_at(LEVER).last().unwrap();
        self.use_at(LEVER, lever, UseOn::Itself { window: 1 });
    }

    fn answer(&mut self, who: CreatureId, action: u8, level: Option<u16>) {
        let mut rest = u32::from(HAFFAR).to_le_bytes().to_vec();
        rest.push(action);
        rest.extend(level.into_iter().flat_map(u16::to_le_bytes));
        self.now += 500;
        self.world.borrow_mut().set_time(self.now);
        assert!(self.engine.receive(who, ANSWER, &rest, self.now));
        self.engine.settle(self.now);
    }

    /// The packets of the window since the last time, and what was told.
    fn heard(&self) -> Heard {
        let (mut sent, mut told) = (Vec::new(), Vec::new());
        for event in self.events() {
            match event {
                GameEvent::Sent { id, message } if message[0] == WINDOW => {
                    sent.push((id, message.to_vec()));
                }
                GameEvent::Told { id, text, .. } => told.push((id, text.to_string())),
                _ => {}
            }
        }
        (sent, told)
    }

    fn boss(&self) -> Option<CreatureId> {
        let world = self.world.borrow();
        let around = world.regions_at(ROOM);
        let mut inside = around.flat_map(|room| world.those_in(room));
        inside.find(|&id| &*world.creature(id).unwrap().name == "Mimar Haffar")
    }

    fn defeat(&mut self, by: &[CreatureId]) {
        let boss = self.boss().unwrap();
        let life = {
            let mut world = self.world.borrow_mut();
            world.set_immune(boss, false);
            // Part of the blow is mitigated.
            2 * world.creature(boss).unwrap().max_health()
        };
        for id in by {
            if self
                .world
                .borrow()
                .creature(boss)
                .is_none_or(|it| it.health() == 0)
            {
                break;
            }
            let source = format!(
                "local boss, player = Creature({}), Creature({})
                doTargetCombatHealth(player, boss, COMBAT_HOLYDAMAGE, -{life}, -{life}, CONST_ME_NONE)",
                self.number(boss),
                self.number(*id),
            );
            self.old(&source);
        }
        self.engine.settle(self.now);
        let world = self.world.borrow();
        let left = world.creature(boss).map_or(0, Creature::health);
        assert_eq!(left, 0, "it was to fall");
        drop(world);
        self.live(100);
    }

    fn number(&self, id: CreatureId) -> u32 {
        self.world.borrow().creature(id).unwrap().number()
    }

    fn kept(&self, name: &str) -> Option<i64> {
        let world = self.world.borrow();
        let player = world.creature(self.player).unwrap().player().unwrap();
        match player.data.get(name) {
            Some(&Data::Whole(number)) => Some(number),
            _ => None,
        }
    }

    fn old(&self, source: &str) {
        self.engine.run_old("test", source).unwrap();
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_lever_opens_the_window_and_the_leader_starts_the_fight() {
    let mut game = start();
    let (leader, friend) = (game.player, game.friend());
    game.old("Game.getPlayers()[1]:kv():scoped('boss-difficulty'):set('cleared.2812', 9)");
    game.pull();
    let (sent, _) = game.heard();
    assert_eq!(sent.len(), 2, "one for each");
    let of = |id| window(&sent.iter().find(|it| it.0 == id).unwrap().1);
    let (own, other) = (of(leader), of(friend));
    assert!(own.is_leader && !other.is_leader);
    // The friend never won, and holds the group back.
    assert_eq!((own.group_cap, own.own_cap), (1, 12));
    assert_eq!((other.group_cap, other.own_cap), (1, 1));
    assert_eq!(own.names, ["Tester", "Friend", "", "", ""]);
    assert_eq!((own.level, own.luck), (1, 0));
    assert_eq!(own.favor, ["Title 'Lamp Breaker' unlocked."]);
    assert!(own.against.is_empty());
    assert!(game.boss().is_none(), "nothing starts before the answer");

    // More than what the group may choose becomes the most it may.
    game.answer(leader, SELECT, Some(25));
    let (sent, _) = game.heard();
    assert_eq!(sent.len(), 2);
    assert_eq!(sent[0].1[..4], [WINDOW, 2, 1, 0]);
    // Only the leader decides, and a cut message does nothing.
    game.answer(friend, SELECT, Some(0));
    game.answer(friend, START, Some(0));
    assert!(game.engine.receive(leader, ANSWER, &[1, 2], game.now));
    assert!(game.heard().0.is_empty());
    // Anyone may give up, for all.
    game.answer(friend, CANCEL, None);
    let (sent, _) = game.heard();
    assert_eq!(sent.len(), 2);
    assert!(sent.iter().all(|it| it.1 == [WINDOW, 1]));
    game.answer(leader, START, Some(1));
    assert!(game.boss().is_none(), "the window was closed");

    // Whoever steps away closes it too.
    game.pull();
    game.heard();
    let away = Position::new(34_329, 32_361, 10);
    game.world.borrow_mut().teleport(friend, away).unwrap();
    game.live(1_500);
    assert!(game.heard().0.iter().all(|it| it.1 == [WINDOW, 1]));

    // Alone the leader may go up to what it unlocked.
    game.pull();
    assert_eq!(window(&game.heard().0[0].1).group_cap, 12);
    game.answer(leader, SELECT, Some(11));
    game.answer(leader, START, Some(11));
    let (sent, told) = game.heard();
    assert_eq!(sent.last().unwrap().1, [WINDOW, 1]);
    let started = "The fight against Mimar Haffar starts on difficulty 11.";
    assert!(told.iter().any(|it| it.1 == started), "{told:?}");
    assert_eq!(game.position(), ROOM);
    assert!(game.boss().is_some());
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_difficulty_changes_the_fight_and_what_it_leaves() {
    let mut game = start();
    let leader = game.player;
    let usual = {
        let world = game.world.borrow();
        world.monster_kind("mimar haffar").unwrap().max_health
    };
    game.old("Game.getPlayers()[1]:kv():scoped('boss-difficulty'):set('cleared.2812', 18)");
    game.pull();
    game.answer(leader, START, Some(21));
    let boss = game.boss().unwrap();
    let health = |game: &Game, id| game.world.borrow().creature(id).unwrap().health();
    assert_eq!(
        health(&game, boss),
        usual * 2,
        "a twentieth more each level"
    );
    // What monsters do hurts three times as much; what players do does not.
    let hit = "local me = Game.getPlayers()[1]
        local boss = Creature(%)
        me:addHealth(me:getMaxHealth())
        local combat = Combat()
        combat:setParameter(COMBAT_PARAM_TYPE, COMBAT_FIREDAMAGE)
        combat:setFormula(COMBAT_FORMULA_DAMAGE, -20, 0, -20, 0)
        combat:execute(boss, Variant(me:getId()))";
    let before = health(&game, leader);
    let number = game.number(boss).to_string();
    game.old(&hit.replace('%', &number));
    game.engine.settle(game.now);
    assert_eq!(before - health(&game, leader), 60);

    game.events();
    game.defeat(&[leader]);
    let (_, told) = game.heard();
    let has = |text: &str| told.iter().any(|it| it.1.contains(text));
    assert!(has("available in your reward chest"), "{told:?}");
    assert!(has("You unlocked difficulty 24 against Mimar Haffar."));
    assert!(has("has been defeated"), "{told:?}");
    assert_eq!(game.world.borrow().rewards(leader), 1);
    assert_eq!(game.kept("boss-difficulty.cleared.2812"), Some(21));
    let titles: Vec<_> = game.world.borrow_mut().titles_of(leader);
    let titles: Vec<_> = titles.iter().map(|(title, _)| title.name).collect();
    for title in ["Lamp Breaker", "Djinn Dominator"] {
        assert!(titles.contains(&title), "{titles:?}");
    }

    // It has to rest before the next one, and the lever tells so.
    game.place(FIRST);
    game.live(61_000);
    game.pull();
    assert_eq!(game.heard().0.len(), 1, "the window still opens");
    game.answer(leader, START, Some(1));
    let (sent, told) = game.heard();
    assert_eq!(sent.last().unwrap().1, [WINDOW, 1]);
    let waits = told.iter().any(|it| it.1.starts_with("You have to wait"));
    assert!(waits, "{told:?}");
    assert!(game.boss().is_none());
}

#[test]
#[ignore = "needs the folder of Canary"]
fn learning_leaves_nothing_and_counts_for_nothing() {
    let mut game = start();
    let leader = game.player;
    game.pull();
    game.answer(leader, START, Some(0));
    game.events();
    game.defeat(&[leader]);
    let world = game.world.borrow();
    assert_eq!(world.rewards(leader), 0);
    assert_eq!(world.hunts(leader).map_or(0, |it| it.kills(HAFFAR)), 0);
    drop(world);
    assert_eq!(game.kept("boss-difficulty.cleared.2812"), None);
}
