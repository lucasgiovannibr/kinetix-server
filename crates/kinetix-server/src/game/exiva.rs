// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Whom players let find them with a spell.

use kinetix_db::{LoadError, StoredExiva};
use kinetix_game::{CreatureId, ExivaRules, MOST_NAMED, World};
use kinetix_protocol::{self as protocol, ExivaView};
use tracing::warn;

use super::{Game, mail::Sought, session::Session};

/// Names one player may have looked for at once.
const MOST_SOUGHT: usize = 20;

impl Game {
    pub(super) fn change_exiva(&mut self, id: CreatureId, asked: &ExivaView) {
        let mut world = self.world.borrow_mut();
        if !world.realm.is_peaceful() {
            return;
        }
        let same = |one: &str, other: &str| one.eq_ignore_ascii_case(other.trim());
        let mut found = Vec::new();
        let mut absent = Vec::new();
        for name in asked.players_added.iter().take(MOST_NAMED) {
            let present = world.player_named(name.trim());
            let present = present.and_then(|other| world.creature(other));
            match present.and_then(|it| Some((it.player()?.character, it.name.as_ref().into()))) {
                Some(player) => found.push(player),
                None => absent.push(name.trim().to_owned()),
            }
        }
        let guilds = asked.guilds_added.iter().take(MOST_NAMED);
        let guilds: Vec<(u32, Box<str>)> = guilds
            .filter_map(|name| world.guild_named(name))
            .map(|guild| (guild.id, guild.name.as_ref().into()))
            .collect();
        let unknown_guild = guilds.len() < asked.guilds_added.len();
        let Some(rules) = rules_mut(&mut world, id) else {
            return;
        };
        let remove = |list: &mut Vec<(u32, Box<str>)>, names: &[String]| {
            let gone = |it: &(u32, Box<str>)| names.iter().any(|name| same(&it.1, name));
            let removed: Vec<_> = list
                .iter()
                .filter(|it| gone(it))
                .map(|it| it.1.to_string())
                .collect();
            list.retain(|it| !gone(it));
            removed
        };
        rules.everyone = asked.everyone;
        rules.guild = asked.guild;
        rules.party = asked.party;
        rules.friends = asked.friends;
        rules.listed_players = asked.listed_players;
        rules.listed_guilds = asked.listed_guilds;
        let players_removed = remove(&mut rules.players, &asked.players_removed);
        let guilds_removed = remove(&mut rules.guilds, &asked.guilds_removed);
        let players_added = add(&mut rules.players, found);
        let guilds_added = add(&mut rules.guilds, guilds);
        let answer = ExivaView {
            players_added,
            players_removed,
            guilds_added,
            guilds_removed,
            ..flags(rules)
        };
        drop(world);
        self.answer_exiva(id, &answer);
        if unknown_guild {
            self.notify(id, "A guild with this name does not exist.");
        }
        for name in absent {
            // Every search is a question to the database.
            let waiting = self.seeking.entry(id).or_default();
            if *waiting >= MOST_SOUGHT {
                break;
            }
            *waiting += 1;
            let find = self.storage.find(name);
            self.seeks
                .spawn(async move { (Sought::Listed(id), find.await) });
        }
    }

    /// Someone to be listed was looked for in the database.
    pub(super) fn finish_listing(
        &mut self,
        id: CreatureId,
        found: Result<Option<kinetix_core::Tenant>, LoadError>,
    ) {
        self.sought_one(id);
        match found {
            Ok(Some(found)) => {
                let mut world = self.world.borrow_mut();
                let Some(rules) = rules_mut(&mut world, id) else {
                    return;
                };
                let added = add(&mut rules.players, vec![(found.character, found.name)]);
                let answer = ExivaView {
                    players_added: added,
                    ..flags(rules)
                };
                drop(world);
                self.answer_exiva(id, &answer);
            }
            Ok(None) => self.notify(id, "A player with this name does not exist."),
            Err(problem) => {
                warn!("could not look for who to list: {problem}");
                self.notify(
                    id,
                    "This is not possible right now. Please try again later.",
                );
            }
        }
    }

    fn answer_exiva(&self, id: CreatureId, answer: &ExivaView) {
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::exiva_options(writer, answer));
        }
    }
}

fn rules_mut(world: &mut World, id: CreatureId) -> Option<&mut ExivaRules> {
    Some(&mut world.creature_mut(id)?.player_mut()?.exiva)
}

/// Lists those who are not there yet, while there is room. Returns their names.
fn add(list: &mut Vec<(u32, Box<str>)>, new: Vec<(u32, Box<str>)>) -> Vec<String> {
    let mut added = Vec::new();
    for (number, name) in new {
        if list.len() < MOST_NAMED && list.iter().all(|it| it.0 != number) {
            added.push(name.to_string());
            list.push((number, name));
        }
    }
    added
}

fn flags(rules: &ExivaRules) -> ExivaView {
    ExivaView {
        everyone: rules.everyone,
        guild: rules.guild,
        party: rules.party,
        friends: rules.friends,
        listed_players: rules.listed_players,
        listed_guilds: rules.listed_guilds,
        ..ExivaView::default()
    }
}

/// Everything, for who has just come.
pub fn write_options(session: &mut Session, world: &World, id: CreatureId) {
    let player = world.creature(id).and_then(kinetix_game::Creature::player);
    let Some(rules) = player.map(|player| &player.exiva) else {
        return;
    };
    let names = |list: &[(u32, Box<str>)]| list.iter().map(|it| it.1.to_string()).collect();
    let view = ExivaView {
        players_added: names(&rules.players),
        guilds_added: names(&rules.guilds),
        ..flags(rules)
    };
    session.write(|writer| protocol::exiva_options(writer, &view));
}

pub fn rules_from(stored: &StoredExiva) -> ExivaRules {
    let has = |bit: u8| stored.allowed & 1 << bit != 0;
    let list = |names: &[(u32, String)]| {
        let names = names.iter().take(MOST_NAMED);
        names
            .map(|(number, name)| (*number, name.as_str().into()))
            .collect()
    };
    ExivaRules {
        everyone: has(0),
        guild: has(1),
        party: has(2),
        friends: has(3),
        listed_players: has(4),
        listed_guilds: has(5),
        players: list(&stored.characters),
        guilds: list(&stored.guilds),
    }
}

/// In the order of the numbers, as the database gives them back.
pub fn stored_rules(rules: &ExivaRules) -> StoredExiva {
    let list = |names: &[(u32, Box<str>)]| {
        let names = names.iter();
        let mut names: Vec<_> = names.map(|(it, name)| (*it, name.to_string())).collect();
        names.sort_unstable();
        names
    };
    let flags = [
        rules.everyone,
        rules.guild,
        rules.party,
        rules.friends,
        rules.listed_players,
        rules.listed_guilds,
    ];
    let flags = flags.into_iter().rev();
    StoredExiva {
        allowed: flags.fold(0, |bits, set| bits << 1 | u8::from(set)),
        characters: list(&rules.players),
        guilds: list(&rules.guilds),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn who_never_chose_is_as_the_database_says() {
        let rules = ExivaRules::default();
        assert_eq!(stored_rules(&rules), StoredExiva::default());
        assert_eq!(rules_from(&StoredExiva::default()), rules);
    }
}
