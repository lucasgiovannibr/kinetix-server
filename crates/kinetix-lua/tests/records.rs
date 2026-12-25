// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts of Canary kept in its database, now with the values of the
//! world. Needs the folder of Canary, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use std::{env, fs, fs::File, path::PathBuf};

use common::Game;
use kinetix_core::Position;
use kinetix_data::{items::ItemTypes, map::BaseMap};
use kinetix_game::{Creature, CreatureId, CreatureKind, GameEvent, Player, World};
use kinetix_lua::{Folders, Report};

const FIRST: Position = Position::new(34_330, 32_360, 10);
const SECOND: Position = Position::new(34_329, 32_360, 10);

fn start() -> (Game, Report) {
    start_with(false)
}

fn start_with(festivals: bool) -> (Game, Report) {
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
        festivals,
    };
    let report = game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    let player = game.player;
    enter(&mut game, player);
    (game, report)
}

fn enter(game: &mut Game, id: CreatureId) {
    game.world.borrow_mut().equip(id, Vec::new());
    assert!(game.engine.login(id, game.now));
    game.wait(3_000);
}

/// Someone else, called Friend, whose character is number 8.
fn friend(game: &mut Game) -> CreatureId {
    let mut player = Player::default();
    player.character = 8;
    player.rank = 1;
    player.level = 300;
    let mut creature = Creature::new("Friend", SECOND, 100);
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = game.world.borrow_mut().add_creature(creature);
    enter(game, id);
    id
}

/// Runs a script that has `me` and `friend`, and checks what it asserts.
fn check(game: &Game, source: &str) {
    let source = format!("local me, friend = Player('Tester'), Player('Friend')\n{source}");
    game.engine.run_old("test", &source).unwrap();
    game.engine.settle(game.now);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn what_read_the_database_is_ready() {
    let (_, report) = start();
    for file in [
        "systems/tibiadrome.lua",
        "systems/concoctions.lua",
        "npc/inigo.lua",
        "npc/lynda.lua",
        "title_rules.lua",
        "tibia_anniversary.lua",
        "cyclopedia_map_raids.lua",
        "improved_respawn.lua",
    ] {
        let waiting: Vec<_> = report
            .waiting
            .iter()
            .filter(|it| it.replace('\\', "/").contains(file))
            .collect();
        assert!(waiting.is_empty(), "{waiting:?}");
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_rotation_of_the_tibiadrome_ends_once_for_each_one() {
    let (mut game, _) = start();
    friend(&mut game);
    let score = "local function score(guid, rota, level, exp, at)
        return db.asyncQuery(string.format('INSERT INTO `tibiadrome_scores` (`player_id`) VALUES (%d, %d, %d, %d, %d) ON DUPLICATE KEY UPDATE `x` = 1', guid, rota, level, exp, at))
    end\n";
    check(
        &game,
        &format!(
            "{score}
            local rota = Tibiadrome.currentRota()
            assert(score(7, rota, 10, 500, 1))
            assert(score(8, rota, 10, 400, 2))
            local top = Tibiadrome.topOfRota(rota, 20)
            assert(#top == 2 and top[1].name == 'Friend' and top[2].name == 'Tester')
            assert(score(7, rota, 12, 900, 3))
            top = Tibiadrome.topOfRota(rota, 1)
            assert(#top == 1 and top[1].name == 'Tester' and top[1].level == 12)
            local before = Tibiadrome.getPoints(me)
            Tibiadrome.closeRota(rota)
            assert(Tibiadrome.getPoints(me) == before + 12 * Tibiadrome.POINTS_PER_LEVEL)
            Tibiadrome.claimRewards(me)
            Tibiadrome.claimRewards(me)
            assert(Tibiadrome.getPoints(me) == before + 12 * Tibiadrome.POINTS_PER_LEVEL)
            assert(Tibiadrome.getPoints(friend) == 10 * Tibiadrome.POINTS_PER_LEVEL)"
        ),
    );
    let told = game.told();
    let won = "You ranked 1 and received";
    assert!(told.iter().any(|it| it.contains(won)), "{told:?}");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn weddings_and_accounts_are_remembered() {
    let (mut game, _) = start();
    let other = friend(&mut game);
    check(
        &game,
        "assert(getPlayerMarriageStatus(7) == 0 and getPlayerSpouse(7) == -1)
        assert(getPlayerGUIDByName('Nobody Here') == 0)
        local candidate = getPlayerGUIDByName('friend')
        assert(candidate == 8)
        for one, two in pairs({ [7] = 8, [8] = 7 }) do
            setPlayerMarriageStatus(one, MARRIED_STATUS)
            setPlayerSpouse(one, two)
        end
        assert(not me:getAccountStorage(Storage.Dawnport.Mainland, true))
        me:setStorageValue(Storage.Dawnport.Mainland, 1)
        assert(me:getAccountStorage(Storage.Dawnport.Mainland, true) == 1)",
    );
    game.world.borrow_mut().remove_creature(other);
    check(
        &game,
        "assert(friend == nil)
        assert(getPlayerSpouse(7) == 8 and getPlayerNameById(8) == 'Friend')
        assert(getPlayerGUIDByName('Friend') == 8)
        setPlayerMarriageStatus(8, 0)
        setPlayerSpouse(8, -1)
        assert(getPlayerSpouse(8) == -1 and getPlayerNameById(8) == 'someone')",
    );
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_memorial_shows_who_has_each_part() {
    let (mut game, _) = start();
    game.events();
    check(
        &game,
        "me:setStorageValue(Storage.Quest.U12_15.GoldenOutfits, 2)
        local item = Game.createItem(31518, 1, me:getPosition())
        assert(item)",
    );
    game.use_at(FIRST, 31_518, kinetix_game::UseOn::Itself { window: 1 });
    let sent = game.events().into_iter().find_map(|event| match event {
        GameEvent::Sent { message, .. } if message[0] == 0xB0 => Some(message),
        _ => None,
    });
    let sent = sent.unwrap();
    // Three prices, then no armor, one helmet, no boots.
    let mut golden = vec![0, 0, 1, 0, 6, 0];
    golden.extend(b"Tester");
    golden.extend([0, 0]);
    assert_eq!(sent[13..13 + golden.len()], golden);
    assert_eq!(sent.len(), 13 + golden.len() + 12 + 6);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_concoction_works_and_wears_off() {
    let (mut game, _) = start();
    let other = friend(&mut game);
    // One against fire, one that amplifies it and one for the bestiary.
    for item in [36_729, 36_736, 36_728] {
        check(
            &game,
            &format!("assert(Game.createItem({item}, 1, me:getPosition()))"),
        );
        game.use_at(FIRST, item, kinetix_game::UseOn::Itself { window: 1 });
    }
    let active = |game: &Game| {
        let world = game.world.borrow();
        let player = world.creature(game.player).unwrap().player().unwrap();
        let mut items: Vec<_> = player.concoctions().iter().map(|it| it.0).collect();
        items.sort_unstable();
        items
    };
    assert_eq!(active(&game), [36_728, 36_729, 36_736]);
    // What each one loses to fifty of fire, from nobody and from the other.
    let strike_once = |game: &Game| {
        check(
            game,
            "me:addHealth(me:getMaxHealth())
            friend:addHealth(friend:getMaxHealth())
            doTargetCombatHealth(0, me, COMBAT_FIREDAMAGE, -50, -50, CONST_ME_NONE)
            doTargetCombatHealth(me, friend, COMBAT_FIREDAMAGE, -50, -50, CONST_ME_NONE)",
        );
        let world = game.world.borrow();
        [game.player, other].map(|id| {
            let creature = world.creature(id).unwrap();
            creature.max_health() - creature.health()
        })
    };
    // The least of some, as any of them may be a critical hit.
    let strike = |game: &Game| {
        let hits = [(); 4].map(|()| strike_once(game));
        [0, 1].map(|who| hits.iter().map(|hit| hit[who]).min().unwrap())
    };
    // Half between players, and eight in a hundred less or more.
    assert_eq!(strike(&game), [46, 27]);
    // Leaving half way through a minute does not give that half back.
    game.live(30_000);
    game.engine.logout(game.player, game.now);
    check(
        &game,
        "for _, id in ipairs({ 36729, 36736, 36728 }) do
            local left = Concoction.find(id):timeLeft(me)
            assert(left >= 3565 and left <= 3570, left)
        end",
    );
    // Until it is over.
    check(
        &game,
        "for _, id in pairs(Concoction.Ids) do
            Concoction.find(id):tick(me, 24 * 60 * 60)
        end",
    );
    assert!(active(&game).is_empty());
    assert_eq!(strike(&game), [50, 25]);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_map_knows_which_monsters_live_in_each_part() {
    let (game, _) = start();
    // Three of one kind and a single one of another, near Thais.
    let spawn = |name: &str, x, seconds| kinetix_data::spawns::Spawn {
        name: name.into(),
        position: Position::new(x, 32_360, 10),
        seconds,
    };
    let spawns = [
        spawn("Rat", 34_330, 90),
        spawn("Rat", 34_329, 60),
        spawn("Rat", 34_328, 30),
        spawn("Rotworm", 34_330, 60),
    ];
    assert_eq!(game.world.borrow_mut().populate(&spawns).0, 4);
    check(
        &game,
        "assert(#Game.getMonsterSpawns() == 4)
        CyclopediaMap.subareaAt = function() return 1 end
        local lives = {}
        for _, it in ipairs(CyclopediaMap.getSubareaCreatures()[1]) do lives[it.race] = it.occurrence end
        assert(lives[MonsterType('Rat'):raceId()] == CyclopediaMap.OCCURRENCE_COMMON)
        assert(lives[MonsterType('Rotworm'):raceId()] == CyclopediaMap.OCCURRENCE_RARE)
        assert(#Game.getMonsterSpawns() == 4)",
    );
}

#[test]
#[ignore = "needs the folder of Canary"]
fn wealth_duplex_brings_the_loot_of_a_monster_twice() {
    let (mut game, _) = start();
    check(&game, "assert(Game.createItem(36727, 1, me:getPosition()))");
    game.use_at(FIRST, 36_727, kinetix_game::UseOn::Itself { window: 1 });
    game.events();
    check(
        &game,
        "me:setStamina(2400)
        local dragon = Game.createMonster('Dragon', me:getPosition(), true, true)
        doTargetCombatHealth(me, dragon, COMBAT_HOLYDAMAGE, -90000, -90000, CONST_ME_NONE)",
    );
    game.live(100);
    let told = game.told();
    let extra = "active wealth duplex";
    assert!(told.iter().any(|it| it.contains(extra)), "{told:?}");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_party_of_the_anniversary_teaches_more_while_it_lasts() {
    let (game, _) = start();
    let rate = |game: &Game| game.world.borrow().experience_rates(game.player).0;
    assert_eq!(rate(&game), 100);
    check(&game, "assert(TibiaAnniversary.startParty())");
    assert_eq!(rate(&game), 115);
    check(&game, "TibiaAnniversary.stopParty()");
    assert_eq!(rate(&game), 100);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn events_of_the_year_begin_and_end_at_their_hour() {
    let (game, _) = start_with(true);
    let at = |date: &str| {
        let source = format!("EventsScheduler.look(os.time({{ {date} }}))");
        check(&game, &source);
        let world = game.world.borrow();
        let now = world.festivity();
        let rate = world.experience_rates(game.player).0;
        (rate, now.skill, now.loot, now.births)
    };
    assert_eq!(
        at("year = 2026, month = 12, day = 5, hour = 12"),
        (100, 100, 100, 200)
    );
    assert_eq!(
        at("year = 2026, month = 12, day = 7, hour = 6, min = 1"),
        (100, 100, 100, 100)
    );
    assert_eq!(
        at("year = 2026, month = 12, day = 20, hour = 12"),
        (100, 100, 200, 100)
    );
    assert_eq!(
        at("year = 2026, month = 12, day = 24, hour = 12"),
        (200, 200, 100, 100)
    );
    let source = "assert(EventsScheduler.getEventSExp() == 200 and SCHEDULE_SKILL_RATE == 200)";
    check(&game, source);
    // The party of the anniversary counts on top of the event, and only for as
    // long as it lasts.
    check(&game, "assert(TibiaAnniversary.startParty())");
    assert_eq!(at("year = 2026, month = 12, day = 24, hour = 12").0, 230);
    assert_eq!(at("year = 2026, month = 12, day = 29, hour = 12").0, 115);
    check(&game, "TibiaAnniversary.stopParty()");
    let quiet = "year = 2026, month = 12, day = 29, hour = 13";
    assert_eq!(at(quiet), (100, 100, 100, 100));
    at("year = 2027, month = 1, day = 9, hour = 12");
    check(&game, "assert(Game.getBossCooldownTime(100) == 50)");
    at("year = 2027, month = 1, day = 30, hour = 12");
    check(
        &game,
        "assert(Game.getBossCooldownTime(100) == 100)
        assert(KV.scoped('eventscheduler'):get('fast-exercise') == true)",
    );
    at("year = 2027, month = 1, day = 16, hour = 12");
    assert_eq!(game.world.borrow().festivity().forge, 20);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn what_only_some_classes_had_is_in_all_of_them() {
    let (game, _) = start();
    check(
        &game,
        "assert(CreatureIconQuests_YellowShield == 7 and CreatureIconModifications_Fiendish == 5)
        assert(GlobalStorage.HeroRathleton.AccessTeleport2 == Storage.HeroRathleton.AccessTeleport2)
        assert(Storage.HeroRathleton.FastWay == GlobalStorage.HeroRathleton.FastWay)
        assert(Storage.TheIceIslands.Questline == Storage.Quest.U8_0.TheIceIslands.Questline)
        assert(Storage.OutfitQuest.GoldenOutfit == Storage.Quest.U12_15.GoldenOutfits)
        assert(GlobalStorage.FerumbrasAscendant.Habitats.Ice > 0)
        me:setStorageValue(Storage.Quest.U9_60.BigfootsBurden.NeedsBeer, 1)
        assert(me:getStorageValue(Storage.Quest.U9_60.BigfootsBurden.NeedsBeer) == 1)
        assert(MonsterType('Izcandar the Banished'):bossRace() == 'Nemesis')
        assert(MonsterType('Rat'):bossRace() == nil)
        assert(me:getGroup():getMaxDepotItems() == 0)
        assert(not me:hasFlag(PlayerFlag_CanSummonAll) and not me:hasGroupFlag(CannotBeAttacked))
        assert(Group(6):hasFlag(PlayerFlag_CanSummonAll) and Group(4):hasFlag(PlayerFlag_NotGenerateLoot))
        assert(not Group(5):hasFlag(PlayerFlag_NotGenerateLoot) and Group(4):hasFlag(CannotBeAttacked))
        assert(me:sendSingleSoundEffect(1) and me:sendDoubleSoundEffect(1, 2))
        local near = me:getPosition()
        local beast = Game.createMonster('Rat', near, true, true)
        local before = beast:getDefense()
        beast:addDefense(4)
        assert(beast:getDefense() == before + 4)
        beast:remove()
        local apple = me:addItem(3585, 2)
        assert(apple:getPluralName() == ItemType(3585):getPluralName())",
    );
}

#[test]
#[ignore = "needs the folder of Canary"]
fn quests_are_found_by_what_they_keep() {
    let (game, _) = start();
    // Every storage of every quest, and as many that no quest has, against a
    // look through all of them.
    check(
        &game,
        "local function starts(key, value)
            for _, quest in pairs(Quests) do
                if quest.startStorageId == key and quest.startStorageValue == value then
                    return true
                end
                for _, mission in ipairs(quest.missions or {}) do
                    if mission.storageId == key and value >= mission.startValue and value <= mission.endValue then
                        return true
                    end
                end
            end
            return false
        end
        local all, count = Quests, 0
        for _, quest in pairs(Quests) do
            local keys = { quest.startStorageId }
            for _, mission in ipairs(quest.missions or {}) do
                keys[#keys + 1] = mission.storageId
            end
            for _, key in ipairs(keys) do
                -- One quest of Canary has a whole group of storages there.
                if type(key) ~= 'number' then break end
                count = count + 1
                assert(Game.isQuestStorageKey(key), 'no quest for ' .. tostring(key) .. ' of ' .. quest.name)
                assert(not Game.isQuestStorageKey(key + 0.5), 'half of ' .. key)
                for value = 0, 3 do
                    local found = Game.isQuestStorage(key, value, 0) and true or false
                    assert(found == starts(key, value), key .. ' at ' .. value)
                end
            end
        end
        assert(count > 100 and Quests == all)
        Game.addQuest({ name = 'New One', startStorageId = 987654, startStorageValue = 1, missions = {} })
        assert(Game.isQuestStorage(987654, 1, -1) and Quests == all)
        me:setStorageValue(987654, 1)
        assert(Quests == all)",
    );
    let told = game.told();
    let updated = "Your questlog has been updated.";
    assert!(told.iter().any(|it| it.contains(updated)), "{told:?}");
}
