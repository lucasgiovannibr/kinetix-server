// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The team finder.

use crate::wire::{Reader, WireError, Writer};

/// What a team is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Goal {
    Boss(u16),
    Hunt(u16, u16),
    Quest(u16),
    Other,
}

/// What a team asks for. `places` is how many are free in what the client
/// sends and in the team of the player, and how many are taken in the list.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamTerms {
    pub levels: (u16, u16),
    pub vocations: u8,
    pub size: u16,
    pub places: u16,
    /// Unix time; zero for at once.
    pub starts: u32,
    pub goal: Goal,
}

/// What a leader does with its own team.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LeaderRequest {
    Show,
    Unlist,
    /// The character and its new status, by the number of the client.
    Judge(u32, u8),
    List(TeamTerms, bool),
}

/// What a player does with the teams of others, by their leaders.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MemberRequest {
    Show,
    Join(u32),
    Leave(u32),
}

impl LeaderRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => Self::Show,
            1 => Self::Unlist,
            2 => Self::Judge(reader.u32()?, reader.u8()?),
            3 => {
                let levels = (reader.u16()?, reader.u16()?);
                let vocations = reader.u8()?;
                let (size, places) = (reader.u16()?, reader.u16()?);
                let with_party = reader.u8()? != 0;
                let starts = reader.u32()?;
                let goal = match reader.u8()? {
                    1 => Goal::Boss(reader.u16()?),
                    2 => Goal::Hunt(reader.u16()?, reader.u16()?),
                    3 => Goal::Quest(reader.u16()?),
                    4 => Goal::Other,
                    _ => return Err(WireError::InvalidValue),
                };
                let terms = TeamTerms {
                    levels,
                    vocations,
                    size,
                    places,
                    starts,
                    goal,
                };
                Self::List(terms, with_party)
            }
            _ => return Err(WireError::InvalidValue),
        })
    }
}

impl MemberRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => Self::Show,
            1 => Self::Join(reader.u32()?),
            2 => Self::Leave(reader.u32()?),
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// Someone in the team of the player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamMemberView<'a> {
    pub character: u32,
    pub name: &'a str,
    pub level: u16,
    /// As the client numbers them.
    pub vocation: u8,
    pub status: u8,
}

/// A team of the list, with where the player stands in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamView<'a> {
    pub leader: u32,
    pub name: &'a str,
    pub terms: TeamTerms,
    pub status: u8,
}

fn write_terms(writer: &mut Writer, terms: &TeamTerms) {
    writer.u16(terms.levels.0).u16(terms.levels.1);
    writer.u8(terms.vocations);
    writer.u16(terms.size).u16(terms.places).u32(terms.starts);
    match terms.goal {
        Goal::Boss(boss) => writer.u8(1).u16(boss),
        Goal::Hunt(kind, place) => writer.u8(2).u16(kind).u16(place),
        Goal::Quest(quest) => writer.u8(3).u16(quest),
        Goal::Other => writer.u8(4),
    };
}

/// The team the player lists, or that there is none.
pub fn own_team(writer: &mut Writer, team: Option<(&TeamTerms, &[TeamMemberView<'_>])>) {
    writer.u8(0x2C).bool(team.is_none());
    let Some((terms, members)) = team else {
        return;
    };
    write_terms(writer, terms);
    let count = u16::try_from(members.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for member in members.iter().take(count.into()) {
        writer.u32(member.character).text(member.name);
        writer.u16(member.level).u8(member.vocation);
        writer.u8(member.status);
    }
}

/// The list of teams; none if the player asked for it too often.
pub fn teams(writer: &mut Writer, teams: Option<&[TeamView<'_>]>) {
    writer.u8(0x2D).bool(teams.is_none());
    let Some(teams) = teams else {
        return;
    };
    let count = u16::try_from(teams.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for team in teams.iter().take(count.into()) {
        writer.u32(team.leader).text(team.name);
        write_terms(writer, &team.terms);
        writer.u8(team.status);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    const TERMS: TeamTerms = TeamTerms {
        levels: (8, 258),
        vocations: 6,
        size: 5,
        places: 3,
        starts: 9,
        goal: Goal::Hunt(1, 2),
    };

    fn leader(bytes: &[u8]) -> Result<LeaderRequest, WireError> {
        LeaderRequest::read(&mut Reader::new(bytes))
    }

    /// Layouts read from the 15.40 client.
    #[test]
    fn requests_have_the_exact_bytes() {
        assert_eq!(leader(&[0]), Ok(LeaderRequest::Show));
        assert_eq!(leader(&[1]), Ok(LeaderRequest::Unlist));
        assert_eq!(leader(&[2, 7, 0, 0, 0, 3]), Ok(LeaderRequest::Judge(7, 3)));
        let list = [3, 8, 0, 2, 1, 6, 5, 0, 3, 0, 1, 9, 0, 0, 0, 2, 1, 0, 2, 0];
        assert_eq!(leader(&list), Ok(LeaderRequest::List(TERMS, true)));
        assert!(leader(&list[..19]).is_err() && leader(&[4]).is_err());
        let member = |bytes: &[u8]| MemberRequest::read(&mut Reader::new(bytes));
        assert_eq!(member(&[0]), Ok(MemberRequest::Show));
        assert_eq!(member(&[1, 7, 0, 0, 0]), Ok(MemberRequest::Join(7)));
        assert_eq!(member(&[2, 7, 0, 0, 0]), Ok(MemberRequest::Leave(7)));
        assert!(member(&[3]).is_err());
    }

    #[test]
    fn answers_have_the_exact_bytes() {
        let terms = [8, 0, 2, 1, 6, 5, 0, 3, 0, 9, 0, 0, 0, 2, 1, 0, 2, 0];
        let member = TeamMemberView {
            character: 7,
            name: "a",
            level: 9,
            vocation: 1,
            status: 3,
        };
        let expected = [
            &[0x2C, 0][..],
            &terms,
            &[1, 0, 7, 0, 0, 0, 1, 0, b'a', 9, 0, 1, 3],
        ];
        assert_eq!(
            bytes(|w| own_team(w, Some((&TERMS, &[member])))),
            expected.concat()
        );
        assert_eq!(bytes(|w| own_team(w, None)), [0x2C, 1]);
        let team = TeamView {
            leader: 7,
            name: "a",
            terms: TERMS,
            status: 1,
        };
        let expected = [&[0x2D, 0, 1, 0, 7, 0, 0, 0, 1, 0, b'a'][..], &terms, &[1]];
        assert_eq!(bytes(|w| teams(w, Some(&[team]))), expected.concat());
        assert_eq!(bytes(|w| teams(w, None)), [0x2D, 1]);
    }
}
