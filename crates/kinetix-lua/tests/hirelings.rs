// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Hirelings with the store and the library of Canary. Needs its folder, as
//! `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

mod common;

use std::{env, fs, path::PathBuf};

use common::Game;
use kinetix_core::{Data, Position, Spot, Tenant};
use kinetix_data::{
    houses::HousePlan,
    items::ItemTypes,
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{CreatureId, Deal, GameEvent, UseOn, World, slot};
use kinetix_lua::Folders;

const HOUSE: u32 = 7;
/// The first tester, and who comes later, for the pieces of script.
const ME: &str = "local me = Player('Tester') ";
const INSIDE: Position = Position::new(105, 105, 7);
const OUTSIDE: Position = Position::new(115, 105, 7);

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
            house_id: if n % 20 < 10 { HOUSE } else { 0 },
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    world.load_houses(vec![HousePlan {
        id: HOUSE,
        client_id: 70,
        name: "Small House".into(),
        entry: OUTSIDE,
        town: 1,
        rent: 1_000,
        size: 200,
        beds: 1,
        is_guildhall: false,
    }]);
    let mut game = Game::new(world, INSIDE);
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    {
        let mut world = game.world.borrow_mut();
        world.equip(game.player, Vec::new());
        let owner = Tenant {
            character: 7,
            account: 7,
            name: "Tester".into(),
        };
        world.set_house_owner(HOUSE, Some(owner));
        world.set_bank(game.player, 1_000_000);
    }
    game.run("assert(world.players()[1]:give(2854))");
    assert!(game.engine.login(game.player, game.now));
    game.wait(3_000);
    game.events();
    game
}

impl Game {
    fn old(&self, source: &str) {
        let source = format!("{ME}{source}");
        self.engine.run_old("test", &source).unwrap();
    }

    /// Says something and gives what was answered.
    fn talk(&mut self, text: &str) -> String {
        self.world.borrow_mut().address(self.player, text, true);
        self.engine.settle(self.now);
        self.live(3_000);
        let events = self.events();
        let answers = events.into_iter().filter_map(|event| match event {
            GameEvent::Answered { text, .. } => Some(text.to_string()),
            // What quests tell at the start has nothing to do with it.
            GameEvent::Told { text, .. } if !text.contains("questlog") => Some(format!("[{text}]")),
            _ => None,
        });
        answers.collect::<Vec<_>>().join("|")
    }

    fn hireling(&self) -> Option<CreatureId> {
        let world = self.world.borrow();
        world.npcs().map(|(id, _)| id).next()
    }

    /// Uses the first lamp, as a player does: from the window of its box.
    fn call(&mut self) {
        let itself = UseOn::Itself { window: 0 };
        self.now += 2_000;
        self.use_from(Spot::Body(slot::STORE_INBOX), 0, 23396, itself);
        self.now += 2_000;
        let lamp = Spot::Window {
            window: 0,
            index: 0,
        };
        self.use_from(lamp, 0, 29432, itself);
        self.world.borrow_mut().close(self.player, 0);
        self.engine.settle(self.now);
    }

    fn goods(&self) -> usize {
        let world = self.world.borrow();
        world
            .shop_of(self.player)
            .map_or(0, |shop| shop.goods.len())
    }
}

#[test]
#[ignore = "needs KINETIX_CANARY"]
fn a_hireling_serves_what_it_learned() {
    let mut game = start();
    game.old("assert(me:addNewHireling('Rosa', HIRELING_SEX.FEMALE)) assert(me:getHirelingsCount() == 1)");
    game.place(OUTSIDE);
    game.call();
    assert_eq!(game.told(), ["You may use this only inside a house."]);
    game.place(INSIDE);
    game.call();
    assert!(game.hireling().is_some());
    game.events();

    let greeting = "It is good to see you. I'm always at your {service}.";
    assert_eq!(game.talk("hi"), greeting);
    assert_eq!(
        game.talk("service"),
        "Do you want to see my {goods}? If you want, I can go back to my {lamp} or maybe change \
         my {outfit}."
    );
    assert!(game.talk("bank").contains("I'm not a banker"));
    assert!(game.talk("balance").contains("I'm not a banker"));
    assert!(game.talk("food").contains("I'm not a cooker"));
    assert!(game.talk("stash").contains("I'm not a steward"));
    assert!(game.talk("potions").contains("I'm not a trader"));
    assert_eq!(game.goods(), 0);
    assert!(game.talk("goods").contains("{various}"));
    assert_eq!(
        game.talk("various"),
        "Of course, just browse through my wares."
    );
    assert_eq!(game.goods(), 130);

    game.old("for _, name in ipairs({'banker', 'cooker', 'steward', 'trader'}) do me:enableHirelingSkill(name) end");
    assert_eq!(
        game.talk("service"),
        "Do you want to see my {goods}, to access your {bank} account, to order {food} or to open \
         your {stash}? If you want, I can go back to my {lamp} or maybe change my {outfit}."
    );
    assert!(
        game.talk("stash")
            .contains("Your supply stash contains 0 items.")
    );
    let wares = game.talk("Potions");
    assert!(
        wares.starts_with("Of course") && !wares.contains("{potions}"),
        "{wares}"
    );
    assert_eq!(game.goods(), 15);
    let deal = Deal {
        type_id: 268,
        amount: 0,
        count: 2,
        option: false,
        in_bags: false,
    };
    game.now += 1_000;
    game.world.borrow_mut().buy(game.player, deal).unwrap();
    game.engine.settle(game.now);
    assert_eq!(game.told().len(), 1, "it was sold");
    assert!(game.world.borrow().bank(game.player) < 1_000_000);

    assert!(game.talk("bank").contains("bank business, Tester?"));
    game.world.borrow_mut().set_bank(game.player, 500);
    assert!(game.talk("balance").contains("500 gold"));
    assert!(game.talk("withdraw 200").contains("200 gold"));
    assert!(game.talk("yes").contains("200"));
    assert_eq!(game.world.borrow().bank(game.player), 300);
    // Still at the bank, it does the rest too.
    assert!(game.talk("goods").contains("{runes}"));
    assert!(game.talk("bye").starts_with("Farewell, Tester"));
    assert_eq!(game.goods(), 0);
}

#[test]
#[ignore = "needs KINETIX_CANARY"]
fn dishes_are_paid_for_and_kept_in_the_store_inbox() {
    let mut game = start();
    game.old("me:addNewHireling('Otto', HIRELING_SEX.MALE) me:enableHirelingSkill('cooker')");
    game.call();
    game.talk("hi");
    game.talk("food");
    game.talk("specific");
    assert!(
        game.talk("a fine stone")
            .contains("not a valid food option")
    );
    let served = game.talk("carrot pie");
    assert!(served.contains("Divine!"), "{served}");
    assert_eq!(game.world.borrow().bank(game.player), 910_000);
    game.old(
        "local pie = me:getStoreInbox():getItems()[1]
        assert(pie:getId() == 29409 and pie:getAttribute(ITEM_ATTRIBUTE_STORE) > 0, 'no pie')",
    );
    // Every one costs the same, one of the skill too.
    let mut paid = 910_000;
    let mut boosts = 0;
    for _ in 0..20 {
        game.talk("food");
        if game.talk("surprise").contains("skill boost dish") {
            boosts += 1;
            assert!(game.talk("distance").contains("Divine!"));
        }
        paid -= 15_000;
        assert_eq!(game.world.borrow().bank(game.player), paid);
        game.old("for _, it in ipairs(me:getStoreInbox():getItems()) do if it:getId() ~= 29432 then it:remove() end end");
    }
    assert!(boosts < 15, "{boosts} of 20");
    game.world.borrow_mut().set_bank(game.player, 14_999);
    game.talk("food");
    assert!(game.talk("specific").contains("carrion casserole"));
    assert_eq!(
        game.talk("carrot pie"),
        "Sorry, you don't have enough money."
    );
    assert_eq!(game.world.borrow().bank(game.player), 14_999);
}

#[test]
#[ignore = "needs KINETIX_CANARY"]
fn only_its_master_dresses_it_and_sends_it_home() {
    let mut game = start();
    game.old("me:addNewHireling('Rosa', HIRELING_SEX.FEMALE)");
    game.call();
    let rosa = game.hireling().unwrap();
    game.talk("hi");
    assert_eq!(
        game.talk("lamp"),
        "Are you sure you want me to go back to my lamp?"
    );
    assert_eq!(game.talk("no"), "Alright then, I will be here.");
    game.world.borrow_mut().address(game.player, "outfit", true);
    game.engine.settle(game.now);
    game.live(2_000);
    let shown = |event: &GameEvent| matches!(event, GameEvent::HirelingLooksShown { npc, .. } if *npc == rosa);
    assert_eq!(game.events().iter().filter(|it| shown(it)).count(), 1);

    // Somebody else has the house, for a moment, and this one is a guest.
    game.talk("lamp");
    assert!(game.talk("yes").contains("As you wish!"));
    assert!(game.hireling().is_none());
    assert_eq!(game.world.borrow().hirelings(game.player).len(), 1);
    game.call();
    game.talk("hi");
    game.place(OUTSIDE);
    game.live(3_000);
    assert_eq!(
        game.talk("hi"),
        "",
        "it does not hear who is out of the house"
    );
}

#[test]
#[ignore = "needs KINETIX_CANARY"]
fn the_store_finds_what_it_asks_for() {
    let mut game = start();
    game.old(
        "for turn = 1, 10 do assert(me:addNewHireling('Rosa ' .. turn, 2)) end
        assert(me:addNewHireling('Eva', 2) == false)
        local first = me:getHirelings()[1]
        assert(first.active == 0 and first.sex == HIRELING_SEX.FEMALE and first.looktype == 1107)
        assert(first:getOwnerId() == me:getGuid())
        local same = getHirelingById(first:getId())
        assert(same:getName() == first.name and same:getId() == first:getId())
        same.name = 'Ruth'
        assert(first:getName() == 'Ruth')
        assert(me:findHirelingLamp(first:getId()):getAttribute(ITEM_ATTRIBUTE_DESCRIPTION):find('home of Ruth'))
        first.sex, first.looktype = HIRELING_SEX.MALE, 1108
        assert(first.looktype == 1108)
        assert(not me:hasHirelingSkill('banker'))
        me:enableHirelingSkill('banker')
        assert(me:hasHirelingSkill('banker'))
        assert(not me:hasHirelingOutfit('hydra'))
        for turn = 1, 10 do
            assert(not me:hasHirelingOutfit('hydra'))
            me:enableHirelingOutfit('hydra')
        end
        assert(me:hasHirelingOutfit('hydra'))
        SaveHirelings()",
    );
    let world = game.world.borrow();
    let player = world.creature(game.player).unwrap().player().unwrap();
    let kept = |name: &str| player.data.get(name).cloned();
    assert_eq!(kept("hireling-skills.banker"), Some(Data::Flag(true)));
    assert_eq!(kept("hireling-outfits.hydra"), Some(Data::Whole(10)));
    let own = world.hirelings(game.player);
    let ruth = own.iter().find(|it| &*it.hireling.name == "Ruth").unwrap();
    assert!(ruth.hireling.is_male && ruth.hireling.knows(kinetix_game::Job::Banker));
    drop(world);
    // It works, so the store leaves it as it is.
    game.call();
    game.old(
        "local out
        for _, it in ipairs(me:getHirelings()) do if it.active > 0 then out = it end end
        local name = out.name
        out.name = 'Mine'
        assert(out.name == name)
        me:clearAllHirelingStats()
        assert(not me:hasHirelingSkill('banker'))",
    );
}
