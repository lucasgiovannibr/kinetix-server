// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use crate::OfferKey;

/// Coins are given and sold only in packs of this many. The client is told so
/// when a player enters.
pub const COIN_PACK: u16 = 25;

/// The Tibia Coins of an account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Coins {
    /// Those that can only be spent in the store.
    pub regular: u32,
    /// Those that can also be given to others.
    pub transferable: u32,
    /// Held by a bid for a character, which only the website decides about.
    pub reserved: u32,
}

/// What something in the store costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Price {
    pub coins: u32,
    /// Whether the regular coins do not pay for it.
    pub only_transferable: bool,
}

impl Coins {
    /// How many regular and transferable coins pay a price, or nothing if
    /// there are not enough.
    ///
    /// ASSUMED(15.40): the coins that serve for less are spent first, which
    /// leaves the player with the ones that can still be given or sold.
    #[must_use]
    pub fn pay(self, price: Price) -> Option<(u32, u32)> {
        let regular = if price.only_transferable {
            0
        } else {
            price.coins.min(self.regular)
        };
        let rest = price.coins - regular;
        (rest <= self.transferable).then_some((regular, rest))
    }
}

/// A line of what the store shows about an account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoreEntry {
    pub id: u32,
    /// Unix time.
    pub time: u64,
    /// 0 for a purchase, 1 for a gift, 2 for a refund.
    pub mode: u8,
    /// 0 for regular coins, 1 for transferable ones, 3 for cosmetic tokens.
    pub currency: u8,
    /// Negative for what was spent.
    pub amount: i32,
    pub description: String,
}

/// What the market has to do with the coins of an account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoinPayment {
    pub account: u32,
    pub character: u32,
    /// Unix time.
    pub at: u32,
    /// How many the account gets. Those that are sold left it before.
    pub credit: u32,
    /// What the player reads about it; nothing if they only came back.
    pub trade: Option<CoinTrade>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CoinTrade {
    /// Negative if they were sold.
    pub coins: i32,
    /// Gold for each one.
    pub price: u64,
    /// The offer of the character they were sold from, and what is left of it.
    pub offer: Option<(OfferKey, u16)>,
}

impl CoinTrade {
    /// What the history of the store says of such a trade.
    ///
    /// ASSUMED(15.40): the official words for what was bought are not known.
    #[must_use]
    pub const fn words(coins: i32) -> &'static str {
        if coins < 0 {
            "Transferred via the Market"
        } else {
            "Purchased via the Market"
        }
    }
}

/// A character of an account, as somebody who chooses among them sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Sibling {
    pub name: String,
    pub vocation: u8,
    pub experience: u64,
}

/// What a player sees when it asks about a line of the history that is of the
/// market.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CoinDetails {
    pub character: String,
    /// Gold for each coin.
    pub price: u64,
    /// When, in Unix time, and how many coins: negative if they were sold.
    pub trades: Vec<(u32, i32)>,
    /// Of an offer sold little by little: the coins left after the last trade
    /// and how many of them are still on offer.
    pub offer: Option<(u32, u32)>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn regular_coins_go_first_and_never_pay_for_what_refuses_them() {
        let coins = Coins {
            regular: 30,
            transferable: 50,
            reserved: 100,
        };
        let pay = |coins_asked, only_transferable| {
            coins.pay(Price {
                coins: coins_asked,
                only_transferable,
            })
        };
        assert_eq!(pay(20, false), Some((20, 0)));
        assert_eq!(pay(80, false), Some((30, 50)));
        assert_eq!(pay(81, false), None);
        assert_eq!(pay(50, true), Some((0, 50)));
        assert_eq!(pay(51, true), None);
        assert_eq!(pay(u32::MAX, false), None);
    }
}
