// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What only the staff does: hide, silence players, close the world and clean
//! the map.

use kinetix_core::{Attributes, Data, Position};
use kinetix_data::items::Layer;

use crate::{
    Creature, CreatureId, GameEvent, World,
    item::{Entry, Place},
};

/// Who may come in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Gate {
    #[default]
    Open,
    /// Only the staff.
    Closed,
    /// The same, telling the others that it is being looked after.
    Maintenance,
}

/// Something the staff asked for that only the server can do.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Demand {
    /// Saves everyone and the world now.
    Save,
    /// Sends away those who may not be here any more.
    Close,
    /// Ends the server, with everything saved.
    Shutdown,
}

/// Where a player may not speak.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Silence {
    /// Everywhere, but to the staff in private.
    Everywhere,
    /// In the channel where players ask for help.
    Help,
}

impl Silence {
    /// It is kept with what scripts keep, so that leaving does not end it.
    fn name(self) -> &'static str {
        match self {
            Self::Everywhere => "silence.everywhere",
            Self::Help => "silence.help",
        }
    }
}

impl World {
    #[must_use]
    pub fn is_hidden(&self, id: CreatureId) -> bool {
        self.creature(id).is_some_and(Creature::is_hidden)
    }

    /// Whether someone is there without `viewer` knowing.
    /// ASSUMED(15.40): only the staff sees who of them is hidden.
    #[must_use]
    pub fn hides_from(&self, id: CreatureId, viewer: CreatureId) -> bool {
        id != viewer && self.is_hidden(id) && !self.sees_hidden(viewer)
    }

    /// Whether a player sees those of the staff who are hidden.
    #[must_use]
    pub fn sees_hidden(&self, viewer: CreatureId) -> bool {
        self.has_access(viewer)
    }

    /// Whether anyone hidden is on a tile.
    #[must_use]
    pub fn has_hidden_at(&self, position: Position) -> bool {
        self.creatures_at(position).any(|id| self.is_hidden(id))
    }

    /// The creatures on a tile that a player knows of.
    pub(crate) fn seen_at(
        &self,
        position: Position,
        viewer: CreatureId,
    ) -> impl Iterator<Item = CreatureId> + '_ {
        let there = self.creatures_at(position);
        there.filter(move |&id| !self.hides_from(id, viewer))
    }

    /// Hides someone of the staff from the players, or shows it again.
    pub fn hide(&mut self, id: CreatureId, hidden: bool) {
        if !self.has_access(id) || self.is_hidden(id) == hidden {
            return;
        }
        let Some(index) = self.stack_index(id) else {
            return;
        };
        let Some(creature) = self.creature_mut(id) else {
            return;
        };
        let position = creature.position;
        if let Some(player) = creature.player_mut() {
            player.hidden = hidden;
        }
        if hidden {
            self.forget_target(id);
        }
        // The hidden ones come after all others of the tile.
        self.settle_on_tile(id);
        self.emit(GameEvent::Hidden {
            id,
            position,
            index,
            hidden,
        });
        self.tell_friends(id, !hidden);
    }

    /// Whoever attacked or followed someone loses it.
    fn forget_target(&mut self, id: CreatureId) {
        let hunters: Vec<_> = self
            .creatures
            .iter()
            .filter(|(hunter, it)| {
                (it.target == Some(id) || it.following == Some(id)) && self.hides_from(id, *hunter)
            })
            .map(|(hunter, _)| hunter)
            .collect();
        for hunter in hunters {
            self.lose_target(hunter);
        }
    }

    /// Keeps a player from speaking for some seconds; none lets it speak
    /// again. False for the staff and for who is not here.
    pub fn silence(&mut self, id: CreatureId, silence: Silence, seconds: u32) -> bool {
        let until = self.unix_time() + u64::from(seconds);
        let Ok(until) = i64::try_from(until) else {
            return false;
        };
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        let Some(player) = player.filter(|it| it.rank < crate::player::STAFF) else {
            return false;
        };
        let until = (seconds > 0).then_some(Data::Whole(until));
        player.data.set(silence.name(), until)
    }

    /// Seconds left until a player may speak again.
    #[must_use]
    pub fn silent_for(&self, id: CreatureId, silence: Silence) -> u64 {
        let player = self.creature(id).and_then(Creature::player);
        let until = player.and_then(|player| player.data.get(silence.name()));
        match until {
            Some(Data::Whole(until)) => u64::try_from(*until)
                .unwrap_or(0)
                .saturating_sub(self.unix_time()),
            _ => 0,
        }
    }

    /// Whether a name is of someone of the staff who is here and shows itself.
    #[must_use]
    pub fn has_staff_named(&self, name: &str) -> bool {
        let id = self.player_named(name.trim());
        id.is_some_and(|id| self.has_access(id) && !self.is_hidden(id))
    }

    #[must_use]
    pub fn gate(&self) -> Gate {
        self.gate
    }

    /// Why someone of a rank may not come in, if so.
    /// ASSUMED(15.40): the words of Canary.
    #[must_use]
    pub fn why_shut(&self, rank: u8) -> Option<&'static str> {
        if rank >= crate::player::STAFF {
            return None;
        }
        match self.gate {
            Gate::Open => None,
            Gate::Closed => Some("Server is currently closed.\nPlease try again later."),
            Gate::Maintenance => {
                Some("Gameworld is under maintenance. Please re-connect in a while.")
            }
        }
    }

    /// Lets everyone in again, or lets out all but the staff.
    pub fn set_gate(&mut self, gate: Gate) {
        self.gate = gate;
        if gate != Gate::Open {
            self.demand(Demand::Close);
        }
    }

    pub fn demand(&mut self, demand: Demand) {
        if !self.demands.contains(&demand) {
            self.demands.push(demand);
        }
    }

    pub fn take_demands(&mut self) -> Vec<Demand> {
        std::mem::take(&mut self.demands)
    }

    /// Ends what was left lying around, and tells how many things those were.
    /// What the map has, what is inside houses and what scripts marked stays.
    /// ASSUMED(15.40): the rules of Canary.
    pub fn clean_map(&mut self) -> usize {
        let mut litter = Vec::new();
        for (&position, pile) in &self.piles {
            let tile = self.map.tile(position);
            if tile.is_some_and(|tile| tile.house_id().is_some()) {
                continue;
            }
            let native =
                |type_id| tile.is_some_and(|tile| tile.items().any(|item| item.type_id == type_id));
            for entry in &pile.entries {
                let Entry::Own(item) = entry else {
                    continue;
                };
                let kind = self.types.get(item.type_id);
                let loose = kind.is_some_and(|it| it.takeable && it.layer == Layer::Loose);
                let marked = item.attributes().is_some_and(|it| {
                    [Attributes::ACTION_ID, Attributes::UNIQUE_ID]
                        .into_iter()
                        .any(|name| it.get(name).is_some())
                });
                if loose && !marked && !native(item.type_id) {
                    litter.push((position, item.id));
                }
            }
        }
        // The same order every time.
        litter.sort_unstable_by_key(|&(at, id)| (at.z, at.x, at.y, id));
        for &(position, id) in &litter {
            if let Some(item) = self.take(Place::Ground(position), id, u16::MAX) {
                self.destroy(item);
            }
        }
        litter.len()
    }
}
