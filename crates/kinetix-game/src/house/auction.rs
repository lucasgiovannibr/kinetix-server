// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How houses change hands: bids, transfers and rents. Players ask while the
//! world runs; what is due happens when it starts, as after a server save.
//!
//! ASSUMED(15.40): the limits and the order of the refusals are those of
//! Canary, which quotes the manual of the game.

use std::collections::HashMap;

use kinetix_core::{Attribute, Attributes, Funds, HouseOffer, ItemPlace, StoredItem, Tenant};

use super::{House, by_client_id};
use crate::{
    Creature, CreatureId, GameEvent, Player, World,
    item::{Item, Place},
};

const DAY: u64 = 24 * 60 * 60;
/// How long each rent lasts.
pub(super) const RENT_PERIOD: u64 = 30 * DAY;
/// Days an owner has to pay a rent, with a letter on each.
const WARNINGS: u8 = 7;
/// How long who did not pay a rent cannot get another house.
const DEBT_PERIOD: u64 = 30 * DAY;
/// Most houses of an account. Guildhalls are apart: one.
pub const MOST_HOUSES: usize = 3;
pub const MOST_GUILDHALLS: usize = 1;
const HIGHEST_BID: u64 = 10_000_000_000;
/// Days an auction runs after the first bid, and the second of the day it
/// ends. ASSUMED(15.40): around the server save.
const AUCTION_DAYS: u64 = 7;
const SAVE_TIME: u64 = 9 * 60 * 60;
/// Days ahead a house can be left or handed over (manual of the game, houses).
const FARTHEST_DATE: u64 = 30 * DAY;
const LEADER: u8 = 3;
const STAMPED_LETTER: u16 = 3506;

/// What a character who is not in the world gets, or pays if negative.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Payment {
    pub character: u32,
    /// For the bank.
    pub gold: i64,
    pub items: Vec<StoredItem>,
}

/// Answers to a bid, numbered as the client does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum BidAnswer {
    Fine = 0,
    Rookgaard = 3,
    RentDebt = 4,
    Premium = 5,
    NotGuildLeader = 6,
    NotAuctioned = 8,
    Ended = 9,
    TooLow = 10,
    OnlyOneBid = 11,
    TooManyHouses = 12,
    HasGuildhall = 14,
    NotEnoughMoney = 17,
    NotEnoughGuildMoney = 21,
    PendingTransfer = 22,
    Internal = 24,
}

/// Answers to who leaves a house or gives it to another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum TransferAnswer {
    Fine = 0,
    NotOwner = 2,
    NotGuildLeader = 3,
    NobodyWithThatName = 4,
    DateInThePast = 17,
    DateTooFar = 18,
    AlreadyTheOwner = 19,
    BiddingForHouse = 26,
    Internal = 32,
}

/// Answers to who agrees to get a house.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum AcceptAnswer {
    Fine = 0,
    NotNewOwner = 2,
    AlreadyBid = 3,
    PendingTransfer = 4,
    NotGuildLeader = 5,
    AlreadyAccepted = 7,
    Rookgaard = 8,
    Premium = 9,
    RentDebt = 10,
    TooManyHouses = 11,
    HasGuildhall = 13,
    NotEnoughMoney = 15,
    Internal = 19,
}

impl World {
    /// The house the client knows by a number.
    #[must_use]
    pub fn house_of_client(&self, client_id: u32) -> Option<&House> {
        self.house(by_client_id(&self.houses, client_id)?)
    }

    /// Houses, or guildhalls, of an account.
    #[must_use]
    pub fn houses_of_account(&self, account: u32, guildhalls: bool) -> usize {
        let owned = self.houses().filter(|house| {
            house.plan.is_guildhall == guildhalls
                && house.owner().is_some_and(|owner| owner.account == account)
        });
        owned.count()
    }

    /// Until when an account cannot get a house; zero if it can.
    #[must_use]
    pub fn rent_debt(&self, account: u32) -> u64 {
        let until = self.houses.debts.get(&account).copied().unwrap_or(0);
        if until > self.unix_time() { until } else { 0 }
    }

    /// The best bid of an account in the auctions.
    fn bid_of_account(&self, account: u32) -> Option<&House> {
        self.houses().find(|house| {
            let offer = house.record.offer.as_ref();
            house.owner().is_none() && offer.is_some_and(|offer| offer.by.account == account)
        })
    }

    fn awaits_house(&self, account: u32) -> bool {
        self.houses().any(|house| {
            let offer = house.record.offer.as_ref();
            house.owner().is_some()
                && offer.is_some_and(|offer| offer.accepted && offer.by.account == account)
        })
    }

    fn leads_guild(&self, id: CreatureId) -> bool {
        self.guild_rank(id).is_some_and(|rank| rank.level >= LEADER)
    }

    pub(crate) fn tenant(&self, id: CreatureId) -> Option<(Tenant, &Player)> {
        let creature = self.creature(id)?;
        let player = creature.player()?;
        let tenant = Tenant {
            character: player.character,
            account: player.account,
            name: creature.name.as_ref().into(),
        };
        Some((tenant, player))
    }

    /// Whether a player could bid for a house now.
    #[must_use]
    pub fn may_bid(&self, id: CreatureId, house: &House) -> BidAnswer {
        let Some((tenant, player)) = self.tenant(id) else {
            return BidAnswer::Internal;
        };
        let (record, account) = (&house.record, tenant.account);
        let now = self.unix_time();
        let own_bid = self.bid_of_account(account);
        let is_own = record
            .offer
            .as_ref()
            .is_some_and(|offer| offer.by.character == tenant.character);
        let is_hall = house.plan.is_guildhall;
        let owned = self.houses_of_account(account, is_hall);
        let price = record.offer.as_ref().map_or(0, |offer| offer.price);
        if record.owner.is_some() {
            BidAnswer::NotAuctioned
        } else if record.offer.is_some() && record.due <= now {
            BidAnswer::Ended
        } else if player.vocation == 0 {
            BidAnswer::Rookgaard
        } else if self.rent_debt(account) != 0 {
            BidAnswer::RentDebt
        } else if !player.is_premium(now) {
            BidAnswer::Premium
        } else if is_hall && !self.leads_guild(id) {
            BidAnswer::NotGuildLeader
        } else if self.awaits_house(account) {
            BidAnswer::PendingTransfer
        } else if own_bid.is_some_and(|other| other.plan.id != house.plan.id || !is_own) {
            BidAnswer::OnlyOneBid
        } else if is_hall && owned >= MOST_GUILDHALLS {
            BidAnswer::HasGuildhall
        } else if !is_hall && owned >= MOST_HOUSES {
            BidAnswer::TooManyHouses
        } else if own_bid.is_none() && self.payer(id, house, price).is_none() {
            not_enough(house)
        } else {
            BidAnswer::Fine
        }
    }

    /// Who would pay a bid and the first rent: the guild, by its number, or
    /// zero for the player. What an own bid keeps apart counts too.
    fn payer(&self, id: CreatureId, house: &House, bid: u64) -> Option<u32> {
        let rent = u64::from(house.plan.rent);
        let cost = bid.checked_add(rent)?;
        let character = self.tenant(id)?.0.character;
        let own = house.record.offer.as_ref();
        let own = own.filter(|offer| offer.by.character == character);
        let kept = |guild| match own {
            Some(offer) if offer.guild == guild => offer.limit.saturating_add(rent),
            _ => 0,
        };
        // The guild pays for its hall, and the leader only if it cannot.
        if house.plan.is_guildhall
            && let Some(guild) = self.guild_of(id)
            && guild.bank.saturating_add(kept(guild.id)) >= cost
        {
            return Some(guild.id);
        }
        (self.bank(id).saturating_add(kept(0)) >= cost).then_some(0)
    }

    /// Offers up to `limit` for a house. The answer tells also whether the
    /// player has now the best bid.
    pub fn bid(&mut self, id: CreatureId, client_id: u32, limit: u64) -> (BidAnswer, bool) {
        let Some((house, (tenant, _))) = self.house_of_client(client_id).zip(self.tenant(id))
        else {
            return (BidAnswer::Internal, false);
        };
        let answer = self.may_bid(id, house);
        if answer != BidAnswer::Fine {
            return (answer, false);
        }
        if limit > HIGHEST_BID {
            return (BidAnswer::Internal, false);
        }
        let number = house.plan.id;
        let best = house.record.offer.clone();
        let is_own = best
            .as_ref()
            .is_some_and(|best| best.by.character == tenant.character);
        let is_low = best.as_ref().is_some_and(|best| {
            // Who has the best bid may lower its limit, down to the price.
            limit < best.price || !is_own && limit == best.price
        });
        if is_low {
            return (BidAnswer::TooLow, false);
        }
        let Some(guild) = self.payer(id, house, limit) else {
            return (not_enough(house), false);
        };
        let price = match &best {
            Some(best) if !is_own && limit <= best.limit => {
                // The other one pays more and keeps the best bid.
                if let Some(house) = self.houses.all.get_mut(&number)
                    && let Some(offer) = &mut house.record.offer
                {
                    offer.price = limit;
                }
                self.houses.changed.insert(number);
                return (BidAnswer::Fine, false);
            }
            Some(best) if is_own => best.price,
            Some(best) => best.limit + 1,
            None => 0,
        };
        let cost = limit + u64::from(house.plan.rent);
        // Everything was checked: from here on nothing fails.
        if let Some(best) = &best {
            self.refund(number, best);
        }
        self.charge(id, guild, cost);
        let due = (self.unix_time() / DAY + AUCTION_DAYS) * DAY + SAVE_TIME;
        if let Some(house) = self.houses.all.get_mut(&number) {
            if best.is_none() {
                house.record.due = due;
            }
            house.record.offer = Some(HouseOffer {
                by: tenant,
                price,
                limit,
                guild,
                accepted: true,
            });
        }
        self.houses.changed.insert(number);
        (BidAnswer::Fine, true)
    }

    fn charge(&mut self, id: CreatureId, guild: u32, cost: u64) {
        match self.guild(guild).map(|guild| guild.bank) {
            Some(bank) => self.set_guild_bank(guild, bank.saturating_sub(cost)),
            None => self.set_bank(id, self.bank(id).saturating_sub(cost)),
        }
    }

    /// Gives back what an offer keeps apart: only in auctions is there a rent.
    pub(super) fn refund(&mut self, house: u32, offer: &HouseOffer) {
        let house = self.house(house).filter(|house| house.owner().is_none());
        let rent = house.map_or(0, |house| house.plan.rent);
        if offer.accepted {
            self.reimburse(&offer.by, offer.guild, offer.limit + u64::from(rent));
        }
    }

    /// Puts gold in the bank of a guild or, without one, of a character.
    fn reimburse(&mut self, tenant: &Tenant, guild: u32, gold: u64) {
        if gold == 0 {
            return;
        }
        if let Some(bank) = self.guild(guild).map(|guild| guild.bank) {
            return self.set_guild_bank(guild, bank.saturating_add(gold));
        }
        self.pay_character(tenant.character, gold);
    }

    /// Puts gold in the bank of a character, in the world or not.
    pub fn pay_character(&mut self, character: u32, gold: u64) {
        if let Some(id) = self.player_of(character) {
            return self.set_bank(id, self.bank(id).saturating_add(gold));
        }
        self.houses.payments.push(Payment {
            character,
            gold: i64::try_from(gold).unwrap_or(i64::MAX),
            items: Vec::new(),
        });
    }

    /// What characters who are not in the world have to get; the others get
    /// it now. It must be saved along with the houses that changed.
    pub fn take_payments(&mut self) -> Vec<Payment> {
        let payments = std::mem::take(&mut self.houses.payments).into_iter();
        let absent = payments.filter_map(|payment| {
            let Some(id) = self.player_of(payment.character) else {
                return Some(payment);
            };
            let bank = self.bank(id).saturating_add_signed(payment.gold);
            self.set_bank(id, bank);
            let refused = self.materialize(payment.items, |world, item| match item.place {
                ItemPlace::Kept(number) => world.keeps(id, number).map(Place::Inside),
                _ => None,
            });
            if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
                player.withheld.extend(refused);
            }
            self.collect_lamps(id);
            self.traders.insert(id);
            None
        });
        absent.collect()
    }

    /// Gives again something that could not be delivered yet.
    pub fn keep_payment(&mut self, payment: Payment) {
        self.houses.payments.push(payment);
    }

    /// Accounts that owe a rent since the last call, and until when.
    pub fn take_debts(&mut self) -> Vec<(u32, u64)> {
        let new = std::mem::take(&mut self.houses.new_debts).into_iter();
        let debts = new.filter_map(|account| Some((account, *self.houses.debts.get(&account)?)));
        debts.collect()
    }

    /// The house, if a player may decide what happens to it.
    fn owned(&self, id: CreatureId, client_id: u32) -> Result<&House, TransferAnswer> {
        let house = self.house_of_client(client_id);
        let house = house.ok_or(TransferAnswer::Internal)?;
        let character = self.tenant(id).map(|(tenant, _)| tenant.character);
        let owner = house.owner().map(|owner| owner.character);
        if owner.is_none() || owner != character {
            Err(TransferAnswer::NotOwner)
        } else if house.plan.is_guildhall && !self.leads_guild(id) {
            Err(TransferAnswer::NotGuildLeader)
        } else {
            Ok(house)
        }
    }

    /// Whether a player may hand a house over at all.
    ///
    /// # Errors
    /// Tells why not.
    pub fn may_transfer(&self, id: CreatureId, client_id: u32) -> Result<(), TransferAnswer> {
        self.owned(id, client_id).map(|_| ())
    }

    fn check_date(&self, date: u64) -> Result<(), TransferAnswer> {
        let now = self.unix_time();
        if date <= now {
            Err(TransferAnswer::DateInThePast)
        } else if date > now + FARTHEST_DATE {
            Err(TransferAnswer::DateTooFar)
        } else {
            Ok(())
        }
    }

    /// Leaves a house on a day to come.
    ///
    /// # Errors
    /// Tells why it is not possible.
    pub fn move_out(
        &mut self,
        id: CreatureId,
        client_id: u32,
        date: u64,
    ) -> Result<(), TransferAnswer> {
        let house = self.owned(id, client_id)?;
        if house.record.due != 0 {
            return Err(TransferAnswer::Internal);
        }
        self.check_date(date)?;
        self.agree(house.plan.id, date, None);
        Ok(())
    }

    /// Gives a house to another character on a day to come, if that one
    /// agrees to pay for it.
    ///
    /// # Errors
    /// Tells why it is not possible.
    pub fn transfer_house(
        &mut self,
        id: CreatureId,
        client_id: u32,
        to: Tenant,
        price: u64,
        date: u64,
    ) -> Result<(), TransferAnswer> {
        let house = self.owned(id, client_id)?;
        let owner = house.owner().ok_or(TransferAnswer::Internal)?;
        if owner.character == to.character {
            return Err(TransferAnswer::AlreadyTheOwner);
        }
        if house.record.due != 0 || price > HIGHEST_BID {
            return Err(TransferAnswer::Internal);
        }
        if self.bid_of_account(owner.account).is_some() {
            return Err(TransferAnswer::BiddingForHouse);
        }
        self.check_date(date)?;
        // Whether the other one may have it is seen when it agrees.
        let offer = HouseOffer {
            by: to,
            price,
            limit: price,
            guild: 0,
            accepted: false,
        };
        self.agree(house.plan.id, date, Some(offer));
        Ok(())
    }

    fn agree(&mut self, house: u32, due: u64, offer: Option<HouseOffer>) {
        if let Some(found) = self.houses.all.get_mut(&house) {
            found.record.due = due;
            found.record.offer = offer;
            self.houses.changed.insert(house);
        }
    }

    /// Changes one's mind about leaving a house, or about giving it.
    ///
    /// # Errors
    /// Tells why it is not possible.
    pub fn keep_house(
        &mut self,
        id: CreatureId,
        client_id: u32,
        transfers: bool,
    ) -> Result<(), TransferAnswer> {
        let house = self.owned(id, client_id)?;
        let offer = house.record.offer.clone();
        if house.record.due == 0 || offer.is_some() != transfers {
            return Err(TransferAnswer::Internal);
        }
        let house = house.plan.id;
        if let Some(offer) = offer {
            self.refund(house, &offer);
        }
        self.agree(house, 0, None);
        Ok(())
    }

    /// Whether a player could agree to get a house now.
    #[must_use]
    pub fn may_accept(&self, id: CreatureId, house: &House) -> AcceptAnswer {
        let Some((tenant, player)) = self.tenant(id) else {
            return AcceptAnswer::Internal;
        };
        let (Some(owner), Some(offer)) = (house.owner(), &house.record.offer) else {
            return AcceptAnswer::Internal;
        };
        let account = tenant.account;
        let is_hall = house.plan.is_guildhall;
        // One that stays in the same account does not count twice.
        let owned = match owner.account == account {
            true => 0,
            false => self.houses_of_account(account, is_hall),
        };
        if offer.by.character != tenant.character {
            AcceptAnswer::NotNewOwner
        } else if offer.accepted {
            AcceptAnswer::AlreadyAccepted
        } else if !player.is_premium(self.unix_time()) {
            AcceptAnswer::Premium
        } else if self.bid_of_account(account).is_some() {
            AcceptAnswer::AlreadyBid
        } else if self.awaits_house(account) {
            AcceptAnswer::PendingTransfer
        } else if player.vocation == 0 {
            AcceptAnswer::Rookgaard
        } else if self.rent_debt(account) != 0 {
            AcceptAnswer::RentDebt
        } else if is_hall && !self.leads_guild(id) {
            AcceptAnswer::NotGuildLeader
        } else if is_hall && owned >= MOST_GUILDHALLS {
            AcceptAnswer::HasGuildhall
        } else if !is_hall && owned >= MOST_HOUSES {
            AcceptAnswer::TooManyHouses
        } else if self.bank(id) < offer.limit {
            AcceptAnswer::NotEnoughMoney
        } else {
            AcceptAnswer::Fine
        }
    }

    /// Agrees to get a house, keeping its price apart. The rent is paid when it
    /// is due, as before.
    pub fn accept_house(&mut self, id: CreatureId, client_id: u32) -> AcceptAnswer {
        let Some(house) = self.house_of_client(client_id) else {
            return AcceptAnswer::Internal;
        };
        let answer = self.may_accept(id, house);
        if answer != AcceptAnswer::Fine {
            return answer;
        }
        let number = house.plan.id;
        let offer = self.houses.all.get_mut(&number);
        let Some(offer) = offer.and_then(|house| house.record.offer.as_mut()) else {
            return AcceptAnswer::Internal;
        };
        offer.accepted = true;
        let cost = offer.limit;
        self.houses.changed.insert(number);
        self.charge(id, 0, cost);
        answer
    }

    /// Refuses to get a house, even after having agreed.
    ///
    /// # Errors
    /// Fails if it was not offered to the player.
    pub fn reject_house(&mut self, id: CreatureId, client_id: u32) -> Result<(), TransferAnswer> {
        let house = self.house_of_client(client_id);
        let house = house.ok_or(TransferAnswer::Internal)?;
        let character = self.tenant(id).map(|(tenant, _)| tenant.character);
        let offer = house
            .record
            .offer
            .clone()
            .filter(|_| house.owner().is_some());
        let offer = offer.filter(|offer| Some(offer.by.character) == character);
        let offer = offer.ok_or(TransferAnswer::NotOwner)?;
        let house = house.plan.id;
        self.refund(house, &offer);
        self.agree(house, 0, None);
        Ok(())
    }

    /// Does everything that is due: auctions end, houses are left or handed
    /// over, who has no premium any more loses them, and rents are paid. Call
    /// it before anyone comes in, with what each owner has and who leads each
    /// guild.
    pub fn settle_houses(
        &mut self,
        mut funds: HashMap<u32, Funds>,
        leaders: &HashMap<u32, Tenant>,
    ) {
        let now = self.unix_time();
        let houses: Vec<u32> = self.houses.all.keys().copied().collect();
        for house in houses {
            self.forget_deleted(house);
            let Some(found) = self.house(house) else {
                continue;
            };
            let record = &found.record;
            if record.due != 0 && record.due <= now {
                let (owner, offer) = (record.owner.clone(), record.offer.clone());
                self.hand_house_over(house, owner, offer, &mut funds);
            }
            self.follow_leader(house, leaders);
            self.evict_without_premium(house, now, &funds);
            self.collect_rent(house, now, &mut funds);
        }
        self.events.clear();
    }

    /// Characters that do not exist any more have no houses.
    fn forget_deleted(&mut self, house: u32) {
        let is_gone = |tenant: &Tenant| tenant.name.is_empty();
        let Some(record) = self.house(house).map(|house| &house.record) else {
            return;
        };
        let owner_gone = record.owner.as_ref().is_some_and(is_gone);
        let offer = record.offer.clone();
        if let Some(offer) = offer.filter(|offer| is_gone(&offer.by)) {
            self.refund(house, &offer);
            self.agree(house, 0, None);
        }
        if owner_gone {
            self.set_house_owner(house, None);
        }
    }

    /// A guildhall belongs to whoever leads the guild, and to nobody when the
    /// guild is over.
    fn follow_leader(&mut self, house: u32, leaders: &HashMap<u32, Tenant>) {
        let Some(found) = self.houses.all.get_mut(&house) else {
            return;
        };
        let Some(owner) = found
            .record
            .owner
            .as_ref()
            .filter(|_| found.plan.is_guildhall)
        else {
            return;
        };
        let leads = |leader: &Tenant| leader.character == owner.character;
        if found.record.guild == 0 {
            let mut all = leaders.iter();
            // Someone who leads none got it from the staff.
            if let Some((guild, _)) = all.find(|(_, leader)| leads(leader)) {
                found.record.guild = *guild;
                self.houses.changed.insert(house);
            }
            return;
        }
        match leaders.get(&found.record.guild) {
            Some(leader) if leads(leader) => {}
            Some(leader) => {
                found.record.owner = Some(leader.clone());
                self.houses.changed.insert(house);
            }
            None => self.set_house_owner(house, None),
        }
    }

    /// Only accounts with premium keep a house; what is in it goes to the inbox
    /// (tibia.com, support, 83). Nothing happens if it is not known.
    /// ASSUMED(15.40): at the next start, after what was agreed for that day, as
    /// players tell.
    fn evict_without_premium(&mut self, house: u32, now: u64, funds: &HashMap<u32, Funds>) {
        let owner = self.house(house).and_then(House::owner);
        let own = owner.and_then(|owner| funds.get(&owner.character));
        let until = own.and_then(|own| own.premium_until);
        if until.is_some_and(|until| until <= now) {
            self.set_house_owner(house, None);
        }
    }

    fn hand_house_over(
        &mut self,
        house: u32,
        owner: Option<Tenant>,
        offer: Option<HouseOffer>,
        funds: &mut HashMap<u32, Funds>,
    ) {
        let offer = offer.filter(|offer| offer.accepted);
        let (Some(offer), leaves) = (offer, owner.is_some()) else {
            // It is left, unless the one it was offered to did not answer.
            let was_offered = self
                .house(house)
                .is_some_and(|house| house.record.offer.is_some());
            if was_offered {
                self.agree(house, 0, None);
            } else {
                self.set_house_owner(house, None);
            }
            return;
        };
        // The offer was paid already, so it is not given back.
        self.agree(house, 0, None);
        if leaves {
            self.pass_house_on(house, offer.by.clone());
        } else {
            self.set_house_owner(house, Some(offer.by.clone()));
        }
        let mut earn = |character, gold| {
            if let Some(funds) = funds.get_mut(&character) {
                funds.bank = funds.bank.saturating_add(gold);
            }
        };
        if leaves {
            if let Some(owner) = owner {
                earn(owner.character, offer.limit);
                self.reimburse(&owner, 0, offer.limit);
            }
        } else {
            let rest = offer.limit.saturating_sub(offer.price);
            if offer.guild == 0 {
                earn(offer.by.character, rest);
            }
            self.reimburse(&offer.by, offer.guild, rest);
        }
    }

    fn collect_rent(&mut self, house: u32, now: u64, funds: &mut HashMap<u32, Funds>) {
        let Some(found) = self.houses.all.get(&house) else {
            return;
        };
        let rent = u64::from(found.plan.rent);
        let Some(owner) = found.record.owner.clone() else {
            return;
        };
        if rent == 0 || found.record.paid_until > now {
            return;
        }
        let monthly = i64::from(found.plan.rent);
        let is_hall = found.plan.is_guildhall;
        let late = (now - found.record.paid_until) / DAY;
        let sent = found.record.warnings;
        let own = funds.entry(owner.character).or_default();
        let guild = self.guild(own.guild).filter(|_| is_hall);
        let guild = guild.filter(|guild| guild.bank >= rent);
        let guild = guild.map(|guild| (guild.id, guild.bank - rent));
        let paid = if let Some((guild, left)) = guild {
            self.set_guild_bank(guild, left);
            true
        } else if own.bank >= rent {
            own.bank -= rent;
            self.houses.payments.push(Payment {
                character: owner.character,
                gold: -monthly,
                items: Vec::new(),
            });
            true
        } else {
            false
        };
        if paid {
            if let Some(found) = self.houses.all.get_mut(&house) {
                // From the day it was due, or a late start would move it.
                let next = found.record.paid_until + RENT_PERIOD;
                found.record.paid_until = if next > now { next } else { now + RENT_PERIOD };
                found.record.warnings = 0;
            }
            self.houses.changed.insert(house);
        } else if u64::from(sent) > late {
            // Warned today already, however many times the server starts.
        } else if sent >= WARNINGS {
            self.houses.debts.insert(owner.account, now + DEBT_PERIOD);
            self.houses.new_debts.insert(owner.account);
            self.set_house_owner(house, None);
        } else {
            self.warn_about_rent(house, &owner, WARNINGS - sent);
            if let Some(found) = self.houses.all.get_mut(&house) {
                found.record.warnings = sent + 1;
            }
            self.houses.changed.insert(house);
        }
    }

    fn warn_about_rent(&mut self, house: u32, owner: &Tenant, days: u8) {
        let Some(house) = self.house(house) else {
            return;
        };
        let text = format!(
            "Warning!\nThe monthly rent of {} gold for your house \"{}\" is payable. \
             Have it within {days} days or you will lose this house.",
            house.plan.rent, house.plan.name
        );
        let mut attributes = Attributes::default();
        attributes.set(Attributes::TEXT, Attribute::Text(text.into()));
        let letter = Item {
            id: self.items.new_id(),
            type_id: STAMPED_LETTER,
            count: 1,
            attributes: Some(Box::new(attributes)),
            contents: None,
        };
        let items = self.stored([(ItemPlace::Kept(ItemPlace::INBOX), &letter)]);
        self.houses.payments.push(Payment {
            character: owner.character,
            gold: 0,
            items,
        });
    }

    /// The houses one has to do with, as the client lists them.
    #[must_use]
    pub fn is_concerned(&self, id: CreatureId, house: &House) -> bool {
        let character = self
            .creature(id)
            .and_then(Creature::player)
            .map(|it| it.character);
        let owner = house.owner().map(|owner| owner.character);
        let offer = house.record.offer.as_ref().map(|offer| offer.by.character);
        character.is_some() && (owner == character || offer == character)
    }

    /// Tells everyone that the houses for sale are others.
    pub fn tell_houses_changed(&mut self) {
        self.tell_once(GameEvent::HousesChanged);
    }
}

fn not_enough(house: &House) -> BidAnswer {
    if house.plan.is_guildhall {
        BidAnswer::NotEnoughGuildMoney
    } else {
        BidAnswer::NotEnoughMoney
    }
}
