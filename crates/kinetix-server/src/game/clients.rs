// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The clients in the world, and what each of them is told.

use std::{
    cell::{RefCell, RefMut},
    collections::{HashMap, HashSet},
};

use kinetix_core::Position;
use kinetix_game::{Channel, ChannelNews, Creature, CreatureId, Feat, GameEvent, World};
use kinetix_lua::Audience;
use kinetix_protocol::{
    self as protocol, Banner, Companion, Counted, Heard, MAX_THINGS, Message, Writer,
    container_closed,
};

use super::{
    forge, friends, handling, houses, hunt, imbuing, inspect, podium, proficiency, profile,
    session::Session, status, team, trade, view, wheel,
};

/// Farthest a tile can be from a player who sees it: 9 tiles, plus one for
/// each of the 7 floors between them.
pub const FARTHEST_VIEW: u16 = 9 + 7;

/// The clients, shared by the game and the scripts it runs. They are borrowed
/// only while messages are written, which runs no script.
#[derive(Default)]
pub struct Clients(RefCell<Sessions>);

fn banner_of(feat: &Feat) -> Banner<'_> {
    match feat {
        Feat::Moment(moment) => Banner::Moment(*moment as u8),
        Feat::Achievement(name) => Banner::Achievement(name),
        Feat::Title(name) => Banner::Title(name),
        Feat::Level(level) => Banner::Level(u16::try_from(*level).unwrap_or(u16::MAX)),
        Feat::Skill(skill, level) => Banner::Skill(*skill, *level),
        Feat::Beast { race, stage } => Banner::Beast(*race, *stage),
        Feat::Boss { race, stage } => Banner::Boss(*race, *stage),
        Feat::Look { look, name, kind } => Banner::Look(*look, name, *kind),
        Feat::Spell(spell) => Banner::Spell(*spell),
    }
}

impl Clients {
    pub fn get(&self) -> RefMut<'_, Sessions> {
        self.0.borrow_mut()
    }
}

impl Audience for Clients {
    fn tell(&self, world: &World, events: Vec<GameEvent>) {
        self.get().tell(world, events);
    }
}

#[derive(Default)]
pub struct Sessions {
    /// Clients by the creature they control.
    pub by_player: HashMap<CreatureId, Session>,
    pub quotes: super::report::Quotes,
}

impl Sessions {
    pub fn message(&mut self, id: CreatureId, kind: Message, text: &str) {
        if let Some(session) = self.by_player.get_mut(&id) {
            session.write(|writer| protocol::message(writer, kind, text));
        }
    }

    pub fn talk(
        &mut self,
        world: &World,
        speaker: CreatureId,
        listener: CreatureId,
        heard: Heard,
        text: &str,
    ) {
        let Some(creature) = world.creature(speaker) else {
            return;
        };
        let level = creature.player().map_or(0, |player| player.level);
        let level = u16::try_from(level).unwrap_or(u16::MAX);
        let only = matches!(heard, Heard::Private).then(|| {
            let listener = world.creature(listener).and_then(Creature::player);
            listener.map_or(0, |player| player.character)
        });
        let number = match creature.player() {
            Some(player) => self
                .quotes
                .say(player.character, &creature.name, text, only),
            None => self.quotes.next(),
        };
        if let Some(session) = self.by_player.get_mut(&listener) {
            session.write(|writer| {
                protocol::talk(writer, number, &creature.name, level, heard, text);
            });
        }
    }

    pub fn open_channel(&mut self, world: &World, id: CreatureId, channel: Channel) {
        let known = self
            .by_player
            .get(&id)
            .is_some_and(|it| it.channels.contains(&channel));
        if !known {
            self.tell_channel(world, id, channel, ChannelNews::Joined);
        }
        // Itself too, as Canary tells it.
        let own = channel.is_private().then_some(id);
        let present: Vec<_> = own
            .into_iter()
            .chain(self.others_in(world, id, channel))
            .filter_map(|other| Some(world.creature(other)?.name.as_ref()))
            .collect();
        let Some(session) = self.by_player.get_mut(&id) else {
            return;
        };
        if !known {
            session.channels.push(channel);
        }
        friends::write_channel(session, world, id, channel, &present);
        if channel == Channel::Guild {
            self.show_motto(world, id);
        }
    }

    /// The others who hear a player in a private channel.
    fn others_in<'a>(
        &'a self,
        world: &'a World,
        id: CreatureId,
        channel: Channel,
    ) -> impl Iterator<Item = CreatureId> + 'a {
        let sessions = self.by_player.iter();
        sessions
            .filter(move |_| channel.is_private())
            .filter(move |(_, session)| session.channels.contains(&channel))
            .map(|(&other, _)| other)
            .filter(move |&other| other != id && world.share_channel(id, other, channel))
    }

    /// Tells the others in a private channel that someone came or left.
    fn tell_channel(&mut self, world: &World, id: CreatureId, channel: Channel, news: ChannelNews) {
        let Some(creature) = world.creature(id) else {
            return;
        };
        for other in self.others_in(world, id, channel).collect::<Vec<_>>() {
            self.tell_self(world, other, |session, _, _| {
                session.write(|writer| {
                    protocol::channel_news(writer, channel.number(), &creature.name, news as u8);
                });
            });
        }
    }

    /// Someone closed a channel.
    pub fn leave_channel(&mut self, world: &World, id: CreatureId, channel: Channel) {
        let Some(session) = self.by_player.get_mut(&id) else {
            return;
        };
        let before = session.channels.len();
        session.channels.retain(|&it| it != channel);
        if session.channels.len() != before {
            self.tell_channel(world, id, channel, ChannelNews::Left);
        }
    }

    /// Someone is about to go, and with it its client.
    pub fn leave_channels(&mut self, world: &World, id: CreatureId) {
        let session = self.by_player.get(&id);
        for channel in session.map_or_else(Vec::new, |it| it.channels.clone()) {
            self.leave_channel(world, id, channel);
        }
    }

    /// Tells something to all in a channel.
    pub fn announce(&mut self, channel: Channel, text: &str) {
        let number = self.quotes.next();
        let sessions = self.by_player.values_mut();
        for session in sessions.filter(|it| it.channels.contains(&channel)) {
            let heard = Heard::Notice(channel.number());
            session.write(|writer| protocol::talk(writer, number, "", 0, heard, text));
        }
    }

    /// `id` is no longer in the party of `other`, nor in its channel.
    fn tell_party_of_who_left(&mut self, world: &World, id: CreatureId, other: CreatureId) {
        let Some(who) = world.creature(id) else {
            return;
        };
        let party = world.party_of(other).and_then(|party| world.party(party));
        for person in party.map_or(&[][..], |party| party.people()) {
            if let Some(session) = self.by_player.get_mut(person)
                && session.channels.contains(&Channel::Party)
            {
                let (number, news) = (Channel::Party.number(), ChannelNews::Left as u8);
                session.write(|writer| protocol::channel_news(writer, number, &who.name, news));
            }
        }
    }

    /// Takes a channel away from one player, or from all who are in it.
    fn close_channel(&mut self, id: Option<CreatureId>, number: u16) {
        let sessions = self.by_player.iter_mut();
        let sessions = sessions.filter(|(other, _)| id.is_none_or(|id| id == **other));
        for (_, session) in sessions {
            if session.is_in(number) {
                session.channels.retain(|it| it.number() != number);
                session.write(|writer| protocol::channel_closed(writer, number));
            }
        }
    }

    /// The message of the guild, in its channel.
    /// ASSUMED(15.40): shown as Canary does.
    fn show_motto(&mut self, world: &World, id: CreatureId) {
        let motto = world.guild_of(id).map_or("", |guild| &guild.motto);
        let session = self.by_player.get_mut(&id);
        let Some(session) = session.filter(|it| it.channels.contains(&Channel::Guild)) else {
            return;
        };
        if !motto.is_empty() {
            let number = self.quotes.next();
            let heard = Heard::Notice(Channel::Guild.number());
            session.write(|writer| {
                let speaker = "Message of the Day";
                protocol::talk(writer, number, speaker, 0, heard, motto);
            });
        }
    }

    /// Shows a player anew to all who see it, with its emblem of now.
    fn show_again(&mut self, world: &World, id: CreatureId) {
        let Some(position) = world.creature(id).map(Creature::position) else {
            return;
        };
        self.tell_seers(world, id, position, |session, world, viewer| {
            view::write_again(session, world, viewer, id);
        });
    }

    /// Shows something to `only` one player or to all who see either place.
    fn show(
        &mut self,
        world: &World,
        places: [Position; 2],
        only: Option<CreatureId>,
        write: impl Fn(&mut Writer),
    ) {
        for id in self.witnesses(world, places, only) {
            if let Some(session) = self.by_player.get_mut(&id) {
                session.write(&write);
            }
        }
    }

    fn witnesses(
        &self,
        world: &World,
        [one, other]: [Position; 2],
        only: Option<CreatureId>,
    ) -> Vec<CreatureId> {
        if let Some(only) = only {
            return vec![only];
        }
        let mut witnesses: Vec<_> = self.viewers(world, one).collect();
        if one != other {
            for id in self.viewers(world, other) {
                if !witnesses.contains(&id) {
                    witnesses.push(id);
                }
            }
        }
        witnesses
    }

    /// Turns what happened in the world into messages for who can see it.
    pub fn tell(&mut self, world: &World, events: Vec<GameEvent>) {
        // Tiles that someone hidden just left.
        let haunted: HashSet<_> = events
            .iter()
            .filter_map(|event| match event {
                GameEvent::Moved { id, from, .. } if world.is_hidden(*id) => Some(*from),
                GameEvent::Hidden { position, .. }
                | GameEvent::Disappeared {
                    position,
                    hidden: true,
                    ..
                } => Some(*position),
                _ => None,
            })
            .collect();
        // What is shown whole, as it is now, needs none of its changes.
        let whole_tiles: HashSet<_> = events
            .iter()
            .filter_map(|event| match event {
                GameEvent::GroundChanged {
                    position, things, ..
                } if *things > MAX_THINGS => Some(*position),
                GameEvent::GroundReplaced { position } => Some(*position),
                // Not everyone counts who is hidden among the things there.
                GameEvent::GroundChanged { position, .. }
                    if haunted.contains(position) || world.has_hidden_at(*position) =>
                {
                    Some(*position)
                }
                _ => None,
            })
            .collect();
        let mut whole_windows: HashSet<_> = events
            .iter()
            .filter_map(|event| match event {
                GameEvent::WindowShown { id, window } => Some((*id, *window)),
                _ => None,
            })
            .collect();
        for position in whole_tiles.iter().copied() {
            self.show_whole_tile(world, position);
        }
        for (id, window) in whole_windows.iter().copied() {
            if let Some(session) = self.by_player.get_mut(&id) {
                view::write_window(session, world, id, window);
            }
        }
        // Lists that many changes ask for are written once.
        let mut listed = HashSet::new();
        let mut searched = HashSet::new();
        for event in events {
            match event {
                GameEvent::GroundChanged {
                    position, change, ..
                } => {
                    if !whole_tiles.contains(&position) {
                        self.tell_viewers(world, position, |session, world, viewer| {
                            view::write_tile_change(session, world, viewer, position, change);
                        });
                    }
                }
                GameEvent::ContainerChanged {
                    container,
                    change,
                    overfull,
                } => {
                    let viewers = world
                        .container(container)
                        .map(|container| container.viewers().to_vec())
                        .unwrap_or_default();
                    for id in viewers {
                        let Some(window) = world.window_showing(id, container) else {
                            continue;
                        };
                        let Some(session) = self.by_player.get_mut(&id) else {
                            continue;
                        };
                        if whole_windows.contains(&(id, window)) {
                            continue;
                        }
                        if overfull {
                            whole_windows.insert((id, window));
                            view::write_window(session, world, id, window);
                        } else {
                            view::write_window_change(session, world, id, container, change);
                        }
                    }
                }
                GameEvent::WindowShown { .. } => {}
                GameEvent::WindowClosed { id, window } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(|writer| container_closed(writer, window));
                    }
                }
                GameEvent::WornChanged { id, slot } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_worn(session, world, id, slot);
                        imbuing::write_worn(session, world, id);
                    }
                }
                GameEvent::TradeShown { to, of } => {
                    if let Some(session) = self.by_player.get_mut(&to) {
                        trade::write_barter(session, world, to, of);
                    }
                }
                GameEvent::TradeClosed { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(protocol::trade_closed);
                    }
                }
                GameEvent::WheelShown { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        wheel::write_window(session, world, id);
                    }
                }
                GameEvent::GemRevealed { id, gem } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(|writer| protocol::gem_revealed(writer, gem));
                    }
                }
                GameEvent::GemOffered { id, gem } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        let gem = wheel::gem_view(&gem);
                        session.write(|writer| protocol::gem_offered(writer, &gem));
                    }
                }
                GameEvent::GiftChanged { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        wheel::write_gift(session, world, id);
                    }
                }
                GameEvent::SpellsAltered { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_basics(session, world, id);
                        wheel::write_altered(session, world, id);
                    }
                }
                GameEvent::PremiumChanged { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_basics(session, world, id);
                    }
                }
                GameEvent::ProficiencyChanged { id, weapon } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        proficiency::write_bar(session, world, id, weapon);
                    }
                }
                GameEvent::ProficiencyShown { id, weapon } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        proficiency::write_weapon(session, world, id, weapon);
                    }
                }
                GameEvent::ProficiencyRisen { id, weapon } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        let name = world.item_types().name(weapon);
                        session.write(|writer| protocol::weapon_level_opened(writer, weapon, name));
                    }
                }
                GameEvent::PerksOffered { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        proficiency::write_offers(session, world, id);
                    }
                }
                GameEvent::ForgeShown { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        forge::write_window(session, world, id);
                    }
                }
                GameEvent::ForgeConverted { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        forge::write_parts(session, world, id);
                        forge::write_prices(session, world, id);
                    }
                }
                GameEvent::ForgeClosed { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(protocol::forge_closed);
                    }
                }
                GameEvent::Forged { id, done } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        forge::write_result(session, &done);
                    }
                }
                GameEvent::DustChanged { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        forge::write_parts(session, world, id);
                    }
                }
                GameEvent::ImbuingShown { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        imbuing::write_window(session, world, id);
                    }
                }
                GameEvent::ImbuingClosed { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(protocol::imbuing_closed);
                    }
                }
                GameEvent::ImbuingAnswered { id, done, text } => {
                    let outcome = match done {
                        true => protocol::Outcome::Imbued,
                        false => protocol::Outcome::NotImbued,
                    };
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(|writer| protocol::outcome(writer, outcome, &text));
                    }
                }
                GameEvent::ImbuementsWorn { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        imbuing::write_worn(session, world, id);
                    }
                }
                GameEvent::LoadChanged { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_load(session, world, id);
                    }
                }
                GameEvent::Refused { id, reason } => {
                    self.message(id, Message::Failure, &reason.to_string())
                }
                GameEvent::Appeared { id, position } => {
                    self.tell_seers(world, id, position, |session, world, viewer| {
                        if viewer != id {
                            view::write_appearance(session, world, viewer, id);
                        }
                    });
                }
                GameEvent::Disappeared {
                    position,
                    index,
                    hidden,
                    ..
                } => {
                    self.tell_viewers(world, position, |session, world, viewer| {
                        if !hidden || world.sees_hidden(viewer) {
                            view::write_removal(session, position, index);
                        }
                    });
                    self.show_what_was_hidden(world, position);
                }
                GameEvent::Hidden {
                    id,
                    position,
                    index,
                    hidden,
                } => self.tell_viewers(world, position, |session, world, viewer| {
                    if viewer == id || world.sees_hidden(viewer) {
                        view::write_whole_tile(session, world, viewer, position);
                    } else if hidden {
                        view::write_removal(session, position, index);
                    } else {
                        view::write_appearance(session, world, viewer, id);
                    }
                }),
                GameEvent::Moved {
                    id,
                    from,
                    index,
                    to,
                } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_own_move(session, world, id, from, index, to);
                        if world.is_safe_zone(from) != world.is_safe_zone(to) {
                            status::write_states(session, world, id);
                        }
                    }
                    let viewers: Vec<_> = self
                        .viewers(world, from)
                        .chain(self.viewers(world, to))
                        .filter(|&viewer| viewer != id && !world.hides_from(id, viewer))
                        .collect();
                    let mut told = Vec::with_capacity(viewers.len());
                    for viewer in viewers {
                        if !told.contains(&viewer)
                            && let Some(session) = self.by_player.get_mut(&viewer)
                        {
                            told.push(viewer);
                            view::write_move(session, world, viewer, id, from, index, to);
                        }
                    }
                    self.follow_companion(world, id, (from, to));
                    self.show_what_was_hidden(world, from);
                }
                GameEvent::Turned { id } => {
                    if let Some(position) = world.creature(id).map(Creature::position) {
                        self.tell_seers(world, id, position, |session, world, viewer| {
                            view::write_turn(session, world, viewer, id);
                        });
                    }
                }
                GameEvent::Stopped { id, .. } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_stop(session, world, id);
                    }
                }
                GameEvent::Effect {
                    position,
                    effect,
                    only,
                } => self.show(world, [position; 2], only, |writer| {
                    protocol::effect(writer, position, effect);
                }),
                GameEvent::Missile { from, to, missile } => {
                    self.show(world, [from, to], None, |writer| {
                        protocol::missile(writer, from, to, missile);
                    });
                }
                GameEvent::Sound {
                    position,
                    sound,
                    only,
                } => self.show(world, [position; 2], only, |writer| {
                    protocol::sound(writer, position, sound);
                }),
                GameEvent::Told { id, kind, text } => {
                    self.message(id, view::message_kind(kind), &text);
                }
                GameEvent::Said {
                    id,
                    position,
                    text,
                    only,
                } => self.hear(world, id, position, Heard::Scene(position), &text, only),
                GameEvent::Chanted { id, position, text } => {
                    self.hear(world, id, position, Heard::Spell(position), &text, None);
                }
                GameEvent::Drank { id, position, text } => {
                    self.hear(world, id, position, Heard::Potion(position), &text, None);
                }
                GameEvent::Growled {
                    id,
                    position,
                    text,
                    yells,
                } => {
                    let heard = if yells {
                        Heard::Roar(position)
                    } else {
                        Heard::Growl(position)
                    };
                    self.hear(world, id, position, heard, &text, None);
                }
                GameEvent::Spoke {
                    id,
                    position,
                    text,
                    yells,
                } => {
                    let heard = if yells {
                        Heard::Yell(position)
                    } else {
                        Heard::Say(position)
                    };
                    self.hear(world, id, position, heard, &text, None);
                }
                GameEvent::Answered { id, to, text } => {
                    if let Some(from) = world.creature(id).map(Creature::position) {
                        self.talk(world, id, to, Heard::Npc(from), &text);
                    }
                }
                GameEvent::TalksChanged { id } => {
                    self.tell_self(world, id, trade::write_conversation);
                }
                GameEvent::ShopShown { id } => self.tell_self(world, id, trade::write_shop),
                GameEvent::Marked {
                    id,
                    place,
                    icon,
                    text,
                } => self.tell_self(world, id, |session, _, _| {
                    session.write(|writer| protocol::map_mark(writer, place, icon, &text));
                }),
                GameEvent::ShopClosed { id } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(protocol::shop_closed);
                    });
                }
                GameEvent::TimePassed => {
                    for session in self.by_player.values_mut() {
                        view::write_time(session, world);
                    }
                }
                GameEvent::BankChanged { id } => self.tell_self(world, id, trade::write_money),
                GameEvent::GuildBankChanged { guild } => {
                    for id in world.guild_members(guild) {
                        self.tell_self(world, id, trade::write_money);
                    }
                }
                GameEvent::MottoChanged { guild } => {
                    for id in world.guild_members(guild) {
                        self.show_motto(world, id);
                    }
                }
                GameEvent::EmblemsChanged { guild } => {
                    for id in world.guild_members(guild) {
                        self.show_again(world, id);
                    }
                }
                GameEvent::ChannelOffered { id, channel } => self.open_channel(world, id, channel),
                GameEvent::DepotReached { id, .. } => {
                    self.tell_self(world, id, view::write_places);
                }
                GameEvent::HouseListShown { id, house, list } => {
                    self.tell_self(world, id, |session, world, _| {
                        houses::write_list(session, world, house, list);
                    });
                }
                GameEvent::TrainingOffered { id } => self.tell_self(world, id, |session, _, _| {
                    session.write(kinetix_protocol::training_choice);
                }),
                GameEvent::HirelingLooksShown { id, npc } => {
                    self.tell_self(world, id, |session, world, id| {
                        podium::write_hireling(session, world, id, npc);
                    });
                }
                GameEvent::PodiumOpened {
                    id,
                    kind,
                    position,
                    stack,
                    type_id,
                    stand,
                } => self.tell_self(world, id, |session, world, id| {
                    let place = (position, stack, type_id);
                    podium::write_podium(session, world, id, kind, place, &stand);
                }),
                GameEvent::ClosenessChanged { id, with } => match with {
                    Some(other) => {
                        for (viewer, seen) in [(id, other), (other, id)] {
                            self.tell_self(world, viewer, |session, world, viewer| {
                                podium::write_closeness(session, world, viewer, seen);
                            });
                        }
                    }
                    None => {
                        if let Some(position) = world.creature(id).map(Creature::position) {
                            self.tell_seers(world, id, position, |session, world, viewer| {
                                podium::write_closeness(session, world, viewer, id);
                            });
                        }
                    }
                },
                GameEvent::SearchPrevented { id } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(protocol::exiva_suppressed);
                    });
                }
                GameEvent::WardrobeOpened { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        view::write_wardrobe(session, world, id);
                    }
                }
                GameEvent::HousesChanged => {
                    for (&id, session) in &mut self.by_player {
                        houses::write_limits(session, world, id);
                    }
                }
                GameEvent::BeastLearned { id, race } => {
                    self.tell_self(world, id, |session, world, id| {
                        session.write(|writer| kinetix_protocol::beast_learned(writer, race));
                        super::bestiary::write_funds(session, world, id);
                    });
                }
                GameEvent::Feat { id, feat } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(|writer| protocol::banner(writer, banner_of(&feat)));
                    });
                }
                GameEvent::TrackedChanged { id } => {
                    self.tell_self(world, id, super::bestiary::write_tracked);
                }
                GameEvent::BossLearned { id, race } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(|writer| kinetix_protocol::boss_learned(writer, race));
                    })
                }
                GameEvent::PreysChanged { id } => {
                    self.tell_self(world, id, super::prey::write_preys);
                }
                GameEvent::PreyTime { id, slot, seconds } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(|writer| kinetix_protocol::prey_time(writer, slot, seconds));
                    });
                }
                GameEvent::CharmsChanged { id } => {
                    self.tell_self(world, id, super::bestiary::write_charms);
                }
                GameEvent::MarketShown { id } => {
                    self.tell_self(world, id, super::market::write_market);
                }
                GameEvent::MarketLeft { id } => {
                    if let Some(session) = self.by_player.get_mut(&id) {
                        session.write(kinetix_protocol::market_left);
                    }
                }
                // Shown whole, above.
                GameEvent::GroundReplaced { .. } => {}
                GameEvent::PageShown { id, page } => {
                    self.tell_self(world, id, |session, world, _| {
                        view::write_page(session, world, &page);
                        session.page = Some(*page);
                    });
                }
                GameEvent::Sent { id, message } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(|writer| protocol::raw(writer, &message));
                    });
                }
                GameEvent::GatheringChanged { id } => {
                    self.tell_self(world, id, handling::write_chosen);
                }
                GameEvent::Gathered { id, type_id, count } => {
                    self.tell_self(world, id, |session, world, _| {
                        handling::write_looted(session, world, type_id, count);
                    });
                }
                GameEvent::Wasted { id, type_id } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(|writer| protocol::supply_used(writer, type_id));
                    });
                }
                GameEvent::Impact { id, impact } => {
                    self.tell_self(world, id, |session, _, _| {
                        hunt::write_impact(session, &impact);
                    });
                }
                GameEvent::Slain { hunters, slain } => {
                    for id in hunters {
                        self.tell_self(world, id, |session, world, _| {
                            hunt::write_slain(session, world, &slain);
                        });
                    }
                }
                GameEvent::HuntChanged { party } => self.show_hunt(world, party),
                GameEvent::TeamShown { id } => self.tell_self(world, id, team::write_own_team),
                GameEvent::TeamsShown { id, exceeded } => {
                    self.tell_self(world, id, |session, world, id| {
                        team::write_teams(session, world, id, exceeded);
                    });
                }
                GameEvent::DepotListed { id } => {
                    if listed.insert(id) {
                        self.tell_self(world, id, handling::write_depot_list);
                    }
                }
                GameEvent::DepotSearched { id } => {
                    if searched.insert(id) {
                        self.tell_self(world, id, handling::write_findings);
                    }
                }
                GameEvent::DepotSearchEnded { id } => {
                    self.tell_self(world, id, |session, _, _| {
                        session.write(protocol::depot_search_closed);
                    });
                }
                GameEvent::FriendShown { id, character } => {
                    self.tell_self(world, id, |session, world, id| {
                        friends::write_friend(session, world, id, character);
                    });
                }
                GameEvent::FriendGroupsChanged { id } => {
                    self.tell_self(world, id, friends::write_groups);
                }
                GameEvent::FriendMoved {
                    id,
                    character,
                    presence,
                } => self.tell_self(world, id, |session, _, _| {
                    let status = friends::status(presence);
                    session.write(|writer| protocol::friend_moved(writer, character, status));
                }),
                GameEvent::ChannelTaken { id, number } => {
                    // Who is sent away by a player is told of in another way.
                    if let (Some(id), Some(channel @ Channel::Team(_))) =
                        (id, Channel::from_number(number))
                    {
                        self.tell_channel(world, id, channel, ChannelNews::Left);
                    }
                    self.close_channel(id, number);
                }
                GameEvent::ChannelNews {
                    by,
                    channel,
                    who,
                    news,
                } => {
                    let sessions = self.by_player.iter_mut();
                    for (&other, session) in sessions {
                        if session.channels.contains(&channel)
                            && world.share_channel(by, other, channel)
                        {
                            session.write(|writer| {
                                let number = channel.number();
                                protocol::channel_news(writer, number, &who, news as u8);
                            });
                        }
                    }
                }
                GameEvent::StashShown { id } => self.tell_self(world, id, view::write_stash),
                other => self.tell_status(world, other),
            }
        }
    }

    /// What happens to bodies: blows, healing, conditions.
    fn tell_status(&mut self, world: &World, event: GameEvent) {
        match event {
            GameEvent::Struck(dealt) => {
                self.tell_viewers(world, dealt.position, |session, _, viewer| {
                    status::write_blow(session, viewer, &dealt);
                });
            }
            GameEvent::Healed(dealt) => {
                self.tell_viewers(world, dealt.position, |session, _, viewer| {
                    status::write_healing(session, viewer, &dealt);
                });
            }
            GameEvent::Learned {
                who,
                position,
                experience,
                mastery,
                color,
            } => {
                let points = if experience == 1 { "point" } else { "points" };
                self.tell_viewers(world, position, |session, _, viewer| {
                    let (kind, name) = if viewer == who.id {
                        (Counted::Experience, "You")
                    } else {
                        (Counted::ExperienceOfOthers, &*who.name)
                    };
                    let mut text = format!("{name} gained {experience} experience {points}.");
                    // ASSUMED(15.40): the words of Canary, only for who has it.
                    if mastery > 0 && viewer == who.id {
                        let (whole, part) = (mastery / 10, mastery % 10);
                        text += &format!(" (animus mastery bonus {whole}.{part}%)");
                    }
                    session.write(|writer| {
                        let amounts = [(experience, color), (0, 0)];
                        protocol::counted(writer, kind, position, amounts, &text);
                    });
                });
            }
            GameEvent::HealthChanged { id } => {
                self.tell_about(world, id, |writer, creature| {
                    let percent = creature.health_percent();
                    protocol::creature_health(writer, creature.number(), percent);
                });
                self.tell_companions(world, id, |writer, creature| {
                    let percent = creature.health_percent();
                    protocol::creature_health(writer, creature.number(), percent);
                });
                self.tell_self(world, id, status::write_stats);
            }
            GameEvent::TitleChanged { id } => {
                self.tell_self(world, id, |session, world, id| {
                    profile::write_base(session, world, id, true);
                });
            }
            GameEvent::BlessingsChanged { id } => {
                self.tell_self(world, id, inspect::write_blessings);
            }
            GameEvent::StatsChanged { id } => {
                self.tell_self(world, id, status::write_stats);
                self.tell_companions(world, id, |writer, creature| {
                    let mana = Companion::Mana(view::mana_percent(creature));
                    protocol::companion(writer, creature.number(), mana);
                });
            }
            GameEvent::ShieldChanged { id } => self.tell_shield(world, id),
            GameEvent::Companion { id, number, of, is } => {
                if let Some(session) = self.by_player.get_mut(&of)
                    && !is
                    && session.channels.contains(&Channel::Party)
                    && world.party_of(of).is_none()
                {
                    session
                        .channels
                        .retain(|channel| *channel != Channel::Party);
                    let number = Channel::Party.number();
                    session.write(|writer| protocol::channel_closed(writer, number));
                    self.tell_party_of_who_left(world, of, id);
                }
                if let Some(session) = self.by_player.get_mut(&of) {
                    if world.creature(id).is_none() {
                        if !is {
                            view::unlist_companion(session, number);
                        }
                    } else {
                        let place = world.creature(of).map(Creature::position);
                        let seen = place.is_some_and(|at| world.is_status_seen(id, at));
                        view::write_companion(session, world, of, id, |writer, creature| {
                            view::list_companion(writer, creature, is && seen);
                        });
                    }
                }
            }
            GameEvent::SkillsChanged { id } => {
                self.tell_self(world, id, status::write_skills);
                self.tell_self(world, id, status::write_stats);
            }
            GameEvent::SpeedChanged { id } => {
                self.tell_about(world, id, |writer, creature| {
                    let (base, pace) = (creature.speed, creature.pace());
                    protocol::creature_speed(writer, creature.number(), base, pace);
                });
            }
            GameEvent::OutfitChanged { id } => {
                self.tell_about(world, id, |writer, creature| {
                    protocol::creature_outfit(writer, creature.number(), creature.shown_outfit());
                });
            }
            GameEvent::LightChanged { id } => {
                self.tell_about(world, id, |writer, creature| {
                    let (level, color) = creature.light();
                    protocol::creature_light(writer, creature.number(), level, color);
                });
            }
            GameEvent::IconsChanged { id } => {
                if let Some(position) = world.creature(id).map(Creature::position) {
                    self.tell_seers(world, id, position, |session, world, viewer| {
                        status::write_icons(session, world, viewer, id);
                    });
                }
            }
            GameEvent::EchoChanged { id } => {
                self.tell_about(world, id, |writer, creature| {
                    let echo = status::echo_seen(creature);
                    protocol::creature_echo(writer, creature.number(), echo);
                });
            }
            GameEvent::MarksChanged { id } => {
                self.tell_self(world, id, view::write_marks);
            }
            GameEvent::SkullChanged { id } => {
                if let Some(creature) = world.creature(id) {
                    let number = creature.number();
                    self.tell_seers(world, id, creature.position(), |session, world, viewer| {
                        let skull = world.skull_seen(viewer, id) as u8;
                        session.write(|writer| protocol::creature_skull(writer, number, skull));
                    });
                }
                self.tell_self(world, id, status::write_unjustified);
            }
            GameEvent::AttitudeChanged { id } => {
                self.tell_self(world, id, |session, world, id| {
                    view::write_attitudes(session, world, id);
                    status::write_fights(session, world, id);
                });
                let shown = world.summons(id).chain([id]).collect::<Vec<_>>();
                for shown in shown {
                    if let Some(position) = world.creature(shown).map(Creature::position) {
                        self.tell_seers(world, shown, position, |session, world, viewer| {
                            view::write_attitude(session, world, viewer, shown);
                        });
                    }
                }
            }
            GameEvent::Renewed { id } => {
                if let Some(position) = world.creature(id).map(Creature::position) {
                    self.tell_seers(world, id, position, |session, world, viewer| {
                        view::write_again(session, world, viewer, id);
                    });
                }
            }
            GameEvent::ConditionsChanged { id } => {
                self.tell_self(world, id, |session, world, id| {
                    status::write_states(session, world, id);
                    status::write_stats(session, world, id);
                });
                self.tell_monk(world, id);
            }
            GameEvent::MonkChanged { id } => self.tell_monk(world, id),
            GameEvent::TargetLost { id } => {
                self.tell_self(world, id, |session, _, _| {
                    session.write(protocol::target_lost)
                });
            }
            GameEvent::SpellWaits { id, spell, time } => {
                self.tell_self(world, id, |session, _, _| {
                    session.write(|writer| protocol::spell_waits(writer, spell, time));
                });
            }
            GameEvent::GroupWaits { id, group, time } => {
                self.tell_self(world, id, |session, _, _| {
                    session.write(|writer| protocol::group_waits(writer, group, time));
                });
            }
            GameEvent::Died { id } => {
                self.tell_self(world, id, status::write_death);
            }
            _ => {}
        }
    }

    /// Those in the same party, except who already sees it on the screen.
    fn tell_companions(
        &mut self,
        world: &World,
        id: CreatureId,
        write: impl Fn(&mut Writer, &Creature),
    ) {
        for companion in world.followers(id) {
            let place = world.creature(companion).map(Creature::position);
            if place.is_some_and(|place| world.is_status_seen(id, place))
                && let Some(session) = self.by_player.get_mut(&companion)
            {
                view::write_companion(session, world, companion, id, &write);
            }
        }
    }

    /// Shows or hides how companions are doing when they come near each other
    /// or go far.
    fn follow_companion(
        &mut self,
        world: &World,
        id: CreatureId,
        (from, to): (Position, Position),
    ) {
        for other in world.companions(id) {
            let near = world.is_status_seen(other, to);
            if near == world.is_status_seen(other, from) {
                continue;
            }
            for (who, viewer) in [(id, other), (other, id)] {
                let Some(session) = self.by_player.get_mut(&viewer) else {
                    continue;
                };
                for one in std::iter::once(who).chain(world.summons(who)) {
                    view::write_companion(session, world, viewer, one, |writer, creature| {
                        view::list_companion(writer, creature, near);
                    });
                }
            }
        }
    }

    fn tell_shield(&mut self, world: &World, id: CreatureId) {
        let Some(creature) = world.creature(id) else {
            return;
        };
        let mut viewers: Vec<_> = self
            .viewers(world, creature.position())
            .filter(|&viewer| !world.hides_from(id, viewer))
            .collect();
        for companion in world.companions(id) {
            if !viewers.contains(&companion) {
                viewers.push(companion);
            }
        }
        for viewer in viewers {
            let Some(session) = self.by_player.get_mut(&viewer) else {
                continue;
            };
            let shield = world.shield_seen(viewer, id) as u8;
            let skull = world.skull_seen(viewer, id) as u8;
            view::write_companion(session, world, viewer, id, |writer, creature| {
                protocol::creature_shield(writer, creature.number(), shield);
                protocol::creature_skull(writer, creature.number(), skull);
            });
        }
    }

    fn tell_monk(&mut self, world: &World, id: CreatureId) {
        let player = world.creature(id).and_then(Creature::player);
        if player.is_some_and(|player| view::is_monk(player.vocation)) {
            self.tell_self(world, id, status::write_monk);
        }
    }

    fn hear(
        &mut self,
        world: &World,
        speaker: CreatureId,
        position: Position,
        heard: Heard,
        text: &str,
        only: Option<CreatureId>,
    ) {
        for listener in self.witnesses(world, [position; 2], only) {
            if world.hides_from(speaker, listener) {
                continue;
            }
            self.talk(world, speaker, listener, heard, text);
        }
    }

    /// Tells a player about itself.
    fn tell_self(
        &mut self,
        world: &World,
        id: CreatureId,
        write: impl FnOnce(&mut Session, &World, CreatureId),
    ) {
        if let Some(session) = self.by_player.get_mut(&id) {
            write(session, world, id);
        }
    }

    /// Tells all who see a creature the same about it.
    fn tell_about(
        &mut self,
        world: &World,
        id: CreatureId,
        write: impl Fn(&mut Writer, &Creature),
    ) {
        if let Some(creature) = world.creature(id) {
            self.tell_seers(world, id, creature.position(), |session, _, _| {
                session.write(|writer| write(writer, creature));
            });
        }
    }

    /// When something leaves a crowded tile, the client does not know what
    /// comes into view.
    fn show_what_was_hidden(&mut self, world: &World, position: Position) {
        if world.things_at(position) >= MAX_THINGS {
            self.show_whole_tile(world, position);
        }
    }

    fn show_whole_tile(&mut self, world: &World, position: Position) {
        self.tell_viewers(world, position, |session, world, viewer| {
            view::write_whole_tile(session, world, viewer, position);
        });
    }

    /// The same, of who sees a creature that may be hidden.
    fn tell_seers(
        &mut self,
        world: &World,
        id: CreatureId,
        position: Position,
        mut write: impl FnMut(&mut Session, &World, CreatureId),
    ) {
        self.tell_viewers(world, position, |session, world, viewer| {
            if !world.hides_from(id, viewer) {
                write(session, world, viewer);
            }
        });
    }

    fn tell_viewers(
        &mut self,
        world: &World,
        position: Position,
        mut write: impl FnMut(&mut Session, &World, CreatureId),
    ) {
        for viewer in self.viewers(world, position).collect::<Vec<_>>() {
            if let Some(session) = self.by_player.get_mut(&viewer) {
                write(session, world, viewer);
            }
        }
    }

    /// Creatures with a client whose screen includes `position`.
    fn viewers<'a>(
        &'a self,
        world: &'a World,
        position: Position,
    ) -> impl Iterator<Item = CreatureId> + 'a {
        world
            .creatures_around(position, FARTHEST_VIEW, view::floors_seeing(position.z))
            .filter(move |id| {
                self.by_player.contains_key(id)
                    && world
                        .creature(*id)
                        .is_some_and(|viewer| kinetix_protocol::sees(viewer.position(), position))
            })
    }
}
