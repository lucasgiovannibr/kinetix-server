// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What creatures and players are and become, for scripts.

use kinetix_game::{Creature, Feat, Vocation};
use mlua::Table;

use crate::{context::Context, object::Who};

use super::{Natives, combat::outfit};

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // Scripts also ask with the numbers of items, which are larger.
    natives.ask("numbered", |world, number: i64| {
        world.numbered(u32::try_from(number).ok()?).map(Who)
    })?;
    natives.ask("head_start", |world, who: Who| world.head_start(who.0))?;
    natives.change("set_health", |world, (who, health): (Who, u32)| {
        world.set_health(who.0, health);
    })?;
    natives.change("set_max_health", |world, (who, health): (Who, u32)| {
        world.set_max_health(who.0, health);
    })?;
    natives.change("add_speed", |world, (who, change): (Who, i32)| {
        world.add_speed(who.0, change);
    })?;
    natives.change("set_outfit", |world, (who, look): (Who, Table)| {
        world.set_outfit(who.0, outfit(&look)?);
        mlua::Result::Ok(())
    })?;
    natives.add("outfit", |lua, who: Who| {
        let context = Context::of(lua)?;
        let look = context.world().creature(who.0).map(Creature::shown_outfit);
        let Some(look) = look else { return Ok(None) };
        let table = lua.create_table()?;
        let [head, body, legs, feet] = look.colors;
        let [mount_head, mount_body, mount_legs, mount_feet] = look.mount_colors;
        table.raw_set("lookType", look.look)?;
        table.raw_set("lookTypeEx", look.item)?;
        table.raw_set("lookHead", head)?;
        table.raw_set("lookBody", body)?;
        table.raw_set("lookLegs", legs)?;
        table.raw_set("lookFeet", feet)?;
        table.raw_set("lookAddons", look.addons)?;
        table.raw_set("lookMount", look.mount)?;
        table.raw_set("lookMountHead", mount_head)?;
        table.raw_set("lookMountBody", mount_body)?;
        table.raw_set("lookMountLegs", mount_legs)?;
        table.raw_set("lookMountFeet", mount_feet)?;
        Ok(Some(table))
    })?;
    natives.ask("target_of", |world, who: Who| {
        world.creature(who.0).and_then(Creature::target).map(Who)
    })?;
    natives.ask("master_of", |world, who: Who| {
        world.creature(who.0).and_then(Creature::master).map(Who)
    })?;
    // Who hurt it, how much and how many milliseconds ago, in a row.
    natives.add("wounds", |lua, who: Who| {
        let context = Context::of(lua)?;
        let wounds: Vec<_> = {
            let world = context.world();
            let now = world.now();
            world
                .wounds(who.0)
                .map(|(by, amount, at)| (Who(by), amount, now.saturating_sub(at)))
                .collect()
        };
        let list = lua.create_table()?;
        for (by, amount, ago) in wounds {
            list.raw_push(by)?;
            list.raw_push(amount)?;
            list.raw_push(ago)?;
        }
        Ok(list)
    })?;
    add_players(natives)
}

fn add_players(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("skill", |world, (who, skill): (Who, usize)| {
        let player = world.creature(who.0)?.player()?;
        let known = player.skills.get(skill)?;
        let whole = world.skill_level(who.0, skill);
        Some(vec![u64::from(known.level), u64::from(whole), known.tries])
    })?;
    natives.ask("magic", |world, who: Who| {
        let player = world.creature(who.0)?.player()?;
        let whole = world.magic_level(who.0);
        Some(vec![
            u64::from(player.magic.level),
            u64::from(whole),
            player.magic.tries,
        ])
    })?;
    natives.change("train", |world, (who, skill, tries): (Who, usize, u64)| {
        world.train(who.0, skill, tries);
    })?;
    natives.change("study", |world, (who, mana): (Who, u64)| {
        world.study(who.0, mana);
    })?;
    natives.change(
        "set_skill",
        |world, (who, skill, level, tries): (Who, usize, u16, u64)| {
            world.set_skill(who.0, skill, level, tries);
        },
    )?;
    natives.change(
        "train_away",
        |world, (who, skill, tries, most): (Who, usize, u64, u16)| {
            world.train_away(who.0, skill, tries, most)
        },
    )?;
    natives.change(
        "change_training_time",
        |world, (who, minutes): (Who, i32)| {
            world.change_training_time(who.0, minutes);
        },
    )?;
    natives.ask("training_time", |world, who: Who| {
        let player = world.creature(who.0).and_then(Creature::player);
        player.map(|player| player.offline_training_minutes)
    })?;
    natives.ask("earns_loot", |world, who: Who| world.earns_loot(who.0))?;
    natives.change("enter_market", |world, who: Who| {
        world.enter_market(who.0).is_ok()
    })?;
    natives.change("set_max_mana", |world, (who, most): (Who, u32)| {
        world.set_max_mana(who.0, most);
    })?;
    natives.change("set_capacity", |world, (who, most): (Who, u32)| {
        world.set_capacity(who.0, most);
    })?;
    natives.change("ask_save", |world, who: Who| world.ask_save(who.0))?;
    natives.change("send_away", |world, who: Who| world.send_away(who.0))?;
    natives.change(
        "offer_training",
        |world, (who, x, y, z): (Who, u16, u16, u8)| {
            world.offer_training(who.0, kinetix_core::Position::new(x, y, z));
        },
    )?;
    natives.ask("idle_time", |world, who: Who| world.idle_time(who.0))?;
    natives.change("set_training", |world, (who, trains): (Who, bool)| {
        world.set_training(who.0, trains);
    })?;
    natives.ask("is_training", |world, who: Who| world.is_training(who.0))?;
    natives.change(
        "show_text",
        |world, (who, type_id, text): (Who, u16, String)| {
            world.show_text(who.0, type_id, &text);
        },
    )?;
    natives.change("send", |world, (who, message): (Who, mlua::LuaString)| {
        world.send(who.0, &message.as_bytes())
    })?;
    // Health, mana, ounces, and the milliseconds for one point of the first
    // and two of the second.
    natives.ask("vocation_gains", |_, number: u8| {
        let vocation = Vocation::get(number);
        [vocation.gains().as_slice(), &vocation.recovery()].concat()
    })?;
    natives.ask(
        "tries_for",
        |_, (number, skill, level): (u8, usize, u16)| Vocation::get(number).tries_for(skill, level),
    )?;
    natives.ask("mana_for", |_, (number, level): (u8, u16)| {
        Vocation::get(number).mana_for(level)
    })?;
    natives.change("spend_mana", |world, (who, mana): (Who, u32)| {
        match world.spend_mana(who.0, mana) {
            Ok(()) => (true, None),
            Err(reason) => (false, Some(reason.to_string())),
        }
    })?;
    natives.change("add_experience", |world, (who, amount): (Who, u64)| {
        world.add_experience(who.0, amount);
    })?;
    natives.change("take_experience", |world, (who, amount): (Who, u64)| {
        world.take_experience(who.0, amount);
    })?;
    natives.change("add_soul", |world, (who, amount): (Who, i32)| {
        world.add_soul(who.0, amount);
    })?;
    natives.change("feed", |world, (who, seconds): (Who, u32)| {
        world.feed(who.0, seconds)
    })?;
    natives.change("set_vocation", |world, (who, vocation): (Who, u8)| {
        world.set_vocation(who.0, vocation);
    })?;
    natives.change("set_stamina", |world, (who, minutes): (Who, u16)| {
        world.set_stamina(who.0, minutes);
    })?;
    natives.change(
        "set_blessing",
        |world, (who, blessing, amount): (Who, u8, u8)| world.set_blessing(who.0, blessing, amount),
    )?;
    natives.change("set_town", |world, (who, town): (Who, u32)| {
        world.set_town(who.0, town)
    })?;
    natives.ask("may_leave", |world, who: Who| {
        world.may_leave(who.0).is_ok()
    })?;
    type About = (u16, String, String, bool, u8, u8);
    natives.change(
        "celebrate_achievement",
        |world, (who, name): (Who, String)| {
            world.celebrate_feat(who.0, Feat::Achievement(name.into()));
        },
    )?;
    natives.change("celebrate_spell", |world, (who, spell): (Who, u16)| {
        world.celebrate_feat(who.0, Feat::Spell(spell));
    })?;
    natives.change("note_achievement", |world, about: About| {
        let (id, name, description, secret, grade, points) = about;
        world.add_achievement(kinetix_game::Achievement {
            id,
            name: name.into(),
            description: description.into(),
            secret,
            grade,
            points,
        });
    })?;
    natives.change("give_title", |world, (who, number): (Who, u8)| {
        world.give_title(who.0, number)
    })?;
    natives.change("give_badge", |world, (who, number): (Who, u32)| {
        world.give_badge(who.0, number)
    })?;
    natives.ask("loyalty", |world, who: Who| {
        let player = world
            .creature(who.0)
            .and_then(kinetix_game::Creature::player);
        let standing = player.map(|player| player.standing).unwrap_or_default();
        (standing.points, standing.percent(), standing.title())
    })?;
    natives.change("show_title", |world, (who, number): (Who, u8)| {
        world.show_title(who.0, number).is_ok()
    })?;
    natives.change("titles", |world, who: Who| {
        let player = world
            .creature(who.0)
            .and_then(kinetix_game::Creature::player);
        let is_male = player.is_some_and(|player| player.is_male);
        let own = world.titles_of(who.0).into_iter();
        own.filter(|(_, owned)| *owned)
            .map(|(title, _)| {
                let texts = vec![title.name_for(is_male), title.description];
                (title.id, texts)
            })
            .collect::<std::collections::BTreeMap<_, _>>()
    })?;
    natives.ask("towns", |world, ()| {
        world
            .towns()
            .map(|(id, name, temple)| {
                (
                    id,
                    vec![
                        name.to_owned(),
                        temple.x.to_string(),
                        temple.y.to_string(),
                        temple.z.to_string(),
                    ],
                )
            })
            .collect::<std::collections::HashMap<_, _>>()
    })
}
