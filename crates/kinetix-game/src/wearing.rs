// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What is worn gives something, and some of it wears out: a ring lasts some
//! minutes, an amulet stops some blows.
//!
//! The time left is written on the item, so it stops by itself when the item
//! is taken off or its owner leaves, and is saved with it.

use kinetix_core::{Attribute, Attributes, Element};
use kinetix_data::gear::{Gear, Gift};

use crate::{
    Affliction, Ailment, Creature, CreatureId, GameEvent, Item, World, combat::share, item::Place,
    slot,
};

/// Tells the conditions that come from what is worn from all others.
pub(crate) const WORN: u32 = u32::MAX;

/// How often the time of what is worn passes, in milliseconds.
const BEAT: u64 = 1000;

/// Milliseconds an item still lasts, if it was used before.
pub(crate) fn left_of(item: &Item) -> Option<u64> {
    let left = item.attributes()?.number(Attributes::DURATION)?;
    u64::try_from(left).ok().filter(|&left| left > 0)
}

/// Writes how long an item still lasts; nothing makes it new again.
pub(crate) fn set_left(kept: &mut Option<Box<Attributes>>, left: Option<u64>) {
    let mut attributes = kept.take().unwrap_or_default();
    match left.and_then(|left| i64::try_from(left).ok()) {
        Some(left) => attributes.set(Attributes::DURATION, Attribute::Number(left)),
        None => drop(attributes.remove(Attributes::DURATION)),
    }
    *kept = (!attributes.is_empty()).then_some(attributes);
}

/// The conditions something gives while worn in a slot.
fn gifts_of(gear: &Gear, slot: u8) -> impl Iterator<Item = Affliction> + '_ {
    let worn = move |kind, work| Affliction {
        slot: i8::try_from(slot).unwrap_or(i8::MAX),
        variant: WORN,
        work,
        ..Affliction::simple(kind, None)
    };
    let gifts = gear.gifts.iter().filter_map(move |gift| match gift {
        Gift::Invisibility => Some(worn(Ailment::Invisible, crate::Work::Nothing)),
        Gift::ManaShield => Some(worn(Ailment::ManaShield, crate::Work::Nothing)),
        Gift::Sobriety | Gift::Breath => None,
    });
    let regains = gear.health.amount > 0 || gear.mana_back.amount > 0;
    let regains = regains.then(|| {
        let work = crate::Work::Regeneration {
            health: (gear.health.amount, gear.health.every_ms),
            mana: (gear.mana_back.amount, gear.mana_back.every_ms),
        };
        worn(Ailment::Regeneration, work)
    });
    gifts.chain(regains)
}

impl World {
    /// Makes a player agree with what it wears now.
    pub(crate) fn after_wearing(&mut self, id: CreatureId) {
        self.refresh_perks(id);
        self.review_gifts(id);
        self.refresh_speed(id);
        self.tell_once(GameEvent::SkillsChanged { id });
        self.show_mantra(id);
    }

    /// Whether something worn gives this.
    pub(crate) fn has_gift(&self, id: CreatureId, gift: Gift) -> bool {
        self.worn_gear(id).any(|gear| gear.gifts.contains(&gift))
    }

    /// Damage of a burning tile that gets through what is worn.
    pub(crate) fn fire_through(&self, id: CreatureId, damage: u32) -> u32 {
        let stopped = self.worn_gear(id).map(|gear| u32::from(gear.fireproof));
        share(damage, 100_u32.saturating_sub(stopped.sum()))
    }

    /// Gives what the things worn give, and ends what came from others.
    pub(crate) fn review_gifts(&mut self, id: CreatureId) {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return;
        };
        let worn = (1..=slot::EXTRA).filter_map(|slot| Some((slot, self.gear_in(id, slot)?.1)));
        let gifts: Vec<_> = worn
            .filter(|(_, gear)| player.meets(gear))
            .flat_map(|(slot, gear)| gifts_of(gear, slot))
            .collect();
        self.end_conditions(id, |it| {
            let wanted = |gift: &Affliction| (gift.kind, gift.slot) == (it.kind, it.slot);
            it.variant == WORN && !gifts.iter().any(wanted)
        });
        for gift in &gifts {
            let has = self.creature(id).is_some_and(|creature| {
                let same = |it: &crate::Condition| {
                    (it.kind, it.slot, it.variant) == (gift.kind, gift.slot, WORN)
                };
                creature.conditions.iter().any(same)
            });
            if !has {
                self.afflict(id, gift, None);
            }
        }
        if self.has_condition(id, Ailment::Drunk) && self.has_gift(id, Gift::Sobriety) {
            self.cure(id, Ailment::Drunk);
        }
    }

    /// Writes on an item the time it had left on the ground.
    pub(crate) fn stop_clock(&mut self, item: &mut Item) {
        if let Some(when) = self.fading.remove(&item.id) {
            set_left(
                &mut item.attributes,
                Some(when.saturating_sub(self.now).max(1)),
            );
        }
    }

    /// A second of what a player wears. It passes everywhere, in protection
    /// zones too, and also for who has not the level for it.
    ///
    /// ASSUMED(15.40): both are rules of Canary; no other source tells.
    pub(crate) fn wear_out(&mut self, id: CreatureId) {
        for slot in 1..=slot::EXTRA {
            let worn = self.body(id).and_then(|body| body.get(usize::from(slot)));
            let Some(item) = worn.and_then(Option::as_ref) else {
                continue;
            };
            let (number, type_id) = (item.id, item.type_id);
            let Some(decay) = self.types.decay(type_id) else {
                continue;
            };
            let left = left_of(item).unwrap_or(u64::from(decay.seconds) * 1000);
            let place = Place::Body(id, slot);
            // The client counts by itself, so it is not told each second.
            if left > BEAT {
                self.edit(place, number, |item| {
                    set_left(&mut item.attributes, Some(left - BEAT))
                });
                continue;
            }
            self.note_supply(id, self.types.kept_form(type_id));
            let handle = crate::ItemHandle { number, place };
            let _ = match decay.into.filter(|&next| self.types.get(next).is_some()) {
                Some(next) => self.become_type(handle, next, None),
                None => self.remove_item(handle, None),
            };
        }
        // The level or the vocation may not be the same any more.
        self.review_gifts(id);
    }

    /// Slots, one bit for each, of what lasts some blows and protects a
    /// player from an element.
    ///
    /// ASSUMED(15.40): what makes the damage worse does not wear out by it,
    /// though in Canary it does.
    pub(crate) fn wards(&self, id: CreatureId, element: Element) -> u16 {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return 0;
        };
        (1..=slot::EXTRA)
            .filter(|&slot| {
                self.gear_in(id, slot).is_some_and(|(type_id, gear)| {
                    gear.resistances.get(element) > 0
                        && self.types.charges(type_id) > 0
                        && player.meets(gear)
                })
            })
            .fold(0, |wards, slot| wards | 1 << slot)
    }

    /// Takes a charge of each of those.
    ///
    /// ASSUMED(15.40): a blow of two elements takes a single one.
    pub(crate) fn spend_wards(&mut self, id: CreatureId, wards: u16) {
        for slot in (1..=slot::EXTRA).filter(|slot| wards & 1 << slot != 0) {
            self.spend_charge(id, slot);
        }
    }

    /// Uses up a charge of something worn, if it has any. It ends with the
    /// last one.
    pub(crate) fn spend_charge(&mut self, id: CreatureId, slot: u8) {
        let Some(handle) = self.worn_handle(id, slot) else {
            return;
        };
        let Some(item) = self.item_of(handle) else {
            return;
        };
        let (type_id, left) = (item.type_id, item.count);
        if self.types.charges(type_id) == 0 {
            return;
        }
        let _ = if left > 1 {
            self.become_type(handle, type_id, Some(left - 1))
        } else {
            self.note_supply(id, type_id);
            self.remove_item(handle, None)
        };
    }
}
