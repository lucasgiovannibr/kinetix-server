// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Who hears what.

use kinetix_game::{Channel, Creature, CreatureId, Silence};
use kinetix_protocol::{self as protocol, Heard, Message, Speech};

use super::{Game, view};

/// Longest text the client lets a player write.
const LONGEST: usize = 255;
/// How far a normal voice goes, in tiles east or west and north or south.
/// ASSUMED(15.40): all distances and refusals here come from Canary.
const VOICE: (u16, u16) = (8, 6);
const YELL: (u16, u16) = (18, 14);
/// The first rank that answers for the channel of help.
const TUTOR: u8 = 2;
/// Seconds that a tutor silences someone there.
const SILENT_IN_HELP: u32 = 3 * 60;

impl Game {
    pub(super) fn talk(&mut self, id: CreatureId, speech: Speech, text: &str) {
        // Line breaks would let a player imitate messages of the server.
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        let text = text.trim();
        if text.is_empty() || text.chars().count() > LONGEST {
            return;
        }
        if self.call_for_reports(id, text) || self.scripts.say(id, text, self.now()) {
            return;
        }
        if let Err(reason) = self.try_to_talk(id, speech, text) {
            self.notify(id, &reason);
        }
    }

    fn try_to_talk(&mut self, id: CreatureId, speech: Speech, text: &str) -> Result<(), String> {
        const EXHAUSTED: &str = "You are exhausted.";
        let now = self.now();
        let mut world = self.world.borrow_mut();
        let Some(speaker) = world.creature(id) else {
            return Ok(());
        };
        let Some(player) = speaker.player() else {
            return Ok(());
        };
        let (from, level, premium) = (speaker.position(), player.level, player.premium_until != 0);
        let rank = player.rank;
        let to_staff = matches!(&speech, Speech::Private(name) if world.has_staff_named(name));
        let silent = world.silent_for(id, Silence::Everywhere);
        if silent > 0 && !to_staff {
            return Err(format!("You are muted for {silent} seconds."));
        }
        let Some(voice) = world.voice_mut(id) else {
            return Ok(());
        };
        voice
            .speak(now)
            .map_err(|seconds| format!("You are muted for {seconds} seconds."))?;
        let may_yell = !matches!(speech, Speech::Yell) || level == 1 || voice.yell(now);
        drop(world);
        match speech {
            Speech::Say => {
                for listener in self.listeners(id, VOICE, false) {
                    self.tell(id, listener, Heard::Say(from), text);
                }
                self.world.borrow_mut().address(id, text, false);
            }
            Speech::Whisper => {
                for listener in self.listeners(id, VOICE, false) {
                    let close = self
                        .world
                        .borrow()
                        .creature(listener)
                        .is_some_and(|listener| {
                            let place = listener.position();
                            place.x.abs_diff(from.x) <= 1 && place.y.abs_diff(from.y) <= 1
                        });
                    let text = if close { text } else { "pspsps" };
                    self.tell(id, listener, Heard::Whisper(from), text);
                }
            }
            Speech::Yell => {
                if level == 1 {
                    return Err("You may not yell as long as you are on level 1.".into());
                }
                if !may_yell {
                    return Err(EXHAUSTED.into());
                }
                let text = text.to_uppercase();
                for listener in self.listeners(id, YELL, true) {
                    self.tell(id, listener, Heard::Yell(from), &text);
                }
            }
            Speech::Private(name) => {
                let receiver = self.online(id, &name)?;
                self.tell(id, receiver, Heard::Private, text);
                let name = self.name_of(receiver);
                self.notify(id, &format!("Message sent to {name}."));
            }
            Speech::Npc => {
                self.tell(id, id, Heard::Say(from), text);
                self.world.borrow_mut().address(id, text, true);
            }
            Speech::Channel(number) => {
                let channel = Channel::from_number(number).filter(|channel| {
                    let clients = self.clients.get();
                    let session = clients.by_player.get(&id);
                    session.is_some_and(|session| session.channels.contains(channel))
                });
                let Some(channel) = channel else {
                    return Ok(());
                };
                if channel == Channel::Help && rank >= TUTOR {
                    if let Some(name) = text.strip_prefix("!mute ") {
                        return self.silence_in_help(id, name, true);
                    }
                    if let Some(name) = text.strip_prefix("!unmute ") {
                        return self.silence_in_help(id, name, false);
                    }
                }
                if channel == Channel::Help && self.world.borrow().silent_for(id, Silence::Help) > 0
                {
                    return Err(
                        "You are muted from the Help channel for using it inappropriately.".into(),
                    );
                }
                if level == 1 && rank < TUTOR {
                    return Err(
                        "You may not speak into channels as long as you are on level 1.".into(),
                    );
                }
                if channel.is_for_offers() {
                    if level < 20 && !premium {
                        return Err("You may not speak in this channel unless you have reached \
                                    level 20 or your account has premium status."
                            .into());
                    }
                    let mut world = self.world.borrow_mut();
                    if !world.voice_mut(id).is_some_and(|voice| voice.offer(now)) {
                        return Err("You may only place one offer in two minutes.".into());
                    }
                }
                let members: Vec<_> = self
                    .clients
                    .get()
                    .by_player
                    .iter()
                    .filter(|(_, session)| session.channels.contains(&channel))
                    .map(|(&id, _)| id)
                    .filter(|&member| self.world.borrow().share_channel(id, member, channel))
                    .collect();
                let answers = match channel {
                    Channel::Guild => self.world.borrow().is_officer(id),
                    Channel::Help => rank >= TUTOR,
                    _ => false,
                };
                let heard = if answers {
                    Heard::Officer(number)
                } else {
                    Heard::Channel(number)
                };
                for member in members {
                    self.tell(id, member, heard, text);
                }
            }
        }
        Ok(())
    }

    /// A tutor silences someone in the channel of help, or ends that.
    /// ASSUMED(15.40): the words and the time of Canary.
    fn silence_in_help(&mut self, id: CreatureId, name: &str, silent: bool) -> Result<(), String> {
        let other = self.online(id, name)?;
        let mut world = self.world.borrow_mut();
        let rank = |id| {
            let player = world.creature(id).and_then(Creature::player);
            player.map_or(0, |player| player.rank)
        };
        let word = if silent { "mute" } else { "unmute" };
        if rank(id) <= rank(other) {
            return Err(format!("You are not authorized to {word} that player."));
        }
        match (silent, world.silent_for(other, Silence::Help) > 0) {
            (true, true) => return Err("That player is already muted.".into()),
            (false, false) => return Err("That player is not muted.".into()),
            _ => {}
        }
        let seconds = if silent { SILENT_IN_HELP } else { 0 };
        world.silence(other, Silence::Help, seconds);
        drop(world);
        let other = self.name_of(other);
        let news = match silent {
            true => format!(
                "{other} has been muted by {} for using Help Channel inappropriately.",
                self.name_of(id)
            ),
            false => format!("{other} has been unmuted."),
        };
        self.clients.get().announce(Channel::Help, &news);
        Ok(())
    }

    /// Players with a client close enough to hear, the speaker included.
    fn listeners(
        &self,
        speaker: CreatureId,
        (width, height): (u16, u16),
        other_floors: bool,
    ) -> Vec<CreatureId> {
        let world = self.world.borrow();
        let clients = self.clients.get();
        let Some(from) = world.creature(speaker).map(Creature::position) else {
            return Vec::new();
        };
        let floors = if other_floors {
            view::floors_seeing(from.z)
        } else {
            from.z..=from.z
        };
        world
            .creatures_around(from, width.max(height), floors)
            .filter(|&id| clients.by_player.contains_key(&id) && !world.hides_from(speaker, id))
            .filter(|&id| {
                world.creature(id).is_some_and(|listener| {
                    let place = listener.position();
                    place.x.abs_diff(from.x) <= width && place.y.abs_diff(from.y) <= height
                })
            })
            .collect()
    }

    fn tell(&self, speaker: CreatureId, listener: CreatureId, heard: Heard, text: &str) {
        let world = self.world.borrow();
        self.clients
            .get()
            .talk(&world, speaker, listener, heard, text);
    }

    pub(super) fn notify(&self, id: CreatureId, text: &str) {
        self.clients.get().message(id, Message::Failure, text);
    }

    pub(super) fn list_channels(&mut self, id: CreatureId) {
        let world = self.world.borrow();
        let channels = Channel::ALL.into_iter();
        let channels: Vec<_> = channels
            .filter(|&channel| world.may_join(id, channel))
            .chain(world.welcoming_channels(id))
            .map(|channel| (channel.number(), world.channel_name(id, channel)))
            .collect();
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::channels(writer, channels.iter().copied()));
        }
    }

    pub(super) fn open_channel(&mut self, id: CreatureId, number: u16) {
        let world = self.world.borrow();
        let channel = Channel::from_number(number);
        if let Some(channel) = channel.filter(|&channel| world.may_join(id, channel)) {
            self.clients.get().open_channel(&world, id, channel);
        }
    }

    /// Opens the window where the message of the guild is written.
    pub(super) fn edit_motto(&mut self, id: CreatureId) {
        let world = self.world.borrow();
        let Some(guild) = world.guild_of(id).filter(|_| world.is_officer(id)) else {
            return;
        };
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::motto_editor(writer, &guild.motto));
        }
    }

    pub(super) fn close_channel(&mut self, id: CreatureId, number: u16) {
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session
                .channels
                .retain(|channel| channel.number() != number);
        }
        let mut world = self.world.borrow_mut();
        let own = world.own_channel(number).map(|channel| channel.owner);
        let character = world.creature(id).and_then(Creature::player);
        let character = character.map(|player| player.character);
        if own.is_some() && own == character {
            world.close_own_channel(id);
        } else if own.is_some() {
            world.leave_channel(id, number);
        }
    }

    pub(super) fn open_private(&mut self, id: CreatureId, name: &str) {
        match self.online(id, name) {
            Ok(other) if other == id => {
                self.notify(
                    id,
                    "You cannot set up a private message channel with yourself.",
                );
            }
            Ok(other) => {
                let name = self.name_of(other);
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    session.write(|writer| protocol::private_opened(writer, &name));
                }
            }
            Err(reason) => self.notify(id, &reason),
        }
    }

    /// Someone in the world, as far as `asker` may know.
    fn online(&self, asker: CreatureId, name: &str) -> Result<CreatureId, String> {
        let world = self.world.borrow();
        self.players
            .values()
            .copied()
            .find(|&id| {
                world
                    .creature(id)
                    .is_some_and(|player| player.name.eq_ignore_ascii_case(name.trim()))
                    && !world.hides_from(id, asker)
            })
            .ok_or_else(|| "A player with this name is not online.".into())
    }

    fn name_of(&self, id: CreatureId) -> String {
        self.world
            .borrow()
            .creature(id)
            .map_or_else(String::new, |creature| creature.name.to_string())
    }
}
