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

/// How often the time of the fiendish ones is looked at.
const EVERY_MS: u64 = 5_000;
/// Of a thousand monsters, how many are born influenced. There is no limit of
/// them in a world, as the community manager told (forum post 39253062).
/// ASSUMED(15.40): the chance, only known to be low.
const BORN_INFLUENCED: u32 = 10;
/// How many there may be at once (tibia.com, news 7176).
const MOST_FIENDISH: usize = 4;
/// How often one appears while there is room. It was 270 seconds, and since
/// 2024 it is less "until further notice" (tibia.com, news 8025).
/// ASSUMED(15.40): half of it, as players measured, and still so.
const FIENDISH_EVERY_MS: u64 = 135_000;
/// How long a monster stays fiendish (tibia.com, news 6454).
const FIENDISH_MS: u64 = 3_600_000;
const FIENDISH_STACKS: u8 = 15;
const MOST_STACKS: u32 = 5;
/// Dust for each stack, up to.
const MOST_DUST: u32 = 3;
/// The fewest and the most slivers a monster leaves.
const SLIVERS: (u8, u8) = (3, 7);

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
    /// When the next one appears. None before the world opens.
    next: Option<u64>,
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

    /// Hundredths of the experience of a monster that are given: each stack
    /// adds a tenth (tibia.com, news 7842).
    pub(crate) fn forge_experience(&self, id: CreatureId) -> u64 {
        match self.forge_stacks(id) {
            // The last one of the soulpit gives 2800% more, as players tell.
            crate::soul::LAST_STACKS.. => 2_900,
            // ASSUMED(15.40): the news only speak of the forge, not of these.
            10.. if self.is_soul(id) => 200,
            _ if self.is_soul(id) => 100,
            stacks => 100 + 10 * u64::from(stacks),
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
        self.touched.next = Some(self.now + FIENDISH_EVERY_MS);
        self.schedule(self.now + EVERY_MS, Due::Influence);
        let born: Vec<_> = self.creatures.keys().collect();
        for id in born {
            self.touch_newborn(id);
        }
    }

    /// A monster of the map may be born influenced, and stays so until it dies.
    pub(crate) fn touch_newborn(&mut self, id: CreatureId) {
        if self.touched.next.is_some()
            && self.is_wild(id)
            && self.chance.one_in(BORN_INFLUENCED, 1_000)
        {
            self.influence(id, None);
        }
    }

    /// Whether the forge may choose a monster by itself: those of raids and of
    /// scripts are left alone.
    fn is_wild(&self, id: CreatureId) -> bool {
        let monster = self.creature(id).and_then(Creature::monster);
        monster.is_some_and(|monster| monster.spawn.is_some()) && self.is_touchable(id)
    }

    /// Lets go of the fiendish ones whose time ended and brings others.
    pub(crate) fn renew_influence(&mut self) {
        self.schedule(self.now + EVERY_MS, Due::Influence);
        let now = self.now;
        let creatures = &self.creatures;
        self.touched
            .fiendish
            .retain(|&(id, _)| creatures.contains_key(id));
        self.touched
            .influenced
            .retain(|&id| creatures.contains_key(id));
        let over = self.touched.fiendish.iter();
        let over: Vec<_> = over.filter(|it| it.1 <= now).map(|it| it.0).collect();
        for &id in &over {
            self.release(id);
        }
        let is_time = self.touched.next.is_some_and(|next| next <= now);
        if is_time || !over.is_empty() {
            self.touched.next = Some(now + FIENDISH_EVERY_MS);
        }
        // ASSUMED(15.40): players tell that one whose time ended is replaced at
        // once, and that a turn passes when there are enough.
        let room = MOST_FIENDISH.saturating_sub(self.touched.fiendish.len());
        let missing = room.min(over.len().max(usize::from(is_time)));
        if missing == 0 {
            return;
        }
        let mut wild: Vec<_> = self.creatures.keys().collect();
        wild.retain(|&id| self.is_wild(id) && !over.contains(&id));
        self.chance.shuffle(&mut wild);
        for id in wild.into_iter().take(missing) {
            self.make_fiendish(id);
        }
    }

    /// Slivers a monster leaves in its corpse: the harder it is, the more
    /// (tibia.com, news 7176).
    /// ASSUMED(15.40): how many for each star of the bestiary.
    pub(crate) fn slivers_of(&self, id: CreatureId) -> Option<(u16, u16)> {
        let monster = self.creature(id)?.monster()?;
        let stars = monster.kind.beast.as_ref().map_or(0, |beast| beast.stars);
        let count = stars.saturating_add(2).clamp(SLIVERS.0, SLIVERS.1);
        self.is_fiendish(id).then_some((SLIVER, count.into()))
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
        // ASSUMED(15.40): the same for the whole party, as players tell.
        let amount = self.chance.between(stacks, stacks * MOST_DUST);
        let amount = u16::try_from(amount).unwrap_or(u16::MAX);
        for id in hunters {
            self.offer_dust(id, amount);
        }
    }

    /// Gives a player dust, as much as there is room for, and tells so. Only
    /// those with premium find it in monsters (tibia.com, manual, characters).
    /// ASSUMED(15.40): others are told nothing, and an echo warden is no
    /// exception.
    pub(crate) fn offer_dust(&mut self, id: CreatureId, amount: u16) {
        if self.forge(id).is_none() || !self.is_premium(id) {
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
