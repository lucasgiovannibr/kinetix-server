// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::{Direction, Outfit, Position};

use crate::wire::{Reader, WireError, Writer};

/// One look a player can choose.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Choice<'a> {
    pub look: u16,
    pub name: &'a str,
    /// Only outfits have them.
    pub addons: Option<u8>,
    /// The offer that sells it, when the player does not have it.
    pub offer: Option<u32>,
}

/// The window where a player chooses how it looks.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WardrobeView<'a> {
    /// With the look of the mount, riding or not.
    pub outfit: Outfit,
    pub familiar: u16,
    pub outfits: Vec<Choice<'a>>,
    pub mounts: Vec<Choice<'a>>,
    pub familiars: Vec<Choice<'a>>,
    pub rides: bool,
}

/// Which window it is and what only that one has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WardrobeUse<'a> {
    /// For the player itself.
    Own { any_mount: bool },
    /// For the hireling with this number.
    Hireling { creature: u32 },
    /// For what a podium shows.
    Podium {
        /// Looks of men and women that go together.
        pairs: &'a [(u16, u16)],
        position: Position,
        type_id: u16,
        stack: u8,
        /// Whether the podium itself is shown, and what is on it.
        podium_shown: bool,
        outfit_shown: bool,
        direction: Direction,
    },
}

pub fn wardrobe(writer: &mut Writer, view: &WardrobeView<'_>, what_for: WardrobeUse<'_>) {
    const CHANGE_CLOTHES: u8 = 0;
    const HIRELING: u8 = 3;
    const PODIUM: u8 = 5;
    let outfit = view.outfit;
    writer.u8(0xC8).u16(outfit.look);
    if outfit.look != 0 {
        writer.colors(outfit.colors).u8(outfit.addons);
    }
    writer
        .u16(outfit.mount)
        .colors(outfit.mount_colors)
        .u16(view.familiar);
    for choices in [&view.outfits, &view.mounts, &view.familiars] {
        writer.u16(u16::try_from(choices.len()).unwrap_or(u16::MAX));
        for choice in choices.iter().take(usize::from(u16::MAX)) {
            writer.u16(choice.look).text(choice.name);
            if let Some(addons) = choice.addons {
                writer.u8(addons);
            }
            match choice.offer {
                Some(offer) => writer.u8(1).u32(offer),
                None => writer.u8(0),
            };
        }
    }
    match what_for {
        WardrobeUse::Own { any_mount } => {
            writer.u8(CHANGE_CLOTHES).bool(view.rides).bool(any_mount);
        }
        WardrobeUse::Hireling { creature } => {
            writer.u8(HIRELING).bool(view.rides).u32(creature);
        }
        WardrobeUse::Podium {
            pairs,
            position,
            type_id,
            stack,
            podium_shown,
            outfit_shown,
            direction,
        } => {
            let count = u16::try_from(pairs.len()).unwrap_or(u16::MAX);
            writer.u8(PODIUM).bool(view.rides).u16(count);
            for &(man, woman) in pairs.iter().take(count.into()) {
                writer.u16(man).u16(woman);
            }
            writer.position(position).u16(type_id).u8(stack);
            writer.bool(podium_shown).bool(outfit_shown);
            writer.direction(direction);
        }
    }
}

/// What a client chose, for itself or for something else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Chosen {
    Own {
        outfit: Outfit,
        rides: bool,
        familiar: u16,
        any_mount: bool,
    },
    /// For the hireling with this number.
    Hireling { outfit: Outfit, creature: u32 },
    Podium {
        outfit: Outfit,
        position: Position,
        type_id: u16,
        stack: u8,
        direction: Direction,
        shown: bool,
    },
}

impl Chosen {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        fn colors(reader: &mut Reader<'_>) -> Result<[u8; 4], WireError> {
            Ok([reader.u8()?, reader.u8()?, reader.u8()?, reader.u8()?])
        }
        let kind = reader.u8()?;
        let mut outfit = Outfit {
            look: reader.u16()?,
            colors: colors(reader)?,
            addons: reader.u8()?,
            ..Outfit::default()
        };
        Ok(match kind {
            0 => {
                outfit.mount = reader.u16()?;
                outfit.mount_colors = colors(reader)?;
                Self::Own {
                    outfit,
                    rides: reader.u8()? != 0,
                    familiar: reader.u16()?,
                    any_mount: reader.u8()? != 0,
                }
            }
            1 => Self::Hireling {
                outfit,
                creature: reader.u32()?,
            },
            2 => {
                let position = Position::new(reader.u16()?, reader.u16()?, reader.u8()?);
                let (type_id, stack) = (reader.u16()?, reader.u8()?);
                outfit.mount = reader.u16()?;
                outfit.mount_colors = colors(reader)?;
                Self::Podium {
                    outfit,
                    position,
                    type_id,
                    stack,
                    direction: crate::podium::direction(reader)?,
                    shown: reader.u8()? != 0,
                }
            }
            _ => return Err(WireError::InvalidValue),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_has_the_official_layout() {
        let mut writer = Writer::new(0xC8);
        let choice = |look, addons, offer| Choice {
            look,
            name: "A",
            addons,
            offer,
        };
        let view = WardrobeView {
            outfit: Outfit {
                look: 128,
                colors: [1, 2, 3, 4],
                addons: 3,
                mount: 368,
                ..Outfit::default()
            },
            outfits: vec![choice(128, Some(3), None)],
            mounts: vec![choice(368, None, Some(7))],
            rides: true,
            ..WardrobeView::default()
        };
        wardrobe(&mut writer, &view, WardrobeUse::Own { any_mount: false });
        let expected = [
            &[0xC8, 128, 0, 1, 2, 3, 4, 3, 112, 1, 0, 0, 0, 0, 0, 0][..],
            &[1, 0, 128, 0, 1, 0, b'A', 3, 0],
            &[1, 0, 112, 1, 1, 0, b'A', 1, 7, 0, 0, 0],
            &[0, 0, 0, 1, 0],
        ]
        .concat();
        assert_eq!(writer.as_bytes()[1..], expected);

        let mut writer = Writer::default();
        let of_hireling = WardrobeUse::Hireling { creature: 0x0102 };
        wardrobe(&mut writer, &WardrobeView::default(), of_hireling);
        let expected = [&[0xC8][..], &[0; 16], &[3, 0, 2, 1, 0, 0]].concat();
        assert_eq!(writer.as_bytes(), expected);

        let podium = WardrobeUse::Podium {
            pairs: &[(128, 136)],
            position: Position::new(1000, 1001, 7),
            type_id: 5,
            stack: 1,
            podium_shown: true,
            outfit_shown: false,
            direction: Direction::West,
        };
        let mut writer = Writer::default();
        wardrobe(&mut writer, &view, podium);
        let end = [
            5, 1, 1, 0, 128, 0, 136, 0, 0xE8, 3, 0xE9, 3, 7, 5, 0, 1, 1, 0, 3,
        ];
        assert!(writer.as_bytes().ends_with(&end));
    }

    #[test]
    fn reads_what_was_chosen() {
        let own = [0, 128, 0, 1, 2, 3, 4, 3, 112, 1, 5, 6, 7, 8, 1, 0, 0, 0];
        let chosen = Chosen::read(&mut Reader::new(&own)).unwrap();
        let Chosen::Own { outfit, rides, .. } = chosen else {
            panic!("its own clothes")
        };
        assert!(rides);
        assert_eq!((outfit.mount, outfit.mount_colors), (368, [5, 6, 7, 8]));
        let clothes = [1, 87, 4, 1, 2, 3, 4, 0, 9, 0, 0, 64];
        let chosen = Chosen::read(&mut Reader::new(&clothes)).unwrap();
        let Chosen::Hireling { outfit, creature } = chosen else {
            panic!("the clothes of a hireling")
        };
        assert_eq!((outfit.look, creature), (1111, 0x4000_0009));
        assert!(Chosen::read(&mut Reader::new(&own[..10])).is_err());
        assert!(Chosen::read(&mut Reader::new(&[9; 20])).is_err());
    }
}
