// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What equipment with a tier from the forge does in a fight.

use kinetix_core::Outfit;
use kinetix_data::{gear::Arm, items::ItemTypes, items::Wear};

use crate::{
    Affliction, Ailment, Creature, CreatureId, Favor, GameEvent, MessageKind, Vocation, Work,
    World, spell::Wait,
};

/// What a tier gives, by where the item is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TierPower {
    /// Weapons: sometimes an attack is much stronger.
    Onslaught,
    /// Armors: sometimes an attack does nothing.
    Ruse,
    /// Helmets: sometimes spells come back sooner.
    Momentum,
    /// Legs: sometimes the player becomes an avatar.
    Transcendence,
    /// Boots: all the others happen more often.
    Amplification,
}

/// Hundredths an onslaught adds to the damage.
pub(crate) const ONSLAUGHT: u32 = 60;
/// Chances are in hundredths of a percent.
const WHOLE: u32 = 10_000;
/// How often momentum and transcendence may happen, and by how much the
/// first shortens waits.
const LOOK_EVERY: u64 = 2_000;
const SOONER: u32 = 2_000;
const TRANSCENDS_MS: u32 = 7_000;
/// The stage of the avatar that transcendence gives.
const LAST_STAGE: u8 = 3;

pub(crate) mod shown {
    pub const DODGE: u16 = 231;
    pub const HOURGLASS: u16 = 232;
    pub const AVATAR: u16 = 244;
}

impl TierPower {
    #[must_use]
    pub fn of(types: &ItemTypes, type_id: u16) -> Option<Self> {
        match types.gear(type_id).map(|gear| gear.arm) {
            Some(Arm::Melee(_) | Arm::Launcher(_) | Arm::Thrown | Arm::Wand) => {
                return Some(Self::Onslaught);
            }
            None | Some(Arm::None) => {}
            Some(_) => return None,
        }
        Some(match types.get(type_id)?.wear? {
            Wear::Slot(1) => Self::Momentum,
            Wear::Slot(4) => Self::Ruse,
            Wear::Slot(7) => Self::Transcendence,
            Wear::Slot(8) => Self::Amplification,
            _ => return None,
        })
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Onslaught => "Onslaught",
            Self::Ruse => "Ruse",
            Self::Momentum => "Momentum",
            Self::Transcendence => "Transcendence",
            Self::Amplification => "Amplification",
        }
    }

    /// Percent of a tier.
    /// The curves give every number the official game told (tibia.com, news
    /// 8087, 8140 and 8277), which are those of the test below: all of
    /// amplification, and some of the others.
    /// ASSUMED(15.40): the other tiers of the others.
    #[must_use]
    pub fn percent(self, tier: u8) -> f64 {
        if tier == 0 {
            return 0.0;
        }
        let [square, line, start] = match self {
            Self::Onslaught => [0.05, 0.4, 0.05],
            Self::Ruse => [0.030_757_6, 0.440_697, 0.026],
            Self::Momentum => [0.05, 1.9, 0.05],
            Self::Transcendence => [0.0127, 0.107, 0.0073],
            Self::Amplification => [0.4, 1.7, 0.4],
        };
        let tier = f64::from(tier.min(crate::forge::BEST_TIER));
        square * tier * tier + line * tier + start
    }

    fn slot(self) -> Option<u8> {
        match self {
            Self::Onslaught => None,
            Self::Ruse => Some(4),
            Self::Momentum => Some(1),
            Self::Transcendence => Some(7),
            Self::Amplification => Some(8),
        }
    }
}

/// What tiers did to a player a while ago.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Moment {
    avatar_until: u64,
    looked_at: u64,
    /// When it last tried to hurt someone.
    struck_at: u64,
}

fn hundredths(percent: f64) -> u32 {
    // Never negative, and far below the limits of the type.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let whole = (percent * 100.0).round() as u32;
    whole
}

impl World {
    /// Chance in hundredths of a percent that what a player wears gives by
    /// itself, and with amplification.
    #[must_use]
    pub fn tier_chance(&self, id: CreatureId, power: TierPower) -> (u32, u32) {
        let own = self.tier_percent(id, power);
        if own == 0.0 {
            return (0, 0);
        }
        let amplified = TierPower::Amplification;
        let more = match power {
            TierPower::Amplification => 0.0,
            _ => self.tier_percent(id, amplified) + self.favor(id, Favor::Tier(amplified)),
        };
        (hundredths(own), hundredths(own * (1.0 + more / 100.0)))
    }

    /// Chance of the same that the calendar gives, even without a tier.
    ///
    /// ASSUMED(15.40): it is not amplified, as in Canary.
    #[must_use]
    pub fn tier_favor(&self, id: CreatureId, power: TierPower) -> u32 {
        hundredths(self.favor(id, Favor::Tier(power)))
    }

    /// All the chance of what a tier does.
    #[must_use]
    pub fn whole_tier_chance(&self, id: CreatureId, power: TierPower) -> u32 {
        self.tier_chance(id, power).1 + self.tier_favor(id, power)
    }

    fn tier_percent(&self, id: CreatureId, power: TierPower) -> f64 {
        let slot = power.slot().or_else(|| Some(self.weapon(id)?.0));
        let worn = || {
            let creature = self.creature(id)?;
            let player = creature.player()?;
            let item = player.body.get(usize::from(slot?))?.as_ref()?;
            let tier = Self::tier_of(item);
            let useful = tier > 0
                && TierPower::of(&self.types, item.type_id) == Some(power)
                && self
                    .types
                    .gear(item.type_id)
                    .is_none_or(|gear| player.meets(gear));
            useful.then(|| power.percent(tier))
        };
        worn().unwrap_or(0.0)
    }

    fn tier_happens(&mut self, chance: u32) -> bool {
        chance > 0 && self.chance.one_in(chance, WHOLE)
    }

    /// Whether an attack of a player is an onslaught, for all it hits.
    pub(crate) fn onslaught(&mut self, by: CreatureId) -> bool {
        let now = self.now;
        let Some(player) = self.creatures.get_mut(by).and_then(Creature::player_mut) else {
            return false;
        };
        player.tiers.struck_at = now;
        let chance = self.whole_tier_chance(by, TierPower::Onslaught);
        self.tier_happens(chance)
    }

    /// Whether a creature avoids an attack, with its armor or its wheel.
    pub(crate) fn dodges(&mut self, id: CreatureId) -> bool {
        let wheel = self.powers(id).map_or(0, |powers| powers.dodge);
        let ruse = self.whole_tier_chance(id, TierPower::Ruse);
        if !self.tier_happens(ruse + u32::from(wheel)) {
            return false;
        }
        if let Some(here) = self.creature(id).map(Creature::position) {
            self.show_effect(here, shown::DODGE);
        }
        self.tell(id, MessageKind::Attention, "You dodged an attack.");
        true
    }

    /// The stage of the avatar that transcendence made of a player, or zero.
    pub(crate) fn transcends(&self, id: CreatureId) -> u8 {
        let player = self.creature(id).and_then(Creature::player);
        let until = player.map_or(0, |player| player.tiers.avatar_until);
        if until > self.now { LAST_STAGE } else { 0 }
    }

    /// Once a second: what helmets and legs may do in a fight.
    pub(crate) fn review_tiers(&mut self, id: CreatureId) {
        let now = self.now;
        let fights = self.is_fighting(id);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let tiers = &mut player.tiers;
        let ended = tiers.avatar_until > 0 && tiers.avatar_until <= now;
        if ended {
            tiers.avatar_until = 0;
        }
        let looks = fights && now >= tiers.looked_at + LOOK_EVERY;
        if looks {
            tiers.looked_at = now;
        }
        // ASSUMED(15.40): only who has just attacked, as in Canary.
        let attacks = tiers.struck_at > 0 && now < tiers.struck_at + LOOK_EVERY;
        if ended {
            self.tell_once(GameEvent::SkillsChanged { id });
        }
        if !looks {
            return;
        }
        let wheel = self.powers(id).map_or(0, |powers| powers.momentum);
        let momentum = self.whole_tier_chance(id, TierPower::Momentum);
        if self.tier_happens(momentum + u32::from(wheel)) {
            self.gain_momentum(id);
        }
        // ASSUMED(15.40): who already is an avatar does not become another.
        if attacks && self.transcends(id) == 0 && self.avatar_left(id) == 0 {
            let chance = self.whole_tier_chance(id, TierPower::Transcendence);
            if self.tier_happens(chance) {
                self.transcend(id);
            }
        }
    }

    /// Shortens the waits of spells, though not those of the main groups.
    fn gain_momentum(&mut self, id: CreatureId) {
        const SUPPORT: u8 = 3;
        self.hasten(id, SOONER, |wait| match wait {
            Wait::Spell(_) => true,
            Wait::Group(group) => group > SUPPORT,
        });
        if let Some(here) = self.creature(id).map(Creature::position) {
            self.show_effect(here, shown::HOURGLASS);
        }
        self.tell(id, MessageKind::Attention, "Momentum was triggered.");
    }

    fn transcend(&mut self, id: CreatureId) {
        let until = self.now + u64::from(TRANSCENDS_MS);
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let here = creature.position;
        let Some(player) = creature.player_mut() else {
            return;
        };
        let look = match Vocation::base_of(player.vocation) {
            1 => 1595,
            2 => 1596,
            3 => 1594,
            4 => 1593,
            9 => 1823,
            _ => return,
        };
        player.tiers.avatar_until = until;
        let outfit = Outfit {
            look,
            ..Outfit::default()
        };
        let what = Affliction {
            work: Work::Outfit(outfit),
            ..Affliction::simple(Ailment::Outfit, Some(TRANSCENDS_MS))
        };
        self.afflict(id, &what, None);
        self.show_effect(here, shown::AVATAR);
        self.tell_once(GameEvent::SkillsChanged { id });
        self.tell(id, MessageKind::Attention, "Transcendence was triggered.");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tiers_give_the_known_chances() {
        let of = |power: TierPower, tier| hundredths(power.percent(tier));
        assert_eq!(of(TierPower::Onslaught, 0), 0);
        assert_eq!(of(TierPower::Onslaught, 4), 245);
        assert_eq!(
            [2, 3, 10].map(|tier| of(TierPower::Ruse, tier)),
            [103, 162, 751]
        );
        assert_eq!(of(TierPower::Momentum, 10), 2_405);
        // Told by the official game.
        assert_eq!(of(TierPower::Onslaught, 2), 105);
        assert_eq!(of(TierPower::Ruse, 6), 378);
        assert_eq!(
            [2, 5].map(|tier| of(TierPower::Momentum, tier)),
            [405, 1_080]
        );
        assert_eq!(of(TierPower::Transcendence, 3), 44);
        assert_eq!(
            [1, 2, 3, 4, 5, 6, 7, 8, 9, 10].map(|tier| of(TierPower::Amplification, tier)),
            [
                250, 540, 910, 1_360, 1_890, 2_500, 3_190, 3_960, 4_810, 5_740
            ]
        );
        assert_eq!(of(TierPower::Transcendence, 1), 13);
    }
}
