// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Hirelings: what the store and their conversation do with them.

use kinetix_game::{Hireling, Job};
use mlua::{Lua, Table};

use crate::{
    context::Context,
    object::{Thing, Who},
};

use super::{Natives, outcome};

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // The number of the new one, or nothing and the reason.
    natives.change(
        "hire",
        |world, (who, name, is_male): (Who, String, bool)| match world.hire(who.0, &name, is_male) {
            Ok(number) => (Some(number), None),
            Err(reason) => (None, Some(reason.to_string())),
        },
    )?;
    // What is known of each one of a player, those at work last.
    natives.add("hirelings", |lua, who: Who| {
        let context = Context::of(lua)?;
        let all = context.world().hirelings(who.0);
        let all = all.iter().map(|own| {
            let facts = facts(lua, &own.hireling)?;
            facts.set("number", own.number)?;
            facts.set("works", own.is_working)?;
            Ok(facts)
        });
        all.collect::<mlua::Result<Vec<_>>>()
    })?;
    natives.add("hireling", |lua, npc: Who| {
        let context = Context::of(lua)?;
        let hireling = context.world().hireling(npc.0);
        hireling.map(|it| facts(lua, &it)).transpose()
    })?;
    natives.ask("hireling_lamp", |world, (who, number): (Who, u64)| {
        world.hireling_lamp(who.0, number).map(Thing)
    })?;
    natives.ask("is_master", |world, (who, npc): (Who, Who)| {
        world.is_master(who.0, npc.0)
    })?;
    natives.change("summon_hireling", |world, (who, lamp): (Who, Thing)| {
        outcome(world.summon_hireling(who.0, lamp.0))
    })?;
    natives.change("dismiss_hireling", |world, (who, npc): (Who, Who)| {
        outcome(world.dismiss_hireling(who.0, npc.0))
    })?;
    natives.change(
        "rename_hireling",
        |world, (who, number, name): (Who, u64, String)| {
            world.rename_hireling(who.0, number, &name)
        },
    )?;
    natives.change("change_hireling_sex", |world, (who, number): (Who, u64)| {
        world.change_hireling_sex(who.0, number)
    })?;
    natives.change("teach_hirelings", |world, who: Who| {
        world.teach_hirelings(who.0);
    })?;
    natives.change("show_hireling_looks", |world, (who, npc): (Who, Who)| {
        outcome(world.show_hireling_looks(who.0, npc.0))
    })?;
    natives.change("settle_hirelings", |world, ()| world.settle_hirelings())
}

fn facts(lua: &Lua, hireling: &Hireling) -> mlua::Result<Table> {
    let facts = lua.create_table()?;
    facts.set("name", &*hireling.name)?;
    facts.set("male", hireling.is_male)?;
    facts.set("look", hireling.outfit().look)?;
    for job in Job::ALL {
        facts.set(job.key(), hireling.knows(job))?;
    }
    Ok(facts)
}
