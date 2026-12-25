// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The functions Lua is given. They check their values and leave the rules to
//! the world; names and conveniences are made in Lua, on top of them.

mod boards;
mod coins;
mod combat;
mod creatures;
mod echoes;
mod files;
mod forge;
mod growth;
mod guilds;
mod hirelings;
mod houses;
mod items;
mod monsters;
mod npcs;
mod parties;
mod places;
mod powers;
mod proficiency;
mod regions;
mod staff;
mod values;
mod wardrobe;
mod wheel;

use kinetix_core::Position;
use kinetix_game::{Refusal, World};
use mlua::{FromLua, FromLuaMulti, IntoLuaMulti, Lua, Table, Value};

use crate::{
    context::Context,
    object::{self, Thing, Who, finder, make},
    registry::{Command, Event, Handler, Key},
};

pub use coins::told;

/// What an operation answers: whether it was done and, if not, why.
type Outcome = (bool, Option<String>);

fn outcome<T>(result: Result<T, Refusal>) -> Outcome {
    match result {
        Ok(_) => (true, None),
        Err(reason) => (false, Some(reason.to_string())),
    }
}

/// Adds functions to the table Lua receives.
struct Natives<'a> {
    lua: &'a Lua,
    table: Table,
}

impl Natives<'_> {
    /// A function that only looks at the world.
    fn ask<A: FromLuaMulti, R: IntoLuaMulti>(
        &self,
        name: &str,
        ask: impl Fn(&World, A) -> R + 'static,
    ) -> mlua::Result<()> {
        self.add(name, move |lua, arguments| {
            let context = Context::of(lua)?;
            let answer = ask(&context.world(), arguments);
            Ok(answer)
        })
    }

    /// A function that changes the world. What it causes is told and answered
    /// before it returns.
    fn change<A: FromLuaMulti, R: IntoLuaMulti>(
        &self,
        name: &str,
        change: impl Fn(&mut World, A) -> R + 'static,
    ) -> mlua::Result<()> {
        self.add(name, move |lua, arguments| {
            let context = Context::of(lua)?;
            let answer = change(&mut context.world(), arguments);
            context.settle(lua);
            Ok(answer)
        })
    }

    fn add<A: FromLuaMulti, R: IntoLuaMulti>(
        &self,
        name: &str,
        run: impl Fn(&Lua, A) -> mlua::Result<R> + 'static,
    ) -> mlua::Result<()> {
        let run = move |lua: &Lua, arguments| {
            // It may be all that a script does again and again.
            if Context::of(lua)?.watch.is_lost() {
                return Err(mlua::Error::runtime("stopped, as it seems to never end"));
            }
            run(lua, arguments)
        };
        self.table.set(name, self.lua.create_function(run)?)
    }
}

/// Coordinates of a tile, given as three numbers.
type At = (u16, u16, u8);

fn position((x, y, z): At) -> Position {
    Position::new(x, y, z)
}

pub fn table(lua: &Lua) -> mlua::Result<Table> {
    let natives = Natives {
        lua,
        table: lua.create_table()?,
    };
    combat::add(&natives)?;
    creatures::add(&natives)?;
    monsters::add(&natives)?;
    npcs::add(&natives)?;
    parties::add(&natives)?;
    guilds::add(&natives)?;
    houses::add(&natives)?;
    growth::add(&natives)?;
    powers::add(&natives)?;
    wardrobe::add(&natives)?;
    wheel::add(&natives)?;
    proficiency::add(&natives)?;
    boards::add(&natives)?;
    forge::add(&natives)?;
    echoes::add(&natives)?;
    coins::add(&natives)?;
    hirelings::add(&natives)?;
    regions::add(&natives)?;
    items::add(&natives)?;
    places::add(&natives)?;
    values::add(&natives)?;
    staff::add(&natives)?;
    files::add(&natives)?;
    add_objects(&natives)?;
    add_events(&natives)?;
    Ok(natives.table)
}

fn add_objects(natives: &Natives<'_>) -> mlua::Result<()> {
    // How members of a class are found. It must be set before the first object.
    natives.add("set_finder", |lua, (class, find): (u8, mlua::Function)| {
        lua.set_named_registry_value(&finder(class), find)
    })?;
    natives.table.set("classes", object::CLASSES)?;
    natives.add("class_of", |_, value: Value| {
        Ok(object::read(&value).map(|(class, _)| class))
    })?;
    natives.add("as_class", |lua, (value, class): (Value, u8)| {
        let (known, target) = object::read(&value)
            .ok_or_else(|| mlua::Error::runtime("a player or an item is expected"))?;
        if known == class {
            Ok(value)
        } else {
            make(lua, class, target)
        }
    })
}

fn add_events(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.add(
        "answer",
        |lua, (event, kind, key, number, far): (String, String, Value, u32, bool)| {
            let event = match event.as_str() {
                "use" => Event::Use,
                "step_in" => Event::StepIn,
                "step_out" => Event::StepOut,
                "laid" => Event::Laid,
                "lifted" => Event::Lifted,
                "worn" => Event::Worn,
                "taken_off" => Event::TakenOff,
                _ => return Err(mlua::Error::runtime("there is no such event")),
            };
            let key = match kind.as_str() {
                "position" => {
                    let at = Table::from_lua(key, lua)?;
                    Key::Position(position((at.get("x")?, at.get("y")?, at.get("z")?)))
                }
                "unique_id" => Key::Unique(u16::from_lua(key, lua)?),
                "action_id" => Key::Action(u16::from_lua(key, lua)?),
                "type" => Key::Type(u16::from_lua(key, lua)?),
                _ => return Err(mlua::Error::runtime("there is no such mark")),
            };
            let context = Context::of(lua)?;
            let added = context
                .registry
                .borrow_mut()
                .add(event, key, Handler { number, far });
            Ok(added)
        },
    )?;
    natives.add(
        "answer_word",
        |lua, (word, number, rank): (String, u32, u8)| {
            let context = Context::of(lua)?;
            let command = Command { number, rank };
            let added = context.registry.borrow_mut().add_command(&word, command);
            Ok(added)
        },
    )?;
    natives.add("keep_waiting", |lua, (number, reason): (u32, String)| {
        let context = Context::of(lua)?;
        context.registry.borrow_mut().keep_waiting(number, &reason);
        Ok(())
    })?;
    natives.add("start_timer", |lua, delay: f64| {
        // Longer than a script could mean, and still far from overflowing.
        const LONGEST: f64 = 4e9;
        if !(0.0..=LONGEST).contains(&delay) {
            return Err(mlua::Error::runtime("the time is out of range"));
        }
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "checked right above"
        )]
        // Without a pause it could run again and again while the world waits.
        let delay = (delay as u64).max(1);
        Ok(Context::of(lua)?.start_timer(delay))
    })?;
    natives.add("now", |lua, ()| Ok(Context::of(lua)?.now.get()))?;
    natives.add("log", |_, (level, text): (String, String)| {
        match level.as_str() {
            "error" => tracing::error!("{text}"),
            "warn" => tracing::warn!("{text}"),
            "info" => tracing::info!("{text}"),
            _ => tracing::debug!("{text}"),
        }
        Ok(())
    })
}

/// Turns creatures into Lua objects.
fn all(ids: impl IntoIterator<Item = kinetix_game::CreatureId>) -> Vec<Who> {
    ids.into_iter().map(Who).collect()
}

fn things(items: impl IntoIterator<Item = kinetix_game::ItemHandle>) -> Vec<Thing> {
    items.into_iter().map(Thing).collect()
}
