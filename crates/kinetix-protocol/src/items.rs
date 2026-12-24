// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Messages about items: on tiles, on the body and in container windows.

use kinetix_core::Position;

use crate::{thing::ItemView, wire::Writer};

/// Replaces everything on a tile. `tile` writes its things and tells whether
/// the tile exists.
pub fn whole_tile(writer: &mut Writer, position: Position, tile: impl FnOnce(&mut Writer) -> bool) {
    const NOTHING_FOLLOWS: u16 = 0xFF00;
    writer.u8(0x69).position(position);
    let exists = tile(writer);
    writer.u16(NOTHING_FOLLOWS + u16::from(!exists));
}

pub fn item_added(writer: &mut Writer, position: Position, index: u8, item: ItemView) {
    writer.u8(0x6A).position(position).u8(index).item(item);
}

pub fn item_changed(writer: &mut Writer, position: Position, index: u8, item: ItemView) {
    writer.u8(0x6B).position(position).u8(index).item(item);
}

/// A container as shown in a window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ContainerView<'a> {
    pub window: u8,
    /// The container itself.
    pub item: ItemView,
    pub name: &'a str,
    pub capacity: u8,
    pub has_parent: bool,
    /// Whether the depot search can be opened from it.
    pub has_search: bool,
    /// Whether its contents can be put in order, and sent to the containers
    /// chosen for them.
    pub sortable: bool,
    pub is_own: bool,
    /// Whether there may be more than one page.
    pub has_pages: bool,
    /// How many things are inside, and the first one shown.
    pub total: usize,
    pub first: u16,
    /// Those shown, no more than the capacity.
    pub items: Vec<ItemView>,
}

pub fn container(writer: &mut Writer, view: &ContainerView<'_>) {
    writer.u8(0x6E).u8(view.window).item(view.item);
    writer.text(view.name).u8(view.capacity);
    writer.bool(view.has_parent);
    // The second one: things can be moved in and out.
    writer.bool(view.has_search).bool(true).bool(view.has_pages);
    let total = u16::try_from(view.total).unwrap_or(u16::MAX);
    writer.u16(total).u16(view.first);
    let shown = u8::try_from(view.items.len()).map_or(view.capacity, |it| it.min(view.capacity));
    writer.u8(shown);
    for item in view.items.iter().take(usize::from(shown)) {
        writer.item(*item);
    }
    // Store inbox: chosen category and the ones to choose from.
    writer.u8(0).u8(0);
    writer.bool(view.sortable).bool(view.is_own);
}

pub fn container_closed(writer: &mut Writer, window: u8) {
    writer.u8(0x6F).u8(window);
}

pub fn added_to_container(writer: &mut Writer, window: u8, index: u16, item: ItemView) {
    writer.u8(0x70).u8(window).u16(index).item(item);
}

pub fn changed_in_container(writer: &mut Writer, window: u8, index: u16, item: ItemView) {
    writer.u8(0x71).u8(window).u16(index).item(item);
}

pub fn removed_from_container(writer: &mut Writer, window: u8, index: u16) {
    // With pages, the item that comes into view; zero is none.
    writer.u8(0x72).u8(window).u16(index).u16(0);
}

/// Something to be read, and perhaps written on.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PageView<'a> {
    /// Comes back with what is written.
    pub number: u32,
    pub item: ItemView,
    pub limit: u16,
    pub text: &'a str,
    pub writer: &'a str,
    pub date: &'a str,
}

pub fn page(writer: &mut Writer, view: &PageView<'_>) {
    writer.u8(0x96).u32(view.number).item(view.item);
    writer.u16(view.limit).text(view.text).text(view.writer);
    // Whether it was traded, still to be known.
    writer.bool(false).text(view.date);
}

/// What a script wrote by itself, with its opcode.
pub fn raw(writer: &mut Writer, message: &[u8]) {
    for &byte in message {
        writer.u8(byte);
    }
}

/// Whether the supply stash and the market can be used where the player is.
pub fn places_at_hand(writer: &mut Writer, stash: bool, market: bool) {
    writer.u8(0x2A).bool(stash).bool(market);
}

/// Shows the supply stash: units of each type.
pub fn stash(writer: &mut Writer, items: impl ExactSizeIterator<Item = (u16, u32)>) {
    let count = u16::try_from(items.len()).unwrap_or(u16::MAX);
    writer.u8(0x29).u16(count);
    for (type_id, amount) in items.take(usize::from(count)) {
        writer.u16(type_id).u32(amount);
    }
}

pub fn worn_item(writer: &mut Writer, slot: u8, item: ItemView) {
    writer.u8(0x78).u8(slot).item(item);
}

pub fn empty_slot(writer: &mut Writer, slot: u8) {
    writer.u8(0x79).u8(slot);
}

/// How many of each item the player has, by type and tier, for the action bars.
pub fn belongings(writer: &mut Writer, items: impl ExactSizeIterator<Item = (u16, u8, u32)>) {
    writer.u8(0xF5);
    let count = u16::try_from(items.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for (type_id, tier, amount) in items.take(usize::from(count)) {
        writer.u16(type_id).u8(tier).amount(amount);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ItemExtra;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layout read from the 15.40 client (`CONTAINER`).
    #[test]
    fn containers_have_the_exact_bytes() {
        let coin = |count| ItemView {
            id: 0x0BD7,
            extra: ItemExtra::Count(count),
        };
        let view = ContainerView {
            window: 2,
            item: ItemView {
                id: 0x0B26,
                extra: ItemExtra::Container,
            },
            name: "bag",
            capacity: 2,
            has_parent: true,
            has_search: false,
            sortable: false,
            is_own: false,
            has_pages: false,
            total: 3,
            first: 0,
            items: vec![coin(1), coin(2), coin(3)],
        };
        #[rustfmt::skip]
        let expected = [
            0x6E, 2, 0x26, 0x0B, 0, 3, 0, b'b', b'a', b'g', 2, 1, 0, 1, 0,
            3, 0, 0, 0, 2, 0xD7, 0x0B, 1, 0xD7, 0x0B, 2, 0, 0, 0, 0,
        ];
        assert_eq!(bytes(|w| container(w, &view)), expected);
        assert_eq!(
            bytes(|w| removed_from_container(w, 2, 1)),
            [0x72, 2, 1, 0, 0, 0]
        );
    }

    #[test]
    fn amounts_take_as_many_bytes_as_they_need() {
        let items = [(1, 0, 0x3F), (2, 1, 0x3FFF), (3, 0, 0x01_0203)];
        #[rustfmt::skip]
        let expected = [
            0xF5, 3, 0, 1, 0, 0, 0x3F, 2, 0, 1, 0x7F, 0xFF, 3, 0, 0, 0x80, 1, 2, 3,
        ];
        assert_eq!(bytes(|w| belongings(w, items.into_iter())), expected);
    }

    #[test]
    fn a_tile_ends_with_a_marker() {
        let at = Position::new(1, 2, 7);
        let full = bytes(|w| {
            whole_tile(w, at, |w| {
                w.u16(100);
                true
            });
        });
        assert_eq!(full, [0x69, 1, 0, 2, 0, 7, 100, 0, 0, 0xFF]);
        assert_eq!(
            bytes(|w| whole_tile(w, at, |_| false)),
            [0x69, 1, 0, 2, 0, 7, 1, 0xFF]
        );
    }
}
