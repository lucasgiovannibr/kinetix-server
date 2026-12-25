// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! How well each player knows each weapon. Killing monsters with one opens
//! its levels, and in each level the player picks a perk that works while the
//! weapon is held.

mod effects;
mod shaping;

use std::collections::BTreeMap;

use kinetix_data::{
    gear::{Ammunition, Arm, FightSkill},
    proficiency::{Level, MOST_LEVELS, Perk},
};

pub use shaping::{MOST_SHAPED, Offer, Shape, ShapeAct, ShapeOrder};

use crate::{BossRank, Creature, CreatureId, GameEvent, MonsterKind, Refusal, World};

type Answer<T = ()> = Result<T, Refusal>;

/// Experience at which each level opens. A weapon is mastered two levels
/// after its last one.
type Curve = [u32; MOST_LEVELS + 2];

const USUAL: Curve = [
    1_750, 25_000, 100_000, 400_000, 2_000_000, 8_000_000, 30_000_000, 60_000_000, 90_000_000,
];
/// Of swords, axes and clubs that only knights use.
const OF_KNIGHTS: Curve = [
    1_250, 20_000, 80_000, 300_000, 1_500_000, 6_000_000, 20_000_000, 40_000_000, 60_000_000,
];
const OF_CROSSBOWS: Curve = [
    600, 8_000, 30_000, 150_000, 650_000, 2_500_000, 10_000_000, 20_000_000, 30_000_000,
];

/// Mastered weapons, and the achievement for as many.
const ACHIEVEMENTS: [(usize, u16); 3] = [(1, 564), (10, 565), (50, 566)];

/// What a player learned about one weapon.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Mastery {
    pub experience: u32,
    /// The perk picked in each level, by its place.
    pub picks: [Option<u8>; MOST_LEVELS],
    /// Perks turned into something else.
    pub shaped: Vec<Shape>,
}

impl Mastery {
    fn pick(&self, level: u8) -> Option<u8> {
        self.picks.get(usize::from(level)).copied().flatten()
    }

    /// Levels and places of the perks picked.
    pub fn picked(&self) -> impl Iterator<Item = (u8, u8)> + '_ {
        let levels = (0..).zip(self.picks);
        levels.filter_map(|(level, place)| Some((level, place?)))
    }
}

/// What a player learned about all weapons, by item type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Masteries {
    pub weapons: BTreeMap<u16, Mastery>,
    /// The weapon held, and what it gives now.
    held: Option<u16>,
    perks: Box<[Perk]>,
    /// What a perk may be changed for. It was already paid.
    offer: Option<Offer>,
}

impl Masteries {
    #[must_use]
    pub fn loaded(weapons: BTreeMap<u16, Mastery>, offer: Option<Offer>) -> Self {
        Self {
            weapons,
            offer,
            ..Self::default()
        }
    }

    /// What was paid for and must be there when the player comes back.
    #[must_use]
    pub fn owed(&self) -> Option<&Offer> {
        self.offer.as_ref().filter(|offer| offer.outlives())
    }
}

impl World {
    #[must_use]
    pub fn masteries(&self, id: CreatureId) -> Option<&Masteries> {
        Some(&self.creature(id)?.player()?.masteries)
    }

    fn masteries_mut(&mut self, id: CreatureId) -> Option<&mut Masteries> {
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut)?;
        Some(&mut player.masteries)
    }

    #[must_use]
    pub fn mastery(&self, id: CreatureId, weapon: u16) -> Option<&Mastery> {
        self.masteries(id)?.weapons.get(&weapon)
    }

    fn mastery_mut(&mut self, id: CreatureId, weapon: u16) -> Answer<&mut Mastery> {
        let masteries = self.masteries_mut(id).ok_or(Refusal::NotPossible)?;
        let mastery = masteries.weapons.get_mut(&weapon);
        mastery.ok_or(Refusal::NotPossible)
    }

    /// The levels of a weapon; none when there is nothing to learn about it.
    #[must_use]
    pub fn weapon_levels(&self, weapon: u16) -> &[Level] {
        let number = self.types.proficiency(weapon);
        number.map_or(&[], |number| self.proficiencies.levels(number))
    }

    fn curve(&self, weapon: u16) -> &'static Curve {
        const KNIGHTS: [u8; 2] = [4, 8];
        let Some(gear) = self.types.gear(weapon) else {
            return &USUAL;
        };
        let only_some = gear.vocations.0 != 0;
        let of_knights = only_some && KNIGHTS.iter().any(|&it| gear.vocations.allow(it));
        match gear.arm {
            Arm::Launcher(Ammunition::Bolt) => &OF_CROSSBOWS,
            Arm::Melee(FightSkill::Sword | FightSkill::Axe | FightSkill::Club) if of_knights => {
                &OF_KNIGHTS
            }
            _ => &USUAL,
        }
    }

    /// Experience a weapon is mastered with. `None` when there is nothing to
    /// learn about it.
    #[must_use]
    pub fn full_experience(&self, weapon: u16) -> Option<u32> {
        let levels = self.weapon_levels(weapon).len();
        let last = (levels > 0).then_some(levels + 1)?;
        self.curve(weapon).get(last).copied()
    }

    #[must_use]
    pub fn has_mastered(&self, id: CreatureId, weapon: u16) -> bool {
        let known = self.mastery(id, weapon).map_or(0, |it| it.experience);
        self.full_experience(weapon)
            .is_some_and(|full| known >= full)
    }

    /// Steps of its curve a player took with a weapon, which may be more than
    /// the levels the weapon has.
    fn steps(&self, id: CreatureId, weapon: u16) -> usize {
        let known = self.mastery(id, weapon).map_or(0, |it| it.experience);
        let curve = self.curve(weapon).iter();
        curve.take_while(|&&needed| known >= needed).count()
    }

    fn open_levels(&self, id: CreatureId, weapon: u16) -> usize {
        self.steps(id, weapon).min(self.weapon_levels(weapon).len())
    }

    /// Whether an open level still has no perk picked.
    #[must_use]
    pub fn may_pick(&self, id: CreatureId, weapon: u16) -> bool {
        let picks = self.mastery(id, weapon).map(|it| it.picks);
        let open = self.open_levels(id, weapon);
        picks.is_some_and(|picks| picks.iter().take(open).any(Option::is_none))
    }

    /// The weapon a player holds, if there is something to learn about it.
    #[must_use]
    pub fn weapon_studied(&self, id: CreatureId) -> Option<u16> {
        let (_, weapon, _) = self.weapon(id)?;
        (!self.weapon_levels(weapon).is_empty()).then_some(weapon)
    }

    /// Adds experience with a weapon, exactly as much as said. False if there
    /// is nothing left to learn about it.
    pub fn study_weapon(&mut self, id: CreatureId, weapon: u16, amount: u32) -> bool {
        let Some(full) = self.full_experience(weapon) else {
            return false;
        };
        if amount == 0 || self.has_mastered(id, weapon) {
            return false;
        }
        let before = self.open_levels(id, weapon);
        let Some(masteries) = self.masteries_mut(id) else {
            return false;
        };
        let mastery = masteries.weapons.entry(weapon).or_default();
        mastery.experience = mastery.experience.saturating_add(amount).min(full);
        self.tell_once(GameEvent::ProficiencyChanged { id, weapon });
        if self.open_levels(id, weapon) > before {
            self.emit(GameEvent::ProficiencyRisen { id, weapon });
        }
        if self.has_mastered(id, weapon) {
            self.honor_masteries(id);
        }
        true
    }

    fn honor_masteries(&mut self, id: CreatureId) {
        let weapons = self.masteries(id).into_iter().flat_map(|it| &it.weapons);
        let mastered = weapons
            .filter(|&(&weapon, _)| self.has_mastered(id, weapon))
            .count();
        for (needed, achievement) in ACHIEVEMENTS {
            if mastered >= needed {
                self.achieve(id, achievement);
            }
        }
    }

    /// Experience a kill gives to the weapon of each player it counts for.
    pub(crate) fn study_kill(&mut self, id: CreatureId, victim: CreatureId, kind: &MonsterKind) {
        let Some(weapon) = self.weapon_studied(id) else {
            return;
        };
        // ASSUMED(15.40): 10% more for each time the forge made it stronger,
        // as players tell.
        let stacks = f64::from(self.forge_stacks(victim)) / 10.0;
        let mut amount = f64::from(worth(kind)) * self.rates.proficiency * (1.0 + stacks);
        amount *= 1.0 + self.favor(id, crate::Favor::Mastery) / 100.0;
        if self.chance.percent(self.reward_streak(id)) {
            amount *= 2.0;
        }
        // Stops at the limits of the type.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let amount = amount.round() as u32;
        self.study_weapon(id, weapon, amount);
    }

    /// Chance of learning twice as much: 1% for each day in a row with a
    /// daily reward.
    fn reward_streak(&self, id: CreatureId) -> u32 {
        const MOST: i64 = 7;
        let player = self.creature(id).and_then(Creature::player);
        match player.and_then(|player| player.data.get("daily-reward.streak")) {
            Some(kinetix_core::Data::Whole(days)) => {
                u32::try_from((*days).clamp(0, MOST)).unwrap_or(0)
            }
            _ => 0,
        }
    }

    /// Shows what a player knows about a weapon.
    pub fn show_proficiency(&mut self, id: CreatureId, weapon: u16) {
        if !self.weapon_levels(weapon).is_empty() {
            self.tell_once(GameEvent::ProficiencyShown { id, weapon });
        }
    }

    /// What a player sees when opening the window of a weapon.
    pub fn open_proficiency(&mut self, id: CreatureId, weapon: u16) {
        self.show_proficiency(id, weapon);
        self.recall_offer(id, weapon);
    }

    /// Shows everything a player knows.
    pub fn show_proficiencies(&mut self, id: CreatureId) {
        let weapons = self.masteries(id).into_iter().flat_map(|it| &it.weapons);
        let weapons: Vec<u16> = weapons.map(|(&weapon, _)| weapon).collect();
        for weapon in weapons {
            self.show_proficiency(id, weapon);
        }
    }

    /// Picks perks of a weapon in place of all those picked before, given as
    /// level and place.
    pub fn pick_perks(&mut self, id: CreatureId, weapon: u16, picks: &[(u8, u8)]) {
        match self.check_picks(id, weapon, picks) {
            Err(reason) => self.refuse(id, reason),
            Ok(picks) => {
                if let Ok(mastery) = self.mastery_mut(id, weapon) {
                    mastery.picks = picks;
                    // What a perk was turned into goes away with it.
                    mastery
                        .shaped
                        .retain(|it| picks.get(usize::from(it.level)) == Some(&Some(it.place)));
                }
                self.refresh_perks(id);
            }
        }
        // Also when refused, for the client shows what was asked.
        self.tell_perks(id, weapon);
    }

    fn check_picks(
        &self,
        id: CreatureId,
        weapon: u16,
        picks: &[(u8, u8)],
    ) -> Answer<[Option<u8>; MOST_LEVELS]> {
        let mastery = self.mastery(id, weapon).ok_or(Refusal::NotPossible)?;
        let open = self.open_levels(id, weapon);
        let levels = self.weapon_levels(weapon);
        let mut new = [None; MOST_LEVELS];
        for &(level, place) in picks {
            let level = usize::from(level);
            let perks = levels.get(level).filter(|_| level < open);
            let exists = perks.is_some_and(|perks| usize::from(place) < perks.len());
            let pick = new.get_mut(level).filter(|pick| exists && pick.is_none());
            *pick.ok_or(Refusal::NotPossible)? = Some(place);
        }
        // The first perk of a level may be picked anywhere.
        let mut both = mastery.picks.iter().zip(new);
        let changes = both.any(|(old, new)| old.is_some() && *old != new);
        if changes && !self.may_change_perks(id) {
            return Err(Refusal::PerksOnlyInProtectionZone);
        }
        Ok(new)
    }

    fn may_change_perks(&self, id: CreatureId) -> bool {
        self.creature(id)
            .is_some_and(|it| self.is_safe_zone(it.position))
    }

    fn tell_perks(&mut self, id: CreatureId, weapon: u16) {
        self.show_proficiency(id, weapon);
        self.tell_once(GameEvent::ProficiencyChanged { id, weapon });
    }

    /// Finds out again what the weapon held gives, after anything it depends
    /// on changed.
    pub(crate) fn refresh_perks(&mut self, id: CreatureId) {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return;
        };
        let weapon = self.weapon(id);
        let held = weapon.map(|(_, weapon, _)| weapon);
        let able = weapon.is_some_and(|(_, _, gear)| player.meets(gear));
        let perks = held.filter(|_| able);
        let perks = perks.map_or_else(Box::default, |weapon| self.perks_of(id, weapon));
        let Some(masteries) = self.masteries_mut(id) else {
            return;
        };
        let turned = std::mem::replace(&mut masteries.held, held) != held;
        let changed = masteries.perks != perks;
        masteries.perks = perks;
        if turned {
            let weapon = held.unwrap_or(0);
            self.tell_once(GameEvent::ProficiencyChanged { id, weapon });
        }
        if changed {
            self.tell_once(GameEvent::SkillsChanged { id });
            self.tell_once(GameEvent::SpellsAltered { id });
        }
    }

    /// What the perks picked for a weapon give.
    fn perks_of(&self, id: CreatureId, weapon: u16) -> Box<[Perk]> {
        let Some(mastery) = self.mastery(id, weapon) else {
            return Box::default();
        };
        let levels = self.weapon_levels(weapon);
        let open = self.open_levels(id, weapon);
        let picked = mastery.picked().filter(|it| usize::from(it.0) < open);
        let perks = picked.filter_map(|(level, place)| {
            let mut shaped = mastery.shaped.iter();
            match shaped.find(|it| (it.level, it.place) == (level, place)) {
                Some(shape) => shape.perk(),
                None => levels
                    .get(usize::from(level))?
                    .get(usize::from(place))
                    .copied(),
            }
        });
        perks.collect()
    }
}

/// Experience of a kill.
///
/// ASSUMED(15.40): as players measured. The announcement, older than the
/// system, said up to 175 and up to 1000 for bosses.
fn worth(kind: &MonsterKind) -> u32 {
    const BY_STARS: [u32; 6] = [1, 30, 70, 100, 165, 240];
    match (kind.boss, kind.beast.as_deref()) {
        (Some(boss), _) => match boss.rank {
            BossRank::Bane => 500,
            BossRank::Archfoe => 5_000,
            BossRank::Nemesis => 15_000,
        },
        (None, Some(beast)) => {
            let worth = BY_STARS.get(usize::from(beast.stars)).copied();
            worth.unwrap_or(0)
        }
        (None, None) => 0,
    }
}
