// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use crate::{Attributes, Position};

/// Where an item someone carries is.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ItemPlace {
    /// Worn in a body slot.
    Body(u8),
    /// Inside the item with this id.
    Inside(u64),
    /// In a box of the depot, from 1 to [`BOXES`](Self::BOXES), or in the
    /// [`INBOX`](Self::INBOX), or in the chest of [`REWARDS`](Self::REWARDS).
    Kept(u8),
    /// On the floor of a house.
    Tile(Position),
}

impl ItemPlace {
    pub const BOXES: u8 = 20;
    pub const INBOX: u8 = 100;
    pub const REWARDS: u8 = 101;
}

/// An item of a character or of a house on its way to or from the database. Lists of them
/// keep the order inside each container.
#[derive(Clone, Debug, PartialEq)]
pub struct StoredItem {
    pub id: u64,
    pub place: ItemPlace,
    pub type_id: u16,
    /// Amount, fluid or charges, depending on the type.
    pub count: u16,
    pub attributes: Option<Box<Attributes>>,
}

/// A place as a player points to it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Spot {
    Tile(Position),
    /// Body slot, or zero for wherever it fits.
    Body(u8),
    /// A place in a container shown in a window.
    Window {
        window: u8,
        index: u8,
    },
    /// Among what a search in the depot found, by the order it was shown.
    Found {
        in_inbox: bool,
        index: u8,
    },
}
