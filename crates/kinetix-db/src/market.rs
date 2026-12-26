// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Offers of the market and what came of them.

use kinetix_core::{DealEnd, MarketChanges, MarketDeal, MarketOffer, OfferKey, Tenant};
use sqlx::{MySqlConnection, QueryBuilder, Row};

use crate::{character::number, coin_market};

/// How long what was dealt counts for the statistics, in seconds.
const KEPT: u32 = 30 * 24 * 60 * 60;
/// Past offers of a character that are kept whatever their age.
const MOST_DEALS: u32 = 600;
/// Rows written by each query.
const ROWS: usize = 500;

/// Everything on offer and what was dealt, in order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarketState {
    pub offers: Vec<MarketOffer>,
    pub deals: Vec<MarketDeal>,
}

/// Reads the market. What is too old is deleted.
pub async fn read(connection: &mut MySqlConnection) -> Result<MarketState, sqlx::Error> {
    sqlx::query(
        "DELETE d FROM market_deals d JOIN (SELECT id, ROW_NUMBER() OVER \
         (PARTITION BY character_id ORDER BY id DESC) AS place FROM market_deals) k \
         ON k.id = d.id WHERE k.place > ? AND d.at < UNIX_TIMESTAMP() - ?",
    )
    .bind(MOST_DEALS)
    .bind(KEPT)
    .execute(&mut *connection)
    .await?;
    // Those of characters that were deleted stay out.
    let rows = sqlx::query(
        "SELECT o.*, c.account_id, c.name FROM market_offers o \
         JOIN characters c ON c.id = o.character_id",
    )
    .fetch_all(&mut *connection)
    .await?;
    let offers = rows.iter().map(|row| {
        Ok(MarketOffer {
            key: OfferKey {
                ends_at: number(row, "ends_at")?,
                number: number(row, "number")?,
            },
            by: Tenant {
                character: number(row, "character_id")?,
                account: number(row, "account_id")?,
                name: row.try_get::<String, _>("name")?.into(),
            },
            sells: row.try_get("sells")?,
            type_id: number(row, "type_id")?,
            tier: number(row, "tier")?,
            amount: number(row, "amount")?,
            price: number(row, "price")?,
            anonymous: row.try_get("anonymous")?,
        })
    });
    let offers = offers.collect::<Result<_, sqlx::Error>>()?;
    let rows = sqlx::query("SELECT * FROM market_deals ORDER BY id")
        .fetch_all(connection)
        .await?;
    let deals = rows.iter().map(|row| {
        let ended: usize = number(row, "ended")?;
        let ended = DealEnd::ALL.get(ended).copied();
        Ok(MarketDeal {
            character: number(row, "character_id")?,
            at: number(row, "at")?,
            sells: row.try_get("sells")?,
            type_id: number(row, "type_id")?,
            tier: number(row, "tier")?,
            amount: number(row, "amount")?,
            price: number(row, "price")?,
            end: ended.ok_or_else(|| sqlx::Error::Decode("unknown end of a deal".into()))?,
        })
    });
    let deals = deals.collect::<Result<_, sqlx::Error>>()?;
    Ok(MarketState { offers, deals })
}

pub async fn write(
    connection: &mut MySqlConnection,
    changes: &MarketChanges,
) -> Result<(), sqlx::Error> {
    for (key, offer) in &changes.offers {
        let Some(offer) = offer else {
            sqlx::query("DELETE FROM market_offers WHERE ends_at = ? AND number = ?")
                .bind(key.ends_at)
                .bind(key.number)
                .execute(&mut *connection)
                .await?;
            continue;
        };
        // Only the amount ever changes.
        sqlx::query(
            "INSERT INTO market_offers (ends_at, number, character_id, sells, type_id, tier, \
             amount, price, anonymous) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?) \
             AS new ON DUPLICATE KEY UPDATE amount = new.amount",
        )
        .bind(key.ends_at)
        .bind(key.number)
        .bind(offer.by.character)
        .bind(offer.sells)
        .bind(offer.type_id)
        .bind(offer.tier)
        .bind(offer.amount)
        .bind(offer.price)
        .bind(offer.anonymous)
        .execute(&mut *connection)
        .await?;
    }
    for deals in changes.deals.chunks(ROWS) {
        let mut query = QueryBuilder::new(
            "INSERT INTO market_deals \
             (character_id, at, sells, type_id, tier, amount, price, ended) ",
        );
        query.push_values(deals, |mut row, deal| {
            let ended = DealEnd::ALL.iter().position(|&end| end == deal.end);
            row.push_bind(deal.character)
                .push_bind(deal.at)
                .push_bind(deal.sells)
                .push_bind(deal.type_id)
                .push_bind(deal.tier)
                .push_bind(deal.amount)
                .push_bind(deal.price)
                .push_bind(ended.and_then(|ended| u8::try_from(ended).ok()));
        });
        query.build().execute(&mut *connection).await?;
    }
    coin_market::write(connection, &changes.coins).await
}
