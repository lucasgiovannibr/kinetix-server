// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The list of friends of a player and the windows of chat it opens itself.

use kinetix_game::{COMMON_GROUPS, Channel, CreatureId, Friend, Presence, World};
use kinetix_protocol::{self as protocol, FriendRequest, FriendStatus, FriendView};
use tracing::warn;

use super::{Game, mail::Sought, session::Session};

/// Searches of names one player may be waiting for.
pub(super) const MOST_SOUGHT: usize = 3;

impl Game {
    pub(super) fn act_on_friends(&mut self, id: CreatureId, request: FriendRequest) {
        let mut world = self.world.borrow_mut();
        match request {
            FriendRequest::Remove(character) => world.unfriend(id, character),
            FriendRequest::Describe {
                character,
                description,
                icon,
                notify,
                groups,
            } => world.describe_friend(id, character, (&description, icon, notify), &groups),
            FriendRequest::AddGroup(name) => world.name_friend_group(id, None, &name),
            FriendRequest::RenameGroup(number, name) => {
                world.name_friend_group(id, Some(number), &name);
            }
            FriendRequest::RemoveGroup(number) => world.remove_friend_group(id, number),
            FriendRequest::Add(name) => {
                let present = world.player_named(&name);
                let present = present.and_then(|other| world.creature(other));
                let present = present
                    .and_then(|other| Some((other.player()?.character, other.name.to_string())));
                if let Some((character, name)) = present {
                    return world.befriend(id, character, &name);
                }
                drop(world);
                self.seek_friend(id, name);
            }
        }
    }

    fn seek_friend(&mut self, id: CreatureId, name: String) {
        // Every search is a question to the database.
        let waiting = self.seeking.entry(id).or_default();
        if *waiting >= MOST_SOUGHT {
            return;
        }
        *waiting += 1;
        let find = self.storage.find(name.trim().to_owned());
        self.seeks
            .spawn(async move { (Sought::Friend(id), find.await) });
    }

    /// A search of a player is over.
    pub(super) fn sought_one(&mut self, id: CreatureId) {
        if let Some(waiting) = self.seeking.get_mut(&id) {
            *waiting = waiting.saturating_sub(1);
            if *waiting == 0 {
                self.seeking.remove(&id);
            }
        }
    }

    pub(super) fn finish_seeking(
        &mut self,
        id: CreatureId,
        found: Result<Option<kinetix_core::Tenant>, kinetix_db::LoadError>,
    ) {
        self.sought_one(id);
        match found {
            Ok(Some(found)) => {
                let mut world = self.world.borrow_mut();
                world.befriend(id, found.character, &found.name);
            }
            Ok(None) => self.notify(id, "A player with this name does not exist."),
            Err(problem) => {
                warn!("could not look for a friend: {problem}");
                self.notify(
                    id,
                    "This is not possible right now. Please try again later.",
                );
            }
        }
    }
}

pub fn write_groups(session: &mut Session, world: &World, id: CreatureId) {
    let Some(friends) = world.friends(id) else {
        return;
    };
    let player = world.creature(id).and_then(kinetix_game::Creature::player);
    let premium = player.is_some_and(|player| player.is_premium(world.unix_time()));
    let common = (1..)
        .zip(COMMON_GROUPS)
        .map(|(number, name)| (number, name, false));
    let own = friends.groups.iter();
    let own = own.map(|(number, name)| (*number, name.as_ref(), true));
    let groups: Vec<_> = common.chain(own).collect();
    let free = friends.free_groups(premium);
    session.write(|writer| protocol::friend_groups(writer, &groups, free));
}

pub fn status(presence: Presence) -> FriendStatus {
    match presence {
        Presence::Away => FriendStatus::Offline,
        Presence::Here => FriendStatus::Online,
        Presence::Training => FriendStatus::Training,
    }
}

fn write_one(session: &mut Session, world: &World, viewer: CreatureId, friend: &Friend) {
    let view = FriendView {
        character: friend.character,
        name: &friend.name,
        description: &friend.description,
        icon: friend.icon,
        notify: friend.notify,
        status: status(world.presence(friend.character, viewer)),
    };
    session.write(|writer| protocol::friend(writer, view, friend.group_numbers()));
}

pub fn write_friend(session: &mut Session, world: &World, id: CreatureId, character: u32) {
    let friends = world.friends(id).map_or(&[][..], |it| &it.list);
    if let Some(friend) = friends.iter().find(|it| it.character == character) {
        write_one(session, world, id, friend);
    }
}

/// Everything, for who has just come.
pub fn write_friends(session: &mut Session, world: &World, id: CreatureId) {
    write_groups(session, world, id);
    for friend in world.friends(id).map_or(&[][..], |it| &it.list) {
        write_one(session, world, id, friend);
    }
}

/// Opens the channel of a player, for itself or for a guest.
/// Opens a channel. Only its owner sees who may come to it.
pub fn write_channel(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    channel: Channel,
    present: &[&str],
) {
    let number = channel.number();
    let creature = world.creature(id);
    let character = creature.and_then(|it| it.player()).map(|it| it.character);
    let own = world
        .own_channel(number)
        .filter(|own| character == Some(own.owner));
    let guests: Vec<_> = own.map_or_else(Vec::new, |own| {
        own.guests.iter().map(|(_, name)| name.as_ref()).collect()
    });
    let about = (number, world.channel_name(id, channel), own.is_some());
    session.write(|writer| protocol::channel_opened(writer, about, present, &guests));
}
