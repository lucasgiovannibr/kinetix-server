// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The windows of the bestiary and of the charms.

use crate::wire::{Reader, WireError, Writer};

/// What the client asks about the bestiary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BestiaryAction {
    Open,
    ListClass(String),
    ListRaces(Vec<u16>),
    Show(u16),
    ImproveCharm(u8),
    AssignCharm { charm: u8, race: u16 },
    RemoveCharm(u8),
    ResetCharms,
    Track { race: u16, on: bool },
}

impl BestiaryAction {
    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match opcode {
            0xE1 => Self::Open,
            0xE2 => match reader.u8()? {
                0 => Self::ListClass(reader.text()?),
                1 => {
                    let count = reader.u16()?;
                    let races = (0..count).map(|_| reader.u16());
                    Self::ListRaces(races.collect::<Result<_, _>>()?)
                }
                _ => return Err(WireError::InvalidValue),
            },
            0xE3 => Self::Show(reader.u16()?),
            0xE4 => match reader.u8()? {
                0 => Self::ImproveCharm(reader.u8()?),
                1 => Self::AssignCharm {
                    charm: reader.u8()?,
                    race: reader.u16()?,
                },
                2 => Self::RemoveCharm(reader.u8()?),
                3 => Self::ResetCharms,
                _ => return Err(WireError::InvalidValue),
            },
            0x2A => Self::Track {
                race: reader.u16()?,
                on: reader.u8()? != 0,
            },
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// Writes how many there are and each of them, no more than fit the number.
fn list<T>(
    writer: &mut Writer,
    items: &[T],
    count: impl FnOnce(&mut Writer, usize) -> usize,
    mut write: impl FnMut(&mut Writer, &T),
) {
    let most = count(writer, items.len());
    for item in items.iter().take(most) {
        write(writer, item);
    }
}

fn byte(writer: &mut Writer, count: usize) -> usize {
    let count = u8::try_from(count).unwrap_or(u8::MAX);
    writer.u8(count);
    count.into()
}

fn word(writer: &mut Writer, count: usize) -> usize {
    let count = u16::try_from(count).unwrap_or(u16::MAX);
    writer.u16(count);
    count.into()
}

/// Every class: its name, how many races it has and how many are known.
pub fn bestiary_classes(writer: &mut Writer, classes: &[(&str, u16, u16)]) {
    writer.u8(0xD5);
    list(writer, classes, word, |writer, &(name, races, known)| {
        writer.text(name).u16(races).u16(known);
    });
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RaceView {
    pub race: u16,
    /// From 0, unknown, to 4.
    pub stage: u8,
    pub stars: u8,
    pub occurrence: u8,
    /// What animus mastery adds to its experience, in thousandths.
    pub mastery: u16,
    /// Whether its echo warden was defeated.
    pub warden: bool,
}

/// The last number is how many masteries the player has.
pub fn bestiary_races(writer: &mut Writer, class: &str, races: &[RaceView], masteries: u16) {
    writer.u8(0xD6).text(class);
    list(writer, races, word, |writer, view| {
        writer.u16(view.race).bool(view.warden).u8(view.stage);
        if view.stage != 0 {
            writer.u8(view.stars).u8(view.occurrence);
        }
        writer.u16(view.mastery);
    });
    writer.u16(masteries);
}

/// Something a monster may leave. Without a name it is only known that there
/// is something.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LootView {
    pub known: Option<(u16, String)>,
    /// From 0, common, to 4, very rare.
    pub rarity: u8,
    pub many: bool,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BeastView {
    pub race: u16,
    pub class: String,
    pub stage: u8,
    /// What animus mastery adds to its experience, in thousandths.
    pub mastery: u16,
    /// Of all races.
    pub masteries: u16,
    /// Whether its echo warden was defeated.
    pub warden: bool,
    pub kills: u32,
    pub steps: [u16; 3],
    pub stars: u8,
    pub occurrence: u8,
    pub loot: Vec<LootView>,
    pub charm_points: u16,
    /// 0 near, 1 from afar, 2 never.
    pub attacks: u8,
    pub health: u32,
    pub experience: u32,
    pub speed: u16,
    pub armor: u16,
    /// In hundredths.
    pub mitigation: i32,
    /// How much it takes from physical, fire, earth, energy, ice, holy, death
    /// and healing, in a hundred.
    pub elements: [i16; 8],
    pub places: String,
}

/// A page tells more the more is known.
pub fn bestiary_page(writer: &mut Writer, view: &BeastView) {
    writer.u8(0xD7).u16(view.race).text(&view.class);
    writer.u8(view.stage);
    writer.u16(view.mastery).u16(view.masteries);
    writer.u32(view.kills);
    for step in view.steps {
        writer.u16(step);
    }
    writer.bool(view.warden);
    if view.stage == 0 {
        return;
    }
    writer.u8(view.stars).u8(view.occurrence);
    list(writer, &view.loot, byte, |writer, loot| {
        let type_id = loot.known.as_ref().map_or(0, |known| known.0);
        // Whether it only comes during an event.
        writer.u16(type_id).u8(loot.rarity).bool(false);
        if let Some((_, name)) = &loot.known {
            writer.text(name).bool(loot.many);
        }
    });
    if view.stage == 1 {
        return;
    }
    // ASSUMED(15.40): the second one is whether it uses spells.
    writer.u16(view.charm_points).u8(view.attacks).bool(true);
    writer.u32(view.health).u32(view.experience);
    writer.u16(view.speed).u16(view.armor);
    writer.decimal(view.mitigation, 2);
    if view.stage == 2 {
        return;
    }
    let elements: Vec<_> = (0_u8..).zip(view.elements).collect();
    list(writer, &elements, byte, |writer, &(element, percent)| {
        writer.u8(element).u16(percent.cast_unsigned());
    });
    writer.u16(1).text(&view.places);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CharmView {
    pub charm: u8,
    pub tier: u8,
    /// The race it works against and the gold for taking it from there.
    pub used: Option<(u16, u32)>,
}

/// A race that may get a charm.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CharmTarget {
    pub race: u16,
    pub only_minor: bool,
    /// Whether it has one already, and if a major one.
    pub charmed: Option<bool>,
}

pub fn charms(
    writer: &mut Writer,
    reset_price: u64,
    charms: &[CharmView],
    free_places: Option<u8>,
    targets: &[CharmTarget],
) {
    writer.u8(0xD8).u64(reset_price);
    list(writer, charms, byte, |writer, view| {
        writer
            .u8(view.charm)
            .u8(view.tier)
            .bool(view.used.is_some());
        if let Some((race, price)) = view.used {
            writer.u16(race).u32(price);
        }
    });
    writer.u8(free_places.unwrap_or(u8::MAX));
    list(writer, targets, word, |writer, target| {
        writer.u16(target.race).bool(target.only_minor);
        writer.bool(target.charmed.is_some());
        if let Some(major) = target.charmed {
            const MAJOR: u8 = 0;
            const MINOR: u8 = 1;
            writer.u8(if major { MAJOR } else { MINOR });
        }
    });
}

/// Charm points left, minor charm echoes left, and all there were of each.
pub fn charm_funds(writer: &mut Writer, funds: [u32; 4]) {
    for (kind, amount) in (0x1E..).zip(funds) {
        writer.u8(0xEE).u8(kind).u32(amount);
    }
}

/// More is known about a race now.
pub fn beast_learned(writer: &mut Writer, race: u16) {
    writer.u8(0xD9).u16(race);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TrackedView {
    pub race: u16,
    pub kills: u32,
    pub steps: [u16; 3],
    pub complete: bool,
}

pub fn tracked_beasts(writer: &mut Writer, bosses: bool, beasts: &[TrackedView]) {
    writer.u8(0xB9).bool(bosses);
    list(writer, beasts, byte, |writer, view| {
        writer.u16(view.race).u32(view.kills);
        for step in view.steps {
            writer.u16(step);
        }
        writer.bool(view.complete);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layouts read from the 15.40 client (`MONSTERCYCLOPEDIA` and those that
    /// follow, `BESTIARYTRACKER`).
    #[test]
    fn the_bestiary_has_the_exact_bytes() {
        let classes = bytes(|w| bestiary_classes(w, &[("Bird", 3, 1)]));
        assert_eq!(
            classes,
            [0xD5, 1, 0, 4, 0, b'B', b'i', b'r', b'd', 3, 0, 1, 0]
        );
        let known = RaceView {
            race: 21,
            stage: 1,
            stars: 2,
            occurrence: 3,
            mastery: 21,
            warden: true,
        };
        let unknown = RaceView {
            race: 22,
            ..RaceView::default()
        };
        let races = bytes(|w| bestiary_races(w, "", &[known, unknown], 10));
        let expected = [
            0xD6, 0, 0, 2, 0, 21, 0, 1, 1, 2, 3, 21, 0, 22, 0, 0, 0, 0, 0, 10, 0,
        ];
        assert_eq!(races, expected);
        let one = CharmView {
            charm: 1,
            tier: 2,
            used: Some((21, 5)),
        };
        let target = CharmTarget {
            race: 21,
            only_minor: false,
            charmed: Some(false),
        };
        let shown = bytes(|w| charms(w, 7, &[one], None, &[target]));
        let expected = [
            0xD8, 7, 0, 0, 0, 0, 0, 0, 0, 1, 1, 2, 1, 21, 0, 5, 0, 0, 0, 255, 1, 0, 21, 0, 0, 1, 1,
        ];
        assert_eq!(shown, expected);
    }

    /// The page grows with what is known: 25 bytes at first.
    #[test]
    fn a_page_tells_more_with_each_stage() {
        let length = |stage| {
            let view = BeastView {
                stage,
                ..BeastView::default()
            };
            bytes(|w| bestiary_page(w, &view)).len()
        };
        let first = 1 + 2 + 2 + 1 + 2 + 2 + 4 + 6 + 1;
        let third = 2 + 1 + 1 + 4 + 4 + 2 + 2 + 5;
        assert_eq!(length(0), first);
        assert_eq!(length(1), first + 3);
        assert_eq!(length(2), first + 3 + third);
        assert_eq!(length(4), first + 3 + third + 1 + 8 * 3 + 2 + 2);
    }

    #[test]
    fn requests_are_read() {
        let read = |opcode, bytes: &[u8]| BestiaryAction::read(opcode, &mut Reader::new(bytes));
        let races = read(0xE2, &[1, 2, 0, 5, 0, 6, 0]).unwrap();
        assert_eq!(races, BestiaryAction::ListRaces(vec![5, 6]));
        let assigned = read(0xE4, &[1, 9, 21, 0]).unwrap();
        assert_eq!(assigned, BestiaryAction::AssignCharm { charm: 9, race: 21 });
        assert_eq!(read(0xE4, &[3]).unwrap(), BestiaryAction::ResetCharms);
        assert!(read(0xE4, &[7, 1]).is_err());
        // More announced than there is.
        assert!(read(0xE2, &[1, 255, 255, 1, 0]).is_err());
    }
}
