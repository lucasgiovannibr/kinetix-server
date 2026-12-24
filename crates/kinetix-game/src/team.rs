// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The team finder: listings of players who look for others to do something
//! together. A listing lasts as long as its leader stays in the world.

use std::{
    collections::{BTreeMap, HashSet},
    sync::Arc,
};

use crate::{Channel, Creature, CreatureId, GameEvent, MessageKind, World, vocation::Vocation};

/// How long a team stays listed after it was to start.
const GRACE: u32 = 30 * 60;
/// Farthest ahead a team may start: the client asks for an hour of the day.
const AHEAD: u32 = 25 * 60 * 60;
/// Most the client lets a player write for the size.
const LARGEST: u16 = 999;
/// Most who may ask to join the same team.
/// ASSUMED(15.40): this and the pause below are ours.
const MOST_MEMBERS: usize = 200;
/// Times the list may be asked for in so many milliseconds.
const LISTINGS: (u8, u64) = (10, 10_000);
/// Numbers of the channels of teams, as the client knows them.
pub(crate) const CHANNELS: std::ops::RangeInclusive<u16> = 20_000..=29_999;

/// Where someone stands in a team, with the numbers of the client.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamStatus {
    #[default]
    None = 0,
    /// Asked to join.
    Pending = 1,
    Invited = 2,
    Accepted = 3,
    Rejected = 4,
}

impl TeamStatus {
    fn is_welcome(self) -> bool {
        matches!(self, Self::Invited | Self::Accepted)
    }
}

/// What a team is for, by the numbers of the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TeamGoal {
    Boss(u16),
    /// The kind of place and the place.
    Hunt(u16, u16),
    Quest(u16),
    Other,
}

/// What a leader asks for in a listing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TeamOrder {
    /// The least and the most; zero for no limit.
    pub levels: (u16, u16),
    /// A bit for each vocation as the client numbers them; none for all.
    pub vocations: u8,
    /// Zero if it does not matter.
    pub size: u16,
    pub free: u16,
    /// Unix time; zero for at once.
    pub starts: u32,
    pub goal: TeamGoal,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TeamMember {
    pub character: u32,
    pub name: Arc<str>,
    pub level: u32,
    pub vocation: u8,
    pub status: TeamStatus,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Team {
    pub order: TeamOrder,
    /// The leader comes first. Never empty.
    members: Vec<TeamMember>,
    channel: u16,
    channel_name: Box<str>,
}

/// By the character of the leader.
pub(crate) type Teams = BTreeMap<u32, Team>;

/// How often a player asked for the list since some moment.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Curiosity {
    since: u64,
    times: u8,
}

impl Team {
    #[must_use]
    pub fn leader(&self) -> Option<&TeamMember> {
        self.members.first()
    }

    #[must_use]
    pub fn members(&self) -> &[TeamMember] {
        &self.members
    }

    #[must_use]
    pub fn status_of(&self, character: u32) -> TeamStatus {
        let mut members = self.members.iter();
        let found = members.find(|it| it.character == character);
        found.map_or(TeamStatus::None, |it| it.status)
    }

    fn accepted(&self) -> u16 {
        let accepted = self.members.iter();
        let accepted = accepted.filter(|it| it.status == TeamStatus::Accepted);
        u16::try_from(accepted.count()).unwrap_or(u16::MAX)
    }

    /// Places taken, those of friends who are not listed included.
    #[must_use]
    pub fn used(&self) -> u16 {
        let taken = self.order.size.saturating_sub(self.order.free);
        taken.max(self.accepted())
    }

    /// The client promises that a team grows when more were accepted than
    /// there was room for.
    fn fit(&mut self) {
        if self.order.size > 0 {
            let needed = self.accepted().saturating_add(self.order.free);
            self.order.size = self.order.size.max(needed);
        }
    }

    fn suits(&self, member: &TeamMember) -> bool {
        let (least, most) = self.order.levels;
        let fits = member.level >= least.into() && (most == 0 || member.level <= most.into());
        let wanted = self.order.vocations;
        fits && (wanted == 0 || wanted & calling(member.vocation) != 0)
    }

    fn is_over(&self, now: u64) -> bool {
        let starts = self.order.starts;
        starts != 0 && u64::from(starts) + u64::from(GRACE) <= now
    }
}

/// The bit of a vocation.
/// ASSUMED(15.40): the client only shows that there is one for each.
fn calling(vocation: u8) -> u8 {
    match Vocation::base_of(vocation) {
        4 => 1 << 1,
        3 => 1 << 2,
        1 => 1 << 3,
        2 => 1 << 4,
        9 => 1 << 5,
        _ => 0,
    }
}

impl World {
    /// The team a player listed.
    #[must_use]
    pub fn team_of(&self, id: CreatureId) -> Option<&Team> {
        self.teams.get(&self.character_of(id)?)
    }

    /// Every team, for who may see them: only premium accounts do.
    pub fn listed_teams(&self, id: CreatureId) -> impl Iterator<Item = &Team> {
        let sees = self.is_subscriber(id);
        self.teams.values().filter(move |_| sees)
    }

    #[must_use]
    pub fn character_of(&self, id: CreatureId) -> Option<u32> {
        Some(self.creature(id)?.player()?.character)
    }

    fn is_subscriber(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.is_premium(self.unix_time()))
    }

    fn candidate(&self, id: CreatureId, status: TeamStatus) -> Option<TeamMember> {
        let creature = self.creature(id)?;
        let player = creature.player()?;
        Some(TeamMember {
            character: player.character,
            name: Arc::clone(&creature.name),
            level: player.level,
            vocation: player.vocation,
            status,
        })
    }

    /// Only premium accounts use the team finder. Tells who does not have one.
    fn may_team_up(&mut self, id: CreatureId) -> bool {
        let may = self.is_subscriber(id);
        if !may {
            self.refuse(id, crate::Refusal::NeedsPremium);
        }
        may
    }

    /// Shows a player every team, unless it asks too often.
    pub fn show_teams(&mut self, id: CreatureId) {
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let asked = &mut player.curiosity;
        if now >= asked.since + LISTINGS.1 {
            *asked = Curiosity {
                since: now,
                times: 0,
            };
        }
        let exceeded = asked.times >= LISTINGS.0;
        asked.times = asked.times.saturating_add(1);
        self.emit(GameEvent::TeamsShown { id, exceeded });
    }

    pub fn show_own_team(&mut self, id: CreatureId) {
        self.tell_once(GameEvent::TeamShown { id });
    }

    /// Lists a team, or changes what the one already listed asks for.
    pub fn list_team(&mut self, id: CreatureId, mut order: TeamOrder, with_party: bool) {
        if !self.may_team_up(id) {
            return;
        }
        let now = u32::try_from(self.unix_time()).unwrap_or(u32::MAX);
        let (least, most) = order.levels;
        let is_late = order.starts != 0
            && (order.starts.saturating_add(GRACE) <= now
                || order.starts > now.saturating_add(AHEAD));
        if (most != 0 && least > most) || is_late || (order.size > 0 && order.free > order.size) {
            return self.refuse(id, crate::Refusal::NotPossible);
        }
        order.size = order.size.min(LARGEST);
        order.free = order.free.min(LARGEST);
        let Some(leader) = self.candidate(id, TeamStatus::Accepted) else {
            return;
        };
        let character = leader.character;
        let is_new = !self.teams.contains_key(&character);
        if is_new {
            let taken: HashSet<_> = self.teams.values().map(|it| it.channel).collect();
            let mut numbers = CHANNELS;
            let Some(channel) = numbers.find(|number| !taken.contains(number)) else {
                return self.refuse(id, crate::Refusal::NotPossible);
            };
            let channel_name = format!("{}'s Team", leader.name).into();
            let team = Team {
                order,
                members: vec![leader],
                channel,
                channel_name,
            };
            self.teams.insert(character, team);
            self.offer_channel(id, Channel::Team(channel));
        } else if let Some(team) = self.teams.get_mut(&character) {
            team.order = order;
            if let Some(first) = team.members.first_mut() {
                *first = leader;
            }
        }
        if with_party {
            for friend in self.companions(id).collect::<Vec<_>>() {
                if let Some(friend) = self.candidate(friend, TeamStatus::Accepted) {
                    self.seat(character, friend);
                }
            }
        }
        if let Some(team) = self.teams.get_mut(&character) {
            team.fit();
        }
        self.show_own_team(id);
    }

    /// Puts someone in a team, or gives a member another status.
    fn seat(&mut self, leader: u32, member: TeamMember) {
        let Some(team) = self.teams.get_mut(&leader) else {
            return;
        };
        let (character, status, number) = (member.character, member.status, team.channel);
        let before = team.status_of(character);
        let has_room = team.members.len() < MOST_MEMBERS;
        let mut members = team.members.iter_mut().skip(1);
        match members.find(|it| it.character == character) {
            Some(known) => *known = member,
            None if has_room => team.members.push(member),
            None => return,
        }
        team.fit();
        self.admit(character, number, (before, status));
    }

    /// Lets someone into the channel of a team, or takes it away.
    fn admit(&mut self, character: u32, number: u16, (before, now): (TeamStatus, TeamStatus)) {
        let Some(id) = self.player_of(character) else {
            return;
        };
        if now.is_welcome() && !before.is_welcome() {
            self.offer_channel(id, Channel::Team(number));
        } else if before.is_welcome() && !now.is_welcome() {
            let id = Some(id);
            self.emit(GameEvent::ChannelTaken { id, number });
        }
    }

    /// The leader decides about someone who asked to join.
    pub fn judge_member(&mut self, id: CreatureId, character: u32, status: TeamStatus) {
        let text = match status {
            TeamStatus::Invited => "You are invited to a new team.",
            TeamStatus::Accepted => "Your team finder request was accepted.",
            TeamStatus::Rejected => "Your team finder request was denied.",
            TeamStatus::None | TeamStatus::Pending => return,
        };
        let Some(leader) = self.character_of(id).filter(|it| *it != character) else {
            return;
        };
        let member = self.teams.get(&leader).and_then(|team| {
            let mut members = team.members.iter();
            members.find(|it| it.character == character).cloned()
        });
        let Some(member) = member.filter(|it| it.status != status) else {
            return;
        };
        self.seat(leader, TeamMember { status, ..member });
        if let Some(other) = self.player_of(character) {
            self.tell(other, MessageKind::Status, text);
        }
        self.show_own_team(id);
    }

    /// Asks to join a team. Who was invited is in at once, and who was
    /// rejected cannot ask again.
    pub fn ask_to_join_team(&mut self, id: CreatureId, leader: u32) {
        if !self.may_team_up(id) {
            return;
        }
        let Some(mut candidate) = self.candidate(id, TeamStatus::Pending) else {
            return;
        };
        let Some(team) = self
            .teams
            .get(&leader)
            .filter(|_| leader != candidate.character)
        else {
            return self.show_teams(id);
        };
        match team.status_of(candidate.character) {
            TeamStatus::None if !team.suits(&candidate) => {
                let text = "You do not meet the requirements of this team.";
                return self.tell(id, MessageKind::Failure, text);
            }
            TeamStatus::None if team.members.len() >= MOST_MEMBERS => {
                return self.refuse(id, crate::Refusal::NotPossible);
            }
            TeamStatus::None => {}
            TeamStatus::Invited => candidate.status = TeamStatus::Accepted,
            _ => return self.show_teams(id),
        }
        let asks = candidate.status == TeamStatus::Pending;
        self.seat(leader, candidate);
        if let Some(leader) = self.player_of(leader) {
            if asks {
                let text = "There is a new request to join your team.";
                self.tell(leader, MessageKind::Status, text);
            }
            self.show_own_team(leader);
        }
        self.show_teams(id);
    }

    /// Leaves a team or takes the request back.
    pub fn leave_team(&mut self, id: CreatureId, leader: u32) {
        let Some(character) = self.character_of(id).filter(|it| *it != leader) else {
            return;
        };
        if let Some(team) = self.teams.get_mut(&leader) {
            let status = team.status_of(character);
            if !matches!(status, TeamStatus::None | TeamStatus::Rejected) {
                let number = team.channel;
                team.members.retain(|it| it.character != character);
                self.admit(character, number, (status, TeamStatus::None));
                if let Some(leader) = self.player_of(leader) {
                    self.show_own_team(leader);
                }
            }
        }
        self.show_teams(id);
    }

    /// Takes the team of a player off the list.
    pub fn unlist_team(&mut self, id: CreatureId) {
        let Some(team) = self.character_of(id).and_then(|it| self.teams.remove(&it)) else {
            return;
        };
        self.emit(GameEvent::ChannelTaken {
            id: None,
            number: team.channel,
        });
        self.show_own_team(id);
    }

    /// Once a second, for each player: the team it lists may be over.
    pub(crate) fn review_team(&mut self, id: CreatureId) {
        if self.teams.is_empty() {
            return;
        }
        let now = self.unix_time();
        if self.team_of(id).is_some_and(|team| team.is_over(now)) {
            self.unlist_team(id);
            let text = "Your team finder listing has expired.";
            self.tell(id, MessageKind::Status, text);
        }
    }

    pub(crate) fn team_channel_name(&self, number: u16) -> Option<&str> {
        let mut teams = self.teams.values();
        Some(&teams.find(|it| it.channel == number)?.channel_name)
    }

    pub(crate) fn is_on_team(&self, id: CreatureId, number: u16) -> bool {
        let team = self.teams.values().find(|it| it.channel == number);
        let character = self.character_of(id);
        team.zip(character)
            .is_some_and(|(team, character)| team.status_of(character).is_welcome())
    }

    /// The channels of the teams a player is in.
    pub(crate) fn team_channels(&self, id: CreatureId) -> impl Iterator<Item = Channel> + '_ {
        let character = self.character_of(id);
        let teams = self.teams.values();
        teams
            .filter(move |team| character.is_some_and(|it| team.status_of(it).is_welcome()))
            .map(|team| Channel::Team(team.channel))
    }
}
