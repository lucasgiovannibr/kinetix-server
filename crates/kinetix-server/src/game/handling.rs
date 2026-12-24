// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Shortcuts for items and the search in the depot.

use kinetix_core::Spot;
use kinetix_game::{Creature, CreatureId, Look, Purpose, SortKey, Sorting, World};
use kinetix_protocol::{self as protocol, Assigned, FoundView, Handling};

use super::{Game, session::Session, view};

fn purpose(assigned: Assigned) -> Purpose {
    match assigned.for_loot {
        true => Purpose::Loot,
        false => Purpose::Obtain,
    }
}

impl Game {
    pub(super) fn act_on_items(&mut self, id: CreatureId, handling: Handling, now: u64) {
        let mut world = self.world.borrow_mut();
        match handling {
            Handling::Equip { type_id, tier } => world.equip_by_key(id, type_id, tier),
            Handling::Rotate((spot, type_id, stack)) => world.rotate(id, spot, stack, type_id, now),
            Handling::Sort {
                window,
                criterion,
                containers_first,
                nested,
            } => {
                let by = match criterion / 2 {
                    0 => SortKey::Name,
                    1 => SortKey::Weight,
                    2 => SortKey::Expiry,
                    3 => SortKey::Units,
                    _ => return,
                };
                let sorting = Sorting {
                    by,
                    descending: criterion % 2 == 1,
                    containers_first,
                    nested,
                };
                world.sort_window(id, window, sorting);
            }
            Handling::Distribute { window, nested } => world.distribute(id, window, nested),
            Handling::Browse(position) => world.browse(id, position, now),
            Handling::Loot { target, around } => {
                let (mut spot, type_id, stack) = target;
                // Without a target, everything around the player.
                if let (Spot::Body(0), Some(place)) =
                    (spot, world.creature(id).map(Creature::position))
                {
                    spot = Spot::Tile(place);
                }
                world.quick_loot(id, around, (spot, stack, type_id), now);
            }
            Handling::Assign(assigned, (spot, type_id, stack)) => {
                let chosen = Some((spot, stack, type_id));
                world.choose_container(id, assigned.category, purpose(assigned), chosen);
            }
            Handling::Unassign(assigned) => {
                world.choose_container(id, assigned.category, purpose(assigned), None);
            }
            Handling::OpenAssigned(assigned) => {
                world.open_chosen(id, assigned.category, purpose(assigned));
            }
            Handling::Fallback(uses_main) => world.set_gathering_fallback(id, uses_main),
            Handling::LootList { only_listed, types } => world.list_loot(id, only_listed, types),
            Handling::OpenSearch => world.open_search(id),
            Handling::CloseSearch => world.close_search(id),
            Handling::Search { type_id, tier } => world.search_for(id, type_id, tier),
            Handling::OpenFound { in_inbox, index } => world.open_found(id, in_inbox, index),
            Handling::Retrieve {
                type_id,
                tier,
                from_inbox,
            } => {
                if let Err(reason) = world.retrieve(id, (type_id, tier), from_inbox) {
                    world.refuse(id, reason);
                }
            }
        }
    }
}

/// Containers the player chose for each kind of thing.
pub fn write_chosen(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let uses_main = player.gathering.uses_main;
    let chosen = world.chosen_containers(id);
    session.write(|writer| protocol::assigned_containers(writer, uses_main, &chosen));
}

pub fn write_looted(session: &mut Session, world: &World, type_id: u16, count: u16) {
    let look = Look {
        type_id,
        count,
        ..Look::default()
    };
    let types = world.item_types();
    let item = view::item_view(look, types);
    session.write(|writer| protocol::looted(writer, item, types.name(type_id)));
}

/// A tier only for types that may have one.
fn told_tier(world: &World, type_id: u16, tier: u8) -> Option<u8> {
    let kind = world.item_types().get(type_id)?;
    (kind.classification > 0).then_some(tier)
}

pub fn write_depot_list(session: &mut Session, world: &World, id: CreatureId) {
    let list = world.depot_list(id).into_iter();
    let list: Vec<_> = list
        .map(|(type_id, tier, units)| (type_id, told_tier(world, type_id, tier), units))
        .collect();
    session.write(|writer| protocol::depot_list(writer, &list));
}

pub fn write_findings(session: &mut Session, world: &World, id: CreatureId) {
    let Some(found) = world.findings(id) else {
        return;
    };
    let types = world.item_types();
    let shown = |(units, looks): (u32, Vec<Look>)| {
        let items = looks.into_iter().map(|look| view::item_view(look, types));
        (units, items.collect())
    };
    let view = FoundView {
        type_id: found.type_id,
        tier: told_tier(world, found.type_id, found.tier),
        depot: shown(found.depot),
        inbox: shown(found.inbox),
        stash: found.stash,
    };
    session.write(|writer| protocol::found_in_depot(writer, &view));
}
