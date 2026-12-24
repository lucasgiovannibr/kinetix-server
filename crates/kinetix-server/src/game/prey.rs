// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Preys, as their window shows them.

use kinetix_game::{
    ANY_CARDS, BONUS_CARDS, Creature, CreatureId, Prey, PreyBonus, PreyOrder, PreyRenewal, World,
};
use kinetix_protocol::{self as protocol, BonusView, PreyAction, PreyRequest, PreyState, Quarry};

use super::{Game, session::Session};

impl Game {
    pub fn act_on_prey(&mut self, id: CreatureId, action: PreyAction) {
        let order = match action.what {
            PreyRequest::NewList => PreyOrder::NewList,
            PreyRequest::NewBonus => PreyOrder::NewBonus,
            PreyRequest::Choose(index) => PreyOrder::Choose(index),
            PreyRequest::PayForAny => PreyOrder::PayForAny,
            PreyRequest::ChooseAny(race) => PreyOrder::ChooseAny(race),
            PreyRequest::Renew(renewal) => match PreyRenewal::numbered(renewal) {
                Some(renewal) => PreyOrder::Renew(renewal),
                None => return,
            },
        };
        let mut world = self.world.borrow_mut();
        world.order_prey(id, action.slot, order);
    }
}

fn quarry(world: &World, race: u16) -> Option<Quarry> {
    let kind = world.beast(race)?;
    Some(Quarry {
        name: kind.name.to_string(),
        outfit: kind.outfit,
    })
}

fn state(world: &World, id: CreatureId, slot: usize, prey: &Prey) -> PreyState {
    if !world.is_prey_open(id, slot) {
        return PreyState::Locked {
            by_store: slot == 2,
        };
    }
    let bonus = prey.bonus.map(|(kind, stars)| BonusView {
        kind: kind as u8,
        percent: PreyBonus::percent(kind, stars),
        stars,
    });
    if prey.is_active() {
        return match (quarry(world, prey.race), bonus) {
            (Some(quarry), Some(bonus)) => PreyState::Active {
                quarry,
                bonus,
                seconds: prey.seconds,
            },
            _ => PreyState::Nothing,
        };
    }
    if prey.any {
        let beasts = world.beasts().filter(|(_, kind)| kind.preyable);
        return PreyState::ChoosingAny(beasts.map(|(beast, _)| beast.race).collect());
    }
    // The client answers with a place in this list, so one that is gone must
    // not move the others.
    let choices: Option<Vec<_>> = prey
        .choices
        .iter()
        .map(|&race| quarry(world, race))
        .collect();
    match choices {
        Some(choices) if !choices.is_empty() => PreyState::Choosing { bonus, choices },
        _ => PreyState::Nothing,
    }
}

pub fn write_cards(session: &mut Session, world: &World, id: CreatureId) {
    if let Some(player) = world.creature(id).and_then(Creature::player) {
        session.write(|writer| protocol::prey_cards(writer, player.preys.cards));
    }
}

pub fn write_preys(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let price = world.prey_list_price(id);
    session.write(|writer| {
        protocol::prey_prices(writer, price, BONUS_CARDS, ANY_CARDS);
        protocol::prey_cards(writer, player.preys.cards);
    });
    for (slot, prey) in player.preys.slots.iter().enumerate() {
        let state = state(world, id, slot, prey);
        let free_in = prey.free_at.saturating_sub(world.unix_time());
        let free_in = u32::try_from(free_in).unwrap_or(u32::MAX);
        let slot = u8::try_from(slot).unwrap_or(0);
        session.write(|writer| protocol::prey(writer, slot, &state, free_in, prey.renewal as u8));
    }
}
