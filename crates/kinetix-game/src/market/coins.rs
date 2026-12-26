// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Tibia Coins in the market. They are of the accounts, which are not of this
//! world: whoever sells them has to be charged outside first, and only when
//! the answer comes is the offer made or accepted. Whoever gets them is paid
//! outside too, by what is saved along with the deal.

use kinetix_core::{COIN_PACK, CoinPayment, CoinTrade, MarketOffer, OfferKey, Tenant};

use super::{MarketOrder, Step};
use crate::{Creature, CreatureId, Order, Refusal, World};

/// The type the client shows them as. There are no items of it.
pub(super) const TIBIA_COIN: u16 = 22118;

/// What the coins a player is charged for are to be used in.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CoinSale {
    /// An offer of its own.
    Offer(MarketOrder),
    /// The offer of someone who buys.
    Accept { key: OfferKey, amount: u16 },
}

/// Whether coins may be dealt in this amount: only in packs, as the client
/// does, or all that is left of an offer.
pub(super) const fn fits(amount: u16, left: u16) -> bool {
    amount.is_multiple_of(COIN_PACK) || amount == left
}

impl World {
    /// Asks for the coins to be taken from the account of who sells them.
    pub(super) fn charge_for(
        &mut self,
        id: CreatureId,
        coins: u16,
        sale: CoinSale,
    ) -> Result<Step, Refusal> {
        match self.order(id, Order::Sell { coins, sale }) {
            true => Ok(Step::Paying),
            false => Err(Refusal::Exhausted),
        }
    }

    /// Does what a player was charged coins for. Everything is looked at
    /// again, as the world went on in the meantime.
    ///
    /// # Errors
    /// Tells why not; nothing changes, and the coins have to go back.
    pub fn sell_coins(&mut self, id: CreatureId, sale: CoinSale) -> Result<MarketOffer, Refusal> {
        let (by, _) = self.tenant(id).ok_or(Refusal::NotPossible)?;
        let offer = match sale {
            CoinSale::Offer(order) => {
                let key = self.next_offer(by.character)?;
                self.withdraw_from_bank(id, super::market_fee(order.price, order.amount))?;
                self.offer_what_is_left(id, order, key, by)
            }
            CoinSale::Accept { key, amount } => {
                let offer = self.acceptable(&by, key, amount)?;
                if offer.sells || offer.type_id != TIBIA_COIN {
                    return Err(Refusal::OfferGone);
                }
                let total = offer.price * u64::from(amount);
                self.set_bank(id, self.bank(id).saturating_add(total));
                self.finish_deal(id, &by, offer, amount)
            }
        };
        self.keep_purchase(id);
        Ok(offer)
    }

    /// Gives an account the coins that were left of an offer.
    pub(super) fn return_coins(&mut self, to: &Tenant, amount: u16) {
        self.pay_in_coins(to, amount.into(), None);
    }

    /// Notes who got coins and who sold them. `offer` is as it is after the
    /// deal, and `by` who accepted it.
    pub(super) fn trade_coins(&mut self, offer: &MarketOffer, by: &Tenant, amount: u16) {
        let price = offer.price;
        let trade = |coins, offer| {
            Some(CoinTrade {
                coins,
                price,
                offer,
            })
        };
        let (bought, sold) = (i32::from(amount), -i32::from(amount));
        let own = Some((offer.key, offer.amount));
        let (seller, buyer, from) = match offer.sells {
            true => (&offer.by, by, own),
            false => (by, &offer.by, None),
        };
        self.pay_in_coins(seller, 0, trade(sold, from));
        self.pay_in_coins(buyer, amount.into(), trade(bought, None));
    }

    fn pay_in_coins(&mut self, to: &Tenant, credit: u32, trade: Option<CoinTrade>) {
        let at = self.market_time();
        self.market.coins.push(CoinPayment {
            account: to.account,
            character: to.character,
            at,
            credit,
            trade,
        });
    }

    /// Whether a character has offers of Tibia Coins.
    #[must_use]
    pub fn offers_coins(&self, character: u32) -> bool {
        self.offers_of(character)
            .any(|offer| offer.type_id == TIBIA_COIN)
    }

    /// Coins a player could sell, as last heard of.
    pub(super) fn coins_for_sale(&self, id: CreatureId) -> u32 {
        let known = self.types.get(TIBIA_COIN).is_some();
        let player = self.creature(id).and_then(Creature::player);
        let coins = player.map_or(0, |player| player.coins().transferable);
        if known { coins } else { 0 }
    }
}
