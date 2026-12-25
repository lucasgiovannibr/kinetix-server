// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a player is told with a banner over the map, or that its client takes
//! a picture of.

use crate::{Creature, CreatureId, GameEvent, World};

/// Moments without anything else to tell, numbered as the client does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Moment {
    BossDefeated = 1,
    KilledByMonster = 2,
    KilledByPlayer = 3,
    HelpedToKill = 4,
    KilledPlayer = 5,
    Attacked = 6,
    SavedByGift = 8,
    TooHeavy = 10,
    NoAmmunition = 11,
    TooClose = 12,
    NoSoul = 13,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Feat {
    Moment(Moment),
    Achievement(Box<str>),
    Title(&'static str),
    Level(u32),
    /// Magic, or a skill by its number.
    Skill(Option<usize>, u16),
    /// How well a race is known: 1 once found.
    Beast {
        race: u16,
        stage: u8,
    },
    Boss {
        race: u16,
        stage: u8,
    },
    /// `kind` is 0 for an outfit, 1 and 2 for its addons and 3 for a mount.
    Look {
        look: u16,
        name: Box<str>,
        kind: u8,
    },
    Spell(u16),
}

impl World {
    pub fn celebrate_feat(&mut self, id: CreatureId, feat: Feat) {
        self.emit(GameEvent::Feat { id, feat });
    }

    /// Gives advice to a player, once until it enters again.
    ///
    /// ASSUMED(15.40): how often. The client only has the texts.
    pub(crate) fn advise(&mut self, id: CreatureId, advice: Moment) {
        let bit = 1_u16 << (advice as u8);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if player.advised & bit == 0 {
            player.advised |= bit;
            self.celebrate_feat(id, Feat::Moment(advice));
        }
    }

    /// Tells everyone who had a part in the death of a player.
    pub(crate) fn picture_death(
        &mut self,
        victim: CreatureId,
        killer: Option<CreatureId>,
        worst: Option<CreatureId>,
    ) {
        let player_behind = |world: &Self, id: Option<CreatureId>| {
            let id = world.leader(id?);
            let is_player = world.creature(id)?.player().is_some();
            (is_player && id != victim).then_some(id)
        };
        let killer = player_behind(self, killer);
        let worst = player_behind(self, worst);
        let how = match killer {
            Some(_) => Moment::KilledByPlayer,
            None => Moment::KilledByMonster,
        };
        self.celebrate_feat(victim, Feat::Moment(how));
        // ASSUMED(15.40): the kill is of who did most, as in Canary, and all
        // others only helped.
        let first = worst.or(killer);
        if let Some(first) = first {
            self.celebrate_feat(first, Feat::Moment(Moment::KilledPlayer));
        }
        for (helper, _) in self.hurt_by_players(victim) {
            if Some(helper) != first && helper != victim {
                self.celebrate_feat(helper, Feat::Moment(Moment::HelpedToKill));
            }
        }
    }
}
