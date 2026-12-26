// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What each client is shown: the world translated into protocol messages.

use std::{collections::BTreeMap, ops::RangeInclusive};

use kinetix_core::{GROUND_FLOOR, MAX_FLOOR, Position};
use kinetix_data::items::{Extra, ItemTypes, Layer};
use kinetix_game::{
    Change, ContainerId, Creature, CreatureId, FIELD_PAGE, Item, ItemRef, Look, MessageKind, Offer,
    Page, World, slot,
};
use kinetix_protocol::{
    self as protocol, Basics, Choice, Companion, CreatureView, ItemExtra, ItemView, MAX_THINGS,
    PodiumView, WardrobeUse, WardrobeView, Writer,
};

use super::{
    bestiary, exiva, forge, friends, handling, houses, inspect, is_kept, market, prey, proficiency,
    session::{Known, Session},
    status, trade, wheel,
};

/// The clock of the world and the light outside.
pub fn write_time(session: &mut Session, world: &World) {
    let minutes = world.time_of_day();
    let part = |value: u16| u8::try_from(value).unwrap_or(0);
    let (level, color) = world.daylight();
    session.write(|writer| {
        protocol::tibia_time(writer, part(minutes / 60), part(minutes % 60));
        protocol::world_light(writer, level, color);
    });
}

/// Floors where someone may see a tile on floor `z`.
pub fn floors_seeing(z: u8) -> RangeInclusive<u8> {
    let first = if z <= GROUND_FLOOR { 0 } else { z - 2 };
    first..=MAX_FLOOR.min(z + 2).max(GROUND_FLOOR)
}

/// Where the client shows each kind of message.
pub fn message_kind(kind: MessageKind) -> protocol::Message {
    use protocol::Message;
    match kind {
        MessageKind::Login => Message::Login,
        MessageKind::Administrator => Message::Administrator,
        MessageKind::Event => Message::Event,
        MessageKind::Highlight => Message::Highlight,
        MessageKind::Failure => Message::Failure,
        MessageKind::Look => Message::Look,
        MessageKind::Status => Message::Status,
        MessageKind::Loot => Message::Loot,
        MessageKind::Trade => Message::Trade,
        MessageKind::Guild => Message::Guild,
        MessageKind::Party => Message::Party,
        MessageKind::PartyNews => Message::PartyNews,
        MessageKind::Report => Message::Report,
        MessageKind::Hotkey => Message::Hotkey,
        MessageKind::Market => Message::Market,
        MessageKind::Attention => Message::Attention,
        MessageKind::Achievement => Message::Achievement,
        MessageKind::News => Message::News,
        MessageKind::Training => Message::Training,
    }
}

/// Vocations as the client numbers them, from the numbers of the database.
pub fn client_vocation(vocation: u8) -> u8 {
    match vocation {
        1 => 3,
        2 => 4,
        3 => 2,
        4 => 1,
        5 => 13,
        6 => 14,
        7 => 12,
        8 => 11,
        9 => 5,
        10 => 15,
        _ => 0,
    }
}

pub fn is_monk(vocation: u8) -> bool {
    matches!(vocation, 9 | 10)
}

fn has_magic_shield(vocation: u8) -> bool {
    matches!(vocation, 1 | 2 | 5 | 6)
}

/// Everything a client needs to start showing the world.
pub fn write_entrance(session: &mut Session, world: &World, id: CreatureId) {
    let Some(creature) = world.creature(id) else {
        return;
    };
    let Some(player) = creature.player() else {
        return;
    };
    let number = creature.number();
    session.write(|writer| {
        let stances = world.realm.has_stances();
        protocol::enter_world(writer, number, stances, world.realm.is_peaceful());
    });
    write_whole_map(session, world, id, creature.position(), true);
    for slot in 1..=slot::STORE_INBOX {
        write_worn(session, world, id, slot);
    }
    write_load(session, world, id);
    status::write_skills(session, world, id);
    write_time(session, world);
    let (light, color) = creature.light();
    session.write(|writer| {
        protocol::creature_light(writer, number, light, color);
    });
    write_basics(session, world, id);
    write_places(session, world, id);
    houses::write_limits(session, world, id);
    inspect::write_blessings(session, world, id);
    friends::write_friends(session, world, id);
    if world.realm.is_peaceful() {
        exiva::write_options(session, world, id);
    }
    handling::write_chosen(session, world, id);
    market::write_prices(session, world);
    bestiary::write_funds(session, world, id);
    bestiary::write_tracked(session, world, id);
    prey::write_preys(session, world, id);
    forge::write_parts(session, world, id);
    forge::write_prices(session, world, id);
    status::write_states(session, world, id);
    status::write_tactics(session, world, id);
    status::write_unjustified(session, world, id);
    status::write_fights(session, world, id);
    if is_monk(player.vocation) {
        status::write_monk(session, world, id);
    }
    if world.wheel_path(id).is_some() {
        wheel::write_gift(session, world, id);
    }
    if world.wheel_path(id).is_some() || !world.perks(id).is_empty() {
        wheel::write_altered(session, world, id);
    }
    let weapon = world.weapon_studied(id).unwrap_or(0);
    proficiency::write_bar(session, world, id, weapon);
}

/// What a player is and the spells it knows.
pub fn write_basics(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let basics = Basics {
        // The client takes any time for premium, even one that is over.
        premium_until: match player.is_premium(world.unix_time()) {
            true => player.premium_until,
            false => 0,
        },
        vocation: client_vocation(player.vocation),
        magic_shield: has_magic_shield(player.vocation),
    };
    let spells = world.known_spells(id);
    session.write(|writer| {
        protocol::basic_data(writer, basics, &spells);
        protocol::known_spells(writer, &spells);
    });
}

/// What a player wears in a slot.
pub fn write_worn(session: &mut Session, world: &World, id: CreatureId, slot: u8) {
    let worn = world.worn(id, slot);
    session.write(|writer| match worn {
        Some(look) => protocol::worn_item(writer, slot, item_view(look, world.item_types())),
        None => protocol::empty_slot(writer, slot),
    });
}

/// How much a player carries, in weight and in numbers.
pub fn write_load(session: &mut Session, world: &World, id: CreatureId) {
    status::write_stats(session, world, id);
    let types = world.item_types();
    let mut amounts: BTreeMap<(u16, u8), u32> = BTreeMap::new();
    for look in world.carried(id) {
        let stackable = types.get(look.type_id).is_some_and(|item| item.stackable());
        let units = if stackable { u32::from(look.count) } else { 1 };
        *amounts.entry((look.type_id, look.tier)).or_default() += units;
    }
    session.write(|writer| {
        let amounts = amounts.iter();
        protocol::belongings(
            writer,
            amounts.map(|(&(type_id, tier), &amount)| (type_id, tier, amount)),
        );
    });
    trade::write_money(session, world, id);
    trade::write_sellable(session, world, id);
}

/// Whether the depot is at hand.
pub fn write_places(session: &mut Session, world: &World, id: CreatureId) {
    let near = world.is_near_depot(id);
    // The market is still to come.
    session.write(|writer| protocol::places_at_hand(writer, near, false));
}

pub fn write_stash(session: &mut Session, world: &World, id: CreatureId) {
    session.write(|writer| protocol::stash(writer, world.stash(id)));
}

pub fn write_window(session: &mut Session, world: &World, id: CreatureId, window: u8) {
    if let Some(position) = world.field(id, window) {
        return write_field(session, world, (id, window), position);
    }
    let Some(container) = world
        .window(id, window)
        .and_then(|shown| world.container(shown))
    else {
        return;
    };
    let types = world.item_types();
    let look = Look {
        type_id: container.type_id(),
        ..Look::default()
    };
    let first = world.first_shown(id, window);
    let page = container.items().skip(first.into());
    let view = protocol::ContainerView {
        window,
        item: item_view(look, types),
        name: types.name(container.type_id()),
        capacity: container.capacity(),
        has_parent: container.has_parent(),
        has_search: world.may_search_from(id, window),
        sortable: world.may_sort(id, window),
        is_own: world.shows_own(id, window),
        has_pages: container.has_pages(),
        total: container.items().len(),
        first,
        items: page
            .take(container.capacity().into())
            .map(|item| item_view(item.look(), types))
            .collect(),
    };
    session.write(|writer| protocol::container(writer, &view));
}

/// What lies on a tile, shown as if it was in a container.
fn write_field(
    session: &mut Session,
    world: &World,
    (id, window): (CreatureId, u8),
    position: Position,
) {
    const BROWSE_FIELD: u16 = 470;
    let types = world.item_types();
    let looks = world.field_looks(position);
    let first = world.first_shown(id, window);
    let look = Look {
        type_id: BROWSE_FIELD,
        ..Look::default()
    };
    let shown = looks.iter().skip(first.into()).take(FIELD_PAGE.into());
    let view = protocol::ContainerView {
        window,
        item: item_view(look, types),
        name: "Browse Field",
        capacity: FIELD_PAGE,
        has_parent: false,
        has_search: false,
        sortable: false,
        is_own: false,
        has_pages: true,
        total: looks.len(),
        first,
        items: shown.map(|&look| item_view(look, types)).collect(),
    };
    session.write(|writer| protocol::container(writer, &view));
}

pub fn write_window_change(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    container: ContainerId,
    change: Change,
) {
    let Some(window) = world.window_showing(id, container) else {
        return;
    };
    let place = |index| u16::try_from(index).unwrap_or(u16::MAX);
    let types = world.item_types();
    session.write(|writer| match change {
        Change::Added(index, look) => {
            protocol::added_to_container(writer, window, place(index), item_view(look, types));
        }
        Change::Changed(index, look) => {
            protocol::changed_in_container(writer, window, place(index), item_view(look, types));
        }
        Change::Removed(index) => {
            protocol::removed_from_container(writer, window, place(index));
        }
    });
}

/// Shows one change on a tile where the client knows everything.
pub fn write_tile_change(
    session: &mut Session,
    world: &World,
    viewer: CreatureId,
    position: Position,
    change: Change,
) {
    let types = world.item_types();
    match change {
        Change::Added(index, look) => {
            if let Some(index) = is_kept(index) {
                let item = item_view(world.look_seen(viewer, position, look), types);
                session.write(|writer| protocol::item_added(writer, position, index, item));
            }
        }
        Change::Changed(index, look) => {
            if let Some(index) = is_kept(index) {
                let item = item_view(world.look_seen(viewer, position, look), types);
                session.write(|writer| protocol::item_changed(writer, position, index, item));
            }
        }
        Change::Removed(index) => write_removal(session, position, index),
    }
}

/// Shows a whole tile again.
pub fn write_whole_tile(
    session: &mut Session,
    world: &World,
    viewer: CreatureId,
    position: Position,
) {
    let Some(center) = world.creature(viewer).map(Creature::position) else {
        return;
    };
    session.write_seen(|writer, known| {
        protocol::whole_tile(writer, position, |writer| {
            write_tile(writer, known, world, viewer, center, position)
        });
    });
}

pub fn write_appearance(session: &mut Session, world: &World, viewer: CreatureId, id: CreatureId) {
    let (Some(creature), Some(place)) = (
        world.creature(id),
        world.creature(viewer).map(Creature::position),
    ) else {
        return;
    };
    let Some(index) = world.stack_index(id).and_then(is_kept) else {
        return;
    };
    let shown = creature_view(world, creature, id, viewer);
    session.write_seen(|writer, known| {
        let knowledge = known.meet(shown.id, id, world, place);
        protocol::thing_added(writer, creature.position(), index, &shown, knowledge);
    });
}

pub fn write_removal(session: &mut Session, position: Position, index: usize) {
    if let Some(index) = is_kept(index) {
        session.write(|writer| protocol::thing_removed(writer, position, index));
    }
}

/// Shows a move of the client's own character, and what came into view.
pub fn write_own_move(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    from: Position,
    index: usize,
    to: Position,
) {
    let kept = is_kept(index);
    if let Some(index) = kept
        && is_one_step(from, to)
    {
        session.write_seen(|writer, known| {
            protocol::creature_moved(writer, from, index, to);
            protocol::map_after_step(writer, from, to, |writer, position| {
                write_tile(writer, known, world, id, to, position)
            });
        });
        return;
    }
    write_removal(session, from, index);
    write_whole_map(session, world, id, to, false);
}

/// Shows a move of someone else.
pub fn write_move(
    session: &mut Session,
    world: &World,
    viewer: CreatureId,
    id: CreatureId,
    from: Position,
    index: usize,
    to: Position,
) {
    let Some(place) = world.creature(viewer).map(Creature::position) else {
        return;
    };
    let (left, arrived) = (protocol::sees(place, from), protocol::sees(place, to));
    let new_index = world.stack_index(id).and_then(is_kept);
    if let Some(index) = is_kept(index)
        && left
        && arrived
        && new_index.is_some()
        && is_one_step(from, to)
    {
        session.write(|writer| protocol::creature_moved(writer, from, index, to));
        return;
    }
    if left {
        write_removal(session, from, index);
    }
    if arrived {
        write_appearance(session, world, viewer, id);
    }
}

pub fn write_turn(session: &mut Session, world: &World, viewer: CreatureId, id: CreatureId) {
    if let Some(creature) = world.creature(id)
        && let Some(index) = world.stack_index(id).and_then(is_kept)
    {
        let shown = creature_view(world, creature, id, viewer);
        session.write(|writer| {
            protocol::creature_turned(writer, creature.position(), index, &shown);
        });
    }
}

pub fn write_stop(session: &mut Session, world: &World, id: CreatureId) {
    if let Some(creature) = world.creature(id) {
        session.write(|writer| protocol::snap_back(writer, creature.direction()));
    }
}

fn is_one_step(from: Position, to: Position) -> bool {
    from.z == to.z && from.x.abs_diff(to.x) <= 1 && from.y.abs_diff(to.y) <= 1
}

fn write_whole_map(
    session: &mut Session,
    world: &World,
    viewer: CreatureId,
    center: Position,
    entering: bool,
) {
    session.write_seen(|writer, known| {
        protocol::full_map(writer, center, entering, |writer, position| {
            write_tile(writer, known, world, viewer, center, position)
        });
    });
}

/// Writes the things of a tile, up to what the client keeps. False if there is
/// no tile.
fn write_tile(
    writer: &mut Writer,
    known: &mut Known,
    world: &World,
    viewer: CreatureId,
    center: Position,
    position: Position,
) -> bool {
    let types = world.item_types();
    let is_loose = |item: &ItemRef<'_>| {
        types
            .get(item.type_id())
            .is_some_and(|item| item.layer == Layer::Loose)
    };
    // The client must always find its own character, even on a crowded tile.
    let (Some(below), Some(above)) = (world.stack(position), world.stack(position)) else {
        return false;
    };
    let own_tile = position == center;
    let mut room = MAX_THINGS - usize::from(own_tile);
    for item in below.take_while(|item| !is_loose(item)).take(room) {
        let mut look = item.look();
        look.type_id = world.type_seen(viewer, &item);
        writer.item(item_view(look, types));
        room -= 1;
    }
    let mut own_shown = false;
    for id in world.creatures_at(position) {
        let is_own = id == viewer;
        let shows = (is_own || room > 0) && !world.hides_from(id, viewer);
        let Some(creature) = world.creature(id).filter(|_| shows) else {
            continue;
        };
        let shown = creature_view(world, creature, id, viewer);
        let knowledge = known.meet(shown.id, id, world, center);
        writer.creature(&shown, knowledge);
        own_shown |= is_own;
        room -= usize::from(!is_own);
    }
    if own_tile && !own_shown {
        room += 1;
    }
    for item in above.skip_while(|item| !is_loose(item)).take(room) {
        writer.item(item_view(item.look(), types));
    }
    true
}

/// ASSUMED(15.40): the numbers of these offers are ours, for the store that
/// is still to come.
const OUTFIT_OFFERS: u32 = 0x0010_0000;

pub fn write_wardrobe(session: &mut Session, world: &World, id: CreatureId) {
    let Some(creature) = world.creature(id) else {
        return;
    };
    let Some(player) = creature.player() else {
        return;
    };
    let closet = &player.closet;
    let mut outfit = creature.outfit;
    outfit.mount_colors = closet.mount_colors;
    if outfit.mount == 0 {
        let mut mounts = world.wardrobe.mounts.iter();
        let mount = mounts.find(|mount| mount.number == closet.mount);
        outfit.mount = mount.map_or(0, |mount| mount.look);
    }
    let sold = |offer: Offer, number: u32| (offer == Offer::InStore).then_some(number);
    let outfits = world.outfits_of(id).into_iter();
    let mounts = world.mounts_of(id).into_iter();
    let view = WardrobeView {
        outfit,
        familiar: closet.familiar,
        outfits: outfits
            .map(|(it, addons, offer)| Choice {
                look: it.look,
                name: &it.name,
                addons: Some(addons),
                offer: sold(offer, OUTFIT_OFFERS + u32::from(it.look)),
            })
            .collect(),
        mounts: mounts
            .map(|(it, offer)| Choice {
                look: it.look,
                name: &it.name,
                addons: None,
                offer: sold(offer, it.number.into()),
            })
            .collect(),
        familiars: world
            .familiars_of(id)
            .into_iter()
            .map(|it| Choice {
                look: it.look,
                name: &it.name,
                addons: None,
                offer: None,
            })
            .collect(),
        rides: world.is_riding(id),
    };
    let what_for = WardrobeUse::Own {
        any_mount: closet.any_mount,
    };
    session.write(|writer| protocol::wardrobe(writer, &view, what_for));
}

/// Describes a creature again, when its name, kind or emblem is another.
pub fn write_again(session: &mut Session, world: &World, viewer: CreatureId, id: CreatureId) {
    if let Some(creature) = world.creature(id) {
        let shown = creature_view(world, creature, id, viewer);
        let knowledge = protocol::Knowledge::New { forget: shown.id };
        session.write(|writer| protocol::creature_again(writer, &shown, knowledge));
    }
}

/// Shows again who blocks the way of a player and who fights whom.
pub fn write_attitudes(session: &mut Session, world: &World, viewer: CreatureId) {
    let Some(here) = world.creature(viewer).map(Creature::position) else {
        return;
    };
    for id in world.creatures_around(here, super::clients::FARTHEST_VIEW, 0..=MAX_FLOOR) {
        write_attitude(session, world, viewer, id);
    }
}

/// Whether someone blocks the way of a player, and the frame around it.
pub fn write_attitude(session: &mut Session, world: &World, viewer: CreatureId, id: CreatureId) {
    let creature = world.creature(id).filter(|it| it.npc().is_none());
    let Some(number) = creature.map(Creature::number) else {
        return;
    };
    let is_player = world.creature(world.leader(id));
    if is_player.is_none_or(|it| it.player().is_none()) || !session.known.has(number) {
        return;
    }
    let blocks = !world.lets_pass(id, viewer);
    session.write(|writer| {
        protocol::creature_blocks(writer, number, blocks);
        if world.realm.has_stances() {
            let color = status::frame_color(world, viewer, id);
            protocol::creature_frame(writer, number, color);
            let skull = world.skull_seen(viewer, id) as u8;
            protocol::creature_skull(writer, number, skull);
        }
    });
}

/// Shows again the icons of every monster a player knows of.
pub fn write_marks(session: &mut Session, world: &World, viewer: CreatureId) {
    let Some(here) = world.creature(viewer).map(Creature::position) else {
        return;
    };
    let near = world.creatures_around(here, super::clients::FARTHEST_VIEW, 0..=MAX_FLOOR);
    for id in near {
        let monster = world.creature(id).filter(|it| it.monster().is_some());
        if monster.is_some_and(|it| session.known.has(it.number())) {
            status::write_icons(session, world, viewer, id);
        }
    }
}

/// Tells about a companion, who may be too far to be on the screen.
pub fn write_companion(
    session: &mut Session,
    world: &World,
    viewer: CreatureId,
    id: CreatureId,
    news: impl FnOnce(&mut Writer, &Creature),
) {
    let (Some(creature), Some(place)) = (
        world.creature(id),
        world.creature(viewer).map(Creature::position),
    ) else {
        return;
    };
    let shown = creature_view(world, creature, id, viewer);
    session.write_seen(|writer, known| {
        if !known.has(shown.id) {
            let knowledge = known.meet(shown.id, id, world, place);
            protocol::creature_again(writer, &shown, knowledge);
        }
        news(writer, creature);
    });
}

/// Takes from the list of the party someone who is not in the world any more.
pub fn unlist_companion(session: &mut Session, number: u32) {
    session.write_seen(|writer, known| {
        if known.has(number) {
            protocol::companion(writer, number, Companion::Shown(false));
        }
    });
}

/// Shows on the list of the party how someone is doing, or no longer.
pub fn list_companion(writer: &mut Writer, creature: &Creature, listed: bool) {
    let number = creature.number();
    protocol::companion(writer, number, Companion::Shown(listed));
    if listed {
        protocol::creature_health(writer, number, creature.health_percent());
    }
    if listed && let Some(player) = creature.player() {
        let mana = Companion::Mana(mana_percent(creature));
        protocol::companion(writer, number, mana);
        let vocation = Companion::Vocation(client_vocation(player.vocation));
        protocol::companion(writer, number, vocation);
    }
}

pub fn mana_percent(creature: &Creature) -> u8 {
    let Some(player) = creature.player() else {
        return 0;
    };
    let part = u64::from(player.mana) * 100 / u64::from(player.max_mana.max(1));
    u8::try_from(part.min(100)).unwrap_or(100)
}

/// ASSUMED(15.40): an invisible monster is shown as a shimmer, as players
/// are. Canary does not show it at all.
fn creature_view<'a>(
    world: &World,
    creature: &'a Creature,
    id: CreatureId,
    viewer: CreatureId,
) -> CreatureView<'a> {
    let leader = world.leader(id);
    let kind = match creature.player() {
        Some(player) => protocol::CreatureKind::Player(client_vocation(player.vocation)),
        None if creature.npc().is_some() => protocol::CreatureKind::Npc,
        None if leader == id => protocol::CreatureKind::Monster,
        None => match world.creature(leader).filter(|it| it.player().is_some()) {
            Some(master) if leader == viewer => protocol::CreatureKind::OwnServant(master.number()),
            Some(_) => protocol::CreatureKind::Servant,
            None => protocol::CreatureKind::Monster,
        },
    };
    CreatureView {
        id: creature.number(),
        kind,
        name: &creature.name,
        health_percent: creature.health_percent(),
        direction: creature.direction(),
        outfit: creature.shown_outfit(),
        speed: creature.pace(),
        light: creature.light(),
        icons: status::icons_seen(world, viewer, id),
        echo: status::echo_seen(creature),
        skull: world.skull_seen(viewer, id) as u8,
        shield: world.shield_seen(viewer, id) as u8,
        emblem: world.emblem_seen(viewer, id) as u8,
        bubble: creature.npc().map_or(0, |npc| npc.kind.bubble),
        frame: status::frame_color(world, viewer, id),
        blocks: !world.lets_pass(id, viewer),
        inspection: world.closeness_state(viewer, id),
    }
}

/// An item as the client draws it.
pub fn own_item(world: &World, item: &Item) -> ItemView {
    item_view(ItemRef::Own(item).look(), world.item_types())
}

/// Its tier, if its type has any.
pub fn tier_of(world: &World, item: &Item) -> Option<u8> {
    match own_item(world, item).extra {
        ItemExtra::Tier(tier) => Some(tier),
        _ => None,
    }
}

pub fn item_view(look: Look, types: &ItemTypes) -> ItemView {
    let small = u8::try_from(look.count).unwrap_or(u8::MAX);
    let kind = types.get(look.type_id).map(|item| item.extra);
    ItemView {
        id: look.type_id,
        extra: match kind.unwrap_or_default() {
            Extra::Nothing => ItemExtra::Nothing,
            Extra::Count => ItemExtra::Count(small.max(1)),
            Extra::Fluid => ItemExtra::Fluid(small),
            Extra::Container => ItemExtra::Container,
            Extra::Podium => {
                let stand = look.stand.unwrap_or_default();
                ItemExtra::Podium(PodiumView {
                    outfit: stand.outfit,
                    direction: stand.direction,
                    shown: stand.shown,
                })
            }
            Extra::Tier => ItemExtra::Tier(look.tier),
            Extra::Charges => {
                let whole = types.charges(look.type_id);
                let left = if look.count == 0 { whole } else { look.count };
                ItemExtra::Charges(left.into(), whole == 0 || left == whole)
            }
            Extra::Duration => {
                let whole = types.lifetime(look.type_id).unwrap_or(0);
                let left = match look.duration_ms {
                    0 => whole,
                    left => left.div_ceil(1000),
                };
                ItemExtra::Duration(left, left == whole)
            }
            Extra::DecorationKit => ItemExtra::DecorationKit(look.packed),
        },
    }
}

pub fn write_page(session: &mut Session, world: &World, page: &Page) {
    let view = protocol::PageView {
        number: page.number,
        item: item_view(page.look, world.item_types()),
        limit: page.limit,
        text: &page.text,
        writer: &page.writer,
        date: &page.date,
    };
    session.write(|writer| protocol::page(writer, &view));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_was_never_used_is_new() {
        let mut types = ItemTypes::default();
        for (id, extra) in [
            (1, Extra::Duration),
            (2, Extra::Duration),
            (3, Extra::Charges),
        ] {
            let kind = kinetix_data::items::ItemType {
                extra,
                ..Default::default()
            };
            types.insert(id, kind);
        }
        let file = r#"<items><item id="1" name="ring"><attribute key="transformequipto" value="2"/></item>
<item id="2" name="ring"><attribute key="duration" value="600"/></item>
<item id="3" name="amulet"><attribute key="charges" value="5"/></item></items>"#;
        types.apply_xml(file.as_bytes()).unwrap();
        let seen = |type_id, count, duration_ms| {
            let look = Look {
                type_id,
                count,
                duration_ms,
                ..Look::default()
            };
            item_view(look, &types).extra
        };
        assert_eq!(seen(1, 1, 0), ItemExtra::Duration(600, true));
        assert_eq!(seen(1, 1, 90_500), ItemExtra::Duration(91, false));
        assert_eq!(seen(2, 1, 599_000), ItemExtra::Duration(599, false));
        assert_eq!(seen(3, 5, 0), ItemExtra::Charges(5, true));
        assert_eq!(seen(3, 2, 0), ItemExtra::Charges(2, false));
    }
}
