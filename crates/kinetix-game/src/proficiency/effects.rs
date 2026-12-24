// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the perks of the weapon held do.

use kinetix_core::Element;
use kinetix_data::{
    gear::{Edge, FightSkill},
    proficiency::{Augment, Gain, Perk, Talent, Use},
};

use crate::{
    Creature, CreatureId, World,
    combat::Blow,
    heed::{Hurt, Origin},
    wheel::Fervor,
};

/// Hundredths of a percent.
const WHOLE: u32 = 10_000;

fn part(amount: u32, share: u32) -> u32 {
    let part = u64::from(amount) * u64::from(share) / u64::from(WHOLE);
    u32::try_from(part).unwrap_or(u32::MAX)
}

impl World {
    /// The perks at work for a player.
    #[must_use]
    pub fn perks(&self, id: CreatureId) -> &[Perk] {
        self.masteries(id).map_or(&[], |it| &it.perks)
    }

    /// All that the perks of a player give of one thing.
    #[must_use]
    pub fn perk(&self, id: CreatureId, gain: Gain) -> u32 {
        let perks = self.perks(id).iter().filter(|perk| perk.gain == gain);
        perks.map(|perk| perk.amount).sum()
    }

    pub(crate) fn perk_skill(&self, id: CreatureId, skill: usize) -> i64 {
        let perks = self
            .perks(id)
            .iter()
            .filter(|perk| matches!(perk.gain, Gain::Skill(known) if known as usize == skill));
        perks.map(|perk| i64::from(perk.amount)).sum()
    }

    pub(crate) fn perk_attack(&self, id: CreatureId) -> u16 {
        u16::try_from(self.perk(id, Gain::Attack)).unwrap_or(u16::MAX)
    }

    pub(crate) fn perk_defense(&self, id: CreatureId) -> f64 {
        f64::from(self.perk(id, Gain::Defense) + self.perk(id, Gain::ShieldModifier))
    }

    pub(crate) fn perk_edge(&self, id: CreatureId) -> Edge {
        let of = |gain| u16::try_from(self.perk(id, gain)).unwrap_or(u16::MAX);
        if self.perks(id).is_empty() {
            return Edge::default();
        }
        Edge {
            critical_chance: of(Gain::CriticalChance),
            critical_damage: of(Gain::CriticalDamage),
            life_leech: of(Gain::LifeLeech),
            mana_leech: of(Gain::ManaLeech),
        }
    }

    /// Milliseconds a spell comes back sooner.
    pub(crate) fn perk_cooldown(&self, id: CreatureId, spell: u16) -> u32 {
        self.perk(id, Gain::Spell(spell, Augment::Cooldown))
    }

    /// Adds what perks give to all the hits of a blow.
    pub(crate) fn perk_fervor(&self, by: CreatureId, blow: &Blow, fervor: &mut Fervor) {
        if self.perks(by).is_empty() {
            return;
        }
        let of = |gain| self.perk(by, gain);
        if blow.spell != 0 {
            let augment = |augment| of(Gain::Spell(blow.spell, augment));
            fervor.damage += augment(Augment::Damage);
            fervor.critical_chance += augment(Augment::CriticalChance);
            fervor.critical_damage += augment(Augment::CriticalDamage);
            fervor.life_leech += augment(Augment::LifeLeech);
            fervor.mana_leech += augment(Augment::ManaLeech);
        }
        match blow.origin {
            Origin::Melee | Origin::Ranged => {
                fervor.critical_chance += of(Gain::AttackCriticalChance);
                fervor.critical_damage += of(Gain::AttackCriticalDamage);
            }
            Origin::Spell => {
                fervor.critical_chance += of(Gain::ElementCriticalChance(blow.element));
                fervor.critical_damage += of(Gain::ElementCriticalDamage(blow.element));
                if blow.rune {
                    fervor.critical_chance += of(Gain::RuneCriticalChance);
                    fervor.critical_damage += of(Gain::RuneCriticalDamage);
                }
            }
            Origin::Script | Origin::Condition => {}
        }
    }

    /// Damage or healing that comes from parts of skills.
    pub(crate) fn perk_parts(&self, id: CreatureId, blow: &Blow) -> u32 {
        let wanted = match blow.origin {
            Origin::Melee | Origin::Ranged => Use::Attack,
            Origin::Spell if blow.rune || blow.spell == 0 => return 0,
            Origin::Spell if blow.heals => Use::Healing,
            Origin::Spell => Use::Spell,
            Origin::Script | Origin::Condition => return 0,
        };
        self.skill_parts(id, wanted).map(|it| it.2).sum()
    }

    /// Parts of skills added to something: the skill, or nothing for magic,
    /// the part and how much it gives.
    pub fn skill_parts(
        &self,
        id: CreatureId,
        wanted: Use,
    ) -> impl Iterator<Item = (Option<usize>, u32, u32)> + '_ {
        let perks = self.perks(id).iter();
        perks.filter_map(move |perk| match perk.gain {
            Gain::Part(of, talent) if of == wanted => {
                let (skill, level) = self.talent(id, talent);
                let whole = u64::from(level) * u64::from(perk.amount);
                let more = u32::try_from(whole.div_ceil(WHOLE.into())).ok()?;
                Some((skill, perk.amount, more))
            }
            _ => None,
        })
    }

    fn talent(&self, id: CreatureId, talent: Talent) -> (Option<usize>, u16) {
        /// ASSUMED(15.40): those that attack, without magic.
        const FIGHTING: [FightSkill; 5] = [
            FightSkill::Fist,
            FightSkill::Club,
            FightSkill::Sword,
            FightSkill::Axe,
            FightSkill::Distance,
        ];
        let known = |skill: FightSkill| {
            let skill = skill as usize;
            (Some(skill), self.skill_level(id, skill))
        };
        match talent {
            Talent::Magic => (None, self.magic_level(id)),
            Talent::Skill(skill) => known(skill),
            Talent::Best => {
                let all = FIGHTING.into_iter().map(known);
                all.max_by_key(|&(_, level)| level).unwrap_or_default()
            }
        }
    }

    /// Hundredths of a percent of armor that does not help a target.
    pub(crate) fn perk_penetration(&self, by: CreatureId) -> u32 {
        self.perk(by, Gain::ArmorPenetration).min(WHOLE)
    }

    /// Resistance to an element that does not help a target, in hundredths.
    pub(crate) fn perk_pierce(&self, by: CreatureId, element: Element) -> i32 {
        i32::try_from(self.perk(by, Gain::Pierce(element)) / 100).unwrap_or(0)
    }

    /// Adds what perks give against one target to damage that already went
    /// through its defenses.
    pub(crate) fn perk_damage(
        &self,
        by: CreatureId,
        target: CreatureId,
        blow: &Blow,
        parts: &mut Hurt,
    ) {
        let attacks = matches!(blow.origin, Origin::Melee | Origin::Ranged | Origin::Spell);
        let Some(victim) = self.creature(target).filter(|_| attacks && by != target) else {
            return;
        };
        if blow.origin == Origin::Ranged
            && let Some((_, amount)) = parts.iter_mut().find(|it| it.1 > 0)
        {
            *amount = amount.saturating_add(self.perfect_shot(by, target));
        }
        if self.perks(by).is_empty() {
            return;
        }
        let mut shares = [0; 3];
        if let Some(monster) = victim.monster() {
            if let Some(beast) = monster.kind.beast.as_deref() {
                shares[0] = self.perk(by, Gain::Beasts(beast.group));
            }
            if monster.kind.boss.is_some() || self.forge_stacks(target) > 0 {
                shares[1] = self.perk(by, Gain::PowerfulFoes);
            }
        }
        let (left, most) = (
            u64::from(victim.health()) * 100,
            u64::from(victim.max_health()),
        );
        if left > most * 95 {
            shares[2] = self.perk(by, Gain::AlphaStrike);
        } else if left < most * 30 {
            shares[2] = self.perk(by, Gain::OmegaStrike);
        }
        for share in shares.into_iter().filter(|&share| share > 0) {
            for (_, amount) in parts.iter_mut() {
                *amount = part(*amount, WHOLE + share);
            }
        }
    }

    /// Damage a shot gains for being taken from exactly the right distance.
    /// Those that do never miss.
    pub(crate) fn perfect_shot(&self, by: CreatureId, target: CreatureId) -> u32 {
        let places = self.creature(by).zip(self.creature(target));
        let Some((from, to)) = places.map(|(by, target)| (by.position, target.position)) else {
            return 0;
        };
        let far = crate::path::distance(from, to);
        u8::try_from(far).map_or(0, |far| self.perfect_shot_at(by, far))
    }

    /// The same for one distance.
    #[must_use]
    pub fn perfect_shot_at(&self, by: CreatureId, range: u8) -> u32 {
        let Some(player) = self.creature(by).and_then(Creature::player) else {
            return 0;
        };
        let worn = player.body.iter().flatten().filter(|item| {
            let gear = self.types.gear(item.type_id);
            gear.is_none_or(|gear| player.meets(gear))
        });
        let worn = worn.filter_map(|item| self.types.notes(item.type_id));
        let worn = worn.filter(|notes| notes.perfect_shot.1 == range);
        let worn: u32 = worn.map(|notes| u32::from(notes.perfect_shot.0)).sum();
        worn + self.perk(by, Gain::PerfectShot(range))
    }

    /// The healing of a spell with what perks add.
    pub(crate) fn perk_healing(&self, by: CreatureId, blow: &Blow, amount: u32) -> u32 {
        if blow.spell == 0 || self.perks(by).is_empty() {
            return amount;
        }
        let more = self.perk(by, Gain::Spell(blow.spell, Augment::Healing));
        let amount = amount.saturating_add(self.perk_parts(by, blow));
        part(amount, WHOLE + more)
    }

    /// Health and mana for each creature hit.
    pub(crate) fn savor_hit(&mut self, by: CreatureId, blow: &Blow) {
        if matches!(blow.origin, Origin::Script | Origin::Condition) {
            return;
        }
        let gains = (Gain::LifeOnHit, Gain::ManaOnHit);
        self.savor(by, gains);
    }

    /// Health and mana for whoever deals the last blow to a monster.
    pub(crate) fn savor_kill(&mut self, by: CreatureId) {
        self.savor(by, (Gain::LifeOnKill, Gain::ManaOnKill));
    }

    fn savor(&mut self, id: CreatureId, (life, mana): (Gain, Gain)) {
        let (life, mana) = (self.perk(id, life), self.perk(id, mana));
        if life > 0 {
            self.heal(id, life, None, Origin::Spell);
        }
        if mana > 0 {
            self.give_mana(id, mana, None);
        }
    }

    /// After an attack spell: something may fly at a target nearby.
    pub(crate) fn launch_missiles(&mut self, id: CreatureId) {
        let perks = self.perks(id).iter();
        let homing: Vec<_> = perks
            .filter_map(|perk| match perk.gain {
                Gain::Homing {
                    element,
                    missile,
                    times,
                } => Some((element, missile, times, perk.amount)),
                _ => None,
            })
            .collect();
        for (element, missile, times, chance) in homing {
            if !self.chance.one_in(chance, WHOLE) {
                continue;
            }
            let Some(target) = self.near_target(id) else {
                return;
            };
            let level = self.creature(id).and_then(Creature::player);
            let level = level.map_or(0, |player| player.level);
            let mut damage = crate::combat::share(level, times.into());
            if self.is_pvp(id, target) {
                damage /= 2;
            }
            let places = self.creature(id).zip(self.creature(target));
            if let Some((from, to)) = places.map(|(id, target)| (id.position, target.position)) {
                self.shoot(from, to, missile);
            }
            self.suffer(target, element, damage, Some(id));
        }
    }

    /// ASSUMED(15.40): the creature a player attacks, or else the nearest
    /// monster in sight.
    fn near_target(&self, id: CreatureId) -> Option<CreatureId> {
        const REACH: u16 = 7;
        let creature = self.creature(id)?;
        let here = creature.position;
        let reaches = |target: CreatureId| {
            let there = self.creature(target).filter(|it| it.health() > 0);
            there.is_some_and(|there| {
                here.z == there.position.z
                    && self.may_harm(id, target).is_ok()
                    && self.has_clear_line(here, there.position)
            })
        };
        if let Some(target) = creature.target.filter(|&target| reaches(target)) {
            return Some(target);
        }
        let around = self.creatures_around(here, REACH, here.z..=here.z);
        let monsters = around.filter(|&other| {
            let leader = self.creature(self.leader(other));
            leader.is_some_and(|it| it.monster().is_some()) && reaches(other)
        });
        monsters.min_by_key(|&other| {
            self.creature(other)
                .map(|it| crate::path::distance(here, it.position))
        })
    }
}
