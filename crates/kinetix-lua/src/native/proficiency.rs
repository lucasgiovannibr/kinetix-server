// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players learn about weapons, for scripts.

use crate::object::Who;

use super::Natives;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // Zero is the weapon held. False if there is nothing more to learn.
    natives.change(
        "study_weapon",
        |world, (who, amount, weapon): (Who, u32, u16)| {
            let weapon = match weapon {
                0 => world.weapon_studied(who.0),
                _ => Some(weapon),
            };
            weapon.is_some_and(|weapon| world.study_weapon(who.0, weapon, amount))
        },
    )?;
    Ok(())
}
