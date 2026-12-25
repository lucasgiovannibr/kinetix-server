// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The store of Canary, paid with the coins of an account that this test
//! keeps. Needs its folder, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::{collections::BTreeMap, env, fs, path::PathBuf};

use common::Game;
use kinetix_core::{CoinDetails, Coins, Data, Position, Price, Sibling, StoreEntry};
use kinetix_data::{
    items::ItemTypes,
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{GameEvent, Order, Player, Reply, UseOn, Wanted, World};
use kinetix_lua::Folders;

const OPEN: u8 = 0xFA;
const BUY: u8 = 0xFC;
const HISTORY: u8 = 0xFD;
const GIVE: u8 = 0xEF;
const EXAMINE: u8 = 0xC9;
const EXAMINED: u8 = 0xCB;
const HIRELING_NAME: u8 = 0xEC;
const REFUSED: u8 = 0xE0;
const BOUGHT: u8 = 0xFE;
const QUESTION: u8 = 0xE1;
const ME: &str = "local me = Game.getPlayers()[1] ";

/// A game and the account of its player.
struct Shop {
    game: Game,
    coins: Coins,
    /// What was charged and kept.
    bought: Vec<(String, u32)>,
    /// What was charged and given back.
    returned: Vec<String>,
    premium: Option<u16>,
    name: Option<String>,
    /// The main character of the account.
    main: Option<String>,
    /// What is told of a line of the history.
    details: Option<CoinDetails>,
}

fn start() -> Shop {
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
            // A protection zone.
            flags: 1,
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    for file in ["outfits", "mounts"] {
        let text = fs::read_to_string(canary.join(format!("data/XML/{file}.xml"))).unwrap();
        world.wardrobe.read(&text).unwrap();
    }
    let game = Game::new(world, Position::new(105, 105, 7));
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    game.world.borrow_mut().equip(game.player, Vec::new());
    game.run("assert(world.players()[1]:give(2854))");
    let mut shop = Shop {
        game,
        coins: Coins::default(),
        bought: Vec::new(),
        returned: Vec::new(),
        premium: None,
        name: None,
        main: None,
        details: None,
    };
    shop.change(|player| {
        player.vocation = 4;
        player.level = 200;
        player.experience = kinetix_game::experience_for_level(200);
        player.stamina_minutes = 2_520;
        player.town = 1;
    });
    assert!(shop.game.engine.login(shop.game.player, shop.game.now));
    shop.settle();
    shop.game.wait(3_000);
    shop.game.events();
    shop
}

impl Shop {
    fn change(&self, change: impl FnOnce(&mut Player)) {
        let mut world = self.game.world.borrow_mut();
        let player = world.creature_mut(self.game.player).unwrap();
        change(player.player_mut().unwrap());
    }

    fn old(&self, source: &str) {
        self.game.engine.run_old("test", source).unwrap();
    }

    fn kept(&self, name: &str) -> i64 {
        let world = self.game.world.borrow();
        let player = world.creature(self.game.player).unwrap().player().unwrap();
        match player.data.get(name) {
            Some(Data::Whole(number)) => *number,
            other => panic!("{name} is {other:?}"),
        }
    }

    /// Does what the server and the database do with what was asked.
    fn settle(&mut self) {
        loop {
            let orders = self.game.world.borrow_mut().take_orders();
            if orders.is_empty() {
                break;
            }
            for (id, order) in orders {
                let reply = self.answer(order);
                self.game.world.borrow_mut().set_coins(id, self.coins);
                let paid = matches!(reply, Reply::Paid).then_some(9);
                match reply {
                    Reply::Coins => self.game.world.borrow_mut().answer_look(id),
                    Reply::Page { .. } | Reply::Details { .. } | Reply::Siblings(_) => {
                        self.game.world.borrow_mut().answer_reading(id)
                    }
                    _ => self.game.world.borrow_mut().answer_payment(id, paid),
                }
                let before = self.coins;
                self.game.engine.store(id, &reply, self.game.now);
                self.game.engine.settle(self.game.now);
                assert_eq!(before, self.coins);
                if self.game.world.borrow_mut().take_unkept(id).is_some() {
                    let (product, price) = self.bought.pop().unwrap();
                    self.coins.transferable += price;
                    self.returned.push(product);
                }
            }
        }
    }

    fn answer(&mut self, order: Order) -> Reply {
        match order {
            Order::Look => Reply::Coins,
            Order::Buy {
                description,
                price,
                goods,
                ..
            } => {
                let Some((regular, transferable)) = self.coins.pay(price) else {
                    return Reply::TooFew;
                };
                match goods {
                    Wanted::InGame => {}
                    Wanted::Premium { days } => self.premium = Some(days),
                    Wanted::Name(name) if name == "Known Name" => return Reply::NameTaken,
                    Wanted::Name(name) => self.name = Some(name),
                    Wanted::Main(name) => self.main = Some(name),
                }
                self.coins.regular -= regular;
                self.coins.transferable -= transferable;
                self.bought.push((description, price.coins));
                Reply::Paid
            }
            Order::Give { to, coins } => {
                let price = Price {
                    coins,
                    only_transferable: true,
                };
                if to != "Friend" {
                    return Reply::Nobody;
                } else if self.coins.pay(price).is_none() {
                    return Reply::TooFew;
                }
                self.coins.transferable -= coins;
                Reply::Given
            }
            Order::Read { page, lines } => {
                assert_eq!((page, lines), (0, 20));
                let entries = self.bought.iter().map(|(description, price)| StoreEntry {
                    description: description.clone(),
                    amount: -i32::try_from(*price).unwrap(),
                    ..StoreEntry::default()
                });
                Reply::Page {
                    entries: entries.collect(),
                    total: 1,
                }
            }
            Order::Note(entry) => {
                assert_eq!(entry.currency, 3);
                Reply::Failed
            }
            Order::Siblings => Reply::Siblings(Some(vec![
                Sibling {
                    name: "Sister".into(),
                    vocation: 2,
                    experience: 4_200,
                },
                Sibling {
                    name: "Tester".into(),
                    vocation: 4,
                    experience: 0,
                },
            ])),
            Order::Sell { .. } => panic!("the store has no market"),
            Order::Examine { line } => Reply::Details {
                line,
                details: self.details.take(),
            },
        }
    }

    /// Sends a packet and returns the ones that come back.
    fn ask(&mut self, opcode: u8, rest: &[u8]) -> Vec<Vec<u8>> {
        let game = &mut self.game;
        game.now += 6_000;
        game.world.borrow_mut().set_time(game.now);
        assert!(game.engine.receive(game.player, opcode, rest, game.now));
        game.engine.settle(game.now);
        self.settle();
        self.game.wait(700);
        self.settle();
        let events = self.game.events().into_iter();
        let sent = events.filter_map(|event| match event {
            GameEvent::Sent { message, .. } => Some(message.to_vec()),
            _ => None,
        });
        sent.collect()
    }

    /// The number and the price of an offer, by its name.
    fn offer(&self, name: &str) -> (u32, u32) {
        self.old(&format!(
            "{ME} for _, category in ipairs(GameStore.Categories) do
                for _, offer in ipairs(category.offers or {{}}) do
                    if offer.name == {name:?} then
                        me:kv():set('test.id', offer.id)
                        me:kv():set('test.price', GameStore.getOfferPrice(offer))
                        return
                    end
                end
            end
            error('there is no ' .. {name:?})"
        ));
        let number = |name| u32::try_from(self.kept(name)).unwrap();
        (number("test.id"), number("test.price"))
    }

    fn buy(&mut self, name: &str) -> Vec<Vec<u8>> {
        self.buy_with(name, 0, &[0])
    }

    fn buy_with(&mut self, name: &str, tokens: u8, answer: &[u8]) -> Vec<Vec<u8>> {
        let mut rest = self.offer(name).0.to_le_bytes().to_vec();
        rest.push(tokens);
        rest.extend(answer);
        self.ask(BUY, &rest)
    }
}

fn text(kind: u8, text: &str) -> Vec<u8> {
    let length = u16::try_from(text.len()).unwrap().to_le_bytes();
    [&[kind], &length[..], text.as_bytes()].concat()
}

fn answer(sent: &[Vec<u8>], opcode: u8) -> &[u8] {
    let found = sent.iter().find(|message| message[0] == opcode);
    found.unwrap_or_else(|| {
        let texts: Vec<_> = sent.iter().map(|it| String::from_utf8_lossy(it)).collect();
        panic!("no {opcode:#04X} in {texts:?}")
    })
}

fn has_text(message: &[u8], text: &str) -> bool {
    message.windows(text.len()).any(|it| it == text.as_bytes())
}

fn rich() -> Coins {
    Coins {
        regular: 0,
        transferable: 1_000_000,
        reserved: 0,
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn every_kind_of_product_can_be_bought() {
    let mut shop = start();
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    // One of each kind.
    shop.old(
        "local seen, list = {}, {}
        for _, category in ipairs(GameStore.Categories) do
            for _, offer in ipairs(category.offers or {}) do
                if not seen[offer.type] then
                    seen[offer.type] = true
                    list[#list + 1] = offer.type * 100000000 + offer.id
                end
            end
        end
        kv.set('test.offers', list)",
    );
    let list = shop.game.world.borrow().data.get("test.offers").cloned();
    let Some(Data::List(list)) = list else {
        panic!("{list:?}")
    };
    let mut results = BTreeMap::new();
    for offer in list {
        let Data::Whole(offer) = offer else { panic!() };
        let (kind, id) = (offer / 100_000_000, offer % 100_000_000);
        let mut rest = u32::try_from(id).unwrap().to_le_bytes().to_vec();
        rest.extend([0, 0]);
        let before = shop.bought.len();
        let sent = shop.ask(BUY, &rest);
        let result = if shop.bought.len() > before {
            answer(&sent, BOUGHT);
            "bought".to_owned()
        } else if sent.iter().any(|it| it[0] == QUESTION) {
            "asked".to_owned()
        } else {
            String::from_utf8_lossy(&answer(&sent, REFUSED)[4..]).into_owned()
        };
        results.insert(kind, result);
    }
    // This world has no towns to go to: the coins came back.
    assert_eq!(shop.returned, ["Temple Teleport"], "{results:#?}");
    for (kind, result) in &results {
        let expected = match kind {
            // A ticket that is only shown.
            0 => "This offer is unavailable [2]",
            // The name of the character and that of a hireling.
            7 | 20 => "asked",
            13 => "Something went wrong. Your purchase has been cancelled.",
            // Nobody has died, and there are no hirelings yet.
            28 => "There is no recent death that can be redeemed.",
            21..=24 => "You need to have a hireling.",
            29 | 30 => "asked",
            _ => "bought",
        };
        assert_eq!(result, expected, "{kind} of {results:#?}");
    }
    assert!(results.len() > 20, "{results:#?}");
    assert_eq!(shop.premium, Some(30));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn an_account_buys_another_main_character() {
    const CHOSEN: u8 = 4;
    let mut shop = start();
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    let (id, price) = shop.offer("Main Character Change");

    // Nobody was shown yet, so nobody can be chosen.
    let sent = shop.buy_with("Main Character Change", 0, &text(CHOSEN, "Sister"));
    assert!(has_text(answer(&sent, REFUSED), "cannot choose"));

    let sent = shop.buy("Main Character Change");
    let mut window = vec![QUESTION];
    window.extend(id.to_le_bytes());
    window.extend([0, CHOSEN, 2]);
    assert!(answer(&sent, QUESTION).starts_with(&window));
    assert!(has_text(answer(&sent, QUESTION), "Sister"));
    assert!(has_text(answer(&sent, QUESTION), "Druid\x08\0"));
    assert_eq!(shop.bought, [], "looking is free");

    let sent = shop.buy_with("Main Character Change", 0, &text(CHOSEN, "Stranger"));
    assert!(has_text(answer(&sent, REFUSED), "cannot choose"));
    let sent = shop.buy_with("Main Character Change", 0, &text(CHOSEN, "Sister"));
    assert!(has_text(
        answer(&sent, BOUGHT),
        "Sister is now your main character."
    ));
    assert_eq!(shop.main.as_deref(), Some("Sister"));
    assert_eq!(
        shop.bought,
        [("Main Character Change (Sister)".to_owned(), price)]
    );
    assert!(shop.returned.is_empty());

    // Once for each time the window is opened.
    let sent = shop.buy_with("Main Character Change", 0, &text(CHOSEN, "Sister"));
    assert!(has_text(answer(&sent, REFUSED), "cannot choose"));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn no_character_leaves_for_a_world_that_is_not_there() {
    const WORLD: u8 = 2;
    let mut shop = start();
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    let name = "Character World Transfer";
    let asked = |shop: &mut Shop| {
        let sent = shop.buy(name);
        // Neither express nor any world, then the five hindrances.
        answer(&sent, QUESTION)[5..].to_vec()
    };
    assert_eq!(asked(&mut shop), [0, WORLD, 0, 0, 0, 0, 0, 0, 0]);
    shop.change(|player| {
        player.skull = kinetix_game::Skull::Red;
    });
    assert_eq!(asked(&mut shop), [0, WORLD, 0, 0, 1, 0, 0, 0, 0]);
    let sent = shop.buy_with(name, 0, &text(WORLD, "Antica"));
    assert!(has_text(answer(&sent, REFUSED), "not available"));
    assert_eq!((shop.bought.len(), shop.coins), (0, rich()));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn coins_leave_only_for_what_was_given() {
    let mut shop = start();
    let price = shop.offer("Gold Pouch").1;
    let sent = shop.buy("Gold Pouch");
    assert!(has_text(answer(&sent, REFUSED), "enough coins"));
    assert_eq!(shop.returned.len(), 0);

    shop.coins = rich();
    // The website knows more than the game: it is the one that decides.
    let sent = shop.ask(OPEN, &[]);
    assert!(sent.iter().filter(|it| it[0] == 0xF2).count() >= 2);
    shop.coins.transferable = price - 1;
    let sent = shop.buy("Gold Pouch");
    assert!(has_text(answer(&sent, REFUSED), "enough coins"));

    // Two clicks at once: the window of the second is answered too.
    let offer = shop.offer("Gold Pouch").0.to_le_bytes();
    let rest = [&offer[..], &[0, 0]].concat();
    shop.ask(OPEN, &[]);
    let _ = shop
        .game
        .engine
        .receive(shop.game.player, BUY, &rest, shop.game.now);
    let _ = shop
        .game
        .engine
        .receive(shop.game.player, BUY, &rest, shop.game.now);
    shop.settle();
    let sent = shop.game.events();
    let refused = |event: &GameEvent| match event {
        GameEvent::Sent { message, .. } => message[0] == REFUSED,
        _ => false,
    };
    assert!(sent.iter().any(refused));

    // Bought once: the second is refused before paying.
    shop.coins.transferable = price * 3;
    shop.ask(OPEN, &[]);
    let sent = shop.buy("Gold Pouch");
    assert!(has_text(
        answer(&sent, BOUGHT),
        "You have purchased Gold Pouch"
    ));
    assert_eq!(shop.coins.transferable, price * 2);
    shop.buy("Gold Pouch");
    assert_eq!(shop.coins.transferable, price * 2);
    assert_eq!(shop.bought.len(), 1);
    shop.old("assert(GameStore.getPopularityScore('Gold Pouch') == 1)");

    // What there is no room for is paid and given back.
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    shop.change(|player| player.capacity = 0);
    let sent = shop.buy("Strong Health Potion");
    answer(&sent, REFUSED);
    assert_eq!(shop.returned.len(), 1);
    assert_eq!(shop.coins, rich());

    // Nothing else may take coins.
    shop.old(&format!(
        "{ME} assert(not pcall(function() return me:makeCoinTransaction({{ name = 'x' }}) end))"
    ));
    let sent = shop.ask(HISTORY, &[20]);
    assert!(has_text(answer(&sent, HISTORY), "Gold Pouch"));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_bundle_is_given_whole_or_not_at_all() {
    let mut shop = start();
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    // Its mount is got while the coins are on their way.
    let mut rest = shop.offer("Winter Bundle").0.to_le_bytes().to_vec();
    rest.extend([0, 0]);
    shop.game.wait(1_000);
    let game = &shop.game;
    assert!(game.engine.receive(game.player, BUY, &rest, game.now));
    shop.old(&format!(
        "{ME} for _, category in ipairs(GameStore.Categories) do
            for _, offer in ipairs(category.offers or {{}}) do
                if offer.name == 'Glacier Vagabond' then me:addMount(offer.id) end
            end
        end
        me:kv():set('test.items', #me:getStoreInbox():getItems(true))"
    ));
    shop.settle();
    assert_eq!(shop.returned, ["Winter Bundle"]);
    assert_eq!(shop.coins, rich());
    shop.old(&format!(
        "{ME} assert(#me:getStoreInbox():getItems(true) == me:kv():get('test.items'))
        for _, category in ipairs(GameStore.Categories) do
            for _, offer in ipairs(category.offers or {{}}) do
                if offer.name == 'Full Winter Warden Outfit' then
                    assert(me:canBuyOffer(offer).disabled == 0, 'the outfit was given')
                end
            end
        end"
    ));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_boost_costs_more_each_time_until_the_next_day() {
    let mut shop = start();
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    let mut paid = Vec::new();
    for _ in 0..6 {
        shop.buy("XP Boost");
        paid.push(rich().transferable - shop.coins.transferable);
        shop.coins = rich();
        shop.old(&format!("{ME} me:setXpBoostTime(0)"));
    }
    assert_eq!(paid, [30, 45, 90, 180, 360, 0]);
    shop.change(|player| {
        player.data.set("store.boost-day", None);
    });
    assert!(shop.game.engine.login(shop.game.player, shop.game.now));
    shop.buy("XP Boost");
    assert_eq!(shop.coins.transferable, rich().transferable - 30);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn names_and_hirelings_are_paid_when_they_are_told() {
    let mut shop = start();
    shop.coins = rich();
    shop.ask(OPEN, &[]);
    let named = "Character Name Change";
    let sent = shop.buy(named);
    answer(&sent, QUESTION);
    let sent = shop.buy_with(named, 0, &text(1, "god"));
    answer(&sent, REFUSED);
    let sent = shop.buy_with(named, 0, &text(1, "known name"));
    assert!(has_text(answer(&sent, REFUSED), "already used"));
    assert_eq!(shop.coins, rich());
    let sent = shop.buy_with(named, 0, &text(1, "brave heart"));
    assert!(has_text(answer(&sent, BOUGHT), "Brave Heart"));
    assert_eq!(shop.name.as_deref(), Some("Brave Heart"));

    let mut asked = text(3, "robin");
    asked.push(1);
    let sent = shop.buy_with("Hireling Apprentice", 0, &asked);
    assert!(has_text(answer(&sent, BOUGHT), "Robin"));
    assert_eq!(shop.bought.last().unwrap().0, "Hireling Apprentice (Robin)");
    shop.old(&format!(
        "{ME} assert(me:getHirelingsCount() == 1)
        me:kv():set('test.hireling', me:getHirelings()[1]:getId())"
    ));
    let hireling = u32::try_from(shop.kept("test.hireling")).unwrap();

    // Another name: nothing is paid until it is told, nor for another one.
    let paid = shop.bought.len();
    let sent = shop.buy("Hireling Name Change");
    answer(&sent, 0xDB);
    assert_eq!(shop.bought.len(), paid);
    let offer = shop.offer("Hireling Name Change").0;
    let mut told = text(0, "marian")[1..].to_vec();
    told.extend(offer.to_le_bytes());
    told.extend((hireling + 1).to_le_bytes());
    let sent = shop.ask(HIRELING_NAME, &told);
    answer(&sent, REFUSED);
    assert_eq!(shop.bought.len(), paid);
    let length = told.len();
    told[length - 4..].copy_from_slice(&hireling.to_le_bytes());
    let sent = shop.ask(HIRELING_NAME, &told);
    assert!(has_text(answer(&sent, BOUGHT), "is now called Marian"));
    assert_eq!(shop.bought.len(), paid + 1);
    shop.old(&format!(
        "{ME} assert(me:getHirelings()[1]:getName() == 'Marian')"
    ));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn cosmetic_tokens_pay_only_for_looks() {
    let mut shop = start();
    shop.old(&format!("{ME} me:setCosmeticTokens(100000)"));
    let sent = shop.buy_with("Gold Pouch", 1, &[0]);
    assert!(has_text(answer(&sent, REFUSED), "cannot be bought"));
    shop.old(
        "for _, offer in ipairs(GameStore.getCategoryByName('Mounts').offers) do
            if offer.cosmeticTokens then return kv.set('test.mount', offer.name) end
        end",
    );
    let mount = shop.game.world.borrow().data.get("test.mount").cloned();
    let Some(Data::Text(mount)) = mount else {
        panic!("{mount:?}")
    };
    let price = i64::from(shop.offer(&mount).1);
    let sent = shop.buy_with(&mount, 1, &[0]);
    assert!(has_text(answer(&sent, BOUGHT), "Cosmetic Tokens"));
    let left = shop.kept("daily-reward.cosmetic-tokens");
    assert_eq!(left, 100_000 - price);
    // It is there already.
    let sent = shop.buy_with(&mount, 1, &[0]);
    assert!(has_text(answer(&sent, REFUSED), "already have"));
    assert_eq!(shop.kept("daily-reward.cosmetic-tokens"), left);
    assert!(shop.bought.is_empty() && shop.returned.is_empty());
}

#[test]
#[ignore = "needs the folder of Canary"]
fn only_transferable_coins_are_given_to_others() {
    let mut shop = start();
    shop.coins = Coins {
        regular: 500,
        transferable: 40,
        reserved: 0,
    };
    shop.ask(OPEN, &[]);
    let mut give = |to: &str, coins: u32| {
        let mut rest = text(0, to)[1..].to_vec();
        rest.extend(coins.to_le_bytes());
        shop.ask(GIVE, &rest)
    };
    assert!(has_text(
        answer(&give("Friend", 41), REFUSED),
        "this amount"
    ));
    assert!(has_text(answer(&give("Friend", 0), REFUSED), "this amount"));
    assert!(has_text(answer(&give("tester", 5), REFUSED), "yourself"));
    assert!(has_text(answer(&give("Stranger", 5), REFUSED), "find that"));
    assert!(has_text(answer(&give("Friend", 25), BOUGHT), "25 coins"));
    assert_eq!((shop.coins.regular, shop.coins.transferable), (500, 15));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_line_about_coins_of_the_market_can_be_examined() {
    let mut shop = start();
    let line = 77_u32.to_le_bytes();
    assert!(has_text(
        answer(&shop.ask(EXAMINE, &line), REFUSED),
        "No transaction details"
    ));

    // A single trade.
    let bought = CoinDetails {
        character: "Tester".into(),
        price: 40_000,
        trades: vec![(1_800_000_000, 25)],
        offer: None,
    };
    shop.details = Some(bought.clone());
    let sent = shop.ask(EXAMINE, &line);
    let mut wanted = vec![EXAMINED];
    wanted.extend(line);
    wanted.push(0);
    wanted.extend(1_800_000_000_u32.to_le_bytes());
    wanted.extend(&text(0, "Purchased via the Market")[1..]);
    wanted.extend(&text(0, "Tester")[1..]);
    wanted.extend(25_i32.to_le_bytes());
    wanted.extend(40_000_u64.to_le_bytes());
    wanted.extend((-1_000_000_i64).to_le_bytes());
    assert_eq!(answer(&sent, EXAMINED), wanted);

    // An offer of 100 of which 25 and 50 were sold.
    shop.details = Some(CoinDetails {
        trades: vec![(1_800_000_000, -25), (1_800_000_060, -50)],
        offer: Some((25, 25)),
        ..bought
    });
    let sent = shop.ask(EXAMINE, &line);
    let mut wanted = vec![EXAMINED];
    wanted.extend(line);
    wanted.push(1);
    wanted.extend(&text(0, "Tester")[1..]);
    for number in [100_u32, 75, 25] {
        wanted.extend(number.to_le_bytes());
    }
    wanted.extend(40_000_u64.to_le_bytes());
    wanted.extend(3_000_000_u64.to_le_bytes());
    wanted.extend(2_u16.to_le_bytes());
    for (time, words, gold) in [
        (1_800_000_000_u32, "25 Tibia Coins sold", 1_000_000_i64),
        (1_800_000_060, "50 Tibia Coins sold", 2_000_000),
    ] {
        wanted.extend(time.to_le_bytes());
        wanted.extend(&text(0, words)[1..]);
        wanted.push(1);
        wanted.extend(gold.to_le_bytes());
    }
    assert_eq!(answer(&sent, EXAMINED), wanted);
}

/// The official game has neither: scrolls became Tibia Coins when the store
/// opened, and coins were never items. The scripts Canary has for them would
/// give premium and coins for nothing, so they stay without effect.
#[test]
#[ignore = "needs the folder of Canary"]
fn no_item_gives_premium_or_coins() {
    const PREMIUM_SCROLL: u16 = 14758;
    const TIBIA_COINS: u16 = 22118;
    let mut shop = start();
    let here = shop.game.position();
    for type_id in [PREMIUM_SCROLL, TIBIA_COINS] {
        shop.old(&format!(
            "{ME} assert(Game.createItem({type_id}, 1, me:getPosition()))"
        ));
        let itself = UseOn::Itself { window: 0 };
        shop.game.use_at(here, type_id, itself);
        shop.settle();
        assert!(
            shop.game.types_at(here).contains(&type_id),
            "it is not spent"
        );
        assert_eq!((shop.coins, shop.premium), (Coins::default(), None));
    }
}
