// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Regions of the map, for scripts. They are known by number.

use kinetix_game::World;

use super::{Natives, position};
use crate::object::Who;

type Corner = (u16, u16, u8);

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change("region", |world, ()| world.add_region())?;
    natives.change(
        "region_mark",
        |world, (region, x, y, z, to_x, to_y, to_z, inside): Marked| {
            if let Some(region) = world.region_mut(region) {
                region.mark(position((x, y, z)), position((to_x, to_y, to_z)), inside);
            }
        },
    )?;
    natives.change(
        "region_rule",
        |world, (region, name, value): (usize, String, bool)| {
            let Some(region) = world.region_mut(region) else {
                return false;
            };
            match name.as_str() {
                "is_hazardous" => region.is_hazardous = value,
                "bars_servants" => region.bars_servants = value,
                "bars_echoes" => region.bars_echoes = value,
                "keeps_monsters" => region.keeps_monsters = value,
                _ => return false,
            }
            true
        },
    )?;
    natives.ask("regions_at", |world, (x, y, z): Corner| {
        world.regions_at(position((x, y, z))).collect::<Vec<_>>()
    })?;
    natives.ask("region_creatures", |world, region: usize| {
        world
            .those_in(region)
            .into_iter()
            .map(Who)
            .collect::<Vec<_>>()
    })?;
    // Coordinates of each tile, one after the other.
    natives.ask("region_tiles", tiles)
}

type Marked = (usize, u16, u16, u8, u16, u16, u8, bool);

fn tiles(world: &World, region: usize) -> Vec<u16> {
    let tiles = world.tiles_of(region);
    let mut list = Vec::with_capacity(tiles.len() * 3);
    for tile in tiles {
        list.extend([tile.x, tile.y, u16::from(tile.z)]);
    }
    list
}
