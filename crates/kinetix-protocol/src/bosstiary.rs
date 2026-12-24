// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The windows of the bosstiary.

use crate::wire::{Reader, WireError, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BosstiaryAction {
    Open,
    OpenPlaces,
    /// Puts a boss in a place, from 1, or takes it out with a zero.
    Choose {
        place: u8,
        race: u32,
    },
}

impl BosstiaryAction {
    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match opcode {
            0xAE => Self::Open,
            0xAF => Self::OpenPlaces,
            0xB0 => Self::Choose {
                place: reader.u8()?,
                race: reader.u32()?,
            },
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// Kills and points for each rank of boss, from bane to nemesis.
pub fn bosstiary_rules(writer: &mut Writer, kills: [[u32; 3]; 3], points: [[u32; 3]; 3]) {
    writer.u8(0x61);
    for number in kills.into_iter().chain(points).flatten() {
        writer.u16(u16::try_from(number).unwrap_or(u16::MAX));
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BossView {
    pub race: u16,
    pub rank: u8,
    pub kills: u32,
    pub tracked: bool,
}

pub fn bosstiary(writer: &mut Writer, bosses: &[BossView]) {
    writer.u8(0x73);
    let count = u16::try_from(bosses.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for boss in bosses.iter().take(count.into()) {
        writer.u32(boss.race.into()).u8(boss.rank).u32(boss.kills);
        // ASSUMED(15.40): how much more each kill counts for.
        writer.u8(0).bool(boss.tracked);
    }
}

/// A boss in one of the places.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChosenBoss {
    pub race: u16,
    pub rank: u8,
    pub kills: u32,
    /// In a hundred.
    pub loot_bonus: u16,
    pub kill_bonus: u8,
    pub removal_price: u32,
    /// It is the boss of the day, which gives nothing here.
    pub inactive: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaceView {
    /// Closed until there are so many points.
    Closed(u32),
    Open(Option<ChosenBoss>),
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BossPoints {
    pub points: u32,
    /// For the next bonus.
    pub needed: u32,
    pub bonus: u16,
}

/// `known` are the bosses that may be chosen, with their rank.
pub fn boss_places(
    writer: &mut Writer,
    points: BossPoints,
    places: [PlaceView; 3],
    known: &[(u16, u8)],
) {
    writer.u8(0x62).u32(points.points).u32(points.needed);
    writer.u16(points.bonus).u16(points.bonus.saturating_add(1));
    for place in places {
        match place {
            PlaceView::Closed(points) => {
                writer.bool(false).u32(points);
            }
            PlaceView::Open(None) => {
                writer.bool(true).u32(0);
            }
            PlaceView::Open(Some(boss)) => {
                writer.bool(true).u32(boss.race.into()).u8(boss.rank);
                writer.u32(boss.kills).u16(boss.loot_bonus);
                writer.u8(boss.kill_bonus).u8(boss.rank);
                writer.u32(boss.removal_price).bool(boss.inactive);
            }
        }
    }
    writer.bool(!known.is_empty());
    if !known.is_empty() {
        let count = u16::try_from(known.len()).unwrap_or(u16::MAX);
        writer.u16(count);
        for &(race, rank) in known.iter().take(count.into()) {
            writer.u32(race.into()).u8(rank);
        }
    }
}

/// A boss is better known now.
pub fn boss_learned(writer: &mut Writer, race: u16) {
    writer.u8(0xE6).u32(race.into());
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layouts read from the 15.40 client (`BOSSSLOTS`, `BOSSTIARY`,
    /// `BOSSTIARYSTATICDATA`).
    #[test]
    fn the_bosstiary_has_the_exact_bytes() {
        let mut writer = Writer::default();
        bosstiary_rules(&mut writer, [[1; 3]; 3], [[2; 3]; 3]);
        assert_eq!(writer.into_bytes().len(), 1 + 18 * 2);

        let mut writer = Writer::default();
        let boss = BossView {
            race: 300,
            rank: 2,
            kills: 7,
            tracked: true,
        };
        bosstiary(&mut writer, &[boss]);
        let expected = [0x73, 1, 0, 44, 1, 0, 0, 2, 7, 0, 0, 0, 0, 1];
        assert_eq!(writer.into_bytes(), expected);

        let mut writer = Writer::default();
        let chosen = ChosenBoss {
            race: 9,
            rank: 1,
            kills: 6,
            loot_bonus: 50,
            ..ChosenBoss::default()
        };
        let places = [
            PlaceView::Open(Some(chosen)),
            PlaceView::Closed(1500),
            PlaceView::Open(None),
        ];
        boss_places(&mut writer, BossPoints::default(), places, &[(8, 1)]);
        let expected = [
            0x62, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, // points
            1, 9, 0, 0, 0, 1, 6, 0, 0, 0, 50, 0, 0, 1, 0, 0, 0, 0, 0, // chosen
            0, 0xDC, 5, 0, 0, 1, 0, 0, 0, 0, // the others
            1, 1, 0, 8, 0, 0, 0, 1,
        ];
        assert_eq!(writer.into_bytes(), expected);
    }
}
