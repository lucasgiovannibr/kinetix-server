// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The market of the old database.

use std::collections::HashMap;

use kinetix_core::{DealEnd, MarketChanges, MarketDeal, MarketOffer, OfferKey, Tenant};
use sqlx::MySqlPool;

use crate::character::number;

/// How long an offer stands, and its history is brought, in seconds.
const LASTS: u32 = 30 * 24 * 60 * 60;

/// Reads the offers and what came of those of the last month.
pub async fn read(old: &MySqlPool) -> Result<MarketChanges, sqlx::Error> {
    let rows = sqlx::query("SELECT * FROM market_offers ORDER BY id")
        .fetch_all(old)
        .await?;
    let mut offers = Vec::with_capacity(rows.len());
    let mut taken: HashMap<u32, u16> = HashMap::new();
    for row in &rows {
        let ends_at = number::<u32>(row, "created")?.saturating_add(LASTS);
        let last = taken.entry(ends_at).or_insert(0);
        *last = last.saturating_add(1);
        let key = OfferKey {
            ends_at,
            number: *last,
        };
        let sale: u8 = number(row, "sale")?;
        let anonymous: u8 = number(row, "anonymous")?;
        let offer = MarketOffer {
            key,
            by: Tenant {
                character: number(row, "player_id")?,
                ..Tenant::default()
            },
            sells: sale != 0,
            type_id: number(row, "itemtype")?,
            tier: number(row, "tier")?,
            amount: number(row, "amount")?,
            price: number(row, "price")?,
            anonymous: anonymous != 0,
        };
        offers.push((key, Some(offer)));
    }
    let rows = sqlx::query(
        "SELECT player_id, sale, itemtype, amount, price, inserted, tier, \
         CAST(state AS UNSIGNED) AS ended FROM market_history WHERE inserted > UNIX_TIMESTAMP() - ? ORDER BY id",
    )
    .bind(LASTS)
    .fetch_all(old)
    .await?;
    let mut deals = Vec::with_capacity(rows.len());
    for row in &rows {
        let end = match number::<u8>(row, "ended")? {
            1 => DealEnd::Cancelled,
            2 => DealEnd::Expired,
            3 => DealEnd::Accepted,
            255 => DealEnd::Taken,
            _ => continue,
        };
        let sale: u8 = number(row, "sale")?;
        deals.push(MarketDeal {
            character: number(row, "player_id")?,
            at: number(row, "inserted")?,
            sells: sale != 0,
            type_id: number(row, "itemtype")?,
            tier: number(row, "tier")?,
            amount: number(row, "amount")?,
            price: number(row, "price")?,
            end,
        });
    }
    Ok(MarketChanges {
        offers,
        deals,
        ..MarketChanges::default()
    })
}
