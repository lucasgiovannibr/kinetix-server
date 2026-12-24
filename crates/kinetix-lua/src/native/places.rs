// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::{GROUND_FLOOR, MAX_FLOOR, Position};
use kinetix_game::{GameEvent, World};

use crate::object::{Thing, Who};

use super::{Natives, all, position, things};

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("time_of_day", |world, ()| world.time_of_day())?;
    natives.ask("daylight", |world, ()| world.daylight())?;
    natives.ask("tile_exists", |world, (x, y, z): (u16, u16, u8)| {
        world.stack(position((x, y, z))).is_some()
    })?;
    // Types of the items from the bottom up, without touching any.
    natives.ask("tile_types", |world, (x, y, z): (u16, u16, u8)| {
        let stack = world.stack(position((x, y, z))).into_iter().flatten();
        stack.map(|item| item.type_id()).collect::<Vec<_>>()
    })?;
    // Amount of the item at a place of the stack, which counts from one.
    natives.ask(
        "tile_count",
        |world, (x, y, z, index): (u16, u16, u8, usize)| {
            let mut stack = world.stack(position((x, y, z)))?;
            Some(stack.nth(index.checked_sub(1)?)?.look().count)
        },
    )?;
    natives.change(
        "tile_item",
        |world, (x, y, z, index): (u16, u16, u8, usize)| {
            let pointed = world.point_at(position((x, y, z)), index.checked_sub(1)?)?;
            world.hold(&pointed).map(Thing)
        },
    )?;
    natives.change("tile_items", |world, (x, y, z): (u16, u16, u8)| {
        let at = position((x, y, z));
        let count = world.stack(at).map_or(0, Iterator::count);
        let items = (0..count).filter_map(|index| {
            let pointed = world.point_at(at, index)?;
            world.hold(&pointed)
        });
        things(items.collect::<Vec<_>>())
    })?;
    // Place of the item on top, among the loose ones or the others.
    natives.ask(
        "tile_top",
        |world, (x, y, z, loose): (u16, u16, u8, bool)| {
            let index = world.top_item(position((x, y, z)), loose)?;
            Some(index + 1)
        },
    )?;
    natives.ask("tile_creatures", |world, (x, y, z): (u16, u16, u8)| {
        all(world.creatures_at(position((x, y, z))))
    })?;
    natives.ask(
        "tile_is",
        |world, (x, y, z, what): (u16, u16, u8, String)| {
            let traits = world.traits(position((x, y, z)));
            match what.as_str() {
                "ground" => Ok(traits.has_ground()),
                "blocked" => Ok(traits.blocks()),
                "walled" => Ok(traits.walled()),
                "house" => Ok(world.house_at(position((x, y, z))).is_some()),
                "avoided" => Ok(traits.avoided()),
                "opaque" => Ok(traits.blocks_sight()),
                _ => Err(mlua::Error::runtime("nothing is known as that of a tile")),
            }
        },
    )?;
    natives.ask("is_resting_area", |world, (x, y, z): (u16, u16, u8)| {
        world.is_resting_area(position((x, y, z)))
    })?;
    natives.ask("tile_flags", |world, (x, y, z): (u16, u16, u8)| {
        world.tile_flags(position((x, y, z)))
    })?;
    natives.ask(
        "around",
        |world, (x, y, z, wide, tall, floors): (u16, u16, u8, u16, u16, bool)| {
            around(world, position((x, y, z)), wide, tall, floors)
        },
    )?;
    natives.ask(
        "clear_line",
        |world, (x, y, z, to_x, to_y, to_z): (u16, u16, u8, u16, u16, u8)| {
            z == to_z && world.has_clear_line(position((x, y, z)), position((to_x, to_y, to_z)))
        },
    )?;
    natives.change(
        "effect",
        |world, (x, y, z, effect, only): (u16, u16, u8, u16, Option<Who>)| {
            world.announce(GameEvent::Effect {
                position: position((x, y, z)),
                effect,
                only: only.map(|who| who.0),
            });
        },
    )?;
    natives.change(
        "missile",
        |world, (x, y, z, to_x, to_y, to_z, missile): (u16, u16, u8, u16, u16, u8, u16)| {
            world.announce(GameEvent::Missile {
                from: position((x, y, z)),
                to: position((to_x, to_y, to_z)),
                missile,
            });
        },
    )?;
    natives.change(
        "sound",
        |world, (x, y, z, sound, only): (u16, u16, u8, u16, Option<Who>)| {
            world.announce(GameEvent::Sound {
                position: position((x, y, z)),
                sound,
                only: only.map(|who| who.0),
            });
        },
    )
}

/// Creatures up to some tiles away, on the floor or on all that can be seen
/// from it.
fn around(world: &World, center: Position, wide: u16, tall: u16, floors: bool) -> Vec<Who> {
    let floors = if !floors {
        center.z..=center.z
    } else if center.z <= GROUND_FLOOR {
        0..=GROUND_FLOOR
    } else {
        center.z - 2..=MAX_FLOOR.min(center.z + 2)
    };
    all(world
        .creatures_around(center, wide.max(tall), floors)
        .filter(|&id| {
            world.creature(id).is_some_and(|creature| {
                let at = creature.position();
                at.x.abs_diff(center.x) <= wide && at.y.abs_diff(center.y) <= tall
            })
        }))
}
