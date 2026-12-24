// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Podiums that show a creature the player knows well.

use kinetix_core::{Direction, Outfit, Position};

use crate::wire::{Reader, WireError, Writer};

/// What a player puts on a podium of tenacity or of vigour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct CreaturePodium {
    /// Zero to leave the one it has.
    pub race: u32,
    pub position: Position,
    pub type_id: u16,
    pub stack: u8,
    pub direction: Direction,
    pub podium_shown: bool,
    pub creature_shown: bool,
}

/// Directions as podiums number them.
pub(crate) fn direction(reader: &mut Reader<'_>) -> Result<Direction, WireError> {
    Ok(match reader.u8()? {
        0 => Direction::North,
        1 => Direction::East,
        2 => Direction::South,
        3 => Direction::West,
        _ => return Err(WireError::InvalidValue),
    })
}

impl CreaturePodium {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(Self {
            race: reader.u32()?,
            position: Position::new(reader.u16()?, reader.u16()?, reader.u8()?),
            type_id: reader.u16()?,
            stack: reader.u8()?,
            direction: direction(reader)?,
            podium_shown: reader.u8()? != 0,
            creature_shown: reader.u8()? != 0,
        })
    }
}

/// The window where the creature is chosen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreaturePodiumView<'a> {
    /// What is on the podium, with its race.
    pub outfit: Outfit,
    pub race: u16,
    /// Those that can be chosen.
    pub races: Races<'a>,
    pub position: Position,
    pub type_id: u16,
    pub stack: u8,
    pub podium_shown: bool,
    pub creature_shown: bool,
    pub direction: Direction,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Races<'a> {
    /// The client knows how they look.
    Beasts(Vec<u16>),
    Bosses(Vec<(u16, &'a str, Outfit)>),
}

pub fn creature_podium(writer: &mut Writer, view: &CreaturePodiumView<'_>) {
    writer.u8(0xC2).figure(view.outfit).u16(view.race);
    match &view.races {
        Races::Beasts(races) => {
            let count = u16::try_from(races.len()).unwrap_or(u16::MAX);
            writer.bool(false).u16(count);
            for &race in races.iter().take(count.into()) {
                writer.u16(race);
            }
        }
        Races::Bosses(races) => {
            let count = u16::try_from(races.len()).unwrap_or(u16::MAX);
            writer.bool(true).u16(count);
            for &(race, name, outfit) in races.iter().take(count.into()) {
                writer.u16(race).text(name).figure(outfit);
            }
        }
    }
    writer.position(view.position).u16(view.type_id);
    writer.u8(view.stack).bool(view.podium_shown);
    writer.bool(view.creature_shown).direction(view.direction);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClientMessage;

    #[test]
    fn reads_and_shows_creature_podiums() {
        let bytes = [0x9F, 21, 0, 0, 0, 0xE8, 3, 0xE9, 3, 7, 5, 0, 1, 3, 1, 0];
        let expected = CreaturePodium {
            race: 21,
            position: Position::new(1000, 1001, 7),
            type_id: 5,
            stack: 1,
            direction: Direction::West,
            podium_shown: true,
            creature_shown: false,
        };
        assert_eq!(
            ClientMessage::parse(&bytes),
            Ok(ClientMessage::ShowCreature(expected))
        );
        let mut wrong = bytes;
        wrong[13] = 4;
        assert_eq!(ClientMessage::parse(&wrong), Err(WireError::InvalidValue));

        let mut view = CreaturePodiumView {
            outfit: Outfit::default(),
            race: 0,
            races: Races::Beasts(vec![21]),
            position: expected.position,
            type_id: 5,
            stack: 1,
            podium_shown: true,
            creature_shown: true,
            direction: Direction::South,
        };
        let mut writer = Writer::default();
        creature_podium(&mut writer, &view);
        let end = [0xE8, 3, 0xE9, 3, 7, 5, 0, 1, 1, 1, 2];
        let expected = [&[0xC2, 0, 0, 0, 0, 0, 0, 0, 1, 0, 21, 0][..], &end].concat();
        assert_eq!(writer.into_bytes(), expected);

        let outfit = Outfit {
            look: 21,
            ..Outfit::default()
        };
        view.races = Races::Bosses(vec![(7, "R", outfit)]);
        let mut writer = Writer::default();
        creature_podium(&mut writer, &view);
        let start = [0xC2, 0, 0, 0, 0, 0, 0, 1, 1, 0, 7, 0, 1, 0, b'R'];
        let expected = [&start[..], &[21, 0, 0, 0, 0, 0, 0], &end].concat();
        assert_eq!(writer.into_bytes(), expected);
    }
}
