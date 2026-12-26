// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Loads and saves on a real server, in databases created for the test and
//! removed at the end:
//! `KINETIX_TEST_DATABASE=mysql://user:password@host cargo test -p kinetix-db -- --ignored`
#![allow(clippy::unwrap_used, clippy::indexing_slicing, clippy::panic)]

use std::{env, sync::Arc};

use kinetix_core::{
    Attribute, Attributes, CoinPayment, CoinTrade, Coins, Data, DealEnd, GuildChange, HouseOffer,
    HouseState, ItemPlace, MarketChanges, MarketDeal, MarketOffer, OfferKey, Position, Price,
    Sibling, StoredItem, Tenant,
};
use kinetix_db::{
    Answer, Bill, Character, CharacterSave, Charge, Database, Deed, Delivery, Gift, GiftAnswer,
    Goods, LoadError, LoginError, Measure, News, Notice, OpenError, Opened, Openness, Pass, Report,
    Save, Skill, Storage, StorageError, StoredExiva, StoredFall, StoredGem, StoredHunt, StoredPerk,
    StoredPrey, StoredWeapon, StoredWheel,
};
use sqlx::{AssertSqlSafe, MySqlPool, mysql::MySqlConnectOptions};

const NOW: i64 = 1_800_000_000;
const TOKEN: &str = "kinetix-automatic-test";
const WORLD: u32 = 1;

fn hunt(race: u16, kills: u32, tracked: bool, mastered: bool) -> StoredHunt {
    StoredHunt {
        race,
        kills,
        tracked,
        mastered,
        warden: false,
    }
}

/// The same, with a warden defeated.
fn warden(hunt: StoredHunt) -> StoredHunt {
    StoredHunt {
        warden: true,
        ..hunt
    }
}

/// The tables of the website this crate reads, with the columns it uses.
const WEBSITE: &str = "
CREATE TABLE accounts (id INT AUTO_INCREMENT PRIMARY KEY, lastday INT UNSIGNED NOT NULL, type TINYINT UNSIGNED NOT NULL DEFAULT 1,
  coins INT UNSIGNED NOT NULL DEFAULT 0, coins_transferable INT UNSIGNED NOT NULL DEFAULT 0, coins_reserved INT UNSIGNED NOT NULL DEFAULT 0,
  premdays INT NOT NULL DEFAULT 0, premdays_purchased INT NOT NULL DEFAULT 0,
  creation INT UNSIGNED NOT NULL DEFAULT 0);
CREATE TABLE store_history (id INT AUTO_INCREMENT PRIMARY KEY, account_id INT UNSIGNED NOT NULL, mode SMALLINT NOT NULL DEFAULT 0,
  description VARCHAR(3500) NOT NULL, coin_type TINYINT(1) NOT NULL DEFAULT 0, coin_amount INT NOT NULL, time BIGINT UNSIGNED NOT NULL,
  timestamp INT NOT NULL DEFAULT 0, coins INT NOT NULL DEFAULT 0);
CREATE TABLE account_sessions (id VARCHAR(191) PRIMARY KEY, account_id INT UNSIGNED, expires BIGINT UNSIGNED);
CREATE TABLE account_bans (account_id INT PRIMARY KEY, reason VARCHAR(255), expires_at BIGINT);
CREATE TABLE player_namelocks (player_id INT PRIMARY KEY);
CREATE TABLE character_options (player_id INT UNSIGNED PRIMARY KEY, account_id INT UNSIGNED NOT NULL,
  hidden TINYINT(1) NOT NULL DEFAULT 0, main TINYINT(1) NOT NULL DEFAULT 0,
  hide_account TINYINT(1) NOT NULL DEFAULT 0);
CREATE TABLE players (id INT PRIMARY KEY, account_id INT, name VARCHAR(255), deletion BIGINT DEFAULT 0,
  sex INT DEFAULT 1, vocation INT DEFAULT 4, experience BIGINT UNSIGNED DEFAULT 4200, health INT DEFAULT 185,
  mana INT DEFAULT 90, soul INT UNSIGNED DEFAULT 100, looktype INT DEFAULT 131, lookhead INT DEFAULT 1,
  lookbody INT DEFAULT 2, looklegs INT DEFAULT 3, lookfeet INT DEFAULT 4, lookaddons INT DEFAULT 0,
  posx INT DEFAULT 32369, posy INT DEFAULT 32241, posz INT DEFAULT 7, town_id INT DEFAULT 8,
  stamina SMALLINT UNSIGNED DEFAULT 2520, offlinetraining_time SMALLINT UNSIGNED DEFAULT 43200,
  maglevel INT DEFAULT 5, manaspent BIGINT UNSIGNED DEFAULT 0,
  skill_fist INT UNSIGNED DEFAULT 10, skill_fist_tries BIGINT UNSIGNED DEFAULT 0,
  skill_club INT UNSIGNED DEFAULT 10, skill_club_tries BIGINT UNSIGNED DEFAULT 0,
  skill_sword INT UNSIGNED DEFAULT 80, skill_sword_tries BIGINT UNSIGNED DEFAULT 7,
  skill_axe INT UNSIGNED DEFAULT 10, skill_axe_tries BIGINT UNSIGNED DEFAULT 0,
  skill_dist INT UNSIGNED DEFAULT 10, skill_dist_tries BIGINT UNSIGNED DEFAULT 0,
  skill_shielding INT UNSIGNED DEFAULT 10, skill_shielding_tries BIGINT UNSIGNED DEFAULT 0,
  skill_fishing INT UNSIGNED DEFAULT 12, skill_fishing_tries BIGINT UNSIGNED DEFAULT 0,
  balance BIGINT UNSIGNED DEFAULT 7, lastlogin BIGINT UNSIGNED DEFAULT 1700000000, lastlogout BIGINT UNSIGNED DEFAULT 1700000100,
  skull TINYINT DEFAULT 4, skulltime BIGINT DEFAULT 1900000000,
  blessings1 TINYINT DEFAULT 1, blessings2 TINYINT DEFAULT 0, blessings3 TINYINT DEFAULT 2, blessings4 TINYINT DEFAULT 0,
  blessings5 TINYINT DEFAULT 0, blessings6 TINYINT DEFAULT 0, blessings7 TINYINT DEFAULT 0, blessings8 TINYINT DEFAULT 1);
ALTER TABLE players ADD COLUMN group_id INT NOT NULL DEFAULT 1, ADD COLUMN quickloot_fallback TINYINT(1) DEFAULT 1;
CREATE TABLE player_deaths (player_id INT, time BIGINT UNSIGNED, level INT, killed_by VARCHAR(255), is_player TINYINT(1),
  mostdamage_by VARCHAR(100), mostdamage_is_player TINYINT(1), unjustified TINYINT(1), mostdamage_unjustified TINYINT(1));
INSERT INTO player_deaths VALUES (1, UNIX_TIMESTAMP() - 60, 40, 'a rat', 0, 'Beto', 1, 0, 1),
  (1, 5, 8, 'a troll', 0, 'a troll', 0, 0, 0), (2, UNIX_TIMESTAMP() - 90, 50, 'Ana', 1, 'Ana', 1, 1, 1);
CREATE TABLE account_viplist (account_id INT, player_id INT, description VARCHAR(128), icon TINYINT UNSIGNED, notify TINYINT(1));
CREATE TABLE account_vipgroups (id INT, account_id INT, name VARCHAR(128), customizable TINYINT(1));
CREATE TABLE account_vipgrouplist (account_id INT, player_id INT, vipgroup_id INT);
INSERT INTO account_viplist VALUES (1, 2, 'owes me', 3, 1);
CREATE TABLE player_kills (player_id INT, time BIGINT UNSIGNED, target INT, unavenged TINYINT DEFAULT 0);
INSERT INTO player_kills (player_id, time, target) VALUES (1, 1799999000, 2), (1, 1799999000, 3);
CREATE TABLE player_items (player_id INT, pid INT, sid INT, itemtype INT, count INT, attributes BLOB NOT NULL,
  PRIMARY KEY (player_id, pid, sid));
CREATE TABLE player_depotitems LIKE player_items;
CREATE TABLE player_inboxitems LIKE player_items;
CREATE TABLE player_rewards LIKE player_items;
CREATE TABLE player_stash (player_id INT, item_id INT, item_count INT, PRIMARY KEY (player_id, item_id));
INSERT INTO player_stash VALUES (1, 3031, 70000), (1, 236, 3);
INSERT INTO player_depotitems VALUES (1, 4, 101, 2853, 1, ''), (1, 101, 102, 3031, 7, X'0F07'), (1, 0, 103, 3265, 1, '');
INSERT INTO player_inboxitems VALUES (1, 0, 101, 3504, 1, ''),
  (1, 0, 102, 29432, 1, X'2501000000000000000800486972656C696E67020700000000000000');
CREATE TABLE player_hirelings (id INT PRIMARY KEY, player_id INT, name VARCHAR(255), active TINYINT UNSIGNED, sex TINYINT UNSIGNED,
  posx INT, posy INT, posz INT, lookbody INT, lookfeet INT, lookhead INT, looklegs INT, looktype INT);
-- One in its lamp, one that was out, and one of somebody else.
INSERT INTO player_hirelings VALUES (7, 1, 'Rosa', 0, 2, 0, 0, 0, 2, 4, 1, 3, 1125), (8, 1, 'Otto', 1, 1, 9, 9, 7, 0, 0, 0, 0, 136),
  (9, 2, 'Ivo', 1, 1, 0, 0, 0, 0, 0, 0, 0, 1108);
CREATE TABLE player_storage (player_id INT, `key` INT UNSIGNED, value INT, PRIMARY KEY (player_id, `key`));
CREATE TABLE global_storage (`key` VARCHAR(32), value TEXT);
CREATE TABLE kv_store (key_name VARCHAR(191) PRIMARY KEY, timestamp BIGINT, value LONGBLOB);
CREATE TABLE player_charms (player_id INT, max_charm_points SMALLINT, max_minor_charm_echoes SMALLINT,
  charm_expansion BOOLEAN, charms BLOB, `tracker list` BLOB);
ALTER TABLE players ADD COLUMN prey_wildcard BIGINT NOT NULL DEFAULT 7,
  ADD COLUMN task_points BIGINT NOT NULL DEFAULT 0,
  ADD COLUMN forge_dusts BIGINT NOT NULL DEFAULT 90, ADD COLUMN forge_dust_level BIGINT NOT NULL DEFAULT 121,
  ADD COLUMN animus_mastery MEDIUMBLOB DEFAULT NULL;
CREATE TABLE player_prey (player_id INT, slot TINYINT(1), state TINYINT(1), raceid VARCHAR(250), `option` TINYINT(1),
  bonus_type TINYINT(1), bonus_rarity TINYINT(1), bonus_percentage VARCHAR(250), bonus_time VARCHAR(250), free_reroll BIGINT, monster_list BLOB);
INSERT INTO player_prey VALUES (1, 0, 2, '21', 1, 2, 9, '37', '3600', 1795943100000, NULL), (1, 2, 3, '0', 0, 4, 1, '5', '0', 0, X'15001600');
CREATE TABLE player_bosstiary (player_id INT, bossIdSlotOne INT, bossIdSlotTwo INT, removeTimes INT, tracker BLOB);
INSERT INTO player_bosstiary VALUES (1, 300, 0, 3, X'2C01');
INSERT INTO player_charms VALUES (1, 900, 250, TRUE, X'150002000000000000', X'1500FF00');
INSERT INTO player_storage VALUES (1, 61305021, 40), (1, 61305300, 7), (1, 30001, 2), (2, 30001, -1), (1, 10001001, 8585219), (1, 10002001, 5);
INSERT INTO global_storage VALUES ('14110', '1795943100');
INSERT INTO kv_store VALUES ('player.1.boss.cooldown', 0, X'109601'), ('player.10.boss.cooldown', 0, X'1001'),
  ('raids.rats.done', 0, X'3001'), ('migrations.old', 0, X'3001');
CREATE TABLE guilds (id INT PRIMARY KEY, name VARCHAR(255), creationdata INT, motd VARCHAR(255), balance BIGINT UNSIGNED);
CREATE TABLE guild_ranks (id INT PRIMARY KEY, guild_id INT, name VARCHAR(255), level INT);
CREATE TABLE guild_membership (player_id INT PRIMARY KEY, guild_id INT, rank_id INT, nick VARCHAR(15));
CREATE TABLE guild_invites (player_id INT, guild_id INT);
CREATE TABLE guild_wars (id INT PRIMARY KEY, guild1 INT, guild2 INT, status TINYINT UNSIGNED, started BIGINT, ended BIGINT,
  frags_limit SMALLINT UNSIGNED);
CREATE TABLE guildwar_kills (killer VARCHAR(50), target VARCHAR(50), killerguild INT, warid INT, time BIGINT);
INSERT INTO guilds VALUES (1, 'Knights', 1700000000, 'Hail!', 900), (2, 'Mages', 1700000000, '', 0);
INSERT INTO guild_ranks VALUES (1, 1, 'Boss', 3), (2, 1, 'Second', 2), (3, 1, 'Member', 1), (4, 2, 'Member', 1);
INSERT INTO guild_membership VALUES (1, 1, 1, 'Chief'), (2, 2, 4, ''), (6, 1, 3, '');
INSERT INTO guild_invites VALUES (5, 1);
INSERT INTO guild_wars VALUES (1, 1, 2, 1, 1700000000, 0, 2), (2, 2, 1, 4, 1600000000, 1600000100, 9);
INSERT INTO guildwar_kills VALUES ('Ana', 'Beto', 1, 1, 1700000500), ('Beto', 'Ana', 2, 2, 1600000050);
CREATE TABLE houses (id INT PRIMARY KEY, owner INT, paid INT UNSIGNED DEFAULT 0, warnings INT DEFAULT 0, guildid INT,
  bidder INT DEFAULT 0, highest_bid BIGINT UNSIGNED DEFAULT 0, internal_bid BIGINT UNSIGNED DEFAULT 0,
  bid_end_date INT DEFAULT 0, state SMALLINT UNSIGNED DEFAULT 0, transfer_status TINYINT(1) DEFAULT 0, bid_guild INT UNSIGNED DEFAULT 0);
CREATE TABLE house_lists (house_id INT, listid INT, version BIGINT DEFAULT 0, list TEXT, PRIMARY KEY (house_id, listid));
CREATE TABLE tile_store (house_id INT, data LONGBLOB);
INSERT INTO houses (id, owner, paid, state) VALUES (1, 5, 1900000000, 2);
INSERT INTO houses (id, owner, bidder, highest_bid, internal_bid, bid_end_date) VALUES (2, 0, 6, 50, 200, 1800009999);
INSERT INTO houses (id, owner) VALUES (3, 99), (4, 0);
INSERT INTO house_lists (house_id, listid, list) VALUES (1, 256, 'Beto'), (1, 257, 'Davi'), (1, 2, 'Ana'), (4, 256, 'x');
-- A bag with 5 coins under a sword, and one coin in a house of nobody.
INSERT INTO tile_store VALUES (1, X'0A0014000702000000C00C00260B1701000000D70B0F050000'), (4, X'0A0014000701000000D70B0F0500');
CREATE TABLE market_offers (id INT AUTO_INCREMENT PRIMARY KEY, player_id INT, sale TINYINT(1), itemtype INT UNSIGNED,
  amount SMALLINT UNSIGNED, created BIGINT UNSIGNED, anonymous TINYINT(1), price BIGINT UNSIGNED, tier TINYINT UNSIGNED);
CREATE TABLE market_history (id INT AUTO_INCREMENT PRIMARY KEY, player_id INT, sale TINYINT(1), itemtype INT UNSIGNED,
  amount SMALLINT UNSIGNED, price BIGINT UNSIGNED, expires_at BIGINT UNSIGNED, inserted BIGINT UNSIGNED,
  state TINYINT(1) UNSIGNED, tier TINYINT UNSIGNED);
INSERT INTO market_offers (player_id, sale, itemtype, amount, created, anonymous, price, tier) VALUES
  (5, 1, 3031, 50, 1800000000, 0, 5, 0), (6, 0, 3264, 1, 1800000000, 1, 999999999999, 2), (99, 1, 3031, 1, 1800000000, 0, 1, 0);
INSERT INTO market_history (player_id, sale, itemtype, amount, price, expires_at, inserted, state, tier) VALUES
  (1, 1, 3031, 9, 4, 0, UNIX_TIMESTAMP() - 60, 3, 0), (6, 0, 3031, 9, 4, 0, UNIX_TIMESTAMP() - 60, 255, 0),
  (1, 1, 3031, 9, 4, 0, 1000, 3, 0);
CREATE TABLE player_wheeldata (player_id INT PRIMARY KEY, slot BLOB NOT NULL);
INSERT INTO player_wheeldata VALUES (1, X'0F3200160A00010000');
INSERT INTO player_storage VALUES (1, 43200, 600);
INSERT INTO kv_store VALUES ('player.1.echo-wardens-defeated', 0, X'2A140A080A023231120230010A080A02333412023001'),
  ('player.1.wheel-of-destiny.scrolls.basic', 0, X'3001'),
  ('player.1.wheel-of-destiny.gems.initialGems', 0, X'3001'), ('player.1.wheel-of-destiny.gems.Lesser.31.grade', 0, X'1002'),
  ('player.1.wheel-of-destiny.gems.active.vessel1', 0, X'0A026232'),
  ('player.1.wheel-of-destiny.gems.revealed.b2', 0, X'2A7E0A0C0A047575696412040A0262320A0C0A066C6F636B6564120230010A0E0A08616666696E697479120210020A0D0A077175616C697479120210010A140A0E62617369634D6F64696669657231120210050A140A0E62617369634D6F64696669657232120210070A150A0F73757072656D654D6F64696669657212021009');
INSERT INTO kv_store VALUES ('player.1.weapon-proficiency.3264', 0, X'2A84020A120A0A657870657269656E636512041090BF050A0E0A086D61737465726564120230000A5F0A057065726B73125622540A282A260A0B0A05696E646578120210030A0A0A0474797065120210040A0B0A056C6576656C120210010A282A260A0B0A05696E646578120210010A0A0A0474797065120210040A0B0A056C6576656C120210000A7D0A06736861706564127322710A372A350A0B0A056C6576656C120210010A0B0A05696E646578120210030A0D0A066F7074696F6E1203109D020A0A0A0472616E6B120210040A362A340A0B0A056C6576656C120210020A0B0A05696E646578120210000A0C0A066F7074696F6E120210090A0A0A0472616E6B12021001'),
  ('player.1.weapon-proficiency.none', 0, X'1001');
CREATE TABLE player_spells (player_id INT, name VARCHAR(255));
INSERT INTO player_spells VALUES (1, 'Light Healing'), (1, 'light healing');
INSERT INTO accounts (id, lastday) VALUES (1, 1800086400), (2, 0);
INSERT INTO players (id, account_id, name) VALUES (1, 1, 'Ana'), (2, 2, 'Beto'), (3, 1, 'Orphan'), (4, 1, 'Broken'),
  (5, 1, 'Eva'), (6, 1, 'Davi');
UPDATE players SET animus_mastery = X'03007261740B00647261676F6E206C6F7264' WHERE id = 1;
INSERT INTO player_items VALUES
  (1, 3, 101, 2854, 1, X'240126000000802C00000080'), (1, 6, 102, 3264, 1, ''),
  (1, 101, 103, 3031, 100, X'0F64'), (1, 101, 104, 2853, 1, ''), (1, 104, 105, 35283, 1755, X'16DB06'),
  (5, 3, 101, 2854, 1, ''), (6, 3, 101, 2854, 1, ''), (6, 6, 102, 3264, 1, ''),
  (2, 3, 101, 2854, 1, ''),
  (3, 3, 101, 2854, 1, ''), (3, 150, 102, 3031, 5, X'0F05'),
  (4, 3, 101, 2854, 1, X'C8');
";

struct Fixture {
    game: MySqlPool,
    website: MySqlPool,
}

impl Fixture {
    async fn database(&self) -> Database {
        Database::from_pools(WORLD, self.game.clone(), self.website.clone())
            .await
            .unwrap()
    }

    async fn count(&self, sql: &'static str) -> i64 {
        sqlx::query_scalar(sql).fetch_one(&self.game).await.unwrap()
    }
}

/// Who starts from nothing has two empty databases, and the website may add
/// its tables to them before or after.
#[tokio::test]
#[ignore = "needs a real database"]
async fn a_server_starts_from_nothing() {
    let options: MySqlConnectOptions = env::var("KINETIX_TEST_DATABASE").unwrap().parse().unwrap();
    let server = MySqlPool::connect_with(options.clone()).await.unwrap();
    let names = ["new_game", "new_website"]
        .map(|kind| format!("kinetix_test_{kind}_{}", std::process::id()));
    for name in &names {
        let sql = format!("CREATE DATABASE {name}");
        let done = sqlx::query(AssertSqlSafe(sql)).execute(&server).await;
        done.unwrap();
    }
    let fixture = Arc::new(Fixture {
        game: MySqlPool::connect_lazy_with(options.clone().database(&names[0])),
        website: MySqlPool::connect_lazy_with(options.database(&names[1])),
    });
    let given = Arc::clone(&fixture);
    let result = tokio::spawn(async move { from_nothing(&given).await }).await;
    for name in &names {
        let sql = format!("DROP DATABASE {name}");
        let done = sqlx::query(AssertSqlSafe(sql)).execute(&server).await;
        done.unwrap();
    }
    result.unwrap();
}

async fn from_nothing(fixture: &Fixture) {
    let run = async |sql: &'static str| {
        let done = sqlx::raw_sql(sql).execute(&fixture.website).await;
        done.unwrap();
    };
    // A database of something else is left as it is.
    run("CREATE TABLE recipes (id INT)").await;
    let open =
        async || Database::from_pools(WORLD, fixture.game.clone(), fixture.website.clone()).await;
    assert!(matches!(open().await, Err(OpenError::NoAccounts)));
    let tables = async || -> i64 {
        let count =
            "SELECT COUNT(*) FROM information_schema.TABLES WHERE TABLE_SCHEMA = DATABASE()";
        let count = sqlx::query_scalar(count).fetch_one(&fixture.website);
        count.await.unwrap()
    };
    assert_eq!(tables().await, 1);
    run("DROP TABLE recipes").await;

    open().await.unwrap();
    assert_eq!(tables().await, 6);
    // As if the first start had been interrupted.
    run("DROP TABLE store_history").await;
    let database = open().await.unwrap();
    assert_eq!(tables().await, 6);

    run("INSERT INTO accounts (id, name, password) VALUES (1, 'ana', ''); \
         INSERT INTO players (id, account_id, name, conditions) VALUES (1, 1, 'Ana', ''), (2, 1, 'Bia', ''); \
         INSERT INTO account_sessions VALUES (SHA2('kinetix-automatic-test', 256), 1, 1900000000)")
    .await;
    let ana = database.authorize(TOKEN, "Ana", NOW).await.unwrap();
    let Opened { storage, task, .. } = Storage::start(database).await.unwrap();
    let ana = storage.load(ana).await.unwrap();
    assert_eq!((ana.progress.experience, ana.progress.health), (0, 150));
    assert_eq!((ana.items.len(), ana.progress.dust_limit), (0, 100));
    storage.save(together(vec![save_of(&ana, true)]));
    // What players chose on the website is not there to be read.
    assert_eq!(storage.siblings(1).await.unwrap().len(), 2);
    let by = (1, "Ana".to_owned());
    let found = storage.befriend(by, Deed::Search("Bia".into())).await;
    assert!(matches!(found.unwrap().news[0], News::Found(_)));
    drop(storage);
    task.await.unwrap().unwrap();

    // The tables of the old game, added empty by the website, change nothing.
    run("CREATE TABLE player_items (player_id INT)").await;
    let known = "SELECT COUNT(*) FROM world WHERE guilds_imported_at IS NOT NULL \
         AND data_imported_at IS NOT NULL AND houses_imported_at IS NOT NULL \
         AND market_imported_at IS NOT NULL";
    assert_eq!(fixture.count(known).await, 1);
    let Opened { storage, task, .. } = Storage::start(open().await.unwrap()).await.unwrap();
    drop(storage);
    task.await.unwrap().unwrap();
}

/// Creating tables is slow, so everything is tried on the same two databases,
/// removed at the end even if something fails.
#[tokio::test]
#[ignore = "needs a real database"]
async fn characters_are_kept_safe() {
    let options: MySqlConnectOptions = env::var("KINETIX_TEST_DATABASE").unwrap().parse().unwrap();
    let server = MySqlPool::connect_with(options.clone()).await.unwrap();
    let names =
        ["game", "website"].map(|kind| format!("kinetix_test_{kind}_{}", std::process::id()));
    for name in &names {
        let sql = format!("CREATE DATABASE {name}");
        sqlx::query(AssertSqlSafe(sql))
            .execute(&server)
            .await
            .unwrap();
    }
    let fixture = Arc::new(Fixture {
        game: MySqlPool::connect_lazy_with(options.clone().database(&names[0])),
        website: MySqlPool::connect_lazy_with(options.database(&names[1])),
    });
    let result = tokio::spawn(scenarios(Arc::clone(&fixture))).await;
    for name in &names {
        let sql = format!("DROP DATABASE {name}");
        sqlx::query(AssertSqlSafe(sql))
            .execute(&server)
            .await
            .unwrap();
    }
    result.unwrap();
}

async fn scenarios(fixture: Arc<Fixture>) {
    sqlx::raw_sql(WEBSITE)
        .execute(&fixture.website)
        .await
        .unwrap();
    what_is_not_understood_stays_in_the_old_database(&fixture).await;
    a_character_is_brought_over_once_and_then_saved(&fixture).await;
    an_exchange_is_saved_whole_and_a_duplicate_is_refused(&fixture).await;
    a_refused_save_does_not_harm_the_others_waiting(&fixture).await;
    what_was_refused_is_written_once_when_it_can(&fixture).await;
    what_scripts_keep_goes_with_the_items(&fixture).await;
    only_the_right_session_opens_the_character(&fixture).await;
    a_delivery_waits_for_who_is_away(&fixture).await;
    guilds_come_over_once_and_change_with_who_changes_them(&fixture).await;
    houses_are_kept_along_with_who_lives_there(&fixture).await;
    the_market_goes_along_with_who_deals(&fixture).await;
    reports_and_exiva_rules_are_kept(&fixture).await;
    coins_are_never_lost_nor_spent_twice(&fixture).await;
    what_the_website_keeps_is_sold_at_once(&fixture).await;
    an_account_has_one_main_character(&fixture).await;
    accounts_become_friends_and_part(&fixture).await;
    gifts_go_from_one_account_to_another(&fixture).await;
    coins_of_the_market_are_paid_once(&fixture).await;
    who_comes_back_is_welcomed_once(&fixture).await;
    a_crowd_comes_in_at_once(&fixture).await;
    only_the_latest_server_of_the_right_world_writes(&fixture).await;
}

fn pass(character: u32) -> Pass {
    Pass {
        character,
        account: if character == 2 { 2 } else { 1 },
        name: String::new(),
        premium_until: 0,
        rank: 1,
    }
}

fn save_of(character: &Character, leaving: bool) -> CharacterSave {
    CharacterSave {
        character: character.id,
        progress: character.progress.clone(),
        items: character.items.clone(),
        data: Vec::new(),
        purchases: Vec::new(),
        homecoming: None,
        leaving,
    }
}

fn together(characters: Vec<CharacterSave>) -> Save {
    Save {
        characters,
        ..Save::default()
    }
}

fn find(items: &[StoredItem], type_id: u16) -> &StoredItem {
    items.iter().find(|item| item.type_id == type_id).unwrap()
}

async fn a_character_is_brought_over_once_and_then_saved(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    let mut ana = storage.load(pass(1)).await.unwrap();
    assert_eq!(
        (ana.name.as_str(), ana.progress.experience, ana.progress.sex),
        ("Ana", 4200, 1)
    );
    assert_eq!(
        (ana.progress.magic.level, ana.progress.skills[2]),
        (
            5,
            Skill {
                level: 80,
                tries: 7
            }
        )
    );
    assert_eq!(
        (ana.last_login, ana.last_logout),
        (1_700_000_000, 1_700_000_100)
    );
    assert_eq!(ana.progress.blessings, [1, 0, 2, 0, 0, 0, 0, 1]);
    assert_eq!(ana.progress.skull, Some((4, 1_900_000_000)));
    assert_eq!(ana.progress.kills, [(1_799_999_000, 100); 2]);
    assert_eq!(ana.progress.outfits, [(131, 3)]);
    assert_eq!(ana.progress.mounts, [1, 3]);
    assert_eq!(ana.progress.position, Position::new(32369, 32241, 7));
    assert_eq!(ana.items.len(), 11);
    assert_eq!(ana.progress.stash, [(236, 3), (3031, 70000)]);
    assert_eq!(
        ana.progress.hunts,
        [
            warden(hunt(21, 40, true, false)),
            warden(hunt(34, 0, false, false)),
            hunt(300, 7, true, false)
        ]
    );
    // Only the scripts know which races these are.
    let brought = ana.data.iter().find(|(name, _)| name == "soulpit.brought");
    let names = ["rat", "dragon lord"].map(|name| Data::Text(name.to_owned()));
    assert_eq!(brought.unwrap().1, Data::List(names.to_vec()));
    let prey = &ana.progress.preys[0];
    assert_eq!((prey.race, prey.bonus, prey.seconds), (21, (2, 9), 3600));
    assert_eq!(
        (prey.free_at, ana.progress.preys[2].choices.len()),
        (1_795_943_100, 2)
    );
    assert_eq!((ana.progress.dust, ana.progress.dust_limit), (90, 140));
    let gem = StoredGem {
        number: 1,
        quality: 1,
        first_mod: 5,
        second_mod: 7,
        supreme_mod: 0,
        is_locked: 1,
        vessel: 2,
    };
    let wheel = StoredWheel {
        scrolls: 2,
        began: true,
        gift_left: 600,
        points: vec![(15, 50), (22, 10)],
        gems: vec![gem],
        grades: vec![(0, 31, 2)],
    };
    assert_eq!(ana.progress.wheel, wheel);
    assert!(!ana.data.iter().any(|it| it.0.contains("wheel")));
    let picked = StoredPerk {
        level: 0,
        place: 1,
        ..StoredPerk::default()
    };
    let shaped = StoredPerk {
        level: 1,
        place: 3,
        shape: 285,
        rank: 4,
    };
    let known = StoredWeapon {
        experience: 90_000,
        perks: vec![picked, shaped],
    };
    assert_eq!(ana.progress.weapons, [(3264, known)].into());
    assert!(!ana.data.iter().any(|it| it.0.contains("proficiency")));
    assert_eq!(
        (ana.progress.prey_cards, ana.progress.bought_preys),
        (7, [false, true])
    );
    assert_eq!(
        (ana.progress.bosses, ana.progress.boss_removals),
        ([300, 0], 2)
    );

    assert_eq!(ana.progress.charms, [(0, 2, 21)]);
    // Two tiers of a major charm gave the rest.
    assert_eq!(
        (ana.progress.charm_points, ana.progress.charm_echoes),
        (900, 100)
    );
    let kept = |type_id, place| {
        let mut items = ana.items.iter();
        items.any(|item| item.type_id == type_id && item.place == ItemPlace::Kept(place))
    };
    assert!(kept(2853, 4) && kept(3265, 20) && kept(3504, ItemPlace::INBOX));
    // Who was in its lamp and who was out of it, for whom a lamp was made.
    let lamps: Vec<_> = ana.items.iter().filter(|it| it.type_id == 29432).collect();
    let [rosa, otto] = &lamps[..] else {
        panic!("two lamps, not {lamps:?}")
    };
    assert_eq!(rosa.place, ItemPlace::Kept(ItemPlace::INBOX));
    assert_eq!(otto.place, ItemPlace::Kept(ItemPlace::INBOX));
    let [rosa, otto] = [rosa, otto].map(|it| it.attributes.as_ref().unwrap());
    assert_eq!(rosa.text(Attributes::HIRELING_NAME), Some("Rosa"));
    assert_eq!(otto.text(Attributes::HIRELING_NAME), Some("Otto"));
    assert_eq!(rosa.number("custom.Hireling"), None);
    let is_male = [rosa, otto].map(|it| it.get(Attributes::HIRELING_MALE).cloned());
    assert_eq!(is_male, [false, true].map(|it| Some(Attribute::Flag(it))));
    let look = rosa.number(Attributes::HIRELING_LOOK).unwrap();
    assert_eq!(Attributes::unpack_hireling_look(look), (1125, [1, 2, 3, 4]));
    let backpack = find(&ana.items, 2854).clone();
    assert_eq!(backpack.place, ItemPlace::Body(3));
    assert_eq!(
        backpack.attributes.as_ref().unwrap().number("open_window"),
        Some(1)
    );
    let bag =
        |item: &&StoredItem| item.place == ItemPlace::Inside(backpack.id) && item.type_id == 2853;
    let bag = ana.items.iter().find(bag).unwrap().id;
    assert_eq!(find(&ana.items, 35283).place, ItemPlace::Inside(bag));
    assert_eq!(find(&ana.items, 35283).count, 1755);

    let friend = &ana.progress.friends.list[0];
    assert_eq!(
        (friend.character, friend.description.as_str()),
        (2, "owes me")
    );
    assert!(ana.progress.loot_to_backpack && !ana.progress.is_staff);
    let chronicle = &ana.progress.chronicle;
    assert_eq!(chronicle.falls.len(), 1, "the other one is old");
    assert_eq!(chronicle.falls[0].by, "a rat and by Beto");
    let victim = &chronicle.victims[0];
    assert_eq!((victim.name.as_str(), victim.fair), ("Beto", false));

    // Everything changes a little: moved, split, worn off, written, eaten.
    ana.progress.position = Position::new(100, 200, 8);
    ana.items.retain(|item| item.place != ItemPlace::Body(6));
    let coins = ana
        .items
        .iter_mut()
        .find(|item| item.type_id == 3031 && item.place == ItemPlace::Inside(backpack.id))
        .unwrap();
    coins.count = 60;
    let mut letter = Attributes::default();
    letter.set("text", Attribute::Text("Olá, \u{2764}".into()));
    ana.items.insert(
        0,
        StoredItem {
            id: storage.first_item(),
            place: ItemPlace::Inside(backpack.id),
            type_id: 3031,
            count: 40,
            attributes: Some(Box::new(letter)),
        },
    );
    let order = |items: &[StoredItem]| -> Vec<_> {
        let inside = items
            .iter()
            .filter(|item| item.place == ItemPlace::Inside(backpack.id));
        inside.map(|item| (item.id, item.count)).collect()
    };
    let progress = &mut ana.progress;
    progress.stash = vec![(236, 2), (3035, 9)];
    progress.hunts = vec![
        hunt(21, 41, true, true),
        warden(hunt(22, 0, false, true)),
        warden(hunt(34, 0, false, false)),
        hunt(300, 7, false, false),
    ];
    progress.charms = vec![(4, 1, 22)];
    progress.preys[1].choices = vec![9, 10];
    progress.preys[2] = StoredPrey::default();
    progress.bosses = [0, 300];
    progress.experience = 98_800;
    progress.virtue = 2;
    progress.skills[4].tries = 33;
    progress.blessings = [0, 1, 0, 0, 0, 0, 0, 0];
    progress.skull = None;
    progress.kills = vec![(5, 100), (5, 50), (9, 100)];
    progress.conditions = Some(serde_json::json!([{"kind": "Poison"}]));
    progress.outfits = vec![(128, 3), (131, 0)];
    progress.mounts = vec![1, 160];
    progress.familiars = vec![991];
    progress.friends.list[0].notify = false;
    progress.friends.groups.push((4, "Rivals".into()));
    progress.containers = vec![(30, 0, backpack.id)];
    progress.scores = vec![(14, 70)];
    progress.wheel.points = vec![(15, 40)];
    progress.wheel.grades = vec![(0, 31, 3), (1, 5, 1)];
    progress.wheel.gems = [4_u16, 9]
        .map(|number| StoredGem {
            number,
            quality: 2,
            supreme_mod: 113,
            ..StoredGem::default()
        })
        .to_vec();
    // One weapon learned, another with a perk changed and one left alone.
    let mut other = progress.weapons.get(&3264).unwrap().clone();
    other.perks[1].rank = 5;
    other.perks.remove(0);
    let fresh = StoredWeapon {
        experience: 7,
        perks: Vec::new(),
    };
    progress.weapons = [(3264, other), (3300, fresh)].into();
    progress.perk_offers = [285_u16, 1, 322]
        .map(|shape| kinetix_db::StoredOffer {
            weapon: 3264,
            level: 1,
            place: 3,
            shape,
            rank: 6,
        })
        .to_vec();
    progress.dust = 120;
    progress.dust_limit = 140;
    progress.forgings = [3_u16, 5]
        .map(|tier| kinetix_db::StoredForging {
            forged_at: 1_795_943_100 + u64::from(tier),
            work: 1,
            first_type: 3264,
            second_type: 3265,
            tier: 3,
            worked: 1,
            luck: 2,
            cores: 5,
            dust: 100,
            gold: 300_000_000_000,
            made: tier,
        })
        .to_vec();
    progress.chronicle.falls.push(StoredFall {
        at: 1_800_000_000,
        level: 9,
        by: "x".repeat(400),
    });
    progress.chronicle.victims.clear();
    (progress.mount, progress.familiar) = (160, 991);
    progress.mount_colors = [9, 8, 7, 6];
    progress.any_mount = true;
    progress.spell_waits = vec![(3, 1_800_000_500), (270, 1_800_000_900)];
    storage.save(together(vec![save_of(&ana, true)]));
    let again = storage.load(pass(1)).await.unwrap();
    // Too long for its column: the beginning is kept.
    ana.progress.chronicle.falls[1].by.truncate(255);
    assert_eq!(again.progress, ana.progress);
    for (measure, points) in [
        (Measure::Experience, 98_800),
        (Measure::Skill(3), 80),
        (Measure::Score(14), 70),
    ] {
        let best = storage.rank(measure, Vec::new(), 5).await.unwrap();
        assert_eq!((&*best[0].name, best[0].points), ("Ana", points));
    }
    let of_nobody = storage.rank(Measure::Experience, vec![9, 10], 5).await;
    assert!(of_nobody.unwrap().is_empty());
    assert_eq!(again.progress.position, ana.progress.position);
    assert_eq!(order(&again.items), order(&ana.items));
    assert_eq!(again.items.len(), ana.items.len());
    for item in &ana.items {
        assert!(again.items.contains(item));
    }
    let seen = "SELECT COUNT(*) FROM characters WHERE id = 1 AND last_login_at IS NOT NULL AND last_logout_at IS NOT NULL";
    assert_eq!(fixture.count(seen).await, 1);
    // The website knows of it, and nothing changed for who did not play.
    let told = "SELECT id FROM players WHERE lastlogin > UNIX_TIMESTAMP() - 60 AND lastlogout > UNIX_TIMESTAMP() - 60";
    let told: Vec<i32> = sqlx::query_scalar(told)
        .fetch_all(&fixture.website)
        .await
        .unwrap();
    assert_eq!(told, [1]);
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn an_exchange_is_saved_whole_and_a_duplicate_is_refused(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    let mut davi = storage.load(pass(6)).await.unwrap();
    let mut beto = storage.load(pass(2)).await.unwrap();
    let mut sword = find(&davi.items, 3264).clone();
    davi.items.retain(|item| item.id != sword.id);
    sword.place = ItemPlace::Body(6);
    beto.items.push(sword.clone());
    storage.save(together(vec![save_of(&davi, false), save_of(&beto, false)]));

    // A defect somewhere else gives the same sword back to Davi as well.
    let mut cheat = save_of(&davi, true);
    cheat.items.push(sword.clone());
    cheat.progress.position = Position::new(1, 1, 1);
    storage.save(together(vec![cheat]));
    assert!(matches!(
        storage.load(pass(6)).await,
        Err(LoadError::Unsaved)
    ));
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM items WHERE type_id = 3264 AND character_id IS NOT NULL")
            .await,
        1
    );
    // Nothing of a refused save is written.
    assert_eq!(
        fixture
            .count("SELECT COUNT(*) FROM characters WHERE x = 1")
            .await,
        0
    );

    // Once a save works, the character is welcome again.
    storage.save(together(vec![save_of(&davi, true)]));
    assert_eq!(
        storage.load(pass(6)).await.unwrap().items.len(),
        davi.items.len()
    );
    storage.save(together(vec![save_of(&beto, true)]));
    assert!(storage.load(pass(2)).await.unwrap().items.contains(&sword));
    drop(storage);
    task.await.unwrap().unwrap();
}

/// Somebody who is not in the world gets a parcel and gold in one go with
/// whoever sent them.
async fn a_delivery_waits_for_who_is_away(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    // Beto was never in this world, and is brought over with what he had.
    let beto = storage.find("beto".into()).await.unwrap().unwrap().tenant;
    assert_eq!((beto.character, beto.account, &*beto.name), (2, 2, "Beto"));
    assert_eq!(storage.find("Nobody".into()).await.unwrap(), None);
    let mut ana = storage.load(pass(1)).await.unwrap();
    let is_kept = |item: &StoredItem| item.type_id == 3504;
    let parcel = ana.items.iter().position(is_kept).unwrap();
    let mut parcel = ana.items.remove(parcel);
    parcel.place = ItemPlace::Kept(ItemPlace::INBOX);
    let letter = StoredItem {
        id: storage.first_item(),
        place: ItemPlace::Inside(parcel.id),
        type_id: 3505,
        count: 1,
        attributes: None,
    };
    let delivery = |items| Delivery {
        character: 2,
        gold: 50,
        items,
    };
    storage.save(Save {
        characters: vec![save_of(&ana, false)],
        deliveries: vec![
            delivery(vec![parcel.clone(), letter.clone()]),
            delivery(vec![]),
        ],
        ..Save::default()
    });
    // The same item for two people is refused, whoever they are.
    let stolen = ana.items[0].clone();
    storage.save(Save {
        characters: vec![save_of(&ana, false)],
        deliveries: vec![delivery(vec![stolen.clone()])],
        ..Save::default()
    });
    let owed = storage.load(pass(2)).await;
    assert!(matches!(owed, Err(LoadError::Unsaved)));
    // Who still has it keeps it, and the rest of what was held arrives.
    storage.save(together(vec![save_of(&ana, false)]));
    let beto = storage.load(pass(2)).await.unwrap();
    assert!(beto.items.contains(&parcel) && beto.items.contains(&letter));
    assert!(!beto.items.contains(&stolen));
    assert_eq!(beto.progress.bank, 157);
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn guilds_come_over_once_and_change_with_who_changes_them(fixture: &Fixture) {
    let Opened {
        storage,
        task,
        guilds,
        wars,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    let knights = &guilds[0];
    assert_eq!(
        (guilds.len(), &*knights.name, knights.bank),
        (2, "Knights", 900)
    );
    assert_eq!((&*knights.motto, knights.members), ("Hail!", 2));
    let levels: Vec<_> = knights.ranks.iter().map(|rank| rank.level).collect();
    assert_eq!(levels, [3, 2, 1]);
    let war = wars[0];
    assert_eq!((wars.len(), war.guilds, war.kills), (1, [1, 2], [1, 0]));
    assert_eq!((war.kill_limit, war.ends_at), (2, 0));

    let ana = storage.load(pass(1)).await.unwrap();
    let membership = ana.guild.clone().unwrap();
    assert_eq!((membership.seat.rank, &*membership.seat.nick), (1, "Chief"));
    assert_eq!((&membership.guild, &membership.wars), (knights, &wars));

    let mut save = save_of(&ana, false);
    save.progress.bank += 100;
    let change = |save, guilds| Save {
        characters: vec![save],
        guilds,
        ..Save::default()
    };
    let bank = |gold| GuildChange::Bank { guild: 1, gold };
    let motto = GuildChange::Motto {
        guild: 1,
        text: "Peace".into(),
    };
    let kill = GuildChange::Kill {
        war: 1,
        by: 1,
        killer: "Ana".into(),
        victim: "Beto".into(),
        at: 1_800_000_000,
    };
    let over = GuildChange::WarOver {
        war: 1,
        at: 1_700_000_900,
    };
    // One that is refused changes nothing, and is written with the next.
    let mut refused = save.clone();
    refused.items.push(refused.items[0].clone());
    storage.save(change(refused, vec![bank(850), kill]));
    assert!(storage.load(pass(1)).await.is_err());
    let read = "SELECT CAST(bank AS SIGNED) FROM guilds WHERE id = 1";
    assert_eq!(fixture.count(read).await, 900);
    storage.save(change(save, vec![bank(800), motto, over]));
    let ana = storage.load(pass(1)).await.unwrap();
    let membership = ana.guild.unwrap();
    assert_eq!((membership.guild.bank, membership.wars), (800, Vec::new()));
    assert_eq!(&*membership.guild.motto, "Peace");
    let kills = "SELECT COUNT(*) FROM guild_war_kills WHERE war_id = 1";
    assert_eq!(fixture.count(kills).await, 2);
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn houses_are_kept_along_with_who_lives_there(fixture: &Fixture) {
    // They came over with the first start; nobody had touched them.
    let Opened {
        storage,
        task,
        estate,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    let records: Vec<_> = estate.houses.iter().map(|house| &house.record).collect();
    assert_eq!(records.len(), 4);
    let eva = records[0].owner.clone().unwrap();
    assert_eq!((eva.character, eva.account, &*eva.name), (5, 1, "Eva"));
    assert_eq!(
        (&*records[0].guests, &*records[0].subowners),
        ("Beto", "Davi")
    );
    assert_eq!(records[0].doors, [(2, "Ana".into())]);
    assert_eq!((records[0].paid_until, records[0].due), (1_900_000_000, 0));
    let bid = records[1].offer.clone().unwrap();
    assert_eq!((&*bid.by.name, bid.price, bid.limit), ("Davi", 50, 200));
    assert_eq!((bid.accepted, records[1].due), (true, 1_800_009_999));
    // Its owner does not exist, which the game deals with.
    assert_eq!(&*records[2].owner.as_ref().unwrap().name, "");
    assert_eq!((&records[3].owner, &*records[3].guests), (&None, ""));
    assert_eq!(estate.funds[&5].bank, 7);
    assert_eq!(estate.funds[&5].premium_until, Some(1_800_086_400));
    assert!(estate.funds.contains_key(&bid.by.character));
    assert_eq!(&*estate.leaders[&1].name, "Ana");
    assert!(estate.houses[3].items.is_empty());

    // The bag, a coin inside it and the sword over it.
    let mut house = estate.houses[0].clone();
    let floor = ItemPlace::Tile(Position::new(10, 20, 7));
    let shown: Vec<_> = house
        .items
        .iter()
        .map(|it| (it.place, it.type_id))
        .collect();
    let bag = house.items.iter().find(|it| it.type_id == 2854).unwrap().id;
    assert_eq!(shown.len(), 3);
    assert_eq!(shown.iter().filter(|(place, _)| *place == floor).count(), 2);
    assert!(shown.contains(&(ItemPlace::Inside(bag), 3031)));

    // Eva takes the sword and leaves the backpack there.
    let mut eva = save_of(&storage.load(pass(5)).await.unwrap(), false);
    let sword = house
        .items
        .iter()
        .position(|it| it.type_id == 3264)
        .unwrap();
    let mut sword = house.items.remove(sword);
    let mut backpack = eva.items.remove(0);
    let stolen = house.clone();
    sword.place = ItemPlace::Body(6);
    backpack.place = floor;
    house.items.push(backpack);
    eva.items.push(sword);
    let group = |characters: Vec<CharacterSave>, houses: Vec<HouseState>| Save {
        characters,
        houses,
        debts: vec![(7, 1_900_000_000)],
        ..Save::default()
    };
    // Without the house, the sword would be in two places.
    storage.save(group(vec![eva.clone()], Vec::new()));
    assert!(matches!(
        storage.load(pass(5)).await,
        Err(LoadError::Unsaved)
    ));
    let bid = HouseOffer {
        price: 80,
        ..bid.clone()
    };
    let mut second = estate.houses[1].clone();
    second.record.offer = Some(bid.clone());
    house.record.doors = vec![(3, "Davi".into())];
    storage.save(group(vec![eva], vec![stolen, house.clone(), second]));
    let eva = storage.load(pass(5)).await.unwrap();
    assert_eq!(eva.items.len(), 1);
    assert_eq!(eva.items[0].type_id, 3264);
    // Someone gone gets nothing, and stops nothing.
    let gone = Delivery {
        character: 99,
        gold: 10,
        items: Vec::new(),
    };
    let poorer = Delivery {
        character: 5,
        gold: -5,
        ..Delivery::default()
    };
    storage.save(Save {
        deliveries: vec![gone, poorer],
        ..Save::default()
    });
    drop(storage);
    task.await.unwrap().unwrap();

    let Opened { task, estate, .. } = Storage::start(fixture.database().await).await.unwrap();
    assert_eq!(estate.houses[0].record, house.record);
    let kept = |items: &[StoredItem]| {
        let mut items: Vec<_> = items.iter().map(|it| (it.id, it.place)).collect();
        items.sort_unstable_by_key(|(id, _)| *id);
        items
    };
    assert_eq!(kept(&estate.houses[0].items), kept(&house.items));
    assert_eq!(estate.houses[1].record.offer, Some(bid));
    assert_eq!(estate.debts, [(7, 1_900_000_000)]);
    assert_eq!(estate.funds[&5].bank, 2);
    task.await.unwrap().unwrap();
}

async fn reports_and_exiva_rules_are_kept(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    let ana = storage.load(pass(1)).await.unwrap();
    assert_eq!(ana.progress.exiva, StoredExiva::default());
    let mut save = save_of(&ana, false);
    save.progress.exiva = StoredExiva {
        allowed: 0b10_0001,
        characters: vec![(2, "An old name".into()), (99, "Gone".into())],
        guilds: vec![(1, "An old guild".into())],
    };
    storage.save(together(vec![save.clone()]));
    let kept = storage.load(pass(1)).await.unwrap().progress.exiva;
    assert_eq!(kept.allowed, 0b10_0001);
    assert_eq!(kept.characters[0].0, 2);
    assert_ne!(kept.characters[0].1, "An old name", "the name of now");
    assert_eq!(kept.characters[1], (99, "Gone".into()));
    assert_eq!(kept.guilds, [(1, "Knights".into())]);
    let beto = kept.characters[0].1.clone();
    save.progress.exiva = StoredExiva::default();
    storage.save(together(vec![save]));
    let kept = storage.load(pass(1)).await.unwrap().progress.exiva;
    assert_eq!(kept, StoredExiva::default());

    let report = Report {
        kind: 5,
        reason: 1,
        reporter: (1, "Ana".into()),
        accused_name: beto,
        comment: "It's a bad name; DROP TABLE reports".into(),
        ..Report::default()
    };
    let report_comment = report.comment.clone();
    let file = |report: &Report| storage.report(report.clone());
    assert_eq!(file(&report).await.unwrap(), Answer::Filed);
    assert_eq!(file(&report).await.unwrap(), Answer::Known);
    let read = "SELECT CAST(accused_id AS SIGNED) FROM reports";
    assert_eq!(fixture.count(read).await, 2);
    let nobody = Report {
        accused_name: "Nobody Here".into(),
        ..report.clone()
    };
    assert_eq!(file(&nobody).await.unwrap(), Answer::Nobody);
    let flaw = Report {
        kind: 1,
        accused_name: String::new(),
        ..report.clone()
    };
    for _ in 1..20 {
        assert_eq!(file(&flaw).await.unwrap(), Answer::Filed);
    }

    let (first, total) = storage.reports(0, 10).await.unwrap();
    assert_eq!((first.len(), total), (10, 20));
    let oldest = &first[0];
    assert_eq!((oldest.against, oldest.report.accused), (1, Some(2)));
    assert_eq!(oldest.report.comment, report_comment);
    assert_eq!((first[1].against, first[1].report.accused), (0, None));
    let (rest, _) = storage.reports(first[9].number, 50).await.unwrap();
    assert_eq!(rest.len(), 10);
    let done = |by: &str| storage.settle_report(oldest.number, (1, by.into()));
    assert!(done("Ana").await.unwrap());
    assert!(!done("Beto").await.unwrap(), "only the first counts");
    assert_eq!(storage.reports(0, 0).await.unwrap(), (Vec::new(), 19));
    let read = "SELECT COUNT(*) FROM reports WHERE handled_by_name = 'Ana'";
    assert_eq!(fixture.count(read).await, 1);
    // Twenty accusations may wait, besides the mistakes told of.
    for turn in 0..=20 {
        let words = format!("bad word {turn}");
        let answer = file(&Report {
            words,
            ..report.clone()
        });
        let expected = match turn {
            20 => Answer::TooMany,
            _ => Answer::Filed,
        };
        assert_eq!(answer.await.unwrap(), expected);
    }
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn the_market_goes_along_with_who_deals(fixture: &Fixture) {
    let Opened {
        storage,
        task,
        market,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    let mut offers = market.offers;
    offers.sort_by_key(|offer| offer.key);
    let shown = offers
        .iter()
        .map(|it| (it.key.number, &*it.by.name, it.price));
    // Who does not exist offers nothing.
    let expected = [(1, "Eva", 5), (2, "Davi", 999_999_999_999)];
    assert_eq!(shown.collect::<Vec<_>>(), expected);
    assert!(offers[0].sells && !offers[1].sells && offers[1].anonymous);
    let ends: Vec<_> = market.deals.iter().map(|deal| deal.end).collect();
    assert_eq!(ends, [DealEnd::Accepted, DealEnd::Taken]);

    // Someone buys a part of one, and another ends.
    let mut part = offers[0].clone();
    part.amount = 20;
    let deal = MarketDeal {
        amount: 30,
        ..market.deals[0].clone()
    };
    let changes = MarketChanges {
        offers: vec![(part.key, Some(part.clone())), (offers[1].key, None)],
        deals: vec![deal.clone()],
        ..MarketChanges::default()
    };
    let paid = Delivery {
        character: 5,
        gold: 150,
        items: Vec::new(),
    };
    storage.save(Save {
        deliveries: vec![paid],
        market: changes,
        ..Save::default()
    });
    drop(storage);
    task.await.unwrap().unwrap();
    let Opened { task, market, .. } = Storage::start(fixture.database().await).await.unwrap();
    assert_eq!(market.offers, [part]);
    assert_eq!(market.deals.len(), 3);
    assert_eq!(market.deals[2], deal);
    task.await.unwrap().unwrap();

    // Of old ones, only those a character is still shown are kept.
    sqlx::raw_sql(
        "INSERT INTO market_deals (character_id, at, sells, type_id, tier, amount, price, ended) \
         WITH RECURSIVE n AS (SELECT 1 AS i UNION ALL SELECT i + 1 FROM n WHERE i < 610) \
         SELECT 77, i, 1, 3031, 0, 1, i, 0 FROM n; \
         INSERT INTO market_deals (character_id, at, sells, type_id, tier, amount, price, ended) \
         VALUES (78, 1, 1, 3031, 0, 1, 5, 0)",
    )
    .execute(&fixture.game)
    .await
    .unwrap();
    let Opened { task, market, .. } = Storage::start(fixture.database().await).await.unwrap();
    let of = |id| market.deals.iter().filter(move |deal| deal.character == id);
    assert_eq!((of(77).count(), of(78).count()), (600, 1));
    assert_eq!(of(77).next().unwrap().at, 11, "the oldest are gone");
    assert_eq!(market.deals.len(), 604);
    task.await.unwrap().unwrap();
    sqlx::raw_sql("DELETE FROM market_deals WHERE character_id IN (77, 78)")
        .execute(&fixture.game)
        .await
        .unwrap();
}

async fn what_is_not_understood_stays_in_the_old_database(fixture: &Fixture) {
    let Opened {
        storage,
        task: _task,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    assert!(matches!(
        storage.load(pass(3)).await,
        Err(LoadError::Import(_))
    ));
    assert!(matches!(
        storage.load(pass(4)).await,
        Err(LoadError::Import(_))
    ));
    assert!(matches!(
        storage.load(pass(9)).await,
        Err(LoadError::Import(_))
    ));
    // Only the two who have to do with a house, and what is in it.
    assert_eq!(fixture.count("SELECT COUNT(*) FROM characters").await, 2);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM items").await, 6);
}

async fn a_refused_save_does_not_harm_the_others_waiting(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    let mut eva = storage.load(pass(5)).await.unwrap();
    let davi = storage.load(pass(6)).await.unwrap();
    let stolen = find(&davi.items, 2854).clone();
    // Three saves of Eva and a bad one of Davi, all waiting at once.
    for x in 1..=3 {
        eva.progress.position = Position::new(x, 5, 7);
        storage.save(together(vec![save_of(&eva, x == 3)]));
    }
    let mut bad = save_of(&davi, false);
    let copy = bad
        .items
        .iter_mut()
        .find(|item| item.id == stolen.id)
        .unwrap();
    // Somebody else's item under a number the database already has.
    copy.id = sqlx::query_scalar("SELECT MIN(id) FROM items WHERE character_id = 1")
        .fetch_one(&fixture.game)
        .await
        .unwrap();
    storage.save(together(vec![bad]));
    assert_eq!(
        storage.load(pass(5)).await.unwrap().progress.position,
        eva.progress.position
    );
    assert!(matches!(
        storage.load(pass(6)).await,
        Err(LoadError::Unsaved)
    ));
    drop(storage);
    // Whoever stops the server has to know.
    assert!(matches!(task.await.unwrap(), Err(StorageError::Refused(1))));
}

async fn what_was_refused_is_written_once_when_it_can(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    let mut eva = storage.load(pass(5)).await.unwrap();
    storage.save(together(vec![save_of(&eva, true)]));
    let davi = storage.load(pass(6)).await.unwrap();
    let mut bad = save_of(&davi, false);
    let foreign: u64 = sqlx::query_scalar("SELECT MIN(id) FROM items WHERE character_id = 1")
        .fetch_one(&fixture.game)
        .await
        .unwrap();
    bad.items.last_mut().unwrap().id = foreign;
    let gift = Delivery {
        character: 5,
        gold: 7,
        items: Vec::new(),
    };
    storage.save(Save {
        deliveries: vec![gift],
        ..together(vec![bad])
    });
    // What Eva is owed is not in the database: she would play without it.
    assert!(matches!(
        storage.load(pass(5)).await,
        Err(LoadError::Unsaved)
    ));
    // The state that comes later is good, and takes the gift along.
    storage.save(together(vec![save_of(&davi, false)]));
    storage.save(together(vec![save_of(&davi, true)]));
    let known = eva.progress.bank;
    eva = storage.load(pass(5)).await.unwrap();
    assert_eq!(eva.progress.bank, known + 7);
    // The website gave her the name of another, and moved her.
    let renamed = Pass {
        name: "Davi".into(),
        account: 2,
        ..pass(5)
    };
    storage.save(together(vec![save_of(&eva, true)]));
    let eva = storage.load(renamed).await.unwrap();
    assert_eq!((eva.name.as_str(), eva.account), ("Davi", 2));
    let found = storage.find("Davi".into()).await.unwrap().unwrap().tenant;
    assert_eq!((found.character, found.account), (5, 2));
    // Everything as it was, for who comes next.
    storage.save(together(vec![save_of(&eva, true)]));
    for (id, name) in [(5, "Eva"), (6, "Davi")] {
        let named = Pass {
            name: name.into(),
            ..pass(id)
        };
        let mut back = storage.load(named).await.unwrap();
        if id == 5 {
            back.progress.bank = known;
        }
        storage.save(together(vec![save_of(&back, true)]));
    }
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn what_scripts_keep_goes_with_the_items(fixture: &Fixture) {
    let Opened {
        storage,
        data,
        task,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    let world = [
        ("raids.rats.done".to_owned(), Data::Flag(true)),
        ("storage.14110".to_owned(), Data::Whole(1_795_943_100)),
    ];
    assert_eq!(data, world);
    let mut ana = storage.load(pass(1)).await.unwrap();
    let kept = [
        ("boss.cooldown".to_owned(), Data::Whole(150)),
        (
            "soulpit.brought".to_owned(),
            Data::List(
                ["rat", "dragon lord"]
                    .map(|it| Data::Text(it.into()))
                    .to_vec(),
            ),
        ),
        ("spell.light healing".to_owned(), Data::Whole(1)),
        ("storage.30001".to_owned(), Data::Whole(2)),
    ];
    assert_eq!(ana.data, kept);

    // A chest that was opened, but whose item cannot be saved.
    let mut refused = save_of(&ana, false);
    // The number of an item somebody else has.
    refused.items[0].id = sqlx::query_scalar("SELECT MIN(id) FROM items WHERE character_id = 2")
        .fetch_one(&fixture.game)
        .await
        .unwrap();
    refused.data = vec![
        ("boss.cooldown".into(), None),
        ("Chest".into(), Some(Data::Whole(1))),
        ("half".into(), Some(Data::Real(2.0))),
    ];
    storage.save(Save {
        characters: vec![refused],
        world: vec![("opened".into(), Some(Data::Text("\u{2764}".into())))],
        ..Save::default()
    });
    assert!(storage.load(pass(1)).await.is_err());
    let written = "SELECT COUNT(*) FROM character_data WHERE name = 'Chest'";
    assert_eq!(fixture.count(written).await, 0);

    // It goes with the next save, and newer values win.
    let list = Data::List(vec![
        Data::Flag(false),
        Data::Map([("a".into(), Data::Whole(-1))].into()),
    ]);
    for (value, leaving) in [(Data::Whole(5), false), (list.clone(), true)] {
        let mut good = save_of(&ana, leaving);
        good.data = vec![
            ("chest".into(), Some(value)),
            ("soulpit.brought".into(), None),
        ];
        storage.save(together(vec![good]));
    }
    ana.data = vec![
        ("Chest".into(), Data::Whole(1)),
        ("chest".into(), list),
        ("half".into(), Data::Real(2.0)),
        ("spell.light healing".into(), Data::Whole(1)),
        ("storage.30001".into(), Data::Whole(2)),
    ];
    assert_eq!(storage.load(pass(1)).await.unwrap().data, ana.data);
    drop(storage);
    task.await.unwrap().unwrap();
    let again = Storage::start(fixture.database().await).await.unwrap();
    assert_eq!(again.data.len(), 3, "brought over only once");
}

fn bill(coins: u32, goods: Goods) -> Bill {
    Bill {
        account: 1,
        character: 1,
        product: "Donkey".into(),
        description: "Donkey (test)".into(),
        price: Price {
            coins,
            only_transferable: false,
        },
        goods,
    }
}

async fn set_coins(fixture: &Fixture, account: u32, regular: u32, transferable: u32) {
    sqlx::query("UPDATE accounts SET coins = ?, coins_transferable = ? WHERE id = ?")
        .bind(regular)
        .bind(transferable)
        .bind(account)
        .execute(&fixture.website)
        .await
        .unwrap();
}

fn coins(regular: u32, transferable: u32) -> Coins {
    Coins {
        regular,
        transferable,
        reserved: 0,
    }
}

fn paid(charge: Charge) -> (u64, Coins) {
    match charge {
        Charge::Paid { number, coins, .. } => (number, coins),
        other => panic!("{other:?}"),
    }
}

async fn coins_are_never_lost_nor_spent_twice(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    set_coins(fixture, 1, 30, 50).await;
    assert_eq!(storage.coins(1).await.unwrap(), coins(30, 50));
    let short = storage.charge(bill(81, Goods::InGame)).await.unwrap();
    assert_eq!(short, Charge::TooFew(coins(30, 50)));

    // Many at once cannot spend more than there is.
    let all: Vec<_> = (0..5)
        .map(|_| tokio::spawn(storage.charge(bill(25, Goods::InGame))))
        .collect();
    let mut numbers = Vec::new();
    for one in all {
        if let Charge::Paid { number, .. } = one.await.unwrap().unwrap() {
            numbers.push(number);
        }
    }
    assert_eq!(numbers.len(), 3);
    assert_eq!(storage.coins(1).await.unwrap(), coins(0, 5));

    // Given back once, whoever asks again.
    assert_eq!(storage.give_back(numbers[0]).await, Some(coins(25, 5)));
    assert_eq!(storage.give_back(numbers[0]).await, None);

    // Delivered along with the character, and final since then.
    let ana = storage.load(pass(1)).await.unwrap();
    let mut save = save_of(&ana, false);
    save.purchases = vec![numbers[1]];
    storage.save(together(vec![save]));
    storage.load(pass(2)).await.unwrap();
    assert_eq!(storage.give_back(numbers[1]).await, None);
    let (lines, total) = storage.store_history(1, (0, 10)).await.unwrap();
    assert_eq!((lines.len(), total), (2, 2));
    assert_eq!(
        (&*lines[0].description, lines[0].amount),
        ("Donkey (test)", -25)
    );
    drop(storage);
    task.await.unwrap().unwrap();

    // Nobody knows whether the third one arrived: the next server decides.
    let Opened {
        storage,
        task,
        sales,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    assert_eq!(sales, [("Donkey (test)".to_owned(), 1)]);
    let after = storage.coins(1).await.unwrap();
    assert_eq!(after.regular + after.transferable, 55);
    assert_eq!(storage.give_back(numbers[2]).await, None);

    // Whoever asked is gone before the answer: nothing stays paid.
    drop(storage.charge(bill(55, Goods::InGame)));
    let open = "SELECT COUNT(*) FROM store_purchases WHERE state = 0";
    for _ in 0..50 {
        tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        if fixture.count(open).await == 0 && storage.coins(1).await.unwrap() == after {
            break;
        }
    }
    assert_eq!(storage.coins(1).await.unwrap(), after);
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn what_the_website_keeps_is_sold_at_once(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    set_coins(fixture, 2, 0, 1_000).await;
    let to_beto = |coins, goods| Bill {
        account: 2,
        character: 2,
        ..bill(coins, goods)
    };
    let days = Goods::Premium { days: 30 };
    let Charge::Paid {
        number,
        premium_until: Some(until),
        ..
    } = storage.charge(to_beto(250, days)).await.unwrap()
    else {
        panic!("not sold")
    };
    let row: (u32, i32, i32) =
        sqlx::query_as("SELECT lastday, premdays, premdays_purchased FROM accounts WHERE id = 2")
            .fetch_one(&fixture.website)
            .await
            .unwrap();
    assert_eq!(row, (until, 30, 30));
    assert_eq!(storage.give_back(number).await, None);

    let taken = storage.charge(to_beto(250, Goods::Name("Ana".into())));
    assert_eq!(taken.await.unwrap(), Charge::NameTaken);
    // A character of another account is not renamed.
    let mut foreign = to_beto(250, Goods::Name("Nobody".into()));
    foreign.character = 1;
    assert_eq!(storage.charge(foreign).await.unwrap(), Charge::Gone);
    assert_eq!(storage.coins(2).await.unwrap(), coins(0, 750));
    let fine = storage.charge(to_beto(250, Goods::Name("Bento".into())));
    assert_eq!(paid(fine.await.unwrap()).1, coins(0, 500));
    let found = storage.find("Bento".into()).await.unwrap();
    assert!(found.is_none() || found.is_some_and(|it| it.tenant.character == 2));
    let named = Pass {
        name: "Bento".into(),
        ..pass(2)
    };
    let query = "UPDATE accounts SET creation = 1500000000 WHERE id = 2";
    sqlx::query(query).execute(&fixture.website).await.unwrap();
    let bento = storage.load(named).await.unwrap();
    assert_eq!(bento.name, "Bento");
    // The days of the purchase above count, and he is alone in the account.
    let facts = &bento.facts;
    assert_eq!(
        (facts.created_at, facts.premium_bought),
        (1_500_000_000, 30)
    );
    let progress = &bento.progress;
    assert_eq!(facts.characters, [(progress.vocation, progress.experience)]);
    let back = storage.charge(to_beto(0, Goods::Name("Beto".into())));
    paid(back.await.unwrap());
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn an_account_has_one_main_character(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    set_coins(fixture, 2, 0, 1_000).await;
    // Beto has a sister and one who was deleted; he is the main one.
    for query in [
        "INSERT INTO players (id, account_id, name, deletion, vocation, experience) \
         VALUES (901, 2, 'Berta', 0, 6, 100), (902, 2, 'Gone', 5, 1, 0)",
        "INSERT INTO character_options (player_id, account_id, hidden, main) \
         VALUES (2, 2, 1, 1), (1, 1, 0, 1)",
    ] {
        let done = sqlx::query(query).execute(&fixture.website).await;
        done.unwrap();
    }
    let names = async || {
        let all = storage.siblings(2).await.unwrap();
        all.into_iter().map(|it| it.name).collect::<Vec<_>>()
    };
    let siblings = storage.siblings(2).await.unwrap();
    let berta = Sibling {
        name: "Berta".into(),
        vocation: 6,
        experience: 100,
    };
    assert_eq!(siblings, [berta]);

    let choose = |name: &str| {
        storage.charge(Bill {
            account: 2,
            character: 2,
            ..bill(250, Goods::Main(name.into()))
        })
    };
    // Not of the account, deleted, unknown, or already the main one: free.
    for name in ["Ana", "Gone", "Nobody", "Beto"] {
        assert_eq!(choose(name).await.unwrap(), Charge::Gone, "{name}");
    }
    assert_eq!(storage.coins(2).await.unwrap(), coins(0, 1_000));

    // Asked twice at once, it is paid once.
    let (one, other) = tokio::join!(choose("Berta"), choose("Berta"));
    let answers = [one.unwrap(), other.unwrap()];
    assert!(answers.contains(&Charge::Gone), "{answers:?}");
    assert_eq!(storage.coins(2).await.unwrap(), coins(0, 750));
    assert_eq!(names().await, ["Beto"]);
    let options: Vec<(u32, u32, bool, bool)> = sqlx::query_as(
        "SELECT player_id, account_id, hidden, main FROM character_options ORDER BY player_id",
    )
    .fetch_all(&fixture.website)
    .await
    .unwrap();
    let expected = [
        (1, 1, false, true),
        (2, 2, true, false),
        (901, 2, false, true),
    ];
    assert_eq!(options, expected);
    for query in [
        "DELETE FROM players WHERE id IN (901, 902)",
        "DELETE FROM character_options",
    ] {
        let done = sqlx::query(query).execute(&fixture.website).await;
        done.unwrap();
    }
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn accounts_become_friends_and_part(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    for query in [
        "INSERT INTO players (id, account_id, name, vocation, experience) \
         VALUES (901, 2, 'Berta', 6, 9000000), (902, 2, 'Shade', 1, 0)",
        "INSERT INTO character_options (player_id, account_id, hidden, main, hide_account) \
         VALUES (1, 1, 0, 1, 0), (2, 2, 0, 1, 0), (902, 2, 1, 0, 0)",
    ] {
        let done = sqlx::query(query).execute(&fixture.website).await;
        done.unwrap();
    }
    let act = async |account: u32, deed: Deed| {
        let by = (
            account,
            if account == 1 { "Ana" } else { "Bento" }.to_owned(),
        );
        storage.befriend(by, deed).await.unwrap()
    };
    let news = async |account, deed| act(account, deed).await.news.remove(0);
    let find = async |name: &str| match news(1, Deed::Search(name.into())).await {
        News::Found(found) => Some(*found),
        News::NobodyFound => None,
        other => panic!("{other:?}"),
    };
    let names = |found: &kinetix_db::Found| {
        let names = found.members.iter().map(|it| it.name.clone());
        names.collect::<Vec<_>>()
    };

    // A stranger sees the one it looked for and the main one, not the hidden.
    let found = find(" berta ").await.unwrap();
    assert_eq!((found.account, found.is_known), (2, false));
    assert_eq!(names(&found), ["Bento", "Berta"]);
    assert!(found.members[0].is_main && !found.members[1].is_main);
    assert_eq!(found.openness, Openness::default());
    assert_eq!(names(&find("Beto").await.unwrap()), ["Bento"]);
    assert!(find("Shade").await.is_none() && find("Nobody").await.is_none());

    // What makes no sense is refused and changes nothing.
    for deed in [
        Deed::Invite(1),
        Deed::Invite(77),
        Deed::Block(1),
        Deed::Accept(2, 9),
        Deed::Regroup(2, 0),
    ] {
        let answer = act(1, deed.clone()).await;
        assert!(matches!(answer.news[..], [News::Refused(_)]), "{deed:?}");
        assert!(answer.circles.is_empty() && answer.notice.is_none());
    }
    // Nobody becomes a friend without having been invited.
    let answer = act(1, Deed::Accept(2, 2)).await;
    assert_eq!(answer.news, [News::Invitations(Vec::new())]);
    assert_eq!(fixture.count("SELECT COUNT(*) FROM friendships").await, 0);

    // Who is blocked is not told so, and the other never hears of it.
    act(2, Deed::Block(1)).await;
    let answer = act(1, Deed::Invite(2)).await;
    assert_eq!(answer.notice, None);
    assert!(matches!(answer.news[..], [News::Invitations(_)]));
    let News::Blocked(blocked) = news(2, Deed::Unblock(1)).await else {
        panic!("not the list");
    };
    assert!(blocked.is_empty());

    let answer = act(1, Deed::Invite(2)).await;
    assert_eq!(answer.notice, Some(Notice::Invited(2)));
    let News::Invitations(waiting) = news(2, Deed::Invitations).await else {
        panic!("not the list");
    };
    let one = &waiting[0];
    assert_eq!((waiting.len(), one.is_received, one.account), (1, true, 1));
    assert_eq!((&*one.name, &*one.by), ("Ana", "Ana"));
    assert!(matches!(news(1, Deed::Invite(2)).await, News::Refused(_)));
    assert!(matches!(news(2, Deed::Invite(1)).await, News::Refused(_)));

    // Accepted twice at once, they are friends once.
    let (first, second) = tokio::join!(act(2, Deed::Accept(1, 3)), act(2, Deed::Accept(1, 3)));
    let notices = [first.notice, second.notice];
    assert!(
        notices.contains(&Some(Notice::Befriended(1))),
        "{notices:?}"
    );
    let rows: Vec<(u32, u32, u8)> = sqlx::query_as(
        "SELECT account_id, friend_id, in_group FROM friendships ORDER BY account_id",
    )
    .fetch_all(&fixture.game)
    .await
    .unwrap();
    assert_eq!(rows, [(1, 2, 2), (2, 1, 3)]);
    let left = "SELECT COUNT(*) FROM friendship_invitations";
    assert_eq!(fixture.count(left).await, 0);

    // A friend sees the whole account, and an account may show less.
    let found = find("Beto").await.unwrap();
    assert!(found.is_known && found.openness == Openness::FULL);
    assert_eq!(names(&found), ["Bento", "Berta"]);
    let hidden = Openness::default();
    let answer = act(2, Deed::SetRule(3, hidden)).await;
    assert_eq!(answer.circles[0].toward(1), hidden);
    assert_eq!(find("Beto").await.unwrap().openness, hidden);
    act(2, Deed::Regroup(1, 2)).await;
    assert_eq!(find("Beto").await.unwrap().openness, Openness::FULL);
    // The website may be told to keep secret whose a character is.
    let veil = "UPDATE character_options SET hide_account = 1 WHERE player_id = 2";
    sqlx::query(veil).execute(&fixture.website).await.unwrap();
    let found = find("Beto").await.unwrap();
    assert!(!found.openness.characters && !found.openness.account);
    assert_eq!(names(&found), ["Bento"]);

    let News::Badges(portrait) = news(2, Deed::ShowBadge(5, false)).await else {
        panic!("not the badges");
    };
    assert_eq!(portrait.hidden, [5]);

    // It is known when the character comes in, and ends for both.
    let ana = storage.load(pass(1)).await.unwrap();
    assert_eq!(ana.circle.friends, [(2, 2)]);
    storage.save(together(vec![save_of(&ana, true)]));
    let answer = act(1, Deed::Unfriend(2)).await;
    assert!(
        answer
            .circles
            .iter()
            .all(|circle| circle.friends.is_empty())
    );
    assert_eq!(fixture.count("SELECT COUNT(*) FROM friendships").await, 0);
    for query in [
        "DELETE FROM players WHERE id IN (901, 902)",
        "DELETE FROM character_options",
    ] {
        let done = sqlx::query(query).execute(&fixture.website).await;
        done.unwrap();
    }
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn coins_of_the_market_are_paid_once(fixture: &Fixture) {
    let Opened {
        storage,
        task,
        mut credited,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    set_coins(fixture, 1, 40, 100).await;
    set_coins(fixture, 2, 0, 0).await;
    let lines = storage.store_history(1, (0, 50)).await.unwrap().1;

    // The regular ones do not serve, and the history says nothing yet.
    let sale = |coins| Bill {
        price: Price {
            coins,
            only_transferable: true,
        },
        ..bill(coins, Goods::Market)
    };
    let short = storage.charge(sale(125)).await.unwrap();
    assert_eq!(short, Charge::TooFew(coins(40, 100)));
    let (number, left) = paid(storage.charge(sale(75)).await.unwrap());
    assert_eq!(left, coins(40, 25));
    assert_eq!(
        storage.store_history(1, (0, 50)).await.unwrap().1,
        lines,
        "nothing was sold yet"
    );

    // Ana offers 75 and sells 25 and then 25 to Beto, all saved along.
    let key = OfferKey {
        ends_at: 2_100_000_000,
        number: 1,
    };
    let offer = |amount| MarketOffer {
        key,
        by: Tenant {
            character: 1,
            account: 1,
            name: "Ana".into(),
        },
        sells: true,
        type_id: 22118,
        tier: 0,
        amount,
        price: 40_000,
        anonymous: false,
    };
    let payment = |account, credit, trade| CoinPayment {
        account,
        character: account,
        at: 2_000_000_000,
        credit,
        trade,
    };
    let trade = |coins, offer| {
        Some(CoinTrade {
            coins,
            price: 40_000,
            offer,
        })
    };
    let ana = storage.load(pass(1)).await.unwrap();
    let mut save = together(vec![save_of(&ana, false)]);
    save.characters[0].purchases = vec![number];
    save.market.offers = vec![(key, Some(offer(75)))];
    storage.save(save);
    for left in [50, 25] {
        let mut save = Save::default();
        save.market.offers = vec![(key, Some(offer(left)))];
        save.market.coins = vec![
            payment(1, 0, trade(-25, Some((key, left)))),
            payment(2, 25, trade(25, None)),
        ];
        storage.save(save);
    }
    assert_eq!(credited.recv().await, Some(2));
    // Read after both were written.
    storage.find("Ana".into()).await.unwrap();
    assert_eq!(storage.coins(1).await.unwrap(), coins(40, 25));
    assert_eq!(storage.coins(2).await.unwrap(), coins(0, 50));
    assert_eq!(storage.give_back(number).await, None, "it was delivered");

    let (page, total) = storage.store_history(1, (0, 2)).await.unwrap();
    assert_eq!(total, lines + 2);
    assert!(
        page.iter()
            .all(|line| line.description == "Transferred via the Market" && line.amount == -25)
    );
    let told = storage.coin_details(1, page[0].id).await.unwrap().unwrap();
    assert_eq!((&*told.character, told.price), ("Ana", 40_000));
    assert_eq!(told.trades, [(2_000_000_000, -25); 2]);
    assert_eq!(told.offer, Some((25, 25)));
    let (page, _) = storage.store_history(2, (0, 1)).await.unwrap();
    let told = storage.coin_details(2, page[0].id).await.unwrap().unwrap();
    assert_eq!(told.trades, [(2_000_000_000, 25)]);
    assert_eq!(told.offer, None);
    let foreign = storage.coin_details(1, page[0].id).await.unwrap();
    assert_eq!(foreign, None, "each one reads only its own");

    // It is cancelled just as the server falls, before the account is paid:
    // the next one pays it, and one for an account that is gone harms nobody.
    drop(storage);
    task.await.unwrap().unwrap();
    sqlx::query(
        "INSERT INTO market_coins (account_id, character_id, at, credit) \
         VALUES (99, 99, 0, 5), (1, 1, 0, 25)",
    )
    .execute(&fixture.game)
    .await
    .unwrap();
    for _ in 0..2 {
        let Opened {
            storage,
            task,
            sales,
            ..
        } = Storage::start(fixture.database().await).await.unwrap();
        assert_eq!(storage.coins(1).await.unwrap(), coins(40, 50));
        assert!(sales.iter().all(|(name, _)| !name.contains("Market")));
        drop(storage);
        task.await.unwrap().unwrap();
    }
    let open = "SELECT COUNT(*) FROM market_coins WHERE NOT is_paid";
    assert_eq!(fixture.count(open).await, 0);
}

async fn gifts_go_from_one_account_to_another(fixture: &Fixture) {
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    set_coins(fixture, 1, 100, 60).await;
    set_coins(fixture, 2, 0, 60).await;
    let gift = |from, name: &str, to: &str, coins| Gift {
        from: (from, name.into()),
        to: to.into(),
        coins,
    };
    let too_many = storage.gift(gift(1, "Ana", "Beto", 61)).await.unwrap();
    assert_eq!(too_many, GiftAnswer::TooFew(coins(100, 60)));
    let nobody = storage.gift(gift(1, "Ana", "Zé", 10)).await.unwrap();
    assert_eq!(nobody, GiftAnswer::Nobody);
    let own = storage.gift(gift(1, "Ana", "Eva", 10)).await.unwrap();
    assert_eq!(own, GiftAnswer::Oneself);
    // Both at once, again and again.
    let mut all = Vec::new();
    for _ in 0..10 {
        all.push(tokio::spawn(storage.gift(gift(1, "Ana", "Beto", 5))));
        all.push(tokio::spawn(storage.gift(gift(2, "Beto", "Ana", 4))));
    }
    for one in all {
        assert!(matches!(
            one.await.unwrap().unwrap(),
            GiftAnswer::Given { .. }
        ));
    }
    assert_eq!(storage.coins(1).await.unwrap(), coins(100, 50));
    assert_eq!(storage.coins(2).await.unwrap(), coins(0, 70));
    let (lines, _) = storage.store_history(2, (0, 50)).await.unwrap();
    let received = lines
        .iter()
        .filter(|line| line.description == "Ana transferred you this amount." && line.amount == 5);
    assert_eq!(received.count(), 10);
    drop(storage);
    task.await.unwrap().unwrap();
}

async fn a_crowd_comes_in_at_once(fixture: &Fixture) {
    const CROWD: std::ops::Range<u32> = 700..740;
    for id in CROWD {
        sqlx::query("INSERT INTO players (id, account_id, name) VALUES (?, ?, CONCAT('Crowd', ?))")
            .bind(id)
            .bind(id)
            .bind(id)
            .execute(&fixture.website)
            .await
            .unwrap();
        sqlx::query(
            "INSERT INTO player_items VALUES (?, 3, 101, 2854, 1, ''), (?, 101, 102, 3264, 1, '')",
        )
        .bind(id)
        .bind(id)
        .execute(&fixture.website)
        .await
        .unwrap();
    }
    let pass = |id| Pass {
        account: id,
        ..pass(id)
    };
    let Opened { storage, task, .. } = Storage::start(fixture.database().await).await.unwrap();
    let loads: Vec<_> = CROWD.map(|id| storage.load(pass(id))).collect();
    let mut numbers = std::collections::HashSet::new();
    let mut first = None;
    for (load, id) in loads.into_iter().zip(CROWD) {
        let character = load.await.unwrap();
        assert_eq!((character.id, character.items.len()), (id, 2));
        numbers.extend(character.items.iter().map(|item| item.id));
        first.get_or_insert(character);
    }
    assert_eq!(numbers.len(), CROWD.len() * 2, "items share a number");
    // A save asked between two reads is seen by the second.
    let mut first = first.unwrap();
    first.items.retain(|item| item.type_id == 2854);
    let before = storage.load(pass(701));
    storage.save(together(vec![save_of(&first, true)]));
    let after = storage.load(pass(700));
    assert_eq!(before.await.unwrap().items.len(), 2);
    assert_eq!(after.await.unwrap().items.len(), 1);
    drop(storage);
    task.await.unwrap().unwrap();
    let noted = "SELECT COUNT(*) FROM characters WHERE id >= 700 AND last_login_at IS NOT NULL";
    assert_eq!(
        fixture.count(noted).await,
        i64::try_from(CROWD.len()).unwrap()
    );
}

async fn only_the_latest_server_of_the_right_world_writes(fixture: &Fixture) {
    let Opened {
        storage: old,
        task: old_task,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    let mut ana = old.load(pass(1)).await.unwrap();
    let Opened {
        storage: new,
        task: _task,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    assert!(new.first_item() > old.first_item());
    ana.progress.position = Position::new(1, 1, 1);
    old.save(together(vec![save_of(&ana, true)]));
    assert!(matches!(
        old_task.await.unwrap(),
        Err(StorageError::Superseded)
    ));
    assert_ne!(
        new.load(pass(1)).await.unwrap().progress.position,
        ana.progress.position
    );

    let other = Database::from_pools(2, fixture.game.clone(), fixture.website.clone()).await;
    assert!(matches!(
        other,
        Err(OpenError::AnotherWorld { owner: 1, asked: 2 })
    ));
}

async fn only_the_right_session_opens_the_character(fixture: &Fixture) {
    let database = fixture.database().await;
    let run = async |sql: &'static str| {
        sqlx::query(sql).execute(&fixture.website).await.unwrap();
    };
    sqlx::query("INSERT INTO account_sessions VALUES (SHA2(?, 256), 1, ?)")
        .bind(TOKEN)
        .bind(NOW)
        .execute(&fixture.website)
        .await
        .unwrap();
    let login = |token, name, now| database.authorize(token, name, now);

    let fine = login(TOKEN, "Ana", NOW).await.unwrap();
    assert_eq!((fine.character, fine.account), (1, 1));
    assert_eq!(i64::from(fine.premium_until), NOW + 86_400);
    let expired = login(TOKEN, "Ana", NOW + 1).await;
    assert!(matches!(expired, Err(LoginError::InvalidSession)));
    let invented = login("another token", "Ana", NOW).await;
    assert!(matches!(invented, Err(LoginError::InvalidSession)));
    let other = login(TOKEN, "Beto", NOW).await;
    assert!(matches!(other, Err(LoginError::NoSuchCharacter)));
    run("INSERT INTO player_namelocks VALUES (1)").await;
    assert!(matches!(
        login(TOKEN, "Ana", NOW).await,
        Err(LoginError::NameLocked)
    ));
    run("INSERT INTO account_bans VALUES (1, 'testing', 0)").await;
    let banned = login(TOKEN, "Ana", NOW).await;
    assert!(matches!(banned, Err(LoginError::Banned { until: 0, .. })));
}

/// Brings every character of a real website database over, and reads it back.
/// `KINETIX_TEST_COPY` names a copy of it on the test server, never the real one.
#[tokio::test]
#[ignore = "needs a copy of a real database"]
async fn real_characters_come_over_whole() {
    let Ok(copy) = env::var("KINETIX_TEST_COPY") else {
        return;
    };
    let options: MySqlConnectOptions = env::var("KINETIX_TEST_DATABASE").unwrap().parse().unwrap();
    let server = MySqlPool::connect_with(options.clone()).await.unwrap();
    let game = format!("kinetix_test_real_{}", std::process::id());
    let sql = format!("CREATE DATABASE {game}");
    sqlx::query(AssertSqlSafe(sql))
        .execute(&server)
        .await
        .unwrap();
    let fixture = Fixture {
        game: MySqlPool::connect_with(options.clone().database(&game))
            .await
            .unwrap(),
        website: MySqlPool::connect_with(options.database(&copy))
            .await
            .unwrap(),
    };
    let everyone: Vec<(i64, i64, String, i64)> = sqlx::query_as(
        "SELECT CAST(id AS SIGNED), CAST(account_id AS SIGNED), name, \
         (SELECT COUNT(*) FROM player_items WHERE player_id = players.id) \
         + (SELECT COUNT(*) FROM player_depotitems WHERE player_id = players.id) \
         + (SELECT COUNT(*) FROM player_inboxitems WHERE player_id = players.id) \
         + (SELECT COUNT(*) FROM player_rewards WHERE player_id = players.id) FROM players",
    )
    .fetch_all(&fixture.website)
    .await
    .unwrap();
    assert!(!everyone.is_empty());
    let Opened {
        storage,
        task: _task,
        data,
        estate,
        market,
        ..
    } = Storage::start(fixture.database().await).await.unwrap();
    println!("world: {} values", data.len());
    let (offers, deals) = (market.offers.len(), market.deals.len());
    println!("market: {offers} offers and {deals} deals");
    let furniture: usize = estate.houses.iter().map(|house| house.items.len()).sum();
    let owned = estate.houses.iter().filter(|it| it.record.owner.is_some());
    println!(
        "houses: {}, {} with an owner and {furniture} items",
        estate.houses.len(),
        owned.count()
    );
    for (id, account, name, items) in everyone {
        let pass = Pass {
            character: id.try_into().unwrap(),
            account: account.try_into().unwrap(),
            name,
            premium_until: 0,
            rank: 1,
        };
        let first = storage.load(pass.clone()).await.unwrap();
        assert_eq!(i64::try_from(first.items.len()).unwrap(), items, "{id}");
        storage.save(together(vec![CharacterSave {
            character: first.id,
            progress: first.progress.clone(),
            items: first.items.clone(),
            data: Vec::new(),
            purchases: Vec::new(),
            homecoming: None,
            leaving: true,
        }]));
        let again = storage.load(pass).await.unwrap();
        assert_eq!(again.progress, first.progress);
        assert_eq!((&again.items, &again.data), (&first.items, &first.data));
        println!("character {id}: {items} items, {} values", first.data.len());
    }
}

async fn who_comes_back_is_welcomed_once(fixture: &Fixture) {
    const DAY: u64 = 86_400;
    let start = async |days| {
        let database = fixture.database().await.welcoming_after(days);
        let Opened { storage, task, .. } = Storage::start(database).await.unwrap();
        (storage, task)
    };
    // Days since the account of a character was last here, everywhere.
    let leave = async |account: u32, days: u32| {
        sqlx::query(
            "UPDATE characters SET last_login_at = UTC_TIMESTAMP() - INTERVAL ? DAY, \
             last_logout_at = NULL WHERE account_id = ?",
        )
        .bind(days)
        .bind(account)
        .execute(&fixture.game)
        .await
        .unwrap();
        sqlx::query(
            "UPDATE players SET lastlogin = UNIX_TIMESTAMP() - ? * 86400, lastlogout = 0 \
             WHERE account_id = ?",
        )
        .bind(days)
        .bind(account)
        .execute(&fixture.website)
        .await
        .unwrap();
    };
    let premium = async || -> (i64, i32) {
        sqlx::query_as(
            "SELECT CAST(lastday AS SIGNED) - UNIX_TIMESTAMP(), premdays_purchased \
             FROM accounts WHERE id = 2",
        )
        .fetch_one(&fixture.website)
        .await
        .unwrap()
    };
    let is_about = |seconds: i64, days: u64| {
        let wanted = i64::try_from(days * DAY).unwrap();
        (wanted - 60..=wanted).contains(&seconds)
    };
    let clear =
        "UPDATE accounts SET lastday = 0, premdays = 0, premdays_purchased = 0 WHERE id = 2";
    sqlx::query(clear).execute(&fixture.website).await.unwrap();

    // Turned off, or not away for long enough.
    leave(2, 400).await;
    let (storage, task) = start(0).await;
    assert_eq!(storage.load(pass(2)).await.unwrap().homecoming, None);
    drop(storage);
    task.await.unwrap().unwrap();
    leave(2, 179).await;
    let (storage, task) = start(180).await;
    assert_eq!(storage.load(pass(2)).await.unwrap().homecoming, None);
    drop(storage);
    task.await.unwrap().unwrap();
    // Seen lately in the old database only.
    leave(2, 400).await;
    let lately = "UPDATE players SET lastlogout = UNIX_TIMESTAMP() - 9 WHERE id = 2";
    sqlx::query(lately).execute(&fixture.website).await.unwrap();
    let (storage, task) = start(180).await;
    assert_eq!(storage.load(pass(2)).await.unwrap().homecoming, None);
    assert!(premium().await.0 < 0);

    leave(2, 181).await;
    let beto = storage.load(pass(2)).await.unwrap();
    let gift = beto.homecoming.unwrap();
    let (left, bought) = premium().await;
    assert!(is_about(left, 7) && bought == 0, "{left} {bought}");
    let ends: u32 = sqlx::query_scalar("SELECT lastday FROM accounts WHERE id = 2")
        .fetch_one(&fixture.website)
        .await
        .unwrap();
    assert_eq!(beto.premium_until, ends);
    drop(storage);
    task.await.unwrap().unwrap();

    // The server fell before the character was saved: it gets its part again,
    // and the account nothing more.
    let (storage, task) = start(180).await;
    let again = storage.load(pass(2)).await.unwrap();
    assert_eq!(again.homecoming, Some(gift));
    assert!(is_about(premium().await.0, 7));
    let mut save = save_of(&again, true);
    save.homecoming = again.homecoming;
    storage.save(together(vec![save]));
    // Even if its last visit was not noted.
    storage.load(pass(2)).await.unwrap();
    leave(2, 400).await;
    assert_eq!(storage.load(pass(2)).await.unwrap().homecoming, None);
    assert!(is_about(premium().await.0, 7));
    assert_eq!(fixture.count("SELECT COUNT(*) FROM returns").await, 1);

    // Much later it may come back once more, on top of what is left.
    sqlx::query("UPDATE returns SET at = at - 200 * 86400")
        .execute(&fixture.game)
        .await
        .unwrap();
    leave(2, 200).await;
    let later = storage.load(pass(2)).await.unwrap().homecoming;
    assert!(later.is_some_and(|later| later != gift));
    assert!(is_about(premium().await.0, 14));

    // Another character of an account that is welcomed gets nothing.
    leave(1, 300).await;
    assert!(storage.load(pass(1)).await.unwrap().homecoming.is_some());
    assert_eq!(storage.load(pass(5)).await.unwrap().homecoming, None);

    // Who never played is new.
    sqlx::query("DELETE FROM returns")
        .execute(&fixture.game)
        .await
        .unwrap();
    leave(2, 0).await;
    let never = "UPDATE characters SET last_login_at = NULL WHERE account_id = 2";
    sqlx::query(never).execute(&fixture.game).await.unwrap();
    let never = "UPDATE players SET lastlogin = 0 WHERE account_id = 2";
    sqlx::query(never).execute(&fixture.website).await.unwrap();
    assert_eq!(storage.load(pass(2)).await.unwrap().homecoming, None);
    drop(storage);
    task.await.unwrap().unwrap();
}
