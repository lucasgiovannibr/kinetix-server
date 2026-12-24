// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Letters and parcels. What is put on a mailbox waits, stamped, in the inbox
//! of who sends it until whoever knows every character finds the receiver: if
//! anything goes wrong in between, the sender still has it.

use kinetix_core::{Attribute, Attributes, ItemPlace, Position, StoredItem};
use kinetix_data::items::Role;

use crate::{CreatureId, ItemHandle, MessageKind, World, item::Place};

const PARCEL: u16 = 3503;
const LETTER: u16 = 3505;
const LABEL: u16 = 3507;

/// Something on its way.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Posted {
    pub from: CreatureId,
    /// As written on it.
    pub to: Box<str>,
    pub item: ItemHandle,
}

impl World {
    pub(crate) fn takes_mail(&self, position: Position) -> bool {
        let mut stack = self.stack(position).into_iter().flatten();
        stack.any(|item| {
            let kind = self.types.get(item.type_id());
            kind.is_some_and(|kind| kind.role == Role::Mailbox)
        })
    }

    /// Who a letter or parcel is for, if it can be sent.
    pub(crate) fn receiver_of(&self, place: Place, number: u64) -> Option<Box<str>> {
        let item = self.item(place, number)?;
        let written = match item.type_id {
            LETTER => item,
            PARCEL => {
                let inside = self.container(item.contents?)?;
                inside.items.iter().find(|item| item.type_id == LABEL)?
            }
            _ => return None,
        };
        let Attribute::Text(text) = written.attributes()?.get(Attributes::TEXT)? else {
            return None;
        };
        let name = text.lines().next()?.trim();
        (!name.is_empty()).then(|| name.into())
    }

    /// Stamps something and leaves it to be sent.
    pub(crate) fn post(&mut self, from: CreatureId, place: Place, number: u64) {
        let Some((to, inbox)) = self.receiver_of(place, number).zip(self.inbox(from)) else {
            return;
        };
        let Some(mut item) = self.take(place, number, u16::MAX) else {
            return;
        };
        // The stamped ones come right after.
        item.type_id += 1;
        if let Some(inside) = item.contents
            && let Some(container) = self.items.containers.get_mut(inside)
        {
            container.type_id = item.type_id;
        }
        let place = Place::Inside(inbox);
        self.put(place, item);
        self.traders.insert(from);
        let item = ItemHandle { number, place };
        self.mail.push(Posted { from, to, item });
    }

    /// What was posted since the last call. Whoever takes it finds the
    /// receivers and calls [`hand_mail`](Self::hand_mail),
    /// [`ship`](Self::ship) or [`return_mail`](Self::return_mail).
    pub fn take_mail(&mut self) -> Vec<Posted> {
        std::mem::take(&mut self.mail)
    }

    /// Whether something posted is still where it waits. The sender may have
    /// taken it back.
    fn is_waiting(&self, posted: &Posted) -> bool {
        self.whereabouts(posted.item).is_some_and(|place| {
            let inbox = self.inbox(posted.from).map(Place::Inside);
            inbox == Some(place)
        })
    }

    /// Gives something posted to a receiver who is in the world.
    pub fn hand_mail(&mut self, posted: &Posted, to: CreatureId) {
        if self.is_waiting(posted)
            && (posted.from == to || self.put_in_inbox(to, posted.item).is_ok())
        {
            self.tell(to, MessageKind::Event, "New mail has arrived.");
        }
    }

    /// Takes something posted out of the world, to be saved for a receiver
    /// who is not in it. The sender must be saved along with it.
    pub fn ship(&mut self, posted: &Posted) -> Vec<StoredItem> {
        if !self.is_waiting(posted) {
            return Vec::new();
        }
        let Some(place) = self.whereabouts(posted.item) else {
            return Vec::new();
        };
        let Some(item) = self.take(place, posted.item.number, u16::MAX) else {
            return Vec::new();
        };
        let stored = self.stored([(ItemPlace::Kept(ItemPlace::INBOX), &item)]);
        self.destroy(item);
        self.traders.insert(posted.from);
        stored
    }

    /// Tells the sender that nobody has that name.
    pub fn return_mail(&mut self, posted: &Posted) {
        if self.is_waiting(posted) {
            let text = format!(
                "There is nobody called {}. Your mail is back in your inbox.",
                posted.to
            );
            self.tell(posted.from, MessageKind::Failure, &text);
        }
    }
}
