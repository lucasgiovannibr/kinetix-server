// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The Exaltation Forge, as its window shows it.

use std::collections::BTreeMap;

use kinetix_game::{CreatureId, ForgeOrder, ForgeStock, ForgeWork, Forging, World, forge_costs};
use kinetix_protocol::{
    self as protocol, ForgeEntry, ForgeGroup, ForgeItem, ForgeRequest, ForgeResult, ForgeView,
    Resource, TierPrice,
};

use super::{Game, session::Session, trade};

/// Entries the client asks for in each page of the history.
const PER_PAGE: usize = 9;

impl Game {
    pub fn act_on_forge(&mut self, id: CreatureId, request: ForgeRequest) {
        let order = match request {
            ForgeRequest::Fuse {
                converges,
                first,
                tier,
                second,
                luck_core,
                safety_core,
            } => ForgeOrder::Fuse {
                first,
                tier,
                second,
                luck_core,
                safety_core,
                converges,
            },
            ForgeRequest::Transfer {
                converges,
                from,
                tier,
                to,
            } => ForgeOrder::Transfer {
                from,
                tier,
                to,
                converges,
            },
            ForgeRequest::MakeSlivers => ForgeOrder::MakeSlivers,
            ForgeRequest::MakeCore => ForgeOrder::MakeCore,
            ForgeRequest::RaiseLimit => ForgeOrder::RaiseLimit,
        };
        self.world.borrow_mut().use_forge(id, order);
    }

    pub fn show_forge_history(&mut self, id: CreatureId, page: u16) {
        let world = self.world.borrow();
        let mut clients = self.clients.get();
        let Some(session) = clients.by_player.get_mut(&id) else {
            return;
        };
        let forge = world.forge(id);
        let history = forge.map_or(&[][..], |forge| forge.history.as_slice());
        let pages = u16::try_from(history.len().div_ceil(PER_PAGE).max(1)).unwrap_or(u16::MAX);
        let page = page.min(pages - 1);
        let there = history.iter().rev();
        let there = there.skip(usize::from(page) * PER_PAGE).take(PER_PAGE);
        let entries: Vec<_> = there
            .map(|done| ForgeEntry {
                at: u32::try_from(done.at).unwrap_or(u32::MAX),
                work: done.work as u8,
                text: world.tell_forging(done),
                lucky: !matches!(done.luck as u8, 0 | 8),
            })
            .collect();
        session.write(|writer| protocol::forge_history(writer, page, pages, &entries));
    }
}

fn item(stock: &ForgeStock) -> ForgeItem {
    ForgeItem {
        type_id: stock.type_id,
        tier: stock.tier,
        units: stock.units,
    }
}

fn view_of(stock: &[ForgeStock], level: u8) -> ForgeView {
    let chosen = |fits: &dyn Fn(&ForgeStock) -> bool| -> Vec<ForgeItem> {
        stock.iter().filter(|it| fits(it)).map(item).collect()
    };
    let mut places: BTreeMap<u8, Vec<ForgeItem>> = BTreeMap::new();
    for it in stock.iter().filter(|it| it.converges() && it.can_rise()) {
        places.entry(it.place).or_default().push(item(it));
    }
    let mut transfers = Vec::new();
    for giver in stock.iter().filter(|it| it.tier > 1) {
        transfers.push(ForgeGroup {
            givers: vec![item(giver)],
            takers: chosen(&|it| it.class == giver.class && it.tier == 0),
        });
    }
    let converged = ForgeGroup {
        givers: chosen(&|it| it.converges() && it.tier > 0),
        takers: chosen(&|it| it.converges() && it.tier == 0),
    };
    let any = !converged.givers.is_empty() || !converged.takers.is_empty();
    ForgeView {
        fusions: chosen(&|it| it.units >= 2 && it.can_rise()),
        converged_fusions: places.into_values().collect(),
        transfers,
        converged_transfers: any.then_some(converged).into_iter().collect(),
        level,
    }
}

pub fn write_window(session: &mut Session, world: &World, id: CreatureId) {
    let level = world.forge(id).map_or(0, kinetix_game::Forge::level);
    let view = view_of(&world.forge_stock(id), level);
    trade::write_money(session, world, id);
    write_parts(session, world, id);
    session.write(|writer| protocol::forge(writer, &view));
    write_prices(session, world, id);
}

/// What the forge charges and how much dust fits, which other windows show too.
pub fn write_prices(session: &mut Session, world: &World, id: CreatureId) {
    let level = world.forge(id).map_or(0, kinetix_game::Forge::level);
    let classes = forge_costs().map(|(class, costs)| {
        let prices = costs.iter().map(|cost| TierPrice {
            gold: cost.gold,
            cores: cost.cores,
            converged_fusion: cost.converged_fusion,
            converged_transfer: cost.converged_transfer,
        });
        (class, prices.collect())
    });
    let classes: Vec<_> = classes.collect();
    session.write(|writer| protocol::forge_prices(writer, &classes, level));
}

/// Dust, slivers and cores.
pub fn write_parts(session: &mut Session, world: &World, id: CreatureId) {
    let dust = world.forge(id).map_or(0, |forge| forge.dust);
    let [slivers, cores] = world.forge_parts(id);
    session.write(|writer| {
        protocol::resource(writer, Resource::Dust, dust.into());
        protocol::resource(writer, Resource::Slivers, slivers.into());
        protocol::resource(writer, Resource::Cores, cores.into());
    });
}

/// Conversions have no result to show, only what is left.
pub fn write_result(session: &mut Session, done: &Forging) {
    let (transfers, risen) = match done.work {
        ForgeWork::Conversion => return,
        ForgeWork::Fusion | ForgeWork::ConvergedFusion => (false, done.tier + 1),
        ForgeWork::Transfer => (true, done.tier.saturating_sub(1)),
        ForgeWork::ConvergedTransfer => (true, done.tier),
    };
    let [mut first, mut second] = done.items;
    if done.work == ForgeWork::ConvergedFusion {
        // The client shows on the right the one that stays.
        std::mem::swap(&mut first, &mut second);
    }
    let result = ForgeResult {
        transfers,
        converges: done.work.converges(),
        worked: done.worked,
        left: (first, done.tier),
        right: (second, risen),
        luck: done.luck as u8,
        cores: done.spared,
    };
    session.write(|writer| protocol::forge_result(writer, &result));
}
