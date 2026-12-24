// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The window of the wheel of destiny and of its gems.

use crate::wire::{Reader, WireError, Writer};

pub const WHEEL_SLICES: usize = 36;
pub const WHEEL_VESSELS: usize = 8;

/// Points of each slice and the gem in each vessel.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WheelSetup {
    pub points: [u16; WHEEL_SLICES],
    pub vessels: [Option<u16>; WHEEL_VESSELS],
}

impl WheelSetup {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        let mut points = [0; WHEEL_SLICES];
        for slice in &mut points {
            *slice = reader.u16()?;
        }
        let filled = reader.u8()?;
        let mut vessels = [None; WHEEL_VESSELS];
        for (place, vessel) in vessels.iter_mut().enumerate() {
            if filled & 0x80 >> place != 0 {
                *vessel = Some(reader.u16()?);
            }
        }
        Ok(Self { points, vessels })
    }

    fn write(&self, writer: &mut Writer) {
        for points in self.points {
            writer.u16(points);
        }
    }
}

/// What is asked at the workshops.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GemRequest {
    Dismantle(u16),
    Reveal { quality: u8 },
    Accept { gem: u16, place: u8 },
    Lock(u16),
    Improve { supreme: bool, number: u8 },
    Reshape { gem: u16, place: u8 },
}

impl GemRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => Self::Dismantle(reader.u16()?),
            1 => Self::Reveal {
                quality: reader.u8()?,
            },
            2 => Self::Accept {
                gem: reader.u16()?,
                place: reader.u8()?,
            },
            3 => Self::Lock(reader.u16()?),
            4 => Self::Improve {
                // ASSUMED(15.40): 0 for supreme mods, as Canary reads it.
                supreme: reader.u8()? == 0,
                number: reader.u8()?,
            },
            5 => Self::Reshape {
                gem: reader.u16()?,
                place: reader.u8()?,
            },
            _ => return Err(WireError::InvalidValue),
        })
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GemView {
    pub number: u16,
    pub locked: bool,
    /// 0 lesser, 1 regular, 2 greater: it has one mod more than that.
    pub quality: u8,
    pub mods: [u8; 3],
}

impl GemView {
    fn write_mods(&self, writer: &mut Writer) {
        writer.u8(self.quality);
        for number in self.mods.iter().take(usize::from(self.quality) + 1) {
            writer.u8(*number);
        }
    }
}

/// What the player may do with the points here.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum WheelAccess {
    Look = 0,
    Change = 1,
    OnlyAdd = 2,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WheelView {
    pub access: WheelAccess,
    /// 1 knight, 2 paladin, 3 sorcerer, 4 druid, 5 monk.
    pub vocation: u8,
    /// Points from the level, and those from elsewhere but not from mods.
    pub points: (u16, u16),
    pub setup: WheelSetup,
    /// Items read and the points each gave.
    pub scrolls: Vec<(u16, u8)>,
    pub shrines: bool,
    /// Points bought in the shop of hunting tasks.
    pub bought: u16,
    pub gems: Vec<GemView>,
    /// Mods that exist for the player, with the grade of each.
    pub basic_mods: Vec<(u8, u8)>,
    pub supreme_mods: Vec<(u8, u8)>,
}

/// Shows the wheel of a player, or nothing for who may not have one.
pub fn wheel(writer: &mut Writer, player: u32, view: Option<&WheelView>) {
    writer.u8(0x5F).u32(player);
    let Some(view) = view else {
        writer.bool(false);
        return;
    };
    let long = |length: usize| u16::try_from(length).unwrap_or(u16::MAX);
    writer.bool(true).u8(view.access as u8).u8(view.vocation);
    writer.u16(view.points.0).u16(view.points.1);
    view.setup.write(writer);
    writer.u16(long(view.scrolls.len()));
    for &(item, points) in &view.scrolls {
        writer.u16(item).u8(points);
    }
    writer.bool(view.shrines).u16(view.bought);
    let vessels = view.setup.vessels;
    let filled = vessels.iter().enumerate();
    let filled = filled.filter(|(_, gem)| gem.is_some());
    writer.u8(filled.fold(0, |bits, (place, _)| bits | 0x80 >> place));
    for gem in vessels.into_iter().flatten() {
        writer.u16(gem);
    }
    let gems = view.gems.iter().take(usize::from(u16::MAX));
    writer.u16(long(gems.len()));
    for gem in gems {
        writer.u16(gem.number).bool(gem.locked);
        gem.write_mods(writer);
    }
    for mods in [&view.basic_mods, &view.supreme_mods] {
        writer.u8(u8::try_from(mods.len()).unwrap_or(u8::MAX));
        for &(number, grade) in mods.iter().take(usize::from(u8::MAX)) {
            writer.u8(number).u8(grade);
        }
    }
}

/// Shows a gem that was just revealed.
pub fn gem_revealed(writer: &mut Writer, gem: u16) {
    writer.u8(0xC5).u8(0).u16(gem);
}

/// Shows how a gem would be with the mod that was drawn.
pub fn gem_offered(writer: &mut Writer, gem: &GemView) {
    writer.u8(0xC5).u8(1);
    gem.write_mods(writer);
}

/// Seconds until the gift of life works again, out of how many, and whether
/// they are passing.
pub fn gift_of_life(writer: &mut Writer, left: u32, total: u32, runs: bool) {
    const GIFT: u8 = 1;
    writer.u8(0x5E).u8(GIFT).u8(0);
    writer.u32(left).u32(total).bool(runs);
}

/// The spells a character can cast, for the list of spells.
pub fn known_spells(writer: &mut Writer, spells: &[u16]) {
    let count = u16::try_from(spells.len()).unwrap_or(u16::MAX);
    writer.u8(0x2E).u16(count);
    for &spell in spells.iter().take(count.into()) {
        writer.u16(spell);
    }
}

/// How spells differ from what they cost everyone: the spell, what of it (0
/// mana, 1 wait, 2 and 3 those of its groups) and by how much. Replaces all
/// that was told before.
pub fn altered_spells(writer: &mut Writer, changes: &[(u16, u8, i32)]) {
    let count = u16::try_from(changes.len()).unwrap_or(u16::MAX);
    writer.u8(0x60).u16(count);
    for &(spell, kind, by) in changes.iter().take(count.into()) {
        writer.u16(spell).u8(kind).u32(by.cast_unsigned());
    }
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
        assert_eq!(bytes(|w| wheel(w, 7, None)), [0x5F, 7, 0, 0, 0, 0]);
        let mut points = [0; WHEEL_SLICES];
        points[35] = 0x0102;
        let mut vessels = [None; WHEEL_VESSELS];
        vessels[0] = Some(9);
        vessels[7] = Some(10);
        let gem = GemView {
            number: 9,
            locked: true,
            quality: 1,
            mods: [3, 4, 0],
        };
        let view = WheelView {
            access: WheelAccess::OnlyAdd,
            vocation: 5,
            points: (100, 10),
            setup: WheelSetup { points, vessels },
            scrolls: vec![(43_946, 3)],
            shrines: true,
            bought: 2,
            gems: vec![gem],
            basic_mods: vec![(0, 3)],
            supreme_mods: vec![(113, 1)],
        };
        let mut expected = vec![0x5F, 7, 0, 0, 0, 1, 2, 5, 100, 0, 10, 0];
        expected.extend([0; 70]);
        expected.extend([2, 1, 1, 0, 0xAA, 0xAB, 3, 1, 2, 0]);
        expected.extend([0x81, 9, 0, 10, 0]);
        expected.extend([1, 0, 9, 0, 1, 1, 3, 4]);
        expected.extend([1, 0, 3, 1, 113, 1]);
        assert_eq!(bytes(|w| wheel(w, 7, Some(&view))), expected);
        assert_eq!(bytes(|w| gem_revealed(w, 9)), [0xC5, 0, 9, 0]);
        assert_eq!(bytes(|w| gem_offered(w, &gem)), [0xC5, 1, 1, 3, 4]);
    }

    #[test]
    fn waits_have_the_exact_bytes() {
        assert_eq!(
            bytes(|w| gift_of_life(w, 1, 2, true)),
            [0x5E, 1, 0, 1, 0, 0, 0, 2, 0, 0, 0, 1]
        );
        assert_eq!(bytes(|w| known_spells(w, &[258])), [0x2E, 1, 0, 2, 1]);
        assert_eq!(
            bytes(|w| altered_spells(w, &[(105, 0, -30)])),
            [0x60, 1, 0, 105, 0, 0, 0xE2, 0xFF, 0xFF, 0xFF]
        );
    }

    #[test]
    fn requests_are_read() {
        let mut sent = vec![1, 0];
        sent.extend([0; 70]);
        sent.extend([0x41, 9, 0, 10, 0]);
        let setup = WheelSetup::read(&mut Reader::new(&sent)).unwrap();
        assert_eq!(setup.points[..2], [1, 0]);
        assert_eq!((setup.vessels[1], setup.vessels[7]), (Some(9), Some(10)));
        assert!(WheelSetup::read(&mut Reader::new(&sent[..76])).is_err());
        let read = |bytes: &[u8]| GemRequest::read(&mut Reader::new(bytes));
        assert_eq!(read(&[0, 9, 0]), Ok(GemRequest::Dismantle(9)));
        assert_eq!(
            read(&[5, 9, 0, 2]),
            Ok(GemRequest::Reshape { gem: 9, place: 2 })
        );
        assert_eq!(
            read(&[4, 1, 7]),
            Ok(GemRequest::Improve {
                supreme: false,
                number: 7
            })
        );
        assert!(read(&[6]).is_err() && read(&[4, 1]).is_err());
    }
}
