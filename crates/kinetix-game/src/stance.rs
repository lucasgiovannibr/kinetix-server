// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Whom a player reaches and whose way it blocks: the expert modes, the
//! frames around those who fight and joining the fight of a friend.

use kinetix_core::Position;
use kinetix_data::items::Role;

use crate::{
    Creature, CreatureId, GameEvent, ItemHandle, ItemRef, Realm, Refusal, Skull, World,
    combat::zone,
};

/// Whom a player may attack or block, as the official client explains it.
/// Friends are never among them.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Stance {
    /// Only who attacked it.
    #[default]
    Dove = 0,
    /// Also who attacked its party or its guild.
    WhiteHand = 1,
    /// Everyone with a mark.
    YellowHand = 2,
    /// Everyone.
    RedFist = 3,
}

impl Stance {
    #[must_use]
    pub fn from_client(number: u8) -> Self {
        match number {
            1 => Self::WhiteHand,
            2 => Self::YellowHand,
            3 => Self::RedFist,
            _ => Self::Dove,
        }
    }
}

/// The frame around someone who fights other players.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Frame {
    #[default]
    None,
    /// The viewer fights in it.
    Own,
    /// A friend of the viewer does.
    Friends,
    /// It is between others.
    Others,
}

/// Magic walls, and what they are for whoever may walk through them.
const WALLS: [(u16, u16); 2] = [(2128, 10181), (2130, 10182)];
/// Magic fields, and those that harm no player.
const FIELDS: [(u16, u16); 3] = [(2118, 21465), (105, 2134), (2122, 2135)];

/// Who made a magic field, when, and whom it wanted to reach.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Maker {
    pub id: CreatureId,
    pub at: u64,
    pub stance: Stance,
}

/// What a player leaves where nobody may harm it with that.
pub(crate) fn harmless(type_id: u16) -> u16 {
    let mut pairs = WALLS.iter().chain(&FIELDS);
    pairs
        .find(|pair| pair.0 == type_id)
        .map_or(type_id, |pair| pair.1)
}

fn is_soft_wall(type_id: u16) -> bool {
    WALLS.iter().any(|pair| pair.1 == type_id)
}

impl World {
    /// The mode a player fights in.
    #[must_use]
    pub fn stance(&self, id: CreatureId) -> Stance {
        let player = self.creature(id).and_then(Creature::player);
        match self.realm {
            Realm::Hardcore | Realm::RetroHardcore => Stance::RedFist,
            Realm::Optional | Realm::RetroOpen => Stance::Dove,
            Realm::Open => match player.map(|it| (Stance::from_client(it.tactics.pvp), it.skull)) {
                // ASSUMED(15.40): the client says that a black skull may not
                // use it, not what it gets instead.
                Some((Stance::RedFist, Skull::Black)) => Stance::YellowHand,
                Some((stance, _)) => stance,
                None => Stance::Dove,
            },
        }
    }

    pub(crate) fn are_friends(&self, one: CreatureId, other: CreatureId) -> bool {
        one != other && (self.are_companions(one, other) || self.are_mates(one, other))
    }

    pub(crate) fn has_attacked(&self, by: CreatureId, target: CreatureId) -> bool {
        let player = self.creature(by).and_then(Creature::player);
        player.is_some_and(|player| player.attacked.contains(&target))
    }

    /// Whether someone attacks a friend of a player.
    fn threatens_friends(&self, id: CreatureId, other: CreatureId) -> bool {
        let player = self.creature(other).and_then(Creature::player);
        let mut attacked = player.into_iter().flat_map(|it| &it.attacked);
        attacked.any(|&friend| self.are_friends(id, friend))
    }

    /// Whether a player in this mode attacks or blocks another.
    fn covers(&self, stance: Stance, by: CreatureId, other: CreatureId) -> bool {
        if by == other || self.are_friends(by, other) {
            return false;
        }
        if self.are_at_war(by, other) || self.has_attacked(other, by) {
            return true;
        }
        match stance {
            Stance::Dove => false,
            Stance::WhiteHand => self.threatens_friends(by, other),
            Stance::YellowHand => self.skull_seen(by, other) != Skull::None,
            Stance::RedFist => true,
        }
    }

    /// Whether a blow that was not aimed at someone reaches it anyway.
    pub(crate) fn sweeps(&self, by: CreatureId, target: CreatureId) -> bool {
        if !self.realm.has_stances() || !self.is_pvp(by, target) || self.is_arena(target) {
            return true;
        }
        let (by, other) = (self.leader(by), self.leader(target));
        let player = self.creature(by).and_then(Creature::player);
        let aims = self
            .creature(by)
            .is_some_and(|it| it.target == Some(target));
        aims && player.is_some_and(|it| !it.tactics.secure) && !self.are_friends(by, other)
            || self.covers(self.stance(by), by, other)
    }

    /// Whether the player accepts to hit someone it aims at. With the secure
    /// mode off, anyone; otherwise only whom its mode covers.
    pub(crate) fn check_secure(&self, by: CreatureId, target: CreatureId) -> Result<(), Refusal> {
        let (by, target) = (self.leader(by), self.leader(target));
        if by == target || !self.is_pvp(by, target) {
            return Ok(());
        }
        // Who is in an area with a friend may still harm it in some worlds.
        let spares = matches!(self.realm, Realm::Open | Realm::Hardcore);
        if spares && !self.is_arena(target) && self.are_friends(by, target) {
            return Err(Refusal::CannotAttackPlayer);
        }
        let player = self.creature(by).and_then(Creature::player);
        if !player.is_some_and(|it| it.tactics.secure) || self.is_arena(target) {
            return Ok(());
        }
        let may = match self.realm {
            Realm::Open => self.covers(self.stance(by), by, target),
            Realm::RetroOpen => {
                !matches!(self.skull_seen(by, target), Skull::None | Skull::Green)
                    || self.are_at_war(by, target)
                    || self.has_attacked(target, by)
            }
            _ => true,
        };
        if may {
            Ok(())
        } else {
            Err(Refusal::SecureMode)
        }
    }

    /// Whether someone may walk through another.
    #[must_use]
    pub fn lets_pass(&self, id: CreatureId, walker: CreatureId) -> bool {
        let Some(creature) = self.creature(id) else {
            return true;
        };
        if id == walker || self.is_hidden(id) {
            return true;
        }
        let Some(player) = self.creature(walker).and_then(Creature::player) else {
            return false;
        };
        let leader = self.leader(id);
        let at_war = self.are_at_war(leader, walker);
        if let Some(monster) = creature.monster() {
            let serves = leader != id && self.is_pvp(leader, walker);
            let peaceful = self.realm.is_peaceful() && !at_war;
            return serves && (peaceful || monster.kind.familiar);
        }
        let Some(other) = creature.player() else {
            // Whoever serves in a house is in nobody's way.
            return self.house_at(creature.position).is_some();
        };
        let flags = self.tile_flags(creature.position);
        let level = crate::pvp::PROTECTION_LEVEL;
        if flags & (zone::PROTECTION | zone::NO_PVP) != 0
            || other.level < level
            || player.level < level
        {
            return true;
        }
        match self.realm {
            Realm::Optional => !at_war,
            Realm::Open => !self.covers(self.stance(id), id, walker),
            Realm::RetroOpen | Realm::Hardcore | Realm::RetroHardcore => false,
        }
    }

    /// Whether the wall someone made stops a player.
    fn wall_stops(&self, maker: Maker, walker: CreatureId) -> bool {
        // Who made it finds it in its own way too.
        maker.id == walker || self.covers(maker.stance, maker.id, walker)
    }

    /// Remembers who made a magic field, which may start a fight.
    pub(crate) fn note_maker(&mut self, item: ItemHandle, by: CreatureId, harms: bool) {
        let id = self.leader(by);
        let (at, stance) = (self.now, self.stance(id));
        self.field_makers
            .insert(item.number(), Maker { id, at, stance });
        let kind = self.item_of(item).and_then(|it| self.types.get(it.type_id));
        if !harms || kind.is_none_or(|kind| kind.role != Role::Field) {
            return;
        }
        let locks = self.realm.locks_field_makers();
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.locked |= locks;
            self.keep_fighting(id, crate::pvp::FIGHT_MS);
        }
    }

    /// Makes a wall stop only whom the one who made it wants to stop, where
    /// players choose so.
    pub fn sign_wall(&mut self, item: ItemHandle, by: CreatureId) {
        let Some(type_id) = self.item_of(item).map(|it| it.type_id) else {
            return;
        };
        let hard = WALLS.iter().find(|pair| pair.1 == type_id);
        if let Some(&(hard, _)) = hard.filter(|_| self.realm.has_stances())
            && self.become_type(item, hard, None).is_err()
        {
            return;
        }
        self.note_maker(item, by, !self.realm.is_peaceful());
    }

    /// Whether the magic field of a player harms another.
    pub(crate) fn field_reaches(&self, maker: Maker, id: CreatureId) -> bool {
        !self.realm.has_stances() || self.covers(maker.stance, maker.id, self.leader(id))
    }

    /// Who made a magic wall that lets some players through.
    fn wall_maker(&self, item: &ItemRef<'_>) -> Option<Maker> {
        let is_wall = WALLS.iter().any(|pair| pair.0 == item.type_id());
        if !is_wall || !self.realm.has_stances() {
            return None;
        }
        let maker = self.maker_of(item)?;
        let made = self.creature(maker.id).and_then(Creature::player);
        made.is_some().then_some(maker)
    }

    /// The type a player sees instead of the real one: a wall that would let
    /// it through looks like it.
    #[must_use]
    pub fn type_seen(&self, viewer: CreatureId, item: &ItemRef<'_>) -> u16 {
        match self.wall_maker(item) {
            Some(maker) if !self.wall_stops(maker, viewer) => harmless(item.type_id()),
            _ => item.type_id(),
        }
    }

    /// What a player sees of something new on a tile.
    #[must_use]
    pub fn look_seen(
        &self,
        viewer: CreatureId,
        position: Position,
        mut look: crate::Look,
    ) -> crate::Look {
        if WALLS.iter().any(|pair| pair.0 == look.type_id)
            && let Some(mut stack) = self.stack(position)
            && let Some(item) = stack.find(|item| item.type_id() == look.type_id)
        {
            look.type_id = self.type_seen(viewer, &item);
        }
        look
    }

    /// Whether nothing but walls that let the player through is in its way.
    pub(crate) fn walls_yield(&self, position: Position, walker: CreatureId) -> bool {
        if self.creature(walker).and_then(Creature::player).is_none() {
            return false;
        }
        let Some(stack) = self.stack(position) else {
            return false;
        };
        let mut blocking = stack.filter(|item| {
            let kind = self.types.get(item.type_id());
            kind.is_some_and(|kind| kind.blocks)
        });
        blocking.all(|item| {
            is_soft_wall(item.type_id())
                || self
                    .wall_maker(&item)
                    .is_some_and(|maker| !self.wall_stops(maker, walker))
        })
    }

    /// A wall that harms nobody vanishes under who steps on it.
    pub(crate) fn dissolve_walls(&mut self, id: CreatureId, position: Position) {
        if self.creature(id).and_then(Creature::player).is_none() {
            return;
        }
        for (_, soft) in WALLS {
            self.remove_of_type(position, soft);
        }
    }

    /// Standing in the way of a player counts as attacking it, and so does
    /// the wall that stops it. ASSUMED(15.40): the manual says so of open PvP
    /// worlds; here it happens when the other tries to pass.
    pub(crate) fn blame_blockers(&mut self, walker: CreatureId, to: Position) {
        if !self.realm.has_stances()
            || self.creature(walker).and_then(Creature::player).is_none()
            || self.is_safe_zone(to)
        {
            return;
        }
        let bodies = self.creatures_at(to).filter(|&id| {
            self.creature(id).is_some_and(|it| it.player().is_some()) && !self.lets_pass(id, walker)
        });
        let walls = self.stack(to).into_iter().flatten();
        let walls = walls.filter_map(|item| self.wall_maker(&item));
        let walls = walls.filter(|&maker| maker.id != walker && self.wall_stops(maker, walker));
        let blockers: Vec<_> = bodies.chain(walls.map(|maker| maker.id)).collect();
        for by in blockers {
            if self.may_harm(by, walker).is_ok() {
                self.begin_fight(by, walker);
            }
        }
    }

    /// Everyone a player is in a fight with, whoever began it.
    fn opponents(&self, id: CreatureId) -> impl Iterator<Item = CreatureId> + '_ {
        let player = self.creature(id).and_then(Creature::player);
        player
            .into_iter()
            .flat_map(|it| it.attacked.iter().chain(&it.assailants))
            .copied()
            .filter(|&other| self.creature(other).is_some())
    }

    /// In how many fights with players someone is.
    #[must_use]
    pub fn count_fights(&self, id: CreatureId) -> u8 {
        let mut known: Vec<_> = self.opponents(id).collect();
        known.sort_unstable();
        known.dedup();
        u8::try_from(known.len()).unwrap_or(u8::MAX)
    }

    /// The frame a player sees around someone or its summon.
    #[must_use]
    pub fn frame_seen(&self, viewer: CreatureId, id: CreatureId) -> Frame {
        if !self.realm.has_stances() {
            return Frame::None;
        }
        let id = self.leader(id);
        let (mut fights, mut friends) = (false, false);
        for other in self.opponents(id) {
            if id == viewer || other == viewer {
                return Frame::Own;
            }
            fights = true;
            friends |= self.are_friends(viewer, other);
        }
        match (fights, friends) {
            (_, true) => Frame::Friends,
            (true, false) => Frame::Others,
            _ => Frame::None,
        }
    }

    /// Enters the fights of a friend, as if the player had attacked each of
    /// its opponents.
    pub fn join_fights(&mut self, id: CreatureId, friend: CreatureId) {
        if let Err(reason) = self.try_join(id, friend) {
            self.refuse(id, reason);
        }
    }

    fn try_join(&mut self, id: CreatureId, friend: CreatureId) -> Result<(), Refusal> {
        let sees = self.check_seen(id, friend).is_ok();
        if !self.realm.has_stances() || !sees || !self.are_friends(id, friend) {
            return Err(Refusal::NotPossible);
        }
        let mut opponents: Vec<_> = self
            .opponents(friend)
            .filter(|&other| other != id && !self.are_friends(id, other))
            .collect();
        opponents.sort_unstable();
        opponents.dedup();
        if opponents.is_empty() {
            return Err(Refusal::NotPossible);
        }
        // In the secure mode, either all of them are fair or none is joined.
        for &other in &opponents {
            self.may_harm(id, other)?;
            self.check_secure(id, other)?;
        }
        for other in opponents {
            self.begin_fight(id, other);
        }
        Ok(())
    }

    /// Tells who is around that others see a player in another way, and that
    /// it sees them in another way.
    pub(crate) fn note_attitude(&mut self, id: CreatureId) {
        if self.creature(id).is_some_and(|it| it.player().is_some()) {
            self.tell_once(GameEvent::AttitudeChanged { id });
        }
    }
}
