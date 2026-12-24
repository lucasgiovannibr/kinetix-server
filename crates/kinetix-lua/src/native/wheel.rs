// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the wheel of destiny changes in spells, for scripts.

use kinetix_game::{GameEvent, SpellFacts, SpellRules, Vocation};

use crate::object::Who;

use super::{Natives, combat::Held};

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // Who may learn it comes by the names of vocations, and the last is the
    // value that tells who did when that is needed.
    natives.change(
        "note_spell",
        |world, (rules, who, lesson): (Held<SpellRules>, Vec<String>, Option<String>)| {
            const LAST: u8 = 10;
            let named = |&number: &u8| {
                let name = Vocation::name_of(number);
                who.iter().any(|it| it.eq_ignore_ascii_case(name))
            };
            world.note_spell(SpellFacts {
                rules: rules.0,
                vocations: (0..=LAST).filter(named).collect(),
                lesson: lesson.map(Into::into),
            });
        },
    )?;
    natives.change("tell_spells", |world, who: Who| {
        world.tell_once(GameEvent::SpellsAltered { id: who.0 });
    })?;
    natives.change("set_shrines", |world, (name, all): (String, i64)| {
        world.set_shrines(&name, all);
    })?;
    // What a player has for a spell: how many upgrades, the stage that taught
    // it, whether it reaches further, and more targets, range and seconds.
    natives.ask("spell_wheel", |world, (who, spell): (Who, u16)| {
        let powers = world.wheel(who.0)?.powers();
        let boost = powers.boost(spell);
        Some(vec![
            u32::from(powers.augment(spell)),
            u32::from(powers.mastery_of(spell)),
            u32::from(boost.widens),
            u32::from(boost.targets),
            u32::from(boost.range),
            u32::from(boost.lasts),
        ])
    })?;
    // Nothing for spells that no wheel teaches.
    natives.ask("taught_by_wheel", |world, (who, spell): (Who, u16)| {
        world.taught_by_wheel(who.0, spell)
    })?;
    natives.change("read_scroll", |world, (who, name): (Who, String)| {
        world.read_scroll(who.0, &name)
    })?;
    natives.change("become_avatar", |world, (who, lasts): (Who, u32)| {
        world.become_avatar(who.0, lasts);
    })?;
    natives.ask("avatar_left", |world, who: Who| world.avatar_left(who.0))?;
    natives.change("call_field", |world, who: Who| world.call_field(who.0))?;
    natives.change("runic_mastery", |world, (who, own): (Who, bool)| {
        world.runic_mastery(who.0, own)
    })?;
    natives.ask("destruction", |world, who: Who| world.destruction(who.0))
}
