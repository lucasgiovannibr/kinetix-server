// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Those who talk and trade. What they say is up to scripts; who talks to
//! whom, and until when, is kept here.

use std::{collections::BTreeSet, sync::Arc};

use kinetix_core::{Outfit, Position};
use kinetix_data::spawns::Spawn;

use crate::{
    Creature, CreatureId, CreatureKind, GameEvent, Heeds, Trigger, Voices, World,
    combat::direction_between, path::distance,
};

/// Farthest someone can talk to an NPC.
/// ASSUMED(15.40): the distance from Canary. The manual only tells of an NPC
/// that stands near.
pub const TALK_RANGE: u16 = 4;

/// How far monsters that listen hear, which is what fits on a screen.
const HEARING_RANGE: u16 = 8;
/// Farthest a player can be and still keep an NPC awake.
const SIGHT: u16 = 10;

/// What an NPC works as, which tells the buttons of its conversations.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Profession {
    #[default]
    None,
    Sailor,
    Banker,
    King,
    Queen,
    Trader,
    Hireling,
}

/// Something an NPC sells, buys or both.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Good {
    pub type_id: u16,
    /// Fluid or charges, for the types that have them.
    pub amount: u16,
    /// Empty for the name of the type.
    pub name: Box<str>,
    /// What a player pays for one, and gets for one; zero for no such offer.
    pub price: u32,
    pub offer: u32,
    /// Only for who has at least this much of something scripts keep.
    pub needs: Option<(Box<str>, i64)>,
}

/// Everything the NPCs of one kind have in common.
#[derive(Clone, Debug, PartialEq)]
pub struct NpcKind {
    /// How places and scripts call it.
    pub key: Arc<str>,
    pub name: Arc<str>,
    pub description: Arc<str>,
    pub outfit: Outfit,
    pub max_health: u32,
    pub speed: u16,
    pub light: (u8, u8),
    /// Milliseconds between two steps, and how far from its place it goes.
    pub walks_every: u32,
    pub walks_within: u8,
    pub changes_floor: bool,
    pub pushable: bool,
    /// Icon over its head; see the client for the numbers.
    pub bubble: u8,
    pub profession: Profession,
    /// Item it is paid with.
    pub currency: u16,
    pub voices: Option<Voices>,
    pub goods: Arc<[Good]>,
    pub heeds: Heeds,
}

impl Default for NpcKind {
    fn default() -> Self {
        Self {
            key: "".into(),
            name: "".into(),
            description: "".into(),
            outfit: Outfit::default(),
            max_health: 100,
            speed: 55,
            light: (0, 0),
            walks_every: 2000,
            walks_within: 10,
            changes_floor: false,
            pushable: false,
            bubble: 1,
            profession: Profession::None,
            currency: crate::money::GOLD,
            voices: None,
            goods: [].into(),
            heeds: Heeds::default(),
        }
    }
}

/// What an NPC has beyond any other creature.
#[derive(Debug)]
pub struct Npc {
    pub kind: Arc<NpcKind>,
    /// Where it stays around.
    pub home: Position,
    /// Who it talks to, the latest last, and about what.
    pub(crate) talks: Vec<(CreatureId, u16)>,
    /// Milliseconds since its last step and its last shout.
    walked: u32,
    shouted: u32,
}

impl Creature {
    #[must_use]
    pub fn npc_of(kind: Arc<NpcKind>, position: Position) -> Self {
        let mut creature = Self::new(Arc::clone(&kind.name), position, kind.max_health);
        creature.outfit = kind.outfit;
        creature.speed = kind.speed;
        creature.heeds = kind.heeds;
        creature.kind = CreatureKind::Npc(Box::new(Npc {
            kind,
            home: position,
            talks: Vec::new(),
            walked: 0,
            shouted: 0,
        }));
        creature
    }

    #[must_use]
    pub fn npc(&self) -> Option<&Npc> {
        match &self.kind {
            CreatureKind::Npc(npc) => Some(npc),
            _ => None,
        }
    }

    pub(crate) fn npc_mut(&mut self) -> Option<&mut Npc> {
        match &mut self.kind {
            CreatureKind::Npc(npc) => Some(npc),
            _ => None,
        }
    }
}

impl World {
    /// Makes a kind of NPC known, replacing any other of the same name.
    pub fn define_npc(&mut self, mut kind: NpcKind) {
        let named = if kind.key.is_empty() {
            &kind.name
        } else {
            &kind.key
        };
        kind.key = named.to_lowercase().into();
        kind.goods = crate::shop::fair(kind.goods.to_vec());
        if kind.currency == crate::money::GOLD {
            self.learn_prices(&kind.goods);
        }
        self.npc_kinds.insert(Arc::clone(&kind.key), Arc::new(kind));
    }

    #[must_use]
    pub fn npc_kind(&self, name: &str) -> Option<&Arc<NpcKind>> {
        self.npc_kinds.get(name.to_lowercase().as_str())
    }

    /// Puts NPCs in their places. Returns how many and the names nobody
    /// defined.
    pub fn settle_npcs(&mut self, places: &[Spawn]) -> (usize, BTreeSet<Arc<str>>) {
        let mut unknown = BTreeSet::new();
        let mut settled = 0;
        for place in places {
            let Some(kind) = self.npc_kind(&place.name).cloned() else {
                unknown.insert(Arc::clone(&place.name));
                continue;
            };
            if self.traits(place.position).has_ground() {
                self.place(Creature::npc_of(kind, place.position));
                settled += 1;
            }
        }
        (settled, unknown)
    }

    /// Creates an NPC near a place.
    pub fn create_npc(&mut self, name: &str, position: Position) -> Option<CreatureId> {
        let kind = Arc::clone(self.npc_kind(name)?);
        let id = self.enter(Creature::npc_of(kind, position), [position])?;
        let place = self.creature(id)?.position;
        self.set_home(id, place);
        self.wake(id);
        Some(id)
    }

    /// Where an NPC stays around from now on.
    pub fn set_home(&mut self, id: CreatureId, home: Position) {
        if let Some(npc) = self.creatures.get_mut(id).and_then(Creature::npc_mut) {
            npc.home = home;
        }
    }

    pub fn npcs(&self) -> impl Iterator<Item = (CreatureId, &Creature)> {
        self.creatures.iter().filter(|(_, it)| it.npc().is_some())
    }

    /// One second in the life of an NPC. False when nobody is around.
    pub(crate) fn attend(&mut self, id: CreatureId, elapsed: u32) -> bool {
        let Some(creature) = self.creature(id) else {
            return false;
        };
        let position = creature.position;
        let watched = self
            .creatures_around(position, SIGHT, position.z..=position.z)
            .any(|other| {
                self.creature(other)
                    .is_some_and(|other| other.player().is_some())
            });
        if !watched {
            return false;
        }
        if creature.heeds.has(Heeds::THINKS) {
            self.triggers.push_back(Trigger::Think { id });
        }
        let Some(npc) = self.creatures.get_mut(id).and_then(Creature::npc_mut) else {
            return false;
        };
        let kind = Arc::clone(&npc.kind);
        npc.walked += elapsed;
        npc.shouted += elapsed;
        let strolls = npc.talks.is_empty() && kind.walks_every > 0 && kind.walks_within > 0;
        let walks = strolls && npc.walked >= kind.walks_every;
        if walks || !strolls {
            npc.walked = 0;
        }
        let home = npc.home;
        let voices = kind.voices.as_ref();
        let shouts = voices.filter(|voices| npc.shouted >= voices.every_ms.max(1));
        if shouts.is_some() {
            npc.shouted = 0;
        }
        if let Some(voices) = shouts
            && self.chance.percent(voices.chance.into())
            && let Some((text, yells)) = self.chance.pick(&voices.lines).cloned()
        {
            self.emit(GameEvent::Spoke {
                id,
                position,
                text,
                yells,
            });
        }
        if walks && kind.speed > 0 {
            let within = u16::from(kind.walks_within);
            let now = self.now;
            self.step_aside(id, position, now, |tile| distance(tile, home) <= within);
        }
        true
    }

    /// A player says something that the NPCs around may answer. `privately`
    /// is in the window of the conversation.
    pub fn address(&mut self, id: CreatureId, text: &str, privately: bool) {
        let Some(from) = self.creature(id).map(Creature::position) else {
            return;
        };
        let near: Vec<_> = self
            .creatures_around(from, HEARING_RANGE, from.z..=from.z)
            .filter(|&other| {
                self.creature(other).is_some_and(|it| {
                    let is_close = distance(it.position(), from) <= TALK_RANGE;
                    let listens = !privately && it.heeds.has(crate::Heeds::HEARS);
                    listens || it.npc().is_some() && is_close && self.serves(other, id)
                })
            })
            .collect();
        for npc in near {
            self.triggers.push_back(Trigger::Heard {
                id: npc,
                by: id,
                text: text.into(),
                privately,
            });
        }
    }

    #[must_use]
    pub fn is_near_enough_to_talk(&self, npc: CreatureId, id: CreatureId) -> bool {
        let (Some(keeper), Some(player)) = (self.creature(npc), self.creature(id)) else {
            return false;
        };
        let (here, there) = (keeper.position, player.position);
        here.z == there.z && distance(here, there) <= TALK_RANGE && self.serves(npc, id)
    }

    /// Starts a conversation, or changes what it is about.
    pub fn begin_talk(&mut self, npc: CreatureId, id: CreatureId, topic: u16) -> bool {
        if self.creature(id).and_then(Creature::player).is_none() {
            return false;
        }
        let Some(keeper) = self.creatures.get_mut(npc).and_then(Creature::npc_mut) else {
            return false;
        };
        if let Some(talk) = keeper.talks.iter_mut().find(|talk| talk.0 == id) {
            talk.1 = topic;
            return true;
        }
        keeper.talks.push((id, topic));
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.talks.push(npc);
        }
        self.abandon_walk(npc);
        self.face(npc, id);
        self.emit(GameEvent::TalksChanged { id });
        true
    }

    /// Ends a conversation, closing its shop.
    pub fn end_talk(&mut self, npc: CreatureId, id: CreatureId) {
        let next = self
            .creatures
            .get_mut(npc)
            .and_then(Creature::npc_mut)
            .and_then(|npc| {
                npc.talks.retain(|talk| talk.0 != id);
                npc.talks.last().copied()
            });
        if let Some((next, _)) = next {
            self.face(npc, next);
        }
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let before = player.talks.len();
        player.talks.retain(|&other| other != npc);
        if player.talks.len() != before {
            self.emit(GameEvent::TalksChanged { id });
        }
        if self.shop_of(id).is_some_and(|shop| shop.npc == npc) {
            self.close_shop(id);
        }
    }

    /// What an NPC and a player are talking about, if they are.
    #[must_use]
    pub fn topic(&self, npc: CreatureId, id: CreatureId) -> Option<u16> {
        let talks = &self.creature(npc)?.npc()?.talks;
        talks.iter().find(|talk| talk.0 == id).map(|talk| talk.1)
    }

    /// Turns a creature to where another one is.
    pub fn face(&mut self, id: CreatureId, other: CreatureId) {
        let (Some(here), Some(there)) = (self.creature(id), self.creature(other)) else {
            return;
        };
        let (here, there) = (here.position, there.position);
        if here != there
            && let Some(direction) = direction_between(here, there)
        {
            self.turn(id, direction);
        }
    }

    /// Tells the NPCs a player talks to that it goes away from all of them.
    pub fn part_from_all(&mut self, id: CreatureId) {
        let player = self.creature(id).and_then(Creature::player);
        let talks = player.map_or_else(Vec::new, |player| player.talks.clone());
        for npc in talks {
            self.triggers.push_back(Trigger::Parted { id: npc, by: id });
        }
    }

    /// Someone moved: ends the conversations that got too far.
    pub(crate) fn mind_talks(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let pairs: Vec<_> = match &creature.kind {
            CreatureKind::Player(player) => player.talks.iter().map(|&npc| (npc, id)).collect(),
            CreatureKind::Npc(npc) => npc.talks.iter().map(|talk| (id, talk.0)).collect(),
            _ => return,
        };
        for (npc, player) in pairs {
            if !self.is_near_enough_to_talk(npc, player) {
                self.triggers.push_back(Trigger::Parted {
                    id: npc,
                    by: player,
                });
            } else if self
                .creature(npc)
                .and_then(Creature::npc)
                .and_then(|npc| npc.talks.last())
                .is_some_and(|last| last.0 == player)
            {
                self.face(npc, player);
            }
        }
    }

    /// Forgets the conversations of who left the world.
    pub(crate) fn forget_talks(&mut self, id: CreatureId, creature: &Creature) {
        match &creature.kind {
            CreatureKind::Player(player) => {
                for &npc in &player.talks {
                    if let Some(npc) = self.creatures.get_mut(npc).and_then(Creature::npc_mut) {
                        npc.talks.retain(|talk| talk.0 != id);
                    }
                }
            }
            CreatureKind::Npc(npc) => {
                for &(player, _) in &npc.talks {
                    self.end_talk(id, player);
                }
            }
            _ => {}
        }
    }
}
