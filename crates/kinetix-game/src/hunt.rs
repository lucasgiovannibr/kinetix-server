// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a hunt gives and costs: told to each player as it happens, and
//! added up for the parties.

use std::{
    collections::{BTreeMap, HashMap},
    sync::Arc,
};

use kinetix_core::Element;
use kinetix_data::items::Role;

use crate::{
    Creature, CreatureId, GameEvent, World,
    heed::Hurt,
    item::{ContainerId, Place},
    npc::Good,
    party::PartyId,
};

/// Most hunters of a party that are told one by one.
/// ASSUMED(15.40): the client only says that there is a limit.
pub const MOST_HUNTERS: usize = 100;

/// What a player did or took in a single blow or healing.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Impact {
    Healed(u32),
    /// The part that is not physical comes with its element.
    Dealt {
        physical: u32,
        other: u32,
        element: Element,
    },
    Received {
        amount: u32,
        element: Element,
        /// The name of who did it; none for what has no author.
        by: Option<Arc<str>>,
    },
}

/// A monster that died, for those who hunted it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slain {
    pub name: Arc<str>,
    pub outfit: kinetix_core::Outfit,
    /// Types and units of what it left.
    pub loot: Vec<(u16, u16)>,
}

/// What one hunter earned, spent and did. Things by type, with the units.
#[derive(Clone, Debug, Default)]
struct Earnings {
    loot: BTreeMap<u16, u64>,
    supplies: BTreeMap<u16, u64>,
    damage: u64,
    healing: u64,
}

impl Earnings {
    fn is_empty(&self) -> bool {
        self.loot.is_empty() && self.supplies.is_empty() && self.damage == 0 && self.healing == 0
    }

    fn absorb(&mut self, other: Self) {
        for (type_id, units) in other.loot {
            add(self.loot.entry(type_id).or_default(), units);
        }
        for (type_id, units) in other.supplies {
            add(self.supplies.entry(type_id).or_default(), units);
        }
        add(&mut self.damage, other.damage);
        add(&mut self.healing, other.healing);
    }
}

fn add(sum: &mut u64, more: u64) {
    *sum = sum.saturating_add(more);
}

#[derive(Debug)]
struct Hunter {
    /// The number of the creature, which is the same whenever it comes back.
    number: u32,
    name: Arc<str>,
    stays: bool,
    earned: Earnings,
}

/// The session of a party.
#[derive(Debug, Default)]
pub(crate) struct Hunt {
    began: u64,
    /// In the order they came.
    hunters: Vec<Hunter>,
    /// Of those who left long ago, together.
    others: Earnings,
    /// What things are worth to the leader, when that is what counts.
    prices: HashMap<u16, u64>,
    by_leader: bool,
    changed: bool,
}

impl Hunt {
    pub(crate) fn new(now: u64) -> Self {
        Self {
            began: now,
            ..Self::default()
        }
    }

    pub(crate) fn enter(&mut self, number: u32, name: Arc<str>) {
        self.changed = true;
        if let Some(known) = self.hunters.iter_mut().find(|it| it.number == number) {
            known.stays = true;
            return;
        }
        if self.hunters.len() >= MOST_HUNTERS
            && let Some(gone) = self.hunters.iter().position(|it| !it.stays)
        {
            let gone = self.hunters.remove(gone);
            self.others.absorb(gone.earned);
        }
        self.hunters.push(Hunter {
            number,
            name,
            stays: true,
            earned: Earnings::default(),
        });
    }

    /// Who earned something is still told after leaving.
    pub(crate) fn leave(&mut self, number: u32) {
        self.changed = true;
        self.hunters
            .retain(|it| it.number != number || !it.earned.is_empty());
        if let Some(gone) = self.hunters.iter_mut().find(|it| it.number == number) {
            gone.stays = false;
        }
    }

    /// Starts again, without those who left.
    fn reset(&mut self, now: u64) {
        self.began = now;
        self.changed = true;
        self.others = Earnings::default();
        self.hunters.retain(|it| it.stays);
        for hunter in &mut self.hunters {
            hunter.earned = Earnings::default();
        }
    }
}

/// What the members of a party see of their hunt.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HuntView {
    pub seconds: u32,
    /// The number of the leader.
    pub leader: u32,
    pub by_leader: bool,
    pub hunters: Vec<HunterView>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HunterView {
    /// Zero for everyone who is not told alone.
    pub number: u32,
    pub name: Arc<str>,
    pub in_party: bool,
    pub loot: u64,
    pub supplies: u64,
    pub damage: u64,
    pub healing: u64,
}

/// What NPCs ask for a thing, at least, and pay for it, at most, in gold.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NpcPrice {
    asks: Option<u32>,
    pays: u32,
}

/// Units of each type that players put into a corpse.
pub(crate) type PutBack = HashMap<ContainerId, BTreeMap<u16, u32>>;

impl World {
    pub(crate) fn learn_prices(&mut self, goods: &[Good]) {
        for good in goods {
            let known = self.npc_prices.entry(good.type_id).or_default();
            if good.price > 0 {
                let least = known.asks.map_or(good.price, |asks| asks.min(good.price));
                known.asks = Some(least);
            }
            known.pays = known.pays.max(good.offer);
        }
    }

    /// The hunt of a party, as its members see it.
    #[must_use]
    pub fn hunt(&self, party: PartyId) -> Option<HuntView> {
        let party = self.party(party)?;
        let leader = self.creature(party.leader()?)?.number();
        let hunt = &party.hunt;
        let view = |number, name, in_party, earned: &Earnings| HunterView {
            number,
            name,
            in_party,
            loot: self.value_of(hunt, &earned.loot, true),
            supplies: self.value_of(hunt, &earned.supplies, false),
            damage: earned.damage,
            healing: earned.healing,
        };
        // Those who are still there come first, in case not all fit.
        let mut known: Vec<_> = hunt.hunters.iter().collect();
        known.sort_by_key(|it| !it.stays);
        let (alone, together) = known.split_at(known.len().min(MOST_HUNTERS));
        let mut hunters: Vec<_> = alone
            .iter()
            .map(|it| view(it.number, Arc::clone(&it.name), it.stays, &it.earned))
            .collect();
        let mut others = hunt.others.clone();
        for hunter in together {
            others.absorb(hunter.earned.clone());
        }
        if !others.is_empty() {
            hunters.push(view(0, Arc::from(""), false, &others));
        }
        Some(HuntView {
            seconds: u32::try_from(self.now.saturating_sub(hunt.began) / 1000).unwrap_or(u32::MAX),
            leader,
            by_leader: hunt.by_leader,
            hunters,
        })
    }

    fn value_of(&self, hunt: &Hunt, things: &BTreeMap<u16, u64>, sells: bool) -> u64 {
        things.iter().fold(0, |sum: u64, (&type_id, &units)| {
            let own = hunt.prices.get(&type_id).filter(|_| hunt.by_leader);
            let each = own
                .copied()
                .unwrap_or_else(|| self.usual_price(type_id, sells));
            sum.saturating_add(each.saturating_mul(units))
        })
    }

    /// What coins are worth; for the rest, the average of the market or, for
    /// what nobody dealt with there, the best an NPC does.
    /// ASSUMED(15.40): the client only calls it the value of the market.
    fn usual_price(&self, type_id: u16, sells: bool) -> u64 {
        let npc = self.npc_prices.get(&type_id).copied().unwrap_or_default();
        match crate::money::worth(type_id) {
            0 => self.market_price(type_id, 0).unwrap_or_else(|| {
                let price = if sells { None } else { npc.asks };
                price.unwrap_or(npc.pays).into()
            }),
            worth => worth,
        }
    }

    fn led_hunt(&mut self, id: CreatureId) -> Option<&mut Hunt> {
        let party = self.party_of(id)?;
        let party = self.parties.get_mut(&party)?;
        (party.leader() == Some(id)).then_some(&mut party.hunt)
    }

    /// The leader starts the session again.
    pub fn reset_hunt(&mut self, id: CreatureId) {
        let now = self.now;
        if let Some(hunt) = self.led_hunt(id) {
            hunt.reset(now);
        }
    }

    /// The leader chooses whether its own prices count.
    pub fn price_hunt_by_leader(&mut self, id: CreatureId, by_leader: bool) {
        if let Some(hunt) = self.led_hunt(id) {
            hunt.changed |= hunt.by_leader != by_leader;
            hunt.by_leader = by_leader;
        }
    }

    /// The prices of the leader, instead of those it told before.
    pub fn set_hunt_prices(&mut self, id: CreatureId, prices: &[(u16, u64)]) {
        let known = |&&(type_id, _): &&(u16, u64)| self.types.get(type_id).is_some();
        let prices = prices.iter().filter(known).copied().collect();
        if let Some(hunt) = self.led_hunt(id) {
            hunt.prices = prices;
            hunt.changed |= hunt.by_leader;
        }
    }

    /// Once a second, for each leader: shows the hunt if it is not as before.
    pub(crate) fn review_hunt(&mut self, party: PartyId) {
        let party_of_now = self.parties.get_mut(&party);
        if party_of_now.is_some_and(|it| std::mem::take(&mut it.hunt.changed)) {
            self.emit(GameEvent::HuntChanged { party });
        }
    }

    fn credit(&mut self, id: CreatureId, what: impl FnOnce(&mut Earnings)) {
        let (Some(party), Some(number)) =
            (self.party_of(id), self.creature(id).map(Creature::number))
        else {
            return;
        };
        let Some(hunt) = self.parties.get_mut(&party).map(|it| &mut it.hunt) else {
            return;
        };
        if let Some(hunter) = hunt.hunters.iter_mut().find(|it| it.number == number) {
            what(&mut hunter.earned);
            hunt.changed = true;
        }
    }

    /// Notes units of a type a player took from what a monster left.
    pub(crate) fn note_loot(&mut self, id: CreatureId, type_id: u16, count: u16) {
        if count == 0 {
            return;
        }
        self.emit(GameEvent::Gathered { id, type_id, count });
        self.credit(id, |earned| {
            add(earned.loot.entry(type_id).or_default(), count.into());
        });
    }

    /// Notes that a player used up one unit of a type.
    pub fn note_supply(&mut self, id: CreatureId, type_id: u16) {
        let is_player = self.creature(id).and_then(Creature::player).is_some();
        if !is_player || self.types.get(type_id).is_none() {
            return;
        }
        self.emit(GameEvent::Wasted { id, type_id });
        self.credit(id, |earned| {
            add(earned.supplies.entry(type_id).or_default(), 1);
        });
    }

    /// Notes what each side lost or did in a blow. What summons do is of
    /// their master.
    /// ASSUMED(15.40): the client does not tell who gets it.
    pub(crate) fn note_blow(&mut self, victim: CreatureId, by: Option<CreatureId>, lost: &Hurt) {
        let lost = lost.iter().filter(|(_, amount)| *amount > 0);
        let is_player = |world: &Self, id| world.creature(id).and_then(Creature::player).is_some();
        if is_player(self, victim) {
            let author = by.and_then(|by| self.creature(by));
            let author = author.map(|it| Arc::clone(&it.name));
            for &(element, amount) in lost.clone() {
                let by = author.clone();
                let impact = Impact::Received {
                    amount,
                    element,
                    by,
                };
                self.emit(GameEvent::Impact { id: victim, impact });
            }
        }
        let Some(by) = by.map(|by| self.leader(by)) else {
            return;
        };
        if by == victim || !is_player(self, by) {
            return;
        }
        let (mut physical, mut other, mut element) = (0_u32, 0_u32, Element::Physical);
        for &(kind, amount) in lost {
            if kind == Element::Physical {
                physical = physical.saturating_add(amount);
            } else {
                other = other.saturating_add(amount);
                element = kind;
            }
        }
        let total = u64::from(physical) + u64::from(other);
        if total > 0 {
            let impact = Impact::Dealt {
                physical,
                other,
                element,
            };
            self.emit(GameEvent::Impact { id: by, impact });
            self.credit(by, |earned| add(&mut earned.damage, total));
        }
    }

    /// Notes health given back; without an author, a player did it itself.
    pub(crate) fn note_healing(&mut self, id: CreatureId, amount: u32, by: Option<CreatureId>) {
        let by = self.leader(by.unwrap_or(id));
        if self.creature(by).and_then(Creature::player).is_some() {
            let impact = Impact::Healed(amount);
            self.emit(GameEvent::Impact { id: by, impact });
            self.credit(by, |earned| add(&mut earned.healing, amount.into()));
        }
    }

    /// The corpse on the ground that something is in.
    pub(crate) fn corpse_around(&self, place: Place) -> Option<ContainerId> {
        let mut place = place;
        while let Place::Inside(id) = place {
            let container = self.container(id)?;
            let kind = self.types.get(container.type_id)?;
            if kind.role == Role::Corpse && matches!(container.place, Place::Ground(_)) {
                return Some(id);
            }
            place = container.place;
        }
        None
    }

    /// What a player is about to move from a place: types and units, with
    /// what is inside of it.
    pub(crate) fn cargo(&self, place: Place, number: u64, count: u16) -> Vec<(u16, u16)> {
        let Some(item) = self.item(place, number) else {
            return Vec::new();
        };
        let inside = item.contents.map(|inside| self.items.tree(inside));
        let inside = inside.into_iter().flatten();
        let inside = inside.filter_map(|id| self.container(id));
        let inside = inside.flat_map(|it| &it.items);
        let inside = inside.map(|item| (item.type_id, self.units_of(item)));
        let own = count.min(self.units_of(item));
        std::iter::once((item.type_id, own)).chain(inside).collect()
    }

    /// Something went from one place to another by the hand of a player. Only
    /// what the monster had counts as loot, and only once.
    pub(crate) fn note_carried(
        &mut self,
        id: CreatureId,
        (from, to): (Option<ContainerId>, Option<ContainerId>),
        kept: bool,
        cargo: &[(u16, u16)],
    ) {
        if from == to {
            return;
        }
        for &(type_id, count) in cargo {
            if let Some(corpse) = to {
                let put = self.put_back.entry(corpse).or_default();
                let put = put.entry(type_id).or_default();
                *put = put.saturating_add(count.into());
            }
            if let Some(corpse) = from {
                let fresh = self.fresh_units(corpse, type_id, count);
                if kept {
                    self.note_loot(id, type_id, fresh);
                }
            }
        }
    }

    /// The same for what was taken out of a corpse with a click.
    pub(crate) fn note_taken(
        &mut self,
        id: CreatureId,
        corpse: Option<ContainerId>,
        mut cargo: Vec<(u16, u16)>,
        moved: u16,
    ) {
        if moved > 0
            && let Some((_, own)) = cargo.first_mut()
        {
            *own = (*own).min(moved);
            self.note_carried(id, (corpse, None), true, &cargo);
        }
    }

    /// How many of the units taken from a corpse were there from the start.
    fn fresh_units(&mut self, corpse: ContainerId, type_id: u16, count: u16) -> u16 {
        let put = self.put_back.get_mut(&corpse);
        let Some(put) = put.and_then(|put| put.get_mut(&type_id)) else {
            return count;
        };
        let back = u16::try_from(*put).unwrap_or(u16::MAX).min(count);
        *put -= u32::from(back);
        count - back
    }
}
