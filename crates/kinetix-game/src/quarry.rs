// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Monsters a player hunts for the task board: how they are marked for it and
//! what changes in the fights with them.

use crate::{Creature, CreatureId, GameEvent, Icon, World, slot};

/// What a task makes of a race of monsters.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Quarry {
    pub race: u16,
    /// Icons beside its name, as the client numbers them.
    pub marks: Vec<u8>,
    /// What the talisman gives against it, if it does.
    pub talisman: Option<Talisman>,
    /// Harder to hunt, for more.
    pub elite: Option<Elite>,
}

/// How much more, in hundredths of a percent, and how often, in a hundred.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Talisman {
    /// It works only while worn in the slot of ammunition.
    pub item: u16,
    pub damage: (u32, u32),
    pub life_leech: (u32, u32),
}

/// In a hundred.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Elite {
    pub hits_harder: u32,
    pub hurts_less: u32,
}

/// The list of icons of the client these are from.
const MARKS: u8 = 1;
/// The client shows no more than this.
const MOST_ICONS: usize = 3;

impl World {
    /// Sets all that a player hunts, in place of what it hunted.
    pub fn set_quarries(&mut self, id: CreatureId, quarries: Vec<Quarry>) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if player.quarries == quarries {
            return;
        }
        let marks = |list: &[Quarry]| -> Vec<_> {
            let marked = list.iter().filter(|it| !it.marks.is_empty());
            marked.map(|it| (it.race, it.marks.clone())).collect()
        };
        let changed = marks(&player.quarries) != marks(&quarries);
        player.quarries = quarries;
        if changed {
            self.tell_once(GameEvent::MarksChanged { id });
        }
    }

    /// The task of a player about a monster. Those that serve players are
    /// nobody's prey.
    fn quarry(&self, id: CreatureId, target: CreatureId) -> Option<&Quarry> {
        let quarries = &self.creature(id)?.player()?.quarries;
        if quarries.is_empty() {
            return None;
        }
        let race = self
            .creature(target)?
            .monster()?
            .kind
            .beast
            .as_deref()?
            .race;
        let found = quarries.iter().find(|quarry| quarry.race == race)?;
        let leader = self.creature(self.leader(target))?;
        leader.player().is_none().then_some(found)
    }

    /// The icons of a creature as one player sees them.
    #[must_use]
    pub fn icons_seen(&self, viewer: CreatureId, id: CreatureId) -> Vec<Icon> {
        let marks = self.quarry(viewer, id).map_or(&[][..], |it| &it.marks);
        let marks = marks.get(..MOST_ICONS).unwrap_or(marks);
        let own = self.creature(id).into_iter().flat_map(Creature::icons);
        let mut icons: Vec<Icon> = own.take(MOST_ICONS - marks.len()).cloned().collect();
        icons.extend(marks.iter().map(|&icon| Icon {
            key: Box::default(),
            category: MARKS,
            icon,
            count: 0,
        }));
        icons
    }

    /// Damage between a player and what it hunts, in hundredths of a percent
    /// of what it was, and what it takes back of it.
    pub(crate) fn quarry_fight(&mut self, by: CreatureId, target: CreatureId) -> (u32, u32) {
        const WHOLE: u32 = 10_000;
        if let Some(elite) = self.quarry(target, by).and_then(|quarry| quarry.elite) {
            return (WHOLE + elite.hits_harder * 100, 0);
        }
        let Some(quarry) = self.quarry(by, target) else {
            return (WHOLE, 0);
        };
        let (elite, talisman) = (quarry.elite, quarry.talisman);
        let worn = self
            .body(by)
            .and_then(|body| body.get(usize::from(slot::EXTRA)));
        let worn = worn.and_then(Option::as_ref).map(|item| item.type_id);
        let talisman = talisman.filter(|talisman| worn == Some(talisman.item));
        let (mut part, mut leech) = (WHOLE, 0);
        if let Some(Talisman {
            damage, life_leech, ..
        }) = talisman
        {
            if self.chance.percent(damage.1) {
                part += damage.0;
            }
            if self.chance.percent(life_leech.1) {
                leech = life_leech.0;
            }
        }
        if let Some(elite) = elite {
            part = part * (100 - elite.hurts_less.min(100)) / 100;
        }
        (part, leech)
    }
}
