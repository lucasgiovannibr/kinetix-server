// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::BTreeMap;

use kinetix_core::Data;
use kinetix_game::{Creature, Store, World};
use mlua::{IntoLua, Lua, Value};

use crate::{context::Context, object::Who};

use super::Natives;

/// Adds what scripts keep about a player, or about the world when no player is
/// given.
pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.add("data", |lua, (who, name): (Option<Who>, String)| {
        let context = Context::of(lua)?;
        let value = {
            let mut world = context.world();
            store(&mut world, who).and_then(|store| store.get(&name).cloned())
        };
        value.map(|value| into_lua(value, lua)).transpose()
    })?;
    // False when the player is gone.
    natives.add(
        "set_data",
        |lua, (who, name, value): (Option<Who>, String, Value)| {
            let value = match value {
                Value::Nil => None,
                value => Some(from_lua(&value, Data::DEEPEST)?),
            };
            if value
                .as_ref()
                .is_some_and(|value| value.size() > Data::LARGEST)
            {
                return Err(mlua::Error::runtime("the value is too large to be kept"));
            }
            let context = Context::of(lua)?;
            let mut world = context.world();
            let Some(store) = store(&mut world, who) else {
                return Ok(false);
            };
            if store.set(&name, value) {
                Ok(true)
            } else {
                Err(mlua::Error::runtime(format!(
                    "a name needs 1 to {} letters",
                    Data::LONGEST_NAME
                )))
            }
        },
    )?;
    natives.add("data_names", |lua, (who, prefix): (Option<Who>, String)| {
        let context = Context::of(lua)?;
        let mut world = context.world();
        let mut names: Vec<String> = store(&mut world, who)
            .map(|store| store.names(&prefix).map(str::to_owned).collect())
            .unwrap_or_default();
        names.sort();
        Ok(names)
    })
}

fn store(world: &mut World, who: Option<Who>) -> Option<&mut Store> {
    match who {
        None => Some(&mut world.data),
        Some(who) => world
            .creature_mut(who.0)
            .and_then(Creature::player_mut)
            .map(|player| &mut player.data),
    }
}

fn into_lua(value: Data, lua: &Lua) -> mlua::Result<Value> {
    Ok(match value {
        Data::Flag(flag) => Value::Boolean(flag),
        Data::Whole(number) => number.into_lua(lua)?,
        Data::Real(number) => Value::Number(number),
        Data::Text(text) => text.into_lua(lua)?,
        Data::List(list) => {
            let table = lua.create_table()?;
            for value in list {
                table.raw_push(into_lua(value, lua)?)?;
            }
            Value::Table(table)
        }
        Data::Map(map) => {
            let table = lua.create_table()?;
            for (name, value) in map {
                table.raw_set(name, into_lua(value, lua)?)?;
            }
            Value::Table(table)
        }
    })
}

fn from_lua(value: &Value, deepest: usize) -> mlua::Result<Data> {
    let wrong = |what: &str| Err(mlua::Error::runtime(format!("{what} cannot be kept")));
    match value {
        Value::Boolean(flag) => Ok(Data::Flag(*flag)),
        Value::Integer(number) => Ok(Data::Whole(*number)),
        Value::Number(number) if number.is_finite() => {
            Ok(whole(*number).map_or(Data::Real(*number), Data::Whole))
        }
        Value::Number(_) => wrong("a number without end"),
        Value::String(text) => Ok(Data::Text(text.to_str()?.to_owned())),
        Value::Table(_) if deepest == 0 => wrong("a table this deep"),
        Value::Table(table) => {
            let length = table.raw_len();
            let entries = table.pairs::<Value, Value>().count();
            if length > 0 && entries == length {
                let list = table.sequence_values::<Value>();
                let list = list.map(|value| from_lua(&value?, deepest - 1));
                return list.collect::<mlua::Result<_>>().map(Data::List);
            }
            let mut map = BTreeMap::new();
            for pair in table.pairs::<Value, Value>() {
                let (name, value) = pair?;
                // Numbers become text, as in the lists of Canary.
                let Some(name) = name
                    .to_string()
                    .ok()
                    .filter(|_| matches!(name, Value::String(_) | Value::Integer(_)))
                else {
                    return wrong("a table with such keys");
                };
                map.insert(name, from_lua(&value, deepest - 1)?);
            }
            Ok(Data::Map(map))
        }
        other => wrong(&format!("a {}", other.type_name())),
    }
}

/// Lua has a single kind of number; up to here none loses its last digit.
fn whole(number: f64) -> Option<i64> {
    const EXACT: f64 = 9_007_199_254_740_992.0;
    #[expect(clippy::cast_possible_truncation, reason = "checked by the condition")]
    (number.fract() == 0.0 && number.abs() <= EXACT).then_some(number as i64)
}
