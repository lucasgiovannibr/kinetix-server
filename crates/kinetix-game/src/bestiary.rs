// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The bestiary: how many monsters of each kind a player killed, what this
//! teaches and the charms bought with it.

use std::{collections::BTreeMap, sync::Arc};

use crate::{
    Ailment, Charm, Creature, CreatureId, Feat, GameEvent, MessageKind, MonsterKind, Refusal,
    World, charm::Charms,
};

/// The page of a kind of monster.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Beast {
    /// How the client numbers it.
    pub race: u16,
    /// The group it is in, by number and name.
    pub group: u8,
    pub class: Arc<str>,
    /// Kills that teach something, the last ones everything.
    pub steps: [u32; 3],
    /// Charm points for knowing everything.
    pub points: u16,
    pub stars: u8,
    /// How rare it is.
    pub occurrence: u8,
    pub places: Arc<str>,
}

impl Beast {
    /// From 0, unknown, to 4, all known.
    #[must_use]
    pub fn stage(&self, kills: u32) -> u8 {
        if kills == 0 {
            return 0;
        }
        self.steps
            .iter()
            .fold(1, |stage, &step| stage + u8::from(kills >= step))
    }
}

/// The monsters of one race a player killed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Tally {
    pub kills: u32,
    /// Shown in the tracker of the client.
    pub tracked: bool,
    /// Whether its soul was defeated in the soulpit.
    pub mastered: bool,
    /// Whether it defeated an echo warden of the race.
    pub warden: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OwnCharm {
    /// Zero for one not bought.
    pub tier: u8,
    /// The race it works against; zero for none.
    pub race: u16,
}

/// What a player did as a hunter. What was spent is not kept: it is what the
/// charms cost.
#[derive(Debug, Default)]
pub struct Hunts {
    pub tallies: BTreeMap<u16, Tally>,
    pub charms: [OwnCharm; Charm::ALL.len()],
    /// Charm points earned until now, spent or not.
    pub points: u32,
    /// Minor charm echoes earned in other ways than buying charms.
    pub echoes: u32,
    /// Places for charms without a limit.
    pub expansion: bool,
    /// Whether it gave all charms back before.
    pub was_reset: bool,
    /// What a charm cured and keeps away until then.
    pub(crate) cleansed: Option<(Ailment, u64)>,
}

/// Charm points or echoes: what is left and all there was.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Funds {
    pub left: u32,
    pub earned: u32,
}

/// What a player asks about charms.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CharmOrder {
    Improve(Charm),
    Assign { charm: Charm, race: u16 },
    Remove(Charm),
    ResetAll,
}

impl Hunts {
    #[must_use]
    pub fn kills(&self, race: u16) -> u32 {
        self.tallies.get(&race).map_or(0, |tally| tally.kills)
    }

    /// Every charm with what the player has of it.
    pub fn owned(&self) -> impl Iterator<Item = (Charm, OwnCharm)> + '_ {
        Charm::ALL.into_iter().zip(self.charms)
    }

    fn own(&self, charm: Charm) -> OwnCharm {
        self.charms.get(charm as usize).copied().unwrap_or_default()
    }

    fn spent(&self, major: bool) -> u32 {
        let owned = self.owned().filter(|(charm, _)| charm.is_major() == major);
        owned
            .flat_map(|(charm, own)| charm.costs().into_iter().take(own.tier.into()))
            .sum()
    }

    #[must_use]
    pub fn charm_points(&self) -> Funds {
        Funds {
            left: self.points.saturating_sub(self.spent(true)),
            earned: self.points,
        }
    }

    /// Buying each tier of a major charm gives some.
    #[must_use]
    pub fn charm_echoes(&self) -> Funds {
        const GIVEN: [u32; 3] = [50, 100, 200];
        let majors = self.owned().filter(|(charm, _)| charm.is_major());
        let given: u32 = majors
            .flat_map(|(_, own)| GIVEN.into_iter().take(own.tier.into()))
            .sum();
        let earned = self.echoes.saturating_add(given);
        Funds {
            left: earned.saturating_sub(self.spent(false)),
            earned,
        }
    }

    pub(crate) fn charms_against(&self, race: u16) -> Charms {
        let mut found = Charms::default();
        if race == 0 {
            return found;
        }
        for (charm, own) in self.owned() {
            if own.race == race && own.tier > 0 {
                let place = match charm.is_major() {
                    true => &mut found.major,
                    false => &mut found.minor,
                };
                *place = Some((charm, own.tier));
            }
        }
        found
    }

    fn set_race(&mut self, charm: Charm, race: u16) {
        if let Some(own) = self.charms.get_mut(charm as usize) {
            own.race = race;
        }
    }
}

impl World {
    /// The kind of monster a race of the bestiary is.
    #[must_use]
    pub fn beast(&self, race: u16) -> Option<&Arc<MonsterKind>> {
        self.monster_kind(self.beasts.get(&race)?)
    }

    /// Every kind in the bestiary, by race.
    pub fn beasts(&self) -> impl Iterator<Item = (&Beast, &Arc<MonsterKind>)> + '_ {
        let races = self.beasts.keys();
        races.filter_map(|&race| {
            let kind = self.beast(race)?;
            Some((kind.beast.as_deref()?, kind))
        })
    }

    #[must_use]
    pub fn hunts(&self, id: CreatureId) -> Option<&Hunts> {
        Some(&self.creature(id)?.player()?.hunts)
    }

    pub(crate) fn hunts_mut(&mut self, id: CreatureId) -> Option<&mut Hunts> {
        let player = self.creatures.get_mut(id)?.player_mut()?;
        Some(&mut player.hunts)
    }

    /// How much a player knows about a race, from 0 to 4.
    #[must_use]
    pub fn beast_stage(&self, id: CreatureId, race: u16) -> u8 {
        let beast = self.beast(race).and_then(|kind| kind.beast.as_deref());
        let kills = self.hunts(id).map_or(0, |hunts| hunts.kills(race));
        beast.map_or(0, |beast| beast.stage(kills))
    }

    /// Counts monsters a player killed.
    pub fn count_kills(&mut self, id: CreatureId, kind: &MonsterKind, amount: u32) {
        if let Some(boss) = kind.boss {
            self.count_boss_kills(id, boss, amount);
        }
        let Some(beast) = kind.beast.as_deref() else {
            return;
        };
        let Some(hunts) = self.hunts_mut(id).filter(|_| amount > 0) else {
            return;
        };
        let tally = hunts.tallies.entry(beast.race).or_default();
        let before = beast.stage(tally.kills);
        tally.kills = tally.kills.saturating_add(amount);
        let after = beast.stage(tally.kills);
        let tracked = tally.tracked;
        if after > before {
            if after == 4 {
                hunts.points = hunts.points.saturating_add(beast.points.into());
            }
            let text = format!("You unlocked details for the creature '{}'", kind.name);
            self.tell(id, MessageKind::Status, &text);
            let race = beast.race;
            self.emit(GameEvent::BeastLearned { id, race });
            self.celebrate_feat(id, Feat::Beast { race, stage: after });
        }
        if tracked {
            self.tell_once(GameEvent::TrackedChanged { id });
        }
    }

    /// Puts a race in the tracker of a player or takes it from there.
    pub fn track_beast(&mut self, id: CreatureId, race: u16, on: bool) {
        /// The client counts them in one byte.
        const MOST: usize = 255;
        let known = self.beasts.contains_key(&race) || self.bosses.contains_key(&race);
        let Some(hunts) = self.hunts_mut(id).filter(|_| known) else {
            return;
        };
        let tracked = hunts.tallies.values().filter(|tally| tally.tracked);
        let has_room = tracked.count() < MOST;
        // Only what was killed once is there to be tracked.
        if let Some(tally) = hunts.tallies.get_mut(&race).filter(|it| it.kills > 0)
            && (has_room || !on)
        {
            tally.tracked = on;
            self.tell_once(GameEvent::TrackedChanged { id });
        }
    }

    /// Gives a player charm points that no monster gave.
    pub fn add_charm_points(&mut self, id: CreatureId, points: u32, echoes: u32) {
        if let Some(hunts) = self.hunts_mut(id) {
            hunts.points = hunts.points.saturating_add(points);
            hunts.echoes = hunts.echoes.saturating_add(echoes);
            self.tell_once(GameEvent::CharmsChanged { id });
        }
    }

    pub fn expand_charms(&mut self, id: CreatureId) {
        if let Some(hunts) = self.hunts_mut(id) {
            hunts.expansion = true;
            self.tell_once(GameEvent::CharmsChanged { id });
        }
    }

    /// Takes every charm from a player and gives the points back.
    pub fn reset_charms(&mut self, id: CreatureId) {
        if let Some(hunts) = self.hunts_mut(id) {
            hunts.charms = Default::default();
            self.tell_once(GameEvent::CharmsChanged { id });
        }
    }

    /// Opens the charms a player does not have yet, for no points.
    pub fn open_charms(&mut self, id: CreatureId) {
        let mut spent = (0, 0);
        let Some(hunts) = self.hunts_mut(id) else {
            return;
        };
        for charm in Charm::ALL {
            let Some(own) = hunts.charms.get_mut(charm as usize) else {
                continue;
            };
            if own.tier == 0 {
                own.tier = 1;
                match charm.is_major() {
                    true => spent.0 += charm.costs()[0],
                    false => spent.1 += charm.costs()[0],
                }
            }
        }
        self.add_charm_points(id, spent.0, spent.1);
        self.tell_once(GameEvent::CharmsChanged { id });
    }

    /// How many more charms a player may assign; nothing for no limit. The
    /// expansion frees even who has no premium time, by the official manual.
    #[must_use]
    pub fn free_charm_places(&self, id: CreatureId) -> Option<u8> {
        let player = self.creature(id).and_then(Creature::player)?;
        let premium = player.is_premium(self.unix_time());
        if player.hunts.expansion {
            return None;
        }
        let used = player.hunts.charms.iter().filter(|own| own.race != 0);
        let used = u8::try_from(used.count()).unwrap_or(u8::MAX);
        Some(if premium { 6_u8 } else { 2 }.saturating_sub(used))
    }

    fn charm_price(&self, id: CreatureId, whole: u64) -> u64 {
        let expansion = self.hunts(id).is_some_and(|hunts| hunts.expansion);
        if expansion { whole * 75 / 100 } else { whole }
    }

    /// Gold for taking a charm from its monster.
    #[must_use]
    pub fn charm_removal_price(&self, id: CreatureId) -> u32 {
        let level = self.level_of(id).map_or(0, |(level, _)| level);
        let price = self.charm_price(id, u64::from(level) * 100);
        u32::try_from(price).unwrap_or(u32::MAX)
    }

    /// Gold for giving all charms back: more for each level above 100
    /// (tibia.com, news 8140). The first time is free, by the official manual.
    #[must_use]
    pub fn charm_reset_price(&self, id: CreatureId) -> u64 {
        if self.hunts(id).is_some_and(|hunts| !hunts.was_reset) {
            return 0;
        }
        let level = u64::from(self.level_of(id).map_or(0, |(level, _)| level));
        let more = level.saturating_sub(100) * 11_000;
        self.charm_price(id, 100_000 + more)
    }

    /// Does what a player asked about charms, or tells why not.
    pub fn order_charm(&mut self, id: CreatureId, order: CharmOrder) {
        match self.try_charm(id, order) {
            Ok(()) => self.tell_once(GameEvent::CharmsChanged { id }),
            Err(reason) => self.refuse(id, reason),
        }
    }

    fn try_charm(&mut self, id: CreatureId, order: CharmOrder) -> Result<(), Refusal> {
        let hunts = self.hunts(id).ok_or(Refusal::Impossible)?;
        match order {
            CharmOrder::Improve(charm) => {
                let tier = hunts.own(charm).tier;
                let cost = charm.costs().get(usize::from(tier)).copied();
                let cost = cost.ok_or(Refusal::CharmComplete)?;
                let (funds, reason) = match charm.is_major() {
                    true => (hunts.charm_points(), Refusal::NotEnoughCharmPoints),
                    false => (hunts.charm_echoes(), Refusal::NotEnoughCharmEchoes),
                };
                if funds.left < cost {
                    return Err(reason);
                }
                let own = self.hunts_mut(id).map(|hunts| &mut hunts.charms);
                if let Some(own) = own.and_then(|own| own.get_mut(charm as usize)) {
                    own.tier += 1;
                }
            }
            CharmOrder::Assign { charm, race } => {
                let own = hunts.own(charm);
                if own.tier == 0 || own.race != 0 {
                    return Err(Refusal::Impossible);
                }
                let other = hunts.charms_against(race);
                let (taken, needed) = match charm.is_major() {
                    true => (other.major.is_some(), 4),
                    false => (other.minor.is_some(), 3),
                };
                if taken {
                    return Err(Refusal::CharmTaken);
                }
                if self.beast_stage(id, race) < needed {
                    return Err(Refusal::Impossible);
                }
                if self.free_charm_places(id) == Some(0) {
                    return Err(Refusal::NoCharmPlaces);
                }
                if let Some(hunts) = self.hunts_mut(id) {
                    hunts.set_race(charm, race);
                }
            }
            CharmOrder::Remove(charm) => {
                if hunts.own(charm).race == 0 {
                    return Err(Refusal::Impossible);
                }
                let price = self.charm_removal_price(id);
                self.pay(id, price.into(), true)?;
                if let Some(hunts) = self.hunts_mut(id) {
                    hunts.set_race(charm, 0);
                }
            }
            CharmOrder::ResetAll => {
                if hunts.charms.iter().all(|own| own.tier == 0) {
                    return Err(Refusal::Impossible);
                }
                self.pay(id, self.charm_reset_price(id), true)?;
                if let Some(hunts) = self.hunts_mut(id) {
                    hunts.was_reset = true;
                    hunts.charms = Default::default();
                }
            }
        }
        Ok(())
    }
}
