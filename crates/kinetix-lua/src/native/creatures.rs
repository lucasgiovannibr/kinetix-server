// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::Direction;
use kinetix_game::{Creature, CreatureKind, GameEvent, MessageKind, Player, World};
use mlua::{Lua, Value};

use crate::{
    context::Context,
    object::{Thing, Who},
};

use super::{At, Natives, Outcome, outcome, position, things};

/// Who says what, how, from where and for whom only.
type Speech = (Who, String, String, Option<mlua::Table>, Option<Who>);

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("player", |world, number: i64| {
        let number = u32::try_from(number).ok()?;
        // The number clients see is as good as that of the character.
        world
            .numbered(number)
            .filter(|&id| world.creature(id).is_some_and(|it| it.player().is_some()))
            .or_else(|| world.player_of(number))
            .map(Who)
    })?;
    natives.ask("player_named", |world, name: String| {
        let mut players = world.players();
        players
            .find(|(_, creature)| creature.name.eq_ignore_ascii_case(&name))
            .map(|(id, _)| Who(id))
    })?;
    natives.ask("players", |world, ()| {
        super::all(world.players().map(|(id, _)| id))
    })?;
    natives.add("creature", |lua, (who, what): (Who, String)| {
        let context = Context::of(lua)?;
        let world = context.world();
        match world.creature(who.0) {
            Some(creature) => describe(lua, &world, who, creature, &what),
            None => Ok(Value::Nil),
        }
    })?;
    natives.ask("creature_position", |world, who: Who| {
        let position = world.creature(who.0).map(Creature::position);
        position.map_or((None, None, None), |at| {
            (Some(at.x), Some(at.y), Some(at.z))
        })
    })?;
    natives.change("turn", |world, (who, way): (Who, u8)| {
        let way = match way {
            0 => Direction::North,
            1 => Direction::East,
            2 => Direction::South,
            3 => Direction::West,
            _ => return false,
        };
        world.turn(who.0, way);
        true
    })?;
    natives.change("teleport", |world, (who, x, y, z): (Who, u16, u16, u8)| {
        outcome(world.teleport(who.0, position((x, y, z))))
    })?;
    natives.change(
        "tell",
        |world, (who, kind, text): (Who, String, String)| -> Outcome {
            let Some(kind) = message_kind(&kind) else {
                return (false, Some(format!("there is no message '{kind}'")));
            };
            world.announce(GameEvent::Told {
                id: who.0,
                kind,
                text: text.into(),
            });
            (true, None)
        },
    )?;
    natives.change("say", |world, (who, text, manner, at, only): Speech| {
        let from = world.creature(who.0).map(Creature::position);
        let at = at.map(|at| Ok((at.get("x")?, at.get("y")?, at.get("z")?)));
        let at: Option<mlua::Result<At>> = at;
        let place = match at {
            Some(at) => Some(position(at?)),
            None => from,
        };
        if let Some(position) = place.filter(|_| from.is_some()) {
            let (id, text) = (who.0, text.into());
            world.announce(match manner.as_str() {
                "say" | "yell" => GameEvent::Spoke {
                    id,
                    position,
                    text,
                    yells: manner == "yell",
                },
                "drink" => GameEvent::Drank { id, position, text },
                "roar" => GameEvent::Growled {
                    id,
                    position,
                    text,
                    yells: true,
                },
                _ => GameEvent::Said {
                    id,
                    position,
                    text,
                    only: only.map(|only| only.0),
                },
            });
        }
        mlua::Result::Ok(from.is_some())
    })?;
    add_belongings(natives)
}

fn add_belongings(natives: &Natives<'_>) -> mlua::Result<()> {
    // The piles it became, or nothing and the reason.
    natives.change("give", |world, (who, list): (Who, Vec<Vec<u32>>)| {
        let mut items = Vec::with_capacity(list.len());
        for entry in list {
            let [type_id, count] = entry[..] else {
                return (None, Some("a type and an amount are expected".to_owned()));
            };
            items.push((u16::try_from(type_id).unwrap_or(0), count));
        }
        match world.give_all(who.0, &items) {
            Ok(given) => (Some(things(given)), None),
            Err(reason) => (None, Some(reason.to_string())),
        }
    })?;
    natives.change(
        "take",
        |world, (who, type_id, count, amount): (Who, u16, u32, Option<u16>)| {
            outcome(world.take_carried(who.0, type_id, count, amount))
        },
    )?;
    natives.ask(
        "carried",
        |world, (who, type_id, amount): (Who, u16, Option<u16>)| {
            world.count_carried(who.0, type_id, amount)
        },
    )?;
    natives.ask("worn", |world, (who, slot): (Who, u8)| {
        world.worn_handle(who.0, slot).map(Thing)
    })
}

fn message_kind(name: &str) -> Option<MessageKind> {
    Some(match name {
        "login" => MessageKind::Login,
        "administrator" => MessageKind::Administrator,
        "event" => MessageKind::Event,
        "highlight" => MessageKind::Highlight,
        "failure" => MessageKind::Failure,
        "look" => MessageKind::Look,
        "status" => MessageKind::Status,
        "loot" => MessageKind::Loot,
        "trade" => MessageKind::Trade,
        "guild" => MessageKind::Guild,
        "party" => MessageKind::Party,
        "party_news" => MessageKind::PartyNews,
        "report" => MessageKind::Report,
        "hotkey" => MessageKind::Hotkey,
        "attention" => MessageKind::Attention,
        "achievement" => MessageKind::Achievement,
        "news" => MessageKind::News,
        "training" => MessageKind::Training,
        _ => return None,
    })
}

fn describe(
    lua: &Lua,
    world: &World,
    who: Who,
    creature: &Creature,
    what: &str,
) -> mlua::Result<Value> {
    use mlua::IntoLua;
    match what {
        "name" => return creature.name.as_ref().into_lua(lua),
        "number" => return creature.number().into_lua(lua),
        "health" => return creature.health().into_lua(lua),
        "max_health" => return creature.max_health().into_lua(lua),
        "speed" => return creature.pace().into_lua(lua),
        "own_speed" => return creature.speed.into_lua(lua),
        "kind" => {
            return match creature.kind {
                CreatureKind::Player(_) => "player",
                CreatureKind::Monster(_) => "monster",
                CreatureKind::Npc(_) | CreatureKind::Other => "npc",
            }
            .into_lua(lua);
        }
        "in_safe_zone" => return world.is_safe_zone(creature.position()).into_lua(lua),
        "direction" => {
            return match creature.direction() {
                Direction::North => 0,
                Direction::East => 1,
                Direction::West => 3,
                _ => 2,
            }
            .into_lua(lua);
        }
        "free_capacity" => return world.free_capacity(who.0).into_lua(lua),
        "free_places" => return world.free_places(who.0).into_lua(lua),
        "is_premium" => return world.is_premium(who.0).into_lua(lua),
        "rewards" => return world.rewards(who.0).into_lua(lua),
        _ => {}
    }
    let Some(player) = creature.player() else {
        return Ok(Value::Nil);
    };
    describe_player(lua, player, what)
}

fn describe_player(lua: &Lua, player: &Player, what: &str) -> mlua::Result<Value> {
    use mlua::IntoLua;
    match what {
        "character" => player.character.into_lua(lua),
        "account" => player.account.into_lua(lua),
        "rank" => player.rank.into_lua(lua),
        "vocation" => player.vocation.into_lua(lua),
        "level" => player.level.into_lua(lua),
        "experience" => player.experience.into_lua(lua),
        "mana" => player.mana.into_lua(lua),
        "max_mana" => player.max_mana.into_lua(lua),
        "soul" => player.soul.into_lua(lua),
        "capacity" => player.capacity.into_lua(lua),
        "stamina" => player.stamina_minutes.into_lua(lua),
        "premium_until" => player.premium_until.into_lua(lua),
        "magic_level" => player.magic.level.into_lua(lua),
        "is_male" => player.is_male.into_lua(lua),
        "town" => player.town.into_lua(lua),
        "skull" => (player.skull as u8).into_lua(lua),
        "skull_until" => player.skull_until.into_lua(lua),
        "blessings" => player.blessings.into_lua(lua),
        "last_login" => player.last_login.into_lua(lua),
        "last_logout" => player.last_logout.into_lua(lua),
        "familiar" => player.closet.familiar.into_lua(lua),
        "secure" => player.tactics.secure.into_lua(lua),
        "chases" => player.tactics.chases.into_lua(lua),
        _ => Err(mlua::Error::runtime(format!(
            "nothing is known as '{what}' about a player"
        ))),
    }
}
