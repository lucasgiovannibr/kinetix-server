// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the world and the database tell each other about the market.

use crate::{CoinPayment, Tenant};

/// Tells one offer from all others: when it ends, in Unix time, and a number
/// among those that end in the same second. The client knows them by both.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OfferKey {
    pub ends_at: u32,
    /// Never zero.
    pub number: u16,
}

/// Something for sale, already taken from who sells it, or wanted, already
/// paid for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarketOffer {
    pub key: OfferKey,
    pub by: Tenant,
    pub sells: bool,
    pub type_id: u16,
    pub tier: u8,
    /// How many are left.
    pub amount: u16,
    /// Of each one.
    pub price: u64,
    /// Nobody sees whose it is.
    pub anonymous: bool,
}

/// How an offer, or a part of it, ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DealEnd {
    Cancelled,
    Expired,
    /// Someone accepted the offer of the character.
    Accepted,
    /// The character accepted the offer of someone.
    Taken,
}

impl DealEnd {
    pub const ALL: [Self; 4] = [Self::Cancelled, Self::Expired, Self::Accepted, Self::Taken];
}

/// What a character once sold or bought, or tried to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MarketDeal {
    pub character: u32,
    /// Unix time.
    pub at: u32,
    pub sells: bool,
    pub type_id: u16,
    pub tier: u8,
    pub amount: u16,
    pub price: u64,
    pub end: DealEnd,
}

/// What changed in the market.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MarketChanges {
    /// Offers as they are now; nothing for those that ended.
    pub offers: Vec<(OfferKey, Option<MarketOffer>)>,
    /// New ones.
    pub deals: Vec<MarketDeal>,
    /// Coins that accounts get, and what they are told of those they sold.
    pub coins: Vec<CoinPayment>,
}

impl MarketChanges {
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.offers.is_empty() && self.deals.is_empty() && self.coins.is_empty()
    }
}
