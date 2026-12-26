// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Rules of speaking, apart from who hears what.

use std::collections::BTreeMap;

/// Limits how much a player says, by the numbers of the official manual.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Voice {
    /// Characters it wrote to in private, and when it last did.
    written_to: Vec<(u32, u64)>,
    /// Messages said recently; one is forgotten at every [`Voice::FORGET`].
    recent: u64,
    counted_at: u64,
    muted_until: u64,
    times_muted: u64,
    may_yell_at: u64,
    may_offer_at: u64,
}

impl Voice {
    const AT_ONCE: u64 = 4;
    /// All times are in milliseconds.
    const FORGET: u64 = 2500;
    const YELL: u64 = 30_000;
    const OFFER: u64 = 120_000;
    /// How many characters one may write to in private in [`Voice::LATELY`].
    const MOST_WRITTEN_TO: usize = 20;
    const LATELY: u64 = 10 * 60 * 1000;
    /// How long it counts how often the player was muted.
    /// ASSUMED(15.40): the manual only speaks of "the last hours".
    const REMEMBER: u64 = 24 * 60 * 60 * 1000;

    /// Seconds left while the player is muted.
    #[must_use]
    pub fn muted_for(&self, now: u64) -> u64 {
        self.muted_until.saturating_sub(now).div_ceil(1000)
    }

    fn mute(&mut self, now: u64) -> u64 {
        if now >= self.muted_until + Self::REMEMBER {
            self.times_muted = 0;
        }
        self.times_muted += 1;
        let seconds = 5 * self.times_muted * self.times_muted;
        self.muted_until = now + seconds * 1000;
        self.recent = 0;
        self.written_to.clear();
        seconds
    }

    /// Whether forgetting all of it would change nothing.
    fn is_rested(&self, now: u64) -> bool {
        let written = self.written_to.iter().map(|it| it.1 + Self::LATELY);
        let muted = match self.times_muted {
            0 => 0,
            _ => self.muted_until + Self::REMEMBER,
        };
        let said = self.counted_at + self.recent * Self::FORGET;
        let busy = [muted, said, self.may_yell_at, self.may_offer_at];
        busy.into_iter().chain(written).all(|until| now >= until)
    }

    /// Counts a private message to a character.
    ///
    /// # Errors
    /// Fails with the seconds the player is muted for, if it wrote to too many.
    pub fn write_to(&mut self, character: u32, now: u64) -> Result<(), u64> {
        self.written_to
            .retain(|&(known, at)| known != character && now < at + Self::LATELY);
        if self.written_to.len() >= Self::MOST_WRITTEN_TO {
            return Err(self.mute(now));
        }
        self.written_to.push((character, now));
        Ok(())
    }

    /// Counts one more message at the time `now`.
    ///
    /// # Errors
    /// Fails with the seconds left while the player is muted.
    pub fn speak(&mut self, now: u64) -> Result<(), u64> {
        if now < self.muted_until {
            return Err(self.muted_for(now));
        }
        let forgotten = now.saturating_sub(self.counted_at) / Self::FORGET;
        self.recent = self.recent.saturating_sub(forgotten);
        if self.recent == 0 {
            self.counted_at = now;
        } else {
            self.counted_at += forgotten * Self::FORGET;
        }
        if self.recent >= Self::AT_ONCE {
            return Err(self.mute(now));
        }
        self.recent += 1;
        Ok(())
    }

    /// Whether enough time passed since the last yell, starting to count again.
    pub fn yell(&mut self, now: u64) -> bool {
        take_turn(&mut self.may_yell_at, now, Self::YELL)
    }

    /// The same for offers in the advertising channels.
    pub fn offer(&mut self, now: u64) -> bool {
        take_turn(&mut self.may_offer_at, now, Self::OFFER)
    }
}

fn take_turn(next: &mut u64, now: u64, pause: u64) -> bool {
    let ready = now >= *next;
    if ready {
        *next = now + pause;
    }
    ready
}

/// The voices of those who left and would gain by being forgotten, by
/// character: coming back does not make a player speak sooner.
#[derive(Debug, Default)]
pub(crate) struct Voices(BTreeMap<u32, Voice>);

impl Voices {
    pub(crate) fn keep(&mut self, character: u32, voice: Voice, now: u64) {
        if voice.is_rested(now) {
            return;
        }
        // Now and then, those that no longer matter go.
        if self.0.len() % 256 == 255 {
            self.0.retain(|_, voice| !voice.is_rested(now));
        }
        self.0.insert(character, voice);
    }

    pub(crate) fn take(&mut self, character: u32) -> Option<Voice> {
        self.0.remove(&character)
    }
}

/// Channels of the chat, with the numbers the client knows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Channel {
    /// Each guild has its own, which has its name.
    Guild,
    /// Each party has its own, and only its members hear it.
    Party,
    World,
    English,
    Advertising,
    BeginnersAdvertising,
    Help,
    /// Opened by a player for its guests.
    Own(u16),
    /// Of a team that was listed, for who is invited or accepted.
    Team(u16),
}

impl Channel {
    /// Whether those in it are told who comes and who leaves.
    #[must_use]
    pub fn is_private(self) -> bool {
        matches!(
            self,
            Self::Guild | Self::Party | Self::Own(_) | Self::Team(_)
        )
    }

    pub const ALL: [Self; 7] = [
        Self::Guild,
        Self::Party,
        Self::World,
        Self::English,
        Self::Advertising,
        Self::BeginnersAdvertising,
        Self::Help,
    ];

    #[must_use]
    pub fn number(self) -> u16 {
        match self {
            Self::Guild => 0,
            Self::Party => 1,
            Self::World => 3,
            Self::English => 4,
            Self::Advertising => 5,
            Self::BeginnersAdvertising => 6,
            Self::Help => 7,
            Self::Own(number) | Self::Team(number) => number,
        }
    }

    #[must_use]
    pub fn from_number(number: u16) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|channel| channel.number() == number)
            .or_else(|| (100..=9999).contains(&number).then_some(Self::Own(number)))
            .or_else(|| {
                let is_team = crate::team::CHANNELS.contains(&number);
                is_team.then_some(Self::Team(number))
            })
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Guild => "Guild",
            Self::Party => "Party",
            Self::World => "World Chat",
            Self::English => "English Chat",
            Self::Advertising => "Advertising",
            Self::BeginnersAdvertising => "Advertising-Rookgaard",
            Self::Help => "Help",
            Self::Own(_) => "Private Chat Channel",
            Self::Team(_) => "Team Chat",
        }
    }

    /// Whether free accounts have to reach some level to speak there.
    #[must_use]
    pub fn is_earned(self) -> bool {
        matches!(self, Self::World | Self::English | Self::Advertising)
    }

    #[must_use]
    pub fn is_for_offers(self) -> bool {
        matches!(self, Self::Advertising | Self::BeginnersAdvertising)
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    #[test]
    fn whoever_floods_is_muted_for_longer_each_time() {
        let mut voice = Voice::default();
        for _ in 0..4 {
            assert_eq!(voice.speak(1000), Ok(()));
        }
        assert_eq!(voice.speak(1000), Err(5));
        assert_eq!(voice.speak(5500), Err(1));
        assert_eq!(voice.speak(6000), Ok(()));
        for _ in 0..3 {
            assert_eq!(voice.speak(6000), Ok(()));
        }
        assert_eq!(voice.speak(6000), Err(20));
    }

    #[test]
    fn writing_to_many_mutes_as_well() {
        let mut voice = Voice::default();
        for character in 0..20 {
            assert_eq!(voice.write_to(character, 0), Ok(()));
        }
        assert_eq!(voice.write_to(3, 1000), Ok(()), "it is not one more");
        assert_eq!(voice.write_to(20, 1000), Err(5));
        assert_eq!(voice.muted_for(1000), 5);
        assert_eq!(voice.write_to(20, 6000), Ok(()));

        let mut voice = Voice::default();
        for character in 0..100 {
            let now = u64::from(character) * Voice::LATELY / 20;
            assert_eq!(voice.write_to(character, now), Ok(()));
        }
    }

    #[test]
    fn only_a_voice_that_matters_is_kept() {
        let mut voices = Voices::default();
        let mut voice = Voice::default();
        voices.keep(1, voice.clone(), 0);
        assert!(voices.take(1).is_none());
        voice.yell(0);
        voices.keep(1, voice.clone(), 30_000);
        assert!(voices.take(1).is_none());
        voices.keep(1, voice, 29_999);
        assert!(!voices.take(1).unwrap().yell(29_999));
    }

    #[test]
    fn a_calm_talk_never_ends_in_silence() {
        let mut voice = Voice::default();
        for turn in 0..1000 {
            assert_eq!(voice.speak(turn * Voice::FORGET), Ok(()));
        }
        assert!(voice.yell(0) && !voice.yell(29_999) && voice.yell(30_000));
    }
}
