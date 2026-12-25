// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Areas whose monsters are as dangerous as each player chooses.
//!
//! The level belongs to the player, not to the monster, and the lowest one in
//! a party counts for all of it. It is worked out whenever it is needed, so
//! nothing has to follow who joins, leaves or walks out of the area.
//!
//! What the levels do is told by the makers of the game, but not how much:
//! the amounts come from Canary, all of them ASSUMED(15.40). The bonus of
//! loot no longer exists since September 2026.

use kinetix_core::Element;

use crate::{Creature, CreatureId, Icon, MessageKind, World, describe::sentence, tier::shown};

/// Chance of a monster to dodge, for each level, in hundredths of a percent.
/// It is certain at the last level anyone can reach.
const DODGE: u32 = 85;
/// Chance of a critical hit of a monster, in hundredths of a percent.
const CRITICAL: u32 = 750;
/// How long after one the next can come.
const CRITICAL_EVERY_MS: u64 = 2_000;
/// What it adds, in hundredths of a percent: at first and for each level more.
const FURY: (u32, u32) = (5_000, 25);
/// Added to all damage for each level, in hundredths of a percent.
const DAMAGE: u32 = 200;
/// Added to the experience for each level, in thousandths.
const EXPERIENCE: u32 = 35;

const ICON_KEY: &str = "hazard";
/// The list of the client for what quests show, and the icon in it.
const ICON: (u8, u8) = (0, 22);

/// What a player chose, and what follows it in a fight.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Risk {
    /// Zero until it chooses, which is the same as the first one.
    chosen: u16,
    /// No critical hit of a hazard before this.
    calm_until: u64,
}

impl World {
    /// Chooses the level of a player.
    pub fn set_hazard(&mut self, id: CreatureId, level: u16) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        player.risk.chosen = level;
        self.show_hazard(id);
    }

    /// The level that counts for a player: none outside of these areas.
    #[must_use]
    pub fn hazard_of(&self, id: CreatureId) -> u16 {
        if !self.is_in_hazard(id) {
            return 0;
        }
        let chosen = |id| {
            let player = self.creature(id).and_then(Creature::player);
            player.map(|player| player.risk.chosen.max(1))
        };
        let party = self.companions(id).chain([id]);
        party.filter_map(chosen).min().unwrap_or(0)
    }

    /// Whether a monster is a danger as the level says.
    #[must_use]
    pub fn is_hazardous(&self, id: CreatureId) -> bool {
        let Some(creature) = self.creature(id) else {
            return false;
        };
        let is_spared = creature.quirks.as_ref().is_some_and(|it| it.spared);
        let master = creature.master.and_then(|master| self.creature(master));
        let serves_player = master.is_some_and(|master| master.player().is_some());
        creature.monster().is_some() && !is_spared && !serves_player && self.is_in_hazard(id)
    }

    /// Makes a monster the same at every level, or as the others again.
    pub fn spare_hazard(&mut self, id: CreatureId, spared: bool) {
        if let Some(quirks) = self.quirks(id) {
            quirks.spared = spared;
        }
    }

    /// The lowest level a monster was fought at.
    #[must_use]
    pub fn hazard_faced(&self, id: CreatureId) -> Option<u16> {
        self.creature(id)?.quirks.as_ref()?.faced
    }

    fn is_in_hazard(&self, id: CreatureId) -> bool {
        let mut areas = self.regions.iter().filter(|it| it.is_hazardous).peekable();
        areas.peek().is_some()
            && self
                .creature(id)
                .is_some_and(|it| areas.any(|area| area.contains(it.position())))
    }

    /// The level of a fight, which the monster remembers.
    fn face_hazard(&mut self, monster: CreatureId, player: CreatureId) -> u32 {
        if !self.is_hazardous(monster) {
            return 0;
        }
        let level = self.hazard_of(player);
        if level > 0
            && let Some(quirks) = self.quirks(monster)
        {
            quirks.faced = Some(quirks.faced.map_or(level, |before| before.min(level)));
        }
        level.into()
    }

    /// Whether a monster avoids the attack of a player.
    pub(crate) fn dodges_by_hazard(&mut self, id: CreatureId, by: CreatureId) -> bool {
        // What a creature of a player does is done at the level of the player.
        let player = self.leader(by);
        let level = self.face_hazard(id, player);
        if level == 0 || self.chance.between(1, 10_000) > level * DODGE {
            return false;
        }
        if let Some(here) = self.creature(id).map(Creature::position) {
            self.show_effect(here, shown::DODGE);
        }
        if let Some(monster) = self.named(id) {
            let text = format!("{} has dodged your attack. (Hazard)", monster.described);
            self.tell(player, MessageKind::Attention, &sentence(&text));
        }
        true
    }

    /// Makes a hit of a monster worse. Tells what a critical hit added, in
    /// hundredths, or zero without one.
    pub(crate) fn worsen(
        &mut self,
        by: CreatureId,
        id: CreatureId,
        is_critical: bool,
        parts: &mut [(Element, u32); 2],
    ) -> u32 {
        let level = self.face_hazard(by, id);
        if level == 0 {
            return 0;
        }
        let now = self.now;
        let lucky = !is_critical && self.chance.between(1, 10_000) <= CRITICAL;
        let mut fury = 0;
        if lucky
            && let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut)
            && player.risk.calm_until <= now
        {
            player.risk.calm_until = now + CRITICAL_EVERY_MS;
            fury = FURY.0 + FURY.1 * (level - 1);
        }
        for (_, amount) in parts {
            *amount = raise(raise(*amount, fury), DAMAGE * level);
        }
        fury / 100
    }

    /// Experience for a kill, in thousandths of the usual.
    pub(crate) fn hazard_experience(&self, id: CreatureId) -> u32 {
        1_000 + EXPERIENCE * u32::from(self.hazard_of(id))
    }

    /// Shows the level that counts beside the name of a player and of those in
    /// its party.
    pub(crate) fn show_hazard(&mut self, id: CreatureId) {
        for id in self.companions(id).chain([id]).collect::<Vec<_>>() {
            match self.hazard_of(id) {
                0 => self.remove_icon(id, ICON_KEY),
                count => self.set_icon(
                    id,
                    Icon {
                        key: ICON_KEY.into(),
                        category: ICON.0,
                        icon: ICON.1,
                        count,
                    },
                ),
            }
        }
    }
}

/// An amount with some more, in hundredths of a percent.
fn raise(amount: u32, more: u32) -> u32 {
    let whole = u64::from(amount) * u64::from(10_000 + more);
    u32::try_from(whole.div_ceil(10_000)).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_raise_damage() {
        assert_eq!(raise(100, 0), 100);
        assert_eq!(raise(100, DAMAGE * 12), 124);
        assert_eq!(raise(0, DAMAGE), 0);
        assert_eq!(raise(u32::MAX, DAMAGE), u32::MAX);
    }
}
