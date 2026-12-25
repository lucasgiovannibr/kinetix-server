// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Who answers for the death of a player, and for how much of it.

use kinetix_core::{Data, Position};

use crate::{Creature, CreatureId, Realm, World, death::MEMORY_MS, honors::Victim};

const DAY: u64 = 24 * 60 * 60;
/// How long a player may take revenge.
const GRUDGE_SECONDS: u64 = 7 * DAY;
/// Those who killed a player without a reason and got away with it.
const OWED: &str = "revenge.owed";
/// Those a player killed without a reason.
const DUE: &str = "revenge.due";
/// The whole of a kill, in hundredths.
pub const WHOLE: u8 = 100;

/// A kill without a reason.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Murder {
    /// Unix time.
    pub at: u64,
    /// How much of it the player answers for, in hundredths.
    pub part: u8,
}

/// What someone did to a player, or for it, that helps to kill.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Help {
    Paralysed,
    Weakened,
    Healed,
}

#[derive(Clone, Copy, Debug)]
pub(crate) struct Meddling {
    by: CreatureId,
    help: Help,
    at: u64,
}

/// How much each one answers for a death, in hundredths. Up to five who hurt
/// the victim answer for it whole, and all together never for more than five
/// deaths.
/// ASSUMED(15.40): the manual tells the limits and that helping adds to it,
/// not how much. The parts are those of Canary.
fn share_blame<T: Copy + PartialEq>(hurt: &[(T, u64)], helped: &[(T, u32)]) -> Vec<(T, u8)> {
    const FULL: usize = 5;
    const MOST: u64 = 500;
    const MOST_HELP: u32 = 75;
    let all: u64 = hurt.iter().map(|it| it.1).sum();
    let mut parts: Vec<(T, u64)> = hurt
        .iter()
        .map(|&(who, amount)| {
            let part = if hurt.len() <= FULL {
                u64::from(WHOLE)
            } else {
                (MOST * amount / all.max(1)).min(WHOLE.into())
            };
            (who, part)
        })
        .collect();
    let mut given: Vec<(T, u32)> = Vec::new();
    for &(who, part) in helped {
        match given.iter_mut().find(|it| it.0 == who) {
            Some(it) => it.1 = (it.1 + part).min(MOST_HELP),
            None => given.push((who, part.min(MOST_HELP))),
        }
    }
    for (who, part) in given {
        match parts.iter_mut().find(|it| it.0 == who) {
            Some(it) => it.1 += u64::from(part),
            None => parts.push((who, part.into())),
        }
    }
    let total: u64 = parts.iter().map(|it| it.1).sum();
    parts
        .into_iter()
        .map(|(who, part)| {
            let part = part * MOST / total.max(MOST);
            let part = part.clamp(1, WHOLE.into());
            (who, u8::try_from(part).unwrap_or(WHOLE))
        })
        .collect()
}

/// The entries of a list of revenge that still count.
fn grudges(data: Option<&Data>, unix: u64) -> impl Iterator<Item = (u32, u64)> + '_ {
    let list = match data {
        Some(Data::List(list)) => list.as_slice(),
        _ => &[],
    };
    let whole = |value: Option<&Data>| {
        let value = value.and_then(Data::whole)?;
        u64::try_from(value).ok()
    };
    list.chunks(2).filter_map(move |pair| {
        let who = u32::try_from(whole(pair.first())?).ok()?;
        let until = whole(pair.get(1))?;
        (until > unix).then_some((who, until))
    })
}

impl crate::Player {
    fn change_grudges(&mut self, key: &str, unix: u64, change: impl FnOnce(&mut Vec<(u32, u64)>)) {
        let mut list: Vec<_> = grudges(self.data.get(key), unix).collect();
        change(&mut list);
        let whole = |value: u64| Data::Whole(i64::try_from(value).unwrap_or(i64::MAX));
        let list: Vec<_> = list
            .into_iter()
            .flat_map(|(who, until)| [whole(who.into()), whole(until)])
            .collect();
        self.data
            .set(key, (!list.is_empty()).then_some(Data::List(list)));
    }

    /// Whether this player may take revenge on another character.
    pub(crate) fn resents(&self, character: u32, unix: u64) -> bool {
        grudges(self.data.get(OWED), unix).any(|it| it.0 == character)
    }

    /// Whether someone may take revenge on this player.
    pub(crate) fn is_resented(&self, unix: u64) -> bool {
        grudges(self.data.get(DUE), unix).next().is_some()
    }
}

impl World {
    /// Remembers who helped to weaken or to heal a player.
    pub(crate) fn note_help(&mut self, by: CreatureId, id: CreatureId, help: Help) {
        let by = self.leader(by);
        if by == id || !self.realm.has_stances() || !self.is_pvp(by, id) {
            return;
        }
        let now = self.now;
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let known = player.meddled.iter_mut();
        match known.into_iter().find(|it| it.by == by && it.help == help) {
            Some(it) => it.at = now,
            None => {
                player.meddled.retain(|it| it.at + MEMORY_MS >= now);
                player.meddled.push(Meddling { by, help, at: now });
            }
        }
    }

    /// Who hurt a player in the last minutes, and how much.
    pub(crate) fn hurt_by_players(&self, victim: CreatureId) -> Vec<(CreatureId, u64)> {
        let mut hurt: Vec<(CreatureId, u64)> = Vec::new();
        for wound in self.creature(victim).into_iter().flat_map(|it| &it.wounds) {
            let who = self.leader(wound.by);
            if who == victim || wound.at + MEMORY_MS < self.now || !self.is_pvp(who, victim) {
                continue;
            }
            match hurt.iter_mut().find(|it| it.0 == who) {
                Some(it) => it.1 += wound.amount,
                None => hurt.push((who, wound.amount)),
            }
        }
        hurt
    }

    /// Those who keep a player from getting away, if every tile around it is
    /// taken.
    fn trappers(&self, victim: CreatureId) -> Vec<CreatureId> {
        let Some(Position { x, y, z }) = self.creature(victim).map(Creature::position) else {
            return Vec::new();
        };
        let mut trappers = Vec::new();
        let around = (-1..=1).flat_map(|dy| (-1..=1).map(move |dx| (dx, dy)));
        for (dx, dy) in around.filter(|&it| it != (0, 0)) {
            let Some(tile) = Position::new(x, y, z).offset(dx, dy, 0) else {
                continue;
            };
            if self.has_room_for(victim, tile) {
                return Vec::new();
            }
            trappers.extend(self.creatures_at(tile).filter(|&id| {
                self.creature(id).is_some_and(|it| it.player().is_some())
                    && !self.lets_pass(id, victim)
            }));
            let walls = self.stack(tile).into_iter().flatten();
            trappers.extend(walls.filter_map(|item| self.maker_of(&item).map(|it| it.id)));
        }
        trappers.retain(|&id| id != victim);
        trappers.sort_unstable();
        trappers.dedup();
        trappers
    }

    /// Judges everyone who took part in the death of a player.
    pub(crate) fn judge_death(
        &mut self,
        victim: CreatureId,
        killer: Option<CreatureId>,
        worst: Option<CreatureId>,
    ) {
        let killer = killer.map(|it| self.leader(it));
        let worst = worst.map(|it| self.leader(it)).filter(|_| worst != killer);
        if self.realm != Realm::Open {
            // The one who gave the last blow and the one who did most.
            for who in [killer, worst].into_iter().flatten() {
                self.judge(who, victim, WHOLE, true);
            }
            return;
        }
        let mut hurt = self.hurt_by_players(victim);
        if let Some(killer) = killer
            && killer != victim
            && self.is_pvp(killer, victim)
            && hurt.iter().all(|it| it.0 != killer)
        {
            hurt.push((killer, 1));
        }
        if hurt.is_empty() {
            return;
        }
        let mut helped: Vec<(CreatureId, u32)> = Vec::new();
        let since = self.now.saturating_sub(MEMORY_MS);
        let meddled = |id| {
            let player = self.creature(id).and_then(Creature::player);
            let meddled = player.into_iter().flat_map(|it| &it.meddled);
            meddled.filter(move |it| it.at >= since)
        };
        for it in meddled(victim) {
            match it.help {
                Help::Paralysed => helped.push((it.by, 50)),
                Help::Weakened => helped.push((it.by, 25)),
                Help::Healed => {}
            }
        }
        for &(who, _) in &hurt {
            let healers = meddled(who).filter(|it| it.help == Help::Healed && it.by != victim);
            helped.extend(healers.map(|it| (it.by, 25)));
        }
        helped.extend(self.trappers(victim).into_iter().map(|who| (who, 50)));
        // Who only helped is not blamed for a member of its own guild.
        helped.retain(|&(who, _)| self.creature(who).is_some() && !self.are_mates(who, victim));
        for (who, part) in share_blame(&hurt, &helped) {
            let struck = hurt.iter().any(|it| it.0 == who);
            self.judge(who, victim, part, struck);
        }
    }

    /// Notes for the chronicle of a player whom it killed, and settles or
    /// opens a revenge.
    pub(crate) fn note_murder(&mut self, killer: CreatureId, victim: CreatureId, fair: bool) {
        let unix = self.unix_time();
        let character = |world: &Self, id| {
            let player = world.creature(id).and_then(Creature::player);
            player.map(|player| player.character)
        };
        let (Some(ours), Some(theirs)) = (character(self, killer), character(self, victim)) else {
            return;
        };
        let name = self.named(victim).map(|named| named.name);
        let until = unix + GRUDGE_SECONDS;
        let skulls = self.realm.has_skulls();
        let mut avenged = false;
        if let Some(player) = self.creature_mut(killer).and_then(Creature::player_mut) {
            if let Some(name) = &name {
                player.chronicle.note_victim(Victim {
                    at: unix,
                    name: name.as_ref().into(),
                    fair,
                });
            }
            // One death pays for one.
            player.change_grudges(OWED, unix, |list| {
                if let Some(place) = list.iter().position(|it| it.0 == theirs) {
                    list.remove(place);
                    avenged = true;
                }
            });
            if !fair && skulls {
                player.change_grudges(DUE, unix, |list| list.push((theirs, until)));
            }
        }
        if let Some(player) = self.creature_mut(victim).and_then(Creature::player_mut) {
            if avenged {
                player.change_grudges(DUE, unix, |list| {
                    if let Some(place) = list.iter().position(|it| it.0 == ours) {
                        list.remove(place);
                    }
                });
            }
            if !fair && skulls {
                player.change_grudges(OWED, unix, |list| list.push((ours, until)));
            }
        }
    }

    /// Experience for those who killed a player, where it gives any.
    pub(crate) fn reward_murder(&mut self, victim: CreatureId, lost: u64) {
        /// How many kills of the same victim count until the server restarts.
        const MOST: u8 = 5;
        let Some(prey) = self.creature(victim).and_then(Creature::player) else {
            return;
        };
        if !self.realm.rewards_murder() || lost == 0 {
            return;
        }
        let (level, theirs) = (prey.level, prey.character);
        let all: u64 = self
            .creature(victim)
            .into_iter()
            .flat_map(|it| &it.wounds)
            .map(|wound| wound.amount)
            .sum();
        for (who, amount) in self.hurt_by_players(victim) {
            let Some(player) = self.creature(who).and_then(Creature::player) else {
                continue;
            };
            let too_strong = u64::from(level) * 11 / 10 <= u64::from(player.level);
            if too_strong || self.are_companions(who, victim) {
                continue;
            }
            let most = if player.level >= 50 {
                player.experience.saturating_mul(2)
            } else {
                player.experience / 4
            };
            let pair = (player.character, theirs);
            let before = self.murders.entry(pair).or_default();
            if *before >= MOST {
                continue;
            }
            let percent = 100 - u128::from(*before) * 10;
            *before += 1;
            // ASSUMED(15.40): how much it starts from is not public; three
            // quarters of what the victim lost, as in Canary.
            let gained = u128::from(lost) * 3 / 4 * u128::from(amount) / u128::from(all.max(1));
            let gained = u64::try_from(gained * percent / 100).unwrap_or(u64::MAX);
            self.gain_experience(who, gained.min(most), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blame_is_shared_without_passing_five_deaths() {
        assert_eq!(share_blame(&[(1, 10)], &[]), [(1, 100)]);
        assert_eq!(share_blame(&[(1, 10), (2, 990)], &[]), [(1, 100), (2, 100)]);
        // Ten who did the same answer for half a death each.
        let ten: Vec<_> = (0..10).map(|who| (who, 100)).collect();
        assert!(share_blame(&ten, &[]).iter().all(|it| it.1 == 50));
        // Helping counts, but less, and nobody answers for more than one.
        assert_eq!(
            share_blame(&[(1, 10)], &[(2, 50), (2, 50), (1, 25), (3, 25)]),
            [(1, 100), (2, 75), (3, 25)]
        );
        let five: Vec<_> = (0..5).map(|who| (who, 100)).collect();
        let parts = share_blame(&five, &[(9, 50)]);
        assert!(parts.iter().all(|it| it.1 < 100), "{parts:?}");
    }

    #[test]
    fn a_grudge_ends_by_itself() {
        let list = Data::List([7, 100, 8, 300].map(Data::Whole).to_vec());
        let left: Vec<_> = grudges(Some(&list), 200).collect();
        assert_eq!(left, [(8, 300)]);
        assert_eq!(grudges(Some(&Data::Flag(true)), 0).count(), 0);
    }
}
