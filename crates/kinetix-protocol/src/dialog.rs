// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Windows that ask something: a text, a list to choose from and buttons.

use crate::wire::{Reader, WireError, Writer};

/// A window to show. What is numbered is told back by its number.
#[derive(Clone, Copy, Debug)]
pub struct Dialog<'a> {
    pub number: u32,
    pub title: &'a str,
    pub text: &'a str,
    /// With what is written on each. The keys to accept and to leave press
    /// the first and the last one.
    pub buttons: &'a [(u8, &'a str)],
    pub choices: &'a [(u8, String)],
}

/// What a player pressed, with the choice that was marked.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DialogAnswer {
    pub number: u32,
    pub button: u8,
    pub choice: u8,
}

impl DialogAnswer {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(Self {
            number: reader.u32()?,
            button: reader.u8()?,
            choice: reader.u8()?,
        })
    }

    /// As it came, for the scripts, which have windows of their own.
    #[must_use]
    pub fn bytes(self) -> [u8; 6] {
        let [a, b, c, d] = self.number.to_le_bytes();
        [a, b, c, d, self.button, self.choice]
    }
}

pub fn dialog(writer: &mut Writer, dialog: &Dialog<'_>) {
    let count = |count: usize| u8::try_from(count).unwrap_or(u8::MAX);
    let most = usize::from(u8::MAX);
    writer.u8(0xFA).u32(dialog.number);
    writer.text(dialog.title).text(dialog.text);
    writer.u8(count(dialog.buttons.len()));
    for &(number, text) in dialog.buttons.iter().take(most) {
        writer.text(text).u8(number);
    }
    writer.u8(count(dialog.choices.len()));
    for (number, text) in dialog.choices.iter().take(most) {
        writer.text(text).u8(*number);
    }
    let key = |button: Option<&(u8, &str)>| button.map_or(u8::MAX, |&(number, _)| number);
    writer.u8(key(dialog.buttons.last()));
    writer.u8(key(dialog.buttons.first()));
    // Whether it comes before other windows.
    writer.u8(0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClientMessage;

    #[test]
    fn a_window_asks_and_is_answered() {
        let mut writer = Writer::default();
        let asked = Dialog {
            number: 7,
            title: "T",
            text: "M",
            buttons: &[(1, "A"), (2, "B")],
            choices: &[(5, "C".into())],
        };
        dialog(&mut writer, &asked);
        let expected = [
            0xFA, 7, 0, 0, 0, 1, 0, b'T', 1, 0, b'M', 2, 1, 0, b'A', 1, 1, 0, b'B', 2, 1, 1, 0,
            b'C', 5, 2, 1, 0,
        ];
        assert_eq!(writer.as_bytes(), expected);
        let answer = [7, 0, 0, 0, 1, 5];
        let bytes = [&[0xF9][..], &answer].concat();
        let ClientMessage::Dialog(read) = ClientMessage::parse(&bytes).unwrap() else {
            panic!("not an answer");
        };
        assert_eq!((read.number, read.button, read.choice), (7, 1, 5));
        assert_eq!(read.bytes(), answer);
    }
}
