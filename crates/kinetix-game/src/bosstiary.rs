// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The bosstiary: how well a player knows each boss, what this gives and the
//! bosses that leave more for it.

use std::sync::Arc;

use crate::{Creature, CreatureId, Feat, GameEvent, MonsterKind, Refusal, World};

/// How hard it is to find a boss.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum BossRank {
    #[default]
    Bane,
    Archfoe,
    Nemesis,
}

impl BossRank {
    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        [Self::Bane, Self::Archfoe, Self::Nemesis]
            .into_iter()
            .find(|rank| *rank as u8 == number)
    }

    /// Kills for prowess, expertise and mastery.
    #[must_use]
    pub fn steps(self) -> [u32; 3] {
        match self {
            Self::Bane => [25, 100, 300],
            Self::Archfoe => [5, 20, 60],
            Self::Nemesis => [1, 3, 5],
        }
    }

    /// Boss points each of these gives.
    #[must_use]
    pub fn points(self) -> [u32; 3] {
        match self {
            Self::Bane => [5, 15, 30],
            Self::Archfoe | Self::Nemesis => [10, 30, 60],
        }
    }

    /// From 0 to 3.
    #[must_use]
    pub fn stage(self, kills: u32) -> u8 {
        let reached = self.steps().into_iter().filter(|&step| kills >= step);
        reached.fold(0, |stage, _| stage + 1)
    }
}

/// The place of a boss in the bosstiary.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boss {
    pub race: u16,
    pub rank: BossRank,
}

/// The bosses a player chose to get more from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BossPlaces {
    /// Zero for none.
    pub chosen: [u16; 2],
    /// How often one was taken out, which makes the next time dearer.
    pub removals: u8,
}

/// The creature and the boss that give more today.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boosted {
    pub beast: u16,
    pub boss: u16,
}

/// Points that open the second place.
pub const SECOND_PLACE: u32 = 1500;
/// What the boss of the day gives more, in a hundred.
pub const BOOSTED_BOSS_BONUS: u16 = 250;
/// What one kill of the boss of the day counts for.
pub const BOOSTED_BOSS_KILLS: u32 = 4;

/// What so many points give, in a hundred.
#[must_use]
pub fn boss_bonus(points: u32) -> u16 {
    let bonus = match points {
        0..=250 => 25 + points / 10,
        251..1250 => 37 + (points + 10) / 20,
        _ => {
            let root = (8 * ((points - 1250) / 5) + 81).isqrt();
            100 + (root - 9) / 2
        }
    };
    u16::try_from(bonus).unwrap_or(u16::MAX)
}

/// The points from which a bonus is given.
#[must_use]
pub fn points_for_bonus(bonus: u16) -> u32 {
    let bonus = u32::from(bonus);
    match bonus {
        0..=25 => 0,
        26..=50 => 10 * bonus - 250,
        51..=100 => 20 * bonus - 750,
        _ => (5 * bonus * bonus + 48_000 - 955 * bonus) / 2,
    }
}

impl World {
    #[must_use]
    pub fn boss(&self, race: u16) -> Option<&Arc<MonsterKind>> {
        self.monster_kind(self.bosses.get(&race)?)
    }

    pub fn bosses(&self) -> impl Iterator<Item = Boss> + '_ {
        self.bosses.keys().filter_map(|&race| self.boss(race)?.boss)
    }

    /// The creature and the boss of the day.
    #[must_use]
    pub fn boosted(&self) -> Boosted {
        self.boosted
    }

    /// Chooses the creature and the boss of the day, the same ones however
    /// often the server starts on that day.
    pub fn choose_boosted(&mut self) {
        const DAY: u64 = 24 * 60 * 60;
        let mut chance = crate::chance::Chance::seeded(self.unix_time() / DAY);
        let beasts = self.beasts().filter(|(_, kind)| kind.experience > 0);
        let beasts: Vec<_> = beasts.map(|(beast, _)| beast.race).collect();
        let bosses = self.bosses().filter(|boss| boss.rank == BossRank::Archfoe);
        let bosses: Vec<_> = bosses.map(|boss| boss.race).collect();
        self.boosted = Boosted {
            beast: chance.pick(&beasts).copied().unwrap_or(0),
            boss: chance.pick(&bosses).copied().unwrap_or(0),
        };
    }

    /// How well a player knows a boss, from 0 to 3.
    #[must_use]
    pub fn boss_stage(&self, id: CreatureId, race: u16) -> u8 {
        let boss = self.boss(race).and_then(|kind| kind.boss);
        let kills = self.hunts(id).map_or(0, |hunts| hunts.kills(race));
        boss.map_or(0, |boss| boss.rank.stage(kills))
    }

    /// What a player earned for knowing bosses. It comes from the kills, so
    /// it is not kept.
    #[must_use]
    pub fn boss_points(&self, id: CreatureId) -> u32 {
        let Some(hunts) = self.hunts(id) else {
            return 0;
        };
        let known = hunts.tallies.iter().filter_map(|(&race, tally)| {
            let rank = self.boss(race)?.boss?.rank;
            let stage = rank.stage(tally.kills);
            Some(rank.points().into_iter().take(stage.into()).sum::<u32>())
        });
        known.sum()
    }

    /// What more a player gets from the boss in a place, in a hundred.
    #[must_use]
    pub fn boss_place_bonus(&self, id: CreatureId, race: u16) -> u16 {
        const MASTERY: u16 = 25;
        let mastery = self.boss_stage(id, race) == 3;
        boss_bonus(self.boss_points(id)) + if mastery { MASTERY } else { 0 }
    }

    pub(crate) fn count_boss_kills(&mut self, id: CreatureId, boss: Boss, amount: u32) {
        let times = match self.boosted.boss == boss.race {
            true => BOOSTED_BOSS_KILLS,
            false => 1,
        };
        let before = self.boss_stage(id, boss.race);
        let Some(hunts) = self.hunts_mut(id) else {
            return;
        };
        let tally = hunts.tallies.entry(boss.race).or_default();
        let found = tally.kills > 0;
        tally.kills = tally.kills.saturating_add(amount.saturating_mul(times));
        let (kills, tracked) = (tally.kills, tally.tracked);
        let stage = boss.rank.stage(kills);
        let race = boss.race;
        if amount > 0 {
            self.celebrate_feat(id, Feat::Moment(crate::Moment::BossDefeated));
        }
        // ASSUMED(15.40): the client says "discovered" for 1 and "progressed"
        // for the rest, so the first kill is told of only once.
        let told = match found {
            _ if kills == 0 => None,
            false => Some(1),
            true => (stage > before).then_some(stage + 1),
        };
        if let Some(stage) = told {
            self.celebrate_feat(id, Feat::Boss { race, stage });
        }
        if stage > before {
            self.emit(GameEvent::BossLearned {
                id,
                race: boss.race,
            });
            if stage >= crate::podium::PROWESS {
                self.reward_prowess(id);
            }
        }
        if tracked {
            self.tell_once(GameEvent::TrackedChanged { id });
        }
    }

    /// Gold for taking a boss out of a place.
    #[must_use]
    pub fn boss_removal_price(&self, id: CreatureId) -> u32 {
        let player = self.creature(id).and_then(Creature::player);
        match player.map_or(0, |player| player.boss_places.removals) {
            0 => 0,
            times => 300_000 * (u32::from(times) + 1) - 500_000,
        }
    }

    /// Puts a boss in a place, from 0, or takes out the one there with a zero.
    ///
    /// # Errors
    /// Fails with what the player is told.
    pub fn place_boss(&mut self, id: CreatureId, place: u8, race: u16) -> Result<(), Refusal> {
        let place = usize::from(place);
        let today = self.boosted.boss;
        let player = self.creature(id).and_then(Creature::player);
        let places = player.ok_or(Refusal::Impossible)?.boss_places;
        let old = *places.chosen.get(place).ok_or(Refusal::Impossible)?;
        let mut removed = false;
        if race == 0 {
            if old == 0 {
                return Err(Refusal::Impossible);
            }
            // The boss of the day gives nothing in a place, so it may leave.
            if old != today {
                self.pay(id, self.boss_removal_price(id).into(), true)?;
                removed = true;
            }
        } else {
            let open = place == 0 || self.boss_points(id) >= SECOND_PLACE;
            let free = old == 0 && !places.chosen.contains(&race) && race != today;
            if !open || !free || self.boss_stage(id, race) == 0 {
                return Err(Refusal::Impossible);
            }
        }
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            let places = &mut player.boss_places;
            if let Some(chosen) = places.chosen.get_mut(place) {
                *chosen = race;
            }
            places.removals = places.removals.saturating_add(removed.into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn points_and_bonus_agree() {
        for bonus in 26..400 {
            let points = points_for_bonus(bonus);
            assert_eq!(boss_bonus(points), bonus, "at {points}");
            assert_eq!(boss_bonus(points - 1), bonus - 1, "before {points}");
        }
    }
}
