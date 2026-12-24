// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The list of friends, which the client calls VIP or buddies.

use crate::wire::{Reader, WireError, Writer};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FriendRequest {
    Add(String),
    Remove(u32),
    Describe {
        character: u32,
        description: String,
        icon: u32,
        notify: bool,
        groups: Vec<u8>,
    },
    AddGroup(String),
    RenameGroup(u8, String),
    RemoveGroup(u8),
}

impl FriendRequest {
    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match opcode {
            0xDC => Self::Add(reader.text()?),
            0xDD => Self::Remove(reader.u32()?),
            0xDE => Self::Describe {
                character: reader.u32()?,
                description: reader.text()?,
                icon: reader.u32()?,
                notify: reader.u8()? != 0,
                groups: {
                    let count = reader.u8()?;
                    let groups = (0..count).map(|_| reader.u8());
                    groups.collect::<Result<_, _>>()?
                },
            },
            _ => match reader.u8()? {
                1 => Self::AddGroup(reader.text()?),
                2 => Self::RenameGroup(reader.u8()?, reader.text()?),
                3 => Self::RemoveGroup(reader.u8()?),
                _ => return Err(WireError::InvalidValue),
            },
        })
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FriendView<'a> {
    pub character: u32,
    pub name: &'a str,
    pub description: &'a str,
    pub icon: u8,
    pub notify: bool,
    pub is_here: bool,
}

pub fn friend(writer: &mut Writer, friend: FriendView<'_>, groups: impl IntoIterator<Item = u8>) {
    writer.u8(0xD2).u32(friend.character);
    writer.text(friend.name).text(friend.description);
    writer.u32(friend.icon.into()).bool(friend.notify);
    writer.bool(friend.is_here);
    let groups: Vec<u8> = groups.into_iter().collect();
    writer.u8(u8::try_from(groups.len()).unwrap_or(u8::MAX));
    for group in groups.into_iter().take(u8::MAX.into()) {
        writer.u8(group);
    }
}

/// A friend came into the world or left it.
pub fn friend_moved(writer: &mut Writer, character: u32, is_here: bool) {
    writer.u8(0xD3).u32(character).bool(is_here);
}

/// Number, name and whether the player made it; then how many it may add.
pub fn friend_groups(writer: &mut Writer, groups: &[(u8, &str, bool)], free: u8) {
    let count = u8::try_from(groups.len()).unwrap_or(u8::MAX);
    writer.u8(0xD4).u8(count);
    for &(number, name, own) in groups.iter().take(count.into()) {
        writer.u8(number).text(name).bool(own);
    }
    writer.u8(free);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layouts read from the 15.40 client (`EDITBUDDY` and `BUDDYDATA`).
    #[test]
    fn friends_have_the_exact_bytes() {
        let bytes = [7, 0, 0, 0, 1, 0, b'x', 3, 0, 0, 0, 1, 2, 1, 4];
        let expected = FriendRequest::Describe {
            character: 7,
            description: "x".into(),
            icon: 3,
            notify: true,
            groups: vec![1, 4],
        };
        let read = FriendRequest::read(0xDE, &mut Reader::new(&bytes));
        assert_eq!(read, Ok(expected));

        let mut writer = Writer::default();
        let view = FriendView {
            character: 7,
            name: "A",
            description: "x",
            icon: 3,
            notify: false,
            is_here: true,
        };
        friend(&mut writer, view, [2]);
        friend_groups(&mut writer, &[(1, "E", false)], 5);
        friend_moved(&mut writer, 7, false);
        let expected = [
            &[
                0xD2, 7, 0, 0, 0, 1, 0, b'A', 1, 0, b'x', 3, 0, 0, 0, 0, 1, 1, 2,
            ][..],
            &[0xD4, 1, 1, 1, 0, b'E', 0, 5],
            &[0xD3, 7, 0, 0, 0, 0],
        ];
        assert_eq!(writer.into_bytes(), expected.concat());
    }
}
