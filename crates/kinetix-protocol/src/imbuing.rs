// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The window of imbuements and the list of those a player wears.

use kinetix_core::Spot;

use crate::{
    ItemView,
    client::spot,
    wire::{Reader, WireError, Writer},
};

/// What a player asks about imbuements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ImbuingRequest {
    /// Follows, or no longer, what it wears.
    Track(bool),
    Start,
    Choose {
        spot: Spot,
        type_id: u16,
        stack: u8,
    },
    Scrolls,
    Apply {
        place: u8,
        number: u32,
    },
    Remove(u8),
    Close,
}

impl ImbuingRequest {
    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match opcode {
            0x60 => Self::Track(reader.u8()? != 0),
            0xB2 => match reader.u8()? {
                0 => Self::Start,
                1 => Self::Choose {
                    spot: spot(reader)?,
                    type_id: reader.u16()?,
                    stack: reader.u8()?,
                },
                2 => Self::Scrolls,
                _ => return Err(WireError::InvalidValue),
            },
            0xD5 => Self::Apply {
                place: reader.u8()?,
                number: reader.u32()?,
            },
            0xD6 => Self::Remove(reader.u8()?),
            _ => Self::Close,
        })
    }
}

/// An imbuement, as the window tells about it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImbuementView {
    pub number: u16,
    pub name: String,
    pub description: String,
    /// From 0.
    pub strength: u8,
    pub icon: u16,
    pub seconds: u32,
    /// Type, name and how many.
    pub parts: Vec<(u16, String, u16)>,
    pub price: u32,
}

/// What the window has in it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ImbuingView {
    Choosing,
    Item {
        type_id: u16,
        /// Only for types that have tiers.
        tier: Option<u8>,
        /// Each place, with the seconds left and the price to take it off.
        places: Vec<Option<(ImbuementView, u32, u32)>>,
    },
    Scrolls {
        has_room: bool,
    },
}

fn count(writer: &mut Writer, length: usize) -> usize {
    let length = u8::try_from(length).unwrap_or(u8::MAX);
    writer.u8(length);
    length.into()
}

fn imbuement(writer: &mut Writer, view: &ImbuementView) {
    writer.u32(view.number.into());
    writer.text(&view.name).text(&view.description);
    writer.u8(view.strength).u16(view.icon).u32(view.seconds);
    let parts = count(writer, view.parts.len());
    for (type_id, name, count) in view.parts.iter().take(parts) {
        writer.u16(*type_id).text(name).u16(*count);
    }
    writer.u32(view.price);
}

/// `offers` are what can be chosen, and `at_hand` how much the player has of
/// each part.
pub fn imbuing(
    writer: &mut Writer,
    view: &ImbuingView,
    has_blank_scroll: bool,
    offers: &[ImbuementView],
    at_hand: &[(u16, u16)],
) {
    let kind = match view {
        ImbuingView::Choosing => 0,
        ImbuingView::Item { .. } => 1,
        ImbuingView::Scrolls { .. } => 2,
    };
    writer.u8(0xEB).u8(kind).bool(has_blank_scroll);
    match view {
        ImbuingView::Choosing => {}
        ImbuingView::Item {
            type_id,
            tier,
            places,
        } => {
            writer.u16(*type_id);
            if let Some(tier) = tier {
                writer.u8(*tier);
            }
            let there = count(writer, places.len());
            for place in places.iter().take(there) {
                writer.bool(place.is_some());
                if let Some((view, left, price)) = place {
                    imbuement(writer, view);
                    writer.u32(*left).u32(*price);
                }
            }
        }
        // ASSUMED(15.40): the client reads another flag, which Canary leaves
        // off.
        ImbuingView::Scrolls { has_room } => {
            writer.bool(*has_room).bool(false);
        }
    }
    let length = u16::try_from(offers.len()).unwrap_or(u16::MAX);
    writer.u16(length);
    for offer in offers.iter().take(length.into()) {
        imbuement(writer, offer);
    }
    let length = u32::try_from(at_hand.len()).unwrap_or(0);
    writer.u32(length);
    for &(type_id, amount) in at_hand.iter().take(length as usize) {
        writer.u16(type_id).u16(amount);
    }
}

pub fn imbuing_closed(writer: &mut Writer) {
    writer.u8(0xEC);
}

/// What came of something the player asked in a window, shown over it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Outcome {
    Imbued = 0,
    NotImbued = 1,
}

pub fn outcome(writer: &mut Writer, outcome: Outcome, text: &str) {
    writer.u8(0xED).u8(outcome as u8).text(text);
}

/// An imbuement on something worn.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WornImbuement {
    pub name: String,
    pub icon: u16,
    pub seconds: u32,
    /// Whether its time runs now.
    pub runs: bool,
}

/// Everything worn, by slot, with each place for an imbuement.
pub fn worn_imbuements(writer: &mut Writer, worn: &[(u8, ItemView, Vec<Option<WornImbuement>>)]) {
    writer.u8(0x5D);
    let pieces = count(writer, worn.len());
    for (slot, item, places) in worn.iter().take(pieces) {
        writer.u8(*slot).item(*item);
        let there = count(writer, places.len());
        for place in places.iter().take(there) {
            writer.bool(place.is_some());
            if let Some(view) = place {
                writer.text(&view.name).u16(view.icon);
                writer.u32(view.seconds).bool(view.runs);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layout read from the 15.40 client (`IMBUINGDIALOGREFRESH`).
    #[test]
    fn the_window_has_the_exact_bytes() {
        let strike = ImbuementView {
            number: 5,
            name: "S".into(),
            description: "D".into(),
            strength: 2,
            icon: 9,
            seconds: 7,
            parts: vec![(300, "p".into(), 4)],
            price: 1,
        };
        #[rustfmt::skip]
        let known = [
            5, 0, 0, 0, 1, 0, b'S', 1, 0, b'D', 2, 9, 0, 7, 0, 0, 0,
            1, 44, 1, 1, 0, b'p', 4, 0, 1, 0, 0, 0,
        ];
        let view = ImbuingView::Item {
            type_id: 258,
            tier: Some(3),
            places: vec![None, Some((strike.clone(), 6, 8))],
        };
        let mut writer = Writer::default();
        imbuing(&mut writer, &view, true, &[strike], &[(300, 2)]);
        let start = [0xEB, 1, 1, 2, 1, 3, 2, 0, 1];
        let expected = [
            &start[..],
            &known,
            &[6, 0, 0, 0, 8, 0, 0, 0, 1, 0],
            &known,
            &[1, 0, 0, 0, 44, 1, 2, 0],
        ];
        assert_eq!(writer.into_bytes(), expected.concat());
    }
}
