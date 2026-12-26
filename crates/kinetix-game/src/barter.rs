// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Safe trades: two players show an item each, and both change hands at once
//! or none does.

use std::collections::HashSet;

use kinetix_core::{Attribute, Attributes, Spot};

use crate::{
    Creature, CreatureId, GameEvent, Item, ItemHandle, ItemRef, MessageKind, Place, Refusal, World,
};

/// Farthest the two can be from each other.
const REACH: u16 = 2;
/// Most items in a trade, counting the bag they are in.
const MOST_SHOWN: usize = 100;
/// Scripts give this action to what has to stay where it is.
pub(crate) const FASTENED: u16 = 100;

/// ASSUMED(15.40): Canary uses the kind the client calls STORE for these.
const ABOUT: MessageKind = MessageKind::Event;

/// One side of a trade.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Barter {
    with: CreatureId,
    /// Nothing for who was asked and did not answer yet.
    offer: Option<Offered>,
    accepts: bool,
}

#[derive(Clone, Debug, PartialEq)]
struct Offered {
    item: ItemHandle,
    /// The item and everything in it, as the other player saw it.
    shown: Vec<Face>,
}

/// What makes an item worth what it is.
#[derive(Clone, Debug, PartialEq)]
struct Face {
    number: u64,
    type_id: u16,
    count: u16,
    attributes: Option<Box<Attributes>>,
}

impl Face {
    fn of(item: &Item) -> Self {
        let mut attributes = item.attributes.clone();
        // Time that runs is no other item.
        if let Some(attributes) = &mut attributes {
            attributes.remove(Attributes::DURATION);
            for (place, name) in Attributes::IMBUEMENTS.into_iter().enumerate() {
                if let Some((number, _)) = attributes.imbuement(place) {
                    let packed = Attributes::pack_imbuement(number, 1);
                    attributes.set(name, Attribute::Number(packed));
                }
            }
        }
        Self {
            number: item.id,
            type_id: item.type_id,
            count: item.count,
            attributes: attributes.filter(|it| !it.is_empty()),
        }
    }
}

impl World {
    fn barter(&self, id: CreatureId) -> Option<&Barter> {
        self.creature(id)?.player()?.barter.as_ref()
    }

    fn set_barter(&mut self, id: CreatureId, barter: Option<Barter>) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.barter = barter;
        }
    }

    /// An item and everything in it, level by level, as the client lists it.
    fn spread(&self, item: ItemHandle) -> Vec<&Item> {
        let Some(whole) = self.item_of(item) else {
            return Vec::new();
        };
        let mut items = vec![whole];
        let mut next = 0;
        while let Some(item) = items.get(next) {
            next += 1;
            let inside = item.contents.and_then(|id| self.container(id));
            items.extend(inside.into_iter().flat_map(|container| &container.items));
        }
        items
    }

    /// What a player put in its trade: the item and everything in it.
    #[must_use]
    pub fn bartered(&self, id: CreatureId) -> Vec<&Item> {
        let offer = self.barter(id).and_then(|barter| barter.offer.as_ref());
        offer.map_or_else(Vec::new, |offer| self.spread(offer.item))
    }

    /// Tells a player what it looks at in the window of a trade.
    pub fn look_in_trade(&mut self, id: CreatureId, theirs: bool, index: u8) {
        let whose = if theirs {
            self.barters_with(id)
        } else {
            Some(id)
        };
        let items = whose.map_or_else(Vec::new, |whose| self.bartered(whose));
        let item = items.get(usize::from(index));
        let text = item.map(|item| self.describe_item(&ItemRef::Own(item), 1));
        if let Some(text) = text {
            self.tell(id, MessageKind::Look, &format!("You see {text}"));
        }
    }

    /// Who a player trades with.
    #[must_use]
    pub fn barters_with(&self, id: CreatureId) -> Option<CreatureId> {
        Some(self.barter(id)?.with)
    }

    /// Whether two players are close enough and see each other.
    fn can_barter(&self, id: CreatureId, other: CreatureId) -> bool {
        let place = |id| self.creature(id).map(Creature::position);
        let (Some(one), Some(two)) = (place(id), place(other)) else {
            return false;
        };
        let apart = one.x.abs_diff(two.x).max(one.y.abs_diff(two.y));
        one.z == two.z && apart <= REACH && self.has_clear_line(one, two)
    }

    /// Offers an item to another player, walking to it first if needed.
    pub fn offer_trade(
        &mut self,
        id: CreatureId,
        item: (Spot, u8, u16),
        other: CreatureId,
        now: u64,
    ) {
        let (spot, stack, type_id) = item;
        let intent = crate::moving::Intent::Offer(spot, stack, type_id, other);
        self.act(id, intent, now, true);
    }

    pub(crate) fn try_offer(
        &mut self,
        id: CreatureId,
        (spot, stack, type_id): (Spot, u8, u16),
        other: CreatureId,
    ) -> Result<(), Refusal> {
        let partner = self.creature(other).filter(|it| it.player().is_some());
        let partner = partner.filter(|_| other != id);
        let partner = partner.ok_or(Refusal::NotPossible)?.name.to_string();
        if !self.can_barter(id, other) {
            let text = format!("{partner} tells you to move closer.");
            self.tell(id, MessageKind::Trade, &text);
            return Ok(());
        }
        match self.barter(id) {
            Some(own) if own.offer.is_some() || own.with != other => {
                return Err(Refusal::AlreadyTrading);
            }
            _ => {}
        }
        if self.barter(other).is_some_and(|it| it.with != id) {
            return Err(Refusal::OtherIsTrading);
        }
        let (place, number) = self.find(id, spot, stack, type_id, |kind| {
            if kind.takeable && !kind.fixed {
                Ok(())
            } else {
                Err(Refusal::CannotTake)
            }
        })?;
        if self.is_claimed(number) {
            return Err(Refusal::CannotTake);
        }
        let item = ItemHandle { number, place };
        let whole = self.item_of(item).ok_or(Refusal::NotPossible)?;
        if self.is_bound(whole) || self.is_store_inbox(place) {
            return Err(Refusal::CannotTrade);
        }
        self.may_carry(id, (place, Place::Nowhere), false)?;
        let items = self.spread(item);
        let is_loose = |item: &&Item| !self.is_fastened(item);
        if !items.iter().all(is_loose) {
            return Err(Refusal::NotPossible);
        }
        if items.len() > MOST_SHOWN {
            let text = "You can not trade more than 100 items.";
            self.tell(id, MessageKind::Trade, text);
            return Ok(());
        }
        // Nothing can be offered twice, not even inside something else.
        let numbers: HashSet<_> = items.iter().map(|item| item.id).collect();
        let shown = items.into_iter().map(Face::of).collect();
        let is_taken = self.players().any(|(_, creature)| {
            let barter = creature.player().and_then(|it| it.barter.as_ref());
            let offer = barter.and_then(|barter| barter.offer.as_ref());
            offer.is_some_and(|it| it.shown.iter().any(|it| numbers.contains(&it.number)))
        });
        if is_taken {
            self.tell(id, MessageKind::Trade, "This item is already being traded.");
            return Ok(());
        }

        let answers = self.barter(id).is_some();
        self.set_barter(
            id,
            Some(Barter {
                with: other,
                offer: Some(Offered { item, shown }),
                accepts: false,
            }),
        );
        self.emit(GameEvent::TradeShown { to: id, of: id });
        if answers {
            self.emit(GameEvent::TradeShown { to: id, of: other });
            self.emit(GameEvent::TradeShown { to: other, of: id });
        } else {
            let name = self.creature(id).map(|it| it.name.to_string());
            let text = format!("{} wants to trade with you.", name.unwrap_or_default());
            self.tell(other, ABOUT, &text);
            self.set_barter(
                other,
                Some(Barter {
                    with: id,
                    offer: None,
                    accepts: false,
                }),
            );
        }
        Ok(())
    }

    /// Ends a trade in which nothing changed hands.
    pub fn cancel_trade(&mut self, id: CreatureId) {
        let Some(barter) = self.barter(id) else {
            return;
        };
        for id in [id, barter.with] {
            self.set_barter(id, None);
            self.tell(id, MessageKind::Failure, "Trade cancelled.");
            self.emit(GameEvent::TradeClosed { id });
        }
    }

    /// Whether what a player offered is still there, as it was shown.
    fn stands_by_offer(&self, id: CreatureId) -> bool {
        let Some(barter) = self.barter(id) else {
            return false;
        };
        let Some(offer) = &barter.offer else {
            return true;
        };
        let Some(place) = self.whereabouts(offer.item) else {
            return false;
        };
        let here = self.creature(id).map(Creature::position);
        let has_it = match (self.items.root(place), here) {
            (Place::Body(owner, _), _) => owner == id,
            (Place::Ground(at), Some(here)) => at.z == here.z && crate::moving::is_beside(here, at),
            _ => false,
        };
        let now = self.spread(offer.item).into_iter().map(Face::of);
        has_it && now.eq(offer.shown.iter().cloned())
    }

    /// Ends a trade as soon as it is not what both agreed to look at.
    pub(crate) fn watch_trade(&mut self, id: CreatureId) {
        let Some(other) = self.barters_with(id) else {
            return;
        };
        if !self.can_barter(id, other) || !self.stands_by_offer(id) || !self.stands_by_offer(other)
        {
            self.cancel_trade(id);
        }
    }

    /// A player agrees. When both do, the items change hands.
    pub fn accept_trade(&mut self, id: CreatureId) {
        self.watch_trade(id);
        let Some(own) = self.barter(id) else {
            return;
        };
        let other = own.with;
        let Some(theirs) = self.barter(other) else {
            return;
        };
        let (Some(mine), Some(yours)) = (&own.offer, &theirs.offer) else {
            return;
        };
        let (mine, yours) = (mine.item, yours.item);
        if !theirs.accepts {
            if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut)
                && let Some(barter) = &mut player.barter
            {
                barter.accepts = true;
            }
            return;
        }
        for id in [id, other] {
            self.set_barter(id, None);
            self.emit(GameEvent::TradeClosed { id });
        }
        self.swap((id, mine), (other, yours));
    }

    fn swap(&mut self, one: (CreatureId, ItemHandle), two: (CreatureId, ItemHandle)) {
        let sides = [one, two];
        // Both leave first, so that each makes room for the other.
        let from = sides.map(|(_, item)| self.whereabouts(item));
        let (Some(first), Some(second)) = (from[0], from[1]) else {
            return;
        };
        for (place, (_, item)) in [first, second].into_iter().zip(sides) {
            self.change_hands(place, |world| {
                world.transfer_whole(place, item.number, Place::Nowhere);
            });
        }
        let fits = [
            self.can_receive(two.0, one.1.number()),
            self.can_receive(one.0, two.1.number()),
        ];
        if let [Ok(()), Ok(())] = fits {
            for (receiver, item) in [(two.0, one.1), (one.0, two.1)] {
                // Checked just before; what still finds no room is not lost.
                if self.hand_over(receiver, item).is_err() {
                    let _ = self.put_in_inbox(receiver, item);
                }
            }
            return;
        }
        // The last one that left goes back first, as it may hold the place
        // of the other.
        for (place, (_, item)) in [(second, two), (first, one)] {
            self.change_hands(place, |world| {
                world.transfer_whole(Place::Nowhere, item.number, place);
            });
            self.note_trader(place);
        }
        for (id, fits) in [(two.0, &fits[0]), (one.0, &fits[1])] {
            if let Err(reason) = fits {
                self.tell(id, ABOUT, &reason.to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn time_that_runs_is_no_other_item() {
        let item = |seconds, tier| {
            let mut attributes = Attributes::default();
            let packed = Attributes::pack_imbuement(7, seconds);
            attributes.set(Attributes::IMBUEMENTS[1], Attribute::Number(packed));
            attributes.set(Attributes::DURATION, Attribute::Number(seconds.into()));
            attributes.set(Attributes::TIER, Attribute::Number(tier));
            Face::of(&Item {
                id: 1,
                type_id: 2,
                count: 1,
                attributes: Some(Box::new(attributes)),
                contents: None,
            })
        };
        assert_eq!(item(50, 1), item(49, 1));
        assert_ne!(item(50, 1), item(50, 2));
    }
}
