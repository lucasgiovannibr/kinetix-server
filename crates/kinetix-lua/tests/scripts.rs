// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts can do, in the API of this server and in the one of Canary.
#![allow(clippy::unwrap_used)]

mod common;

use std::{fs, path::PathBuf};

use common::Game;
use kinetix_core::{Data, Position, Spot};
use kinetix_data::{
    houses::HousePlan,
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawDetails, RawItem, RawTile},
};
use kinetix_game::{Creature, GameEvent, Silence, UseOn, World};
use kinetix_lua::Folders;

const GRASS: u16 = 100;
const LEVER: u16 = 101;
const COIN: u16 = 3_031;
const BACKPACK: u16 = 103;
/// This one turns into the next when worn.
const RING: u16 = 104;
const HOUSE: u32 = 7;
const ITSELF: UseOn = UseOn::Itself { window: 0 };

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn game() -> Game {
    let mut types = ItemTypes::default();
    types.insert(
        GRASS,
        ItemType {
            layer: Layer::Ground,
            ground_speed: 150,
            ..ItemType::default()
        },
    );
    for id in [LEVER, LEVER + 1] {
        let fixed = ItemType {
            fixed: true,
            ..ItemType::default()
        };
        types.insert(id, fixed);
    }
    let coin = ItemType {
        takeable: true,
        extra: kinetix_data::items::Extra::Count,
        ..ItemType::default()
    };
    types.insert(COIN, coin);
    types.insert(
        BACKPACK,
        ItemType {
            takeable: true,
            extra: kinetix_data::items::Extra::Container,
            capacity: 8,
            wear: Some(kinetix_data::items::Wear::Slot(3)),
            ..ItemType::default()
        },
    );
    // What a reward chest puts the things of each gift in.
    let bag = ItemType {
        extra: kinetix_data::items::Extra::Container,
        capacity: 24,
        ..ItemType::default()
    };
    types.insert(19_202, bag);
    for id in [RING, RING + 1] {
        let ring = ItemType {
            takeable: true,
            wear: Some(kinetix_data::items::Wear::Slot(9)),
            ..ItemType::default()
        };
        types.insert(id, ring);
    }
    let forms =
        r#"<items><item id="104"><attribute key="transformequipto" value="105"/></item></items>"#;
    types.apply_xml(forms.as_bytes()).unwrap();
    let tiles: Vec<_> = (0..25)
        .map(|n| {
            let mut items = vec![RawItem {
                type_id: GRASS,
                details: None,
            }];
            if n == 6 {
                items.push(RawItem {
                    type_id: LEVER,
                    details: Some(Box::new(RawDetails {
                        action_id: 500,
                        unique_id: 600,
                        ..RawDetails::default()
                    })),
                });
            }
            RawTile {
                position: at(n % 5, n / 5),
                items,
                house_id: if n == 24 { HOUSE } else { 0 },
                ..RawTile::default()
            }
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    let game = Game::new(world, at(1, 0));
    game.run("assert(world.players()[1]:give(103))");
    game
}

/// Writes scripts to a folder of their own.
fn folder(name: &str, files: &[(&str, &str)]) -> PathBuf {
    let root = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    for (path, text) in files {
        let path = root.join(path);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
    root
}

fn own(name: &str, script: &str) -> Folders {
    Folders {
        own: folder(name, &[("scripts/test.lua", script)]),
        ported: None,
        festivals: false,
    }
}

/// A small folder with scripts written for Canary.
fn canary(name: &str, script: &str) -> Folders {
    let files = [
        ("settings.lua", "houseBuyLevel = 100"),
        (
            "base/core.lua",
            "function Player:sendCancelMessage(text) self:sendTextMessage(MESSAGE_FAILURE, text) end\n\
             rawgetmetatable('Action').__newindex = function(self, key, value)\n\
             if key == 'onUse' then self:onUse(value) return end rawset(self, key, value) end\n\
             rawgetmetatable('MoveEvent').__newindex = function(self, key, value)\n\
             self:type(key:sub(3)) self[key](self, value) end\n\
             rawgetmetatable('CreatureEvent').__newindex = function(self, key, value)\n\
             self:type(key:sub(3)) self[key](self, value) end\n\
             local calls = Game.getEventCallbacks()\n\
             rawgetmetatable('EventCallback').__newindex = function(self, key, value)\n\
             calls[key](self, value) self:type(key) end\n\
             rawgetmetatable('TalkAction').__newindex = function(self, key, value) self:onSay(value) end\n\
             local index = rawgetmetatable('Item').__index\n\
             rawgetmetatable('Item').__index = function(self, key)\n\
             if key == 'itemid' then return self:getId() elseif key == 'uid' then return self:getUniqueId() end\n\
             return getmetatable(self)[key] end",
        ),
        ("base/npclib/load.lua", ""),
        ("base/scripts/lib/none.lua", ""),
        ("global/scripts/lib/none.lua", ""),
        ("global/scripts/test.lua", script),
    ];
    let canary = folder(&format!("{name}/canary"), &files);
    // There are always both.
    fs::create_dir_all(canary.join("monsters")).unwrap();
    fs::create_dir_all(canary.join("npcs")).unwrap();
    Folders {
        own: folder(&format!("{name}/kinetix"), &[("scripts/none.lua", "")]),
        ported: Some(canary),
        festivals: false,
    }
}

#[test]
fn a_script_of_its_own_answers_and_counts() {
    let mut game = game();
    game.load(&own(
        "own",
        "on.use{ unique_id = 600, run = function(use)
            local count = (use.player:data('pulls') or 0) + 1
            use.player:set_data('pulls', count)
            use.player:message('pull ' .. count)
            use.item:become(use.item:type() == 101 and 102 or 101)
            after(500, function() use.player:message('later') end)
        end }",
    ));
    game.use_at(at(1, 1), LEVER, ITSELF);
    game.use_at(at(1, 1), LEVER + 1, ITSELF);
    assert_eq!(game.told(), ["pull 1", "pull 2"]);
    game.wait(499);
    assert_eq!(game.told(), ["later"], "only the first is due");
    game.wait(1);
    assert_eq!(game.told(), ["later"]);
    let world = game.world.borrow();
    let player = world.creature(game.player).unwrap().player().unwrap();
    assert_eq!(player.data.get("pulls"), Some(&Data::Whole(2)));
}

#[test]
fn an_error_in_a_script_stops_nothing_else() {
    let mut game = game();
    game.load(&own(
        "error",
        "on.use{ action_id = 500, run = function(use) use.player:message('before') error('oops') end }
         on.login(function() error('first') end)
         on.login(function(player) player:message('welcome') end)",
    ));
    game.use_at(at(1, 1), LEVER, ITSELF);
    assert!(game.engine.login(game.player, game.now));
    assert_eq!(game.told(), ["before", "welcome"]);
}

#[test]
fn values_are_checked() {
    let game = game();
    game.run(
        "local player = world.players()[1]
         local function fails(run, ...) assert(not pcall(run, ...)) end
         fails(on.use, { type = 1, runs = 1, run = function() end })
         fails(on.use, { run = function() end })
         fails(on.use, { type = 70000, run = function() end })
         fails(on.use, { type = -1, run = function() end })
         fails(player.give, player, 3031, -5)
         fails(player.teleport, player, { x = -1, y = 0, z = 7 })
         fails(player.set_data, player, 'x', function() end)
         fails(player.set_data, player, 'x', 0/0)
         fails(player.set_data, player, '', 1)
         fails(after, -1, function() end)
         fails(function() return player.nothing end)
         assert(io == nil and os == nil and require == nil and dofile == nil)
         local loop = {} loop.loop = loop
         fails(player.set_data, player, 'x', loop)
         assert(player:data('x') == nil)",
    );
}

#[test]
fn whoever_left_is_no_error() {
    let game = game();
    game.run("on.shutdown(function() assert(1) end) kept = 1");
    game.load(&own(
        "left",
        "on.login(function(player) after(100, function()
            assert(player:name() == nil and not player:exists() and player:position() == nil)
            assert(not player:set_data('x', 1) and not player:take(3031, 1))
            assert(not player:give(3031, 1))
            world.set_data('done', true)
         end) end)",
    ));
    let _ = game.engine.login(game.player, 0);
    game.world.borrow_mut().remove_creature(game.player);
    game.engine.settle(0);
    game.engine.run_timers(100);
    assert_eq!(
        game.world.borrow().data.get("done"),
        Some(&Data::Flag(true))
    );
}

#[test]
fn an_endless_chain_of_events_is_cut() {
    let game = game();
    game.load(&own(
        "endless",
        "local a, b = world.position(100, 100, 7), world.position(101, 100, 7)
         on.step_in{ position = { a, b }, run = function(step)
            step.creature:teleport(step.position == a and b or a)
         end }",
    ));
    game.place(at(0, 0));
}

/// Runs what hangs with little time to do so, and tells how long it took.
fn hang(game: &Game, run: impl FnOnce(&Game)) -> std::time::Duration {
    game.engine
        .limit_scripts(std::time::Duration::from_millis(50));
    let start = std::time::Instant::now();
    run(game);
    start.elapsed()
}

#[test]
fn a_script_that_never_ends_is_stopped() {
    let game = game();
    game.load(&own(
        "hangs",
        "on.login(function(player) player:message('before') while true do end end)
         on.login(function(player) while true do pcall(function() while true do end end) end end)
         on.login(function(player) while true do player:level() end end)
         on.login(function(player) player:message('welcome') end)
         on.step_in{ position = world.position(101, 100, 7), run = function() while true do end end }",
    ));
    let took = hang(&game, |game| {
        assert!(game.engine.login(game.player, game.now));
    });
    assert_eq!(game.told(), ["before", "welcome"]);
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    // Even one that hides behind an answer to what it does itself.
    let took = hang(&game, |game| {
        let source = "local player = world.players()[1] while true do
            player:teleport(world.position(100, 100, 7))
            player:teleport(world.position(101, 100, 7)) end";
        assert!(game.engine.run("again", source).is_err());
    });
    assert!(took < std::time::Duration::from_secs(5), "{took:?}");
    // The next ones have all their time again.
    game.run("for _ = 1, 1000 do world.players() end");
}

#[test]
fn a_file_that_never_ends_only_leaves_itself_out() {
    let game = game();
    let folder = folder(
        "hanging_file",
        &[
            ("scripts/a.lua", "while true do end"),
            (
                "scripts/b.lua",
                "on.login(function(player) player:message('welcome') end)",
            ),
        ],
    );
    let folders = Folders {
        own: folder,
        ported: None,
        festivals: false,
    };
    game.engine
        .limit_scripts(std::time::Duration::from_millis(50));
    let report = game.engine.load(&folders).unwrap();
    assert_eq!(report.broken.len(), 1, "{:?}", report.broken);
    assert!(report.broken[0].contains("a.lua:1"), "{:?}", report.broken);
    assert!(game.engine.login(game.player, game.now));
    assert_eq!(game.told(), ["welcome"]);
}

#[test]
fn commands_ask_for_the_rank() {
    let game = game();
    game.load(&own(
        "words",
        "on.say{ words = '!hello', access = 1, run = function(player, word, rest) player:message(word .. '|' .. rest) end }
         on.say{ words = '/god', access = 6, run = function(player) player:message('god') end }",
    ));
    assert!(game.engine.say(game.player, "!hello  there you ", 0));
    assert!(!game.engine.say(game.player, "!hellos", 0));
    assert!(!game.engine.say(game.player, "/god", 0));
    assert_eq!(game.told(), ["!hello|there you"]);
}

#[test]
fn scripts_of_canary_run_through_the_bridge() {
    let mut game = game();
    game.world.borrow_mut().name = "Test".into();
    let report = game.load(&canary(
        "bridge",
        "local lever = Action()
         function lever.onUse(player, item, fromPosition, target, toPosition)
            assert(target.itemid == 0 and fromPosition == toPosition)
            assert(item.itemid == 101 and item.uid == 600)
            assert(player:getStorageValue(10) == -1)
            player:setStorageValue(10, 5)
            player:kv():scoped('quest'):set('done', true)
            assert(player:getStorageValue(10) == 5)
            local given = player:addItem(3031, 150)
            assert(#given == 2, 'two piles')
            assert(player:getItemCount(3031) == 150)
            assert(player:removeItem(3031, 151) == false)
            assert(player:removeItem(3031, 120))
            player:sendTextMessage(MESSAGE_EVENT_ADVANCE, 'left ' .. player:getItemCount(3031))
            item:transform(102)
            addEvent(function(id, position)
                Tile(position):getItemById(102):transform(101)
                Player(id):sendTextMessage(MESSAGE_LOOK, configManager.getString(configKeys.SERVER_NAME))
            end, 1000, player:getId(), item:getPosition())
            return true
         end
         lever:aid(500)
         lever:register()

         local step = MoveEvent()
         function step.onStepIn(creature, item, position, fromPosition)
            Player(creature:getId()):sendCancelMessage('no way')
            creature:teleportTo(fromPosition, true)
            return true
         end
         step:position(Position(102, 102, 7))
         step:register()

         local word = TalkAction('!pos', '/pos')
         function word.onSay(player, words, param) player:sendCancelMessage(words .. param) return true end
         word:separator(' ')
         word:groupType('normal')
         word:register()",
    ));
    assert_eq!((report.ready, report.waiting), (3, vec![]));
    game.use_at(at(1, 1), LEVER, ITSELF);
    assert_eq!(game.told(), ["left 30"]);
    assert_eq!(game.types_at(at(1, 1))[1], LEVER + 1);
    game.wait(1_000);
    assert_eq!(game.types_at(at(1, 1))[1], LEVER);
    assert_eq!(game.told(), ["Test"]);
    game.place(at(2, 2));
    assert_eq!(game.position(), at(1, 0));
    assert!(game.engine.say(game.player, "/pos 1", 0));
    assert_eq!(game.told(), ["no way", "/pos1"]);
}

#[test]
fn houses_answer_scripts_of_canary() {
    let game = game();
    let plan = HousePlan {
        id: HOUSE,
        name: "Small Hut".into(),
        entry: at(0, 0),
        rent: 500,
        ..HousePlan::default()
    };
    game.world.borrow_mut().load_houses(vec![plan]);
    // Only with premium are guests invited.
    if let Some(player) = game
        .world
        .borrow_mut()
        .creature_mut(game.player)
        .and_then(Creature::player_mut)
    {
        player.premium_until = u32::MAX;
    }
    let report = game.load(&canary(
        "houses",
        "local word = TalkAction('!house')
         function word.onSay(player, words, param)
            local house = Tile(Position(104, 104, 7)):getHouse()
            assert(house == House(7) and House(8) == nil and #Game.getHouses() == 1)
            assert(player:getTile():getHouse() == nil and player:getHouse() == nil)
            assert(house:getName() == 'Small Hut' and house:getRent() == 500)
            assert(house:getExitPosition() == Position(100, 100, 7))
            assert(house:getTileCount() == 1 and #house:getTiles() == 1)
            assert(house:getOwnerGuid() == 0 and not house:isInvited(player))
            assert(not house:canEditAccessList(GUEST_LIST, player))
            assert(house:setHouseOwner(player:getGuid()))
            assert(house:getOwnerGuid() == 7 and player:getHouse() == house)
            assert(house:canEditAccessList(SUBOWNER_LIST, player))
            house:setAccessList(GUEST_LIST, 'Ana')
            assert(house:getAccessList(GUEST_LIST) == 'Ana')
            assert(house:getDoorIdByPosition(player:getPosition()) == nil)
            player:setEditHouse(house, GUEST_LIST)
            assert(player:sendHouseWindow(house, GUEST_LIST))
            assert(not house:kickPlayer(player, player), 'it is not inside')
            assert(house:setHouseOwner(99) == false, 'nobody with this number')
            assert(house:setHouseOwner(0) and player:getHouse() == nil)
            player:sendCancelMessage('done')
            return true
         end
         word:groupType('normal')
         word:register()",
    ));
    assert_eq!((report.ready, report.waiting), (1, vec![]));
    game.events();
    assert!(game.engine.say(game.player, "!house", 0));
    let events = game.events();
    let shown = |event: &GameEvent| matches!(event, GameEvent::HouseListShown { house: HOUSE, .. });
    assert!(events.iter().any(shown));
    let done =
        |event: &GameEvent| matches!(event, GameEvent::Told { text, .. } if &**text == "done");
    assert!(events.iter().any(done));
}

#[test]
fn what_needs_a_missing_function_does_not_start() {
    let mut game = game();
    let report = game.load(&canary(
        "missing",
        "local function reward(player) player:addPremiumDays(1) end
         local lever = Action()
         function lever.onUse(player, item)
            player:setStorageValue(10, 1)
            reward(player)
            return true
         end
         lever:aid(500)
         lever:register()",
    ));
    assert_eq!(report.ready, 0);
    assert_eq!(report.missing, [("Player:addPremiumDays".to_owned(), 1)]);
    game.use_at(at(1, 1), LEVER, ITSELF);
    let world = game.world.borrow();
    let player = world.creature(game.player).unwrap().player().unwrap();
    assert_eq!(player.data.get("storage.10"), None);
}

#[test]
fn scripts_of_canary_cannot_reach_the_system() {
    let game = game();
    game.load(&canary(
        "closed",
        "assert(os.execute == nil and io.popen == nil and os.remove == nil and ffi == nil)
         assert(io.open('new.txt', 'w') == nil)
         assert(not pcall(require, 'ffi'))
         assert(require('os').execute == nil and require('io').popen == nil)
         assert(io.open('../settings.lua') == nil and io.open('base/../settings.lua') == nil)
         assert(io.open('C:/Windows/win.ini') == nil and io.open('/etc/hosts') == nil)
         assert(io.open('base/core.lua'))
         assert(loadstring(string.dump(function() end)) == nil)
         assert(loadstring('return 5')() == 5)
         assert(not pcall(configManager.getString, 'MYSQL_PASS'))",
    ));
}

#[test]
fn modules_of_canary_talk_to_the_client() {
    let game = game();
    let folders = canary(
        "modules",
        "local log = EventCallback('Log')
         function log.playerOnRequestQuestLog(player)
            local message = NetworkMessage()
            message:addByte(0xF0)
            message:addU16(1)
            message:addU16(0x0102)
            message:addString('ab')
            message:addByte(1)
            message:sendToPlayer(player)
         end
         log:register()
         local change = EventCallback('Change')
         function change.playerOnStorageUpdate(player, key, value, before)
            player:sendCancelMessage(key .. ':' .. before .. '>' .. value)
         end
         change:register()
         local window = CreatureEvent('Window')
         function window.onModalWindow(player, number, button, choice)
            player:sendCancelMessage(number .. ',' .. button .. ',' .. choice)
         end
         window:register()
         local word = TalkAction('!ask')
         function word.onSay(player)
            player:registerEvent('Window')
            local ask = ModalWindow(300, 'T', 'M')
            ask:addButton(1, 'Yes')
            ask:setDefaultEnterButton(1)
            ask:sendToPlayer(player)
            return true
         end
         word:groupType('normal')
         word:register()",
    );
    let modules = folders.ported.as_ref().unwrap().join("base/modules");
    fs::create_dir_all(modules.join("scripts")).unwrap();
    fs::write(
        modules.join("modules.xml"),
        "<modules><!-- <module type=\"recvbyte\" byte=\"9\" script=\"none.lua\"/> -->
         <module type=\"recvbyte\" byte=\"208\" script=\"track.lua\" delay=\"500\"/></modules>",
    )
    .unwrap();
    fs::write(
        modules.join("scripts/track.lua"),
        "function onRecvbyte(player, msg, byte)
            assert(byte == 208 and msg:getUnreadBytes() == 7)
            assert(msg:getU16() == 0x0201 and msg:getString() == 'xy' and msg:getByte() == 9)
            assert(msg:getU32() == 0 and msg:getUnreadBytes() == 0)
            player:setStorageValue(10, 5)
         end",
    )
    .unwrap();
    game.load(&folders);

    let sent = |game: &Game| {
        let events = game.events().into_iter();
        let messages = events.filter_map(|event| match event {
            GameEvent::Sent { message, .. } => Some(message.into_vec()),
            _ => None,
        });
        messages.collect::<Vec<_>>()
    };
    let who = game.player;
    assert!(game.engine.receive(who, 0xF0, &[], 0));
    assert_eq!(
        sent(&game),
        [[0xF0, 1, 0, 2, 1, 2, 0, b'a', b'b', 1].to_vec()]
    );

    let track = [1, 2, 2, 0, b'x', b'y', 9];
    assert!(game.engine.receive(who, 208, &track, 1_000));
    assert_eq!(game.told(), ["10:-1>5"]);
    // Too soon: it is not even read.
    assert!(game.engine.receive(who, 208, &[], 1_100));
    assert!(game.told().is_empty());
    assert!(!game.engine.receive(who, 9, &[], 0));

    assert!(game.engine.say(who, "!ask", 0));
    let window = [
        &[0xFA, 44, 1, 0, 0, 1, 0, b'T', 1, 0, b'M', 1, 3, 0][..],
        b"Yes",
        &[1, 0, 255, 1, 0],
    ];
    assert_eq!(sent(&game), [window.concat()]);
    assert!(game.engine.receive(who, 0xF9, &[44, 1, 0, 0, 1, 2], 0));
    assert_eq!(game.told(), ["300,1,2"]);
}

#[test]
fn whoever_arrives_hears_the_news() {
    const KNIGHT: u8 = 4;
    const ELITE_KNIGHT: u8 = 8;
    let game = game();
    game.world.borrow_mut().name = "Test".into();
    let report = game.engine.load(&Folders {
        own: common::own_scripts(),
        ported: None,
        festivals: false,
    });
    assert_eq!(report.unwrap().broken, Vec::<String>::new());
    let vocation = |change: &dyn Fn(&mut kinetix_game::Player)| {
        let mut world = game.world.borrow_mut();
        let player = world.creature_mut(game.player).unwrap();
        let player = player.player_mut().unwrap();
        change(player);
        player.vocation
    };
    vocation(&|player| player.vocation = ELITE_KNIGHT);
    assert!(game.engine.login(game.player, game.now));
    assert_eq!(game.told(), ["Please choose your outfit."]);
    // Without premium it is a common knight, until there is premium again.
    assert_eq!(vocation(&|_| ()), KNIGHT);
    vocation(&|player| {
        player.premium_until = u32::MAX;
        player.last_login = 86_400;
    });
    assert!(game.engine.login(game.player, game.now));
    assert_eq!(vocation(&|_| ()), ELITE_KNIGHT);
    let told = game.told();
    assert!(
        told[0].starts_with("Your last visit in Test: 0"),
        "{told:?}"
    );
}

#[test]
fn the_forge_and_titles_answer_scripts_of_canary() {
    let mut game = game();
    let report = game.load(&canary(
        "forge",
        "local lever = Action()
         function lever.onUse(player, item)
            assert(player:getForgeDusts() == 0 and player:getForgeDustLevel() == 100)
            player:addForgeDusts(150)
            assert(player:getForgeDusts() == 150)
            player:removeForgeDusts(1000)
            assert(player:getForgeDusts() == 0)
            player:setForgeDusts(-5)
            assert(player:getForgeDusts() == 0)
            assert(not pcall(player.setForgeDusts, player, 'many'))
            player:addForgeDustLevel(9000)
            assert(player:getForgeDustLevel() == 4600)
            assert(player:getForgeSlivers() == 0 and player:getForgeCores() == 0)
            assert(#Game.getFiendishMonsters() == 0 and Game.makeFiendishMonster(77) == 0)
            assert(Game.removeInfluencedMonster(player:getId()) == false)
            assert(player:openForge())
            assert(#player:getTitles() == 0)
            assert(player:getLoyaltyPoints() == 0 and player:getLoyaltyBonus() == 0)
            assert(player:getLoyaltyTitle() == '')
            assert(player:addBadge(17) and not player:addBadge(17) and not player:addBadge(99))
            assert(player:addTitle(1) == false and player:addTitle(250) == false, 'only while deserved')
            assert(player:addTitle(23) and #player:getTitles() == 1)
            assert(player:setCurrentTitle(23))
            player:sendTextMessage(MESSAGE_LOOK, 'done')
            return true
         end
         lever:aid(500)
         lever:register()",
    ));
    assert_eq!((report.ready, report.waiting), (1, vec![]));
    game.use_at(at(1, 1), LEVER, ITSELF);
    assert_eq!(game.told(), ["done"]);
}

#[test]
fn a_quest_is_announced_by_its_name() {
    let mut game = game();
    let report = game.load(&canary(
        "banner",
        "local lever = Action()
         function lever.onUse(player, item)
            player:sendGameEvent(GAME_EVENT_QUEST, 'Tomes', false)
            player:sendGameEvent(GAME_EVENT_QUEST, 'Tomes', true)
            player:sendGameEvent(GAME_EVENT_SIMPLE, 8)
            player:sendGameEvent(GAME_EVENT_LEADER_MONSTER_KILLED, 258, 5)
            assert(player:sendGameEvent(250, 1) == false)
            return true
         end
         lever:aid(500)
         lever:register()",
    ));
    assert_eq!((report.ready, report.waiting), (1, vec![]));
    game.use_at(at(1, 1), LEVER, ITSELF);
    let sent: Vec<_> = game
        .events()
        .into_iter()
        .filter_map(|event| match event {
            GameEvent::Sent { message, .. } => Some(message.to_vec()),
            _ => None,
        })
        .collect();
    let quest = |end: u8| [b"\x75\x08\x05\0Tomes".as_slice(), &[end]].concat();
    let simple = vec![0x75, 1, 8];
    assert_eq!(sent[..3], [quest(0), quest(1), simple]);
    assert_eq!(sent[3][2..], [2, 1, 5, 0, 0, 0]);
}

#[test]
fn scripts_teach_about_weapons_only_what_is_left_to_learn() {
    use kinetix_data::{
        gear::{Arm, FightSkill, Gear},
        proficiency::{Gain, Perk, Proficiencies},
    };
    const BLADE: u16 = 3_264;
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(GRASS, ground);
    let lever = ItemType {
        fixed: true,
        ..ItemType::default()
    };
    types.insert(LEVER, lever);
    types.insert(BLADE, ItemType::default());
    let sharp = Gear {
        arm: Arm::Melee(FightSkill::Sword),
        ..Gear::default()
    };
    types.set_gear(BLADE, sharp);
    types.set_proficiency(BLADE, 1);
    let raw = |type_id, action| RawItem {
        type_id,
        details: action,
    };
    let details = RawDetails {
        action_id: 500,
        ..RawDetails::default()
    };
    let tiles: Vec<_> = (0..9)
        .map(|n| RawTile {
            position: at(n % 3, n / 3),
            items: match n {
                4 => vec![raw(GRASS, None), raw(LEVER, Some(details.clone().into()))],
                _ => vec![raw(GRASS, None)],
            },
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    let mut proficiencies = Proficiencies::default();
    let perk = Perk {
        gain: Gain::Attack,
        amount: 1,
    };
    proficiencies.insert(1, vec![Box::from([perk])]);
    world.proficiencies = proficiencies;
    let mut game = Game::new(world, at(0, 0));
    game.load(&canary(
        "proficiency",
        "local lever = Action()
         function lever.onUse(player, item)
            assert(ItemType(3264):isWeapon())
            assert(player:addWeaponExperience(500, 3264))
            assert(not player:addWeaponExperience(500, 0), 'nothing held')
            assert(not player:addWeaponExperience(500, 100), 'not a weapon')
            assert(not player:addWeaponExperience(-5, 3264))
            assert(player:addWeaponExperience(1e12, 3264))
            assert(not player:addWeaponExperience(1, 3264), 'mastered')
            player:sendTextMessage(MESSAGE_LOOK, 'done')
            return true
         end
         lever:aid(500)
         lever:register()",
    ));
    game.use_at(at(1, 1), LEVER, ITSELF);
    assert_eq!(game.told(), ["done"]);
    let world = game.world.borrow();
    assert!(world.has_mastered(game.player, BLADE));
}

/// The player puts one of something on a tile.
fn throw(game: &mut Game, from: Spot, type_id: u16, to: Position) {
    game.now += 2_000;
    let order = kinetix_game::MoveOrder {
        from,
        stack: match from {
            Spot::Tile(position) => game.index_of(position, type_id),
            _ => 0,
        },
        type_id,
        count: 1,
        to: Spot::Tile(to),
    };
    game.world
        .borrow_mut()
        .move_item(game.player, order, game.now);
    game.engine.settle(game.now);
}

#[test]
fn what_is_put_down_or_worn_is_noticed() {
    let mut game = game();
    let report = game.load(&canary(
        "sensors",
        "local basin = MoveEvent()
         function basin.onAddItem(moved, tile, position)
            assert(tile.itemid == 101 and position == Position(101, 101, 7))
            Game.createItem(3031, 5, Position(100, 100, 7))
            moved:remove()
            return true
         end
         basin:aid(500)
         basin:register()
         local coin = MoveEvent()
         function coin.onRemoveItem(moved, position)
            Game.getPlayers()[1]:sendCancelMessage('taken from ' .. position.x)
            return true
         end
         coin:id(3031)
         coin:register()
         local bag = MoveEvent()
         function bag.onDeEquip(player, item, slot, isCheck)
            player:sendCancelMessage('off ' .. slot .. tostring(isCheck))
            return true
         end
         bag:id(103)
         bag:register()",
    ));
    assert_eq!(
        (report.ready, report.waiting, report.unheard),
        (3, vec![], vec![])
    );
    {
        let mut world = game.world.borrow_mut();
        let coins = world.create_item(COIN, 1).unwrap();
        world.lay_down(at(2, 1), coins).unwrap();
    }
    throw(&mut game, Spot::Tile(at(2, 1)), COIN, at(1, 1));
    assert_eq!(game.told(), ["taken from 102"]);
    assert_eq!(game.types_at(at(1, 1)), [GRASS, LEVER]);
    assert_eq!(game.types_at(at(0, 0)), [GRASS, COIN]);
    throw(&mut game, Spot::Body(3), BACKPACK, at(2, 1));
    assert_eq!(game.told(), ["off 3false"]);
}

#[test]
fn scripts_of_a_ring_answer_for_both_its_forms() {
    let mut game = game();
    let report = game.load(&canary(
        "rings",
        "local on, off = MoveEvent(), MoveEvent()
         function on.onEquip(player, item, slot, isCheck)
            if not isCheck then player:sendTextMessage(MESSAGE_LOOK, 'on ' .. item:getId()) end
            return true
         end
         on:id(104)
         on:register()
         function off.onDeEquip(player, item, slot, isCheck)
            player:sendTextMessage(MESSAGE_LOOK, 'off ' .. item:getId())
            return true
         end
         off:id(105)
         off:register()
         assert(ItemType(104):getTransformEquipId() == 105 and ItemType(105):getTransformEquipId() == 0)
         assert(ItemType(105):getTransformDeEquipId() == 104)",
    ));
    assert_eq!((report.ready, report.waiting), (2, vec![]));
    // What is given goes to its slot when that is free.
    game.run("assert(world.players()[1]:give(104))");
    game.engine.settle(game.now);
    assert_eq!(game.told(), ["on 105"]);
    for told in ["off 104", "on 105"] {
        game.now += 2_000;
        game.world.borrow_mut().set_time(game.now);
        game.world
            .borrow_mut()
            .equip_by_key(game.player, RING, None);
        game.engine.settle(game.now);
        assert_eq!(game.told(), [told]);
    }
}

#[test]
fn a_changed_wound_may_heal() {
    let game = game();
    let report = game.load(&canary(
        "wounds",
        "local answers = {
            function(one, kind) return one, COMBAT_HEALING, 0, kind end,
            function() return true end,
            function(one, kind, two, other, origin)
               assert(origin == ORIGIN_SPELL and one == 10)
               return one, kind, two, other
            end,
         }
         local change = CreatureEvent('Change')
         function change.onHealthChange(creature, by, one, kind, two, other, origin)
            return answers[creature:getStorageValue(1)](one, kind, two, other, origin)
         end
         change:register()
         local word = TalkAction('!wound')
         function word.onSay(player, words, param)
            player:registerEvent('Change')
            player:addHealth(-50)
            assert(player:getHealth() == 50, 'a script is not asked about itself')
            player:setStorageValue(1, tonumber(param))
            doTargetCombatHealth(0, player, COMBAT_FIREDAMAGE, -10, -10)
            local speed, base = player:getSpeed(), player:getBaseSpeed()
            player:changeSpeed(30)
            assert(player:getSpeed() == speed + 30 and player:getBaseSpeed() == base)
            player:changeSpeed(-30)
            assert(player:getSpeed() == speed)
            assert(player:addTaskHuntingPoints(5) == 5 and not player:removeTaskHuntingPoints(900))
            assert(player:removeTaskHuntingPoints(2) and not pcall(player.addTaskHuntingPoints, player, -3))
            assert(player:getTaskHuntingPoints() % 3 == 0 and player:getTaskHuntingPoints() > 0)
            assert(type(player.setSomethingNobodyKnows) == 'nil')
            assert(player:say('hi', TALKTYPE_MONSTER_YELL) and player:say('hi', TALKTYPE_SAY, false, 0))
            assert(#Game.getSpectators(player:getPosition(), false, true) == 1)
            local tile = player:getTile()
            assert(not tile:hasFlag(bit.bor(TILESTATE_IMMOVABLEBLOCKSOLID, TILESTATE_FLOORCHANGE)))
            player:sendCancelMessage('done')
            return true
         end
         word:separator(' ')
         word:groupType('normal')
         word:register()",
    ));
    assert_eq!((report.ready, report.waiting), (2, vec![]));
    for (answer, health) in [(1, 60), (2, 50), (3, 40)] {
        game.world.borrow_mut().set_health(game.player, 100);
        assert!(game.engine.say(game.player, &format!("!wound {answer}"), 0));
        assert_eq!(game.told().last().unwrap(), "done");
        let world = game.world.borrow();
        assert_eq!(world.creature(game.player).unwrap().health(), health);
    }
}

#[test]
fn the_staff_gives_rewards_charms_and_skulls() {
    let game = game();
    game.load(&canary(
        "gifts",
        r#"
        local command = TalkAction("!gifts")
        function command.onSay(player)
            local bag = player:getReward(os.time(), true)
            assert(player:addItemBatchToPaginedContainer(bag, 3031, 250) == 250)
            assert(player:addItemBatchToPaginedContainer(bag, 65000, 1) == 0)
            assert(not pcall(player.addItemBatchToPaginedContainer, player, nil, 103, 1))
            assert(player:setSkull(SKULL_RED) and player:getSkull() == SKULL_RED)
            assert(player:setSkullTime(60))
            assert(not player:setSkull(SKULL_ORANGE) and player:setSkull(SKULL_NONE))
            player:unlockAllCharmRunes()
            player:resetCharmsBestiary()
            player:sendTextMessage(MESSAGE_LOOK, "all done")
            return true
        end
        command:groupType("normal")
        command:register()
        "#,
    ));
    game.world.borrow_mut().equip(game.player, Vec::new());
    let _ = game.engine.say(game.player, "!gifts", game.now);
    assert_eq!(game.told().last().unwrap(), "all done");
    assert_eq!(game.world.borrow().rewards(game.player), 1);
}

#[test]
fn what_drains_mana_is_told_apart() {
    let game = game();
    game.load(&canary(
        "drains",
        r#"
        local mana, health = CreatureEvent("Mana"), CreatureEvent("Health")
        function mana.onManaChange(creature, by, one, kind, two, other)
            return one * 2, kind, two, other
        end
        function health.onHealthChange(creature, by, one, kind, two, other)
            return one * 3, kind, two, other
        end
        mana:register()
        health:register()
        local word = TalkAction("!drain")
        function word.onSay(player)
            player:registerEvent("Mana")
            player:registerEvent("Health")
            player:setMaxMana(100)
            player:addMana(100)
            doTargetCombatMana(0, player, -5, -5)
            return true
        end
        word:groupType("normal")
        word:register()
        "#,
    ));
    let health = game.world.borrow().creature(game.player).unwrap().health();
    assert!(game.engine.say(game.player, "!drain", 0));
    let world = game.world.borrow();
    let hurt = world.creature(game.player).unwrap();
    assert_eq!((hurt.player().unwrap().mana, hurt.health()), (90, health));
}

#[test]
fn the_staff_hides_silences_and_closes_the_world() {
    let game = game();
    let id = game.player;
    let mut folders = canary(
        "staff",
        r#"
        local command = TalkAction("!staff")
        function command.onSay(player)
            assert(player:setGhostMode(true) and player:isInGhostMode())
            player:setGhostMode(false)
            assert(not player:isInGhostMode())
            assert(player:getIp() == 0 and Game.convertIpToString(0) == "none")
            assert(Game.getGameState() == GAME_STATE_NORMAL)
            Game.setGameState(GAME_STATE_CLOSED)
            assert(Game.getGameState() == GAME_STATE_CLOSED)
            Game.setGameState(GAME_STATE_NORMAL)
            saveServer()
            assert(cleanMap() == 0)
            player:sendTextMessage(MESSAGE_LOOK, "all done")
            return true
        end
        command:groupType("gamemaster")
        command:register()
        "#,
    );
    folders.own = common::own_scripts();
    game.load(&folders);
    let set_rank = |rank| {
        let mut world = game.world.borrow_mut();
        let player = world.creature_mut(id).and_then(Creature::player_mut);
        player.unwrap().rank = rank;
    };
    let silent = || game.world.borrow().silent_for(id, Silence::Everywhere);
    assert!(!game.engine.say(id, "/mute Tester, 5", game.now));
    set_rank(4);
    assert!(game.engine.say(id, "/mute Tester, 5", game.now));
    assert_eq!(game.told(), ["You cannot mute someone of the staff."]);
    assert_eq!(silent(), 0);
    let _ = game.engine.say(id, "!staff", game.now);
    assert_eq!(game.told(), ["all done"]);
}
