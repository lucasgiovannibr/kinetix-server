// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::path::{Path, PathBuf};

use kinetix_data::{
    festivals::{self, Festival, Moment},
    map::BaseMap,
};
use mlua::{Lua, Table};

use crate::context::Context;

use super::Natives;

/// Adds what loading scripts takes.
pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // Lua files of a folder and of those inside it, always in the same order.
    natives.add("files", |_, folder: String| {
        let mut files = Vec::new();
        collect(Path::new(&folder), &mut files)
            .map_err(|error| mlua::Error::runtime(format!("{folder}: {error}")))?;
        files.sort();
        Ok(files
            .into_iter()
            .map(|file| file.to_string_lossy().replace('\\', "/"))
            .collect::<Vec<_>>())
    })?;
    // Puts a small map in the place of what is there, and tells how many
    // tiles it has.
    natives.add("lay_map", |lua, path: String| {
        let context = Context::of(lua)?;
        let mut world = context.world();
        let file = std::fs::File::open(&path);
        let file = file.map_err(|error| mlua::Error::runtime(format!("{path}: {error}")))?;
        let patch = BaseMap::load(std::io::BufReader::new(file), world.item_types());
        let patch = patch.map_err(|error| mlua::Error::runtime(format!("{path}: {error}")))?;
        Ok(world.lay_map(&patch))
    })?;
    natives.add("read", |lua, path: String| match std::fs::read(&path) {
        Ok(bytes) => {
            let bytes = bytes.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(&bytes);
            Ok((Some(lua.create_string(bytes)?), None))
        }
        Err(error) => Ok((None, Some(format!("{path}: {error}")))),
    })?;
    // The events of the year in the text of a file, and what is wrong in it.
    natives.add("festivals", |lua, source: String| {
        let (festivals, refused) =
            festivals::read(&source).map_err(|error| mlua::Error::runtime(error.to_string()))?;
        let year = festivals.into_iter().map(|it| festival_table(lua, it));
        Ok((year.collect::<mlua::Result<Vec<_>>>()?, refused))
    })
}

fn festival_table(lua: &Lua, festival: Festival) -> mlua::Result<Table> {
    let moment = |at: Moment| {
        let table = lua.create_table()?;
        table.set("year", at.year)?;
        table.set("month", at.month)?;
        table.set("day", at.day)?;
        table.set("hour", at.hour)?;
        table.set("min", at.minute)?;
        table.set("sec", at.second)?;
        Ok::<_, mlua::Error>(table)
    };
    let own = festival.changes;
    let changes = lua.create_table()?;
    changes.set("experience", own.experience)?;
    changes.set("skill", own.skill)?;
    changes.set("loot", own.loot)?;
    changes.set("boss_loot", own.boss_loot)?;
    changes.set("births", own.births)?;
    changes.set("forge", own.forge)?;
    changes.set("boss_wait", own.boss_wait)?;
    changes.set("double_bestiary", own.double_bestiary)?;
    changes.set("double_bosstiary", own.double_bosstiary)?;
    changes.set("fast_exercise", own.fast_exercise)?;
    let table = lua.create_table()?;
    table.set("name", festival.name)?;
    table.set("from", moment(festival.from)?)?;
    table.set("till", moment(festival.until)?)?;
    table.set("script", festival.script)?;
    table.set("changes", changes)?;
    Ok(table)
}

fn collect(folder: &Path, files: &mut Vec<PathBuf>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(folder)? {
        let entry = entry?;
        let path = entry.path();
        if entry.file_type()?.is_dir() {
            collect(&path, files)?;
        } else if path.extension().is_some_and(|extension| extension == "lua") {
            files.push(path);
        }
    }
    Ok(())
}
