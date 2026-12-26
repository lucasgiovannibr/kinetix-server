// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The list of friends of an account, and who of them is in the world.

use crate::{Creature, CreatureId, GameEvent, MessageKind, World};

/// Groups every account has.
pub const COMMON_GROUPS: [&str; 3] = ["Enemies", "Friends", "Trading Partners"];
/// Groups a premium account may add. This and how many names fit are in the
/// official manual, and the client lists them among what premium gives.
const OWN_GROUPS: usize = 5;
const MOST_FREE: usize = 20;
const MOST_PREMIUM: usize = 100;
/// Characters in a description and in the name of a group.
const MOST_WRITTEN: usize = 128;
const LONGEST_GROUP: usize = 32;
/// Icons the client has.
const ICONS: u8 = 11;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Friend {
    /// Of the character in the database.
    pub character: u32,
    pub name: Box<str>,
    pub description: Box<str>,
    pub icon: u8,
    /// Whether to tell when it comes and goes.
    pub notify: bool,
    /// One bit for each group, the first one for group 1.
    pub groups: u8,
}

impl Friend {
    pub fn group_numbers(&self) -> impl Iterator<Item = u8> + '_ {
        (1..=8).filter(|number| self.groups >> (number - 1) & 1 == 1)
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Friends {
    pub list: Vec<Friend>,
    /// Groups the account made, with their numbers.
    pub groups: Vec<(u8, Box<str>)>,
}

impl Friends {
    /// Groups still to be made.
    #[must_use]
    pub fn free_groups(&self, premium: bool) -> u8 {
        let most = if premium { OWN_GROUPS } else { 0 };
        u8::try_from(most.saturating_sub(self.groups.len())).unwrap_or(0)
    }
}

/// Whether someone is in the world, as friends see it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Presence {
    Away,
    Here,
    /// Uses an exercise weapon on a dummy.
    Training,
}

impl Presence {
    fn of(player: &crate::Player) -> Self {
        match player.trains {
            true => Self::Training,
            false => Self::Here,
        }
    }
}

fn shortened(text: &str, most: usize) -> Box<str> {
    text.chars()
        .filter(|it| !it.is_control())
        .take(most)
        .collect()
}

impl World {
    #[must_use]
    pub fn friends(&self, id: CreatureId) -> Option<&Friends> {
        Some(&self.creature(id)?.player()?.friends)
    }

    fn friends_mut(&mut self, id: CreatureId) -> Option<&mut Friends> {
        let player = self.creature_mut(id)?.player_mut()?;
        Some(&mut player.friends)
    }

    fn has_premium(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.is_premium(self.unix_time()))
    }

    /// What the list of `viewer` shows about a character.
    #[must_use]
    pub fn presence(&self, character: u32, viewer: CreatureId) -> Presence {
        self.player_of(character)
            .filter(|&there| !self.hides_from(there, viewer))
            .and_then(|there| self.creature(there)?.player())
            .map_or(Presence::Away, Presence::of)
    }

    /// Adds a character to the list of a player.
    pub fn befriend(&mut self, id: CreatureId, character: u32, name: &str) {
        let most = if self.has_premium(id) {
            MOST_PREMIUM
        } else {
            MOST_FREE
        };
        let Some(friends) = self.friends_mut(id) else {
            return;
        };
        let refusal = if friends.list.iter().any(|it| it.character == character) {
            "This player is already in your list."
        } else if friends.list.len() >= most {
            "You cannot add more buddies."
        } else {
            friends.list.push(Friend {
                character,
                name: name.into(),
                ..Friend::default()
            });
            friends.list.sort_unstable_by_key(|friend| friend.character);
            return self.emit(GameEvent::FriendShown { id, character });
        };
        self.tell(id, MessageKind::Failure, refusal);
    }

    pub fn unfriend(&mut self, id: CreatureId, character: u32) {
        if let Some(friends) = self.friends_mut(id) {
            friends.list.retain(|friend| friend.character != character);
        }
    }

    /// Changes what a player wrote about a friend.
    pub fn describe_friend(
        &mut self,
        id: CreatureId,
        character: u32,
        (description, icon, notify): (&str, u32, bool),
        groups: &[u8],
    ) {
        let Some(friends) = self.friends_mut(id) else {
            return;
        };
        let known = |number: u8| {
            usize::from(number) <= COMMON_GROUPS.len()
                || friends.groups.iter().any(|group| group.0 == number)
        };
        let bits = groups
            .iter()
            .filter(|&&group| (1..=8).contains(&group) && known(group));
        let bits = bits.fold(0_u8, |bits, group| bits | 1 << (group - 1));
        let found = friends.list.iter_mut().find(|it| it.character == character);
        if let Some(friend) = found {
            friend.description = shortened(description, MOST_WRITTEN);
            friend.icon = u8::try_from(icon)
                .ok()
                .filter(|&icon| icon < ICONS)
                .unwrap_or(0);
            friend.notify = notify;
            friend.groups = bits;
        }
    }

    /// Makes a group, or gives another name to one.
    pub fn name_friend_group(&mut self, id: CreatureId, number: Option<u8>, name: &str) {
        let premium = self.has_premium(id);
        let name = shortened(name.trim(), LONGEST_GROUP);
        let Some(friends) = self.friends_mut(id) else {
            return;
        };
        let same = |other: &str| other.eq_ignore_ascii_case(&name);
        let taken = COMMON_GROUPS.into_iter().any(same)
            || friends.groups.iter().any(|group| same(&group.1));
        let is_common = |number: u8| usize::from(number) <= COMMON_GROUPS.len();
        let refusal = match number {
            _ if name.is_empty() => return,
            Some(number) if is_common(number) => "You cannot rename this group.",
            _ if taken => "A group with this name already exists. Please choose another name.",
            Some(number) => {
                let Some(group) = friends.groups.iter_mut().find(|it| it.0 == number) else {
                    return;
                };
                group.1 = name;
                return self.emit(GameEvent::FriendGroupsChanged { id });
            }
            None if friends.free_groups(premium) == 0 && premium => {
                "You cannot create more VIP groups."
            }
            None if friends.free_groups(premium) == 0 => {
                "You need a premium account to create VIP groups."
            }
            None => {
                let is_free = |number: &u8| friends.groups.iter().all(|it| it.0 != *number);
                let Some(number) = (4..=8).find(is_free) else {
                    return;
                };
                friends.groups.push((number, name));
                friends.groups.sort_unstable();
                return self.emit(GameEvent::FriendGroupsChanged { id });
            }
        };
        self.tell(id, MessageKind::Failure, refusal);
    }

    pub fn remove_friend_group(&mut self, id: CreatureId, number: u8) {
        let Some(friends) = self.friends_mut(id) else {
            return;
        };
        if usize::from(number) <= COMMON_GROUPS.len() {
            return self.tell(id, MessageKind::Failure, "You cannot remove this group.");
        }
        let before = friends.groups.len();
        friends.groups.retain(|group| group.0 != number);
        if friends.groups.len() == before {
            return;
        }
        for friend in &mut friends.list {
            friend.groups &= !(1_u8.checked_shl(u32::from(number) - 1).unwrap_or(0));
        }
        self.emit(GameEvent::FriendGroupsChanged { id });
    }

    /// Tells whoever has a player as a friend that it came or left, or what it
    /// does now.
    pub(crate) fn tell_friends(&mut self, of: CreatureId, is_here: bool) {
        let Some(player) = self.creature(of).and_then(Creature::player) else {
            return;
        };
        let character = player.character;
        let presence = match is_here {
            true => Presence::of(player),
            false => Presence::Away,
        };
        let has_it = |creature: &Creature| {
            creature.player().is_some_and(|player| {
                let mut list = player.friends.list.iter();
                list.any(|friend| friend.character == character)
            })
        };
        // Only the staff knows of those of them who are hidden.
        let friends: Vec<_> = self
            .players()
            .filter(|&(id, creature)| id != of && has_it(creature))
            .filter(|&(id, _)| !self.is_hidden(of) || !is_here || !self.hides_from(of, id))
            .map(|(id, _)| id)
            .collect();
        for id in friends {
            self.emit(GameEvent::FriendMoved {
                id,
                character,
                presence,
            });
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing)]
    use kinetix_core::Position;

    use super::*;
    use crate::{CreatureKind, Player};

    fn player(world: &mut World, name: &str, character: u32) -> CreatureId {
        let mut creature = Creature::new(name, Position::new(100, 100, 7), 100);
        creature.kind = CreatureKind::Player(Box::new(Player {
            character,
            ..Player::default()
        }));
        world.add_creature(creature)
    }

    #[test]
    fn groups_need_premium_and_keep_their_numbers() {
        let mut world = World::default();
        let ana = player(&mut world, "Ana", 1);
        world.befriend(ana, 2, "Bob");
        world.befriend(ana, 2, "Bob");
        assert_eq!(world.friends(ana).unwrap().list.len(), 1);
        world.name_friend_group(ana, None, "Hunters");
        assert!(world.friends(ana).unwrap().groups.is_empty());
        let kept = world.creature_mut(ana).unwrap().player_mut().unwrap();
        kept.premium_until = u32::MAX;
        for name in ["Hunters", "hunters", "friends", "Bankers"] {
            world.name_friend_group(ana, None, name);
        }
        world.name_friend_group(ana, Some(2), "Foes");
        world.describe_friend(ana, 2, ("good", 99, true), &[2, 4, 5, 6, 200, 0]);
        let friend = &world.friends(ana).unwrap().list[0];
        assert_eq!(friend.group_numbers().collect::<Vec<_>>(), [2, 4, 5]);
        assert_eq!(friend.icon, 0);
        world.remove_friend_group(ana, 4);
        world.remove_friend_group(ana, 1);
        let friends = world.friends(ana).unwrap();
        assert_eq!(friends.groups, [(5, "Bankers".into())]);
        assert_eq!(friends.list[0].group_numbers().collect::<Vec<_>>(), [2, 5]);
    }
}
