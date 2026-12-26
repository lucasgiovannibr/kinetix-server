// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Powers that players put on their equipment for a while.

use kinetix_core::{Attribute, Attributes, Element, Position, Spot};
use kinetix_data::imbuements::Imbuement;

use crate::{
    Affliction, Ailment, Creature, CreatureId, GameEvent, Item, ItemHandle, MessageKind, Place,
    Refusal, World, combat::share, inventory::slot,
};

/// What scrolls are written on.
pub const BLANK_SCROLL: u16 = 51_442;
/// Tiles a player can be away from where it opened the window.
/// ASSUMED(15.40): Canary lets it be anywhere.
const REACH: u16 = 1;

/// What a player is doing in the window of imbuements.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Imbuing {
    /// Still to choose an item or a scroll.
    Choosing,
    Item(ItemHandle),
    Scrolls,
}

impl World {
    #[must_use]
    pub fn imbuement(&self, number: u16) -> Option<&Imbuement> {
        self.imbuements.get(usize::from(number).checked_sub(1)?)
    }

    /// How many imbuements an item takes.
    #[must_use]
    pub fn places_to_imbue(&self, type_id: u16) -> usize {
        let places = self.types.notes(type_id).map_or(0, |it| it.imbuements);
        usize::from(places).min(Attributes::IMBUEMENTS.len())
    }

    /// What is in each place of an item, with the seconds it still lasts.
    pub fn imbued<'a>(
        &'a self,
        item: &'a Item,
    ) -> impl Iterator<Item = Option<(&'a Imbuement, u32)>> + 'a {
        (0..self.places_to_imbue(item.type_id)).map(|place| {
            let (number, seconds) = item.attributes.as_ref()?.imbuement(place)?;
            Some((self.imbuement(number)?, seconds))
        })
    }

    /// Icons of the imbuements of what a player wears somewhere.
    #[must_use]
    pub fn worn_icons(&self, id: CreatureId, place: u8) -> Vec<u16> {
        let item = self.body(id).and_then(|body| body.get(usize::from(place)));
        let item = item.and_then(Option::as_ref).into_iter();
        let imbued = item.flat_map(|item| self.imbued(item)).flatten();
        imbued.map(|(imbuement, _)| imbuement.icon).collect()
    }

    /// Every imbuement at work on what a player wears.
    pub(crate) fn worn_imbuements(&self, id: CreatureId) -> impl Iterator<Item = &Imbuement> + '_ {
        let player = self.creature(id).and_then(Creature::player);
        let body = self.body(id).into_iter();
        let worn = body.flat_map(|body| body.iter().take(usize::from(slot::EXTRA) + 1));
        worn.flatten()
            .filter(move |item| {
                item.attributes.is_some()
                    && self
                        .types
                        .gear(item.type_id)
                        .is_none_or(|gear| player.is_some_and(|player| player.meets(gear)))
            })
            .flat_map(|item| self.imbued(item))
            .flatten()
            .map(|(imbuement, _)| imbuement)
    }

    /// The element part of what the weapon does turns into.
    pub(crate) fn weapon_turns(&self, id: CreatureId) -> Option<(Element, u8)> {
        let (place, _, _) = self.weapon(id)?;
        let weapon = self.body(id)?.get(usize::from(place))?.as_ref()?;
        let mut imbued = self.imbued(weapon).flatten();
        imbued.find_map(|(imbuement, _)| imbuement.turns)
    }

    /// The most a player can carry, in hundredths of an ounce.
    #[must_use]
    pub fn whole_capacity(&self, id: CreatureId) -> u32 {
        let own = self.creature(id).and_then(Creature::player);
        let own = own.map_or(0, |player| player.capacity);
        let more = self
            .worn_imbuements(id)
            .map(|it| u32::from(it.capacity))
            .max();
        own.saturating_add(share(own, more.unwrap_or(0)))
    }

    /// Whether what a player wears keeps it from being paralyzed. Another
    /// player who insists gets its own medicine.
    pub(crate) fn deflects(
        &mut self,
        id: CreatureId,
        what: &Affliction,
        by: Option<CreatureId>,
    ) -> bool {
        let chance_of = |world: &Self, id| world.worn_imbuements(id).map(|it| it.deflects).max();
        if what.kind != Ailment::Paralyze || by == Some(id) {
            return false;
        }
        let Some(chance) = chance_of(self, id).filter(|&chance| chance > 0) else {
            return false;
        };
        if self.chance.percent(chance.into()) {
            self.cure(id, Ailment::Paralyze);
            self.tell(id, MessageKind::Event, "You are unparalyzed by vibrancy.");
            return true;
        }
        let is_player = |id| self.creature(id).is_some_and(|it| it.player().is_some());
        let Some(by) = by.filter(|&by| is_player(by)) else {
            return false;
        };
        if !self.has_condition(id, Ailment::Paralyze) {
            return false;
        }
        if chance_of(self, by).is_none_or(|chance| chance == 0) {
            self.afflict(by, what, None);
        }
        true
    }

    /// A second of what a player wears. It only runs out in fights, except
    /// for what helps all the time.
    pub(crate) fn wear_imbuements(&mut self, id: CreatureId) {
        let fights = self.is_fighting(id);
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        // Whether the time runs is something the client also shows.
        let begins = player.is_some_and(|it| std::mem::replace(&mut it.fights, fights) != fights);
        if begins {
            self.emit(GameEvent::ImbuementsWorn { id });
        }
        let mut worn = Vec::new();
        for place in 1..=slot::EXTRA {
            let item = self.body(id).and_then(|body| body.get(usize::from(place)));
            let Some(item) = item.and_then(Option::as_ref) else {
                continue;
            };
            if item.attributes.is_none() {
                continue;
            }
            let imbued = self.imbued(item).zip(Attributes::IMBUEMENTS);
            for (imbuement, name) in imbued {
                if let Some((imbuement, seconds)) = imbuement
                    && (fights || imbuement.always_runs)
                {
                    let left = seconds.saturating_sub(1);
                    worn.push((place, name, imbuement.number, left));
                }
            }
        }
        let mut is_over = false;
        for (place, name, number, left) in worn {
            if let Some(item) = self.worn_handle(id, place) {
                is_over |= left == 0;
                let packed = Attribute::Number(Attributes::pack_imbuement(number, left));
                self.set_attribute(item, name, (left > 0).then_some(packed));
            }
        }
        if is_over {
            self.gear_changed(id);
        }
    }

    fn gear_changed(&mut self, id: CreatureId) {
        self.refresh_speed(id);
        self.emit(GameEvent::SkillsChanged { id });
        self.emit(GameEvent::StatsChanged { id });
        self.emit(GameEvent::ImbuementsWorn { id });
    }

    /// Opens the window of a shrine.
    pub fn open_imbuing(&mut self, id: CreatureId) {
        self.show_imbuing(id, Imbuing::Choosing);
    }

    pub fn close_imbuing(&mut self, id: CreatureId) {
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        if player.is_some_and(|player| player.imbuing.take().is_some()) {
            self.emit(GameEvent::ImbuingClosed { id });
        }
    }

    fn show_imbuing(&mut self, id: CreatureId, what: Imbuing) {
        let Some(creature) = self.creature_mut(id) else {
            return;
        };
        let here = creature.position();
        if let Some(player) = creature.player_mut() {
            // It stays where the shrine was used.
            let at = player.imbuing.map_or(here, |(_, at)| at);
            let at = if what == Imbuing::Choosing { here } else { at };
            player.imbuing = Some((what, at));
            self.emit(GameEvent::ImbuingShown { id });
        }
    }

    /// What a player is doing in the window, if it is still where it opened
    /// it.
    #[must_use]
    pub fn imbuing(&self, id: CreatureId) -> Option<Imbuing> {
        let creature = self.creature(id)?;
        let (what, at) = creature.player()?.imbuing?;
        let here: Position = creature.position();
        let near = here.z == at.z && here.x.abs_diff(at.x).max(here.y.abs_diff(at.y)) <= REACH;
        near.then_some(what)
    }

    /// Chooses the item to imbue.
    pub fn choose_to_imbue(&mut self, id: CreatureId, what: (Spot, u8, u16)) {
        if self.imbuing(id).is_none() {
            return self.close_imbuing(id);
        }
        let (spot, stack, type_id) = what;
        // ASSUMED(15.40): only what the player has, not what lies around.
        let found = match spot {
            Spot::Tile(_) => Err(Refusal::NotPossible),
            _ => self.find(id, spot, stack, type_id, |_| Ok(())),
        };
        match found {
            Ok(_) if self.places_to_imbue(type_id) == 0 => {
                self.answer_imbuing(id, false, "This item is not imbuable.");
            }
            // By the official manual, nothing worn can be imbued.
            // ASSUMED(15.40): the text.
            Ok((Place::Body(..), _)) => {
                self.answer_imbuing(id, false, "You cannot imbue an equipped item.");
            }
            Ok((place, number)) => {
                self.show_imbuing(id, Imbuing::Item(ItemHandle { number, place }));
            }
            Err(reason) => self.refuse(id, reason),
        }
    }

    pub fn choose_scrolls(&mut self, id: CreatureId) {
        match self.imbuing(id) {
            Some(_) => self.show_imbuing(id, Imbuing::Scrolls),
            None => self.close_imbuing(id),
        }
    }

    fn answer_imbuing(&mut self, id: CreatureId, done: bool, text: &str) {
        self.emit(GameEvent::ImbuingAnswered {
            id,
            done,
            text: text.into(),
        });
    }

    /// Whether a player may use an imbuement at all.
    fn knows_imbuement(&self, id: CreatureId, imbuement: &Imbuement) -> bool {
        let known = !self.imbuements_need_quests || imbuement.storage == 0 || {
            let player = self.creature(id).and_then(Creature::player);
            let name = format!("storage.{}", imbuement.storage);
            player.is_some_and(|player| player.data.get(&name).is_some())
        };
        known && (!imbuement.premium || self.is_premium(id))
    }

    fn fits(&self, item: &Item, imbuement: &Imbuement) -> bool {
        let notes = self.types.notes(item.type_id);
        let takes = notes.is_some_and(|notes| {
            let mut kinds = notes.imbuable.iter();
            kinds.any(|&(category, most)| {
                category == imbuement.category && imbuement.strength <= most
            })
        });
        let mut there = self.imbued(item).flatten();
        takes && !there.any(|(there, _)| there.category == imbuement.category)
    }

    /// What a player can choose in the window as it is now.
    #[must_use]
    pub fn imbuements_for(&self, id: CreatureId, what: Imbuing) -> Vec<&Imbuement> {
        let item = match what {
            Imbuing::Choosing => return Vec::new(),
            Imbuing::Item(handle) => self.item_of(handle),
            Imbuing::Scrolls => None,
        };
        let known = self.imbuements.iter();
        let known = known.filter(|it| self.knows_imbuement(id, it));
        known
            .filter(|imbuement| match (what, item) {
                (Imbuing::Item(_), Some(item)) => self.fits(item, imbuement),
                // The weakest scrolls cannot be made, by the official manual;
                // echo wardens leave them.
                (Imbuing::Scrolls, _) => imbuement.scroll != 0 && imbuement.strength > 1,
                _ => false,
            })
            .collect()
    }

    /// Units of a type a player has with it and in its stash.
    #[must_use]
    pub fn has_at_hand(&self, id: CreatureId, type_id: u16) -> u32 {
        self.count_carried(id, type_id, None)
            .saturating_add(self.stashed(id, type_id))
    }

    /// Takes parts, first from what is carried and then from the stash, and
    /// gold. All of it or nothing.
    pub(crate) fn pay_with_parts(
        &mut self,
        id: CreatureId,
        parts: &[(u16, u16)],
        price: u64,
    ) -> Result<(), &'static str> {
        let has = |&(type_id, count): &(u16, u16)| self.has_at_hand(id, type_id) >= count.into();
        if !parts.iter().all(has) {
            return Err("You don't have all necessary items.");
        }
        if self.pay(id, price, true).is_err() {
            return Err("You don't have enough gold coins.");
        }
        for &(type_id, count) in parts {
            let carried = self.count_carried(id, type_id, None).min(count.into());
            let _ = self.take_carried(id, type_id, carried, None);
            let rest = u32::from(count) - carried;
            if rest > 0 && self.take_stashed(id, type_id, rest) {
                let name = self.types.name(type_id);
                let text = format!("Using {rest}x {name} from your stash.");
                self.tell(id, MessageKind::Status, &text);
            }
        }
        Ok(())
    }

    /// Imbues the chosen item, or writes a scroll.
    pub fn imbue(&mut self, id: CreatureId, place: u8, number: u16) {
        let Some(what) = self.imbuing(id) else {
            return self.close_imbuing(id);
        };
        let offered = self.imbuements_for(id, what);
        let Some(imbuement) = offered.into_iter().find(|it| it.number == number).cloned() else {
            return self.answer_imbuing(id, false, "This item cannot be imbued with that.");
        };
        let result = match what {
            Imbuing::Choosing => return,
            Imbuing::Item(item) => self.imbue_item(id, item, place.into(), &imbuement),
            Imbuing::Scrolls => self.write_scroll(id, &imbuement),
        };
        if let Err(reason) = result {
            self.answer_imbuing(id, false, reason);
        }
        self.show_imbuing(id, what);
    }

    fn imbue_item(
        &mut self,
        id: CreatureId,
        item: ItemHandle,
        place: usize,
        imbuement: &Imbuement,
    ) -> Result<(), &'static str> {
        const GONE: &str = "An error occurred, please reopen the imbuement window.";
        if self.carrier_of(item) != Some(id) {
            return Err(GONE);
        }
        let there = self.item_of(item).ok_or(GONE)?;
        // A place that exists and has nothing in it.
        if self.imbued(there).nth(place).ok_or(GONE)?.is_some() {
            return Err(GONE);
        }
        let name = Attributes::IMBUEMENTS.get(place).ok_or(GONE)?;
        self.pay_with_parts(id, &imbuement.parts, imbuement.price.into())?;
        let packed = Attributes::pack_imbuement(imbuement.number, imbuement.seconds);
        // One of the parts may have been the item itself only if it stacks,
        // and those take no imbuements.
        self.set_attribute(item, name, Some(Attribute::Number(packed)));
        self.gear_changed(id);
        Ok(())
    }

    fn write_scroll(&mut self, id: CreatureId, imbuement: &Imbuement) -> Result<(), &'static str> {
        let mut parts = imbuement.parts.clone();
        parts.push((BLANK_SCROLL, 1));
        if self.free_places(id) == 0 {
            return Err("You don't have enough room.");
        }
        let weight = self.types.get(imbuement.scroll).map_or(0, |it| it.weight);
        if self.free_capacity(id) < weight {
            return Err("You don't have enough capacity.");
        }
        self.pay_with_parts(id, &parts, imbuement.price.into())?;
        if self.give(id, imbuement.scroll, 1).is_err() {
            // The room was checked, but what was paid for is never lost.
            self.send_to_inbox(id, imbuement.scroll);
        }
        Ok(())
    }

    fn send_to_inbox(&mut self, id: CreatureId, type_id: u16) {
        if let Some(item) = self.create_item(type_id, 1) {
            let _ = self.put_in_inbox(id, item);
        }
    }

    /// Takes an imbuement off the chosen item, for a price.
    pub fn take_imbuement(&mut self, id: CreatureId, place: u8) {
        let what = self.imbuing(id);
        let Some(Imbuing::Item(handle)) = what else {
            return self.close_imbuing(id);
        };
        let there = self
            .item_of(handle)
            .filter(|_| self.carrier_of(handle) == Some(id));
        let there = there.and_then(|item| self.imbued(item).nth(place.into())?);
        let name = Attributes::IMBUEMENTS.get(usize::from(place));
        let (Some((imbuement, _)), Some(name)) = (there, name) else {
            return self.answer_imbuing(
                id,
                false,
                "An error occurred, please reopen the imbuement window.",
            );
        };
        let price = imbuement.removal_price;
        if self.pay(id, price.into(), true).is_err() {
            let text = format!("You don't have {price} gold coins.");
            self.answer_imbuing(id, false, &text);
        } else {
            self.set_attribute(handle, name, None);
            self.gear_changed(id);
        }
        self.show_imbuing(id, Imbuing::Item(handle));
    }

    /// Takes everything off an item at once. False if there was nothing.
    pub fn clear_imbuements(&mut self, id: CreatureId, handle: ItemHandle) -> bool {
        let there = self.item_of(handle);
        let any = there.is_some_and(|item| self.imbued(item).flatten().next().is_some());
        if !any || self.carrier_of(handle) != Some(id) {
            return false;
        }
        for name in Attributes::IMBUEMENTS {
            self.set_attribute(handle, name, None);
        }
        self.gear_changed(id);
        true
    }

    /// Spends a scroll on an item.
    ///
    /// # Errors
    /// Fails if the item does not take it or the player has not both.
    pub fn use_imbuing_scroll(
        &mut self,
        id: CreatureId,
        item: ItemHandle,
        scroll: ItemHandle,
    ) -> Result<(), &'static str> {
        const WRONG: &str = "This object cannot be imbued with that scroll.";
        let has = |handle| self.carrier_of(handle) == Some(id);
        if !has(item) || !has(scroll) {
            return Err(WRONG);
        }
        let written = self.item_of(scroll).map_or(0, Item::type_id);
        let mut known = self.imbuements.iter();
        let imbuement = known.find(|it| it.scroll == written && written != 0);
        let imbuement = imbuement.ok_or(WRONG)?;
        let there = self.item_of(item).ok_or(WRONG)?;
        if !self.fits(there, imbuement) {
            return Err(WRONG);
        }
        let place = self.imbued(there).position(|it| it.is_none());
        let place = place.ok_or("This item has no empty imbuement slot.")?;
        let name = Attributes::IMBUEMENTS.get(place).ok_or(WRONG)?;
        let packed = Attributes::pack_imbuement(imbuement.number, imbuement.seconds);
        self.remove_item(scroll, Some(1)).map_err(|_| WRONG)?;
        self.set_attribute(item, name, Some(Attribute::Number(packed)));
        self.gear_changed(id);
        Ok(())
    }
}
