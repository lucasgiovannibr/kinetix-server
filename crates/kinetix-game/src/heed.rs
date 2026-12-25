// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Moments of a creature that scripts asked to answer for. The world stops
//! there and goes on when whoever takes the trigger tells it to.

use kinetix_core::Element;

use crate::{Creature, CreatureId, Mark, Trigger, World};

/// Damage still to be done: up to two elements.
pub type Hurt = [(Element, u32); 2];

/// What a wound or a cure comes from, as scripts number it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Origin {
    /// Straight from a script, which is not asked about its own doing.
    Script = 0,
    Condition = 1,
    #[default]
    Spell = 2,
    Melee = 3,
    Ranged = 4,
}

impl Origin {
    #[must_use]
    pub fn numbered(number: u8) -> Self {
        match number {
            0 => Self::Script,
            1 => Self::Condition,
            3 | 6 => Self::Melee,
            4 => Self::Ranged,
            _ => Self::Spell,
        }
    }
}

/// What scripts want to hear about a creature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Heeds(u8);

impl Heeds {
    /// Every second it is awake.
    pub const THINKS: Self = Self(1);
    /// Before it loses health, which a script may change.
    pub const HURT: Self = Self(1 << 1);
    /// Before the blow that would end it, which a script may stop.
    pub const DYING: Self = Self(1 << 2);
    /// Once it is in the world.
    pub const BORN: Self = Self(1 << 3);
    /// What players say near a monster.
    pub const HEARS: Self = Self(1 << 4);
    /// Every wound from a player, to a monster.
    pub const ATTACKED: Self = Self(1 << 5);
    /// Every wound a player gives to a monster.
    pub const STRIKES: Self = Self(1 << 6);

    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "think" => Self::THINKS,
            "hurt" => Self::HURT,
            "dying" => Self::DYING,
            "born" => Self::BORN,
            "hears" => Self::HEARS,
            "attacked" => Self::ATTACKED,
            "strikes" => Self::STRIKES,
            _ => return None,
        })
    }

    #[must_use]
    pub fn has(self, what: Self) -> bool {
        self.0 & what.0 != 0
    }

    #[must_use]
    pub fn with(self, what: Self) -> Self {
        Self(self.0 | what.0)
    }

    #[must_use]
    pub fn without(self, what: Self) -> Self {
        Self(self.0 & !what.0)
    }
}

impl World {
    /// Starts or stops telling scripts about something of a creature.
    pub fn heed(&mut self, id: CreatureId, what: Heeds, wanted: bool) {
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.heeds = if wanted {
                creature.heeds.with(what)
            } else {
                creature.heeds.without(what)
            };
        }
    }

    /// Takes health, or mana, after everything that protects. Scripts that
    /// asked for it come first.
    pub(crate) fn wound(
        &mut self,
        id: CreatureId,
        parts: Hurt,
        by: Option<CreatureId>,
        origin: Origin,
        mark: Mark,
    ) {
        let asks = self
            .creature(id)
            .is_some_and(|it| it.health() > 0 && it.heeds.has(Heeds::HURT));
        if let Some(by) = by
            && self
                .creature(id)
                .is_some_and(|it| it.heeds.has(Heeds::ATTACKED))
            && self.creature(by).is_some_and(|it| it.player().is_some())
        {
            self.triggers.push_back(Trigger::Attacked { id, by });
        }
        if let Some(by) = by
            && self
                .creature(by)
                .is_some_and(|it| it.heeds.has(Heeds::STRIKES))
            && self.creature(id).is_some_and(|it| it.monster().is_some())
        {
            self.triggers.push_back(Trigger::Struck { id, by });
        }
        if asks && origin != Origin::Script {
            self.triggers.push_back(Trigger::Hurt {
                id,
                by,
                parts,
                origin,
                mark,
            });
        } else {
            self.go_on_hurting(id, parts, by, mark);
        }
    }

    /// Goes on with the damage, or the cure, of a [`Trigger::Hurt`].
    pub fn go_on_hurting(
        &mut self,
        id: CreatureId,
        mut parts: Hurt,
        by: Option<CreatureId>,
        mark: Mark,
    ) {
        let mut healed = 0_u32;
        for part in &mut parts {
            if part.0 == Element::Healing {
                healed = healed.saturating_add(std::mem::take(part).1);
            }
        }
        if healed > 0 {
            self.finish_healing(id, healed, by);
        }
        if parts.iter().all(|part| part.1 == 0) {
            return;
        }
        let total = parts
            .iter()
            .fold(0_u32, |sum, part| sum.saturating_add(part.1));
        let asks = self
            .creature(id)
            .is_some_and(|it| it.heeds.has(Heeds::DYING) && it.health() > 0)
            && self.creature(id).map_or(0, Creature::health) <= total;
        if asks {
            self.triggers.push_back(Trigger::Dying {
                id,
                by,
                parts,
                mark,
            });
        } else {
            self.finish_wound(id, parts, by, mark);
        }
    }
}
