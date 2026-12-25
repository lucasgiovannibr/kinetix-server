// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What is bought with the coins of an account.
//!
//! Coins belong to the website, which adds to them at any time: they are never
//! written as a number, only added to or taken from. Both databases are on the
//! same server, so that one transaction covers them.

use sqlx::{AssertSqlSafe, MySqlConnection, MySqlPool, Row};

use kinetix_core::{Coins, Price, Sibling, StoreEntry};

use crate::{Database, character::number, website};

const PAID: u8 = 0;
const DELIVERED: u8 = 1;
const GIVEN_BACK: u8 = 2;

const SECONDS_A_DAY: u64 = 86_400;

/// What an account gets for its coins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Goods {
    /// Something the game gives, and saves with the character.
    InGame,
    /// Something of the market, saved with the character too. The player reads
    /// of the coins only once they are sold.
    Market,
    /// Days of premium, which the website keeps.
    Premium { days: u16 },
    /// Another name for the character, which the website keeps.
    Name(String),
    /// Another main character for the account, by its name. The website keeps
    /// which one it is.
    Main(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Bill {
    pub account: u32,
    pub character: u32,
    pub product: String,
    /// What the player reads about it later.
    pub description: String,
    pub price: Price,
    pub goods: Goods,
}

/// How an attempt to charge an account ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Charge {
    Paid {
        /// Of the purchase, to be told when it is delivered or not.
        number: u64,
        coins: Coins,
        /// When premium ends now, if that is what was bought.
        premium_until: Option<u32>,
    },
    /// There are not enough coins; these are the ones there are.
    TooFew(Coins),
    /// The new name is of somebody else.
    NameTaken,
    /// The account or the character do not exist any more, or what was bought
    /// is already so.
    Gone,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Gift {
    /// Account and name of who gives.
    pub from: (u32, String),
    /// Name of a character of who receives.
    pub to: String,
    pub coins: u32,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GiftAnswer {
    Given {
        coins: Coins,
        /// The account that received them.
        to: u32,
    },
    TooFew(Coins),
    Nobody,
    /// It is the same account.
    Oneself,
}

pub(crate) async fn coins(website: &MySqlPool, account: u32) -> Result<Coins, sqlx::Error> {
    let mut connection = website.acquire().await?;
    let coins = read(&mut connection, account, "").await?;
    Ok(coins.unwrap_or_default())
}

async fn read(
    connection: &mut MySqlConnection,
    account: u32,
    lock: &'static str,
) -> Result<Option<Coins>, sqlx::Error> {
    let query = format!(
        "SELECT coins, coins_transferable, coins_reserved FROM accounts WHERE id = ? {lock}"
    );
    let row = sqlx::query(AssertSqlSafe(query))
        .bind(account)
        .fetch_optional(connection)
        .await?;
    row.map(|row| {
        Ok(Coins {
            regular: number(&row, "coins")?,
            transferable: number(&row, "coins_transferable")?,
            reserved: number(&row, "coins_reserved")?,
        })
    })
    .transpose()
}

/// Adds to the coins of an account, or takes them. False if there is no such
/// account.
pub(crate) async fn change(
    connection: &mut MySqlConnection,
    account: u32,
    (regular, transferable): (i64, i64),
) -> Result<bool, sqlx::Error> {
    // The columns have no sign: a result below zero is refused by the
    // database, whatever was checked before.
    let done = sqlx::query(
        "UPDATE accounts SET coins = CAST(coins AS SIGNED) + ?, \
         coins_transferable = CAST(coins_transferable AS SIGNED) + ? WHERE id = ?",
    )
    .bind(regular)
    .bind(transferable)
    .bind(account)
    .execute(connection)
    .await?;
    Ok(done.rows_affected() > 0)
}

/// Adds a line to what the player and the website read. The number is that of
/// the line.
pub(crate) async fn note(
    connection: &mut MySqlConnection,
    account: u32,
    entry: &StoreEntry,
) -> Result<u64, sqlx::Error> {
    let done = sqlx::query(
        "INSERT INTO store_history (account_id, mode, description, coin_type, coin_amount, time) \
         VALUES (?, ?, ?, ?, ?, UNIX_TIMESTAMP())",
    )
    .bind(account)
    .bind(entry.mode)
    .bind(&entry.description)
    .bind(entry.currency)
    .bind(entry.amount)
    .execute(connection)
    .await?;
    Ok(done.last_insert_id())
}

pub(crate) async fn note_alone(
    website: &MySqlPool,
    account: u32,
    entry: &StoreEntry,
) -> Result<(), sqlx::Error> {
    let mut connection = website.acquire().await?;
    note(&mut connection, account, entry).await.map(drop)
}

/// A page of the history of an account, the newest first, and how many lines
/// there are in all.
pub(crate) async fn history(
    website: &MySqlPool,
    account: u32,
    (page, size): (u32, u8),
) -> Result<(Vec<StoreEntry>, u32), sqlx::Error> {
    let total: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM store_history WHERE account_id = ?")
        .bind(account)
        .fetch_one(website)
        .await?;
    let rows = sqlx::query(
        "SELECT id, mode, description, coin_type, coin_amount, time FROM store_history \
         WHERE account_id = ? ORDER BY time DESC, id DESC LIMIT ? OFFSET ?",
    )
    .bind(account)
    .bind(size)
    .bind(u64::from(page) * u64::from(size))
    .fetch_all(website)
    .await?;
    let entries = rows.iter().map(|row| {
        Ok(StoreEntry {
            id: number(row, "id")?,
            time: number(row, "time")?,
            mode: number(row, "mode")?,
            currency: number(row, "coin_type")?,
            amount: number(row, "coin_amount")?,
            description: row.try_get("description")?,
        })
    });
    let entries = entries.collect::<Result<_, sqlx::Error>>()?;
    Ok((entries, u32::try_from(total).unwrap_or(u32::MAX)))
}

/// Takes the coins and notes the purchase, both or neither. What the website
/// keeps is given at once.
pub(crate) async fn charge(
    database: &Database,
    (run, id): (u64, u64),
    bill: &Bill,
) -> Result<Charge, sqlx::Error> {
    let game = &*database.game_name;
    let mut transaction = database.website.begin().await?;
    // The next server gives back what this one leaves open. If it is already
    // there, nothing more can be sold here.
    let query = format!("SELECT id FROM {game}.server_runs ORDER BY id DESC LIMIT 1 FOR SHARE");
    let latest: u32 = sqlx::query_scalar(AssertSqlSafe(query))
        .fetch_one(&mut *transaction)
        .await?;
    if u64::from(latest) != run {
        return Ok(Charge::Gone);
    }
    let Some(mut coins) = read(&mut transaction, bill.account, "FOR UPDATE").await? else {
        return Ok(Charge::Gone);
    };
    let Some((regular, transferable)) = coins.pay(bill.price) else {
        return Ok(Charge::TooFew(coins));
    };
    let mut premium_until = None;
    match &bill.goods {
        Goods::InGame | Goods::Market => {}
        Goods::Premium { days } => {
            premium_until =
                Some(extend_premium(&mut transaction, bill.account, *days, true).await?);
        }
        Goods::Name(name) => {
            let taken = sqlx::query("SELECT id FROM players WHERE name = ? AND id <> ? FOR UPDATE")
                .bind(name)
                .bind(bill.character)
                .fetch_optional(&mut *transaction)
                .await?;
            if taken.is_some() {
                return Ok(Charge::NameTaken);
            }
            let renamed =
                sqlx::query("UPDATE players SET name = ? WHERE id = ? AND account_id = ?")
                    .bind(name)
                    .bind(bill.character)
                    .bind(bill.account)
                    .execute(&mut *transaction)
                    .await?;
            if renamed.rows_affected() == 0 {
                return Ok(Charge::Gone);
            }
        }
        Goods::Main(name) => {
            if !make_main(&mut transaction, bill.account, name).await? {
                return Ok(Charge::Gone);
            }
        }
    }
    let taken = (-i64::from(regular), -i64::from(transferable));
    change(&mut transaction, bill.account, taken).await?;
    let entry = StoreEntry {
        description: bill.description.clone(),
        // The website counts both kinds together, as the official client does.
        currency: 1,
        amount: i32::try_from(bill.price.coins).map_or(i32::MIN, |coins| -coins),
        ..StoreEntry::default()
    };
    // What costs nothing leaves no line.
    let history = match (&bill.goods, bill.price.coins) {
        (Goods::Market, _) | (_, 0) => 0,
        _ => note(&mut transaction, bill.account, &entry).await?,
    };
    let state = match bill.goods {
        Goods::InGame | Goods::Market => PAID,
        Goods::Premium { .. } | Goods::Name(_) | Goods::Main(_) => DELIVERED,
    };
    let query = format!(
        "INSERT INTO {game}.store_purchases (id, account_id, character_id, product, regular, \
         transferable, state, history_id) VALUES (?, ?, ?, ?, ?, ?, ?, ?)"
    );
    sqlx::query(AssertSqlSafe(query))
        .bind(id)
        .bind(bill.account)
        .bind(bill.character)
        .bind(&bill.product)
        .bind(regular)
        .bind(transferable)
        .bind(state)
        .bind(history)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    coins.regular -= regular;
    coins.transferable -= transferable;
    Ok(Charge::Paid {
        number: id,
        coins,
        premium_until,
    })
}

/// Makes a character the main one of its account, the way the website does.
/// False if it is not of the account or already is.
async fn make_main(
    connection: &mut MySqlConnection,
    account: u32,
    name: &str,
) -> Result<bool, sqlx::Error> {
    let row = sqlx::query(
        "SELECT p.id, COALESCE(o.main, 0) AS main FROM players p \
         LEFT JOIN character_options o ON o.player_id = p.id \
         WHERE p.name = ? AND p.account_id = ? AND p.deletion = 0 FOR UPDATE",
    )
    .bind(name)
    .bind(account)
    .fetch_optional(&mut *connection)
    .await?;
    let Some(row) = row else { return Ok(false) };
    let character: u32 = number(&row, "id")?;
    if number::<i64>(&row, "main")? != 0 {
        return Ok(false);
    }
    sqlx::query("UPDATE character_options SET main = 0 WHERE account_id = ? AND player_id <> ?")
        .bind(account)
        .bind(character)
        .execute(&mut *connection)
        .await?;
    sqlx::query(
        "INSERT INTO character_options (player_id, account_id, main) VALUES (?, ?, 1) \
         ON DUPLICATE KEY UPDATE account_id = VALUES(account_id), main = 1",
    )
    .bind(character)
    .bind(account)
    .execute(connection)
    .await?;
    Ok(true)
}

/// The characters of an account, without its main one. Those that already
/// played here are told as they are now, not as the old database had them.
pub(crate) async fn siblings(
    database: &Database,
    account: u32,
) -> Result<Vec<Sibling>, sqlx::Error> {
    let game = &*database.game_name;
    let options = website::options(&database.website).await?;
    let query = format!(
        "SELECT p.name, COALESCE(c.vocation, p.vocation) AS vocation, \
         COALESCE(c.experience, p.experience) AS experience FROM players p \
         LEFT JOIN {game}.characters c ON c.id = p.id \
         LEFT JOIN {options} o ON o.player_id = p.id \
         WHERE p.account_id = ? AND p.deletion = 0 AND COALESCE(o.main, 0) = 0 \
         ORDER BY p.name"
    );
    let rows = sqlx::query(AssertSqlSafe(query))
        .bind(account)
        .fetch_all(&database.website)
        .await?;
    let siblings = rows.iter().map(|row| {
        Ok(Sibling {
            name: row.try_get("name")?,
            vocation: number(row, "vocation")?,
            experience: number(row, "experience")?,
        })
    });
    siblings.collect()
}

/// Adds days of premium the way the website does. Only those that were bought
/// count for loyalty.
pub(crate) async fn extend_premium(
    connection: &mut MySqlConnection,
    account: u32,
    days: u16,
    are_bought: bool,
) -> Result<u32, sqlx::Error> {
    let row = sqlx::query(
        "SELECT lastday, CAST(UNIX_TIMESTAMP() AS SIGNED) AS now FROM accounts WHERE id = ?",
    )
    .bind(account)
    .fetch_one(&mut *connection)
    .await?;
    let (ends, now): (u64, u64) = (number(&row, "lastday")?, number(&row, "now")?);
    let ends = ends.max(now) + u64::from(days) * SECONDS_A_DAY;
    sqlx::query(
        "UPDATE accounts SET lastday = ?, premdays = ?, \
         premdays_purchased = premdays_purchased + ? WHERE id = ?",
    )
    .bind(ends)
    .bind((ends - now) / SECONDS_A_DAY)
    .bind(if are_bought { days } else { 0 })
    .bind(account)
    .execute(connection)
    .await?;
    Ok(u32::try_from(ends).unwrap_or(u32::MAX))
}

/// Notes what was given to characters, along with their save.
pub(crate) async fn deliver(
    connection: &mut MySqlConnection,
    purchases: impl Iterator<Item = u64>,
) -> Result<(), sqlx::Error> {
    for id in purchases {
        sqlx::query("UPDATE store_purchases SET state = ? WHERE id = ? AND state = ?")
            .bind(DELIVERED)
            .bind(id)
            .bind(PAID)
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

/// Gives back the coins of a purchase that was paid and not delivered. Once
/// only, however many times it is asked. The answer has the coins there are
/// now, if anything was given back.
pub(crate) async fn give_back(database: &Database, id: u64) -> Result<Option<Coins>, sqlx::Error> {
    let game = &*database.game_name;
    let mut transaction = database.website.begin().await?;
    let query = format!(
        "SELECT account_id, regular, transferable, history_id FROM {game}.store_purchases \
         WHERE id = ? AND state = ? FOR UPDATE"
    );
    let row = sqlx::query(AssertSqlSafe(query))
        .bind(id)
        .bind(PAID)
        .fetch_optional(&mut *transaction)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let account = number(&row, "account_id")?;
    let back = (number(&row, "regular")?, number(&row, "transferable")?);
    change(&mut transaction, account, back).await?;
    let history: u32 = number(&row, "history_id")?;
    sqlx::query("DELETE FROM store_history WHERE id = ? AND account_id = ?")
        .bind(history)
        .bind(account)
        .execute(&mut *transaction)
        .await?;
    let query = format!("UPDATE {game}.store_purchases SET state = ? WHERE id = ?");
    sqlx::query(AssertSqlSafe(query))
        .bind(GIVEN_BACK)
        .bind(id)
        .execute(&mut *transaction)
        .await?;
    let coins = read(&mut transaction, account, "").await?;
    transaction.commit().await?;
    Ok(Some(coins.unwrap_or_default()))
}

/// Purchases a server that is gone left without an end.
pub(crate) async fn open(game: &MySqlPool) -> Result<Vec<u64>, sqlx::Error> {
    sqlx::query_scalar("SELECT id FROM store_purchases WHERE state = ? ORDER BY id")
        .bind(PAID)
        .fetch_all(game)
        .await
}

/// How many times each thing was bought, by what was written about it.
pub(crate) async fn sales(website: &MySqlPool) -> Result<Vec<(String, u32)>, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT description, COUNT(*) AS sold FROM store_history WHERE coin_amount < 0 \
         AND description NOT LIKE 'You transferred this amount to %' \
         AND description <> 'Transferred via the Market' GROUP BY description",
    )
    .fetch_all(website)
    .await?;
    let sales = rows.iter();
    sales
        .map(|row| Ok((row.try_get("description")?, number(row, "sold")?)))
        .collect()
}

pub(crate) async fn give(website: &MySqlPool, gift: &Gift) -> Result<GiftAnswer, sqlx::Error> {
    let mut transaction = website.begin().await?;
    let to = sqlx::query("SELECT account_id FROM players WHERE name = ? AND deletion = 0")
        .bind(&gift.to)
        .fetch_optional(&mut *transaction)
        .await?;
    let Some(to) = to else {
        return Ok(GiftAnswer::Nobody);
    };
    let to: u32 = number(&to, "account_id")?;
    let (from, giver) = &gift.from;
    if to == *from {
        return Ok(GiftAnswer::Oneself);
    }
    // Always in the same order, so that two who give to each other at once do
    // not wait for ever.
    let (first, second) = (to.min(*from), to.max(*from));
    let one = read(&mut transaction, first, "FOR UPDATE").await?;
    let other = read(&mut transaction, second, "FOR UPDATE").await?;
    let (Some(one), Some(other)) = (one, other) else {
        return Ok(GiftAnswer::Nobody);
    };
    let mut coins = if first == *from { one } else { other };
    let price = Price {
        coins: gift.coins,
        only_transferable: true,
    };
    if coins.pay(price).is_none() {
        return Ok(GiftAnswer::TooFew(coins));
    }
    let amount = i64::from(gift.coins);
    change(&mut transaction, *from, (0, -amount)).await?;
    change(&mut transaction, to, (0, amount)).await?;
    // The website finds gifts by these words.
    let shown = i32::try_from(gift.coins).unwrap_or(i32::MAX);
    let entry = |description, amount| StoreEntry {
        description,
        amount,
        currency: 1,
        ..StoreEntry::default()
    };
    let received = entry(format!("{giver} transferred you this amount."), shown);
    note(&mut transaction, to, &received).await?;
    let sent = entry(
        format!("You transferred this amount to {}", gift.to),
        -shown,
    );
    note(&mut transaction, *from, &sent).await?;
    transaction.commit().await?;
    coins.transferable -= gift.coins;
    Ok(GiftAnswer::Given { coins, to })
}
