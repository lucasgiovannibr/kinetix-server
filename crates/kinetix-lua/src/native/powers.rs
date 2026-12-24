// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Icons, being held or immune, and what only monks have, for scripts.

use kinetix_core::{Direction, Element};
use kinetix_game::{Creature, Icon, Virtue, flat_bonus};

use crate::object::Who;

use super::{Natives, position};

fn numbered(direction: Direction) -> u8 {
    match direction {
        Direction::North => 0,
        Direction::East => 1,
        Direction::South => 2,
        Direction::West => 3,
        Direction::SouthWest => 4,
        Direction::SouthEast => 5,
        Direction::NorthWest => 6,
        Direction::NorthEast => 7,
    }
}

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change(
        "set_icon",
        |world, (who, key, category, icon, count): (Who, String, u8, u8, u16)| {
            let key = key.into();
            world.set_icon(
                who.0,
                Icon {
                    key,
                    category,
                    icon,
                    count,
                },
            );
        },
    )?;
    natives.change("remove_icon", |world, (who, key): (Who, String)| {
        world.remove_icon(who.0, &key);
    })?;
    natives.ask("icon", |world, (who, key): (Who, String)| {
        let icon = world.creature(who.0)?.icon(&key)?;
        Some(vec![
            u16::from(icon.category),
            u16::from(icon.icon),
            icon.count,
        ])
    })?;
    natives.change("hold", |world, (who, held): (Who, bool)| {
        world.set_held(who.0, held);
    })?;
    natives.ask("held", |world, who: Who| {
        world.creature(who.0).is_some_and(Creature::is_held)
    })?;
    natives.change("fix_direction", |world, (who, fixed): (Who, bool)| {
        world.fix_direction(who.0, fixed);
    })?;
    natives.ask("direction_fixed", |world, who: Who| {
        let creature = world.creature(who.0);
        creature.is_some_and(Creature::has_fixed_direction)
    })?;
    natives.change("hide_health", |world, (who, hidden): (Who, bool)| {
        world.hide_health(who.0, hidden);
    })?;
    natives.ask("hides_health", |world, who: Who| {
        world.creature(who.0).is_some_and(Creature::hides_health)
    })?;
    natives.change("set_immune", |world, (who, immune): (Who, bool)| {
        world.set_immune(who.0, immune);
    })?;
    natives.ask("immune", |world, who: Who| {
        world.creature(who.0).is_some_and(Creature::is_immune)
    })?;
    natives.change(
        "keep_distance",
        |world, (who, distance, time): (Who, u8, u32)| world.keep_distance(who.0, distance, time),
    )?;
    natives.change(
        "become_monster",
        |world, (who, name, heal): (Who, String, bool)| world.become_kind(who.0, &name, heal),
    )?;
    natives.ask(
        "way_of",
        |world, (who, x, y, z, near, far, sight): (Who, u16, u16, u8, u16, u16, bool)| {
            let way = world.way_of(who.0, position((x, y, z)), near, far, sight)?;
            Some(way.into_iter().map(numbered).collect::<Vec<_>>())
        },
    )?;
    natives.ask(
        "way",
        |world, (from, to, near, far, sight): (Vec<u16>, Vec<u16>, u16, u16, bool)| {
            let at = |place: &[u16]| {
                let [x, y, z] = *place else { return None };
                Some(position((x, y, u8::try_from(z).ok()?)))
            };
            let way = world.way(at(&from)?, at(&to)?, near, far, sight)?;
            Some(way.into_iter().map(numbered).collect::<Vec<_>>())
        },
    )?;
    add_casting(natives)
}

fn add_casting(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("flat_bonus", |_, level: u32| flat_bonus(level))?;
    natives.ask("harmony", |world, who: Who| {
        let player = world.creature(who.0)?.player()?;
        Some((player.harmony, player.virtue as u8, world.is_serene(who.0)))
            .map(|(harmony, virtue, serene)| vec![harmony, virtue, u8::from(serene)])
    })?;
    natives.ask("harmony_bonus", |world, who: Who| {
        world.harmony_bonus(who.0)
    })?;
    natives.change("build_harmony", |world, (who, charges): (Who, u8)| {
        world.build_harmony(who.0, charges);
    })?;
    natives.change("spend_harmony", |world, who: Who| {
        world.spend_harmony(who.0)
    })?;
    natives.change("set_virtue", |world, (who, virtue): (Who, u8)| {
        let virtue = Virtue::numbered(virtue);
        if let Some(virtue) = virtue {
            world.set_virtue(who.0, virtue);
        }
        virtue.is_some()
    })?;
    // Of these spells, or of all without a list.
    natives.change(
        "shorten_waits",
        |world, (who, spells, time): (Who, Option<Vec<u16>>, u32)| {
            world.shorten_waits(who.0, spells.as_deref(), time);
        },
    )?;
    natives.change(
        "wait_spell",
        |world, (who, spell, time): (Who, u16, u32)| {
            world.wait_spell(who.0, spell, time);
        },
    )?;
    natives.ask("magic_for", |world, (who, kind): (Who, u8)| {
        let element = Element::numbered(kind)?;
        Some(world.magic_level_of(who.0, element))
    })?;
    natives.ask("bond", |world, who: Who| {
        world.weapon_bond(who.0).map(|element| element as u8)
    })?;
    natives.ask("stance", |world, who: Who| {
        let player = world.creature(who.0)?.player()?;
        player.stance().map(|element| element as u8)
    })?;
    natives.change("set_stance", |world, (who, kind): (Who, Option<u8>)| {
        world.set_stance(who.0, kind.and_then(Element::numbered));
    })
}
