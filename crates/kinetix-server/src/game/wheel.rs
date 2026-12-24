// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The wheel of destiny and its gems, as their windows show them.

use kinetix_game::{Creature, CreatureId, Gem, GemOrder, Quality, SCROLLS, Wheel, World};
use kinetix_protocol::{
    self as protocol, GemRequest, GemView, Resource, WheelAccess, WheelSetup, WheelView,
};

use super::{Game, session::Session, trade};

impl Game {
    /// Shows a wheel. Nobody sees that of someone else.
    pub fn open_wheel(&mut self, id: CreatureId, player: u32) {
        let mut world = self.world.borrow_mut();
        if world.creature(id).map(Creature::number) == Some(player) {
            return world.open_wheel(id);
        }
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::wheel(writer, player, None));
        }
    }

    pub fn apply_wheel(&mut self, id: CreatureId, setup: &WheelSetup) {
        let mut world = self.world.borrow_mut();
        world.apply_wheel(id, &setup.points, setup.vessels);
    }

    pub fn act_on_gems(&mut self, id: CreatureId, request: GemRequest) {
        let order = match request {
            GemRequest::Dismantle(gem) => GemOrder::Dismantle(gem),
            GemRequest::Reveal { quality } => match Quality::numbered(quality) {
                Some(quality) => GemOrder::Reveal(quality),
                None => return,
            },
            GemRequest::Accept { gem, place } => GemOrder::Accept { gem, place },
            GemRequest::Lock(gem) => GemOrder::Lock(gem),
            GemRequest::Improve { supreme, number } => GemOrder::Improve { supreme, number },
            GemRequest::Reshape { gem, place } => GemOrder::Reshape { gem, place },
        };
        self.world.borrow_mut().use_gems(id, order);
    }
}

pub fn gem_view(gem: &Gem) -> GemView {
    GemView {
        number: gem.number,
        locked: gem.locked,
        quality: gem.quality as u8,
        mods: gem.mods,
    }
}

fn view_of(world: &World, id: CreatureId, wheel: &Wheel) -> Option<WheelView> {
    let path = world.wheel_path(id)?;
    let read = (0..).zip(SCROLLS);
    let read = read.filter(|(place, _)| wheel.scrolls >> place & 1 == 1);
    let grade = |grades: &[u8], number: u8| {
        let grade = grades.get(usize::from(number)).copied();
        (number, grade.unwrap_or(0))
    };
    Some(WheelView {
        access: match world.may_undo_wheel(id) {
            true => WheelAccess::Change,
            false => WheelAccess::OnlyAdd,
        },
        vocation: path as u8 + 1,
        points: world.wheel_points(id),
        setup: WheelSetup {
            points: wheel.points,
            vessels: wheel.vessels(),
        },
        scrolls: read.map(|(_, (item, _, points))| (item, points)).collect(),
        shrines: world.saw_shrines(id),
        bought: world.bought_points(id),
        gems: wheel.gems.iter().map(gem_view).collect(),
        basic_mods: kinetix_game::basic_mods()
            .map(|number| grade(&wheel.basic_grades, number))
            .collect(),
        supreme_mods: kinetix_game::supreme_mods(path)
            .map(|number| grade(&wheel.supreme_grades, number))
            .collect(),
    })
}

pub fn write_window(session: &mut Session, world: &World, id: CreatureId) {
    let (Some(creature), Some(wheel)) = (world.creature(id), world.wheel(id)) else {
        return;
    };
    let view = view_of(world, id, wheel);
    session.write(|writer| protocol::wheel(writer, creature.number(), view.as_ref()));
    if view.is_some() {
        trade::write_money(session, world, id);
        write_parts(session, world, id);
    }
}

/// Gems yet to be revealed and fragments.
pub fn write_parts(session: &mut Session, world: &World, id: CreatureId) {
    const PARTS: [Resource; 5] = [
        Resource::LesserGems,
        Resource::RegularGems,
        Resource::GreaterGems,
        Resource::LesserFragments,
        Resource::GreaterFragments,
    ];
    session.write(|writer| {
        for (part, amount) in PARTS.into_iter().zip(world.gem_parts(id)) {
            protocol::resource(writer, part, amount.into());
        }
    });
}

/// Seconds until the gift of life works again, for who has it.
pub fn write_gift(session: &mut Session, world: &World, id: CreatureId) {
    if let Some((left, total, runs)) = world.gift_wait(id) {
        session.write(|writer| protocol::gift_of_life(writer, left, total, runs));
    }
}

/// Each time it takes the place of all that was told before.
pub fn write_altered(session: &mut Session, world: &World, id: CreatureId) {
    let changes = world.altered_spells(id);
    let changes: Vec<_> = changes
        .iter()
        .map(|it| (it.spell, it.kind, it.by))
        .collect();
    session.write(|writer| protocol::altered_spells(writer, &changes));
}
