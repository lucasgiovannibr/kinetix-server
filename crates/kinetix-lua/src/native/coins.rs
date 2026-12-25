// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Coins of the account: scripts say what is bought and give it once it is
//! paid. None of these waits; the answers come to `kinetix.hooks.store`.

use kinetix_core::{CoinTrade, Price, StoreEntry};
use kinetix_game::{Order, Reply, Wanted, level_for_experience};
use mlua::{Lua, Table};

use crate::object::Who;

use super::Natives;

/// Longest text about a purchase that is kept.
const LONGEST: usize = 250;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // Regular, transferable and reserved ones, as last heard of.
    natives.ask("coins", |world, who: Who| {
        let coins = world.coins(who.0);
        (coins.regular, coins.transferable, coins.reserved)
    })?;
    natives.change("look_at_coins", |world, who: Who| {
        world.order(who.0, Order::Look)
    })?;
    // False if the player already waits for something it is paying.
    natives.add("buy", |lua, (who, bill): (Who, Table)| {
        let order = Order::Buy {
            product: text(bill.get("product")?),
            description: text(bill.get("description")?),
            price: Price {
                coins: bill.get("coins")?,
                only_transferable: bill.get("only_transferable")?,
            },
            goods: if let Some(days) = bill.get("premium_days")? {
                Wanted::Premium { days }
            } else if let Some(name) = bill.get("name")? {
                Wanted::Name(name)
            } else if let Some(name) = bill.get("main")? {
                Wanted::Main(name)
            } else {
                Wanted::InGame
            },
        };
        let context = crate::context::Context::of(lua)?;
        let asked = context.world().order(who.0, order);
        Ok(asked)
    })?;
    natives.ask("is_paying", |world, who: Who| world.is_paying(who.0))?;
    // The player has what it paid for. Without this it is given back.
    natives.change("keep_purchase", |world, who: Who| {
        world.keep_purchase(who.0)
    })?;
    natives.change(
        "give_coins",
        |world, (who, to, coins): (Who, String, u32)| world.order(who.0, Order::Give { to, coins }),
    )?;
    natives.change(
        "read_purchases",
        |world, (who, page, lines): (Who, u32, u8)| world.order(who.0, Order::Read { page, lines }),
    )?;
    natives.change("examine_purchase", |world, (who, line): (Who, u32)| {
        world.order(who.0, Order::Examine { line })
    })?;
    natives.change("look_at_siblings", |world, who: Who| {
        world.order(who.0, Order::Siblings)
    })?;
    natives.ask("offers_coins", |world, character: u32| {
        world.offers_coins(character)
    })?;
    natives.ask("world_name", |world, (): ()| world.name.to_string())?;
    natives.change(
        "note_purchase",
        |world, (who, mode, currency, amount, description): (Who, u8, u8, i32, String)| {
            let entry = StoreEntry {
                mode,
                currency,
                amount,
                description: text(description),
                ..StoreEntry::default()
            };
            world.order(who.0, Order::Note(entry))
        },
    )?;
    natives.ask("sales", |world, product: String| world.sales(&product))?;
    natives.change("count_sale", |world, product: String| {
        world.count_sales(&product, 1);
    })?;
    natives.ask("can_redeem", |world, who: Who| world.can_redeem(who.0))?;
    natives.change("redeem_death", |world, who: Who| world.redeem_death(who.0))?;
    natives.change("set_sex", |world, (who, is_male): (Who, bool)| {
        world.set_sex(who.0, is_male);
    })
}

fn text(text: String) -> String {
    if text.chars().count() <= LONGEST {
        return text;
    }
    text.chars().take(LONGEST).collect()
}

/// What the hook is given: the kind of answer, and the lines of a page with
/// how many there are in all, or what the line of a number is about.
pub fn told(lua: &Lua, reply: &Reply) -> mlua::Result<(&'static str, Option<Vec<Table>>, u32)> {
    let kind = match reply {
        Reply::Coins => "coins",
        Reply::Paid => "paid",
        Reply::TooFew => "too_few",
        Reply::NameTaken => "name_taken",
        Reply::Failed => "failed",
        Reply::Given => "given",
        Reply::Nobody => "nobody",
        Reply::Oneself => "oneself",
        Reply::Details { line, details } => {
            let details = details.as_ref().map(|details| {
                let trades = details.trades.iter().map(|&(time, coins)| {
                    let trade = lua.create_table()?;
                    trade.set("time", time)?;
                    trade.set("coins", coins)?;
                    trade.set("words", CoinTrade::words(coins))?;
                    Ok(trade)
                });
                let told = lua.create_table()?;
                told.set("trades", trades.collect::<mlua::Result<Vec<_>>>()?)?;
                told.set("character", &*details.character)?;
                told.set("price", details.price)?;
                told.set("left", details.offer.map(|(left, _)| left))?;
                told.set("standing", details.offer.map(|(_, standing)| standing))?;
                mlua::Result::Ok(vec![told])
            });
            return Ok(("details", details.transpose()?, *line));
        }
        Reply::Siblings(siblings) => {
            let list = siblings.as_ref().map(|siblings| {
                let list = siblings.iter().map(|sibling| {
                    let told = lua.create_table()?;
                    told.set("name", &*sibling.name)?;
                    told.set("vocation", sibling.vocation)?;
                    told.set("level", level_for_experience(sibling.experience))?;
                    Ok(told)
                });
                list.collect::<mlua::Result<_>>()
            });
            return Ok(("siblings", list.transpose()?, 0));
        }
        Reply::Page { entries, total } => {
            let lines = entries.iter().map(|entry| {
                let line = lua.create_table()?;
                line.set("id", entry.id)?;
                line.set("time", entry.time)?;
                line.set("mode", entry.mode)?;
                line.set("type", entry.currency)?;
                line.set("amount", entry.amount)?;
                line.set("description", &*entry.description)?;
                Ok(line)
            });
            let lines = lines.collect::<mlua::Result<_>>()?;
            return Ok(("page", Some(lines), *total));
        }
    };
    Ok((kind, None, 0))
}
