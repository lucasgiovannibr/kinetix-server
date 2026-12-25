// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Guilds as the world knows them. Who belongs to one is decided on the
//! website; here they talk, fight and share a bank.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use kinetix_core::{GuildChange, GuildRank, GuildRecord, GuildSeat, GuildWar};

use crate::{Channel, ChannelNews, Creature, CreatureId, GameEvent, MessageKind, Refusal, World};

/// Ranks from this level on answer for the guild.
/// ASSUMED(15.40): leaders and vice leaders, as in Canary.
const OFFICER: u8 = 2;
/// Longest message of a guild, in characters.
const LONGEST_MOTTO: usize = 255;

/// Every guild and the wars between them.
#[derive(Debug, Default)]
pub(crate) struct Guilds {
    all: BTreeMap<u32, GuildRecord>,
    wars: BTreeMap<u32, GuildWar>,
    /// Whose bank has to be saved.
    banks: BTreeSet<u32>,
    changes: Vec<GuildChange>,
    /// Who has no guild and was invited to the channel of one.
    guests: HashMap<CreatureId, u32>,
}

/// The mark beside the name of who is in a guild, numbered as the client does.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Emblem {
    #[default]
    None = 0,
    /// Of the same guild, which is at war.
    Ally = 1,
    Enemy = 2,
    /// At war, but with others.
    Neutral = 3,
    Member = 4,
    Other = 5,
}

impl World {
    /// Tells the world which guilds there are.
    pub fn load_guilds(&mut self, guilds: Vec<GuildRecord>, wars: Vec<GuildWar>) {
        let guilds = guilds.into_iter().map(|guild| (guild.id, guild));
        self.guilds.all = guilds.collect();
        self.guilds.wars = wars.into_iter().map(|war| (war.id, war)).collect();
    }

    /// What was read about the guild of a character along with it: the
    /// website may have changed it since. The gold is only changed here.
    pub fn refresh_guild(&mut self, news: GuildRecord, wars: &[GuildWar]) {
        let id = news.id;
        match self.guilds.all.get_mut(&id) {
            Some(known) => {
                let bank = known.bank;
                *known = GuildRecord { bank, ..news };
            }
            None => {
                self.guilds.all.insert(id, news);
            }
        }
        for war in wars {
            // The kills are counted here.
            self.guilds.wars.entry(war.id).or_insert(*war);
        }
    }

    /// Gives a player a place in a guild, or takes it away.
    pub fn set_guild(&mut self, id: CreatureId, seat: Option<GuildSeat>) {
        let seat = seat.filter(|seat| self.guilds.all.contains_key(&seat.guild));
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.guild = seat;
        }
        self.guilds.guests.remove(&id);
    }

    #[must_use]
    pub fn guild(&self, guild: u32) -> Option<&GuildRecord> {
        self.guilds.all.get(&guild)
    }

    #[must_use]
    pub fn guild_named(&self, name: &str) -> Option<&GuildRecord> {
        let mut guilds = self.guilds.all.values();
        guilds.find(|guild| guild.name.eq_ignore_ascii_case(name.trim()))
    }

    #[must_use]
    pub fn guild_seat(&self, id: CreatureId) -> Option<&GuildSeat> {
        self.creature(id)?.player()?.guild.as_ref()
    }

    /// The guild of a player.
    #[must_use]
    pub fn guild_of(&self, id: CreatureId) -> Option<&GuildRecord> {
        self.guild(self.guild_seat(id)?.guild)
    }

    #[must_use]
    pub fn guild_rank(&self, id: CreatureId) -> Option<&GuildRank> {
        let seat = self.guild_seat(id)?;
        let mut ranks = self.guild(seat.guild)?.ranks.iter();
        ranks.find(|rank| rank.id == seat.rank)
    }

    /// Whether a player answers for its guild.
    #[must_use]
    pub fn is_officer(&self, id: CreatureId) -> bool {
        self.guild_rank(id)
            .is_some_and(|rank| rank.level >= OFFICER)
    }

    /// The name a player sees on a channel.
    #[must_use]
    pub fn channel_name(&self, id: CreatureId, channel: Channel) -> &str {
        let guild = self.guild_heard(id).and_then(|guild| self.guild(guild));
        match guild {
            Some(guild) if channel == Channel::Guild => &guild.name,
            _ => match channel {
                Channel::Own(number) => self
                    .own_channel(number)
                    .map_or(channel.name(), |own| &own.name),
                Channel::Team(number) => {
                    let name = self.team_channel_name(number);
                    name.unwrap_or(channel.name())
                }
                _ => channel.name(),
            },
        }
    }

    /// Whether a player may be in a channel.
    #[must_use]
    pub fn may_join(&self, id: CreatureId, channel: Channel) -> bool {
        match channel {
            Channel::Guild => self.guild_heard(id).is_some(),
            Channel::Party => self.party_of(id).is_some(),
            Channel::Own(number) => self.is_welcome(id, number),
            Channel::Team(number) => self.is_on_team(id, number),
            _ => true,
        }
    }

    /// Whether what one says in a channel is for the other.
    #[must_use]
    pub fn share_channel(&self, one: CreatureId, other: CreatureId, channel: Channel) -> bool {
        match channel {
            _ if one == other => true,
            Channel::Guild => {
                let guild = self.guild_heard(one);
                guild.is_some() && guild == self.guild_heard(other)
            }
            Channel::Party => self.are_companions(one, other),
            _ => true,
        }
    }

    /// The guild whose channel a player may be in: its own, or the one that
    /// invited it.
    fn guild_heard(&self, id: CreatureId) -> Option<u32> {
        let own = self.guild_seat(id).map(|seat| seat.guild);
        own.or_else(|| self.guilds.guests.get(&id).copied())
    }

    /// Lets someone who is not of the guild into its channel, until it leaves
    /// the game.
    ///
    /// ASSUMED(15.40): the manual only says that leaders may do it. Vice leaders
    /// too, and only for who has no guild: all have the same number.
    pub(crate) fn invite_to_guild_channel(&mut self, id: CreatureId, other: CreatureId) {
        let (Some(guild), Some((_, who))) = (self.guild_seat(id), self.guest(other)) else {
            return;
        };
        let guild = guild.guild;
        if !self.is_officer(id) || self.guild_heard(other) == Some(guild) {
            return;
        }
        if self.guild_seat(other).is_some() {
            return self.refuse(id, crate::Refusal::NotPossible);
        }
        self.leave_guild_channel(other);
        self.guilds.guests.insert(other, guild);
        let name = self.guild(guild).map_or("", |guild| &guild.name);
        let text = format!("You have been invited to the channel of {name}.");
        self.tell(other, MessageKind::PartyNews, &text);
        let text = format!("{who} has been invited.");
        self.tell(id, MessageKind::PartyNews, &text);
        self.emit(GameEvent::ChannelNews {
            by: id,
            channel: Channel::Guild,
            who,
            news: ChannelNews::Invited,
        });
    }

    pub(crate) fn exclude_from_guild_channel(&mut self, id: CreatureId, other: CreatureId) {
        let guild = self.guild_seat(id).map(|seat| seat.guild);
        let guest = self.guilds.guests.get(&other).copied();
        let Some((_, who)) = self.guest(other).filter(|_| guest.is_some()) else {
            return;
        };
        if !self.is_officer(id) || guest != guild {
            return;
        }
        self.leave_guild_channel(other);
        let text = format!("{who} has been excluded.");
        self.tell(id, MessageKind::PartyNews, &text);
        self.emit(GameEvent::ChannelNews {
            by: id,
            channel: Channel::Guild,
            who,
            news: ChannelNews::Excluded,
        });
    }

    fn leave_guild_channel(&mut self, id: CreatureId) {
        if self.guilds.guests.remove(&id).is_some() {
            self.emit(GameEvent::ChannelTaken {
                id: Some(id),
                number: Channel::Guild.number(),
            });
        }
    }

    pub(crate) fn forget_guest(&mut self, id: CreatureId) {
        self.guilds.guests.remove(&id);
    }

    /// Opens a channel for a player.
    pub fn offer_channel(&mut self, id: CreatureId, channel: Channel) {
        if self.may_join(id, channel) {
            self.emit(GameEvent::ChannelOffered { id, channel });
        }
    }

    /// The members of a guild who are in the world.
    pub fn guild_members(&self, guild: u32) -> impl Iterator<Item = CreatureId> + '_ {
        self.players()
            .filter(move |(_, creature)| {
                let seat = creature.player().and_then(|player| player.guild.as_ref());
                seat.is_some_and(|seat| seat.guild == guild)
            })
            .map(|(id, _)| id)
    }

    /// Whether two players are in the same guild.
    #[must_use]
    pub fn are_mates(&self, one: CreatureId, other: CreatureId) -> bool {
        let guild = |id| self.guild_seat(id).map(|seat| seat.guild);
        guild(one).is_some_and(|one| guild(other) == Some(one))
    }

    /// The war between two guilds, in any order.
    fn war_between(&self, one: u32, other: u32) -> Option<&GuildWar> {
        self.current_wars()
            .find(|war| war.guilds == [one, other] || war.guilds == [other, one])
    }

    fn current_wars(&self) -> impl Iterator<Item = &GuildWar> {
        let now = self.unix_time();
        let wars = self.guilds.wars.values();
        wars.filter(move |war| war.ends_at == 0 || war.ends_at > now)
    }

    /// Whether the guilds of two players are at war with each other.
    #[must_use]
    pub fn are_at_war(&self, one: CreatureId, other: CreatureId) -> bool {
        let guild = |id| self.guild_seat(id).map(|seat| seat.guild);
        let guilds = guild(one).zip(guild(other));
        guilds.is_some_and(|(one, other)| self.war_between(one, other).is_some())
    }

    /// The emblem one player sees beside the name of another.
    /// ASSUMED(15.40): when each one is shown is as in Canary.
    #[must_use]
    pub fn emblem_seen(&self, viewer: CreatureId, id: CreatureId) -> Emblem {
        let Some(guild) = self.guild_seat(id).map(|seat| seat.guild) else {
            return Emblem::None;
        };
        let mates = self.are_mates(viewer, id);
        let fights = self.current_wars().any(|war| war.guilds.contains(&guild));
        match (fights, mates) {
            (false, true) => Emblem::Member,
            (false, false) => Emblem::Other,
            (true, true) => Emblem::Ally,
            (true, false) if self.are_at_war(viewer, id) => Emblem::Enemy,
            (true, false) => Emblem::Neutral,
        }
    }

    /// Changes the message of the guild of a player.
    ///
    /// # Errors
    /// Fails for those who do not answer for a guild.
    pub fn write_motto(&mut self, id: CreatureId, text: &str) -> Result<(), Refusal> {
        if !self.is_officer(id) {
            return Err(Refusal::NotPossible);
        }
        let guild = self.guild_seat(id).ok_or(Refusal::NotPossible)?.guild;
        self.set_motto(guild, text);
        Ok(())
    }

    pub fn set_motto(&mut self, guild: u32, text: &str) {
        let Some(known) = self.guilds.all.get_mut(&guild) else {
            return;
        };
        let text: String = text
            .chars()
            .filter(|&letter| letter == '\n' || !letter.is_control())
            .take(LONGEST_MOTTO)
            .collect();
        let text: Box<str> = text.trim().into();
        known.motto.clone_from(&text);
        self.guilds.changes.push(GuildChange::Motto { guild, text });
        self.emit(GameEvent::MottoChanged { guild });
    }

    /// Puts gold from the bank of a player in the bank of its guild.
    ///
    /// # Errors
    /// Fails without a guild or that much gold.
    pub fn give_to_guild(&mut self, id: CreatureId, amount: u64) -> Result<(), Refusal> {
        let guild = self.guild_of(id).ok_or(Refusal::NotPossible)?;
        let (guild, gold) = (guild.id, guild.bank);
        let gold = gold.checked_add(amount).ok_or(Refusal::NotPossible)?;
        self.withdraw_from_bank(id, amount)?;
        self.set_guild_bank(guild, gold);
        Ok(())
    }

    /// Puts gold from the bank of a guild in the bank of who answers for it.
    ///
    /// # Errors
    /// Fails for the others, and without that much gold.
    pub fn take_from_guild(&mut self, id: CreatureId, amount: u64) -> Result<(), Refusal> {
        let (guild, left) = self.guild_funds(id, amount)?;
        let bank = self.bank(id).checked_add(amount);
        let bank = bank.ok_or(Refusal::NotPossible)?;
        self.set_guild_bank(guild, left);
        self.set_bank(id, bank);
        Ok(())
    }

    /// Moves gold from the bank of a guild to the one of another. Whoever asks
    /// for it has to [answer](Self::is_officer) for the first.
    ///
    /// # Errors
    /// Fails without that much gold.
    pub fn send_to_guild(&mut self, from: u32, to: u32, amount: u64) -> Result<(), Refusal> {
        let bank = |guild| self.guild(guild).map(|guild| guild.bank);
        let (here, there) = bank(from).zip(bank(to)).ok_or(Refusal::NotPossible)?;
        let left = here.checked_sub(amount).ok_or(Refusal::NotEnoughMoney)?;
        let there = there.checked_add(amount).ok_or(Refusal::NotPossible)?;
        if from == to {
            return Err(Refusal::NotPossible);
        }
        self.set_guild_bank(from, left);
        self.set_guild_bank(to, there);
        Ok(())
    }

    /// The guild an officer may spend from, and what would be left.
    fn guild_funds(&self, id: CreatureId, amount: u64) -> Result<(u32, u64), Refusal> {
        if !self.is_officer(id) {
            return Err(Refusal::NotPossible);
        }
        let guild = self.guild_of(id).ok_or(Refusal::NotPossible)?;
        let left = guild.bank.checked_sub(amount);
        Ok((guild.id, left.ok_or(Refusal::NotEnoughMoney)?))
    }

    pub fn set_guild_bank(&mut self, guild: u32, gold: u64) {
        if let Some(known) = self.guilds.all.get_mut(&guild) {
            known.bank = gold;
            self.guilds.banks.insert(guild);
            self.emit(GameEvent::GuildBankChanged { guild });
        }
    }

    /// Counts the death of a player for the war between two guilds.
    pub(crate) fn count_war_kill(&mut self, killer: CreatureId, victim: CreatureId) {
        let guild = |id| self.guild_seat(id).map(|seat| seat.guild);
        let Some((by, of)) = guild(killer).zip(guild(victim)) else {
            return;
        };
        let Some(war) = self.war_between(by, of).map(|war| war.id) else {
            return;
        };
        let at = self.unix_time();
        let name = |id| self.creature(id).map(|creature| creature.name.clone());
        let Some((killer, victim)) = name(killer).zip(name(victim)) else {
            return;
        };
        let guild_name = |id| self.guild(id).map(|guild| guild.name.clone());
        let Some((winners, losers)) = guild_name(by).zip(guild_name(of)) else {
            return;
        };
        let Some(war) = self.guilds.wars.get_mut(&war) else {
            return;
        };
        let mut counts = war.guilds.iter().zip(&mut war.kills);
        if let Some((_, count)) = counts.find(|(guild, _)| **guild == by) {
            *count = count.saturating_add(1);
        }
        let war = *war;
        let kills = |guild| {
            let mut counts = war.guilds.iter().zip(war.kills);
            counts
                .find(|(known, _)| **known == guild)
                .map_or(0, |(_, count)| count)
        };
        let limit = match war.kill_limit {
            0 => String::new(),
            limit => format!(" (frags limit: {limit})"),
        };
        let text = format!(
            "{victim} was killed by {killer}. The new score is: {losers} {}:{} {winners}{limit}",
            kills(of),
            kills(by),
        );
        self.guilds.changes.push(GuildChange::Kill {
            war: war.id,
            by,
            killer: killer.as_ref().into(),
            victim: victim.as_ref().into(),
            at,
        });
        for guild in war.guilds {
            let members: Vec<_> = self.guild_members(guild).collect();
            for member in members {
                self.tell(member, MessageKind::Guild, &text);
            }
        }
        if war.kill_limit > 0 && kills(by) >= war.kill_limit {
            self.end_war(war.id, at);
            let text = format!("{winners} has just won the war against {losers}.");
            let everyone: Vec<_> = self.players().map(|(id, _)| id).collect();
            for id in everyone {
                self.tell(id, MessageKind::Event, &text);
            }
        }
    }

    fn end_war(&mut self, war: u32, at: u64) {
        let Some(over) = self.guilds.wars.remove(&war) else {
            return;
        };
        self.guilds.changes.push(GuildChange::WarOver { war, at });
        for guild in over.guilds {
            self.emit(GameEvent::EmblemsChanged { guild });
        }
    }

    /// Whether something about guilds has to be saved.
    #[must_use]
    pub fn has_guild_changes(&self) -> bool {
        !self.guilds.changes.is_empty() || !self.guilds.banks.is_empty()
    }

    /// What changed since the last call. The banks have to be saved along with
    /// the [traders](Self::take_traders), who put gold in them or took it.
    pub fn take_guild_changes(&mut self) -> Vec<GuildChange> {
        let mut changes = std::mem::take(&mut self.guilds.changes);
        let banks = std::mem::take(&mut self.guilds.banks);
        changes.extend(banks.into_iter().filter_map(|guild| {
            let gold = self.guild(guild)?.bank;
            Some(GuildChange::Bank { guild, gold })
        }));
        changes
    }
}
