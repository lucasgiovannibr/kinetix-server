// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Buying from NPCs and selling to them. Paying and receiving are one
//! operation: either both happen or none.

use std::sync::Arc;

use crate::{
    Creature, CreatureId, GameEvent, Good, ItemHandle, Refusal, Trigger, World,
    item::{FULL_STACK, Place},
    money::GOLD,
};

/// The bag things are put in, and what it costs (tibia.com, manual, trading).
const BAG: u16 = 21411;
const BAG_PRICE: u64 = 20;
const BAG_PLACES: u32 = 20;
/// Most units in one deal, of what comes in piles and of what does not.
/// CipSoft told, before the summer update of 2022, that of stackable items
/// the limit went from 100 to 10,000.
const MOST_IN_PILES: u16 = 10_000;
const MOST_APART: u16 = 100;
/// Milliseconds between two deals.
/// ASSUMED(15.40): the pause of Canary.
const PAUSE: u64 = 250;
/// Most things a purchase leaves on a tile.
const MOST_ON_TILE: usize = 30;

/// The shop window a player has open.
#[derive(Clone, Debug)]
pub struct Shop {
    pub npc: CreatureId,
    pub goods: Arc<[Good]>,
}

/// What a player wants from an NPC, or gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Deal {
    pub type_id: u16,
    /// Fluid or charges, for the types that have them.
    pub amount: u16,
    pub count: u16,
    /// Buying: drops what cannot be carried. Selling: keeps what is worn.
    pub option: bool,
    pub in_bags: bool,
}

/// How a purchase went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Bought {
    pub count: u32,
    pub bags: u32,
    /// In the currency of the NPC, and in gold for the bags.
    pub price: u64,
    pub bags_price: u64,
}

/// No NPC pays more for something than it asks for it: buying and selling in
/// turns would make money out of nothing.
pub(crate) fn fair(mut goods: Vec<Good>) -> Arc<[Good]> {
    for index in 0..goods.len() {
        let Some(good) = goods.get(index) else { break };
        let asked = goods
            .iter()
            .filter(|other| {
                other.type_id == good.type_id && other.amount == good.amount && other.price > 0
            })
            .map(|other| other.price)
            .min();
        if let Some(asked) = asked
            && let Some(good) = goods.get_mut(index)
        {
            good.offer = good.offer.min(asked);
        }
    }
    goods.into()
}

impl World {
    #[must_use]
    pub fn shop_of(&self, id: CreatureId) -> Option<&Shop> {
        self.creature(id)?.player()?.shop.as_ref()
    }

    /// Shows the goods of an NPC to a player: all that it has or only these.
    pub fn open_shop(&mut self, npc: CreatureId, id: CreatureId, goods: Option<Vec<Good>>) -> bool {
        let Some(keeper) = self.creature(npc).and_then(Creature::npc) else {
            return false;
        };
        if !self.is_near_enough_to_talk(npc, id) {
            return false;
        }
        let goods = goods.map_or_else(|| Arc::clone(&keeper.kind.goods), fair);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        if goods.is_empty() {
            return false;
        }
        player.shop = Some(Shop { npc, goods });
        self.emit(GameEvent::ShopShown { id });
        true
    }

    pub fn close_shop(&mut self, id: CreatureId) {
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut);
        if player.is_some_and(|player| player.shop.take().is_some()) {
            self.emit(GameEvent::ShopClosed { id });
        }
    }

    /// Whether a player may see and trade something.
    #[must_use]
    pub fn may_trade(&self, id: CreatureId, good: &Good) -> bool {
        good.needs.as_ref().is_none_or(|(name, least)| {
            let player = self.creature(id).and_then(Creature::player);
            let value = player.and_then(|player| player.data.get(name));
            value
                .and_then(kinetix_core::Data::whole)
                .is_some_and(|value| value >= *least)
        })
    }

    fn good(
        &self,
        id: CreatureId,
        type_id: u16,
        amount: Option<u16>,
        price: impl Fn(&Good) -> u32,
    ) -> Option<(CreatureId, u32, u16)> {
        let shop = self.shop_of(id)?;
        let kind = self.types.get(type_id)?;
        // Only fluids are told apart by their amount.
        let told_apart = kind.extra == kinetix_data::items::Extra::Fluid;
        let good = shop.goods.iter().find(|good| {
            good.type_id == type_id
                && price(good) > 0
                && (!told_apart || amount.is_none_or(|amount| amount == good.amount))
                && self.may_trade(id, good)
        })?;
        Some((shop.npc, price(good), good.amount))
    }

    fn check_deal(&mut self, id: CreatureId, deal: Deal) -> Result<(), Refusal> {
        let kind = self.types.get(deal.type_id).ok_or(Refusal::NotPossible)?;
        let most = if kind.stackable() {
            MOST_IN_PILES
        } else {
            MOST_APART
        };
        if deal.count == 0 || deal.count > most {
            return Err(Refusal::NotPossible);
        }
        let npc = self.shop_of(id).ok_or(Refusal::NotPossible)?.npc;
        if !self.is_near_enough_to_talk(npc, id) {
            self.close_shop(id);
            return Err(Refusal::TooFarAway);
        }
        let now = self.now;
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut);
        let player = player.ok_or(Refusal::NotPossible)?;
        if now < player.may_deal_at {
            return Err(Refusal::Exhausted);
        }
        player.may_deal_at = now + PAUSE;
        Ok(())
    }

    /// A player asks to buy something of the open shop. Whoever takes the
    /// [`Trigger::Buying`] calls [`deliver`](Self::deliver).
    ///
    /// # Errors
    /// Tells why it is not possible.
    pub fn buy(&mut self, id: CreatureId, deal: Deal) -> Result<(), Refusal> {
        self.check_deal(id, deal)?;
        let (npc, price, _) = self
            .good(id, deal.type_id, Some(deal.amount), |good| good.price)
            .ok_or(Refusal::NotPossible)?;
        self.triggers.push_back(Trigger::Buying {
            id,
            npc,
            deal,
            price: u64::from(price) * u64::from(deal.count),
        });
        Ok(())
    }

    /// Takes the money and gives the goods.
    ///
    /// # Errors
    /// Tells why it is not possible; nothing changes.
    pub fn deliver(&mut self, id: CreatureId, deal: Deal) -> Result<Bought, Refusal> {
        if deal.count == 0 {
            return Err(Refusal::NotPossible);
        }
        let (npc, price, amount) = self
            .good(id, deal.type_id, Some(deal.amount), |good| good.price)
            .ok_or(Refusal::NotPossible)?;
        let keeper = self.creature(npc).and_then(Creature::npc);
        let currency = keeper.ok_or(Refusal::NotPossible)?.kind.currency;
        let kind = *self.types.get(deal.type_id).ok_or(Refusal::NotPossible)?;
        if !kind.takeable {
            return Err(Refusal::CannotTake);
        }
        let count = u32::from(deal.count);
        let piles = if kind.stackable() {
            count.div_ceil(FULL_STACK.into())
        } else {
            count
        };
        let bags = if deal.in_bags {
            piles.div_ceil(BAG_PLACES)
        } else {
            0
        };
        let bought = Bought {
            count,
            bags,
            price: u64::from(price) * u64::from(count),
            bags_price: u64::from(bags) * BAG_PRICE,
        };
        self.check_funds(id, currency, bought)?;
        if deal.option {
            let here = self.creature(id).ok_or(Refusal::NotPossible)?.position;
            let loose = if bags > 0 { bags } else { piles };
            let dropped = loose.saturating_sub(self.free_places(id)) as usize;
            if dropped > 0 && self.things_at(here) + dropped > MOST_ON_TILE {
                return Err(Refusal::NoRoom);
            }
        } else if bags > 0 {
            let bag = self.types.get(BAG).map_or(0, |bag| u64::from(bag.weight));
            let weight = u64::from(kind.weight) * u64::from(count) + bag * u64::from(bags);
            self.check_room(id, &[(BAG, bags)], Some(weight))?;
        } else {
            self.check_room(id, &[(deal.type_id, count)], None)?;
        }
        // Nothing below can fail for a reason the player could cause.
        if currency == GOLD {
            self.pay(id, bought.price + bought.bags_price, true)?;
        } else {
            let price = u32::try_from(bought.price).map_err(|_| Refusal::NotEnoughMoney)?;
            self.take_carried(id, currency, price, None)?;
            self.pay(id, bought.bags_price, true)?;
        }
        self.hand_goods(id, deal, amount, bags);
        Ok(bought)
    }

    fn check_funds(&self, id: CreatureId, currency: u16, bought: Bought) -> Result<(), Refusal> {
        let enough = if currency == GOLD {
            self.wealth(id) >= bought.price + bought.bags_price
        } else {
            u64::from(self.count_carried(id, currency, None)) >= bought.price
                && self.wealth(id) >= bought.bags_price
        };
        enough.then_some(()).ok_or(Refusal::NotEnoughMoney)
    }

    fn hand_goods(&mut self, id: CreatureId, deal: Deal, amount: u16, bags: u32) {
        let kind = self.types.get(deal.type_id).copied().unwrap_or_default();
        let mut left = u32::from(deal.count);
        let mut bag: Option<(ItemHandle, u32)> = None;
        let mut filled = 0;
        while left > 0 {
            let units = match kind.extra {
                kinetix_data::items::Extra::Count => {
                    u16::try_from(left).unwrap_or(FULL_STACK).min(FULL_STACK)
                }
                kinetix_data::items::Extra::Fluid => amount,
                _ => amount.max(self.types.charges(deal.type_id)).max(1),
            };
            let Some(item) = self.create_item(deal.type_id, units) else {
                return;
            };
            left -= if kind.stackable() { units.into() } else { 1 };
            if bags == 0 {
                self.hand_bought(id, item, deal.option);
                continue;
            }
            if bag.is_none_or(|(_, held)| held == BAG_PLACES) {
                if let Some((full, _)) = bag.take() {
                    self.hand_bought(id, full, deal.option);
                }
                bag = self.create_item(BAG, 1).map(|bag| (bag, 0));
                filled += 1;
                debug_assert!(filled <= bags, "every bag was paid for");
            }
            let inside = bag
                .as_mut()
                .map(|(bag, held)| {
                    *held += 1;
                    *bag
                })
                .and_then(|bag| self.item_of(bag)?.contents());
            if inside.is_none_or(|inside| self.put_inside(inside, item).is_err()) {
                self.hand_bought(id, item, deal.option);
            }
        }
        if let Some((last, _)) = bag {
            self.hand_bought(id, last, deal.option);
        }
    }

    /// Without leave to drop it, what lost its place to the change of the
    /// payment waits in the inbox.
    fn hand_bought(&mut self, id: CreatureId, item: ItemHandle, may_drop: bool) {
        if may_drop || (self.hand_over(id, item).is_err() && self.put_in_inbox(id, item).is_err()) {
            self.hand_or_drop(id, item);
        }
    }

    /// Gives something already paid for: to the player or, without room, to
    /// the ground below.
    pub(crate) fn hand_or_drop(&mut self, id: CreatureId, item: ItemHandle) {
        let weight = self.weight_of(item).unwrap_or(0);
        if weight <= self.free_capacity(id).into() && self.hand_over(id, item).is_ok() {
            return;
        }
        if let Some(here) = self.creature(id).map(Creature::position) {
            // There is always ground below a player.
            let _ = self.lay_down(here, item);
        }
    }

    /// Sells to the NPC of the open shop as much as there is, up to what was
    /// asked.
    ///
    /// # Errors
    /// Tells why it is not possible; nothing changes.
    pub fn sell(&mut self, id: CreatureId, deal: Deal) -> Result<(), Refusal> {
        self.check_deal(id, deal)?;
        let (npc, price, _) = self
            .good(id, deal.type_id, None, |good| good.offer)
            .ok_or(Refusal::NotPossible)?;
        let keeper = self.creature(npc).and_then(Creature::npc);
        let currency = keeper.ok_or(Refusal::NotPossible)?.kind.currency;
        let found = self.sellable(id, deal.type_id, deal.option);
        let mut left = u32::from(deal.count);
        let mut sold = 0;
        for (place, number, units) in found {
            if left == 0 {
                break;
            }
            let taken = left.min(u32::from(units));
            let whole = if self.stacks(deal.type_id) {
                u16::try_from(taken).unwrap_or(units)
            } else {
                u16::MAX
            };
            if let Some(item) = self.take(place, number, whole) {
                self.destroy(item);
                left -= taken;
                sold += taken;
            }
        }
        if sold == 0 {
            return Err(Refusal::NothingToSell);
        }
        self.traders.insert(id);
        let total = u64::from(price) * u64::from(sold);
        if currency == GOLD {
            self.earn(id, total);
        } else {
            self.hand_currency(id, currency, total);
        }
        self.tell_load_changed(id);
        self.triggers.push_back(Trigger::Sold {
            id,
            npc,
            deal,
            count: sold,
            price: total,
        });
        Ok(())
    }

    fn hand_currency(&mut self, id: CreatureId, currency: u16, total: u64) {
        let mut left = total;
        while left > 0 {
            let units = if self.stacks(currency) {
                u16::try_from(left).unwrap_or(FULL_STACK).min(FULL_STACK)
            } else {
                1
            };
            let Some(item) = self.create_item(currency, units) else {
                return;
            };
            self.hand_or_drop(id, item);
            left -= u64::from(units);
        }
    }

    pub(crate) fn stacks(&self, type_id: u16) -> bool {
        self.types.get(type_id).is_some_and(|kind| kind.stackable())
    }

    /// What a player could sell of a type: nothing improved in any
    /// way. Bags with things inside are not among what is carried of a type.
    fn sellable(&self, id: CreatureId, type_id: u16, keeps_worn: bool) -> Vec<(Place, u64, u16)> {
        self.carried_of(id, type_id, None)
            .filter(|&(place, number, _)| {
                let worn = matches!(place, Place::Body(..));
                let improved = self.item(place, number).is_none_or(|item| {
                    let mut attributes = item.attributes().into_iter();
                    attributes.any(kinetix_core::Attributes::is_improved) || self.is_bound(item)
                });
                !(worn && keeps_worn || improved)
            })
            .collect()
    }

    /// How many of each thing the open shop buys a player could sell.
    #[must_use]
    pub fn sellable_goods(&self, id: CreatureId) -> Vec<(u16, u32)> {
        let Some(shop) = self.shop_of(id) else {
            return Vec::new();
        };
        let mut found: Vec<(u16, u32)> = Vec::new();
        for good in shop.goods.iter().filter(|good| good.offer > 0) {
            if found.iter().any(|&(type_id, _)| type_id == good.type_id) {
                continue;
            }
            let count = self
                .sellable(id, good.type_id, false)
                .iter()
                .map(|&(_, _, units)| u32::from(units))
                .sum();
            if count > 0 {
                found.push((good.type_id, count));
            }
        }
        found
    }
}
