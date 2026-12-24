// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players tell the staff about: mistakes of the game and other players.

use kinetix_core::Position;

use crate::{
    handling::{Target, target},
    wire::{Reader, WireError, Writer},
};

/// What a mistake of the game is about.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Flaw {
    Map(Position),
    Typo { wrong: String, right: String },
    Technical,
    Other,
}

/// What a player is accused of having done, and how to find it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offence {
    Name,
    /// With the number the statement was told with.
    Statement(u32),
    Bot,
    /// With the number of the hireling.
    HirelingName(u32),
    /// With the number of the text, from its window or from [`text_to_report`].
    Text(u32),
}

impl Offence {
    /// As the client numbers them.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Name => 0,
            Self::Statement(_) => 1,
            Self::Bot => 2,
            Self::HirelingName(_) => 3,
            Self::Text(_) => 4,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ReportRequest {
    Flaw {
        about: Flaw,
        comment: String,
    },
    /// Wants the text of an item, to report it.
    AskText(Target),
    Player {
        offence: Offence,
        reason: u8,
        name: String,
        comment: String,
        translation: String,
    },
}

impl ReportRequest {
    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        match opcode {
            0x9D => Ok(Self::AskText(target(reader)?)),
            0xE6 => {
                let category = reader.u8()?;
                let comment = reader.text()?;
                let about = match category {
                    0 => Flaw::Map(Position::new(reader.u16()?, reader.u16()?, reader.u8()?)),
                    1 => Flaw::Typo {
                        wrong: reader.text()?,
                        right: reader.text()?,
                    },
                    2 => Flaw::Technical,
                    3 => Flaw::Other,
                    _ => return Err(WireError::InvalidValue),
                };
                Ok(Self::Flaw { about, comment })
            }
            _ => {
                let (kind, reason) = (reader.u8()?, reader.u8()?);
                let (name, comment) = (reader.text()?, reader.text()?);
                let translation = match kind {
                    2 => String::new(),
                    _ => reader.text()?,
                };
                let offence = match kind {
                    0 => Offence::Name,
                    1 => Offence::Statement(reader.u32()?),
                    2 => Offence::Bot,
                    3 => Offence::HirelingName(reader.u32()?),
                    4 => Offence::Text(reader.u32()?),
                    _ => return Err(WireError::InvalidValue),
                };
                Ok(Self::Player {
                    offence,
                    reason,
                    name,
                    comment,
                    translation,
                })
            }
        }
    }
}

/// What is written on an item, with a number to report it by.
pub fn text_to_report(writer: &mut Writer, number: u32, text: &str, author: &str) {
    writer.u8(0x81).u32(number).text(text).text(author);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ClientMessage;

    fn parse(bytes: &[u8]) -> ReportRequest {
        match ClientMessage::parse(bytes).unwrap() {
            ClientMessage::Report(request) => request,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn reads_what_players_report() {
        assert_eq!(
            parse(&[0xE6, 0, 1, 0, b'a', 0xE8, 3, 0xE9, 3, 7]),
            ReportRequest::Flaw {
                about: Flaw::Map(Position::new(1000, 1001, 7)),
                comment: "a".into(),
            }
        );
        assert_eq!(
            parse(&[0xE6, 1, 0, 0, 1, 0, b'x', 1, 0, b'y']),
            ReportRequest::Flaw {
                about: Flaw::Typo {
                    wrong: "x".into(),
                    right: "y".into(),
                },
                comment: String::new(),
            }
        );
        let said = [0xF2, 1, 5, 1, 0, b'A', 0, 0, 1, 0, b't', 9, 0, 0, 0];
        let ReportRequest::Player {
            offence,
            reason: 5,
            name,
            translation,
            ..
        } = parse(&said)
        else {
            panic!("a player")
        };
        assert_eq!((name.as_str(), translation.as_str()), ("A", "t"));
        assert_eq!(offence, Offence::Statement(9));
        // Without a translation, only for bots.
        let ReportRequest::Player { offence, .. } = parse(&[0xF2, 2, 0, 0, 0, 0, 0]) else {
            panic!("a player")
        };
        assert_eq!(offence, Offence::Bot);
        assert!(ClientMessage::parse(&said[..12]).is_err());
        assert!(ClientMessage::parse(&[0xE6, 9, 0, 0]).is_err());
    }
}
