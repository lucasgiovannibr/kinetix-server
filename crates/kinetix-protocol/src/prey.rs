// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The window of preys.

use kinetix_core::Outfit;

use crate::wire::{Reader, WireError, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PreyAction {
    pub slot: u8,
    pub what: PreyRequest,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreyRequest {
    NewList,
    NewBonus,
    Choose(u8),
    PayForAny,
    ChooseAny(u16),
    /// What happens when the time is over.
    Renew(u8),
}

impl PreyAction {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        let slot = reader.u8()?;
        let what = match reader.u8()? {
            0 => PreyRequest::NewList,
            1 => PreyRequest::NewBonus,
            2 => PreyRequest::Choose(reader.u8()?),
            3 => PreyRequest::PayForAny,
            4 => PreyRequest::ChooseAny(reader.u16()?),
            5 => PreyRequest::Renew(reader.u8()?),
            _ => return Err(WireError::InvalidValue),
        };
        Ok(Self { slot, what })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Quarry {
    pub name: String,
    pub outfit: Outfit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BonusView {
    pub kind: u8,
    /// In a hundred.
    pub percent: u16,
    pub stars: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PreyState {
    /// Whether it is opened in the store, and not with premium time.
    Locked {
        by_store: bool,
    },
    Nothing,
    Active {
        quarry: Quarry,
        bonus: BonusView,
        seconds: u16,
    },
    /// With the bonus that is kept for the next one.
    Choosing {
        bonus: Option<BonusView>,
        choices: Vec<Quarry>,
    },
    ChoosingAny(Vec<u16>),
}

fn bonus(writer: &mut Writer, view: BonusView) {
    writer.u8(view.kind).u16(view.percent).u8(view.stars);
}

fn quarry(writer: &mut Writer, view: &Quarry) {
    writer.text(&view.name).u16(view.outfit.look);
    if view.outfit.look == 0 {
        writer.u16(view.outfit.item);
    } else {
        writer.colors(view.outfit.colors).u8(view.outfit.addons);
    }
}

/// `free_in` are the seconds until another list costs nothing.
pub fn prey(writer: &mut Writer, slot: u8, state: &PreyState, free_in: u32, renewal: u8) {
    writer.u8(0xE8).u8(slot);
    match state {
        PreyState::Locked { by_store } => {
            writer.u8(0).bool(*by_store);
        }
        PreyState::Nothing => {
            writer.u8(1);
        }
        PreyState::Active {
            quarry: view,
            bonus: gives,
            seconds,
        } => {
            quarry(writer.u8(2), view);
            bonus(writer, *gives);
            writer.u16(*seconds);
        }
        PreyState::Choosing {
            bonus: kept,
            choices,
        } => {
            writer.u8(if kept.is_some() { 4 } else { 3 });
            if let Some(kept) = kept {
                bonus(writer, *kept);
            }
            let count = u8::try_from(choices.len()).unwrap_or(u8::MAX);
            writer.u8(count);
            for choice in choices.iter().take(count.into()) {
                quarry(writer, choice);
            }
        }
        PreyState::ChoosingAny(races) => {
            let count = u16::try_from(races.len()).unwrap_or(u16::MAX);
            writer.u8(5).u16(count);
            for &race in races.iter().take(count.into()) {
                writer.u16(race);
            }
        }
    }
    writer.u32(free_in).u8(renewal);
}

pub fn prey_time(writer: &mut Writer, slot: u8, seconds: u16) {
    writer.u8(0xE7).u8(slot).u16(seconds);
}

/// Gold for a list and cards for another bonus and for any monster.
pub fn prey_prices(writer: &mut Writer, list: u32, bonus: u8, any: u8) {
    writer.u8(0xE9).u32(list).u8(bonus).u8(any);
}

/// How many cards a player has.
pub fn prey_cards(writer: &mut Writer, cards: u32) {
    writer.u8(0xEE).u8(0x0A).u64(cards.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layout read from the 15.40 client (`PREYDATA`).
    #[test]
    fn preys_have_the_exact_bytes() {
        let bytes = |state: &PreyState| {
            let mut writer = Writer::default();
            prey(&mut writer, 1, state, 9, 2);
            writer.into_bytes()
        };
        let rat = Quarry {
            name: "Rat".into(),
            outfit: Outfit {
                look: 21,
                colors: [1, 2, 3, 4],
                addons: 0,
                ..Outfit::default()
            },
        };
        let gives = BonusView {
            kind: 2,
            percent: 40,
            stars: 10,
        };
        let locked = bytes(&PreyState::Locked { by_store: true });
        assert_eq!(locked, [0xE8, 1, 0, 1, 9, 0, 0, 0, 2]);
        let active = PreyState::Active {
            quarry: rat.clone(),
            bonus: gives,
            seconds: 7200,
        };
        let expected = [
            0xE8, 1, 2, 3, 0, b'R', b'a', b't', 21, 0, 1, 2, 3, 4, 0, 2, 40, 0, 10, 32, 28, 9, 0,
            0, 0, 2,
        ];
        assert_eq!(bytes(&active), expected);
        let choosing = PreyState::Choosing {
            bonus: Some(gives),
            choices: vec![rat],
        };
        let expected = [
            0xE8, 1, 4, 2, 40, 0, 10, 1, 3, 0, b'R', b'a', b't', 21, 0, 1, 2, 3, 4, 0, 9, 0, 0, 0,
            2,
        ];
        assert_eq!(bytes(&choosing), expected);
        let any = bytes(&PreyState::ChoosingAny(vec![300]));
        assert_eq!(any, [0xE8, 1, 5, 1, 0, 44, 1, 9, 0, 0, 0, 2]);
    }

    #[test]
    fn requests_are_read() {
        let read = |bytes: &[u8]| PreyAction::read(&mut Reader::new(bytes));
        let any = read(&[2, 4, 21, 0]).unwrap();
        assert_eq!((any.slot, any.what), (2, PreyRequest::ChooseAny(21)));
        assert_eq!(read(&[0, 2, 8]).unwrap().what, PreyRequest::Choose(8));
        assert!(read(&[0, 2]).is_err());
        assert!(read(&[0, 9]).is_err());
    }
}
