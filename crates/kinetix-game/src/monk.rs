// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What only monks have: harmony, gathered and spent by their spells, and
//! the virtue they follow.

use crate::{Ailment, Creature, CreatureId, GameEvent, World, combat::effect, spell::Wait};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(u8)]
pub enum Virtue {
    #[default]
    None = 0,
    Harmony = 1,
    Justice = 2,
    Sustain = 3,
}

impl Virtue {
    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        [Self::None, Self::Harmony, Self::Justice, Self::Sustain]
            .into_iter()
            .find(|&virtue| virtue as u8 == number)
    }
}

const MOST_HARMONY: u8 = 5;

/// What the level alone adds to damage and healing (tibia.com, news 6972): one
/// for every 5 levels up to 500, for every 6 up to 1100, for every 7 up to 1800
/// and so on, which makes each stretch worth a hundred.
#[must_use]
pub fn flat_bonus(level: u32) -> u32 {
    const EACH: u32 = 100;
    let (mut left, mut levels, mut bonus) = (level, 5, 0);
    while left >= levels * EACH {
        left -= levels * EACH;
        levels += 1;
        bonus += EACH;
    }
    bonus + left / levels
}

impl World {
    pub(crate) fn is_monk(&self, id: CreatureId) -> bool {
        self.creature(id)
            .and_then(Creature::player)
            .is_some_and(|player| matches!(player.vocation, 9 | 10))
    }

    /// Monks are serene unless crowded while others help them.
    #[must_use]
    pub fn is_serene(&self, id: CreatureId) -> bool {
        self.is_monk(id) && (self.has_condition(id, Ailment::Serene) || !self.is_crowded(id))
    }

    pub fn set_virtue(&mut self, id: CreatureId, virtue: Virtue) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut)
            && player.virtue != virtue
        {
            player.virtue = virtue;
            self.tell_once(GameEvent::SkillsChanged { id });
            self.tell_once(GameEvent::MonkChanged { id });
        }
    }

    /// Gathers harmony, which heals.
    pub fn build_harmony(&mut self, id: CreatureId, charges: u8) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let charges = charges.min(MOST_HARMONY.saturating_sub(player.harmony));
        if charges > 0 {
            player.harmony += charges;
            self.heal_with_harmony(id, charges);
            self.tell_once(GameEvent::MonkChanged { id });
        }
    }

    /// Spends all the harmony. Returns how much there was.
    pub fn spend_harmony(&mut self, id: CreatureId) -> u8 {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return 0;
        };
        let spent = std::mem::take(&mut player.harmony);
        let begins_again = player.virtue == Virtue::Harmony;
        self.heal_with_harmony(id, spent);
        if begins_again {
            self.build_harmony(id, 1);
        }
        self.tell_once(GameEvent::MonkChanged { id });
        self.begin_sanctuary(id, spent);
        spent
    }

    /// Hundredths of the damage of the spells that spend harmony.
    #[must_use]
    pub fn harmony_bonus(&self, id: CreatureId) -> f64 {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return 1.0;
        };
        let each = 7.0 + f64::from(self.ascetic(id)) + 0.005 * f64::from(player.level);
        let each = match player.virtue {
            Virtue::Harmony if self.is_serene(id) => each * 2.0,
            Virtue::Harmony => each * 1.5,
            _ => each,
        };
        1.0 + each * f64::from(player.harmony) / 100.0
    }

    fn heal_with_harmony(&mut self, id: CreatureId, charges: u8) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let position = creature.position;
        let level = creature.player().map_or(0, |player| player.level);
        let whole = flat_bonus(level) * (100 + 5 * u32::from(charges));
        let least = (whole * 2).div_ceil(100).max(10);
        let most = (whole * 23).div_ceil(1000).max(25);
        let amount = self.chance.around_middle(least, most.max(least));
        self.show_effect(position, effect::MAGIC_BLUE);
        // Virtues do not add to it.
        self.heal(id, amount, None, crate::Origin::Spell);
    }

    /// Makes a spell wait this long, whatever it says by itself.
    pub fn wait_spell(&mut self, id: CreatureId, spell: u16, time: u32) {
        // Those of the wheel wait as it says, once they are paid for.
        if crate::Powers::lesson(spell).is_some() {
            return;
        }
        let now = self.now;
        self.make_wait(id, Wait::Spell(spell), time, now);
    }

    /// Shortens waits by some milliseconds, or ends them when it is zero:
    /// those of these spells, or everything without a list.
    pub fn shorten_waits(&mut self, id: CreatureId, spells: Option<&[u16]>, by: u32) {
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let mut changed = Vec::new();
        for (wait, until) in &mut player.waits {
            let chosen = match wait {
                Wait::Spell(spell) => spells.is_none_or(|spells| spells.contains(spell)),
                Wait::Group(_) => true,
            };
            if chosen && *until > now {
                *until = match by {
                    0 => now,
                    by => until.saturating_sub(by.into()).max(now),
                };
                let left = u32::try_from(*until - now).unwrap_or(u32::MAX);
                changed.push((*wait, left));
            }
        }
        player.waits.retain(|&(_, until)| until > now);
        for (wait, time) in changed {
            self.tell_wait(id, wait, time);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_are_worth_less_as_they_grow() {
        let told = [
            (4, 0),
            (100, 20),
            (499, 99),
            (500, 100),
            // The example of the official game.
            (800, 150),
            (1100, 200),
            (1800, 300),
            (2600, 400),
        ];
        for (level, bonus) in told {
            assert_eq!(flat_bonus(level), bonus, "level {level}");
        }
        assert!(flat_bonus(u32::MAX) > 0);
    }
}
