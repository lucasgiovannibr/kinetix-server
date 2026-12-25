// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::borrow::Cow;

use crate::{MAX_FLOOR, Position};

/// A value attached to one particular item.
#[derive(Clone, Debug, PartialEq)]
pub enum Attribute {
    Flag(bool),
    Number(i64),
    Real(f64),
    Text(Box<str>),
}

/// What makes an item different from others of its type, such as a written
/// text or the time left. Few items have any, so it is kept out of the item.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Attributes {
    /// Sorted by name, so that equal contents compare equal.
    entries: Vec<(Cow<'static, str>, Attribute)>,
}

impl Attributes {
    pub const ACTION_ID: &'static str = "action_id";
    /// Where a teleport leads, as [`pack_position`](Self::pack_position) writes it.
    pub const DESTINATION: &'static str = "destination";
    /// Number of a door in its house.
    pub const DOOR: &'static str = "house_door";
    pub const DURATION: &'static str = "duration";
    /// Tells a part of the map that changed, such as an open door, from what
    /// players put there. It is the type the map has.
    pub const FIXTURE: &'static str = "fixture";
    /// Who lives in a lamp: the look is as
    /// [`pack_hireling_look`](Self::pack_hireling_look) writes it, and the
    /// jobs have one bit each.
    pub const HIRELING_NAME: &'static str = "hireling.name";
    pub const HIRELING_MALE: &'static str = "hireling.male";
    pub const HIRELING_LOOK: &'static str = "hireling.look";
    pub const HIRELING_JOBS: &'static str = "hireling.jobs";
    /// What each place for an imbuement holds, as
    /// [`pack_imbuement`](Self::pack_imbuement) writes it.
    pub const IMBUEMENTS: [&'static str; 3] = ["imbuement_1", "imbuement_2", "imbuement_3"];
    /// The character in a bed, and since which unix time.
    pub const SLEEPER: &'static str = "sleeper";
    pub const SLEEPING_SINCE: &'static str = "sleeping_since";
    /// When it was bought in the store. It stays with who bought it.
    pub const STORE_TIME: &'static str = "store_time";
    pub const TEXT: &'static str = "text";
    pub const TIER: &'static str = "tier";
    /// Tells one item of the map from all others, for scripts.
    pub const UNIQUE_ID: &'static str = "unique_id";

    /// Unix time, and the name, of who wrote the text.
    pub const WRITTEN_AT: &'static str = "written_at";
    pub const WRITTEN_BY: &'static str = "written_by";

    /// Adds a value, replacing one with the same name.
    pub fn set(&mut self, name: impl Into<Cow<'static, str>>, value: Attribute) {
        let name = name.into();
        match self.entries.binary_search_by(|(known, _)| known.cmp(&name)) {
            Ok(index) => {
                if let Some(entry) = self.entries.get_mut(index) {
                    entry.1 = value;
                }
            }
            Err(index) => self.entries.insert(index, (name, value)),
        }
    }

    pub fn remove(&mut self, name: &str) -> Option<Attribute> {
        let index = self
            .entries
            .binary_search_by(|(known, _)| known.as_ref().cmp(name))
            .ok()?;
        Some(self.entries.remove(index).1)
    }

    /// The clothes of a hireling and their colors.
    #[must_use]
    pub const fn pack_hireling_look(look: u16, colors: [u8; 4]) -> i64 {
        let [low, high] = look.to_le_bytes();
        let [head, body, legs, feet] = colors;
        i64::from_le_bytes([head, body, legs, feet, low, high, 0, 0])
    }

    /// The other way of [`pack_hireling_look`](Self::pack_hireling_look).
    #[must_use]
    pub const fn unpack_hireling_look(packed: i64) -> (u16, [u8; 4]) {
        let [head, body, legs, feet, low, high, ..] = packed.to_le_bytes();
        (u16::from_le_bytes([low, high]), [head, body, legs, feet])
    }

    /// The number of an imbuement and the seconds it still lasts.
    #[must_use]
    pub const fn pack_imbuement(number: u16, seconds: u32) -> i64 {
        (number as i64) << 32 | seconds as i64
    }

    /// What is in a place for an imbuement.
    #[must_use]
    pub fn imbuement(&self, place: usize) -> Option<(u16, u32)> {
        let packed = self.number(Self::IMBUEMENTS.get(place)?)?;
        let seconds = u32::try_from(packed & 0xFFFF_FFFF).ok()?;
        let number = u16::try_from(packed >> 32).ok()?;
        (number > 0 && seconds > 0).then_some((number, seconds))
    }

    #[must_use]
    pub const fn pack_position(position: Position) -> i64 {
        (position.x as i64) << 24 | (position.y as i64) << 8 | position.z as i64
    }

    /// The position kept under a name, if it is a valid one.
    #[must_use]
    pub fn position(&self, name: &str) -> Option<Position> {
        let packed = self.number(name)?;
        let z = u8::try_from(packed & 0xFF)
            .ok()
            .filter(|&z| z <= MAX_FLOOR)?;
        Some(Position::new(
            u16::try_from(packed >> 24).ok()?,
            u16::try_from(packed >> 8 & 0xFFFF).ok()?,
            z,
        ))
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Attribute> {
        let index = self
            .entries
            .binary_search_by(|(known, _)| known.as_ref().cmp(name))
            .ok()?;
        self.entries.get(index).map(|(_, value)| value)
    }

    #[must_use]
    pub fn number(&self, name: &str) -> Option<i64> {
        match self.get(name) {
            Some(&Attribute::Number(number)) => Some(number),
            _ => None,
        }
    }

    #[must_use]
    pub fn text(&self, name: &str) -> Option<&str> {
        match self.get(name) {
            Some(Attribute::Text(text)) => Some(text),
            _ => None,
        }
    }

    /// Whether it is worth more than another one of its type.
    #[must_use]
    pub fn is_improved(&self) -> bool {
        let imbued = (0..Self::IMBUEMENTS.len()).any(|place| self.imbuement(place).is_some());
        self.number(Self::TIER).is_some_and(|tier| tier > 0) || imbued
    }

    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = (&str, &Attribute)> {
        self.entries
            .iter()
            .map(|(name, value)| (name.as_ref(), value))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_order_of_writing_does_not_matter() {
        let mut first = Attributes::default();
        first.set(Attributes::TIER, Attribute::Number(1));
        first.set(Attributes::ACTION_ID, Attribute::Number(7));
        let mut second = Attributes::default();
        second.set(Attributes::ACTION_ID, Attribute::Number(9));
        second.set(Attributes::TIER, Attribute::Number(1));
        assert_ne!(first, second);
        second.set(Attributes::ACTION_ID, Attribute::Number(7));
        assert_eq!(first, second);
        assert_eq!(first.number(Attributes::TIER), Some(1));
        assert_eq!(first.get(Attributes::TEXT), None);
        assert_eq!(first.remove(Attributes::TIER), Some(Attribute::Number(1)));
        assert_eq!(first.remove(Attributes::TIER), None);
    }

    #[test]
    fn positions_survive_packing() {
        let mut attributes = Attributes::default();
        for position in [Position::new(0, 0, 0), Position::new(65535, 1, 15)] {
            let packed = Attribute::Number(Attributes::pack_position(position));
            attributes.set(Attributes::DESTINATION, packed);
            assert_eq!(attributes.position(Attributes::DESTINATION), Some(position));
        }
        for wrong in [-1, i64::MAX, 16] {
            attributes.set(Attributes::DESTINATION, Attribute::Number(wrong));
            assert_eq!(attributes.position(Attributes::DESTINATION), None);
        }
    }
}
