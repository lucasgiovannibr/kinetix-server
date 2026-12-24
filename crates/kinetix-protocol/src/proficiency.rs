// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The window of what a player learned about weapons.

use crate::wire::{Reader, WireError, Writer};

/// Perks are told by their level and place, both from zero.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ProficiencyRequest {
    Show(u16),
    ShowAll,
    /// Takes the place of all the perks picked for the weapon.
    Pick {
        weapon: u16,
        perks: Vec<(u8, u8)>,
    },
    Shape {
        weapon: u16,
        perk: (u8, u8),
        act: PerkAct,
    },
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PerkAct {
    Shape,
    Refine,
    Maximise,
    Reshape,
    /// One of the perks offered, from zero.
    Take(u8),
    Clear,
}

impl ProficiencyRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        /// Levels a weapon has at most.
        const LEVELS: u8 = 7;
        let action = reader.u8()?;
        Ok(match action {
            0 => Self::Show(reader.u16()?),
            1 => Self::ShowAll,
            2 => Self::Pick {
                weapon: reader.u16()?,
                perks: Vec::new(),
            },
            3 => {
                let weapon = reader.u16()?;
                let count = reader.u8()?;
                if count > LEVELS {
                    return Err(WireError::InvalidValue);
                }
                let perks = (0..count).map(|_| Ok((reader.u8()?, reader.u8()?)));
                let perks = perks.collect::<Result<_, WireError>>()?;
                Self::Pick { weapon, perks }
            }
            4..=9 => {
                let weapon = reader.u16()?;
                let perk = (reader.u8()?, reader.u8()?);
                let act = match action {
                    4 => PerkAct::Shape,
                    5 => PerkAct::Refine,
                    6 => PerkAct::Maximise,
                    7 => PerkAct::Reshape,
                    8 => PerkAct::Take(reader.u8()?),
                    _ => PerkAct::Clear,
                };
                Self::Shape { weapon, perk, act }
            }
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// What a perk was turned into and how good it is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeView {
    pub option: u16,
    pub rank: u8,
}

/// The bar of the weapon held, or of none when it is zero.
pub fn weapon_experience(writer: &mut Writer, weapon: u16, experience: u32, may_pick: bool) {
    writer.u8(0x5C).u16(weapon).u32(experience).bool(may_pick);
}

/// Everything about a weapon: the perks picked, and those among them that
/// were turned into something else.
pub fn weapon_proficiency(
    writer: &mut Writer,
    weapon: u16,
    experience: u32,
    picked: &[(u8, u8)],
    shaped: &[((u8, u8), ShapeView)],
) {
    let count = |length| u8::try_from(length).unwrap_or(u8::MAX);
    writer.u8(0xC4).u16(weapon).u32(experience);
    let few = count(picked.len());
    writer.u8(few);
    for &(level, place) in picked.iter().take(few.into()) {
        writer.u8(level).u8(place);
    }
    let few = count(shaped.len());
    writer.u8(few);
    for &((level, place), shape) in shaped.iter().take(few.into()) {
        writer.u8(level).u8(place).u16(shape.option).u8(shape.rank);
    }
}

/// What a perk may be changed for.
pub fn perk_offers(
    writer: &mut Writer,
    weapon: u16,
    (level, place): (u8, u8),
    offers: &[ShapeView],
) {
    let count = u8::try_from(offers.len()).unwrap_or(u8::MAX);
    writer.u8(0xBB).u16(weapon).u8(level).u8(place).u8(count);
    for offer in offers.iter().take(count.into()) {
        writer.u16(offer.option).u8(offer.rank);
    }
}

/// Celebrates another level of a weapon.
pub fn weapon_level_opened(writer: &mut Writer, weapon: u16, name: &str) {
    writer.u8(0x75).u8(10).u16(weapon).text(name);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layouts read from the 15.40 client.
    #[test]
    fn the_window_has_the_exact_bytes() {
        assert_eq!(
            bytes(|w| weapon_experience(w, 0x0102, 9, true)),
            [0x5C, 2, 1, 9, 0, 0, 0, 1]
        );
        let shape = ShapeView {
            option: 285,
            rank: 4,
        };
        assert_eq!(
            bytes(|w| weapon_proficiency(w, 7, 9, &[(0, 2), (1, 0)], &[((1, 0), shape)])),
            [0xC4, 7, 0, 9, 0, 0, 0, 2, 0, 2, 1, 0, 1, 1, 0, 0x1D, 1, 4]
        );
        assert_eq!(
            bytes(|w| perk_offers(w, 7, (1, 0), &[shape])),
            [0xBB, 7, 0, 1, 0, 1, 0x1D, 1, 4]
        );
        assert_eq!(
            bytes(|w| weapon_level_opened(w, 7, "axe")),
            [0x75, 10, 7, 0, 3, 0, b'a', b'x', b'e']
        );
    }

    #[test]
    fn requests_are_read() {
        let read = |bytes: &[u8]| ProficiencyRequest::read(&mut Reader::new(bytes));
        assert_eq!(read(&[0, 7, 0]), Ok(ProficiencyRequest::Show(7)));
        assert_eq!(read(&[1]), Ok(ProficiencyRequest::ShowAll));
        let pick = |perks| ProficiencyRequest::Pick { weapon: 7, perks };
        assert_eq!(read(&[2, 7, 0]), Ok(pick(vec![])));
        assert_eq!(
            read(&[3, 7, 0, 2, 0, 1, 1, 3]),
            Ok(pick(vec![(0, 1), (1, 3)]))
        );
        let take = ProficiencyRequest::Shape {
            weapon: 7,
            perk: (1, 3),
            act: PerkAct::Take(2),
        };
        assert_eq!(read(&[8, 7, 0, 1, 3, 2]), Ok(take));
        assert!(read(&[8, 7, 0, 1, 3]).is_err());
        assert!(read(&[3, 7, 0, 200]).is_err());
        assert!(read(&[10, 7, 0, 1, 3]).is_err() && read(&[]).is_err());
    }
}
