// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the store, the calendar and the task board change in the game.

use kinetix_game::{Act, Attack, Creature, Elite, Might, Player, Quarry, Talisman};
use mlua::Table;

use crate::{context::Context, object::Who};

use super::Natives;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // The boost of the store, its seconds, that of the calendar and whether
    // the time of the first is stopped.
    natives.ask("boosts", |world, who: Who| {
        let player = world.creature(who.0).and_then(Creature::player);
        let boosts = player.map(Player::boosts).unwrap_or_default();
        let (percent, seconds) = boosts.store;
        (percent, seconds, boosts.calendar, boosts.paused)
    })?;
    natives.change(
        "set_store_boost",
        |world, (who, percent, seconds): (Who, Option<u16>, Option<u32>)| {
            world.set_store_boost(who.0, percent, seconds);
        },
    )?;
    natives.change(
        "set_concoction",
        |world, (who, item, seconds): (Who, u16, u32)| world.set_concoction(who.0, item, seconds),
    )?;
    natives.change("set_event_experience", |world, percent: u16| {
        world.set_event_experience(percent);
    })?;
    natives.change(
        "celebrate",
        |world, (rates, beasts, bosses): ([u16; 5], bool, bool)| {
            let [skill, loot, boss_loot, births, forge] = rates;
            world.celebrate(kinetix_game::Festivity {
                skill,
                loot,
                boss_loot,
                births,
                forge: i16::try_from(i32::from(forge) - 100).unwrap_or(i16::MAX),
                double_bestiary: beasts,
                double_bosstiary: bosses,
            });
        },
    )?;
    natives.change("set_calendar_boost", |world, (who, percent): (Who, u16)| {
        world.set_calendar_boost(who.0, percent);
    })?;
    natives.change("set_hazard", |world, (who, level): (Who, u16)| {
        world.set_hazard(who.0, level);
    })?;
    natives.ask("hazard", |world, who: Who| world.hazard_of(who.0))?;
    natives.ask("is_hazardous", |world, who: Who| world.is_hazardous(who.0))?;
    natives.ask("hazard_faced", |world, who: Who| world.hazard_faced(who.0))?;
    natives.change("spare_hazard", |world, (who, spared): (Who, bool)| {
        world.spare_hazard(who.0, spared);
    })?;
    souls(natives)?;
    natives.add("set_quarries", |lua, (who, list): (Who, Vec<Table>)| {
        let quarries = list.iter().map(quarry).collect::<mlua::Result<_>>()?;
        Context::of(lua)?.world().set_quarries(who.0, quarries);
        Ok(())
    })
}

/// The soulpit and animus mastery.
fn souls(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change(
        "embrace",
        |world, (who, stacks, might): (Who, u8, Option<String>)| {
            let might = might.and_then(|might| match &*might {
                "overpower" => Some(Might::Overpower),
                "enrage" => Some(Might::Enrage),
                _ => None,
            });
            world.embrace(who.0, stacks, might)
        },
    )?;
    natives.ask("is_soul", |world, who: Who| world.is_soul(who.0))?;
    // A spell of a script, how often it may come, in milliseconds, and its
    // chance each time, in a hundred.
    natives.change(
        "teach_spell",
        |world, (who, name, every_ms, chance): (Who, String, u32, u8)| {
            let attack = Attack {
                every_ms,
                chance,
                range: 0,
                act: Act::Script {
                    name: name.into(),
                    amount: (0, 0),
                },
            };
            world.teach_attack(who.0, attack)
        },
    )?;
    natives.ask("has_animus", |world, (who, race): (Who, u16)| {
        world.has_animus(who.0, race)
    })?;
    natives.ask("animus_count", |world, who: Who| world.animus_count(who.0))?;
    natives.change("set_animus", |world, (who, race, on): (Who, u16, bool)| {
        world.set_animus(who.0, race, on)
    })?;
    natives.change("master_soul", |world, (who, race): (Who, u16)| {
        world.master_soul(who.0, race);
    })
}

fn quarry(table: &Table) -> mlua::Result<Quarry> {
    let talisman = match table.get::<Option<Table>>("talisman")? {
        Some(talisman) => Some(Talisman {
            item: talisman.get("item")?,
            damage: (talisman.get("damage")?, talisman.get("damage_chance")?),
            life_leech: (talisman.get("leech")?, talisman.get("leech_chance")?),
        }),
        None => None,
    };
    let elite = match table.get::<Option<Table>>("elite")? {
        Some(elite) => Some(Elite {
            hits_harder: elite.get("hits_harder")?,
            hurts_less: elite.get("hurts_less")?,
        }),
        None => None,
    };
    Ok(Quarry {
        race: table.get("race")?,
        marks: table.get("marks")?,
        talisman,
        elite,
    })
}
