// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the world and the database tell each other about houses.

use crate::StoredItem;

/// A character a house has to do with. It is seldom in the world, and has no
/// name if it does not exist any more.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Tenant {
    pub character: u32,
    pub account: u32,
    pub name: Box<str>,
}

/// Who wants a house and for how much.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HouseOffer {
    pub by: Tenant,
    /// What it costs for now.
    pub price: u64,
    /// The most that would be paid. This much is kept apart as soon as the
    /// offer is accepted, in an auction along with the first rent.
    pub limit: u64,
    /// The guild that pays; zero when it is the character.
    pub guild: u32,
    /// Always so in an auction. In a transfer, once who gets it agrees.
    pub accepted: bool,
}

/// What may change about a house.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HouseRecord {
    pub id: u32,
    pub owner: Option<Tenant>,
    /// The guild of a guildhall, which goes to whoever leads it; zero if it
    /// is not known.
    pub guild: u32,
    /// Without an owner, the best bid; with one, who will be the next.
    pub offer: Option<HouseOffer>,
    /// Unix time when the auction ends or the owner leaves; zero for neither.
    pub due: u64,
    /// Unix time until when the rent is paid.
    pub paid_until: u64,
    /// Letters sent about a rent that was not paid.
    pub warnings: u8,
    /// Who may come in, as its owner wrote it.
    pub guests: Box<str>,
    pub subowners: Box<str>,
    /// Who may use each door.
    pub doors: Vec<(u8, Box<str>)>,
}

/// A house and everything on its floor, as it is kept.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HouseState {
    pub record: HouseRecord,
    pub items: Vec<StoredItem>,
}

/// What a character who is not in the world has to pay with.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Funds {
    pub bank: u64,
    /// Zero without a guild.
    pub guild: u32,
    /// Unix time when premium ends. Nothing if it is not known.
    pub premium_until: Option<u64>,
}
