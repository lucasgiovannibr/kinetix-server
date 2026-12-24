// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Conversations with NPCs and their shops.

use kinetix_core::Position;

use crate::{ItemView, wire::Writer};

/// A button of the conversation window, with what it says to the NPC.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Button {
    Trade = 0,
    Potions = 1,
    Equipment = 2,
    Sail = 3,
    DepositAll = 4,
    Withdraw = 5,
    Balance = 6,
    Yes = 7,
    No = 8,
    Bye = 9,
}

impl Button {
    fn keyword(self) -> &'static str {
        match self {
            Self::Trade => "trade",
            Self::Potions => "potions",
            Self::Equipment => "equipment",
            Self::Sail => "sail",
            Self::DepositAll => "deposit all",
            Self::Withdraw => "withdraw",
            Self::Balance => "balance",
            Self::Yes => "yes",
            Self::No => "no",
            Self::Bye => "bye",
        }
    }
}

/// Who the player talks to. Without anyone the window closes.
pub fn conversation(writer: &mut Writer, npcs: &[u32], buttons: &[Button]) {
    writer.u8(0x1C).bool(npcs.is_empty());
    if npcs.is_empty() {
        return;
    }
    let count = u8::try_from(npcs.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for &npc in npcs.iter().take(usize::from(count)) {
        writer.u32(npc);
    }
    let count = u8::try_from(buttons.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for &button in buttons.iter().take(usize::from(count)) {
        writer.u8(button as u8).text(button.keyword());
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Offer<'a> {
    pub type_id: u16,
    /// Fluid or charges, for the types that have them.
    pub amount: u8,
    pub name: &'a str,
    pub weight: u32,
    /// What the player pays and what it gets; zero for no such offer.
    pub price: u32,
    pub pays: u32,
}

pub fn shop<'a>(
    writer: &mut Writer,
    npc: &str,
    (currency, currency_name): (u16, &str),
    offers: impl ExactSizeIterator<Item = Offer<'a>>,
) {
    let count = u16::try_from(offers.len()).unwrap_or(u16::MAX);
    writer.u8(0x7A).text(npc).u16(currency).text(currency_name);
    writer.u16(count);
    for offer in offers.take(usize::from(count)) {
        writer.u16(offer.type_id).u8(offer.amount).text(offer.name);
        writer.u32(offer.weight).u32(offer.price).u32(offer.pays);
    }
}

/// How many of each thing the player could sell.
pub fn sellable(writer: &mut Writer, goods: &[(u16, u32)]) {
    let count = u16::try_from(goods.len()).unwrap_or(u16::MAX);
    writer.u8(0x7B).u16(count);
    for &(type_id, amount) in goods.iter().take(usize::from(count)) {
        writer
            .u16(type_id)
            .u16(u16::try_from(amount).unwrap_or(u16::MAX));
    }
}

/// What someone offers in a trade: an item and everything in it.
pub fn trade_offer(writer: &mut Writer, own: bool, name: &str, items: &[ItemView]) {
    writer.u8(if own { 0x7D } else { 0x7E }).text(name);
    let count = u8::try_from(items.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for item in items.iter().take(count.into()) {
        writer.item(*item);
    }
}

pub fn trade_closed(writer: &mut Writer) {
    writer.u8(0x7F);
}

pub fn shop_closed(writer: &mut Writer) {
    writer.u8(0x7C);
}

/// Something a player has an amount of.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Resource {
    Bank = 0x00,
    Purse = 0x01,
    GuildBank = 0x02,
    Dust = 0x46,
    Slivers = 0x47,
    Cores = 0x48,
    LesserGems = 0x51,
    RegularGems = 0x52,
    GreaterGems = 0x53,
    LesserFragments = 0x54,
    GreaterFragments = 0x55,
}

pub fn resource(writer: &mut Writer, resource: Resource, amount: u64) {
    writer.u8(0xEE).u8(resource as u8).u64(amount);
}

/// Writes a place on the map of the client.
pub fn map_mark(writer: &mut Writer, place: Position, icon: u8, text: &str) {
    writer.u8(0xDD).u8(0).position(place).u8(icon).text(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layouts read from the 15.40 client (`NPCTALKPARTERS`, `NPCOFFER`,
    /// `PLAYERGOODS` and `RESOURCEBALANCE`).
    #[test]
    fn trading_has_the_exact_bytes() {
        assert_eq!(bytes(|w| conversation(w, &[], &[Button::Yes])), [0x1C, 1]);
        assert_eq!(
            bytes(|w| conversation(w, &[7], &[Button::No])),
            [0x1C, 0, 1, 7, 0, 0, 0, 1, 8, 2, 0, b'n', b'o']
        );
        let offer = Offer {
            type_id: 0x0102,
            amount: 0,
            name: "a",
            weight: 5,
            price: 6,
            pays: 7,
        };
        let shown = bytes(|w| shop(w, "N", (3031, ""), [offer].into_iter()));
        let start = [0x7A, 1, 0, b'N', 0xD7, 0x0B, 0, 0, 1, 0];
        let row = [2, 1, 0, 1, 0, b'a', 5, 0, 0, 0, 6, 0, 0, 0, 7, 0, 0, 0];
        assert_eq!(shown, [&start[..], &row].concat());
        assert_eq!(
            bytes(|w| sellable(w, &[(258, 70_000)])),
            [0x7B, 1, 0, 2, 1, 255, 255]
        );
        assert_eq!(
            bytes(|w| resource(w, Resource::Purse, 9)),
            [0xEE, 1, 9, 0, 0, 0, 0, 0, 0, 0]
        );
    }
}
