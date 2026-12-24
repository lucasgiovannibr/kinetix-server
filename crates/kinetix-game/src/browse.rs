// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Windows that show what lies on a tile, to take what is under other things.

use kinetix_core::{Attributes, Position};

use crate::{
    Creature, CreatureId, GameEvent, Item, ItemRef, Look, Place, Refusal, World,
    moving::{Intent, is_beside},
};

/// Things on a page.
pub const FIELD_PAGE: u8 = 30;

/// Tiles players look into, each with its window.
pub(crate) type Fields = Vec<(u8, Position)>;

/// Tiles next to each other never share a window.
fn window_of(position: Position) -> u8 {
    let place = position.x % 3 * 3 + position.y % 3;
    0xF - u8::try_from(place).unwrap_or(0)
}

impl World {
    /// Opens a tile in a window, walking to it first, or closes it.
    pub fn browse(&mut self, id: CreatureId, position: Position, now: u64) {
        self.act(id, Intent::Browse(position), now, true);
    }

    pub(crate) fn try_browse(&mut self, id: CreatureId, position: Position) -> Result<(), Refusal> {
        if self.tile_is_void(position) {
            return Err(Refusal::NotPossible);
        }
        if !self.may_come_in(id, position) {
            return Err(Refusal::NotInvited);
        }
        let window = window_of(position);
        if self.field(id, window) == Some(position) {
            self.close(id, window);
            return Ok(());
        }
        self.close(id, window);
        // Each thing gets a number, for it to be found again.
        let count = self.stack(position).map_or(0, Iterator::count);
        for index in 0..count {
            let shows = self
                .stack(position)
                .and_then(|mut stack| stack.nth(index))
                .is_some_and(|item| self.is_browsed(&item));
            if shows {
                let _ = self.own_ground_item(position, index);
            }
        }
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        player
            .ok_or(Refusal::NotPossible)?
            .fields
            .push((window, position));
        self.browsers.entry(position).or_default().push(id);
        self.emit(GameEvent::WindowShown { id, window });
        Ok(())
    }

    fn tile_is_void(&self, position: Position) -> bool {
        self.stack(position).is_none_or(|stack| stack.count() == 0)
    }

    fn is_browsed(&self, item: &ItemRef<'_>) -> bool {
        let Some(kind) = self.types.get(item.type_id()) else {
            return false;
        };
        let moves = kind.is_container() || !kind.fixed || kind.packs && !kind.blocks;
        let is_ground = kind.layer == kinetix_data::items::Layer::Ground;
        moves && !is_ground && item.marks().unique_id == 0
    }

    /// The tile a window shows.
    #[must_use]
    pub fn field(&self, id: CreatureId, window: u8) -> Option<Position> {
        let fields = &self.creature(id)?.player()?.fields;
        let field = fields.iter().find(|field| field.0 == window)?;
        Some(field.1)
    }

    /// What such a window has, from the top.
    fn browsed(&self, position: Position) -> Vec<&Item> {
        let own = self.stack(position).into_iter().flatten();
        let mut own: Vec<_> = own
            .filter(|item| self.is_browsed(item))
            .filter_map(|item| match item {
                ItemRef::Own(item) => Some(item),
                ItemRef::Map(_) => None,
            })
            .collect();
        // Loose things lie from the top down already.
        let loose = |item: &&Item| self.layer(item.type_id) == kinetix_data::items::Layer::Loose;
        own.sort_by_key(|item| !loose(item));
        own
    }

    #[must_use]
    pub fn field_looks(&self, position: Position) -> Vec<Look> {
        let items = self.browsed(position).into_iter();
        items.map(|item| ItemRef::Own(item).look()).collect()
    }

    pub(crate) fn browsed_item(
        &self,
        id: CreatureId,
        window: u8,
        index: usize,
    ) -> Option<(Place, &Item)> {
        let position = self.field(id, window)?;
        let first = usize::from(self.first_shown(id, window));
        let item = self.browsed(position).into_iter().nth(first + index)?;
        Some((Place::Ground(position), item))
    }

    /// Stops showing the tile of a window. False if it shows none.
    pub(crate) fn leave_field(&mut self, id: CreatureId, window: u8) -> bool {
        let Some(position) = self.field(id, window) else {
            return false;
        };
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.fields.retain(|field| field.0 != window);
        }
        if let Some(browsers) = self.browsers.get_mut(&position) {
            browsers.retain(|&browser| browser != id);
            if browsers.is_empty() {
                self.browsers.remove(&position);
            }
        }
        true
    }

    pub(crate) fn close_far_fields(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let here = creature.position();
        let fields = creature.player().map(|player| player.fields.clone());
        for (window, position) in fields.into_iter().flatten() {
            if !is_beside(here, position) {
                self.close(id, window);
            }
        }
    }

    /// Shows a tile again to who looks into it.
    pub(crate) fn tell_browsers(&mut self, position: Position) {
        let browsers = self.browsers.get(&position).cloned();
        for id in browsers.into_iter().flatten() {
            let window = window_of(position);
            self.emit(GameEvent::WindowShown { id, window });
        }
    }

    pub(crate) fn tier_of_item(item: &Item) -> u8 {
        let own = item.attributes().and_then(|it| it.number(Attributes::TIER));
        own.and_then(|tier| u8::try_from(tier).ok()).unwrap_or(0)
    }
}
