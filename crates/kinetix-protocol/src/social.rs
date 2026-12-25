// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The Social window: friendships between accounts.

use kinetix_core::Outfit;

use crate::wire::{Reader, WireError, Writer};

/// What the client asks. Groups of friends have numbers; 0 is everyone else.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocialRequest {
    Friends,
    Invitations,
    Blocked,
    Badges,
    Rules,
    Invite(u32),
    Accept(u32, u8),
    Decline(u32),
    Cancel(u32),
    Block(u32),
    Unblock(u32),
    Unfriend(u32),
    Regroup(u32, u8),
    /// The account of the character with this name.
    Search(String),
    ShowBadge(u32, bool),
    ShowTitle(u8),
    /// Whether a group sees the characters, the account and what they wear.
    SetRule(u8, [bool; 3]),
}

impl SocialRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => Self::Friends,
            1 => Self::Invitations,
            2 => Self::Blocked,
            3 => Self::Invite(reader.u32()?),
            4 => Self::Accept(reader.u32()?, reader.u8()?),
            5 => Self::Decline(reader.u32()?),
            6 => Self::Cancel(reader.u32()?),
            7 => Self::Block(reader.u32()?),
            8 => Self::Unblock(reader.u32()?),
            9 => Self::Unfriend(reader.u32()?),
            10 => Self::Regroup(reader.u32()?, reader.u8()?),
            11 => Self::Search(reader.text()?),
            12 => Self::Badges,
            13 => Self::ShowBadge(reader.u32()?, reader.u8()? != 0),
            14 => Self::ShowTitle(reader.u8()?),
            15 => Self::Rules,
            16 => Self::SetRule(
                reader.u8()?,
                [reader.u8()? != 0, reader.u8()? != 0, reader.u8()? != 0],
            ),
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// A character as the window shows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MemberView<'a> {
    pub character: u32,
    pub name: &'a str,
    pub title: &'a str,
    pub vocation: String,
    pub world: &'a str,
    pub level: u16,
    pub outfit: Outfit,
    pub is_main: bool,
    pub is_here: bool,
}

fn begin(writer: &mut Writer, kind: u8) -> &mut Writer {
    writer.u8(0x74).u8(kind)
}

/// Writes a list with its length in two bytes.
fn list<T>(writer: &mut Writer, items: &[T], write: impl Fn(&mut Writer, &T)) {
    let count = u16::try_from(items.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for item in items.iter().take(count.into()) {
        write(writer, item);
    }
}

/// The same in one byte.
fn short_list<T>(writer: &mut Writer, items: &[T], write: impl Fn(&mut Writer, &T)) {
    let count = u8::try_from(items.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for item in items.iter().take(count.into()) {
        write(writer, item);
    }
}

/// Why something could not be done.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SocialProblem<'a> {
    NoMainCharacter,
    Other(&'a str),
    NobodyFound,
}

pub fn social_problem(writer: &mut Writer, problem: SocialProblem<'_>) {
    begin(writer, 0);
    match problem {
        SocialProblem::NoMainCharacter => writer.u8(0),
        SocialProblem::Other(text) => writer.u8(1).text(text),
        SocialProblem::NobodyFound => writer.u8(2),
    };
}

/// Another account sent an invitation, or accepted one.
pub fn social_notice(writer: &mut Writer, is_accepted: bool) {
    begin(writer, if is_accepted { 7 } else { 1 });
}

/// Account, character, group and since when.
pub fn social_friends(writer: &mut Writer, friends: &[(u32, MemberView<'_>, u8, u32)]) {
    begin(writer, 2);
    list(writer, friends, |writer, (account, main, group, since)| {
        writer.u32(*account).u32(main.character);
        writer.text(main.name).text(main.title);
        writer.text(&main.vocation).text(main.world).u16(main.level);
        writer.figure(main.outfit);
        // ASSUMED(15.40): the client keeps this number without a name.
        writer.u8(*group).u32(*since);
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InvitationView<'a> {
    pub is_received: bool,
    pub account: u32,
    pub name: &'a str,
    /// The character that sent it.
    pub by: &'a str,
    pub at: u32,
}

pub fn social_invitations(writer: &mut Writer, invitations: &[InvitationView<'_>]) {
    begin(writer, 3);
    list(writer, invitations, |writer, it| {
        writer.bool(it.is_received).u32(it.account);
        // After the name comes the title of the character.
        writer.text(it.name).text("").text(it.by).u32(it.at);
    });
}

/// Account, main character and since when.
pub fn social_blocked(writer: &mut Writer, blocked: &[(u32, String, u32)]) {
    begin(writer, 4);
    list(writer, blocked, |writer, (account, name, at)| {
        writer.u32(*account).text(name).u32(*at);
    });
}

/// What is told about an account that lets itself be seen.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AccountView<'a> {
    pub is_here: bool,
    pub last_login: u32,
    pub is_premium: bool,
    pub loyalty: &'a str,
    pub badges: Vec<(u32, &'a str)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundAccount<'a> {
    pub account: u32,
    /// A friend already, or invited by one of them.
    pub is_known: bool,
    pub is_blocked: bool,
    pub about: Option<AccountView<'a>>,
    pub members: Vec<MemberView<'a>>,
}

pub fn social_found(writer: &mut Writer, found: &FoundAccount<'_>) {
    begin(writer, 5);
    writer.u32(found.account);
    writer.bool(found.is_known).bool(found.is_blocked);
    writer.bool(found.about.is_some());
    if let Some(about) = &found.about {
        writer.bool(about.is_here).u32(about.last_login);
        writer.bool(about.is_premium).text(about.loyalty);
        short_list(writer, &about.badges, |writer, (id, name)| {
            writer.u32(*id).text(name);
        });
    }
    short_list(writer, &found.members, |writer, member| {
        writer.u32(member.character).text(member.name);
        writer.bool(member.is_main).text(member.title);
        writer.text(&member.vocation).text(member.world);
        writer.u16(member.level).bool(member.is_here);
        writer.figure(member.outfit);
    });
}

/// Number, name, what earns it, whether it is owned and whether it is shown.
pub fn social_badges(writer: &mut Writer, badges: &[(u32, &str, String, bool, bool)]) {
    begin(writer, 6);
    short_list(writer, badges, |writer, (id, name, about, owned, shown)| {
        writer.u32(*id).text(name).text(about);
        writer.bool(*owned).bool(*shown);
    });
}

/// What each group sees: everyone else first, close friends last.
pub fn social_rules(writer: &mut Writer, rules: [[bool; 3]; 4]) {
    begin(writer, 8);
    // The window lists the closest ones first.
    let rules: Vec<_> = (0_u8..).zip(rules).collect();
    let rules: Vec<_> = rules.into_iter().rev().collect();
    short_list(writer, &rules, |writer, (group, rule)| {
        writer.u8(*group);
        for shown in rule {
            writer.bool(*shown);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layouts read from the 15.40 client (`FRIENDSYSTEMACTION`).
    #[test]
    fn requests_are_read_as_the_client_writes_them() {
        let read = |bytes: &[u8]| SocialRequest::read(&mut Reader::new(bytes));
        assert_eq!(read(&[4, 7, 0, 0, 0, 3]), Ok(SocialRequest::Accept(7, 3)));
        assert_eq!(read(&[9, 7, 0, 0, 0]), Ok(SocialRequest::Unfriend(7)));
        let search = SocialRequest::Search("Bob".into());
        assert_eq!(read(&[11, 3, 0, b'B', b'o', b'b']), Ok(search));
        let hide = SocialRequest::ShowBadge(5, false);
        assert_eq!(read(&[13, 5, 0, 0, 0, 0]), Ok(hide));
        let rule = SocialRequest::SetRule(2, [true, false, true]);
        assert_eq!(read(&[16, 2, 1, 0, 1]), Ok(rule));
        assert_eq!(read(&[17]), Err(WireError::InvalidValue));
        assert!(read(&[3, 1]).is_err());
    }

    /// Layouts read from the 15.40 client (`FRIENDSYSTEMDATA`).
    #[test]
    fn what_is_shown_has_the_exact_bytes() {
        let member = MemberView {
            character: 9,
            name: "A",
            title: "",
            vocation: "K".into(),
            world: "W",
            level: 8,
            outfit: Outfit {
                look: 130,
                colors: [1, 2, 3, 4],
                addons: 3,
                ..Outfit::default()
            },
            is_main: true,
            is_here: false,
        };
        let figure = [130, 0, 1, 2, 3, 4, 3];
        let friends = [(7, member.clone(), 2, 5)];
        let expected = [
            &[0x74, 2, 1, 0, 7, 0, 0, 0, 9, 0, 0, 0, 1, 0, b'A', 0, 0][..],
            &[1, 0, b'K', 1, 0, b'W', 8, 0],
            &figure,
            &[2, 5, 0, 0, 0],
        ];
        assert_eq!(
            written(|writer| social_friends(writer, &friends)),
            expected.concat()
        );

        let mut found = FoundAccount {
            account: 7,
            is_known: true,
            is_blocked: false,
            about: None,
            members: vec![member],
        };
        let members = [
            &[1, 9, 0, 0, 0, 1, 0, b'A', 1, 0, 0, 1, 0, b'K', 1, 0, b'W'][..],
            &[8, 0, 0],
            &figure,
        ]
        .concat();
        let expected = [&[0x74, 5, 7, 0, 0, 0, 1, 0, 0][..], &members].concat();
        assert_eq!(written(|writer| social_found(writer, &found)), expected);
        found.about = Some(AccountView {
            is_here: true,
            last_login: 5,
            is_premium: true,
            loyalty: "S",
            badges: vec![(2, "V")],
        });
        let expected = [
            &[0x74, 5, 7, 0, 0, 0, 1, 0, 1, 1, 5, 0, 0, 0, 1, 1, 0, b'S'][..],
            &[1, 2, 0, 0, 0, 1, 0, b'V'],
            &members,
        ];
        assert_eq!(
            written(|writer| social_found(writer, &found)),
            expected.concat()
        );

        let invitation = InvitationView {
            is_received: true,
            account: 7,
            name: "A",
            by: "B",
            at: 5,
        };
        let expected = [
            &[0x74, 3, 1, 0, 1, 7, 0, 0, 0, 1, 0, b'A', 0, 0][..],
            &[1, 0, b'B', 5, 0, 0, 0],
        ];
        assert_eq!(
            written(|writer| social_invitations(writer, &[invitation])),
            expected.concat()
        );
        let rules = [[false; 3], [true, false, true], [true; 3], [true; 3]];
        assert_eq!(
            written(|writer| social_rules(writer, rules)),
            [0x74, 8, 4, 3, 1, 1, 1, 2, 1, 1, 1, 1, 1, 0, 1, 0, 0, 0, 0]
        );
        assert_eq!(
            written(|writer| {
                social_problem(writer, SocialProblem::Other("x"));
                social_problem(writer, SocialProblem::NobodyFound);
                social_notice(writer, false);
                social_notice(writer, true);
                social_blocked(writer, &[(7, "A".into(), 5)]);
                social_badges(writer, &[(1, "F", "o".into(), true, false)]);
            }),
            [
                &[0x74, 0, 1, 1, 0, b'x', 0x74, 0, 2, 0x74, 1, 0x74, 7][..],
                &[0x74, 4, 1, 0, 7, 0, 0, 0, 1, 0, b'A', 5, 0, 0, 0],
                &[0x74, 6, 1, 1, 0, 0, 0, 1, 0, b'F', 1, 0, b'o', 1, 0],
            ]
            .concat()
        );
    }
}
