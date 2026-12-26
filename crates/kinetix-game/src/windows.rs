// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Containers players have open.

use kinetix_core::{ItemPlace, Spot};
use kinetix_data::items::Role;

use crate::{
    Change, Creature, CreatureId, GameEvent, Refusal, World,
    item::{Container, ContainerId, ItemRef, Place},
    moving::is_beside,
};

/// Windows a client can have open at once.
pub const MAX_WINDOWS: usize = 16;

pub(crate) type Windows = [Option<ContainerId>; MAX_WINDOWS];

impl World {
    /// Opens a container in a window, or closes it if it is already open.
    pub(crate) fn try_open(
        &mut self,
        id: CreatureId,
        spot: Spot,
        stack: u8,
        type_id: u16,
        window: u8,
    ) -> Result<(), Refusal> {
        let kind = self.types.get(type_id);
        let role = kind.map_or(Role::None, |kind| kind.role);
        if matches!(role, Role::Depot | Role::RewardChest)
            && let Spot::Tile(position) = spot
        {
            self.pointed_index(position, stack.into(), type_id)
                .ok_or(Refusal::NotPossible)?;
            return self.open_locker(id, position, window, role == Role::RewardChest);
        }
        let (place, number) = self.find(id, spot, stack, type_id, |kind| {
            if kind.is_container() && !kind.reserved() {
                Ok(())
            } else {
                Err(Refusal::CannotUse)
            }
        })?;
        if !self.may_open(id, number) {
            return Err(Refusal::NotPossible);
        }
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        // Whatever is marked for a script answers only to it: what a chest of
        // the map holds is not for whoever comes first.
        let marks = ItemRef::Own(item).marks();
        let contents = item
            .contents
            .filter(|_| marks.action_id == 0 && marks.unique_id == 0)
            .ok_or(Refusal::CannotUse)?;
        let contents = self.seen_in_bag(id, number).unwrap_or(Ok(contents))?;
        if let Some(open) = self.window_showing(id, contents) {
            self.close(id, open);
        } else {
            self.show(id, window, contents)?;
        }
        Ok(())
    }

    /// Goes from a container to the one it is inside of.
    pub fn open_parent(&mut self, id: CreatureId, window: u8) {
        let shown = self.window(id, window);
        let parent = shown
            .and_then(|shown| self.container(shown))
            .map(|container| container.place);
        if let Some(Place::Inside(parent)) = parent {
            // Far from the reward chest, its bags are in the corpse of a boss.
            let is_reward = self.keeps(id, ItemPlace::REWARDS) == Some(parent);
            let parent = match shown.filter(|_| is_reward && !self.is_at_locker(id)) {
                Some(shown) => match self.body_showing(id, shown) {
                    Some(corpse) => corpse,
                    None => return,
                },
                None => parent,
            };
            // Never in two windows at once.
            if let Some(other) = self.window_showing(id, parent) {
                self.close(id, other);
            }
            let _ = self.show(id, window, parent);
        }
    }

    pub fn close(&mut self, id: CreatureId, window: u8) {
        if self.leave_field(id, window) {
            self.emit(GameEvent::WindowClosed { id, window });
        }
        if let Some(shown) = self.set_window(id, window, None) {
            self.stop_viewing(id, shown);
            self.emit(GameEvent::WindowClosed { id, window });
        }
    }

    pub fn close_all(&mut self, id: CreatureId) {
        for (window, _) in (0..).zip(0..MAX_WINDOWS) {
            self.close(id, window);
        }
    }

    /// What a window shows.
    #[must_use]
    pub fn window(&self, id: CreatureId, window: u8) -> Option<ContainerId> {
        *self
            .creature(id)?
            .player()?
            .windows
            .get(usize::from(window))?
    }

    /// The item whose inside a window shows. None for what no item has, such as
    /// a locker.
    #[must_use]
    pub fn shown_item(&self, id: CreatureId, window: u8) -> Option<crate::ItemHandle> {
        let shown = self.window(id, window)?;
        let place = self.container(shown)?.place;
        let holds = |item: &crate::Item| (item.contents == Some(shown)).then_some(item.id);
        let number = match place {
            Place::Inside(outer) => self.container(outer)?.items.iter().find_map(holds),
            Place::Body(owner, slot) => holds(self.worn_item(owner, slot, None)?),
            Place::Ground(position) => self.stack(position)?.find_map(|item| match item {
                ItemRef::Own(item) => holds(item),
                ItemRef::Map(_) => None,
            }),
            Place::Locker(_) | Place::Nowhere => None,
        }?;
        Some(crate::ItemHandle { place, number })
    }

    #[must_use]
    pub fn window_showing(&self, id: CreatureId, container: ContainerId) -> Option<u8> {
        let windows = &self.creature(id)?.player()?.windows;
        let index = windows.iter().position(|&shown| shown == Some(container))?;
        u8::try_from(index).ok()
    }

    #[must_use]
    pub fn container(&self, id: ContainerId) -> Option<&Container> {
        self.items.containers.get(id)
    }

    /// The first place a window shows.
    #[must_use]
    pub fn first_shown(&self, id: CreatureId, window: u8) -> u16 {
        let Some((page, items)) = self.pages_of(id, window) else {
            return 0;
        };
        // The last page may be gone since it was chosen.
        let last = items.saturating_sub(1) / page * page;
        let last = u16::try_from(last).unwrap_or(u16::MAX);
        let player = self.creature(id).and_then(Creature::player);
        let chosen = player.and_then(|player| player.pages.get(usize::from(window)));
        chosen.copied().unwrap_or(0).min(last)
    }

    /// Places on each page and things in a window that has pages.
    fn pages_of(&self, id: CreatureId, window: u8) -> Option<(usize, usize)> {
        if let Some(position) = self.field(id, window) {
            return Some((crate::FIELD_PAGE.into(), self.field_looks(position).len()));
        }
        let shown = self.window(id, window).and_then(|it| self.container(it))?;
        let page = usize::from(shown.capacity.max(1));
        shown.has_pages().then_some((page, shown.items.len()))
    }

    /// A window that shows nothing.
    pub(crate) fn free_window(&self, id: CreatureId) -> Option<u8> {
        let mut windows = (0..).zip(0..MAX_WINDOWS).map(|(window, _)| window);
        windows.find(|&it| self.window(id, it).is_none() && self.field(id, it).is_none())
    }

    /// Turns to the page of a window that starts at a place.
    pub fn turn_page(&mut self, id: CreatureId, window: u8, first: u16) {
        let pages = self.pages_of(id, window);
        let fits = pages.is_some_and(|(page, _)| usize::from(first).is_multiple_of(page));
        if !fits {
            return;
        }
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        if let Some(page) = player.and_then(|player| player.pages.get_mut(usize::from(window))) {
            *page = first;
            self.emit(GameEvent::WindowShown { id, window });
        }
    }

    pub(crate) fn show(
        &mut self,
        id: CreatureId,
        window: u8,
        container: ContainerId,
    ) -> Result<(), Refusal> {
        if usize::from(window) >= MAX_WINDOWS {
            return Err(Refusal::NotPossible);
        }
        self.leave_field(id, window);
        if let Some(before) = self.set_window(id, window, Some(container)) {
            self.stop_viewing(id, before);
        }
        if let Some(container) = self.items.containers.get_mut(container) {
            container.viewers.push(id);
        }
        self.emit(GameEvent::WindowShown { id, window });
        Ok(())
    }

    /// Changes a window and returns what it showed.
    fn set_window(
        &mut self,
        id: CreatureId,
        window: u8,
        shown: Option<ContainerId>,
    ) -> Option<ContainerId> {
        let player = self.creature_mut(id)?.player_mut()?;
        if let Some(page) = player.pages.get_mut(usize::from(window)) {
            *page = 0;
        }
        let place = player.windows.get_mut(usize::from(window))?;
        std::mem::replace(place, shown)
    }

    fn stop_viewing(&mut self, id: CreatureId, container: ContainerId) {
        if let Some(container) = self.items.containers.get_mut(container) {
            container.viewers.retain(|&viewer| viewer != id);
        }
    }

    pub(crate) fn can_reach(&self, id: CreatureId, container: ContainerId) -> bool {
        match self.items.root(Place::Inside(container)) {
            Place::Body(owner, _) => owner == id,
            Place::Ground(position) => self
                .creature(id)
                .is_some_and(|viewer| is_beside(viewer.position(), position)),
            Place::Locker(owner) => {
                owner == id && (self.is_at_locker(id) || self.body_showing(id, container).is_some())
            }
            Place::Inside(_) | Place::Nowhere => false,
        }
    }

    /// Closes what a player who moved no longer reaches.
    pub(crate) fn close_far_windows(&mut self, id: CreatureId) {
        self.close_far_fields(id);
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return;
        };
        let windows = player.windows;
        for (window, shown) in (0..).zip(windows) {
            if shown.is_some_and(|shown| !self.can_reach(id, shown)) {
                self.close(id, window);
            }
        }
    }

    /// Updates whoever is looking inside an item that was moved.
    pub(crate) fn review_windows(&mut self, moved: ContainerId) {
        for container in self.items.tree(moved) {
            let viewers = self
                .container(container)
                .map(|container| container.viewers.clone())
                .unwrap_or_default();
            for id in viewers {
                let Some(window) = self.window_showing(id, container) else {
                    continue;
                };
                if !self.can_reach(id, container) {
                    self.close(id, window);
                } else if container == moved {
                    // It may now have, or no longer have, one to go up to.
                    self.emit(GameEvent::WindowShown { id, window });
                }
            }
        }
    }

    pub(crate) fn close_for_all(&mut self, container: ContainerId) {
        let viewers = self
            .container(container)
            .map(|container| container.viewers.clone())
            .unwrap_or_default();
        for id in viewers {
            if let Some(window) = self.window_showing(id, container) {
                self.close(id, window);
            }
        }
    }

    pub(crate) fn tell_container(&mut self, container: ContainerId, change: Change) {
        self.note_house(Place::Inside(container));
        if let Some(owner) = self.locker_owner(Place::Inside(container))
            && matches!(self.searches(owner), crate::search::Search::One(..))
        {
            self.emit(GameEvent::DepotSearched { id: owner });
        }
        let Some(found) = self.container(container) else {
            return;
        };
        if found.viewers.is_empty() {
            return;
        }
        let before = found.items.len() + usize::from(matches!(change, Change::Removed(_)));
        self.emit(GameEvent::ContainerChanged {
            container,
            change,
            overfull: before > usize::from(found.capacity),
        });
    }
}
