// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The team finder, as the client shows it.

use kinetix_game::{CreatureId, Team, TeamGoal, TeamOrder, TeamStatus, World};
use kinetix_protocol::{
    self as protocol, Goal, LeaderRequest, MemberRequest, TeamMemberView, TeamTerms, TeamView,
};

use super::{Game, session::Session, view::client_vocation};

/// Most teams in a list, so that it always fits in a message.
const MOST_LISTED: usize = 500;

impl Game {
    pub(super) fn act_on_own_team(&mut self, id: CreatureId, request: LeaderRequest) {
        let mut world = self.world.borrow_mut();
        match request {
            LeaderRequest::Show => world.show_own_team(id),
            LeaderRequest::Unlist => world.unlist_team(id),
            LeaderRequest::Judge(character, status) => {
                let status = match status {
                    2 => TeamStatus::Invited,
                    3 => TeamStatus::Accepted,
                    4 => TeamStatus::Rejected,
                    _ => return,
                };
                world.judge_member(id, character, status);
            }
            LeaderRequest::List(terms, with_party) => {
                let order = TeamOrder {
                    levels: terms.levels,
                    vocations: terms.vocations,
                    size: terms.size,
                    free: terms.places,
                    starts: terms.starts,
                    goal: match terms.goal {
                        Goal::Boss(boss) => TeamGoal::Boss(boss),
                        Goal::Hunt(kind, place) => TeamGoal::Hunt(kind, place),
                        Goal::Quest(quest) => TeamGoal::Quest(quest),
                        Goal::Other => TeamGoal::Other,
                    },
                };
                world.list_team(id, order, with_party);
            }
        }
    }

    pub(super) fn act_on_teams(&mut self, id: CreatureId, request: MemberRequest) {
        let mut world = self.world.borrow_mut();
        match request {
            MemberRequest::Show => world.show_teams(id),
            MemberRequest::Join(leader) => world.ask_to_join_team(id, leader),
            MemberRequest::Leave(leader) => world.leave_team(id, leader),
        }
    }
}

fn terms(team: &Team, places: u16) -> TeamTerms {
    let order = &team.order;
    TeamTerms {
        levels: order.levels,
        vocations: order.vocations,
        size: order.size,
        places,
        starts: order.starts,
        goal: match order.goal {
            TeamGoal::Boss(boss) => Goal::Boss(boss),
            TeamGoal::Hunt(kind, place) => Goal::Hunt(kind, place),
            TeamGoal::Quest(quest) => Goal::Quest(quest),
            TeamGoal::Other => Goal::Other,
        },
    }
}

pub fn write_own_team(session: &mut Session, world: &World, id: CreatureId) {
    let Some(team) = world.team_of(id) else {
        return session.write(|writer| protocol::own_team(writer, None));
    };
    let members = team.members().iter().map(|it| TeamMemberView {
        character: it.character,
        name: &it.name,
        level: u16::try_from(it.level).unwrap_or(u16::MAX),
        vocation: client_vocation(it.vocation),
        status: it.status as u8,
    });
    let members: Vec<_> = members.collect();
    let terms = terms(team, team.order.free);
    session.write(|writer| protocol::own_team(writer, Some((&terms, &members))));
}

pub fn write_teams(session: &mut Session, world: &World, id: CreatureId, exceeded: bool) {
    if exceeded {
        return session.write(|writer| protocol::teams(writer, None));
    }
    let character = world.character_of(id).unwrap_or_default();
    let teams = world.listed_teams(id).filter_map(|team| {
        let leader = team.leader()?;
        Some(TeamView {
            leader: leader.character,
            name: &leader.name,
            terms: terms(team, team.used()),
            status: team.status_of(character) as u8,
        })
    });
    let teams: Vec<_> = teams.take(MOST_LISTED).collect();
    session.write(|writer| protocol::teams(writer, Some(&teams)));
}
