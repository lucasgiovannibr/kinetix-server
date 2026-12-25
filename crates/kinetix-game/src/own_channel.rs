// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Channels of the chat that players open for whom they invite.

use std::collections::BTreeMap;

use crate::{Channel, Creature, CreatureId, GameEvent, MessageKind, World};

/// Numbers of these channels.
/// ASSUMED(15.40): the range is that of Canary.
const NUMBERS: std::ops::RangeInclusive<u16> = 100..=9999;
/// Most guests of one.
const MOST_GUESTS: usize = 100;

/// What happens in a channel, with the numbers of the client.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChannelNews {
    Joined = 0,
    Left = 1,
    Invited = 2,
    Excluded = 3,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnChannel {
    /// The character it belongs to.
    pub owner: u32,
    pub name: Box<str>,
    /// Characters who may come, with their names.
    pub guests: Vec<(u32, Box<str>)>,
}

pub(crate) type OwnChannels = BTreeMap<u16, OwnChannel>;

impl World {
    #[must_use]
    pub fn own_channel(&self, number: u16) -> Option<&OwnChannel> {
        self.own_channels.get(&number)
    }

    fn channel_owned_by(&self, id: CreatureId) -> Option<u16> {
        let owner = self.creature(id)?.player()?.character;
        let mut channels = self.own_channels.iter();
        Some(*channels.find(|(_, it)| it.owner == owner)?.0)
    }

    pub(crate) fn is_welcome(&self, id: CreatureId, number: u16) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        let (Some(player), Some(channel)) = (player, self.own_channel(number)) else {
            return false;
        };
        let character = player.character;
        channel.owner == character || channel.guests.iter().any(|it| it.0 == character)
    }

    /// Channels of others, or its own, that a player may be in.
    pub fn welcoming_channels(&self, id: CreatureId) -> impl Iterator<Item = Channel> + '_ {
        let numbers = self.own_channels.keys().copied();
        let numbers = numbers.filter(move |&number| self.is_welcome(id, number));
        numbers.map(Channel::Own).chain(self.team_channels(id))
    }

    /// Opens the channel of a player, which only premium accounts have.
    pub fn open_own_channel(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let Some(player) = creature.player() else {
            return;
        };
        if !player.is_premium(self.unix_time()) {
            return self.refuse(id, crate::Refusal::NotPossible);
        }
        let (owner, name) = (player.character, format!("{}'s Channel", creature.name));
        let number = self.channel_owned_by(id).or_else(|| {
            let mut numbers = NUMBERS;
            numbers.find(|number| !self.own_channels.contains_key(number))
        });
        let Some(number) = number else {
            return;
        };
        self.own_channels.entry(number).or_insert(OwnChannel {
            owner,
            name: name.into(),
            guests: Vec::new(),
        });
        self.offer_channel(id, Channel::Own(number));
    }

    /// Lets another player into the channel of this one, or of its guild.
    pub fn invite_to(&mut self, id: CreatureId, channel: Channel, other: CreatureId) {
        match channel {
            Channel::Guild => self.invite_to_guild_channel(id, other),
            _ => self.invite_to_channel(id, other),
        }
    }

    /// Sends another player away from there.
    pub fn exclude_from(&mut self, id: CreatureId, channel: Channel, other: CreatureId) {
        match channel {
            Channel::Guild => self.exclude_from_guild_channel(id, other),
            _ => self.exclude_from_channel(id, other),
        }
    }

    fn invite_to_channel(&mut self, id: CreatureId, other: CreatureId) {
        let (Some(number), Some(guest)) = (self.channel_owned_by(id), self.guest(other)) else {
            return;
        };
        let Some(channel) = self.own_channels.get_mut(&number) else {
            return;
        };
        let known = channel.guests.iter().any(|it| it.0 == guest.0);
        if id == other || known || channel.guests.len() >= MOST_GUESTS {
            return;
        }
        channel.guests.push(guest.clone());
        let player = self.creature(id).and_then(Creature::player);
        let their = match player.is_some_and(|player| player.is_male) {
            true => "his",
            false => "her",
        };
        let name = self
            .creature(id)
            .map_or_else(String::new, |it| it.name.to_string());
        let text = format!("{name} invites you to {their} private chat channel.");
        self.tell(other, MessageKind::PartyNews, &text);
        let text = format!("{} has been invited.", guest.1);
        self.tell(id, MessageKind::PartyNews, &text);
        self.emit(GameEvent::ChannelNews {
            by: id,
            channel: Channel::Own(number),
            who: guest.1,
            news: ChannelNews::Invited,
        });
    }

    /// Sends another player away from the channel of this one.
    fn exclude_from_channel(&mut self, id: CreatureId, other: CreatureId) {
        let (Some(number), Some(guest)) = (self.channel_owned_by(id), self.guest(other)) else {
            return;
        };
        let Some(channel) = self.own_channels.get_mut(&number) else {
            return;
        };
        let before = channel.guests.len();
        channel.guests.retain(|it| it.0 != guest.0);
        if channel.guests.len() == before {
            return;
        }
        let text = format!("{} has been excluded.", guest.1);
        self.tell(id, MessageKind::PartyNews, &text);
        self.emit(GameEvent::ChannelTaken {
            id: Some(other),
            number,
        });
        self.emit(GameEvent::ChannelNews {
            by: id,
            channel: Channel::Own(number),
            who: guest.1,
            news: ChannelNews::Excluded,
        });
    }

    pub(crate) fn guest(&self, id: CreatureId) -> Option<(u32, Box<str>)> {
        let creature = self.creature(id)?;
        Some((creature.player()?.character, creature.name.as_ref().into()))
    }

    /// The owner closed its channel or left the world: nobody stays in it.
    pub fn close_own_channel(&mut self, id: CreatureId) {
        if let Some(number) = self.channel_owned_by(id) {
            self.own_channels.remove(&number);
            self.emit(GameEvent::ChannelTaken { id: None, number });
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use kinetix_core::Position;

    use super::*;
    use crate::CreatureKind;

    fn player(world: &mut World, name: &str, character: u32) -> CreatureId {
        let mut creature = Creature::new(name, Position::new(100, 100, 7), 100);
        creature.kind = CreatureKind::Player(Box::new(crate::Player {
            character,
            premium_until: u32::MAX,
            ..crate::Player::default()
        }));
        world.add_creature(creature)
    }

    #[test]
    fn only_guests_come_in_and_all_leave_with_the_owner() {
        let mut world = World::default();
        let ana = player(&mut world, "Ana", 1);
        let bob = player(&mut world, "Bob", 2);
        world.open_own_channel(ana);
        world.open_own_channel(ana);
        let channel = Channel::Own(100);
        assert_eq!(world.welcoming_channels(ana).collect::<Vec<_>>(), [channel]);
        assert!(!world.may_join(bob, channel));
        world.invite_to_channel(bob, ana);
        world.invite_to(ana, channel, bob);
        assert!(world.may_join(bob, channel));
        assert_eq!(world.channel_name(bob, channel), "Ana's Channel");
        world.exclude_from(ana, channel, bob);
        assert!(!world.may_join(bob, channel));
        world.invite_to(ana, channel, bob);
        world.remove_creature(ana);
        assert!(!world.may_join(bob, channel));
    }
}
