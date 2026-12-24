// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::{Outfit, Position};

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
    pub any_mount: bool,
}

pub fn wardrobe(writer: &mut Writer, view: &WardrobeView<'_>) {
    const CHANGE_CLOTHES: u8 = 0;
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
    writer
        .u8(CHANGE_CLOTHES)
        .u8(view.rides.into())
        .u8(view.any_mount.into());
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
        direction: u8,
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
                    direction: reader.u8()?,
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
        wardrobe(&mut writer, &view);
        let expected = [
            &[0xC8, 128, 0, 1, 2, 3, 4, 3, 112, 1, 0, 0, 0, 0, 0, 0][..],
            &[1, 0, 128, 0, 1, 0, b'A', 3, 0],
            &[1, 0, 112, 1, 1, 0, b'A', 1, 7, 0, 0, 0],
            &[0, 0, 0, 1, 0],
        ]
        .concat();
        assert_eq!(writer.as_bytes()[1..], expected);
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
        assert!(Chosen::read(&mut Reader::new(&own[..10])).is_err());
        assert!(Chosen::read(&mut Reader::new(&[9; 20])).is_err());
    }
}
