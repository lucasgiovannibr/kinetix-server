// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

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
