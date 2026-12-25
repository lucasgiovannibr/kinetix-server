// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The market, as its window shows it.

use kinetix_core::{DealEnd, MarketDeal, MarketOffer, OfferKey};
use kinetix_data::items::Extra;
use kinetix_game::{Creature, CreatureId, MarketOrder, Refusal, Sheet, Step, World};
use kinetix_protocol::{
    self as protocol, MarketAction, MarketDayView, MarketPage, OfferId, OfferState, OfferView,
    Resource, Ware,
};

use super::{Game, session::Session};

impl Game {
    pub fn act_on_market(&mut self, id: CreatureId, action: MarketAction) {
        let mut world = self.world.borrow_mut();
        let page = match action {
            MarketAction::Leave => return world.leave_market(id),
            MarketAction::ShowHistory => Ok(MarketPage::History),
            MarketAction::ShowOwnOffers => Ok(MarketPage::OwnOffers),
            MarketAction::Browse(ware) => Ok(MarketPage::Type(ware)),
            MarketAction::Offer {
                sells,
                ware,
                amount,
                price,
                anonymous,
            } => {
                let order = MarketOrder {
                    sells,
                    type_id: ware.type_id,
                    tier: ware.tier.unwrap_or(0),
                    amount,
                    price,
                    anonymous,
                };
                match world.make_offer(id, order) {
                    // It is shown once the coins are paid.
                    Ok(Step::Paying) => return,
                    made => made.map(|_| MarketPage::Type(ware)),
                }
            }
            MarketAction::Cancel(offer) => world
                .cancel_offer(id, key(offer))
                .map(|_| MarketPage::OwnOffers),
            MarketAction::Accept { offer, amount } => {
                match world.accept_offer(id, key(offer), amount) {
                    Ok(Step::Paying) => return,
                    Ok(Step::Done(offer)) => {
                        let ware = ware(&world, offer.type_id, offer.tier);
                        Ok(MarketPage::Type(ware))
                    }
                    Err(reason) => Err(reason),
                }
            }
        };
        let changed = !matches!(
            action,
            MarketAction::ShowHistory | MarketAction::ShowOwnOffers | MarketAction::Browse(_)
        );
        drop(world);
        self.show_market(id, page, changed);
    }

    /// Shows what became of an offer that had to wait for coins.
    pub(super) fn show_deal(&mut self, id: CreatureId, result: Result<MarketOffer, Refusal>) {
        let world = self.world.borrow();
        let page = result.map(|offer| MarketPage::Type(ware(&world, offer.type_id, offer.tier)));
        drop(world);
        self.show_market(id, page, true);
    }

    fn show_market(&mut self, id: CreatureId, page: Result<MarketPage, Refusal>, changed: bool) {
        let mut world = self.world.borrow_mut();
        let page = match page {
            Ok(page) => page,
            Err(reason) => return world.refuse(id, reason),
        };
        // Whoever is not in it sees nothing of it.
        if !world.is_in_market(id) {
            return;
        }
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            if changed {
                write_market(session, &world, id);
            }
            write_page(session, &world, id, page);
        }
    }
}

fn key(offer: OfferId) -> OfferKey {
    OfferKey {
        ends_at: offer.time,
        number: offer.number,
    }
}

fn ware(world: &World, type_id: u16, tier: u8) -> Ware {
    let kind = world.item_types().get(type_id);
    Ware {
        type_id,
        tier: kind
            .is_some_and(|kind| kind.extra == Extra::Tier)
            .then_some(tier),
    }
}

/// Opens the market for a player, with what it could sell.
pub fn write_market(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let goods = world.market_goods(id).into_iter();
    let goods: Vec<_> = goods
        .map(|((type_id, tier), amount)| {
            let amount = u16::try_from(amount).unwrap_or(u16::MAX);
            (ware(world, type_id, tier), amount)
        })
        .collect();
    let own = u8::try_from(world.offers_of(player.character).count()).unwrap_or(u8::MAX);
    session.write(|writer| protocol::market(writer, own, &goods));
    let bank = world.bank(id);
    let purse = world.wealth(id).saturating_sub(bank);
    session.write(|writer| protocol::resource(writer, Resource::Bank, bank));
    session.write(|writer| protocol::resource(writer, Resource::Purse, purse));
}

fn write_page(session: &mut Session, world: &World, id: CreatureId, page: MarketPage) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let views: Vec<_> = match page {
        MarketPage::History => {
            let deals = world.deals_of(player.character).iter().rev().take(MOST);
            let deals = (1..).zip(deals);
            deals
                .map(|(number, deal)| (deal.sells, deal_view(world, deal, number)))
                .collect()
        }
        MarketPage::OwnOffers => world
            .offers_of(player.character)
            .map(|offer| (offer.sells, offer_view(world, offer)))
            .collect(),
        MarketPage::Type(ware) => world
            .offers_for(ware.type_id, ware.tier.unwrap_or(0))
            .take(MOST)
            .map(|offer| (offer.sells, offer_view(world, offer)))
            .collect(),
    };
    let side = |sells| {
        let side = views.iter().filter(|(kind, _)| *kind == sells);
        side.map(|(_, view)| *view).collect::<Vec<_>>()
    };
    let (buys, sells) = (side(false), side(true));
    if let MarketPage::Type(ware) = page {
        write_details(session, world, ware);
    }
    session.write(|writer| protocol::market_offers(writer, page, [&buys, &sells]));
}

/// Most offers shown at once: a message has a limit.
/// ASSUMED(15.40): the official limit is not known.
const MOST: usize = 1000;

fn offer_view<'a>(world: &World, offer: &'a MarketOffer) -> OfferView<'a> {
    OfferView {
        id: OfferId {
            time: offer.key.ends_at,
            number: offer.key.number,
        },
        ware: ware(world, offer.type_id, offer.tier),
        amount: offer.amount,
        price: offer.price,
        by: if offer.anonymous {
            "Anonymous"
        } else {
            &offer.by.name
        },
        state: OfferState::Active,
    }
}

fn deal_view(world: &World, deal: &MarketDeal, number: u16) -> OfferView<'static> {
    OfferView {
        id: OfferId {
            time: deal.at,
            number,
        },
        ware: ware(world, deal.type_id, deal.tier),
        amount: deal.amount,
        price: deal.price,
        by: "",
        state: match deal.end {
            DealEnd::Cancelled => OfferState::Cancelled,
            DealEnd::Expired => OfferState::Expired,
            DealEnd::Accepted | DealEnd::Taken => OfferState::Accepted,
        },
    }
}

fn write_details(session: &mut Session, world: &World, ware: Ware) {
    let tier = ware.tier.unwrap_or(0);
    let sheet = world.sheet(ware.type_id, tier);
    let side = |side: usize| {
        let days = world.market_days(ware.type_id, tier).iter();
        let days = days.filter_map(|day| day.sides.get(side));
        let days = days.filter(|sum| sum.deals > 0).map(|sum| MarketDayView {
            deals: sum.deals,
            total: sum.total,
            highest: sum.highest,
            lowest: sum.lowest,
        });
        days.collect::<Vec<_>>()
    };
    let (bought, sold) = (side(0), side(1));
    session.write(|writer| {
        protocol::market_details(writer, ware, details(&sheet), [&bought, &sold]);
    });
}

fn details(sheet: &Sheet) -> [&str; protocol::MARKET_DETAILS] {
    [
        &sheet.armor,
        &sheet.attack,
        &sheet.capacity,
        &sheet.defense,
        &sheet.description,
        &sheet.duration,
        &sheet.protection,
        &sheet.level,
        &sheet.magic_level,
        &sheet.wielders,
        &sheet.spell,
        &sheet.skills,
        &sheet.charges,
        &sheet.arm,
        &sheet.weight,
        &sheet.augments,
        &sheet.imbuements,
        &sheet.magic_shield,
        &sheet.cleave,
        &sheet.reflect,
        &sheet.perfect_shot,
        &sheet.classification,
        &sheet.bond,
        &sheet.mantra,
        &sheet.imbuement,
        &sheet.tier,
    ]
}

/// What types are worth, which the client shows with the loot.
pub fn write_prices(session: &mut Session, world: &World) {
    let prices = world.market_prices();
    let prices: Vec<_> = prices
        .map(|((type_id, tier), price)| (ware(world, type_id, tier), price))
        .collect();
    session.write(|writer| protocol::market_prices(writer, &prices));
}
