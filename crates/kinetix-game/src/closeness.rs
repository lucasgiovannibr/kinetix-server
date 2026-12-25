// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Players who let others look at what they wear. It lasts until they leave.

use crate::{Creature, CreatureId, GameEvent, MessageKind, Refusal, World};

/// Most players one remembers to have allowed, and to have been asked by.
const MOST: usize = 100;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Closeness {
    /// Whether anyone may look.
    open: bool,
    allowed: Vec<CreatureId>,
    asked: Vec<CreatureId>,
    /// Whether the account lets everyone look, and the accounts of friends it
    /// lets.
    open_account: bool,
    friends: Vec<u32>,
    /// Numbers of the badges it keeps to itself.
    hidden_badges: Vec<u8>,
}

/// What one player wants of another.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Allow,
    Ask,
    Revoke,
}

fn note(list: &mut Vec<CreatureId>, id: CreatureId) {
    if !list.contains(&id) {
        if list.len() >= MOST {
            list.remove(0);
        }
        list.push(id);
    }
}

impl World {
    fn closeness(&self, id: CreatureId) -> Option<&Closeness> {
        Some(&self.creature(id)?.player()?.closeness)
    }

    fn closeness_mut(&mut self, id: CreatureId) -> Option<&mut Closeness> {
        Some(&mut self.creature_mut(id)?.player_mut()?.closeness)
    }

    /// Lets one player look at another, asks for it or ends it.
    pub fn draw_near(&mut self, id: CreatureId, other: CreatureId, request: Request) {
        // Only who is seen can be meant: the number comes from the client.
        let there = self.creature(other).filter(|it| it.player().is_some());
        let there = there.map(Creature::position);
        if id == other || !there.is_some_and(|there| self.has_in_view(id, there)) {
            return;
        }
        let Some(name) = self.creature(id).map(|it| it.name.clone()) else {
            return;
        };
        let text = match request {
            Request::Allow => {
                let Some(own) = self.closeness_mut(id) else {
                    return;
                };
                own.asked.retain(|&it| it != other);
                if own.allowed.contains(&other) {
                    return;
                }
                note(&mut own.allowed, other);
                Some(format!("{name} allows you to inspect them."))
            }
            Request::Ask => {
                if self.may_inspect(id, other) {
                    return;
                }
                let Some(theirs) = self.closeness_mut(other) else {
                    return;
                };
                if theirs.asked.contains(&id) {
                    return;
                }
                note(&mut theirs.asked, id);
                Some(format!("{name} asks for your permission to inspect you."))
            }
            Request::Revoke => {
                let Some(own) = self.closeness_mut(id) else {
                    return;
                };
                own.asked.retain(|&it| it != other);
                own.allowed.retain(|&it| it != other);
                None
            }
        };
        if let Some(text) = text {
            self.tell(other, MessageKind::Look, &text);
        }
        self.emit(GameEvent::ClosenessChanged {
            id,
            with: Some(other),
        });
    }

    /// Lets everyone look at a player, or only those it allows.
    pub fn open_to_all(&mut self, id: CreatureId, open: bool) {
        if let Some(own) = self.closeness_mut(id)
            && own.open != open
        {
            own.open = open;
            self.emit(GameEvent::ClosenessChanged { id, with: None });
        }
    }

    /// Whether a player may see what another one wears.
    #[must_use]
    pub fn may_inspect(&self, id: CreatureId, other: CreatureId) -> bool {
        let account = self.creature(id).and_then(Creature::player);
        let account = account.map(|player| player.account);
        self.closeness(other).is_some_and(|it| {
            it.open
                || it.open_account
                || it.allowed.contains(&id)
                || account.is_some_and(|account| it.friends.contains(&account))
        })
    }

    /// Notes what the account of a player lets others see.
    pub fn set_circle(
        &mut self,
        id: CreatureId,
        open: bool,
        friends: Vec<u32>,
        hidden_badges: Vec<u8>,
    ) {
        if let Some(own) = self.closeness_mut(id) {
            own.hidden_badges = hidden_badges;
            if own.open_account != open || own.friends != friends {
                own.open_account = open;
                own.friends = friends;
                self.emit(GameEvent::ClosenessChanged { id, with: None });
            }
        }
    }

    /// Badges of a player that others may see.
    #[must_use]
    pub fn shown_badges(&self, id: CreatureId) -> Vec<&'static crate::Badge> {
        let player = self.creature(id).and_then(Creature::player);
        let Some(player) = player else {
            return Vec::new();
        };
        let mut badges = player.badges();
        badges.retain(|badge| !badge.is_among(&player.closeness.hidden_badges));
        badges
    }

    /// Whether a player may look at another one right now.
    ///
    /// # Errors
    /// Fails when it is out of sight or does not let it.
    pub fn inspect(&self, id: CreatureId, other: CreatureId) -> Result<(), Refusal> {
        let there = self.creature(other).map(Creature::position);
        let seen = there.is_some_and(|there| self.has_in_view(id, there));
        if id == other || !seen || !self.may_inspect(id, other) {
            return Err(Refusal::MayNotInspect);
        }
        Ok(())
    }

    /// What one player sees of this beside another, a bit for each: the
    /// other asked to look, it asked to, it may look, the other may look.
    #[must_use]
    pub fn closeness_state(&self, viewer: CreatureId, other: CreatureId) -> u8 {
        let asked = |by, of| self.closeness(of).is_some_and(|it| it.asked.contains(&by));
        [
            asked(other, viewer),
            asked(viewer, other),
            self.may_inspect(viewer, other),
            self.may_inspect(other, viewer),
        ]
        .into_iter()
        .rev()
        .fold(0, |bits, set| bits << 1 | u8::from(set))
    }
}
