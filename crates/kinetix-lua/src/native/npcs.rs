// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! NPCs, their shops and money.

use kinetix_core::Direction;
use kinetix_data::items::ItemTypes;
use kinetix_game::{Deal, GameEvent, Good, Heeds, NpcKind, Profession, World};
use mlua::{Table, Value};

use crate::{context::Context, object::Who};

use super::{
    Natives, all,
    combat::outfit,
    monsters::{Fields, voices},
    outcome, position,
};

/// As scripts number them.
const DIRECTIONS: [Direction; 8] = [
    Direction::North,
    Direction::East,
    Direction::South,
    Direction::West,
    Direction::SouthWest,
    Direction::SouthEast,
    Direction::NorthWest,
    Direction::NorthEast,
];

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // What is wrong with it is returned, one line each; it is kept anyway.
    natives.add("define_npc", |lua, (key, mask): (String, Table)| {
        let context = Context::of(lua)?;
        let mut world = context.world();
        let mut notes = Vec::new();
        let kind = read(&key, &mask, world.item_types(), &mut notes)?;
        world.define_npc(kind);
        Ok(notes)
    })?;
    natives.change(
        "create_npc",
        |world, (name, x, y, z): (String, u16, u16, u8)| {
            world.create_npc(&name, position((x, y, z))).map(Who)
        },
    )?;
    natives.ask("npcs", |world, ()| all(world.npcs().map(|(id, _)| id)))?;
    natives.ask("npc_key", |world, who: Who| {
        Some(world.creature(who.0)?.npc()?.kind.key.to_string())
    })?;
    natives.ask("npc_kind", |world, (key, what): (String, String)| {
        let kind = world.npc_kind(&key)?;
        Some(match what.as_str() {
            "currency" => u32::from(kind.currency),
            "bubble" => kind.bubble.into(),
            "goods" => u32::try_from(kind.goods.len()).unwrap_or(u32::MAX),
            _ => return None,
        })
    })?;
    natives.change("set_home", |world, (who, x, y, z): (Who, u16, u16, u8)| {
        world.set_home(who.0, position((x, y, z)))
    })?;
    natives.change("begin_talk", |world, (npc, who, topic): (Who, Who, u16)| {
        world.begin_talk(npc.0, who.0, topic)
    })?;
    natives.change("end_talk", |world, (npc, who): (Who, Who)| {
        world.end_talk(npc.0, who.0);
    })?;
    natives.ask("topic", |world, (npc, who): (Who, Who)| {
        world.topic(npc.0, who.0)
    })?;
    natives.change("face", |world, (who, other): (Who, Who)| {
        world.face(who.0, other.0);
    })?;
    natives.change("step", |world, (who, direction): (Who, u8)| {
        let to = *DIRECTIONS.get(usize::from(direction))?;
        let now = world.now();
        world.follow_path(who.0, [to], now);
        Some(true)
    })?;
    natives.change(
        "npc_say",
        |world, (who, text, yells): (Who, String, bool)| {
            if let Some(position) = world.creature(who.0).map(kinetix_game::Creature::position) {
                world.announce(GameEvent::Spoke {
                    id: who.0,
                    position,
                    text: text.into(),
                    yells,
                });
            }
        },
    )?;
    natives.change(
        "npc_answer",
        |world, (who, to, text): (Who, Who, String)| {
            world.announce(GameEvent::Answered {
                id: who.0,
                to: to.0,
                text: text.into(),
            });
        },
    )?;
    natives.change(
        "mark_map",
        |world, (who, x, y, z, icon, text): (Who, u16, u16, u8, u8, String)| {
            world.announce(GameEvent::Marked {
                id: who.0,
                place: position((x, y, z)),
                icon,
                text: text.into(),
            });
        },
    )?;
    add_shops(natives)?;
    add_money(natives)
}

fn add_shops(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.add(
        "open_shop",
        |lua, (npc, who, goods): (Who, Who, Option<Table>)| {
            let context = Context::of(lua)?;
            let mut notes = Vec::new();
            let opened = {
                let mut world = context.world();
                let goods = goods
                    .map(|goods| read_goods(&goods, world.item_types(), &mut notes))
                    .transpose()?;
                world.open_shop(npc.0, who.0, goods)
            };
            context.settle(lua);
            Ok((opened, notes))
        },
    )?;
    natives.change("close_shop", |world, who: Who| world.close_shop(who.0))?;
    // How many it got, how many bags, and the price of each part; or nothing
    // and the reason.
    natives.change(
        "deliver",
        |world,
         (who, type_id, amount, count, option, in_bags): (Who, u16, u16, u16, bool, bool)| {
            let deal = Deal {
                type_id,
                amount,
                count,
                option,
                in_bags,
            };
            match world.deliver(who.0, deal) {
                Ok(it) => (Some(it.count), Some(it.bags), it.price, it.bags_price, None),
                Err(reason) => (None, None, 0, 0, Some(reason.to_string())),
            }
        },
    )
}

fn add_money(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("purse", |world, who: Who| world.purse(who.0))?;
    natives.ask("bank", |world, who: Who| world.bank(who.0))?;
    natives.change("set_bank", |world, (who, balance): (Who, u64)| {
        world.set_bank(who.0, balance);
    })?;
    natives.change(
        "pay",
        |world, (who, amount, with_bank): (Who, u64, bool)| {
            outcome(world.pay(who.0, amount, with_bank))
        },
    )?;
    natives.change("earn", |world, (who, amount): (Who, u64)| {
        world.earn(who.0, amount)
    })?;
    natives.change("deposit", |world, (who, amount): (Who, u64)| {
        outcome(world.deposit(who.0, amount))
    })?;
    natives.change("withdraw", |world, (who, amount): (Who, u64)| {
        outcome(world.withdraw(who.0, amount))
    })?;
    natives.change("debit", |world, (who, amount): (Who, u64)| {
        outcome(world.withdraw_from_bank(who.0, amount))
    })?;
    natives.change(
        "transfer",
        |world: &mut World, (from, to, amount): (Who, Who, u64)| {
            outcome(world.transfer_money(from.0, to.0, amount))
        },
    )?;
    natives.change(
        "send_money",
        |world: &mut World, (from, to, vocation, amount): (Who, u32, u8, u64)| {
            outcome(world.send_money(from.0, to, vocation, amount))
        },
    )?;
    natives.change("pay_character", |world, (to, amount): (u32, u32)| {
        world.pay_character(to, amount.into());
    })?;
    // The answer comes to `kinetix.hooks.named`.
    natives.change("seek_name", |world, (who, name): (Who, String)| {
        world.seek_name(who.0, &name)
    })
}

fn read(
    key: &str,
    mask: &Table,
    types: &ItemTypes,
    notes: &mut Vec<String>,
) -> mlua::Result<NpcKind> {
    let usual = NpcKind::default();
    let part = |name: &str| mask.get::<Option<Table>>(name);
    let text = |name: &str| mask.get::<Option<String>>(name);
    let mut kind = NpcKind {
        key: key.into(),
        name: text("name")?.map_or_else(|| key.into(), Into::into),
        description: text("description")?.unwrap_or_default().into(),
        max_health: mask.whole("maxHealth", mask.whole("health", 100)?)?.max(1),
        speed: mask.small("speed", usual.speed.into())?,
        walks_every: mask.whole("walkInterval", usual.walks_every)?,
        walks_within: mask.small("walkRadius", usual.walks_within.into())?,
        bubble: mask.small("speechBubble", usual.bubble.into())?,
        currency: mask.small("currency", usual.currency.into())?,
        ..usual
    };
    if let Some(look) = part("outfit")? {
        match outfit(&look) {
            Ok(outfit) => kind.outfit = outfit,
            Err(problem) => notes.push(format!("its outfit is wrong: {problem}")),
        }
    }
    if let Some(light) = part("light")? {
        kind.light = (light.small("level", 0)?, light.small("color", 0)?);
    }
    if let Some(flags) = part("flags")? {
        kind.changes_floor = flags.flag("floorchange")?.unwrap_or(false);
        kind.pushable = flags.flag("pushable")?.unwrap_or(false);
        let named = flags.get::<Option<String>>("profession")?;
        kind.profession = match named.unwrap_or_default().to_ascii_lowercase().as_str() {
            "" | "normal" => Profession::None,
            "sailor" => Profession::Sailor,
            "banker" => Profession::Banker,
            "king" => Profession::King,
            "queen" => Profession::Queen,
            "trader" => Profession::Trader,
            "hireling" => Profession::Hireling,
            other => {
                notes.push(format!("there is no profession '{other}'"));
                Profession::None
            }
        };
    }
    if let Some(lines) = part("voices")? {
        kind.voices = voices(&lines)?;
    }
    if let Some(shop) = part("shop")? {
        kind.goods = read_goods(&shop, types, notes)?.into();
    }
    if types.get(kind.currency).is_none() {
        notes.push("its currency does not exist".to_owned());
        kind.currency = NpcKind::default().currency;
    }
    if mask.flag("thinks")?.unwrap_or(false) {
        kind.heeds = kind.heeds.with(Heeds::THINKS);
    }
    Ok(kind)
}

/// A value under any of the names scripts give it.
fn named(row: &Table, names: &[&str]) -> mlua::Result<Value> {
    for &name in names {
        let value: Value = row.get(name)?;
        if !value.is_nil() {
            return Ok(value);
        }
    }
    Ok(Value::Nil)
}

fn read_goods(shop: &Table, types: &ItemTypes, notes: &mut Vec<String>) -> mlua::Result<Vec<Good>> {
    let mut goods = Vec::new();
    // Some lists have holes, or names in the place of numbers.
    for row in shop.pairs::<Value, Table>() {
        let (_, row) = row?;
        let name = named(&row, &["itemName", "itemname"])?;
        let name = name.as_string().map(|name| name.to_string_lossy());
        let type_id = match named(&row, &["clientId", "clientid"])? {
            Value::Nil => name.as_deref().and_then(|name| types.find_by_name(name)),
            Value::Integer(id) => u16::try_from(id).ok(),
            #[expect(
                clippy::cast_possible_truncation,
                clippy::cast_sign_loss,
                reason = "what is out of range becomes a type that does not exist"
            )]
            Value::Number(id) => Some(id as u16),
            _ => None,
        };
        let Some(type_id) = type_id.filter(|&id| types.get(id).is_some()) else {
            let name = name.unwrap_or_else(|| "an unknown number".to_owned());
            notes.push(format!("it trades what does not exist: {name}"));
            continue;
        };
        let amount = named(&row, &["subType", "subtype", "count"])?;
        let key = named(&row, &["storageKey", "storagekey"])?;
        let least = named(&row, &["storageValue", "storagevalue"])?;
        let needs = key.as_i64().filter(|&key| key != 0).map(|key| {
            let name = format!("storage.{key}").into_boxed_str();
            (name, least.as_i64().unwrap_or(0))
        });
        // The usual name is already with the type.
        let name = name.filter(|name| name != types.name(type_id));
        let (price, offer): (u32, u32) = (row.whole("buy", 0)?, row.whole("sell", 0)?);
        if price > 0 && offer > price {
            let name = types.name(type_id);
            notes.push(format!("it pays {offer} for {name} and asks only {price}"));
        }
        goods.push(Good {
            type_id,
            amount: amount
                .as_i64()
                .and_then(|amount| u16::try_from(amount).ok())
                .unwrap_or(0),
            name: name.unwrap_or_default().into(),
            price,
            offer,
            needs,
        });
    }
    // `pairs` promises no order.
    if shop.raw_len() == goods.len() {
        return Ok(goods);
    }
    goods.sort_by(|one, other| one.name.cmp(&other.name));
    Ok(goods)
}
