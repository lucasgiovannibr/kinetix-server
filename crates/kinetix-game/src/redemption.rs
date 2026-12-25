// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Death Redemption: gives back, once and within a day, what the seven
//! blessings would have spared in the last death.

use kinetix_core::Data;

use crate::{
    Creature, CreatureId, GameEvent, Player, Vocation, World, growth, vocation::FIRST_SKILL_LEVEL,
};

/// Where it is kept: the time of the death, the experience, the mana and the
/// tries of each skill.
const KEPT: &str = "death-redemption";
const LASTS: u64 = 24 * 60 * 60;

/// What everything learned is worth: experience, mana and the tries of each
/// skill.
pub(crate) struct Learned(Vec<u64>);

impl Player {
    pub(crate) fn learned(&self) -> Learned {
        let vocation = Vocation::get(self.vocation);
        let skills = self.skills.iter().enumerate().map(|(index, &skill)| {
            growth::worth(skill, FIRST_SKILL_LEVEL, |level| {
                vocation.tries_for(index, level)
            })
        });
        let magic = growth::worth(self.magic, 0, |level| vocation.mana_for(level));
        Learned([self.experience, magic].into_iter().chain(skills).collect())
    }

    fn redeemable(&self, unix: u64) -> Option<Vec<u64>> {
        let Some(Data::List(kept)) = self.data.get(KEPT) else {
            return None;
        };
        let mut kept = kept.iter().map(|value| match value {
            Data::Whole(value) => u64::try_from(*value).unwrap_or(0),
            _ => 0,
        });
        let at = kept.next()?;
        (unix <= at.saturating_add(LASTS)).then(|| kept.collect())
    }
}

impl World {
    /// Whether the last death of a player can still be redeemed.
    #[must_use]
    pub fn can_redeem(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        self.realm.redeems()
            && player.is_some_and(|player| player.redeemable(self.unix_time()).is_some())
    }

    /// Notes what a death took beyond what it would have taken from somebody
    /// with every blessing. `lost` and `least` are parts, in hundredths of a
    /// percent. Only the last death counts.
    pub(crate) fn note_loss(&mut self, id: CreatureId, before: &Learned, lost: u32, least: u32) {
        let at = i64::try_from(self.unix_time()).unwrap_or(i64::MAX);
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let after = player.learned();
        let share = |(before, after): (&u64, &u64)| {
            let gone = u128::from(before.saturating_sub(*after));
            let excess = gone * u128::from(lost - least) / u128::from(lost.max(1));
            Data::Whole(i64::try_from(excess).unwrap_or(i64::MAX))
        };
        let kept = (lost > least).then(|| {
            let shares = before.0.iter().zip(&after.0).map(share);
            Data::List([Data::Whole(at)].into_iter().chain(shares).collect())
        });
        player.data.set(KEPT, kept);
    }

    /// Gives back what the last death took beyond the least. False if there is
    /// nothing to give back any more.
    pub fn redeem_death(&mut self, id: CreatureId) -> bool {
        let unix = self.unix_time();
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let Some(back) = player.redeemable(unix) else {
            return false;
        };
        player.data.set(KEPT, None);
        let vocation = Vocation::get(player.vocation);
        let mut back = back.into_iter();
        let experience = back.next().unwrap_or(0);
        let mana = back.next().unwrap_or(0);
        growth::climb(&mut player.magic, mana, |level| vocation.mana_for(level));
        for (index, (skill, tries)) in player.skills.iter_mut().zip(back).enumerate() {
            growth::climb(skill, tries, |level| vocation.tries_for(index, level));
        }
        self.set_experience(id, |before| before.saturating_add(experience));
        self.tell_once(GameEvent::SkillsChanged { id });
        true
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::indexing_slicing)]
mod tests {
    use kinetix_core::Position;

    use super::*;
    use crate::{CreatureKind, Skill};

    fn veteran(world: &mut World) -> CreatureId {
        let mut player = Player {
            vocation: 4,
            level: 200,
            experience: crate::experience_for_level(200) + 5_000,
            ..Player::default()
        };
        player.magic = Skill {
            level: 9,
            tries: 40,
        };
        player.skills[2] = Skill {
            level: 95,
            tries: 700,
        };
        let mut creature = Creature::new("Veteran", Position::new(100, 100, 7), 100);
        creature.kind = CreatureKind::Player(Box::new(player));
        world.add_creature(creature)
    }

    fn known(world: &World, id: CreatureId) -> Vec<u64> {
        let player = world.creature(id).unwrap().player().unwrap();
        player.learned().0
    }

    #[test]
    fn a_redeemed_death_costs_what_all_blessings_would_have_left() {
        const DAY: u64 = LASTS * 1000;
        let mut world = World::default();
        let (id, blessed) = (veteran(&mut world), veteran(&mut world));
        assert!(!world.can_redeem(id));
        let before = world.creature(id).unwrap().player().unwrap().learned();
        world.unlearn(id, 700);
        world.note_loss(id, &before, 700, 140);
        world.unlearn(blessed, 140);
        assert!(world.can_redeem(id));
        assert!(world.redeem_death(id));
        let (after, expected) = (known(&world, id), known(&world, blessed));
        for (after, expected) in after.iter().zip(&expected) {
            assert!(after.abs_diff(*expected) <= 2, "{after} and {expected}");
        }
        // Only once.
        assert!(!world.can_redeem(id) && !world.redeem_death(id));

        // Nothing to give to who had them all, nor a day later.
        world.note_loss(id, &before, 140, 140);
        assert!(!world.can_redeem(id));
        world.note_loss(id, &before, 700, 140);
        world.set_time(DAY + 2_000);
        assert!(!world.redeem_death(id));
    }
}
