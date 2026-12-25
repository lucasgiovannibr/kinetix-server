// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What only scripts of the staff ask for.

use kinetix_game::{Creature, Demand, Gate, Silence};

use crate::object::Who;

use super::Natives;

fn silence(name: &str) -> Option<Silence> {
    match name {
        "everywhere" => Some(Silence::Everywhere),
        "help" => Some(Silence::Help),
        _ => None,
    }
}

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change("hide", |world, (who, hidden): (Who, bool)| {
        world.hide(who.0, hidden);
        world.is_hidden(who.0) == hidden
    })?;
    natives.change(
        "give_reward",
        |world, (who, item, count): (Who, u16, u32)| world.give_reward(who.0, item, count),
    )?;
    natives.change("reset_charms", |world, who: Who| world.reset_charms(who.0))?;
    natives.change("open_charms", |world, who: Who| world.open_charms(who.0))?;
    natives.change("set_skull", |world, (who, skull, time): (Who, u8, u64)| {
        world.set_skull(who.0, skull, time)
    })?;
    natives.ask("hidden", |world, who: Who| world.is_hidden(who.0))?;
    natives.ask("hides_from", |world, (who, viewer): (Who, Who)| {
        world.hides_from(who.0, viewer.0)
    })?;
    natives.change(
        "silence",
        |world, (who, place, seconds): (Who, String, u32)| {
            silence(&place).is_some_and(|place| world.silence(who.0, place, seconds))
        },
    )?;
    natives.ask("silent_for", |world, (who, place): (Who, String)| {
        silence(&place).map(|place| world.silent_for(who.0, place))
    })?;
    natives.ask("gate", |world, ()| match world.gate() {
        Gate::Open => "open",
        Gate::Closed => "closed",
        Gate::Maintenance => "maintenance",
    })?;
    natives.change("set_gate", |world, gate: String| {
        world.set_gate(match gate.as_str() {
            "open" => Gate::Open,
            "closed" => Gate::Closed,
            "maintenance" => Gate::Maintenance,
            _ => return false,
        });
        true
    })?;
    natives.change("save_all", |world, ()| world.demand(Demand::Save))?;
    natives.change("shut_down", |world, ()| world.demand(Demand::Shutdown))?;
    natives.change("clean_map", |world, ()| world.clean_map())?;
    // None while nobody plays it.
    natives.ask("address", |world, who: Who| {
        let player = world.creature(who.0).and_then(Creature::player);
        player.and_then(|player| Some(player.address?.to_string()))
    })
}
