// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a client is shown about NPCs, shops and money.

use kinetix_data::items::Extra;
use kinetix_game::{CreatureId, Job, Profession, World};
use kinetix_protocol::{self as protocol, Button, Offer, Resource};

use super::{session::Session, view};

const GOLD: u16 = 3031;

pub fn write_conversation(session: &mut Session, world: &World, id: CreatureId) {
    let player = world.creature(id).and_then(kinetix_game::Creature::player);
    let talks = player.map_or(&[][..], |player| player.talks());
    let npcs: Vec<_> = talks
        .iter()
        .filter_map(|&npc| Some(world.creature(npc)?.number()))
        .collect();
    // The buttons are those of the latest one.
    let latest = talks.last().and_then(|&npc| world.creature(npc)?.npc());
    let mut buttons = Vec::new();
    if let Some(npc) = latest {
        buttons.extend([Button::Yes, Button::No, Button::Bye]);
        if !npc.kind.goods.is_empty() {
            buttons.push(Button::Trade);
        }
        match npc.kind.profession {
            Profession::Sailor => buttons.push(Button::Sail),
            Profession::Banker => {
                buttons.extend([Button::DepositAll, Button::Withdraw, Button::Balance]);
            }
            Profession::Hireling => {
                let hireling = talks.last().and_then(|&npc| world.hireling(npc));
                let knows = |job| hireling.as_ref().is_some_and(|it| it.knows(job));
                if knows(Job::Banker) {
                    buttons.extend([Button::DepositAll, Button::Withdraw, Button::Balance]);
                }
                if knows(Job::Trader) {
                    buttons.extend([Button::Potions, Button::Equipment]);
                }
            }
            _ => {}
        }
    }
    session.write(|writer| protocol::conversation(writer, &npcs, &buttons));
}

pub fn write_shop(session: &mut Session, world: &World, id: CreatureId) {
    let Some(shop) = world.shop_of(id) else {
        return;
    };
    let Some(npc) = world.creature(shop.npc) else {
        return;
    };
    let types = world.item_types();
    let offers: Vec<_> = shop
        .goods
        .iter()
        .filter(|good| world.may_trade(id, good))
        .filter_map(|good| {
            let kind = types.get(good.type_id)?;
            let told = matches!(kind.extra, Extra::Fluid);
            Some(Offer {
                type_id: good.type_id,
                amount: if told {
                    u8::try_from(good.amount).unwrap_or(0)
                } else {
                    0
                },
                name: if good.name.is_empty() {
                    types.name(good.type_id)
                } else {
                    &good.name
                },
                weight: kind.weight,
                price: good.price,
                pays: good.offer,
            })
        })
        .collect();
    let currency = npc.npc().map_or(GOLD, |npc| npc.kind.currency);
    let currency_name = if currency == GOLD {
        ""
    } else {
        types.name(currency)
    };
    session.write(|writer| {
        protocol::shop(
            writer,
            &npc.name,
            (currency, currency_name),
            offers.into_iter(),
        );
    });
    write_money(session, world, id);
    write_sellable(session, world, id);
}

/// What `of` offers, for itself or for the one it trades with.
pub fn write_barter(session: &mut Session, world: &World, to: CreatureId, of: CreatureId) {
    let name = world.creature(of).map(|it| it.name.to_string());
    let items = world.bartered(of);
    let items: Vec<_> = items
        .iter()
        .map(|item| view::own_item(world, item))
        .collect();
    let name = name.unwrap_or_default();
    session.write(|writer| protocol::trade_offer(writer, to == of, &name, &items));
}

pub fn write_money(session: &mut Session, world: &World, id: CreatureId) {
    let (bank, purse) = (world.bank(id), world.purse(id));
    session.write(|writer| {
        protocol::resource(writer, Resource::Bank, bank);
        protocol::resource(writer, Resource::Purse, purse);
        if let Some(guild) = world.guild_of(id) {
            protocol::resource(writer, Resource::GuildBank, guild.bank);
        }
    });
}

/// Only while a shop is open.
pub fn write_sellable(session: &mut Session, world: &World, id: CreatureId) {
    if world.shop_of(id).is_some() {
        let goods = world.sellable_goods(id);
        session.write(|writer| protocol::sellable(writer, &goods));
    }
}
