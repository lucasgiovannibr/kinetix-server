// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Outfits, mounts and familiars, for scripts.

use kinetix_data::wardrobe::Garment;

use crate::object::{Thing, Who};

use super::Natives;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("looks", |world, kind: String| {
        let list = match kind.as_str() {
            "outfits" => &world.wardrobe.outfits,
            "mounts" => &world.wardrobe.mounts,
            _ => &world.wardrobe.familiars,
        };
        let row = |it: &Garment| (it.number, it.look, it.fits, it.speed, it.name.to_string());
        let rows = list.iter().map(row);
        rows.map(|(number, look, fits, speed, name)| {
            (name, vec![number, look, u16::from(fits), speed])
        })
        .collect::<Vec<_>>()
        .into_iter()
        .map(|(name, numbers)| Look { name, numbers })
        .collect::<Vec<_>>()
    })?;
    natives.ask(
        "has_outfit",
        |world, (who, look, addons): (Who, u16, u8)| world.has_outfit(who.0, look, addons),
    )?;
    natives.change(
        "give_outfit",
        |world, (who, look, addons): (Who, u16, u8)| world.give_outfit(who.0, look, addons),
    )?;
    natives.change(
        "take_outfit",
        |world, (who, look, addons): (Who, u16, Option<u8>)| world.take_outfit(who.0, look, addons),
    )?;
    natives.ask("has_mount", |world, (who, mount): (Who, u16)| {
        world.has_mount(who.0, mount)
    })?;
    natives.change("give_mount", |world, (who, mount): (Who, u16)| {
        world.give_mount(who.0, mount)
    })?;
    natives.change("take_mount", |world, (who, mount): (Who, u16)| {
        world.take_mount(who.0, mount)
    })?;
    natives.ask("has_familiar", |world, (who, look): (Who, u16)| {
        world.has_familiar(who.0, look)
    })?;
    natives.change("give_familiar", |world, (who, look): (Who, u16)| {
        world.give_familiar(who.0, look)
    })?;
    natives.change("open_imbuing", |world, who: Who| world.open_imbuing(who.0))?;
    natives.change("close_imbuing", |world, who: Who| {
        world.close_imbuing(who.0);
    })?;
    natives.change(
        "use_imbuing_scroll",
        |world, (who, item, scroll): (Who, Thing, Thing)| {
            let done = world.use_imbuing_scroll(who.0, item.0, scroll.0);
            done.err()
        },
    )?;
    natives.change("clear_imbuements", |world, (who, item): (Who, Thing)| {
        world.clear_imbuements(who.0, item.0)
    })?;
    // Names, then seconds left, of what is in each place of an item.
    natives.ask("imbued", |world, item: Thing| {
        let there = world
            .item_of(item.0)
            .map(|item| world.imbued(item).collect::<Vec<_>>())
            .unwrap_or_default()
            .into_iter();
        let there = there.map(|there| {
            there.map_or_else(
                || (String::new(), 0),
                |(imbuement, seconds)| (imbuement.name.to_string(), seconds),
            )
        });
        there.unzip::<_, _, Vec<_>, Vec<_>>()
    })?;
    natives.change("open_wardrobe", |world, who: Who| {
        world.open_wardrobe(who.0);
    })?;
    natives.change("take_familiar", |world, (who, look): (Who, u16)| {
        world.take_familiar(who.0, look)
    })?;
    natives.change("choose_familiar", |world, (who, look): (Who, u16)| {
        let creature = world.creature_mut(who.0);
        if let Some(player) = creature.and_then(kinetix_game::Creature::player_mut) {
            player.closet.familiar = look;
        }
    })
}

struct Look {
    name: String,
    numbers: Vec<u16>,
}

impl mlua::IntoLua for Look {
    fn into_lua(self, lua: &mlua::Lua) -> mlua::Result<mlua::Value> {
        let row = lua.create_table()?;
        let [number, look, fits, speed] = self.numbers[..] else {
            return Ok(mlua::Value::Nil);
        };
        row.raw_set("name", self.name)?;
        row.raw_set("number", number)?;
        row.raw_set("look", look)?;
        row.raw_set("fits", fits)?;
        row.raw_set("speed", speed)?;
        Ok(mlua::Value::Table(row))
    }
}
