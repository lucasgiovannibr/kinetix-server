// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a player learns faster or does better for a while: the boosts of the
//! store, of the daily reward and of the calendar.
//!
//! All of it is kept with what scripts keep about the player, under the names
//! that scripts use.

use kinetix_core::Data;

use crate::{Creature, CreatureId, GameEvent, Player, TierPower, World, growth::TIRED};

const DAILY_PERCENT: &str = "daily-reward-xp-boost-percent";
const DAILY_MINUTES: &str = "daily-reward-xp-boost";
const STORE_PERCENT: &str = "store-xp-boost.percent";
const STORE_SECONDS: &str = "store-xp-boost.seconds";
const FAVOR_SECONDS: &str = "anniversary-calendar.buff-seconds";
/// The store sells no more than this at a time.
const MOST_SECONDS: u32 = 12 * 3600;

/// What adds to the experience of a hunt, in a hundred, and for how many
/// seconds of hunting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Boosts {
    pub store: (u16, u16),
    pub daily: (u16, u16),
    /// This one does not run out by hunting.
    pub calendar: u16,
    /// Whether the first two wait for the player to rest.
    pub paused: bool,
}

impl Boosts {
    /// All that counts now.
    #[must_use]
    pub fn percent(&self) -> u32 {
        let timed = [self.store, self.daily].into_iter();
        let timed = timed.filter(|&(_, seconds)| seconds > 0 && !self.paused);
        timed.map(|(percent, _)| u32::from(percent)).sum::<u32>() + u32::from(self.calendar)
    }
}

/// What the calendar gives for some hours of fighting.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Favor {
    /// What weapons learn.
    Mastery,
    /// The chance of a kill counting twice in the bestiary.
    Bestiary,
    /// More chance of what a tier does.
    Tier(TierPower),
}

impl Favor {
    fn key(self) -> &'static str {
        match self {
            Self::Mastery => "anniversary-calendar.buff-proficiency-xp",
            Self::Bestiary => "anniversary-calendar.buff-bestiary",
            Self::Tier(TierPower::Onslaught) => "anniversary-calendar.buff-onslaught",
            Self::Tier(TierPower::Ruse) => "anniversary-calendar.buff-ruse",
            Self::Tier(TierPower::Momentum) => "anniversary-calendar.buff-momentum",
            Self::Tier(TierPower::Transcendence) => "anniversary-calendar.buff-transcendence",
            Self::Tier(TierPower::Amplification) => "anniversary-calendar.buff-amplification",
        }
    }
}

impl Player {
    /// A number scripts keep. What is no number, or below zero, is zero.
    fn kept(&self, name: &str) -> f64 {
        let number = match self.data.get(name) {
            // Far from where a number loses its units.
            #[allow(clippy::cast_precision_loss)]
            Some(&Data::Whole(number)) => number as f64,
            Some(&Data::Real(number)) => number,
            _ => 0.0,
        };
        if number.is_finite() {
            number.max(0.0)
        } else {
            0.0
        }
    }

    fn kept_small(&self, name: &str, times: f64) -> u16 {
        // Stops at the limits of the type.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let small = (self.kept(name) * times).round() as u16;
        small
    }

    #[must_use]
    pub fn boosts(&self) -> Boosts {
        Boosts {
            store: (
                self.kept_small(STORE_PERCENT, 1.0),
                self.kept_small(STORE_SECONDS, 1.0),
            ),
            daily: (
                self.kept_small(DAILY_PERCENT, 1.0),
                self.kept_small(DAILY_MINUTES, 60.0),
            ),
            calendar: self.calendar_percent,
            paused: self.stamina_minutes <= TIRED,
        }
    }

    /// Keeps a number, or forgets it when there is nothing left.
    fn keep(&mut self, name: &str, number: u32) {
        let value = (number > 0).then_some(Data::Whole(number.into()));
        self.data.set(name, value);
    }

    /// Minutes of hunting take the boosts away little by little.
    pub(crate) fn pass_boosts(&mut self, minutes: u16) {
        let boosts = self.boosts();
        if boosts.paused {
            return;
        }
        let minutes = u32::from(minutes);
        let (_, daily) = boosts.daily;
        if daily > 0 {
            let left = (u32::from(daily) / 60).saturating_sub(minutes);
            self.keep(DAILY_MINUTES, left);
            if left == 0 {
                self.keep(DAILY_PERCENT, 0);
            }
        }
        let (_, store) = boosts.store;
        if store > 0 {
            self.keep(STORE_SECONDS, u32::from(store).saturating_sub(minutes * 60));
        }
    }
}

impl World {
    /// What a player has of a favor of the calendar, in a hundred.
    #[must_use]
    pub fn favor(&self, id: CreatureId, favor: Favor) -> f64 {
        let player = self.creature(id).and_then(Creature::player);
        let running = player.filter(|player| player.kept(FAVOR_SECONDS) > 0.0);
        running.map_or(0.0, |player| player.kept(favor.key()))
    }

    /// Whether a kill of a player counts twice in the bestiary.
    pub(crate) fn learns_twice(&mut self, id: CreatureId) -> bool {
        // ASSUMED(15.40): what the calendar shows is the chance of counting
        // twice, as in Canary.
        let chance = self.favor(id, Favor::Bestiary).round().min(100.0);
        // Between zero and a hundred.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let chance = chance as u32;
        chance > 0 && self.chance.percent(chance)
    }

    /// Tells how long a concoction still works, or that it no longer does.
    pub fn set_concoction(&mut self, id: CreatureId, item: u16, seconds: u32) {
        /// There are twenty of them.
        const MOST: usize = 32;
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.concoctions.retain(|&(other, _)| other != item);
            if seconds > 0 && player.concoctions.len() < MOST {
                player.concoctions.push((item, seconds));
            }
        }
    }

    /// Times each kill counts in the bestiary because of a concoction.
    pub(crate) fn betterment(&self, id: CreatureId) -> u32 {
        const BESTIARY_BETTERMENT: u16 = 36_728;
        let player = self.creature(id).and_then(Creature::player);
        let known = player.is_some_and(|player| {
            let mut all = player.concoctions.iter();
            all.any(|&(item, _)| item == BESTIARY_BETTERMENT)
        });
        if known { 2 } else { 1 }
    }

    fn change_boosts(&mut self, id: CreatureId, change: impl FnOnce(&mut Player)) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            change(player);
            self.tell_once(GameEvent::StatsChanged { id });
        }
    }

    /// Sets the boost of the store: how much, and for how long.
    pub fn set_store_boost(&mut self, id: CreatureId, percent: Option<u16>, seconds: Option<u32>) {
        self.change_boosts(id, |player| {
            if let Some(percent) = percent {
                player.keep(STORE_PERCENT, percent.into());
            }
            if let Some(seconds) = seconds {
                player.keep(STORE_SECONDS, seconds.min(MOST_SECONDS));
            }
        });
    }

    /// What the days taken in the calendar add to the experience.
    pub fn set_calendar_boost(&mut self, id: CreatureId, percent: u16) {
        self.change_boosts(id, |player| player.calendar_percent = percent);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn player() -> Player {
        let mut player = Player {
            stamina_minutes: 2_000,
            ..Player::default()
        };
        player.data.set(DAILY_PERCENT, Some(Data::Whole(25)));
        player.data.set(DAILY_MINUTES, Some(Data::Whole(3)));
        player.keep(STORE_PERCENT, 50);
        player.keep(STORE_SECONDS, 3_600);
        player.calendar_percent = 7;
        player
    }

    #[test]
    fn boosts_add_up_and_run_out_by_hunting() {
        let mut player = player();
        assert_eq!(player.boosts().percent(), 82);
        player.pass_boosts(2);
        assert_eq!(player.boosts().daily, (25, 60));
        assert_eq!(player.boosts().store, (50, 3_480));
        player.pass_boosts(2);
        assert_eq!(player.boosts().daily, (0, 0));
        assert!(player.data.get(DAILY_MINUTES).is_none());
        assert_eq!(player.boosts().percent(), 57);
    }

    #[test]
    fn who_is_tired_keeps_the_time_of_a_boost() {
        let mut player = player();
        player.stamina_minutes = TIRED;
        assert_eq!(player.boosts().percent(), 7);
        player.pass_boosts(2);
        assert_eq!(player.boosts().daily, (25, 180));
    }

    #[test]
    fn what_makes_no_sense_is_nothing() {
        let mut player = player();
        for odd in [Data::Whole(-5), Data::Real(f64::NAN), Data::Flag(true)] {
            player.data.set(DAILY_MINUTES, Some(odd));
            assert_eq!(player.boosts().daily.1, 0);
        }
        player.data.set(DAILY_MINUTES, Some(Data::Whole(i64::MAX)));
        assert_eq!(player.boosts().daily.1, u16::MAX);
    }
}
