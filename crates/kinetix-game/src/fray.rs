// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What each character did in the fight against a boss that rewards all who
//! took part. It is kept by character and not by creature: who dies and comes
//! back is another creature, but did not lose what it had done.
//!
//! By CipSoft (tibia.com, news 2486 and 5323): dealing damage, suffering it
//! and healing others count, but only for who hurt the boss, be it by a single
//! point. An attack that the boss resists as a whole is none.

use crate::{Creature, CreatureId, World, death::MEMORY_MS};

/// What one character did.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Effort {
    pub character: u32,
    pub dealt: u64,
    pub suffered: u64,
    pub healed: u64,
    /// When it last did something.
    at: u64,
}

impl World {
    fn is_reward_boss(&self, id: CreatureId) -> bool {
        let monster = self.creature(id).and_then(Creature::monster);
        monster.is_some_and(|monster| monster.kind.reward_boss)
    }

    fn effort(&mut self, boss: CreatureId, character: u32) -> &mut Effort {
        let now = self.now;
        let all = self.frays.entry(boss).or_default();
        let known = all.iter().position(|it| it.character == character);
        let index = known.unwrap_or_else(|| {
            all.push(Effort {
                character,
                dealt: 0,
                suffered: 0,
                healed: 0,
                at: now,
            });
            all.len() - 1
        });
        // It was either found there or has just been put there.
        #[allow(clippy::indexing_slicing)]
        let effort = &mut all[index];
        effort.at = now;
        effort
    }

    /// A monster that was already hurt may have become such a boss.
    pub(crate) fn begin_fray(&mut self, id: CreatureId) {
        if self.is_reward_boss(id) && !self.frays.contains_key(&id) {
            let wounds: Vec<_> = self.wounds(id).collect();
            for (by, amount, _) in wounds {
                self.note_effort(id, by, u32::try_from(amount).unwrap_or(u32::MAX));
            }
        }
    }

    /// Someone was hurt, which counts if either is such a boss.
    pub(crate) fn note_effort(&mut self, victim: CreatureId, by: CreatureId, amount: u32) {
        let amount = u64::from(amount);
        if self.is_reward_boss(victim) {
            if let Some(character) = self.character_of(self.leader(by)) {
                let effort = self.effort(victim, character);
                effort.dealt = effort.dealt.saturating_add(amount);
            }
        } else if self.is_reward_boss(by)
            && let Some(character) = self.character_of(victim)
        {
            let effort = self.effort(by, character);
            effort.suffered = effort.suffered.saturating_add(amount);
        }
    }

    /// Someone healed another, which counts for the bosses that one fights.
    ///
    /// ASSUMED(15.40): only the health that was really given back.
    pub(crate) fn note_care(&mut self, healed: CreatureId, by: CreatureId, amount: u32) {
        let (Some(patient), Some(healer)) = (
            self.character_of(healed),
            self.character_of(self.leader(by)),
        ) else {
            return;
        };
        if patient == healer || self.frays.is_empty() {
            return;
        }
        let since = self.now.saturating_sub(MEMORY_MS);
        let fights = |all: &Vec<Effort>| {
            all.iter()
                .any(|it| it.character == patient && it.at >= since)
        };
        let bosses = self.frays.iter().filter(|(_, all)| fights(all));
        let bosses: Vec<_> = bosses.map(|(&boss, _)| boss).collect();
        for boss in bosses {
            let effort = self.effort(boss, healer);
            effort.healed = effort.healed.saturating_add(amount.into());
        }
    }

    /// Those who took part in a fight and are in the world now.
    ///
    /// ASSUMED(15.40): who did nothing for five minutes, or is not in the game
    /// when the boss falls, gets nothing, as players tell (tibiaqa.com, 20005
    /// and 38597).
    pub(crate) fn efforts(&self, boss: CreatureId) -> Vec<(CreatureId, Effort)> {
        let since = self.now.saturating_sub(MEMORY_MS);
        let all = self.frays.get(&boss).into_iter().flatten();
        all.filter(|it| it.dealt > 0 && it.at >= since)
            .filter_map(|it| Some((self.player_of(it.character)?, *it)))
            .collect()
    }
}
