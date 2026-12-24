// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The Exaltation Forge and the monsters it makes stronger, for scripts.

use crate::object::Who;

use super::Natives;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change("open_forge", |world, who: Who| world.open_forge(who.0))?;
    natives.change("close_forge", |world, who: Who| world.close_forge(who.0))?;
    // Dust, its limit, slivers and cores.
    natives.ask("forge", |world, who: Who| {
        let forge = world.forge(who.0).cloned().unwrap_or_default();
        let [slivers, cores] = world.forge_parts(who.0);
        vec![forge.dust.into(), forge.limit.into(), slivers, cores]
    })?;
    natives.change("set_dust", |world, (who, dust): (Who, u16)| {
        world.set_dust(who.0, dust);
    })?;
    natives.change("set_dust_limit", |world, (who, limit): (Who, u16)| {
        world.set_dust_limit(who.0, limit);
    })?;
    natives.ask("forge_stacks", |world, who: Who| world.forge_stacks(who.0))?;
    natives.ask("is_touchable", |world, who: Who| world.is_touchable(who.0))?;
    natives.ask("influenced", |world, (): ()| {
        world.influenced().map(Who).collect::<Vec<_>>()
    })?;
    natives.ask("fiendish", |world, (): ()| {
        world.fiendish().map(|(id, _)| Who(id)).collect::<Vec<_>>()
    })?;
    // Milliseconds a monster stays fiendish, or nothing if it is not.
    natives.ask("fiendish_left", |world, who: Who| {
        let mut there = world.fiendish();
        there.find(|&(id, _)| id == who.0).map(|(_, left)| left)
    })?;
    natives.change("influence", |world, (who, stacks): (Who, Option<u8>)| {
        world.influence(who.0, stacks)
    })?;
    natives.change("make_fiendish", |world, who: Who| {
        world.make_fiendish(who.0)
    })?;
    natives.change("release", |world, who: Who| world.release(who.0))?;
    Ok(())
}
