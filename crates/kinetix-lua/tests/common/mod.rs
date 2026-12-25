// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! A world with one player and someone who writes down what players are told.
#![allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::field_reassign_with_default,
    dead_code
)]

use std::{cell::RefCell, path::PathBuf, rc::Rc};

use kinetix_core::{Position, Spot};
use kinetix_game::{Creature, CreatureId, CreatureKind, GameEvent, Player, UseOn, UseOrder, World};
use kinetix_lua::{Audience, Engine, Folders, Report, SharedWorld};

#[derive(Default)]
pub struct Listener(pub RefCell<Vec<GameEvent>>);

impl Audience for Listener {
    fn tell(&self, _: &World, events: Vec<GameEvent>) {
        self.0.borrow_mut().extend(events);
    }
}

pub struct Game {
    pub world: SharedWorld,
    pub listener: Rc<Listener>,
    pub engine: Engine,
    pub player: CreatureId,
    pub now: u64,
}

pub fn own_scripts() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../data")
}

/// The folder with everything the server runs on. The maps and the files of the
/// client are not in the repository, so it may be elsewhere.
pub fn content() -> PathBuf {
    std::env::var_os("KINETIX_DATA").map_or_else(own_scripts, PathBuf::from)
}

impl Game {
    pub fn new(world: World, start: Position) -> Self {
        // Script errors show up when a test fails.
        let _ = tracing_subscriber::fmt().with_test_writer().try_init();
        let world = Rc::new(RefCell::new(world));
        let listener = Rc::new(Listener::default());
        let engine = Engine::new(Rc::clone(&world), Rc::clone(&listener) as _).unwrap();
        let mut tester = Player::default();
        tester.character = 7;
        tester.rank = 1;
        tester.level = 20;
        tester.capacity = 1_000_000;
        let mut creature = Creature::new("Tester", start, 100);
        creature.kind = CreatureKind::Player(Box::new(tester));
        let player = world.borrow_mut().add_creature(creature);
        let game = Self {
            world,
            listener,
            engine,
            player,
            now: 1_000,
        };
        game.engine.settle(game.now);
        game
    }

    pub fn load(&self, folders: &Folders) -> Report {
        let report = self.engine.load(folders).unwrap();
        assert_eq!(report.broken, Vec::<String>::new());
        report
    }

    pub fn run(&self, source: &str) {
        self.engine.run("test", source).unwrap();
    }

    /// Uses the topmost item of a type on a tile.
    pub fn use_at(&mut self, position: Position, type_id: u16, on: UseOn) {
        self.now += 2_000;
        let stack = self.index_of(position, type_id);
        self.use_from(Spot::Tile(position), stack, type_id, on);
    }

    pub fn use_from(&mut self, spot: Spot, stack: u8, type_id: u16, on: UseOn) {
        let order = UseOrder {
            spot,
            stack,
            type_id,
            on,
        };
        self.world
            .borrow_mut()
            .use_item(self.player, order, self.now);
        self.engine.settle(self.now);
    }

    pub fn index_of(&self, position: Position, type_id: u16) -> u8 {
        let types = self.types_at(position);
        let index = types.iter().rposition(|&known| known == type_id);
        u8::try_from(index.unwrap_or_else(|| panic!("no {type_id} among {types:?}"))).unwrap()
    }

    pub fn types_at(&self, position: Position) -> Vec<u16> {
        let world = self.world.borrow();
        let stack = world.stack(position).into_iter().flatten();
        stack.map(|item| item.type_id()).collect()
    }

    pub fn place(&self, position: Position) {
        self.world
            .borrow_mut()
            .teleport(self.player, position)
            .unwrap();
        self.engine.settle(self.now);
    }

    pub fn position(&self) -> Position {
        self.world
            .borrow()
            .creature(self.player)
            .unwrap()
            .position()
    }

    pub fn events(&self) -> Vec<GameEvent> {
        self.listener.0.take()
    }

    /// What the player was told since the last time.
    pub fn told(&self) -> Vec<String> {
        let events = self.events();
        events
            .into_iter()
            .filter_map(|event| match event {
                GameEvent::Told { text, .. } => Some(text.to_string()),
                GameEvent::Refused { reason, .. } => Some(reason.to_string()),
                _ => None,
            })
            .collect()
    }

    /// Lets the world live for a while, as the server does.
    pub fn live(&mut self, milliseconds: u64) {
        let end = self.now + milliseconds;
        loop {
            let next = self.world.borrow().next_due_at();
            let timer = self.engine.next_timer_at();
            let when = next.into_iter().chain(timer).min().unwrap_or(end);
            self.now = self.now.max(when.min(end));
            while self.world.borrow_mut().take_due(self.now) {
                self.engine.settle(self.now);
            }
            self.engine.run_timers(self.now);
            if when > end {
                break;
            }
        }
    }

    /// Lets time pass, running what was left for later.
    pub fn wait(&mut self, milliseconds: u64) {
        self.now += milliseconds;
        self.engine.run_timers(self.now);
    }
}
