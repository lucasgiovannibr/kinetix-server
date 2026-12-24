// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The windows of Canary that only scripts answer: daily reward, calendar,
//! task board and store. Needs its folder, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::{env, fs, path::PathBuf};

use common::Game;
use kinetix_core::{Data, Position};
use kinetix_data::{
    items::ItemTypes,
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{Favor, GameEvent, Player, World};
use kinetix_lua::Folders;

const WALL: u8 = 0xD8;
const HISTORY: u8 = 0xD9;
const CLAIM: u8 = 0xDA;
const CALENDAR: u8 = 0x5E;
const BOARD: u8 = 0x5F;
const STORE: u8 = 0xFA;
const BUY: u8 = 0xFC;
const PURCHASES: u8 = 0xFD;

/// Who asks, for the pieces of script of these tests.
const ME: &str = "local me = Game.getPlayers()[1] ";

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let tiles: Vec<_> = (0..400)
        .map(|n| RawTile {
            position: Position::new(100 + n % 20, 100 + n / 20, 7),
            items: vec![RawItem {
                type_id: 4526,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    let mut game = Game::new(world, Position::new(105, 105, 7));
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
    };
    game.engine.load(&folders).unwrap();
    // The calendar runs once a year: here today is its second day.
    game.old(
        "local config, day = AnniversaryCalendar.config, os.date('*t', os.time() - 36 * 3600)
        config.startYear, config.startMonth, config.startDay = day.year, day.month, day.day
        local last = os.date('*t', os.time() + 60 * 86400)
        config.xpEnd = { year = last.year, month = last.month, day = last.day }",
    );
    game.engine.startup(game.now);
    game.world.borrow_mut().equip(game.player, Vec::new());
    game.run("assert(world.players()[1]:give(2854))");
    game.change(|player| {
        player.vocation = 4;
        player.level = 200;
        player.experience = kinetix_game::experience_for_level(200);
        player.premium_until = u32::MAX;
        player.stamina_minutes = 2_520;
    });
    assert!(game.engine.login(game.player, game.now));
    game.wait(3_000);
    game.events();
    game
}

impl Game {
    fn change(&self, change: impl FnOnce(&mut Player)) {
        let mut world = self.world.borrow_mut();
        let player = world.creature_mut(self.player).unwrap();
        change(player.player_mut().unwrap());
    }

    /// Runs a piece written as the scripts of Canary are.
    fn old(&self, source: &str) {
        self.engine.run_old("test", source).unwrap();
    }

    fn player<T>(&self, look: impl FnOnce(&Player) -> T) -> T {
        let world = self.world.borrow();
        look(world.creature(self.player).unwrap().player().unwrap())
    }

    fn kept(&self, name: &str) -> Option<Data> {
        self.player(|player| player.data.get(name).cloned())
    }

    fn number(&self, name: &str) -> i64 {
        match self.kept(name) {
            Some(Data::Whole(number)) => number,
            other => panic!("{name} is {other:?}"),
        }
    }

    /// Sends a packet and returns the ones that come back.
    fn ask(&mut self, opcode: u8, rest: &[u8]) -> Vec<Vec<u8>> {
        self.now += 6_000;
        self.world.borrow_mut().set_time(self.now);
        assert!(self.engine.receive(self.player, opcode, rest, self.now));
        self.engine.settle(self.now);
        self.wait(700);
        let events = self.events().into_iter();
        let sent = events.filter_map(|event| match event {
            GameEvent::Sent { message, .. } => Some(message.to_vec()),
            _ => None,
        });
        sent.collect()
    }

    fn at_shrine(&self) {
        self.old(&format!(
            "{ME} DailyReward.loadDailyReward(me:getId(), 0, me:getPosition())"
        ));
        self.events();
    }
}

fn answer(sent: &[Vec<u8>], opcode: u8) -> &[u8] {
    let found = sent.iter().find(|message| message[0] == opcode);
    found.unwrap_or_else(|| panic!("no {opcode:#04X} in {sent:02X?}"))
}

fn has_text(message: &[u8], text: &str) -> bool {
    message.windows(text.len()).any(|it| it == text.as_bytes())
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_daily_reward_is_given_once_a_day() {
    let mut game = start();
    let wall = game.ask(WALL, &[]);
    answer(&wall, 0xE4);
    // Not taken yet, on the first day.
    assert_eq!(answer(&wall, 0xE2)[1..8], [0, 0, 0, 0, 0, 0, 0]);
    assert!(has_text(
        answer(&game.ask(HISTORY, &[]), 0xED),
        "don't have any entries"
    ));
    // Far from a shrine it costs a token.
    let refused = game.ask(CLAIM, &[0]);
    assert!(has_text(answer(&refused, 0xED), "enough collection tokens"));
    game.at_shrine();
    answer(&game.ask(CLAIM, &[0]), 0xE2);
    assert_eq!(game.number("daily-reward.cosmetic-tokens"), 4);
    assert_eq!(game.number("daily-reward.streak"), 1);
    // Not twice.
    let refused = game.ask(CLAIM, &[0]);
    assert!(has_text(answer(&refused, 0xED), "already collected"));
    assert_eq!(game.number("daily-reward.cosmetic-tokens"), 4);
    assert!(has_text(
        answer(&game.ask(HISTORY, &[]), 0xE5),
        "Claimed reward no.1"
    ));
    // The next save opens another day; the fourth one gives experience.
    let another_day = "kv.set('daily-reward.last-save', 5) UpdateDailyRewardServerSave()";
    for day in 2..=4 {
        // The save is told by its time, which is the same here all along.
        game.old(&format!(
            "{ME} me:setStorageValue(DailyReward.storages.avoidDouble, 0)"
        ));
        game.old(another_day);
        game.old(&format!("{ME} DailyReward.init(me:getId())"));
        game.at_shrine();
        game.ask(CLAIM, &[0]);
        assert_eq!(game.number("daily-reward.streak"), day);
    }
    assert_eq!(game.player(|it| it.boosts().daily), (25, 1_800));
    assert_eq!(game.player(|it| it.boosts().percent()), 25);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_day_without_the_reward_ends_the_streak() {
    let mut game = start();
    game.at_shrine();
    game.ask(CLAIM, &[0]);
    assert_eq!(game.number("daily-reward.streak"), 1);
    let again = format!("{ME} DailyReward.init(me:getId())");
    // Three days were missed, with one joker or none to pay for them. The
    // last save is another one each day.
    game.old(
        "for day = 1, 4 do
            kv.set('daily-reward.last-save', day) UpdateDailyRewardServerSave()
        end",
    );
    game.old(&again);
    assert_eq!(game.number("daily-reward.streak"), 0);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_calendar_gives_its_rewards() {
    let mut game = start();
    // Today it is the experience of weapons, for some hours of fighting.
    let sent = game.ask(CALENDAR, &[1]);
    assert_eq!(answer(&sent, 0x5A)[0], 0x5A);
    let favor = |game: &Game| {
        let world = game.world.borrow();
        world.favor(game.player, Favor::Mastery)
    };
    assert!((favor(&game) - 100.0).abs() < 0.01);
    assert_eq!(game.player(|it| it.boosts().calendar), 1);
    // Neither the same day again nor one to come.
    game.ask(CALENDAR, &[1]);
    game.ask(CALENDAR, &[9]);
    game.ask(CALENDAR, &[200]);
    assert_eq!(game.player(|it| it.boosts().calendar), 1);
    // Yesterday can still be claimed: tokens.
    game.ask(CALENDAR, &[0]);
    assert_eq!(game.player(|it| it.boosts().calendar), 2);
    assert_eq!(game.number("daily-reward.cosmetic-tokens"), 5);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn tasks_mark_their_monsters_and_count_them() {
    let mut game = start();
    let sent = game.ask(BOARD, &[0]);
    assert_eq!(answer(&sent, 0x5B)[1], 0);
    assert_eq!(answer(&game.ask(BOARD, &[1]), 0x5B)[1], 1);
    assert_eq!(answer(&game.ask(BOARD, &[10]), 0x5B)[1], 2);
    // An elite task, and one of its monsters beside the player.
    answer(&game.ask(BOARD, &[2, 0, 1]), 0x5B);
    answer(&game.ask(BOARD, &[5, 0]), 0x5B);
    game.wait(10);
    let race = game.number("task-board.bounty.task-0.race-id");
    game.old(&format!(
        "{ME} local at = me:getPosition()
        local kind = MonsterType({race})
        assert(Game.createMonster(kind:getName(), Position(at.x + 2, at.y, at.z), true, true))"
    ));
    game.engine.settle(game.now);
    let monster = {
        let world = game.world.borrow();
        let near = world.creatures_around(Position::new(105, 105, 7), 9, 7..=7);
        near.into_iter()
            .find(|&id| world.creature(id).is_some_and(|it| it.monster().is_some()))
            .unwrap()
    };
    let number = game.world.borrow().creature(monster).unwrap().number();
    let icons = |game: &Game| {
        let world = game.world.borrow();
        let seen = world.icons_seen(game.player, monster);
        let own = world.creature(monster).unwrap().icons().count();
        (seen.iter().map(|it| it.icon).collect::<Vec<_>>(), own)
    };
    assert_eq!(icons(&game), (vec![9], 0));
    // A blow no monster stands.
    game.old(&format!(
        "{ME} for _, kind in ipairs({{ COMBAT_PHYSICALDAMAGE, COMBAT_FIREDAMAGE, COMBAT_ICEDAMAGE }}) do
            doTargetCombatHealth(me, Creature({number}), kind, -9000000, -9000000)
        end"
    ));
    game.engine.settle(game.now);
    game.wait(100);
    let left = game
        .world
        .borrow()
        .creature(monster)
        .map_or(0, |it| it.health());
    assert_eq!(left, 0);
    assert_eq!(game.number("task-board.bounty.task-0.current"), 1);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_store_sells_for_tokens_and_never_for_coins() {
    let mut game = start();
    let sent = game.ask(STORE, &[]);
    assert!(has_text(answer(&sent, 0xFB), "Mounts"));
    answer(&sent, 0xFC);
    assert!(has_text(
        answer(&game.ask(PURCHASES, &[20]), 0xE0),
        "don't have any entries"
    ));
    game.old(&format!(
        "{ME} for name, key in pairs({{ ['Mounts'] = 'mount', ['Premium Time'] = 'premium', ['Beds'] = 'bed' }}) do
            local offer = GameStore.getCategoryByName(name).offers[1]
            me:kv():set('test.' .. key, offer.id)
            me:kv():set('test.price.' .. key, GameStore.getOfferPrice(offer))
        end"
    ));
    let buy = |game: &mut Game, key: &str, tokens: u8| {
        let id = u32::try_from(game.number(&format!("test.{key}"))).unwrap();
        // The pause between purchases follows the clock of the wall.
        game.old(&format!(
            "{ME} me:kv():remove(GameStore.Kv.purchaseCooldown)"
        ));
        let mut rest = id.to_le_bytes().to_vec();
        rest.extend([tokens, 0]);
        game.ask(BUY, &rest)
    };
    let premium = game.player(|it| it.premium_until);
    let refused = buy(&mut game, "premium", 0);
    assert!(has_text(answer(&refused, 0xE0), "enough coins"));
    assert_eq!(game.player(|it| it.premium_until), premium);
    let refused = buy(&mut game, "mount", 1);
    assert!(has_text(answer(&refused, 0xE0), "enough Cosmetic Tokens"));
    // There are no mounts in this world: what cannot be given is not paid.
    game.old(&format!("{ME} me:setCosmeticTokens(100000)"));
    let refused = buy(&mut game, "mount", 1);
    assert!(has_text(answer(&refused, 0xE0), "cannot be given"));
    assert_eq!(game.number("daily-reward.cosmetic-tokens"), 100_000);
    let price = game.number("test.price.bed");
    game.old(&format!("{ME} me:setCosmeticTokens({})", price + 3));
    let bought = buy(&mut game, "bed", 1);
    assert!(has_text(answer(&bought, 0xFE), "You have purchased"));
    assert_eq!(game.number("daily-reward.cosmetic-tokens"), 3);
    let sent = game.ask(PURCHASES, &[20]);
    assert_eq!(answer(&sent, 0xFD)[0], 0xFD);
    game.old(&format!("{ME} assert(#me:getStoreInbox():getItems() > 0)"));
}
