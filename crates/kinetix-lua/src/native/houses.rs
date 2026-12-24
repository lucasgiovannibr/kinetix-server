// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts know about houses and change in them. A house goes by its
//! number.

use kinetix_core::Tenant;
use kinetix_game::{Creature, House, HouseAccess, HouseList, World};

use super::{At, Natives, outcome, position};
use crate::object::Who;

/// Scripts tell the lists apart by numbers: those of doors come first.
fn list(number: u32) -> Option<HouseList> {
    match number {
        0x100 => Some(HouseList::Guests),
        0x101 => Some(HouseList::Subowners),
        door => u8::try_from(door).ok().map(HouseList::Door),
    }
}

fn places<'a>(places: impl Iterator<Item = &'a kinetix_core::Position>) -> Vec<Vec<u16>> {
    places
        .map(|place| vec![place.x, place.y, place.z.into()])
        .collect()
}

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("houses", |world, (): ()| {
        world
            .houses()
            .map(|house| house.plan.id)
            .collect::<Vec<_>>()
    })?;
    natives.ask("house_at", |world, at: At| {
        world.house_at(position(at)).map(|house| house.plan.id)
    })?;
    natives.ask("house", |world, (house, what): (u32, String)| {
        let house = world.house(house)?;
        Some(match what.as_str() {
            "town" => house.plan.town,
            "rent" => house.plan.rent,
            "beds" => u32::try_from(world.beds_in(house.plan.id)).unwrap_or(u32::MAX),
            "owner" => house.owner().map_or(0, |owner| owner.character),
            _ => return None,
        })
    })?;
    natives.ask("house_name", |world, house: u32| {
        world.house(house).map(|house| house.plan.name.to_string())
    })?;
    natives.ask("house_entry", |world, house: u32| {
        let entry = world.house(house).map(|house| house.plan.entry);
        (
            entry.map(|entry| entry.x),
            entry.map(|entry| entry.y),
            entry.map(|entry| entry.z),
        )
    })?;
    natives.ask("house_tiles", |world, house: u32| {
        world.house(house).map(|house| places(house.tiles().iter()))
    })?;
    natives.ask("house_doors", |world, house: u32| {
        let house = world.house(house)?;
        Some(places(house.doors().iter().map(|(_, place)| place)))
    })?;
    natives.ask("house_door", |world, (house, at): (u32, At)| {
        world.house(house)?.door_at(position(at))
    })?;
    natives.ask("house_list", |world, (house, number): (u32, u32)| {
        let house = world.house(house)?;
        Some(house.list(list(number)?).to_owned())
    })?;
    natives.ask(
        "house_may_edit",
        |world, (house, number, who): (u32, u32, Who)| {
            list(number).is_some_and(|list| world.may_edit(who.0, house, list))
        },
    )?;
    natives.ask("house_invites", |world, (house, who): (u32, Who)| {
        let access = |house: &House| world.house_access(who.0, house);
        world.house(house).map(access) > Some(HouseAccess::None)
    })?;
    natives.change(
        "house_write",
        |world, (house, number, text): (u32, u32, String)| {
            let list = list(number);
            if let Some(list) = list {
                world.write_house_list(house, list, &text);
            }
            list.is_some()
        },
    )?;
    natives.change(
        "house_show",
        |world, (who, house, number): (Who, u32, u32)| {
            list(number).is_some_and(|list| world.show_house_list(who.0, house, list).is_ok())
        },
    )?;
    natives.change("house_kick", |world, (who, other): (Who, Who)| {
        outcome(world.kick(who.0, other.0))
    })?;
    // To a player in the world, or to nobody.
    natives.change("house_give", |world, (house, who): (u32, Option<Who>)| {
        let owner = who.map(|who| tenant(world, who));
        if owner == Some(None) {
            return false;
        }
        world.set_house_owner(house, owner.flatten());
        true
    })
}

fn tenant(world: &World, who: Who) -> Option<Tenant> {
    let creature = world.creature(who.0)?;
    let player = Creature::player(creature)?;
    Some(Tenant {
        character: player.character,
        account: player.account,
        name: creature.name.as_ref().into(),
    })
}
