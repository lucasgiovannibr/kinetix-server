// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Tibia Coins dealt in the market. What an account gets is written along with
//! the deal, in the database of the game, and paid in that of the website
//! right after. If that fails it stays written, and is tried again.

use kinetix_core::{CoinDetails, CoinPayment, CoinTrade, StoreEntry};
use sqlx::{AssertSqlSafe, MySqlConnection, MySqlPool, Row};
use tracing::{error, warn};

use crate::{Database, character::number, purchase};

pub(crate) async fn write(
    connection: &mut MySqlConnection,
    payments: &[CoinPayment],
) -> Result<(), sqlx::Error> {
    for payment in payments {
        let trade = payment.trade.as_ref();
        let offer = trade.and_then(|trade| trade.offer);
        sqlx::query(
            "INSERT INTO market_coins (account_id, character_id, at, credit, traded, price, \
             offer_ends_at, offer_number, offer_left) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        )
        .bind(payment.account)
        .bind(payment.character)
        .bind(payment.at)
        .bind(payment.credit)
        .bind(trade.map(|trade| trade.coins))
        .bind(trade.map(|trade| trade.price))
        .bind(offer.map(|(key, _)| key.ends_at))
        .bind(offer.map(|(key, _)| key.number))
        .bind(offer.map(|(_, left)| left))
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}

/// Pays everything that is written and was not paid. Returns the accounts that
/// got coins, and whether anything is still to be paid.
pub(crate) async fn settle(database: &Database) -> (Vec<u32>, bool) {
    let open = sqlx::query_scalar("SELECT id FROM market_coins WHERE NOT is_paid ORDER BY id")
        .fetch_all(&database.game)
        .await;
    let open: Vec<u64> = match open {
        Ok(open) => open,
        Err(problem) => {
            warn!("coins of the market wait to be paid: {problem}");
            return (Vec::new(), true);
        }
    };
    let (mut accounts, mut is_left) = (Vec::new(), false);
    for id in open {
        match pay(database, id).await {
            Ok(account) => accounts.extend(account),
            Err(problem) => {
                error!("payment {id} of coins of the market waits: {problem}");
                is_left = true;
            }
        }
    }
    accounts.sort_unstable();
    accounts.dedup();
    (accounts, is_left)
}

/// Pays one of them, once, however many times it is asked. Returns the account
/// if it has more coins now.
async fn pay(database: &Database, id: u64) -> Result<Option<u32>, sqlx::Error> {
    let game = &*database.game_name;
    let mut transaction = database.website.begin().await?;
    let query = format!(
        "SELECT account_id, credit, traded FROM {game}.market_coins \
         WHERE id = ? AND NOT is_paid FOR UPDATE"
    );
    let row = sqlx::query(AssertSqlSafe(query))
        .bind(id)
        .fetch_optional(&mut *transaction)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let account: u32 = number(&row, "account_id")?;
    let credit: u32 = number(&row, "credit")?;
    if credit > 0 && !purchase::change(&mut transaction, account, (0, credit.into())).await? {
        warn!("account {account} is gone and does not get {credit} coins");
    }
    let mut history = None;
    if let Some(amount) = row.try_get::<Option<i32>, _>("traded")? {
        let entry = StoreEntry {
            currency: 1,
            amount,
            description: CoinTrade::words(amount).into(),
            ..StoreEntry::default()
        };
        history = Some(purchase::note(&mut transaction, account, &entry).await?);
    }
    let query =
        format!("UPDATE {game}.market_coins SET is_paid = TRUE, history_id = ? WHERE id = ?");
    sqlx::query(AssertSqlSafe(query))
        .bind(history)
        .bind(id)
        .execute(&mut *transaction)
        .await?;
    transaction.commit().await?;
    Ok((credit > 0).then_some(account))
}

/// What a line of the history of an account was about, if it is of the market.
/// An offer that was sold little by little is told whole.
pub(crate) async fn details(
    game: &MySqlPool,
    account: u32,
    history: u32,
) -> Result<Option<CoinDetails>, sqlx::Error> {
    let row = sqlx::query(
        "SELECT m.at, m.traded, m.price, m.offer_ends_at, m.offer_number, c.name \
         FROM market_coins m LEFT JOIN characters c ON c.id = m.character_id \
         WHERE m.history_id = ? AND m.account_id = ? AND m.traded IS NOT NULL",
    )
    .bind(history)
    .bind(account)
    .fetch_optional(game)
    .await?;
    let Some(row) = row else { return Ok(None) };
    let mut told = CoinDetails {
        character: row.try_get::<Option<_>, _>("name")?.unwrap_or_default(),
        price: number(&row, "price")?,
        trades: vec![(number(&row, "at")?, number(&row, "traded")?)],
        offer: None,
    };
    let ends_at: Option<u32> = row.try_get("offer_ends_at")?;
    let offer: Option<u16> = row.try_get("offer_number")?;
    let (Some(ends_at), Some(offer)) = (ends_at, offer) else {
        return Ok(Some(told));
    };
    let rows = sqlx::query(
        "SELECT at, traded, offer_left FROM market_coins \
         WHERE offer_ends_at = ? AND offer_number = ? AND account_id = ? ORDER BY id",
    )
    .bind(ends_at)
    .bind(offer)
    .bind(account)
    .fetch_all(game)
    .await?;
    let left: u32 = match rows.last() {
        Some(last) => number(last, "offer_left")?,
        None => 0,
    };
    // Sold at once, it is like any other.
    if rows.len() < 2 && left == 0 {
        return Ok(Some(told));
    }
    let trades = rows.iter();
    let trades = trades.map(|row| Ok((number(row, "at")?, number(row, "traded")?)));
    told.trades = trades.collect::<Result<_, sqlx::Error>>()?;
    // What was left of one that ended went back to the account.
    let standing: Option<u16> =
        sqlx::query_scalar("SELECT amount FROM market_offers WHERE ends_at = ? AND number = ?")
            .bind(ends_at)
            .bind(offer)
            .fetch_optional(game)
            .await?;
    told.offer = Some((left, standing.unwrap_or(0).into()));
    Ok(Some(told))
}
