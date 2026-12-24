// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Imbuements, as their windows show them.

use std::collections::BTreeMap;

use kinetix_data::imbuements::Imbuement;
use kinetix_game::{Ailment, BLANK_SCROLL, CreatureId, Imbuing, World};
use kinetix_protocol::{
    self as protocol, ImbuementView, ImbuingRequest, ImbuingView, WornImbuement,
};

use super::{Game, session::Session, trade, view};

impl Game {
    pub fn act_on_imbuing(&mut self, id: CreatureId, request: ImbuingRequest) {
        let mut world = self.world.borrow_mut();
        match request {
            ImbuingRequest::Track(tracks) => {
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    session.tracks_imbuements = tracks;
                    write_worn(session, &world, id);
                }
            }
            // The shrine is what opens it.
            ImbuingRequest::Start => {}
            ImbuingRequest::Choose {
                spot,
                type_id,
                stack,
            } => world.choose_to_imbue(id, (spot, stack, type_id)),
            ImbuingRequest::Scrolls => world.choose_scrolls(id),
            ImbuingRequest::Apply { place, number } => {
                if let Ok(number) = u16::try_from(number) {
                    world.imbue(id, place, number);
                }
            }
            ImbuingRequest::Remove(place) => world.take_imbuement(id, place),
            ImbuingRequest::Close => world.close_imbuing(id),
        }
    }
}

fn about(world: &World, imbuement: &Imbuement, is_scroll: bool) -> ImbuementView {
    let blank = is_scroll.then_some((BLANK_SCROLL, 1));
    let parts = imbuement.parts.iter().copied().chain(blank);
    let types = world.item_types();
    ImbuementView {
        number: imbuement.number,
        name: imbuement.name.to_string(),
        description: imbuement.description.to_string(),
        strength: imbuement.strength.saturating_sub(1),
        icon: imbuement.icon,
        seconds: imbuement.seconds,
        parts: parts
            .map(|(type_id, count)| (type_id, types.name(type_id).to_owned(), count))
            .collect(),
        price: imbuement.price,
    }
}

pub fn write_window(session: &mut Session, world: &World, id: CreatureId) {
    let Some(what) = world.imbuing(id) else {
        return;
    };
    let is_scroll = what == Imbuing::Scrolls;
    let shown = match what {
        Imbuing::Choosing => ImbuingView::Choosing,
        Imbuing::Scrolls => ImbuingView::Scrolls {
            has_room: world.free_places(id) > 0,
        },
        Imbuing::Item(handle) => {
            let Some(item) = world.item_of(handle) else {
                return;
            };
            let places = world.imbued(item).map(|there| {
                there.map(|(imbuement, seconds)| {
                    let price = imbuement.removal_price;
                    (about(world, imbuement, false), seconds, price)
                })
            });
            ImbuingView::Item {
                type_id: item.type_id(),
                tier: view::tier_of(world, item),
                places: places.collect(),
            }
        }
    };
    let offers = world.imbuements_for(id, what);
    let offers: Vec<_> = offers
        .iter()
        .map(|it| about(world, it, is_scroll))
        .collect();
    let parts = offers.iter().flat_map(|offer| &offer.parts);
    let at_hand: BTreeMap<u16, u16> = parts
        .map(|&(type_id, _, _)| {
            let has = world.has_at_hand(id, type_id);
            (type_id, u16::try_from(has).unwrap_or(u16::MAX))
        })
        .collect();
    let at_hand: Vec<_> = at_hand.into_iter().collect();
    let has_blank = world.has_at_hand(id, BLANK_SCROLL) > 0;
    trade::write_money(session, world, id);
    session.write(|writer| protocol::imbuing(writer, &shown, has_blank, &offers, &at_hand));
}

/// The list of what is worn, for who follows it.
pub fn write_worn(session: &mut Session, world: &World, id: CreatureId) {
    const LAST_SLOT: u8 = 10;
    if !session.tracks_imbuements {
        return;
    }
    let fights = world.is_fighting(id) && world.has_condition(id, Ailment::InFight);
    let worn = (1..=LAST_SLOT).filter_map(|slot| {
        let item = world.item_of(world.worn_handle(id, slot)?)?;
        let places = world.imbued(item).map(|there| {
            there.map(|(imbuement, seconds)| WornImbuement {
                name: imbuement.name.to_string(),
                icon: imbuement.icon,
                seconds,
                runs: fights || imbuement.always_runs,
            })
        });
        Some((slot, view::own_item(world, item), places.collect()))
    });
    let worn: Vec<_> = worn.collect();
    session.write(|writer| protocol::worn_imbuements(writer, &worn));
}
