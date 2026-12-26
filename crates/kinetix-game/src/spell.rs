// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a spell or a rune asks of who casts it.

use kinetix_core::Position;

use crate::{
    Ailment, Creature, CreatureId, GameEvent, Refusal, World, combat::effect, player::STAFF,
    pvp::Skull,
};

/// Rules a caster has to meet, and what casting costs.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SpellRules {
    /// Number the client knows it by; zero for none.
    pub number: u16,
    pub level: u32,
    pub magic_level: u16,
    pub mana: u32,
    /// In hundredths of all the mana the caster can have.
    pub mana_percent: u8,
    pub soul: u8,
    /// Milliseconds until it can be cast again.
    pub cooldown: u32,
    /// Groups that have to wait too, and for how long.
    pub groups: [(u8, u32); 2],
    pub premium: bool,
    pub aggressive: bool,
    pub needs_weapon: bool,
    /// Whether it can only be pointed at a creature.
    pub needs_target: bool,
    /// Farthest target; zero when any in sight will do.
    pub range: u8,
    /// Whether it may not land on a creature, or on something solid.
    pub needs_free_tile: bool,
    pub needs_open_tile: bool,
}

/// What a player has to wait for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Wait {
    Spell(u16),
    Group(u8),
}

impl World {
    fn spell_cost(&self, id: CreatureId, rules: &SpellRules) -> u32 {
        let whole = self
            .creature(id)
            .and_then(Creature::player)
            .map_or(0, |player| player.max_mana);
        rules
            .mana
            .saturating_add(crate::combat::share(whole, rules.mana_percent.into()))
    }

    /// Whether a player may cast something now. Tells it when not.
    pub fn may_cast(&mut self, id: CreatureId, rules: &SpellRules) -> bool {
        let result = self.check_cast(id, &self.altered(id, rules));
        self.fizzle(id, result)
    }

    /// Whether a rune may be used on a place, after [`may_cast`](Self::may_cast).
    pub fn may_cast_at(&mut self, id: CreatureId, rules: &SpellRules, at: Position) -> bool {
        let result = self.check_cast_at(id, rules, at);
        self.fizzle(id, result)
    }

    fn fizzle(&mut self, id: CreatureId, result: Result<(), Refusal>) -> bool {
        let Err(reason) = result else { return true };
        self.refuse(id, reason);
        if let Some(position) = self.creature(id).map(Creature::position) {
            self.show_effect(position, effect::POFF);
        }
        false
    }

    fn check_cast(&self, id: CreatureId, rules: &SpellRules) -> Result<(), Refusal> {
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        let player = creature.player().ok_or(Refusal::NotPossible)?;
        let require = |met: bool, reason| if met { Ok(()) } else { Err(reason) };
        require(creature.health() > 0, Refusal::NotPossible)?;
        require(!self.has_condition(id, Ailment::Feared), Refusal::Feared)?;
        if rules.aggressive {
            // Who has a black skull may only attack a chosen target.
            let blind = rules.range == 0 || creature.target.is_none();
            require(player.skull != Skull::Black || !blind, Refusal::NotPossible)?;
            require(
                !self.has_condition(id, Ailment::Pacified),
                Refusal::Exhausted,
            )?;
            require(
                !self.is_safe_zone(creature.position),
                Refusal::ProtectionZone,
            )?;
        }
        let waits = |wait| {
            player
                .waits
                .iter()
                .any(|&(known, until)| known == wait && until > self.now)
        };
        let exhausted = rules.number != 0 && waits(Wait::Spell(rules.number))
            || rules
                .groups
                .iter()
                .any(|&(group, _)| group != 0 && waits(Wait::Group(group)));
        require(!exhausted, Refusal::Exhausted)?;
        require(player.level >= rules.level, Refusal::NotEnoughLevel)?;
        require(
            self.magic_level(id) >= rules.magic_level,
            Refusal::NotEnoughMagicLevel,
        )?;
        require(
            player.mana >= self.spell_cost(id, rules),
            Refusal::NotEnoughMana,
        )?;
        require(player.soul >= rules.soul, Refusal::NotEnoughSoul)?;
        require(
            !rules.needs_weapon || self.has_melee_weapon(id),
            Refusal::NeedsWeapon,
        )?;
        let premium = u64::from(player.premium_until) > self.unix_time();
        require(
            !rules.premium || premium || player.rank >= STAFF,
            Refusal::NeedsPremium,
        )
    }

    fn check_cast_at(
        &self,
        id: CreatureId,
        rules: &SpellRules,
        at: Position,
    ) -> Result<(), Refusal> {
        let from = self.creature(id).ok_or(Refusal::NotPossible)?.position;
        if from.z > at.z {
            return Err(Refusal::GoUpstairs);
        }
        if from.z < at.z {
            return Err(Refusal::GoDownstairs);
        }
        let traits = self.traits(at);
        if !traits.has_ground() {
            return Err(Refusal::NotPossible);
        }
        let range = u16::from(rules.range);
        let far = from.x.abs_diff(at.x).max(from.y.abs_diff(at.y)) > range;
        if range > 0 && far || !self.has_clear_line(from, at) {
            return Err(Refusal::OutOfReach);
        }
        if rules.aggressive && self.is_safe_zone(at) {
            return Err(Refusal::ProtectionZone);
        }
        let target = self.creatures_at(at).next();
        let blocked = rules.needs_free_tile && target.is_some()
            || rules.needs_open_tile && traits.blocks() && target.is_none();
        if blocked {
            return Err(Refusal::NoRoom);
        }
        match target {
            None if rules.needs_target => Err(Refusal::OnlyOnCreatures),
            Some(target) if rules.needs_target && rules.aggressive => {
                self.may_harm(id, target)?;
                self.check_secure(id, target)
            }
            _ => Ok(()),
        }
    }

    fn has_melee_weapon(&self, id: CreatureId) -> bool {
        use kinetix_data::gear::Arm;
        self.weapon(id)
            .is_some_and(|(_, _, gear)| matches!(gear.arm, Arm::Melee(_)))
    }

    /// Takes what a spell costs and starts its waits.
    pub fn pay_cast(&mut self, id: CreatureId, rules: &SpellRules) {
        // So does the news that brought the dummies.
        self.set_training(id, false);
        let rules = &self.altered(id, rules);
        let cost = self.spell_cost(id, rules);
        // It was checked before casting; a script may have spent it since.
        let left = self
            .creature(id)
            .and_then(Creature::player)
            .map_or(0, |player| player.mana);
        let _ = self.spend_mana(id, cost.min(left));
        let now = self.now;
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.soul = player.soul.saturating_sub(rules.soul);
        }
        self.make_wait(id, Wait::Spell(rules.number), rules.cooldown, now);
        for (group, time) in rules.groups {
            self.make_wait(id, Wait::Group(group), time, now);
        }
        if rules.aggressive {
            self.keep_fighting(id, crate::pvp::FIGHT_MS);
        }
        self.follow_cast(id, rules.groups);
        if rules.aggressive {
            self.launch_missiles(id);
        }
    }

    pub(crate) fn make_wait(&mut self, id: CreatureId, wait: Wait, time: u32, now: u64) {
        if time == 0 || matches!(wait, Wait::Spell(0) | Wait::Group(0)) {
            return;
        }
        let until = now + u64::from(time);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        match player.waits.iter_mut().find(|(known, _)| *known == wait) {
            Some((_, known)) => *known = until.max(*known),
            None => player.waits.push((wait, until)),
        }
        self.tell_wait(id, wait, time);
    }

    /// Spells a player still has to wait for when it leaves, with the unix
    /// time when each is ready. Short waits do not matter by then.
    #[must_use]
    pub fn lasting_waits(&self, id: CreatureId) -> Vec<(u16, u64)> {
        const SHORT_MS: u64 = 10_000;
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return Vec::new();
        };
        let unix = self.unix_time();
        let waits = player.waits.iter();
        waits
            .filter_map(|&(wait, until)| match wait {
                Wait::Spell(spell) if until > self.now + SHORT_MS => {
                    Some((spell, unix + (until - self.now).div_ceil(1000)))
                }
                _ => None,
            })
            .collect()
    }

    /// Makes a player who comes back wait what it still has to.
    pub fn resume_waits(&mut self, id: CreatureId, waits: &[(u16, u64)]) {
        const LONGEST: u64 = 30 * 24 * 60 * 60;
        let unix = self.unix_time();
        for &(spell, ready) in waits {
            let left = ready.saturating_sub(unix).min(LONGEST) * 1000;
            if left > 0 {
                self.wait_spell(id, spell, u32::try_from(left).unwrap_or(u32::MAX));
            }
        }
    }

    pub(crate) fn tell_wait(&mut self, id: CreatureId, wait: Wait, time: u32) {
        self.emit(match wait {
            Wait::Spell(spell) => GameEvent::SpellWaits { id, spell, time },
            Wait::Group(group) => GameEvent::GroupWaits { id, group, time },
        });
    }
}
