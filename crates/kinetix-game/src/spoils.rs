// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The corpse of a boss that rewards all who took part. It holds a single bag,
//! in which each one sees what is its own. That is the very bag that waits in
//! the reward chest, so what is taken from one is no longer in the other
//! (tibia.com, news 2486).

use kinetix_core::ItemPlace;

use crate::{
    Creature, CreatureId, Refusal, World,
    decay::CLAIM_MS,
    depot::Hold,
    item::{ContainerId, Place},
};

/// The type of what holds the things of one boss.
pub(crate) const BAG: u16 = 19202;

/// A corpse with something for each of those who fought.
#[derive(Debug)]
pub(crate) struct Body {
    inside: ContainerId,
    /// The bag that everyone sees.
    bag: u64,
    /// Until then nobody moves the corpse.
    pub until: u64,
    /// The bag of each character, or none for who got nothing.
    shares: Vec<(u32, Option<u64>)>,
}

impl Body {
    fn share(&self, character: u32) -> Option<Option<u64>> {
        let mut shares = self.shares.iter();
        shares.find(|it| it.0 == character).map(|it| it.1)
    }
}

impl World {
    /// Puts the bag in the corpse of a boss, once everyone has a share.
    pub(crate) fn fill_body(&mut self, boss: CreatureId, shares: Vec<(u32, Option<u64>)>) {
        let Some((corpse, inside)) = self.remains.remove(&boss) else {
            return;
        };
        if shares.is_empty() || self.container(inside).is_none() {
            return;
        }
        let Some(bag) = self.create_item(BAG, 1) else {
            return;
        };
        let own = self.item_of(bag).and_then(crate::Item::contents);
        if let Some(own) = own.and_then(|own| self.items.containers.get_mut(own)) {
            own.hold = Hold::Fixed;
        }
        // Nobody could put it there by hand: it is made not to be moved.
        self.transfer_whole(Place::Nowhere, bag.number, Place::Inside(inside));
        let body = Body {
            inside,
            bag: bag.number,
            until: self.now + CLAIM_MS,
            shares,
        };
        self.bodies.insert(corpse, body);
    }

    /// Whether a corpse is of a boss that a player did not fight.
    pub(crate) fn is_strange_body(&self, id: CreatureId, corpse: u64) -> bool {
        let character = self.character_of(id);
        self.bodies.get(&corpse).is_some_and(|body| {
            character
                .and_then(|character| body.share(character))
                .is_none()
        })
    }

    /// What a player sees in the bag of a corpse. None if it is no such bag.
    pub(crate) fn seen_in_bag(
        &self,
        id: CreatureId,
        bag: u64,
    ) -> Option<Result<ContainerId, Refusal>> {
        let body = self.bodies.values().find(|body| body.bag == bag)?;
        let share = self.character_of(id).and_then(|it| body.share(it));
        Some(match share {
            None => Err(Refusal::NotPossible),
            Some(None) => {
                let mut items = self.container(body.inside)?.items.iter();
                Ok(items.find(|item| item.id == bag)?.contents?)
            }
            Some(Some(own)) => self.own_bag(id, own).ok_or(Refusal::RewardClaimed),
        })
    }

    /// What a player may take from the corpse of a boss. None if it is not one.
    pub(crate) fn own_spoils(&self, id: CreatureId, corpse: u64) -> Option<Option<ContainerId>> {
        let body = self.bodies.get(&corpse)?;
        let own = self.character_of(id).and_then(|it| body.share(it));
        Some(own.flatten().and_then(|own| self.own_bag(id, own)))
    }

    fn own_bag(&self, id: CreatureId, number: u64) -> Option<ContainerId> {
        let chest = self.container(self.keeps(id, ItemPlace::REWARDS)?)?;
        chest.items.iter().find(|item| item.id == number)?.contents
    }

    /// The inside of the corpse close by through which a player sees something
    /// of its reward chest.
    pub(crate) fn body_showing(&self, id: CreatureId, shown: ContainerId) -> Option<ContainerId> {
        if self.bodies.is_empty() {
            return None;
        }
        let character = self.creature(id).and_then(Creature::player)?.character;
        let chest = self.keeps(id, ItemPlace::REWARDS)?;
        let mut outermost = shown;
        loop {
            match self.container(outermost)?.place {
                Place::Inside(outer) if outer == chest => break,
                Place::Inside(outer) => outermost = outer,
                _ => return None,
            }
        }
        let mut bags = self.container(chest)?.items.iter();
        let number = bags.find(|it| it.contents == Some(outermost))?.id;
        let mut bodies = self.bodies.values();
        let body = bodies.find(|body| {
            body.share(character) == Some(Some(number)) && self.can_reach(id, body.inside)
        })?;
        Some(body.inside)
    }

    /// Whoever was looking into a corpse that is gone no longer does.
    pub(crate) fn forget_body(&mut self, corpse: u64) {
        let Some(body) = self.bodies.remove(&corpse) else {
            return;
        };
        for (character, _) in body.shares {
            if let Some(id) = self.player_of(character) {
                self.close_far_windows(id);
            }
        }
    }
}
