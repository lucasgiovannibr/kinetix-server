// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The NPCs of Canary in their places. Needs its folder:
//!
//! `KINETIX_CANARY=<folder> cargo test --release -p kinetix-lua --test townsfolk -- --ignored`
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{collections::BTreeMap, env, fs, fs::File, path::PathBuf};

use common::{Game, own_scripts};
use kinetix_core::{GuildRank, GuildRecord, GuildSeat, Position};
use kinetix_data::{items::ItemTypes, map::BaseMap, spawns};
use kinetix_game::{CreatureId, Deal, GameEvent, World};
use kinetix_lua::Folders;

const COIN: u16 = 3031;
const CRYSTAL: u16 = 3043;
const ROPE: u16 = 3003;
const SHOVEL: u16 = 3457;

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let map = canary.join("data-otservbr-global/world/otservbr.otbm");
    let map = BaseMap::load(File::open(map).unwrap(), &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1_000);
    let game = Game::new(world, Position::new(32_369, 32_241, 7));
    let folders = Folders {
        kinetix: own_scripts(),
        canary: Some(canary.clone()),
        festivals: false,
    };
    let report = game.engine.load(&folders).unwrap();
    println!("broken: {:#?}", report.broken);
    println!(
        "{} files, {} ready, {} waiting, {:?}, {} MB",
        report.files,
        report.ready,
        report.waiting.len(),
        report.waiting.first(),
        game.engine.memory() / 1_048_576
    );
    let mut needs = BTreeMap::new();
    let mut without = 0;
    for reason in &report.waiting {
        if let Some((file, names)) = reason.split_once(" needs ")
            && file.contains("/npc/")
        {
            without += 1;
            for name in names.split(", ") {
                *needs.entry(name.to_owned()).or_insert(0) += 1;
            }
        }
    }
    let mut needs: Vec<_> = needs.into_iter().collect();
    needs.sort_by_key(|(_, count)| -count);
    println!("{without} functions of NPCs wait for {needs:?}");
    let places = fs::read_to_string(canary.join("data-otservbr-global/world/otservbr-npc.xml"));
    let places = spawns::read(&places.unwrap()).unwrap();
    let (settled, unknown) = game.world.borrow_mut().settle_npcs(&places);
    println!("{settled} NPCs settled; without a kind: {unknown:?}");
    assert!(settled > 900);
    game.engine.startup(game.now);
    game
}

impl Game {
    fn npc(&self, name: &str) -> CreatureId {
        let world = self.world.borrow();
        let found = world.npcs().find(|(_, npc)| *npc.name == *name);
        found.unwrap_or_else(|| panic!("no {name}")).0
    }

    /// Goes to a free tile beside someone.
    fn visit(&mut self, npc: CreatureId) {
        let there = self.world.borrow().creature(npc).unwrap().position();
        let sides = [
            (0, 1),
            (1, 0),
            (0, -1),
            (-1, 0),
            (1, 1),
            (-1, -1),
            (0, 2),
            (2, 0),
            (0, -2),
        ];
        let went = sides.into_iter().any(|(dx, dy)| {
            let place = there.offset(dx, dy, 0).unwrap();
            let mut world = self.world.borrow_mut();
            world.things_at(place) > 0 && world.teleport(self.player, place).is_ok()
        });
        assert!(went, "nobody gets near {there:?}");
        self.engine.settle(self.now);
        self.live(1_000);
        self.events();
    }

    /// Says something and gives what was answered.
    fn talk(&mut self, text: &str) -> Vec<String> {
        self.world.borrow_mut().address(self.player, text, true);
        self.engine.settle(self.now);
        self.live(4_000);
        let events = self.events();
        let answers = events.into_iter().filter_map(|event| match event {
            GameEvent::Answered { text, .. } => Some(text.to_string()),
            GameEvent::Told { text, .. } => Some(format!("[{text}]")),
            _ => None,
        });
        answers.collect()
    }

    fn deal(&mut self, type_id: u16, count: u16, buys: bool) -> Vec<String> {
        self.now += 1_000;
        let deal = Deal {
            type_id,
            amount: 0,
            count,
            option: false,
            in_bags: false,
        };
        let mut world = self.world.borrow_mut();
        world.set_time(self.now);
        let done = if buys {
            world.buy(self.player, deal)
        } else {
            world.sell(self.player, deal)
        };
        drop(world);
        done.unwrap();
        self.engine.settle(self.now);
        self.told()
    }

    fn carries(&self, type_id: u16) -> u32 {
        self.world
            .borrow()
            .count_carried(self.player, type_id, None)
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn npcs_of_canary_talk_trade_and_keep_money() {
    let mut game = start();
    game.run("local it = world.players()[1]; assert(it:give(2854)); assert(it:give(3043, 3))");
    let me = game.player;

    let shopkeeper = game.npc("Al Dee");
    game.visit(shopkeeper);
    let hello = game.talk("hi");
    println!("{hello:?}");
    assert!(
        hello.iter().any(|text| text.contains("Tester")),
        "{hello:?}"
    );
    assert_eq!(game.world.borrow().topic(shopkeeper, me), Some(0));
    let trade = game.talk("trade");
    println!("{trade:?}");
    assert!(game.world.borrow().shop_of(me).is_some());
    println!("{:?}", game.deal(ROPE, 2, true));
    assert_eq!(game.carries(ROPE), 2);
    let paid = 30_000 - game.world.borrow().purse(me);
    assert_eq!(paid, 100);
    println!("{:?}", game.deal(ROPE, 1, false));
    assert_eq!(game.carries(ROPE), 1);
    assert_eq!(game.world.borrow().purse(me), 29_908);
    println!("{:?}", game.deal(SHOVEL, 1, true));
    // Going away ends it.
    let home = Position::new(32_369, 32_241, 7);
    game.place(home);
    assert!(game.world.borrow().shop_of(me).is_none());
    assert_eq!(game.world.borrow().topic(shopkeeper, me), None);

    let banker = game.npc("Naji");
    game.visit(banker);
    println!("{:?}", game.talk("hi"));
    let before = game.world.borrow().purse(me);
    println!("{:?}", game.talk("deposit all"));
    println!("{:?}", game.talk("yes"));
    assert_eq!(game.world.borrow().bank(me), before);
    assert_eq!(game.carries(COIN) + game.carries(CRYSTAL), 0);
    println!("{:?}", game.talk("withdraw 1234"));
    println!("{:?}", game.talk("yes"));
    assert_eq!(game.world.borrow().purse(me), 1_234);
    assert_eq!(game.world.borrow().bank(me), before - 1_234);
    println!("{:?}", game.talk("balance"));
    gold_for_who_is_away(&mut game);
    gold_of_the_guild(&mut game);
    println!("{:?}", game.talk("bye"));
    assert_eq!(game.world.borrow().topic(banker, me), None);
}

/// The bank asks who has the name before it says anything.
fn gold_for_who_is_away(game: &mut Game) {
    let me = game.player;
    let before = game.world.borrow().bank(me);
    let ask = |game: &mut Game, found: Option<(u32, &str, u8)>| {
        let said = game.talk("transfer 100 to bia the brave");
        assert_eq!(said, Vec::<String>::new());
        let sought = game.world.borrow_mut().take_sought();
        assert_eq!(sought, [(me, "bia the brave".to_owned())]);
        game.engine.named(me, "bia the brave", found, game.now);
        game.live(4_000);
        let events = game.events().into_iter();
        let said = events.filter_map(|event| match event {
            GameEvent::Answered { text, .. } => Some(text.to_string()),
            _ => None,
        });
        said.collect::<Vec<_>>().join(" ")
    };
    assert!(ask(game, None).contains("does not exist"));
    // The answer is good for a while.
    let said = game.talk("transfer 100 to Bia the Brave").join(" ");
    assert!(said.contains("does not exist"), "{said}");
    game.engine
        .named(me, "bia the brave", Some((9, "Bia the Brave", 4)), game.now);
    let said = game.talk("transfer 100 to bia the brave").join(" ");
    assert!(
        said.contains("transfer 100 gold to Bia The Brave"),
        "{said}"
    );
    println!("{:?}", game.talk("yes"));
    assert_eq!(game.world.borrow().bank(me), before - 100);
    let paid = game.world.borrow_mut().take_payments();
    let [paid] = &*paid else {
        panic!("one payment is expected: {paid:?}");
    };
    assert_eq!((paid.character, paid.gold), (9, 100));
}

/// Says something to the banker and gives the whole answer.
fn hear(game: &mut Game, words: &str) -> String {
    game.talk(words).join(" ")
}

fn gold_of_the_guild(game: &mut Game) {
    let me = game.player;
    let guild = |id, name: &str, level| GuildRecord {
        id,
        name: name.into(),
        motto: "".into(),
        bank: 0,
        members: 1,
        ranks: vec![GuildRank {
            id: id * 10,
            name: "Rank".into(),
            level,
        }],
    };
    let sit = |game: &Game, level| {
        let mut world = game.world.borrow_mut();
        world.load_guilds(
            vec![guild(1, "Knights", level), guild(2, "Mages", 3)],
            vec![],
        );
        let seat = GuildSeat {
            guild: 1,
            rank: 10,
            nick: "".into(),
        };
        world.set_guild(me, Some(seat));
    };
    let bank = |game: &Game, id| game.world.borrow().guild(id).unwrap().bank;
    assert!(hear(game, "guild balance").contains("not a member"));
    sit(game, 3);
    let before = game.world.borrow().bank(me);
    assert!(hear(game, "guild deposit 900000000").contains("not have enough"));
    assert!(hear(game, "guild deposit 500").contains("deposit 500 gold"));
    assert!(hear(game, "yes").contains("500 gold"));
    // Step by step.
    assert!(hear(game, "guild deposit").contains("how much gold"));
    assert!(hear(game, "200").contains("deposit 200 gold"));
    assert!(hear(game, "yes").contains("200 gold"));
    assert_eq!(
        (game.world.borrow().bank(me), bank(game, 1)),
        (before - 700, 700)
    );
    assert!(hear(game, "guild balance").contains("700 gold"));
    assert!(hear(game, "guild withdraw 701").contains("not enough"));
    assert!(hear(game, "guild withdraw 100").contains("withdraw 100 gold"));
    assert!(hear(game, "no").contains("As you wish"));
    // It was given up: this answers nothing.
    hear(game, "yes");
    assert_eq!(bank(game, 1), 700);
    hear(game, "guild withdraw 100");
    hear(game, "yes");
    assert_eq!(
        (game.world.borrow().bank(me), bank(game, 1)),
        (before - 600, 600)
    );
    assert!(hear(game, "guild transfer 50 to knights").contains("account the gold is on"));
    assert!(hear(game, "guild transfer 50 to nobody").contains("Which guild"));
    assert!(hear(game, "mages").contains("50 gold from your guild account to guild Mages"));
    hear(game, "yes");
    assert_eq!((bank(game, 1), bank(game, 2)), (550, 50));
    // Members put gold there and do not take it.
    sit(game, 1);
    assert!(hear(game, "guild withdraw 1").contains("Only guild leaders"));
    assert!(hear(game, "guild transfer 1 to mages").contains("Only guild leaders"));
    game.world.borrow_mut().set_guild(me, None);
}

/// Greets every kind of NPC, one of each.
#[test]
#[ignore = "needs the folder of Canary"]
fn every_npc_of_canary_answers() {
    let mut game = start();
    let everyone: BTreeMap<String, CreatureId> = {
        let world = game.world.borrow();
        world
            .npcs()
            .map(|(id, npc)| (npc.name.to_string(), id))
            .collect()
    };
    let mut silent = Vec::new();
    for (name, npc) in &everyone {
        let there = game.world.borrow().creature(*npc).unwrap().position();
        let near = (-3_i8..=3).flat_map(|dy| (-3_i8..=3).map(move |dx| (dx, dy)));
        let near = near.filter_map(|(dx, dy)| there.offset(dx, dy, 0));
        let went = near.into_iter().any(|place| {
            let mut world = game.world.borrow_mut();
            world.things_at(place) > 0 && world.teleport(game.player, place).is_ok()
        });
        if !went {
            silent.push(format!("{name} (out of reach)"));
            continue;
        }
        game.engine.settle(game.now);
        game.events();
        game.world.borrow_mut().address(game.player, "hi", true);
        game.engine.settle(game.now);
        game.live(1_500);
        let answered = game
            .events()
            .iter()
            .any(|event| matches!(event, GameEvent::Answered { .. }));
        if !answered && game.world.borrow().topic(*npc, game.player).is_none() {
            silent.push(name.clone());
        }
        game.world.borrow_mut().part_from_all(game.player);
        game.engine.settle(game.now);
    }
    println!(
        "{} of {} did not answer: {silent:?}",
        silent.len(),
        everyone.len()
    );
    assert!(silent.len() * 5 < everyone.len());
}
