// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Monsters touched by the forge: stronger ones that leave dust, and a few
//! fiendish ones that leave slivers too.

use crate::{
    Creature, CreatureId, Icon, MessageKind, World,
    agenda::Due,
    combat::{share, zone},
    forge::SLIVER,
};

/// How often missing ones are replaced.
const EVERY_MS: u64 = 10_000;
/// ASSUMED(15.40): how many there are, as Canary has them for a world.
const MOST_INFLUENCED: usize = 300;
const MOST_FIENDISH: usize = 3;
/// How long a monster stays fiendish.
const FIENDISH_MS: u64 = 3_600_000;
const FIENDISH_STACKS: u8 = 15;
const MOST_STACKS: u32 = 5;
/// Dust for each stack, up to.
const MOST_DUST: u32 = 3;
const SLIVERS: (u32, u32) = (3, 7);

const ICON_KEY: &str = "forge";
/// List of the client with what changes a monster, and the two in it.
pub(crate) const ICONS: u8 = 1;
const INFLUENCED: u8 = 4;
const FIENDISH: u8 = 5;

/// The monsters touched now.
#[derive(Debug, Default)]
pub(crate) struct Touched {
    influenced: Vec<CreatureId>,
    /// And until when.
    fiendish: Vec<(CreatureId, u64)>,
}

/// The health of a monster made stronger this many times.
pub(crate) fn raised_health(health: u32, stacks: u8) -> u32 {
    share(health, 135 + 15 * u32::from(stacks))
}

impl World {
    /// How many times a monster was made stronger.
    #[must_use]
    pub fn forge_stacks(&self, id: CreatureId) -> u8 {
        let monster = self.creature(id).and_then(Creature::monster);
        monster.map_or(0, |monster| monster.stacks)
    }

    #[must_use]
    pub fn is_fiendish(&self, id: CreatureId) -> bool {
        self.touched.fiendish.iter().any(|&(it, _)| it == id)
    }

    /// Fiendish monsters, with the milliseconds they stay so.
    pub fn fiendish(&self) -> impl Iterator<Item = (CreatureId, u64)> + '_ {
        let there = self.touched.fiendish.iter();
        let there = there.filter(|(id, _)| self.creatures.contains_key(*id));
        there.map(|&(id, until)| (id, until.saturating_sub(self.now)))
    }

    pub fn influenced(&self) -> impl Iterator<Item = CreatureId> + '_ {
        let there = self.touched.influenced.iter().copied();
        there.filter(|&id| self.creatures.contains_key(id))
    }

    /// Hundredths of what a monster has by itself.
    pub(crate) fn forge_defense(&self, id: CreatureId) -> u32 {
        100 + 10 * u32::from(self.forge_stacks(id))
    }

    pub(crate) fn forge_attack(&self, id: CreatureId) -> u32 {
        match self.forge_stacks(id) {
            0 => 100,
            stacks => 125 + 10 * u32::from(stacks),
        }
    }

    /// Times the experience of a monster is given.
    pub(crate) fn forge_experience(&self, id: CreatureId) -> u64 {
        match self.forge_stacks(id) {
            // The last one of the soulpit gives 2800% more, as players tell.
            crate::soul::LAST_STACKS.. => 29,
            10.. => 2,
            _ => 1,
        }
    }

    /// Whether the forge can touch a monster.
    #[must_use]
    pub fn is_touchable(&self, id: CreatureId) -> bool {
        let Some(creature) = self.creature(id).filter(|_| !self.is_warden(id)) else {
            return false;
        };
        creature.monster().is_some_and(|monster| {
            monster.stacks == 0
                && monster.kind.forgeable
                && !monster.kind.reward_boss
                && monster
                    .kind
                    .beast
                    .as_ref()
                    .is_some_and(|beast| beast.race > 0)
        }) && creature.master.is_none()
            && self.tile_flags(creature.position) & zone::NO_LOGOUT == 0
    }

    /// Makes a monster stronger. Without stacks, it is by luck how much.
    pub fn influence(&mut self, id: CreatureId, stacks: Option<u8>) -> bool {
        if !self.is_touchable(id) {
            return false;
        }
        let stacks = stacks.map(u32::from);
        let stacks = stacks.unwrap_or_else(|| self.chance.around_middle(1, MOST_STACKS));
        let stacks = u8::try_from(stacks.clamp(1, MOST_STACKS)).unwrap_or(1);
        self.touched.influenced.push(id);
        self.strengthen(id, stacks, (INFLUENCED, stacks.into()));
        true
    }

    pub fn make_fiendish(&mut self, id: CreatureId) -> bool {
        if !self.is_touchable(id) {
            return false;
        }
        self.touched.fiendish.push((id, self.now + FIENDISH_MS));
        self.strengthen(id, FIENDISH_STACKS, (FIENDISH, 0));
        true
    }

    fn strengthen(&mut self, id: CreatureId, stacks: u8, (icon, count): (u8, u16)) {
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let health = raised_health(creature.max_health(), stacks);
        creature.set_max_health(health);
        creature.gain_health(u32::MAX);
        if let Some(monster) = creature.monster_mut() {
            monster.stacks = stacks;
        }
        self.set_icon(
            id,
            Icon {
                key: ICON_KEY.into(),
                category: ICONS,
                icon,
                count,
            },
        );
        self.emit(crate::GameEvent::HealthChanged { id });
    }

    /// Makes a monster as it was before the forge.
    pub fn release(&mut self, id: CreatureId) {
        self.touched.influenced.retain(|&it| it != id);
        self.touched.fiendish.retain(|&(it, _)| it != id);
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let Some(monster) = creature.monster_mut().filter(|it| it.stacks > 0) else {
            return;
        };
        monster.stacks = 0;
        let health = monster.kind.max_health;
        creature.set_max_health(health);
        self.remove_icon(id, ICON_KEY);
        self.emit(crate::GameEvent::HealthChanged { id });
    }

    /// From now on the forge touches monsters.
    pub fn start_influence(&mut self) {
        self.schedule(self.now + EVERY_MS, Due::Influence);
    }

    /// Puts others in the place of those that died or whose time ended.
    pub(crate) fn renew_influence(&mut self) {
        self.schedule(self.now + EVERY_MS, Due::Influence);
        let now = self.now;
        let over = self.touched.fiendish.clone();
        for (id, _) in over.into_iter().filter(|&(_, until)| until <= now) {
            self.release(id);
        }
        let creatures = &self.creatures;
        self.touched
            .fiendish
            .retain(|&(id, _)| creatures.contains_key(id));
        self.touched
            .influenced
            .retain(|&id| creatures.contains_key(id));
        let fiendish = MOST_FIENDISH.saturating_sub(self.touched.fiendish.len());
        let influenced = MOST_INFLUENCED.saturating_sub(self.touched.influenced.len());
        if fiendish + influenced == 0 {
            return;
        }
        let mut free: Vec<_> = self.creatures.keys().collect();
        free.retain(|&id| self.is_touchable(id));
        // A small world is not made of strong monsters only.
        let all = free.len() + self.touched.influenced.len() + self.touched.fiendish.len();
        let influenced = influenced.min((all / 10).saturating_sub(self.touched.influenced.len()));
        self.chance.shuffle(&mut free);
        let mut free = free.into_iter();
        for id in free.by_ref().take(fiendish) {
            self.make_fiendish(id);
        }
        for id in free.take(influenced) {
            self.influence(id, None);
        }
    }

    /// Slivers a monster leaves in its corpse.
    pub(crate) fn slivers_of(&mut self, id: CreatureId) -> Option<(u16, u16)> {
        self.is_fiendish(id).then(|| {
            let count = self.chance.between(SLIVERS.0, SLIVERS.1);
            (SLIVER, u16::try_from(count).unwrap_or(1))
        })
    }

    /// Dust for who killed a monster and for the party that shares with it.
    pub(crate) fn share_dust(&mut self, monster: CreatureId, killer: CreatureId) {
        let stacks = u32::from(self.forge_stacks(monster));
        // The soulpit has its own prize.
        if stacks == 0 || self.is_soul(monster) {
            return;
        }
        let killer = self.leader(killer);
        let friends = self
            .sharing_party(killer)
            .map(|_| self.companions(killer).collect::<Vec<_>>());
        let mut hunters = friends.unwrap_or_default();
        if !hunters.contains(&killer) {
            hunters.push(killer);
        }
        for id in hunters {
            let amount = self.chance.between(stacks, stacks * MOST_DUST);
            self.offer_dust(id, u16::try_from(amount).unwrap_or(u16::MAX));
        }
    }

    /// Gives a player dust, as much as there is room for, and tells so.
    pub(crate) fn offer_dust(&mut self, id: CreatureId, amount: u16) {
        if self.forge(id).is_none() {
            return;
        }
        let given = self.add_dust(id, amount);
        let (dust, limit) = self.forge(id).map_or((0, 0), |it| (it.dust, it.limit));
        let text = if given > 0 {
            format!(
                "You received {given} dust for the Exaltation Forge. \
                 You now have {dust} out of a maximum of {limit} dusts."
            )
        } else {
            format!(
                "You did not receive {amount} dust for the Exaltation Forge because \
                 you have already reached the maximum of {limit} dust."
            )
        };
        self.tell(id, MessageKind::Event, &text);
    }
}
