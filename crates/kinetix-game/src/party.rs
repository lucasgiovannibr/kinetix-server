// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Parties: who hunts together and how they share what they learn.

use kinetix_core::Position;

use crate::{
    Creature, CreatureId, GameEvent, MessageKind, Refusal, Trigger, World, condition::Ailment,
    growth::Prized, path::distance, pvp::Skull, vocation::Vocation,
};

/// Never used again once the party ends.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct PartyId(pub u32);

/// How far from the leader experience is shared, in tiles and in floors.
/// ASSUMED(15.40): this and the time below are those of Canary.
const REACH: (u16, u8) = (30, 1);
/// Without fighting or healing for longer, a member stops all from sharing.
const IDLE_MS: u64 = 2 * 60_000;
/// Monsters that give less are shared without a bonus.
const WORTHY: u64 = 20;
/// Tiles to each side in which a companion is on the screen.
const SCREEN: (u16, u16) = (8, 6);
/// Harps the party hears when someone joins and when someone leaves.
///
/// ASSUMED(15.40): which ones, from Canary; the client only names the event.
const JOINED: u16 = 2_779;
const LEFT: u16 = 2_778;
/// Creatures around a monk that are too many.
const CROWD: usize = 8;

/// What keeps experience from being shared.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sharing {
    Works,
    Alone,
    Levels,
    Distance,
    Idle,
}

impl Sharing {
    fn news(self) -> &'static str {
        match self {
            Self::Works => "Shared Experience is now active.",
            Self::Alone => "Shared Experience has been activated, but you are alone in your party.",
            Self::Levels => {
                "Shared Experience has been activated, but the level spread of your party is \
                 too wide."
            }
            Self::Distance => {
                "Shared Experience has been activated, but some members of your party are too \
                 far away."
            }
            Self::Idle => {
                "Shared Experience has been activated, but some members of your party are \
                 inactive."
            }
        }
    }
}

/// The mark next to a name, with the numbers the client knows.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Shield {
    #[default]
    None = 0,
    /// Invites the one who sees it.
    Inviter = 1,
    /// Was invited by the one who sees it.
    Invited = 2,
    Member = 3,
    Leader = 4,
    MemberSharing = 5,
    LeaderSharing = 6,
    /// Keeps the others from sharing.
    MemberAtFault = 7,
    LeaderAtFault = 8,
    /// Would share, if others did not keep it from that.
    MemberWaiting = 9,
    LeaderWaiting = 10,
    /// Belongs to another party.
    Stranger = 11,
}

#[derive(Debug)]
pub struct Party {
    /// The leader comes first.
    people: Vec<CreatureId>,
    invited: Vec<CreatureId>,
    shares: bool,
    /// What each of the people did to the sharing when last looked at.
    standing: Vec<Sharing>,
    pub(crate) hunt: crate::hunt::Hunt,
}

impl Party {
    #[must_use]
    pub fn leader(&self) -> Option<CreatureId> {
        self.people.first().copied()
    }

    /// Everyone, the leader first.
    #[must_use]
    pub fn people(&self) -> &[CreatureId] {
        &self.people
    }

    #[must_use]
    pub fn invited(&self) -> &[CreatureId] {
        &self.invited
    }

    /// Whether the leader wants experience to be shared.
    #[must_use]
    pub fn shares(&self) -> bool {
        self.shares
    }

    /// Whether it is really being shared.
    #[must_use]
    pub fn is_sharing(&self) -> bool {
        self.shares && self.standing.iter().all(|it| *it == Sharing::Works)
    }
}

impl World {
    #[must_use]
    pub fn party(&self, id: PartyId) -> Option<&Party> {
        self.parties.get(&id)
    }

    #[must_use]
    pub fn party_of(&self, id: CreatureId) -> Option<PartyId> {
        self.creature(id)?.player()?.party
    }

    fn own_party(&self, id: CreatureId) -> Option<(PartyId, &Party)> {
        let party = self.party_of(id)?;
        Some((party, self.parties.get(&party)?))
    }

    /// Everyone else in the same party.
    pub fn companions(&self, id: CreatureId) -> impl Iterator<Item = CreatureId> + '_ {
        let people = self.own_party(id).map(|(_, party)| party.people());
        let people = people.unwrap_or_default().iter().copied();
        people.filter(move |&other| other != id)
    }

    #[must_use]
    pub fn are_companions(&self, one: CreatureId, other: CreatureId) -> bool {
        one != other && self.companions(one).any(|companion| companion == other)
    }

    fn leads(&self, id: CreatureId) -> Option<PartyId> {
        let (party, it) = self.own_party(id)?;
        (it.leader() == Some(id)).then_some(party)
    }

    fn is_invited_by(&self, leader: CreatureId, id: CreatureId) -> bool {
        self.leads(leader)
            .and_then(|party| self.parties.get(&party))
            .is_some_and(|party| party.invited.contains(&id))
    }

    /// The mark `viewer` sees on `id`.
    #[must_use]
    pub fn shield_seen(&self, viewer: CreatureId, id: CreatureId) -> Shield {
        if self.is_invited_by(viewer, id) {
            return Shield::Invited;
        }
        if self.is_invited_by(id, viewer) {
            return Shield::Inviter;
        }
        let Some((number, party)) = self.own_party(id) else {
            return Shield::None;
        };
        if self.party_of(viewer) != Some(number) {
            return Shield::Stranger;
        }
        let leads = party.leader() == Some(id);
        let place = party.people.iter().position(|&one| one == id);
        let standing = place.and_then(|place| party.standing.get(place));
        match (leads, party.shares) {
            (true, false) => Shield::Leader,
            (false, false) => Shield::Member,
            (true, true) if party.is_sharing() => Shield::LeaderSharing,
            (false, true) if party.is_sharing() => Shield::MemberSharing,
            (true, true) if standing == Some(&Sharing::Works) => Shield::LeaderWaiting,
            (false, true) if standing == Some(&Sharing::Works) => Shield::MemberWaiting,
            (true, true) => Shield::LeaderAtFault,
            (false, true) => Shield::MemberAtFault,
        }
    }

    /// Invites someone, which starts a party when there is none.
    pub fn invite(&mut self, leader: CreatureId, other: CreatureId) {
        let (Some(name), Some(guest)) = (self.player_name(leader), self.player_name(other)) else {
            return;
        };
        if leader == other || self.is_invited_by(other, leader) {
            return;
        }
        if self.party_of(other).is_some() {
            self.tell(
                leader,
                MessageKind::PartyNews,
                &format!("{guest} is already in a party."),
            );
            return;
        }
        let party = match self.own_party(leader) {
            Some((party, it)) if it.leader() == Some(leader) => {
                if it.invited.contains(&other) {
                    return;
                }
                party
            }
            Some(_) => return,
            None => {
                self.last_party += 1;
                let party = PartyId(self.last_party);
                let mut hunt = crate::hunt::Hunt::new(self.now);
                hunt.enter(
                    self.creature(leader).map_or(0, Creature::number),
                    name.clone(),
                );
                self.parties.insert(
                    party,
                    Party {
                        people: vec![leader],
                        invited: Vec::new(),
                        shares: false,
                        standing: vec![Sharing::Alone],
                        hunt,
                    },
                );
                self.set_party(leader, Some(party));
                party
            }
        };
        let Some(it) = self.parties.get_mut(&party) else {
            return;
        };
        it.invited.push(other);
        let (least, most) = self.share_range(party);
        let first = it_is_new(self.parties.get(&party));
        let hint = if first {
            " Open the party channel to communicate with your members."
        } else {
            ""
        };
        self.tell(
            leader,
            MessageKind::PartyNews,
            &format!(
                "{guest} has been invited to join the party (Share range: {least}-{most}).{hint}"
            ),
        );
        let whose = if self.is_male(leader) { "his" } else { "her" };
        self.tell(
            other,
            MessageKind::PartyNews,
            &format!("{name} has invited you to {whose} party (Share range: {least}-{most})."),
        );
        self.show_shields(&[leader, other]);
    }

    /// Accepts the invitation of a leader.
    pub fn join_party(&mut self, id: CreatureId, leader: CreatureId) {
        if !self.is_invited_by(leader, id) {
            return;
        }
        if self.party_of(id).is_some() {
            self.tell(id, MessageKind::PartyNews, "You are already in a party.");
            return;
        }
        let (Some(party), Some(name), Some(host)) = (
            self.leads(leader),
            self.player_name(id),
            self.player_name(leader),
        ) else {
            return;
        };
        self.tell_party(party, &format!("{name} has joined the party."));
        let number = self.creature(id).map_or(0, Creature::number);
        let Some(it) = self.parties.get_mut(&party) else {
            return;
        };
        it.people.push(id);
        it.standing.push(Sharing::Idle);
        it.hunt.enter(number, name);
        self.set_party(id, Some(party));
        self.withdraw_invitations(id);
        let owner = if host.ends_with('s') { "'" } else { "'s" };
        self.tell(
            id,
            MessageKind::PartyNews,
            &format!(
                "You have joined {host}{owner} party. Open the party channel to communicate \
                 with your companions."
            ),
        );
        let others: Vec<_> = self.companions(id).collect();
        if let &[first] = &others[..] {
            self.list_summons(first, first, true);
        }
        self.list_with(id, &others, true);
        for &one in others.iter().chain([&id]) {
            self.tell_once(GameEvent::SkillsChanged { id: one });
        }
        self.play_to_party(party, JOINED);
        self.triggers.push_back(Trigger::Party {
            id,
            party,
            joined: true,
        });
        self.after_change(party);
    }

    /// Takes an invitation back.
    pub fn revoke_invitation(&mut self, leader: CreatureId, other: CreatureId) {
        let (Some(party), true) = (self.leads(leader), self.is_invited_by(leader, other)) else {
            return;
        };
        if let Some(it) = self.parties.get_mut(&party) {
            it.invited.retain(|&one| one != other);
        }
        if let (Some(name), Some(guest)) = (self.player_name(leader), self.player_name(other)) {
            let whose = if self.is_male(leader) { "his" } else { "her" };
            self.tell(
                other,
                MessageKind::PartyNews,
                &format!("{name} has revoked {whose} invitation."),
            );
            self.tell(
                leader,
                MessageKind::PartyNews,
                &format!("Invitation for {guest} has been revoked."),
            );
        }
        self.show_shields(&[leader, other]);
        self.end_if_empty(party);
    }

    pub fn pass_leadership(&mut self, leader: CreatureId, other: CreatureId) {
        let Some(party) = self.leads(leader) else {
            return;
        };
        if !self.are_companions(leader, other) {
            return;
        }
        let Some(name) = self.player_name(other) else {
            return;
        };
        for person in self.people_of(party) {
            let text = if person == other {
                "You are now the leader of the party.".to_owned()
            } else {
                format!("{name} is now the leader of the party.")
            };
            self.tell(person, MessageKind::PartyNews, &text);
        }
        if let Some(it) = self.parties.get_mut(&party)
            && let Some(place) = it.people.iter().position(|&one| one == other)
        {
            it.people.swap(0, place);
        }
        self.after_change(party);
    }

    /// Leaves because the player wants to.
    ///
    /// # Errors
    /// Fails during a fight, unless in a protection zone.
    pub fn leave_party(&mut self, id: CreatureId) -> Result<(), Refusal> {
        if self.party_of(id).is_none() {
            return Ok(());
        }
        if self.is_fighting(id) {
            return Err(Refusal::CannotLeaveParty);
        }
        self.part_from_party(id);
        Ok(())
    }

    /// The leader ends its party.
    ///
    /// # Errors
    /// As in [`leave_party`](Self::leave_party), and for whoever does not
    /// lead one.
    pub fn end_party(&mut self, id: CreatureId) -> Result<(), Refusal> {
        let party = self.party_of(id).ok_or(Refusal::NotPossible)?;
        let leads = self
            .parties
            .get(&party)
            .is_some_and(|it| it.people.first() == Some(&id));
        if !leads {
            return Err(Refusal::NotPossible);
        }
        if self.is_fighting(id) {
            return Err(Refusal::CannotLeaveParty);
        }
        self.disband(party);
        Ok(())
    }

    /// Whether it fights where that is allowed.
    #[must_use]
    pub fn is_fighting(&self, id: CreatureId) -> bool {
        let place = self.creature(id).map(Creature::position);
        self.has_condition(id, Ailment::InFight) && !place.is_some_and(|it| self.is_safe_zone(it))
    }

    /// Leaves whatever happens. The first who remains leads from then on.
    pub fn part_from_party(&mut self, id: CreatureId) {
        self.withdraw_invitations(id);
        let (Some(party), Some(name)) = (self.party_of(id), self.player_name(id)) else {
            return;
        };
        let Some(it) = self.parties.get(&party) else {
            return;
        };
        if it.people.len() <= 1 || (it.people.len() == 2 && it.invited.is_empty()) {
            self.disband(party);
            return;
        }
        let next = it.people.get(1).copied();
        if it.leader() == Some(id)
            && let Some(next) = next
        {
            self.pass_leadership(id, next);
        }
        self.drop_from(party, id);
        self.tell(id, MessageKind::PartyNews, "You have left the party.");
        self.tell_party(party, &format!("{name} has left the party."));
        self.show_shields(&[id]);
        self.after_change(party);
    }

    /// Whether to share experience; only the leader decides.
    pub fn share_experience(&mut self, leader: CreatureId, shares: bool) {
        let Some(party) = self.leads(leader) else {
            return;
        };
        if self.is_fighting(leader) {
            return;
        }
        self.set_sharing(party, shares);
    }

    pub fn set_sharing(&mut self, party: PartyId, shares: bool) {
        let Some(it) = self
            .parties
            .get_mut(&party)
            .filter(|it| it.shares != shares)
        else {
            return;
        };
        it.shares = shares;
        self.after_change(party);
        let Some(it) = self.parties.get(&party) else {
            return;
        };
        let news = if shares {
            let fault = it.standing.iter().find(|&&one| one != Sharing::Works);
            fault.copied().unwrap_or(Sharing::Works).news()
        } else {
            "Shared Experience has been deactivated."
        };
        if let Some(leader) = it.leader() {
            self.tell(leader, MessageKind::PartyNews, news);
        }
    }

    pub fn disband(&mut self, party: PartyId) {
        let Some(it) = self.parties.get(&party) else {
            return;
        };
        let (people, invited) = (it.people.clone(), it.invited.clone());
        for &person in &people {
            self.tell(
                person,
                MessageKind::PartyNews,
                "Your party has been disbanded.",
            );
        }
        for &person in &people {
            self.drop_from(party, person);
        }
        self.parties.remove(&party);
        self.show_shields(&[people, invited].concat());
    }

    fn drop_from(&mut self, party: PartyId, id: CreatureId) {
        let others: Vec<_> = self.companions(id).collect();
        self.list_with(id, &others, false);
        self.play_to_party(party, LEFT);
        let number = self.creature(id).map_or(0, Creature::number);
        if let Some(it) = self.parties.get_mut(&party) {
            it.people.retain(|&one| one != id);
            it.hunt.leave(number);
        }
        let others: Vec<_> = self.companions(id).collect();
        self.set_party(id, None);
        // What a monk among them shared is another now.
        self.tell_once(GameEvent::SkillsChanged { id });
        for other in others {
            self.tell_once(GameEvent::SkillsChanged { id: other });
            self.show_hazard(other);
        }
        self.triggers.push_back(Trigger::Party {
            id,
            party,
            joined: false,
        });
    }

    /// Puts someone and everyone else of its party on the lists of each other,
    /// or takes them from there.
    fn list_with(&mut self, id: CreatureId, others: &[CreatureId], is: bool) {
        self.list_summons(id, id, is);
        for &other in others {
            for (id, of) in [(id, other), (other, id)] {
                self.list(id, of, is);
                self.list_summons(id, of, is);
            }
        }
    }

    fn list(&mut self, id: CreatureId, of: CreatureId, is: bool) {
        if let Some(number) = self.creature(id).map(Creature::number) {
            self.emit(GameEvent::Companion { id, number, of, is });
        }
    }

    fn list_summons(&mut self, master: CreatureId, of: CreatureId, is: bool) {
        for summon in self.summons(master).collect::<Vec<_>>() {
            self.list(summon, of, is);
        }
    }

    /// Shows what serves a player on the lists of its party, or no longer.
    pub(crate) fn list_summon(&mut self, master: CreatureId, summon: CreatureId, is: bool) {
        let party = self.party_of(master);
        for person in party.map_or_else(Vec::new, |party| self.people_of(party)) {
            self.list(summon, person, is);
        }
    }

    /// Whether what someone has left is seen on the list of a companion, who
    /// stands at `place`.
    ///
    /// ASSUMED(15.40): the manual says up to 30 fields and nothing of floors.
    #[must_use]
    pub fn is_status_seen(&self, id: CreatureId, place: Position) -> bool {
        const FARTHEST: u16 = 30;
        self.creature(self.leader(id))
            .is_some_and(|it| distance(it.position, place) <= FARTHEST)
    }

    /// Everyone who has a creature on the list of the party.
    pub fn followers(&self, id: CreatureId) -> impl Iterator<Item = CreatureId> + '_ {
        let master = self.creature(id).and_then(Creature::master);
        let party = self.own_party(master.unwrap_or(id));
        let people = party.map(|(_, party)| party.people());
        let people = people.unwrap_or_default().iter().copied();
        people.filter(move |&person| person != id)
    }

    fn end_if_empty(&mut self, party: PartyId) {
        let empty = self
            .parties
            .get(&party)
            .is_some_and(|it| it.people.len() <= 1 && it.invited.is_empty());
        if empty {
            self.disband(party);
        }
    }

    /// Someone who joined another party, or left the game, takes no invitation.
    fn withdraw_invitations(&mut self, id: CreatureId) {
        let mut hosts = Vec::new();
        for (&party, it) in &mut self.parties {
            let before = it.invited.len();
            it.invited.retain(|&one| one != id);
            if it.invited.len() != before {
                hosts.push((party, it.leader()));
            }
        }
        for (party, leader) in hosts {
            if let Some(leader) = leader {
                self.show_shields(&[leader, id]);
            }
            self.end_if_empty(party);
        }
    }

    fn set_party(&mut self, id: CreatureId, party: Option<PartyId>) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.party = party;
        }
        self.show_hazard(id);
    }

    fn people_of(&self, party: PartyId) -> Vec<CreatureId> {
        self.parties
            .get(&party)
            .map_or_else(Vec::new, |it| it.people.clone())
    }

    /// A sound each one hears from where it stands.
    fn play_to_party(&mut self, party: PartyId, sound: u16) {
        for person in self.people_of(party) {
            if let Some(position) = self.creature(person).map(Creature::position) {
                self.emit(GameEvent::Sound {
                    position,
                    sound,
                    only: Some(person),
                });
            }
        }
    }

    fn tell_party(&mut self, party: PartyId, text: &str) {
        for person in self.people_of(party) {
            self.tell(person, MessageKind::PartyNews, text);
        }
    }

    fn show_shields(&mut self, of: &[CreatureId]) {
        for &id in of {
            self.tell_once(GameEvent::ShieldChanged { id });
            if self.realm.has_stances() {
                self.note_attitude(id);
            }
        }
    }

    fn player_name(&self, id: CreatureId) -> Option<std::sync::Arc<str>> {
        let creature = self.creature(id)?;
        creature.player()?;
        Some(creature.name.clone())
    }

    fn is_male(&self, id: CreatureId) -> bool {
        self.creature(id)
            .and_then(Creature::player)
            .is_some_and(|player| player.is_male)
    }

    fn player_level(&self, id: CreatureId) -> Option<u32> {
        Some(self.creature(id)?.player()?.level)
    }

    /// Levels that may join and share.
    fn share_range(&self, party: PartyId) -> (u32, u32) {
        let people = self.people_of(party);
        let levels = || people.iter().filter_map(|&id| self.player_level(id));
        let (highest, lowest) = (levels().max().unwrap_or(1), levels().min().unwrap_or(1));
        (least_level(highest), lowest.saturating_mul(3) / 2)
    }

    fn standing_of(&self, party: &Party) -> Vec<Sharing> {
        let levels = party.people.iter().filter_map(|&id| self.player_level(id));
        let least = least_level(levels.max().unwrap_or(1));
        let center = party
            .leader()
            .and_then(|leader| self.creature(leader))
            .map(Creature::position);
        let alone = party.people.len() <= 1;
        let standing = party.people.iter().map(|&id| {
            let Some(creature) = self.creature(id) else {
                return Sharing::Distance;
            };
            let Some(player) = creature.player() else {
                return Sharing::Distance;
            };
            let near = center.is_some_and(|center| is_near(center, creature.position()));
            let active = player
                .busy_at
                .is_some_and(|at| at.saturating_add(IDLE_MS) >= self.now);
            match () {
                () if alone => Sharing::Alone,
                () if player.level < least => Sharing::Levels,
                () if !near => Sharing::Distance,
                () if !active => Sharing::Idle,
                () => Sharing::Works,
            }
        });
        standing.collect()
    }

    /// Looks again at whether the party can share, and shows what changed.
    fn after_change(&mut self, party: PartyId) {
        self.refresh_standing(party);
        self.show_shields(&self.people_of(party));
    }

    fn refresh_standing(&mut self, party: PartyId) -> bool {
        let Some(it) = self.parties.get(&party) else {
            return false;
        };
        let standing = self.standing_of(it);
        let Some(it) = self.parties.get_mut(&party) else {
            return false;
        };
        let changed = it.standing != standing;
        it.standing = standing;
        changed
    }

    /// Once a second, for each leader.
    pub(crate) fn review_party(&mut self, id: CreatureId) {
        let Some(party) = self.leads(id) else {
            return;
        };
        let shares = self.parties.get(&party).is_some_and(Party::shares);
        if shares && self.refresh_standing(party) {
            self.show_shields(&self.people_of(party));
        }
        self.review_hunt(party);
    }

    /// Notes that a player fought or healed.
    pub(crate) fn keep_busy(&mut self, id: CreatureId) {
        let (leader, now) = (self.leader(id), self.now);
        if let Some(player) = self
            .creatures
            .get_mut(leader)
            .and_then(Creature::player_mut)
        {
            player.busy_at = Some(now);
        }
    }

    /// The party that shares what this player earns now, if one does.
    pub(crate) fn sharing_party(&mut self, id: CreatureId) -> Option<PartyId> {
        let party = self.party_of(id)?;
        self.parties.get(&party).filter(|it| it.shares)?;
        self.refresh_standing(party);
        self.parties
            .get(&party)
            .is_some_and(Party::is_sharing)
            .then_some(party)
    }

    /// Splits what a monster gave. `whole` is all it gives, whoever earns it.
    pub fn split_experience(&mut self, party: PartyId, amount: u64, whole: u64, prey: Prized) {
        let people = self.people_of(party);
        let mut callings: Vec<_> = people
            .iter()
            .filter_map(|&id| self.creature(id)?.player())
            .map(|player| Vocation::base_of(player.vocation))
            .collect();
        callings.sort_unstable();
        callings.dedup();
        let count = u64::try_from(people.len().max(1)).unwrap_or(1);
        let each = share_of(amount, whole, (callings.len(), self.party_favor), count);
        for person in people {
            self.learn(person, each, prey);
        }
    }

    /// Everyone who may take from the prey of `character`.
    pub(crate) fn may_loot(&self, id: CreatureId, character: u32) -> bool {
        self.companions(id).any(|other| {
            self.creature(other)
                .and_then(Creature::player)
                .is_some_and(|player| player.character == character)
        })
    }

    /// Whether so many creatures surround a player with a companion close by
    /// that it cannot stay calm.
    pub(crate) fn is_crowded(&self, id: CreatureId) -> bool {
        let Some(center) = self.creature(id).map(Creature::position) else {
            return false;
        };
        let on_screen = |other: CreatureId| {
            self.creature(other).is_some_and(|other| {
                let place = other.position();
                place.z == center.z
                    && place.x.abs_diff(center.x) <= SCREEN.0
                    && place.y.abs_diff(center.y) <= SCREEN.1
            })
        };
        if !self.companions(id).any(on_screen) {
            return false;
        }
        let around = self.creatures_around(center, 1, center.z..=center.z);
        let around = around.filter(|&other| {
            other != id && self.creature(other).is_some_and(|it| it.npc().is_none())
        });
        around.count() >= CROWD
    }

    /// Members have a green mark for each other, unless they have a worse one.
    pub(crate) fn companion_skull(&self, viewer: CreatureId, id: CreatureId) -> Skull {
        if self.are_companions(viewer, id) {
            Skull::Green
        } else {
            Skull::None
        }
    }
}

fn it_is_new(party: Option<&Party>) -> bool {
    party.is_some_and(|it| it.people.len() == 1 && it.invited.len() == 1)
}

/// The lowest level that shares with the highest one: two thirds of it.
fn least_level(highest: u32) -> u32 {
    highest.saturating_mul(2).div_ceil(3)
}

fn is_near(one: Position, other: Position) -> bool {
    one.x.abs_diff(other.x) <= REACH.0
        && one.y.abs_diff(other.y) <= REACH.0
        && one.z.abs_diff(other.z) <= REACH.1
}

/// ASSUMED(15.40): the bonus of each number of different vocations is the one
/// Canary took from a wiki; the official manual shows older numbers.
fn share_of(amount: u64, whole: u64, (vocations, favor): (usize, u16), people: u64) -> u64 {
    let bonus: u128 = match vocations {
        _ if whole < WORTHY => 0,
        0 => 0,
        1 => 20,
        2 => 35,
        3 => 70,
        _ => 100,
    };
    let favor = if whole < WORTHY { 0 } else { favor };
    let all = u128::from(amount) * (100 + bonus + u128::from(favor));
    u64::try_from(all.div_ceil(100 * u128::from(people.max(1)))).unwrap_or(u64::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn two_thirds_of_the_highest_level_share() {
        assert_eq!(least_level(100), 67);
        assert_eq!(least_level(150), 100);
        assert_eq!(least_level(8), 6);
    }

    #[test]
    fn different_vocations_learn_more_together() {
        assert_eq!(share_of(100, 100, (1, 0), 2), 60);
        assert_eq!(share_of(100, 100, (2, 0), 2), 68);
        assert_eq!(share_of(100, 100, (4, 0), 4), 50);
        assert_eq!(share_of(10, 19, (4, 0), 2), 5);
        // What the world was given for a while is added to it.
        assert_eq!(share_of(100, 100, (1, 40), 2), 80);
        assert_eq!(share_of(10, 19, (4, 40), 2), 5);
    }
}
