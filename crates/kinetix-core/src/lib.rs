// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Basic types shared by every Kinetix crate.

mod attributes;
mod calendar;
mod coins;
mod data;
mod direction;
mod element;
mod guild;
mod house;
mod item;
mod market;
mod outfit;
mod position;
mod stand;

pub use attributes::{Attribute, Attributes};
pub use calendar::date_of;
pub use coins::{
    COIN_PACK, CoinDetails, CoinPayment, CoinTrade, Coins, Price, Sibling, StoreEntry,
};
pub use data::Data;
pub use direction::Direction;
pub use element::{Element, Resistances};
pub use guild::{GuildChange, GuildRank, GuildRecord, GuildSeat, GuildWar};
pub use house::{Funds, HouseOffer, HouseRecord, HouseState, Tenant};
pub use item::{ItemPlace, Spot, StoredItem};
pub use market::{DealEnd, MarketChanges, MarketDeal, MarketOffer, OfferKey};
pub use outfit::Outfit;
pub use position::{GROUND_FLOOR, MAX_FLOOR, Position};
pub use stand::Stand;
