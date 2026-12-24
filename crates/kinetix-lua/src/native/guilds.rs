// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts know about guilds and change in them. A guild goes by its
//! number.

use kinetix_game::Channel;

use super::{Natives, all, outcome};
use crate::object::Who;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("guild_of", |world, who: Who| {
        world.guild_of(who.0).map(|guild| guild.id)
    })?;
    natives.ask("guild_seat", |world, who: Who| {
        let level = world.guild_rank(who.0).map(|rank| rank.level);
        let seat = world.guild_seat(who.0);
        (level, seat.map(|seat| seat.nick.to_string()))
    })?;
    // The name, the message of the day and the gold in the bank.
    natives.ask("guild", |world, guild: u32| {
        let guild = world.guild(guild);
        (
            guild.map(|guild| guild.name.to_string()),
            guild.map(|guild| guild.motto.to_string()),
            guild.map(|guild| guild.bank),
        )
    })?;
    natives.ask("guild_named", |world, name: String| {
        world.guild_named(&name).map(|guild| guild.id)
    })?;
    // Number, level and name of each rank, in order of level.
    natives.ask("guild_rank", |world, (guild, index): (u32, usize)| {
        let guild = world.guild(guild);
        let rank = guild.and_then(|guild| guild.ranks.get(index));
        (
            rank.map(|rank| rank.id),
            rank.map(|rank| rank.level),
            rank.map(|rank| rank.name.to_string()),
        )
    })?;
    natives.ask("guild_people", |world, guild: u32| {
        all(world.guild_members(guild))
    })?;
    natives.change("guild_motto", |world, (guild, text): (u32, String)| {
        world.set_motto(guild, &text);
    })?;
    natives.change("guild_bank", |world, (guild, gold): (u32, u64)| {
        world.set_guild_bank(guild, gold);
    })?;
    natives.change("guild_deposit", |world, (who, amount): (Who, u64)| {
        outcome(world.give_to_guild(who.0, amount))
    })?;
    natives.change("guild_withdraw", |world, (who, amount): (Who, u64)| {
        outcome(world.take_from_guild(who.0, amount))
    })?;
    natives.change(
        "guild_send",
        |world, (from, to, amount): (u32, u32, u64)| outcome(world.send_to_guild(from, to, amount)),
    )?;
    natives.change("offer_channel", |world, (who, number): (Who, u16)| {
        let channel = Channel::from_number(number);
        let channel = channel.filter(|&channel| world.may_join(who.0, channel));
        if let Some(channel) = channel {
            world.offer_channel(who.0, channel);
        }
        channel.is_some()
    })
}
