// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use crate::{Attribute, Attributes, Direction, Outfit};

/// What a podium has on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Stand {
    /// All zeros for nothing.
    pub outfit: Outfit,
    /// Of the creature, which may be hidden; zero for none.
    pub race: u16,
    pub direction: Direction,
    /// Whether the podium itself is seen.
    pub shown: bool,
}

impl Default for Stand {
    fn default() -> Self {
        Self {
            outfit: Outfit::default(),
            race: 0,
            direction: Direction::South,
            shown: true,
        }
    }
}

impl Stand {
    /// Where the way it faces, the race and the outfit are kept.
    const PLACE: &'static str = "podium";
    const FIGURE: &'static str = "podium_figure";
    const MOUNT: &'static str = "podium_mount";

    /// Nothing for what never had anything on it.
    #[must_use]
    pub fn read(attributes: &Attributes) -> Option<Self> {
        let place = attributes.number(Self::PLACE)?.to_le_bytes();
        let [facing, hidden, low, high, ..] = place;
        let mut outfit = Outfit::default();
        if let Some(figure) = attributes.number(Self::FIGURE) {
            let [a, b, c, d, head, body, legs, feet] = figure.to_le_bytes();
            outfit.look = u16::from_le_bytes([a, b]);
            match outfit.look {
                0 => outfit.item = u16::from_le_bytes([c, d]),
                _ => outfit.addons = c,
            }
            outfit.colors = [head, body, legs, feet];
        }
        if let Some(mount) = attributes.number(Self::MOUNT) {
            let [a, b, _, _, head, body, legs, feet] = mount.to_le_bytes();
            outfit.mount = u16::from_le_bytes([a, b]);
            outfit.mount_colors = [head, body, legs, feet];
        }
        Some(Self {
            outfit,
            race: u16::from_le_bytes([low, high]),
            direction: match facing {
                0 => Direction::North,
                1 => Direction::East,
                3 => Direction::West,
                _ => Direction::South,
            },
            shown: hidden == 0,
        })
    }

    /// What an item keeps of it.
    fn numbers(&self) -> [(&'static str, Option<i64>); 3] {
        let outfit = &self.outfit;
        let facing = match self.direction.facing() {
            Direction::North => 0,
            Direction::East => 1,
            Direction::West => 3,
            _ => 2,
        };
        let [low, high] = self.race.to_le_bytes();
        let place = [facing, u8::from(!self.shown), low, high, 0, 0, 0, 0];
        let [a, b] = outfit.look.to_le_bytes();
        let [c, d] = match outfit.look {
            0 => outfit.item.to_le_bytes(),
            _ => [outfit.addons, 0],
        };
        let [head, body, legs, feet] = outfit.colors;
        let figure = [a, b, c, d, head, body, legs, feet];
        let [a, b] = outfit.mount.to_le_bytes();
        let [head, body, legs, feet] = outfit.mount_colors;
        let mount = [a, b, 0, 0, head, body, legs, feet];
        let has_figure = outfit.look != 0 || outfit.item != 0;
        [
            (Self::PLACE, Some(i64::from_le_bytes(place))),
            (
                Self::FIGURE,
                has_figure.then_some(i64::from_le_bytes(figure)),
            ),
            (
                Self::MOUNT,
                (outfit.mount != 0).then_some(i64::from_le_bytes(mount)),
            ),
        ]
    }

    /// Puts it on an item, in the place of what was there.
    pub fn write(&self, attributes: &mut Attributes) {
        for (name, number) in self.numbers() {
            match number {
                Some(number) => attributes.set(name, Attribute::Number(number)),
                None => drop(attributes.remove(name)),
            }
        }
    }

    /// Whether nothing is seen on it.
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.outfit.look == 0 && self.outfit.item == 0 && self.outfit.mount == 0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_item_gives_back_what_was_put_on_it() {
        let mut attributes = Attributes::default();
        assert_eq!(Stand::read(&attributes), None);
        let mut stand = Stand {
            outfit: Outfit {
                look: 128,
                colors: [1, 2, 3, 255],
                addons: 3,
                mount: 65_535,
                mount_colors: [255, 6, 7, 8],
                item: 0,
            },
            race: 65_000,
            direction: Direction::West,
            shown: false,
        };
        stand.write(&mut attributes);
        assert_eq!(Stand::read(&attributes), Some(stand));
        stand.outfit = Outfit {
            item: 39_003,
            ..Outfit::default()
        };
        stand.write(&mut attributes);
        assert_eq!(Stand::read(&attributes), Some(stand));
        stand.outfit = Outfit::default();
        stand.write(&mut attributes);
        assert!(Stand::read(&attributes).is_some_and(|it| it.is_empty()));
    }
}
