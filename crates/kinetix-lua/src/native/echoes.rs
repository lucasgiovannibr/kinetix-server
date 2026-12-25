// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Echo raids: what scripts tell about the map, and what the staff may do.

use kinetix_core::Position;
use kinetix_game::{EchoMark, Formation};

use crate::object::Who;

use super::Natives;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change("echo_parts", |world, (first, parts): (usize, Vec<u16>)| {
        world.note_echo_parts(first, &parts)
    })?;
    natives.change(
        "bar_echoes",
        |world, (x, y, to_x, to_y): (u16, u16, u16, u16)| {
            world.bar_echoes(Position::new(x, y, 0), Position::new(to_x, to_y, 0));
        },
    )?;
    natives.change("start_echoes", |world, ()| world.start_echoes())?;
    natives.change(
        "place_echo",
        |world, (x, y, z, race, formation): (u16, u16, u8, u16, Option<String>)| {
            let formation = formation.and_then(|it| match it.as_str() {
                "normal" => Some(Formation::Normal),
                "influenced" => Some(Formation::Influenced),
                "warden" => Some(Formation::Warden),
                _ => None,
            });
            world.place_echo(Position::new(x, y, z), race, formation)
        },
    )?;
    // The place of each and its race.
    natives.ask("echoes", |world, (): ()| {
        let all = world.echoes();
        all.map(|(at, race)| vec![at.x, at.y, at.z.into(), race])
            .collect::<Vec<_>>()
    })?;
    natives.ask("echo_mark", |world, who: Who| {
        world.echo_mark(who.0).map(|mark| match mark {
            EchoMark::Warden => "warden",
            EchoMark::Empowered => "empowered",
        })
    })?;
    natives.change("make_warden", |world, who: Who| world.make_warden(who.0))?;
    natives.change(
        "set_warden_defeated",
        |world, (who, race, defeated): (Who, u16, bool)| {
            world.set_warden_defeated(who.0, race, defeated)
        },
    )
}
