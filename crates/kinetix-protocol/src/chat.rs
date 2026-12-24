// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Messages about talking.

use kinetix_core::Position;

use crate::wire::Writer;

/// How a player hears someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Heard {
    Say(Position),
    Whisper(Position),
    Yell(Position),
    Private,
    Channel(u16),
    /// Who answers for a channel, in orange.
    Officer(u16),
    /// A notice in a channel, in red.
    Notice(u16),
    /// Orange letters over the tile, as creatures and things speak.
    Scene(Position),
    Growl(Position),
    Roar(Position),
    /// The words of a spell.
    Spell(Position),
    /// Who drinks a potion.
    Potion(Position),
    /// An NPC, in the window of the conversation.
    Npc(Position),
}

/// `statement` identifies what was said, for reports. It is never zero.
pub fn talk(
    writer: &mut Writer,
    statement: u32,
    speaker: &str,
    level: u16,
    heard: Heard,
    text: &str,
) {
    writer.u8(0xAA).u32(statement).text(speaker);
    // Whether the speaker plays on a trial.
    // ASSUMED(15.40): Canary's reading of a flag the client only stores.
    writer.bool(false).u16(level);
    match heard {
        Heard::Say(from) => writer.u8(1).position(from),
        Heard::Whisper(from) => writer.u8(2).position(from),
        Heard::Yell(from) => writer.u8(3).position(from),
        Heard::Private => writer.u8(4),
        Heard::Channel(channel) => writer.u8(7).u16(channel),
        Heard::Officer(channel) => writer.u8(8).u16(channel),
        Heard::Notice(channel) => writer.u8(14).u16(channel),
        Heard::Scene(from) | Heard::Growl(from) => writer.u8(36).position(from),
        Heard::Roar(from) => writer.u8(37).position(from),
        Heard::Spell(from) => writer.u8(9).position(from),
        Heard::Npc(from) => writer.u8(10).position(from),
        Heard::Potion(from) => writer.u8(52).position(from),
    };
    writer.text(text);
}

pub fn channels<'a>(writer: &mut Writer, channels: impl ExactSizeIterator<Item = (u16, &'a str)>) {
    let count = u8::try_from(channels.len()).unwrap_or(u8::MAX);
    writer.u8(0xAB).u8(count);
    for (number, name) in channels.take(usize::from(count)) {
        writer.u16(number).text(name);
    }
}

pub fn channel_opened(writer: &mut Writer, number: u16, name: &str) {
    // Members and guests, listed only in private channels.
    writer.u8(0xAC).u16(number).text(name).u16(0).u16(0);
}

/// The channel of the player itself, with who may come to it.
pub fn own_channel_opened<'a>(
    writer: &mut Writer,
    number: u16,
    name: &str,
    present: &[&str],
    guests: impl ExactSizeIterator<Item = &'a str>,
) {
    writer.u8(0xB2).u16(number).text(name);
    let count = u16::try_from(present.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for name in present.iter().take(count.into()) {
        writer.text(name);
    }
    let count = u16::try_from(guests.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for name in guests.take(count.into()) {
        writer.text(name);
    }
}

/// Someone came to a channel of a player, or left it.
pub fn channel_news(writer: &mut Writer, number: u16, who: &str, news: u8) {
    writer.u8(0xF3).u16(number).text(who).u8(news);
}

pub fn private_opened(writer: &mut Writer, name: &str) {
    writer.u8(0xAD).text(name);
}

/// Where and how the client shows a message.
/// The numbers are those of the 15.40 client (`CHATMESSAGE_MODE`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Message {
    Login = 17,
    Administrator = 18,
    Event = 19,
    Highlight = 20,
    /// A white line at the bottom of the screen: something was not possible,
    /// or a short answer.
    Failure = 21,
    Look = 22,
    Status = 30,
    Loot = 31,
    Trade = 32,
    Guild = 33,
    /// Who joins, leaves or leads a party.
    PartyNews = 34,
    Party = 35,
    Report = 38,
    Hotkey = 39,
    Market = 42,
    Achievement = 44,
    Attention = 48,
    /// The creature and the boss of the day.
    News = 49,
    Training = 50,
}

pub const GUILD_CHANNEL: u16 = 0;
pub const PARTY_CHANNEL: u16 = 1;

/// Opens the window where the message of the guild is written.
pub fn motto_editor(writer: &mut Writer, text: &str) {
    writer.u8(0xAE).text(text);
}

/// Takes a channel away from the client.
pub fn channel_closed(writer: &mut Writer, number: u16) {
    writer.u8(0xB3).u16(number);
}

pub fn message(writer: &mut Writer, kind: Message, text: &str) {
    writer.u8(0xB4).u8(kind as u8);
    // The channel it also appears in.
    match kind {
        Message::Guild => writer.u16(GUILD_CHANNEL),
        Message::Party | Message::PartyNews => writer.u16(PARTY_CHANNEL),
        _ => writer,
    };
    writer.text(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layout read from the 15.40 client (`TALK`).
    #[test]
    fn talk_has_the_exact_bytes() {
        let bytes = |heard| {
            let mut writer = Writer::default();
            talk(&mut writer, 9, "Ana", 8, heard, "hi");
            writer.into_bytes()
        };
        let start = [0xAA, 9, 0, 0, 0, 3, 0, b'A', b'n', b'a', 0, 8, 0];
        let end = [2, 0, b'h', b'i'];
        for (heard, middle) in [
            (Heard::Say(Position::new(1, 2, 7)), &[1, 1, 0, 2, 0, 7][..]),
            (Heard::Private, &[4]),
            (Heard::Channel(3), &[7, 3, 0]),
            (Heard::Scene(Position::new(1, 2, 7)), &[36, 1, 0, 2, 0, 7]),
        ] {
            assert_eq!(bytes(heard), [&start[..], middle, &end[..]].concat());
        }
    }
}
