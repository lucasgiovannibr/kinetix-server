// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::Position;
use thiserror::Error;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum WireError {
    #[error("the message ends too early")]
    Truncated,
    #[error("the message has an impossible value")]
    InvalidValue,
}

/// Reads values from a message received from a client.
#[derive(Clone, Debug)]
pub struct Reader<'a> {
    rest: &'a [u8],
}

impl<'a> Reader<'a> {
    #[must_use]
    pub fn new(bytes: &'a [u8]) -> Self {
        Self { rest: bytes }
    }

    /// Takes the next `N` bytes.
    ///
    /// # Errors
    /// Fails if there are fewer than `N` left.
    pub fn array<const N: usize>(&mut self) -> Result<[u8; N], WireError> {
        let (taken, rest) = self.rest.split_first_chunk().ok_or(WireError::Truncated)?;
        self.rest = rest;
        Ok(*taken)
    }

    /// # Errors
    /// Fails if the message is over.
    pub fn u8(&mut self) -> Result<u8, WireError> {
        self.array::<1>().map(|[byte]| byte)
    }

    /// # Errors
    /// Fails if fewer than 2 bytes are left.
    pub fn u16(&mut self) -> Result<u16, WireError> {
        self.array().map(u16::from_le_bytes)
    }

    /// # Errors
    /// Fails if fewer than 4 bytes are left.
    pub fn u32(&mut self) -> Result<u32, WireError> {
        self.array().map(u32::from_le_bytes)
    }

    /// # Errors
    /// Fails if fewer than 8 bytes are left.
    pub fn u64(&mut self) -> Result<u64, WireError> {
        self.array().map(u64::from_le_bytes)
    }

    /// Reads a length-prefixed Latin-1 text.
    ///
    /// # Errors
    /// Fails if the announced length goes past the end of the message.
    pub fn text(&mut self) -> Result<String, WireError> {
        let length = usize::from(self.u16()?);
        let (text, rest) = self
            .rest
            .split_at_checked(length)
            .ok_or(WireError::Truncated)?;
        self.rest = rest;
        Ok(text.iter().copied().map(char::from).collect())
    }

    #[must_use]
    pub fn rest(&self) -> &'a [u8] {
        self.rest
    }
}

/// Builds a message for a client.
#[derive(Clone, Debug, Default)]
pub struct Writer {
    bytes: Vec<u8>,
}

impl Writer {
    #[must_use]
    pub fn new(opcode: u8) -> Self {
        Self {
            bytes: vec![opcode],
        }
    }

    pub fn u8(&mut self, value: u8) -> &mut Self {
        self.bytes.push(value);
        self
    }

    pub fn u16(&mut self, value: u16) -> &mut Self {
        self.bytes.extend(value.to_le_bytes());
        self
    }

    pub fn i16(&mut self, value: i16) -> &mut Self {
        self.bytes.extend(value.to_le_bytes());
        self
    }

    pub fn u32(&mut self, value: u32) -> &mut Self {
        self.bytes.extend(value.to_le_bytes());
        self
    }

    pub fn u64(&mut self, value: u64) -> &mut Self {
        self.bytes.extend(value.to_le_bytes());
        self
    }

    pub fn bool(&mut self, value: bool) -> &mut Self {
        self.u8(u8::from(value))
    }

    pub fn position(&mut self, position: Position) -> &mut Self {
        self.u16(position.x).u16(position.y).u8(position.z)
    }

    /// Writes an amount in one, two or four bytes; the two highest bits of the
    /// first tell which.
    pub(crate) fn amount(&mut self, value: u32) -> &mut Self {
        const LARGEST: u32 = 0x3FFF_FFFF;
        let [_, _, high, low] = value.to_be_bytes();
        match value {
            0..0x40 => self.u8(low),
            0x40..0x4000 => self.u8(0x40 | high).u8(low),
            _ => {
                let bytes = (0x8000_0000 | value.min(LARGEST)).to_be_bytes();
                self.bytes.extend(bytes);
                self
            }
        }
    }

    /// Writes a decimal number given as an integer with `places` decimals, so
    /// that 857.36 is `(857_360, 3)`. The client subtracts the offset.
    pub fn decimal(&mut self, scaled: i32, places: u8) -> &mut Self {
        const OFFSET: u32 = 0x7FFF_FFFF;
        self.u8(places).u32(OFFSET.wrapping_add_signed(scaled))
    }

    /// Writes a length-prefixed Latin-1 text. Characters outside it become `?`
    /// and what does not fit the 16-bit length is cut.
    pub fn text(&mut self, text: &str) -> &mut Self {
        let length = u16::try_from(text.chars().count()).unwrap_or(u16::MAX);
        self.u16(length);
        let characters = text.chars().take(usize::from(length));
        self.bytes
            .extend(characters.map(|c| u8::try_from(c).unwrap_or(b'?')));
        self
    }

    pub(crate) fn len(&self) -> usize {
        self.bytes.len()
    }

    pub(crate) fn truncate(&mut self, length: usize) {
        self.bytes.truncate(length);
    }

    #[must_use]
    pub fn as_bytes(&self) -> &[u8] {
        &self.bytes
    }

    #[must_use]
    pub fn into_bytes(self) -> Vec<u8> {
        self.bytes
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_is_latin1_on_the_wire() {
        let mut writer = Writer::new(1);
        writer.text("Olá €");
        let bytes = writer.into_bytes();
        assert_eq!(bytes, [1, 5, 0, b'O', b'l', 0xE1, b' ', b'?']);
        assert_eq!(Reader::new(&bytes[1..]).text().unwrap(), "Olá ?");
    }

    #[test]
    fn decimals_are_shifted_to_stay_positive() {
        let mut writer = Writer::new(0);
        writer.decimal(0, 4).decimal(-4_795_010, 3);
        let bytes = writer.into_bytes();
        assert_eq!(bytes[1..6], [4, 0xFF, 0xFF, 0xFF, 0x7F]);
        let raw = u32::from_le_bytes(bytes[7..11].try_into().unwrap());
        assert_eq!(i64::from(raw) - i64::from(i32::MAX), -4_795_010);
    }

    #[test]
    fn a_false_length_is_an_error() {
        assert_eq!(
            Reader::new(&[0xFF, 0xFF, b'x']).text(),
            Err(WireError::Truncated)
        );
    }
}
