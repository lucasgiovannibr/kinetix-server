// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The soulpit: monsters made stronger by their soul, and the mastery of who
//! defeats them, which makes the others of their kind teach more.
//!
//! The waves and the way in are scripts; here is what they do in a fight.

use crate::{
    Attack, Creature, CreatureId, GameEvent, Icon, MessageKind, World,
    combat::share,
    influence::{ICONS, raised_health},
};

/// The last monster of a fight has this many stacks.
pub const LAST_STACKS: u8 = 40;
const ICON_KEY: &str = "soulpit";
/// For the last one and for the others.
const LAST: u8 = 7;
const OTHER: u8 = 6;

/// ASSUMED(15.40): what mastery adds is told by the client itself, in
/// thousandths: at first, one more for each of these, and at most.
const MASTERY: (u32, u32, u32) = (20, 10, 40);

/// What the last monster of the soulpit may be better at. The third one, to
/// oppress, is only attacks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Might {
    /// Any of its hits may be a critical one.
    Overpower,
    /// Hits harder and is hurt less as its health goes down.
    Enrage,
}

/// What makes a monster one of the soulpit.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Soul {
    pub might: Option<Might>,
}

/// ASSUMED(15.40): chance and damage of its critical hits come from Canary.
pub(crate) const OVERPOWER: (u16, u16) = (5_000, 2_500);

/// How enraged a monster is, in a hundred, by what is left of its health.
///
/// ASSUMED(15.40): the steps come from Canary, where they only make it hurt
/// less. In the official game it also hits harder; how much is not told.
fn rage(health_percent: u32) -> u32 {
    match health_percent {
        0..=20 => 60,
        21..=40 => 40,
        41..=60 => 25,
        61..=80 => 10,
        _ => 0,
    }
}

impl World {
    /// Whether a monster belongs to the soulpit.
    #[must_use]
    pub fn is_soul(&self, id: CreatureId) -> bool {
        self.soul(id).is_some()
    }

    fn soul(&self, id: CreatureId) -> Option<Soul> {
        self.creature(id)?.quirks.as_ref()?.soul
    }

    pub(crate) fn might(&self, id: CreatureId) -> Option<Might> {
        self.soul(id)?.might
    }

    /// How enraged a creature is now, in a hundred.
    pub(crate) fn rage_of(&self, id: CreatureId) -> u32 {
        let Some(creature) = self.creature(id) else {
            return 0;
        };
        if self.might(id) != Some(Might::Enrage) {
            return 0;
        }
        let part = u64::from(creature.health()) * 100;
        let part = part.div_ceil(u64::from(creature.max_health().max(1)));
        rage(u32::try_from(part).unwrap_or(100))
    }

    /// Makes a monster one of the soulpit: stronger, leaving nothing and
    /// counting for nothing.
    pub fn embrace(&mut self, id: CreatureId, stacks: u8, might: Option<Might>) -> bool {
        let Some(creature) = self.creatures.get_mut(id) else {
            return false;
        };
        let Some(monster) = creature.monster_mut().filter(|it| it.stacks == 0) else {
            return false;
        };
        monster.stacks = stacks;
        monster.is_barren = true;
        monster.is_uncounted = true;
        creature.set_max_health(raised_health(creature.max_health(), stacks));
        creature.gain_health(u32::MAX);
        creature.quirks.get_or_insert_default().soul = Some(Soul { might });
        let is_last = stacks >= LAST_STACKS;
        self.set_icon(
            id,
            Icon {
                key: ICON_KEY.into(),
                category: ICONS,
                icon: if is_last { LAST } else { OTHER },
                count: if is_last { 0 } else { stacks.into() },
            },
        );
        self.emit(GameEvent::HealthChanged { id });
        true
    }

    /// Gives one monster an attack that others of its kind do not have.
    pub fn teach_attack(&mut self, id: CreatureId, attack: Attack) -> bool {
        let monster = self.creatures.get_mut(id).and_then(Creature::monster_mut);
        let Some(monster) = monster else {
            return false;
        };
        std::sync::Arc::make_mut(&mut monster.kind)
            .attacks
            .push(attack);
        true
    }

    /// Whether a player has the mastery of a race.
    #[must_use]
    pub fn has_animus(&self, id: CreatureId, race: u16) -> bool {
        let tally = self.hunts(id).and_then(|hunts| hunts.tallies.get(&race));
        tally.is_some_and(|tally| tally.mastered)
    }

    /// How many races a player has the mastery of.
    #[must_use]
    pub fn animus_count(&self, id: CreatureId) -> u16 {
        let count = self.hunts(id).map_or(0, |hunts| {
            hunts.tallies.values().filter(|it| it.mastered).count()
        });
        u16::try_from(count).unwrap_or(u16::MAX)
    }

    /// What the masteries of a player add to the experience of a race, in
    /// thousandths.
    #[must_use]
    pub fn animus_bonus(&self, id: CreatureId, race: u16) -> u16 {
        if !self.has_animus(id, race) {
            return 0;
        }
        let (first, every, most) = MASTERY;
        let bonus = first + u32::from(self.animus_count(id)) / every;
        u16::try_from(bonus.min(most)).unwrap_or(0)
    }

    /// Gives a player the mastery of a race, or takes it. Tells whether that
    /// changed anything.
    pub fn set_animus(&mut self, id: CreatureId, race: u16, mastered: bool) -> bool {
        if !self.beasts.contains_key(&race) || self.has_animus(id, race) == mastered {
            return false;
        }
        let Some(hunts) = self.hunts_mut(id) else {
            return false;
        };
        hunts.tallies.entry(race).or_default().mastered = mastered;
        true
    }

    /// Ends the fight of a player with the mastery of what it defeated.
    pub fn master_soul(&mut self, id: CreatureId, race: u16) {
        let Some(name) = self.beast(race).map(|kind| kind.name.clone()) else {
            return;
        };
        self.set_animus(id, race, true);
        // ASSUMED(15.40): the words of Canary.
        let text = format!(
            "You have defeated the core of the {name} soul and unlocked its animus mastery!"
        );
        self.tell(id, MessageKind::Event, &text);
    }

    pub(crate) fn enraged(&self, id: CreatureId, percent: u32, harder: bool) -> u32 {
        let rage = self.rage_of(id);
        share(percent, if harder { 100 + rage } else { 100 - rage })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rage_grows_as_health_goes_down() {
        let steps = [100, 81, 80, 61, 60, 41, 40, 21, 20, 0];
        let found = steps.map(rage);
        assert_eq!(found, [0, 0, 10, 10, 25, 25, 40, 40, 60, 60]);
    }
}
