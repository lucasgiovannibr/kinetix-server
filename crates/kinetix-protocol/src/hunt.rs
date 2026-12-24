// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The analysers: what a hunt gives, costs and hits, alone or in a party.

use kinetix_core::Outfit;

use crate::{
    ItemView,
    wire::{Reader, WireError, Writer},
};

/// What the leader of a party asks for in its analyser.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HuntRequest {
    Reset,
    /// Whether the prices of the leader count instead of the market.
    PriceByLeader(bool),
    /// Types and what each is worth to the leader.
    Prices(Vec<(u16, u64)>),
}

impl HuntRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => Self::Reset,
            1 => match reader.u8()? {
                0 => Self::PriceByLeader(false),
                1 => Self::PriceByLeader(true),
                _ => return Err(WireError::InvalidValue),
            },
            2 => {
                let count = reader.u16()?;
                let prices = (0..count).map(|_| Ok((reader.u16()?, reader.u64()?)));
                Self::Prices(prices.collect::<Result<_, WireError>>()?)
            }
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// One line of the analyser of a party. Number zero stands for everyone who
/// is not told alone.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct HunterLine<'a> {
    pub number: u32,
    pub name: &'a str,
    pub in_party: bool,
    pub loot: u64,
    pub supplies: u64,
    pub damage: u64,
    pub healing: u64,
}

/// ASSUMED(15.40): the time is in seconds. The client can do without the
/// names; they always come, as they are few and it never misses one.
pub fn party_hunt(
    writer: &mut Writer,
    seconds: u32,
    leader: u32,
    by_leader: bool,
    hunters: &[HunterLine<'_>],
) {
    let count = u8::try_from(hunters.len()).unwrap_or(u8::MAX);
    let hunters = || hunters.iter().take(count.into());
    writer.u8(0x2B).u32(seconds).u32(leader).bool(by_leader);
    writer.u8(count);
    for hunter in hunters() {
        writer.u32(hunter.number).bool(hunter.in_party);
        writer.u64(hunter.loot).u64(hunter.supplies);
        writer.u64(hunter.damage).u64(hunter.healing);
    }
    writer.bool(true).u8(count);
    for hunter in hunters() {
        writer.u32(hunter.number).text(hunter.name);
    }
}

/// A unit of something the player used up.
pub fn supply_used(writer: &mut Writer, type_id: u16) {
    writer.u8(0xCE).u16(type_id);
}

pub fn healing_done(writer: &mut Writer, amount: u32) {
    writer.u8(0xCC).u8(0).u32(amount);
}

/// The physical part of a hit and the rest, with the element of the rest.
pub fn damage_done(writer: &mut Writer, physical: u32, other: u32, element: u8) {
    writer.u8(0xCC).u8(1).u32(physical).u32(other).u8(element);
}

pub fn damage_taken(writer: &mut Writer, amount: u32, element: u8, by: &str) {
    writer.u8(0xCC).u8(2).u32(amount).u8(element).text(by);
}

/// A monster died: how it looked and what it left.
pub fn monster_slain(writer: &mut Writer, name: &str, outfit: Outfit, loot: &[ItemView]) {
    writer.u8(0xD1).text(name).u16(outfit.look);
    if outfit.look == 0 {
        writer.u16(outfit.item);
    } else {
        writer.colors(outfit.colors).u8(outfit.addons);
    }
    let count = u8::try_from(loot.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for &item in loot.iter().take(count.into()) {
        writer.item(item);
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;
    use crate::ItemExtra;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    fn read(bytes: &[u8]) -> Result<HuntRequest, WireError> {
        HuntRequest::read(&mut Reader::new(bytes))
    }

    /// Layouts read from the 15.40 client.
    #[test]
    fn the_party_analyser_has_the_exact_bytes() {
        let ana = HunterLine {
            number: 7,
            name: "Al",
            in_party: true,
            loot: 1,
            supplies: 2,
            damage: 3,
            healing: 4,
        };
        let long = |n: u8| [n, 0, 0, 0, 0, 0, 0, 0];
        let expected = [
            &[0x2B, 60, 0, 0, 0, 7, 0, 0, 0, 1, 1, 7, 0, 0, 0, 1][..],
            &long(1),
            &long(2),
            &long(3),
            &long(4),
            &[1, 1, 7, 0, 0, 0, 2, 0, b'A', b'l'],
        ];
        assert_eq!(
            bytes(|w| party_hunt(w, 60, 7, true, &[ana])),
            expected.concat()
        );
        assert_eq!(read(&[0]), Ok(HuntRequest::Reset));
        assert_eq!(read(&[1, 1]), Ok(HuntRequest::PriceByLeader(true)));
        let prices = HuntRequest::Prices(vec![(258, 9)]);
        assert_eq!(read(&[2, 1, 0, 2, 1, 9, 0, 0, 0, 0, 0, 0, 0]), Ok(prices));
        for wrong in [&[1, 2][..], &[3], &[2, 255, 255, 1], &[]] {
            assert!(read(wrong).is_err());
        }
    }

    #[test]
    fn the_personal_analysers_have_the_exact_bytes() {
        assert_eq!(bytes(|w| supply_used(w, 258)), [0xCE, 2, 1]);
        assert_eq!(bytes(|w| healing_done(w, 5)), [0xCC, 0, 5, 0, 0, 0]);
        assert_eq!(
            bytes(|w| damage_done(w, 5, 6, 3)),
            [0xCC, 1, 5, 0, 0, 0, 6, 0, 0, 0, 3]
        );
        assert_eq!(
            bytes(|w| damage_taken(w, 5, 3, "a")),
            [0xCC, 2, 5, 0, 0, 0, 3, 1, 0, b'a']
        );
        let outfit = Outfit {
            look: 21,
            colors: [1, 2, 3, 4],
            ..Outfit::default()
        };
        let gold = ItemView {
            id: 3031,
            extra: ItemExtra::Count(9),
        };
        assert_eq!(
            bytes(|w| monster_slain(w, "a", outfit, &[gold])),
            [0xD1, 1, 0, b'a', 21, 0, 1, 2, 3, 4, 0, 1, 0xD7, 0x0B, 9]
        );
        let shown = Outfit {
            look: 0,
            item: 9,
            ..Outfit::default()
        };
        assert_eq!(
            bytes(|w| monster_slain(w, "", shown, &[])),
            [0xD1, 0, 0, 0, 0, 9, 0, 0]
        );
    }
}
