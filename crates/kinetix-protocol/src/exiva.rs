// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Who may find a player with a spell, chosen by the player itself.

use crate::wire::{Reader, WireError, Writer};

/// Whom a player lets find it, and the names that come to its lists and leave
/// them. Both sides say it with the same layout.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ExivaView {
    pub everyone: bool,
    pub guild: bool,
    pub party: bool,
    pub friends: bool,
    pub listed_players: bool,
    pub listed_guilds: bool,
    pub players_added: Vec<String>,
    pub players_removed: Vec<String>,
    pub guilds_added: Vec<String>,
    pub guilds_removed: Vec<String>,
}

impl ExivaView {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        fn flag(reader: &mut Reader<'_>) -> Result<bool, WireError> {
            Ok(reader.u8()? != 0)
        }
        fn names(reader: &mut Reader<'_>) -> Result<Vec<String>, WireError> {
            let count = reader.u16()?;
            (0..count).map(|_| reader.text()).collect()
        }
        Ok(Self {
            everyone: flag(reader)?,
            guild: flag(reader)?,
            party: flag(reader)?,
            friends: flag(reader)?,
            listed_players: flag(reader)?,
            listed_guilds: flag(reader)?,
            players_added: names(reader)?,
            players_removed: names(reader)?,
            guilds_added: names(reader)?,
            guilds_removed: names(reader)?,
        })
    }
}

pub fn exiva_options(writer: &mut Writer, view: &ExivaView) {
    writer.u8(0xCA).bool(view.everyone).bool(view.guild);
    writer.bool(view.party).bool(view.friends);
    writer.bool(view.listed_players).bool(view.listed_guilds);
    for names in [
        &view.players_added,
        &view.players_removed,
        &view.guilds_added,
        &view.guilds_removed,
    ] {
        let count = u16::try_from(names.len()).unwrap_or(u16::MAX);
        writer.u16(count);
        for name in names.iter().take(count.into()) {
            writer.text(name);
        }
    }
}

/// Tells a player that someone could not find it.
pub fn exiva_suppressed(writer: &mut Writer) {
    writer.u8(0xC9);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_sides_say_it_the_same_way() {
        let view = ExivaView {
            guild: true,
            listed_players: true,
            players_added: vec!["Ana".into(), "Bob".into()],
            guilds_removed: vec!["Red".into()],
            ..ExivaView::default()
        };
        let mut writer = Writer::default();
        exiva_options(&mut writer, &view);
        let bytes = writer.into_bytes();
        assert_eq!(bytes[..9], [0xCA, 0, 1, 0, 0, 1, 0, 2, 0]);
        let mut reader = Reader::new(&bytes[1..]);
        assert_eq!(ExivaView::read(&mut reader), Ok(view));
        assert!(reader.rest().is_empty());
    }
}
