// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the analysers of the client are told.

use kinetix_game::{CreatureId, Impact, Look, PartyId, Slain, World};
use kinetix_protocol::{self as protocol, HuntRequest, HunterLine};

use super::{Game, clients::Sessions, session::Session, status::client_element, view};

/// ASSUMED(15.40): the name for damage without an author is that of Canary.
const NOBODY: &str = "(other)";

impl Game {
    pub(super) fn act_on_hunt(&mut self, id: CreatureId, request: &HuntRequest) {
        let mut world = self.world.borrow_mut();
        match request {
            HuntRequest::Reset => world.reset_hunt(id),
            HuntRequest::PriceByLeader(by_leader) => world.price_hunt_by_leader(id, *by_leader),
            HuntRequest::Prices(prices) => world.set_hunt_prices(id, prices),
        }
    }
}

impl Sessions {
    /// Shows everyone in a party how the hunt goes.
    pub(super) fn show_hunt(&mut self, world: &World, party: PartyId) {
        let (Some(hunt), Some(party)) = (world.hunt(party), world.party(party)) else {
            return;
        };
        let lines = hunt.hunters.iter().map(|it| HunterLine {
            number: it.number,
            name: &it.name,
            in_party: it.in_party,
            loot: it.loot,
            supplies: it.supplies,
            damage: it.damage,
            healing: it.healing,
        });
        let lines: Vec<_> = lines.collect();
        for member in party.people() {
            if let Some(session) = self.by_player.get_mut(member) {
                session.write(|writer| {
                    let (seconds, leader) = (hunt.seconds, hunt.leader);
                    protocol::party_hunt(writer, seconds, leader, hunt.by_leader, &lines);
                });
            }
        }
    }
}

pub fn write_impact(session: &mut Session, impact: &Impact) {
    session.write(|writer| match impact {
        Impact::Healed(amount) => protocol::healing_done(writer, *amount),
        Impact::Dealt {
            physical,
            other,
            element,
        } => protocol::damage_done(writer, *physical, *other, client_element(*element)),
        Impact::Received {
            amount,
            element,
            by,
        } => {
            let by = by.as_deref().unwrap_or(NOBODY);
            protocol::damage_taken(writer, *amount, client_element(*element), by);
        }
    });
}

pub fn write_slain(session: &mut Session, world: &World, slain: &Slain) {
    let loot = slain.loot.iter().map(|&(type_id, count)| {
        let look = Look {
            type_id,
            count,
            ..Look::default()
        };
        view::item_view(look, world.item_types())
    });
    let loot: Vec<_> = loot.collect();
    session.write(|writer| protocol::monster_slain(writer, &slain.name, slain.outfit, &loot));
}
