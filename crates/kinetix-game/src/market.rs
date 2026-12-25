// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The market: offers of everyone to sell or buy common things. What is
//! offered leaves whoever offers it at once, and what comes of it goes to the
//! inbox or the bank, whether they are in the world or not.

mod coins;

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kinetix_core::{
    Attribute, Attributes, CoinPayment, DealEnd, ItemPlace, MarketChanges, MarketDeal, MarketOffer,
    OfferKey, StoredItem, Tenant,
};
use kinetix_data::items::Extra;

pub use coins::CoinSale;
use coins::TIBIA_COIN;

use crate::{
    Creature, CreatureId, GameEvent, MessageKind, Payment, Refusal, World,
    agenda::Due,
    item::{FULL_STACK, Item, Place},
};

const DAY: u32 = 24 * 60 * 60;
/// How long an offer stands, and how long what was dealt is remembered.
/// ASSUMED(15.40): Canary remembers it forever, which only makes it slower.
const LASTS: u32 = 30 * DAY;
/// How often the world looks for offers that ended.
const CLOCK: u64 = 60 * 1000;
/// Time between two things a player does in the market.
const PAUSE: u64 = 1000;
/// Most offers of one character.
/// ASSUMED(15.40): from Canary.
const MOST_OFFERS: usize = 100;
/// Most units in an offer: of what is piled up and of the rest.
const MOST_UNITS: [u16; 2] = [64_000, 2_000];
const HIGHEST_PRICE: u64 = 999_999_999_999;

#[derive(Debug, Default)]
pub(crate) struct Market {
    /// Those that end first come first.
    offers: BTreeMap<OfferKey, MarketOffer>,
    by_ware: BTreeSet<(u16, u8, OfferKey)>,
    by_character: BTreeSet<(u32, OfferKey)>,
    /// Of each character, the oldest first.
    deals: HashMap<u32, Vec<MarketDeal>>,
    days: BTreeMap<(u16, u8), Vec<MarketDay>>,
    changed: BTreeSet<OfferKey>,
    new_deals: Vec<MarketDeal>,
    coins: Vec<CoinPayment>,
    /// The day old deals were forgotten last.
    swept: u32,
}

/// What offers accepted in a day were worth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarketDay {
    /// Days since 1970.
    pub day: u32,
    /// Offers to buy and to sell.
    pub sides: [MarketSum; 2],
}

/// Prices are of a single unit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarketSum {
    pub deals: u32,
    pub total: u64,
    pub highest: u64,
    pub lowest: u64,
}

/// What a player wants to offer.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MarketOrder {
    pub sells: bool,
    pub type_id: u16,
    pub tier: u8,
    pub amount: u16,
    /// Of each one.
    pub price: u64,
    pub anonymous: bool,
}

impl MarketOrder {
    fn standing(self, key: OfferKey, by: Tenant) -> MarketOffer {
        MarketOffer {
            key,
            by,
            sells: self.sells,
            type_id: self.type_id,
            tier: self.tier,
            amount: self.amount,
            price: self.price,
            anonymous: self.anonymous,
        }
    }
}

/// How far something asked of the market went.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Step {
    /// It is done; the offer is as it is now.
    Done(MarketOffer),
    /// The account has to pay the coins first, and tells later.
    Paying,
}

/// What it costs to make an offer: 2.5% of it, rounded up, from 20 gold to
/// 2.5 million, as announced for the server save of 2026-10-06.
#[must_use]
pub fn market_fee(price: u64, amount: u16) -> u64 {
    let total = price.saturating_mul(amount.into());
    total.saturating_mul(25).div_ceil(1000).clamp(20, 2_500_000)
}

impl Market {
    fn insert(&mut self, offer: MarketOffer) {
        let key = offer.key;
        self.by_ware.insert((offer.type_id, offer.tier, key));
        self.by_character.insert((offer.by.character, key));
        self.offers.insert(key, offer);
    }

    fn remove(&mut self, key: OfferKey) -> Option<MarketOffer> {
        let offer = self.offers.remove(&key)?;
        self.by_ware.remove(&(offer.type_id, offer.tier, key));
        self.by_character.remove(&(offer.by.character, key));
        self.changed.insert(key);
        Some(offer)
    }

    fn remember(&mut self, deal: MarketDeal) {
        if deal.end == DealEnd::Accepted {
            let days = self.days.entry((deal.type_id, deal.tier)).or_default();
            let today = deal.at / DAY;
            if days.last().is_none_or(|last| last.day < today) {
                days.push(MarketDay {
                    day: today,
                    ..MarketDay::default()
                });
            }
            let day = days.iter_mut().rev().find(|day| day.day == today);
            if let Some([buys, sells]) = day.map(|day| &mut day.sides) {
                let sum = if deal.sells { sells } else { buys };
                sum.lowest = match sum.deals {
                    0 => deal.price,
                    _ => sum.lowest.min(deal.price),
                };
                sum.highest = sum.highest.max(deal.price);
                sum.total = sum.total.saturating_add(deal.price);
                sum.deals += 1;
            }
        }
        self.deals.entry(deal.character).or_default().push(deal);
    }

    /// Forgets what is too old, once a day.
    fn sweep(&mut self, now: u32) {
        let today = now / DAY;
        if std::mem::replace(&mut self.swept, today) == today {
            return;
        }
        let oldest = now.saturating_sub(LASTS);
        self.deals.retain(|_, deals| {
            deals.retain(|deal| deal.at >= oldest);
            !deals.is_empty()
        });
        self.days.retain(|_, days| {
            days.retain(|day| day.day >= oldest / DAY);
            !days.is_empty()
        });
    }
}

fn average(days: &[MarketDay]) -> Option<u64> {
    let sums = days.iter().flat_map(|day| day.sides);
    let (deals, total) = sums.fold((0_u64, 0_u64), |(deals, total), sum| {
        let deals = deals + u64::from(sum.deals);
        (deals, total.saturating_add(sum.total))
    });
    total.checked_div(deals)
}

impl World {
    /// Brings the market back as it was. The deals come in the order they
    /// were made.
    pub fn open_the_market(&mut self, offers: Vec<MarketOffer>, deals: Vec<MarketDeal>) {
        for offer in offers {
            self.market.insert(offer);
        }
        for deal in deals {
            self.market.remember(deal);
        }
        self.schedule(self.now, Due::Market);
    }

    /// Unix time as the client is told of it.
    fn market_time(&self) -> u32 {
        u32::try_from(self.unix_time()).unwrap_or(u32::MAX)
    }

    /// Ends the offers whose time is over.
    pub(crate) fn market_clock(&mut self) {
        self.schedule(self.now + CLOCK, Due::Market);
        let now = self.market_time();
        while let Some((&key, _)) = self.market.offers.first_key_value()
            && key.ends_at <= now
        {
            self.end_offer(key, DealEnd::Expired);
        }
        self.market.sweep(now);
    }

    /// Takes an offer away and gives back what is left of it.
    fn end_offer(&mut self, key: OfferKey, end: DealEnd) -> Option<MarketOffer> {
        let offer = self.market.remove(key)?;
        let character = offer.by.character;
        if offer.sells {
            if offer.type_id == TIBIA_COIN {
                self.return_coins(&offer.by, offer.amount);
            } else {
                self.deliver_goods(character, (offer.type_id, offer.tier), offer.amount);
            }
        } else {
            self.pay_character(character, offer.price * u64::from(offer.amount));
        }
        let deal = self.deal(&offer, offer.amount, end);
        self.record(deal);
        Some(offer)
    }

    fn deal(&self, offer: &MarketOffer, amount: u16, end: DealEnd) -> MarketDeal {
        MarketDeal {
            character: offer.by.character,
            at: self.market_time(),
            sells: offer.sells,
            type_id: offer.type_id,
            tier: offer.tier,
            amount,
            price: offer.price,
            end,
        }
    }

    fn record(&mut self, deal: MarketDeal) {
        self.market.new_deals.push(deal.clone());
        self.market.remember(deal);
    }

    /// Shows the market to a player who stands by the depot.
    ///
    /// # Errors
    /// Fails away from it.
    pub fn enter_market(&mut self, id: CreatureId) -> Result<(), Refusal> {
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        let player = player.ok_or(Refusal::NotPossible)?;
        if !player.near_depot {
            return Err(Refusal::NotPossible);
        }
        player.in_market = true;
        self.emit(GameEvent::MarketShown { id });
        // It is shown again if the account has other coins than thought.
        self.order(id, crate::Order::Look);
        Ok(())
    }

    /// The player closed the market.
    pub fn leave_market(&mut self, id: CreatureId) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.in_market = false;
        }
    }

    #[must_use]
    pub fn is_in_market(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.in_market)
    }

    /// The offers of a type, to sell and to buy.
    pub fn offers_for(&self, type_id: u16, tier: u8) -> impl Iterator<Item = &MarketOffer> {
        let least = OfferKey::default();
        let most = OfferKey {
            ends_at: u32::MAX,
            number: u16::MAX,
        };
        let keys = self
            .market
            .by_ware
            .range((type_id, tier, least)..=(type_id, tier, most));
        keys.filter_map(|(_, _, key)| self.market.offers.get(key))
    }

    /// The offers of a character.
    pub fn offers_of(&self, character: u32) -> impl Iterator<Item = &MarketOffer> {
        let least = OfferKey::default();
        let most = OfferKey {
            ends_at: u32::MAX,
            number: u16::MAX,
        };
        let keys = self
            .market
            .by_character
            .range((character, least)..=(character, most));
        keys.filter_map(|(_, key)| self.market.offers.get(key))
    }

    /// What a character sold and bought, the oldest first.
    #[must_use]
    pub fn deals_of(&self, character: u32) -> &[MarketDeal] {
        self.market.deals.get(&character).map_or(&[], Vec::as_slice)
    }

    /// Each day a type was dealt with, the oldest first.
    #[must_use]
    pub fn market_days(&self, type_id: u16, tier: u8) -> &[MarketDay] {
        let days = self.market.days.get(&(type_id, tier));
        days.map_or(&[], Vec::as_slice)
    }

    /// What each type and tier is worth: the average of what was paid.
    /// ASSUMED(15.40): the client only names it; the sum is ours.
    pub fn market_prices(&self) -> impl Iterator<Item = ((u16, u8), u64)> {
        self.market
            .days
            .iter()
            .filter_map(|(&ware, days)| Some((ware, average(days)?)))
    }

    /// The same for a single one, if anybody dealt with it.
    #[must_use]
    pub fn market_price(&self, type_id: u16, tier: u8) -> Option<u64> {
        average(self.market.days.get(&(type_id, tier))?)
    }

    /// How many of each type and tier a player could sell: all there is in
    /// the depot, the inbox and the stash.
    #[must_use]
    pub fn market_goods(&self, id: CreatureId) -> BTreeMap<(u16, u8), u32> {
        let mut goods = BTreeMap::new();
        for (_, kept) in self.kept(id) {
            for inside in self.items.tree(kept) {
                let items = self.container(inside).into_iter().flat_map(|it| &it.items);
                for item in items {
                    if let Some(ware) = self.ware_of(item) {
                        *goods.entry(ware).or_insert(0) += u32::from(self.units_of(item));
                    }
                }
            }
        }
        for (type_id, amount) in self.stash(id) {
            let ware = self.types.get(type_id).map_or(0, |kind| kind.ware);
            if ware != 0 {
                *goods.entry((ware, 0)).or_insert(0) += amount;
            }
        }
        let coins = self.coins_for_sale(id);
        if coins > 0 {
            goods.insert((TIBIA_COIN, 0), coins);
        }
        goods
    }

    /// Units an item counts for: a pile is as many as there are in it.
    pub(crate) fn units_of(&self, item: &Item) -> u16 {
        let kind = self.types.get(item.type_id);
        match kind.is_some_and(|kind| kind.stackable()) {
            true => item.count,
            false => 1,
        }
    }

    /// What an item is sold as. Nothing for one that differs from a new one
    /// in more than the tier.
    fn ware_of(&self, item: &Item) -> Option<(u16, u8)> {
        let kind = self.types.get(item.type_id)?;
        let is_empty = |id| self.container(id).is_none_or(|it| it.items.is_empty());
        if matches!(kind.ware, 0 | TIBIA_COIN)
            || item.contents.is_some_and(|inside| !is_empty(inside))
        {
            return None;
        }
        // A worn one would be worth as much as a new one.
        let charges = self.types.charges(item.type_id);
        if !kind.stackable() && charges > 0 && item.count != charges {
            return None;
        }
        let mut tier = 0;
        for (name, value) in item.attributes.iter().flat_map(|it| it.iter()) {
            let Attribute::Number(value) = *value else {
                return None;
            };
            let is_new = match name {
                Attributes::TIER => {
                    tier = u8::try_from(value).ok()?;
                    true
                }
                Attributes::DURATION => {
                    let whole = self.types.lifetime(item.type_id);
                    whole.is_some_and(|whole| value == i64::from(whole) * 1000)
                }
                _ => false,
            };
            if !is_new {
                return None;
            }
        }
        Some((kind.ware, tier))
    }

    /// Offers something: what is sold, or the gold to buy it, is taken now,
    /// along with the fee. Coins are taken from the account first.
    ///
    /// # Errors
    /// Tells why it is refused; nothing changes.
    pub fn make_offer(&mut self, id: CreatureId, order: MarketOrder) -> Result<Step, Refusal> {
        let by = self.dealer(id)?;
        let is_coin = order.type_id == TIBIA_COIN;
        let ware = self.check_ware(order.type_id, order.tier, order.amount)?;
        if order.price == 0 || order.price > HIGHEST_PRICE {
            return Err(Refusal::NotPossible);
        }
        let player = self.creature(id).and_then(Creature::player);
        // Coins may be offered by everyone.
        if !is_coin && !player.is_some_and(|player| player.is_premium(self.unix_time())) {
            return Err(Refusal::MarketNeedsPremium);
        }
        let key = self.next_offer(by.character)?;
        let fee = market_fee(order.price, order.amount);
        if order.sells {
            if self.wealth(id) < fee {
                return Err(Refusal::NotEnoughMoney);
            }
            if is_coin {
                return self.charge_for(id, order.amount, CoinSale::Offer(order));
            }
            self.take_goods(id, ware, order.amount)?;
            self.pay(id, fee, true)?;
        } else {
            let total = order.price * u64::from(order.amount);
            self.pay(id, total + fee, true)?;
        }
        Ok(Step::Done(self.place_offer(id, order.standing(key, by))))
    }

    /// What the next offer of a character is known by.
    fn next_offer(&self, character: u32) -> Result<OfferKey, Refusal> {
        if self.offers_of(character).count() >= MOST_OFFERS {
            return Err(Refusal::TooManyOffers);
        }
        let ends_at = self.market_time().saturating_add(LASTS);
        let last = OfferKey {
            ends_at,
            number: u16::MAX,
        };
        let first = OfferKey { ends_at, number: 0 };
        let taken = self.market.offers.range(first..=last).next_back();
        let number = taken.map_or(Some(1), |(key, _)| key.number.checked_add(1));
        Ok(OfferKey {
            ends_at,
            number: number.ok_or(Refusal::Exhausted)?,
        })
    }

    fn place_offer(&mut self, id: CreatureId, offer: MarketOffer) -> MarketOffer {
        self.market.insert(offer.clone());
        self.market.changed.insert(offer.key);
        self.traders.insert(id);
        offer
    }

    /// Who deals in the market, if it is open and not used too quickly.
    fn dealer(&mut self, id: CreatureId) -> Result<Tenant, Refusal> {
        let now = self.now;
        let (by, _) = self.tenant(id).ok_or(Refusal::NotPossible)?;
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        let player = player.ok_or(Refusal::NotPossible)?;
        if !player.in_market || !player.near_depot {
            return Err(Refusal::NotPossible);
        }
        if now < player.may_offer_at {
            return Err(Refusal::Exhausted);
        }
        player.may_offer_at = now + PAUSE;
        Ok(by)
    }

    fn check_ware(&self, type_id: u16, tier: u8, amount: u16) -> Result<(u16, u8), Refusal> {
        let kind = self.types.get(type_id).filter(|kind| kind.ware == type_id);
        let kind = kind.ok_or(Refusal::NotPossible)?;
        let [piled, single] = MOST_UNITS;
        let most = if kind.stackable() { piled } else { single };
        let tiered = tier == 0 || kind.extra == Extra::Tier;
        let is_split = type_id == TIBIA_COIN && !coins::fits(amount, 0);
        if amount == 0 || amount > most || !tiered || is_split {
            return Err(Refusal::NotPossible);
        }
        Ok((type_id, tier))
    }

    /// Takes goods from the depot of a player, all of them or none.
    fn take_goods(&mut self, id: CreatureId, ware: (u16, u8), amount: u16) -> Result<(), Refusal> {
        let stacks = self.types.get(ware.0).is_some_and(|it| it.stackable());
        let mut left = u32::from(amount);
        let mut stashed = Vec::new();
        if ware.1 == 0 {
            for (type_id, kept) in self.stash(id) {
                let is_it = self.types.get(type_id).is_some_and(|it| it.ware == ware.0);
                if is_it && left > 0 {
                    stashed.push((type_id, kept.min(left)));
                    left -= kept.min(left);
                }
            }
        }
        let mut piles = Vec::new();
        for (_, kept) in self.kept(id) {
            for inside in self.items.tree(kept) {
                let items = self.container(inside).into_iter().flat_map(|it| &it.items);
                for item in items.filter(|item| self.ware_of(item) == Some(ware)) {
                    let units = u32::from(self.units_of(item)).min(left);
                    if let Some(units) = u16::try_from(units).ok().filter(|&units| units > 0) {
                        piles.push((Place::Inside(inside), item.id, units));
                        left -= u32::from(units);
                    }
                }
            }
        }
        if left > 0 {
            return Err(Refusal::NothingToSell);
        }
        for (type_id, units) in stashed {
            self.take_stashed(id, type_id, units);
        }
        for (place, number, units) in piles {
            self.change_hands(place, |world| {
                let units = if stacks { units } else { u16::MAX };
                if let Some(item) = world.take(place, number, units) {
                    world.destroy(item);
                }
            });
        }
        self.traders.insert(id);
        Ok(())
    }

    /// Puts new things in the inbox of a character, in the world or not.
    fn deliver_goods(&mut self, character: u32, (type_id, tier): (u16, u8), amount: u16) {
        let stacks = self.types.get(type_id).is_some_and(|it| it.stackable());
        let pile = if stacks { FULL_STACK } else { 1 };
        let mut counts = Vec::new();
        let mut left = amount;
        while left > 0 {
            counts.push(match stacks {
                true => left.min(pile),
                false => self.types.charges(type_id).max(1),
            });
            left -= left.min(pile);
        }
        let tier = (tier > 0).then(|| Attribute::Number(tier.into()));
        if let Some(id) = self.player_of(character) {
            for count in counts {
                let Some(item) = self.create_item(type_id, count) else {
                    continue;
                };
                if tier.is_some() {
                    self.set_attribute(item, Attributes::TIER, tier.clone());
                }
                // Only what can be carried is ever offered.
                let result = self.put_in_inbox(id, item);
                debug_assert_eq!(result, Ok(()), "the inbox takes everything");
            }
            return self.tell(id, MessageKind::Market, "New mail has arrived.");
        }
        let items = counts.into_iter().map(|count| StoredItem {
            id: self.items.new_id(),
            place: ItemPlace::Kept(ItemPlace::INBOX),
            type_id,
            count,
            attributes: tier.clone().map(|tier| {
                let mut attributes = Attributes::default();
                attributes.set(Attributes::TIER, tier);
                Box::new(attributes)
            }),
        });
        let items = items.collect();
        self.houses.payments.push(Payment {
            character,
            gold: 0,
            items,
        });
    }

    /// Ends an own offer. What is left of it comes back; the fee does not.
    /// Returns the offer, as it was.
    ///
    /// # Errors
    /// Tells why not; nothing changes.
    pub fn cancel_offer(&mut self, id: CreatureId, key: OfferKey) -> Result<MarketOffer, Refusal> {
        let by = self.dealer(id)?;
        let offer = self.market.offers.get(&key);
        offer
            .filter(|offer| offer.by.character == by.character)
            .ok_or(Refusal::OfferGone)?;
        let offer = self.end_offer(key, DealEnd::Cancelled);
        let offer = offer.ok_or(Refusal::OfferGone)?;
        if offer.type_id == TIBIA_COIN {
            // The account gets them once it is saved.
            self.ask_save(id);
        }
        Ok(offer)
    }

    /// Sells to, or buys from, the offer of someone else. Coins that are sold
    /// are taken from the account first.
    ///
    /// # Errors
    /// Tells why not; nothing changes.
    pub fn accept_offer(
        &mut self,
        id: CreatureId,
        key: OfferKey,
        amount: u16,
    ) -> Result<Step, Refusal> {
        let by = self.dealer(id)?;
        let offer = self.acceptable(&by, key, amount)?;
        let is_coin = offer.type_id == TIBIA_COIN;
        let total = offer.price * u64::from(amount);
        if offer.sells {
            self.pay(id, total, true)?;
            self.pay_character(offer.by.character, total);
            if is_coin {
                self.ask_save(id);
            }
        } else if is_coin {
            return self.charge_for(id, amount, CoinSale::Accept { key, amount });
        } else {
            self.take_goods(id, (offer.type_id, offer.tier), amount)?;
            self.set_bank(id, self.bank(id).saturating_add(total));
        }
        Ok(Step::Done(self.finish_deal(id, &by, offer, amount)))
    }

    /// An offer, if this much of it can be accepted by someone.
    fn acceptable(&self, by: &Tenant, key: OfferKey, amount: u16) -> Result<MarketOffer, Refusal> {
        let offer = self.market.offers.get(&key).ok_or(Refusal::OfferGone)?;
        if offer.by.account == by.account || offer.by.character == by.character {
            return Err(Refusal::OwnOffer);
        }
        if amount == 0 || amount > offer.amount {
            return Err(Refusal::OfferGone);
        }
        if offer.type_id == TIBIA_COIN && !coins::fits(amount, offer.amount) {
            return Err(Refusal::NotPossible);
        }
        Ok(offer.clone())
    }

    /// Gives what was bought, and notes who sold and who bought. The gold is
    /// with the right one already. Returns the offer with what is left of it.
    fn finish_deal(
        &mut self,
        id: CreatureId,
        by: &Tenant,
        mut offer: MarketOffer,
        amount: u16,
    ) -> MarketOffer {
        let accepted = self.deal(&offer, amount, DealEnd::Accepted);
        self.record(MarketDeal {
            character: by.character,
            sells: !offer.sells,
            end: DealEnd::Taken,
            ..accepted.clone()
        });
        self.record(accepted);
        offer.amount -= amount;
        let key = offer.key;
        if offer.type_id == TIBIA_COIN {
            self.trade_coins(&offer, by, amount);
        } else {
            let buyer = if offer.sells { by } else { &offer.by }.character;
            self.deliver_goods(buyer, (offer.type_id, offer.tier), amount);
        }
        if offer.amount == 0 {
            self.market.remove(key);
        } else {
            self.market.changed.insert(key);
            if let Some(kept) = self.market.offers.get_mut(&key) {
                kept.amount = offer.amount;
            }
        }
        self.traders.insert(id);
        offer
    }

    #[must_use]
    pub fn has_market_changes(&self) -> bool {
        let Market {
            changed,
            new_deals,
            coins,
            ..
        } = &self.market;
        !changed.is_empty() || !new_deals.is_empty() || !coins.is_empty()
    }

    /// What changed since the last call. It must be saved along with the
    /// [traders](Self::take_traders) and the [payments](Self::take_payments).
    pub fn take_market_changes(&mut self) -> MarketChanges {
        let changed = std::mem::take(&mut self.market.changed).into_iter();
        let offers = changed.map(|key| (key, self.market.offers.get(&key).cloned()));
        MarketChanges {
            offers: offers.collect(),
            deals: std::mem::take(&mut self.market.new_deals),
            coins: std::mem::take(&mut self.market.coins),
        }
    }
}
