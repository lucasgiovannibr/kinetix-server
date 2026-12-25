// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players learned about weapons, as the client shows it.

use kinetix_game::{CreatureId, ShapeAct, ShapeOrder, World};
use kinetix_protocol::{self as protocol, PerkAct, ProficiencyRequest, ShapeView};

use super::{Game, session::Session};

impl Game {
    pub(super) fn act_on_proficiency(&mut self, id: CreatureId, request: ProficiencyRequest) {
        let mut world = self.world.borrow_mut();
        match request {
            ProficiencyRequest::Show(weapon) => world.open_proficiency(id, weapon),
            ProficiencyRequest::ShowAll => world.show_proficiencies(id),
            ProficiencyRequest::Pick { weapon, perks } => world.pick_perks(id, weapon, &perks),
            ProficiencyRequest::Shape {
                weapon,
                perk: (level, place),
                act,
            } => {
                let act = match act {
                    PerkAct::Shape => ShapeAct::Shape,
                    PerkAct::Refine => ShapeAct::Refine,
                    PerkAct::Maximise => ShapeAct::Maximise,
                    PerkAct::Reshape => ShapeAct::Reshape,
                    PerkAct::Take(option) => ShapeAct::Take(option),
                    PerkAct::Clear => ShapeAct::Clear,
                };
                let order = ShapeOrder {
                    weapon,
                    level,
                    place,
                    act,
                };
                world.shape_perk(id, order);
            }
        }
    }
}

/// The bar of a weapon, or none when it is zero.
pub fn write_bar(session: &mut Session, world: &World, id: CreatureId, weapon: u16) {
    let known = world.mastery(id, weapon).map_or(0, |it| it.experience);
    let may_pick = world.may_pick(id, weapon);
    session.write(|writer| protocol::weapon_experience(writer, weapon, known, may_pick));
}

pub fn write_weapon(session: &mut Session, world: &World, id: CreatureId, weapon: u16) {
    let Some(mastery) = world.mastery(id, weapon) else {
        return session.write(|writer| protocol::weapon_proficiency(writer, weapon, 0, &[], &[]));
    };
    let picked: Vec<_> = mastery.picked().collect();
    let shaped = mastery.shaped.iter();
    let shaped: Vec<_> = shaped
        .map(|it| ((it.level, it.place), view_of(it)))
        .collect();
    session.write(|writer| {
        protocol::weapon_proficiency(writer, weapon, mastery.experience, &picked, &shaped);
    });
}

pub fn write_offers(session: &mut Session, world: &World, id: CreatureId) {
    let Some(offer) = world.perk_offer(id) else {
        return;
    };
    let Some(perk) = offer.shapes.first().map(|it| (it.level, it.place)) else {
        return;
    };
    let offers: Vec<_> = offer.shapes.iter().map(view_of).collect();
    session.write(|writer| protocol::perk_offers(writer, offer.weapon, perk, &offers));
}

fn view_of(shape: &kinetix_game::Shape) -> ShapeView {
    ShapeView {
        option: shape.option,
        rank: shape.rank,
    }
}
