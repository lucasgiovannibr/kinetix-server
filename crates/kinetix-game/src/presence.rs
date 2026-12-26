// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Players who stop playing without leaving.

use crate::{Creature, CreatureId, MessageKind, World, combat::zone};

/// Minutes without doing anything until a warning; one more, and it leaves. The
/// official manual says so.
const PATIENCE: u64 = 15;
const MINUTE: u64 = 60_000;
/// Those who take care of the world may stay.
const STAFF: u8 = 4;

impl World {
    /// Notes that a player did something by itself.
    pub fn note_activity(&mut self, id: CreatureId) {
        let now = self.now;
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.active_at = now;
            player.warned = false;
        }
    }

    /// Milliseconds since a player did something.
    #[must_use]
    pub fn idle_time(&self, id: CreatureId) -> Option<u64> {
        let player = self.creature(id)?.player()?;
        Some(self.now.saturating_sub(player.active_at))
    }

    /// Whether what it does goes on by itself, as when it trains.
    pub fn set_training(&mut self, id: CreatureId, trains: bool) {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if std::mem::replace(&mut player.trains, trains) != trains {
            self.tell_friends(id, true);
        }
    }

    #[must_use]
    pub fn is_training(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.trains)
    }

    /// Warns who has been still for too long, and sends it away afterwards.
    pub(crate) fn mind_idleness(&mut self, id: CreatureId) {
        let Some(idle) = self.idle_time(id).filter(|&idle| idle >= PATIENCE * MINUTE) else {
            return;
        };
        let Some(creature) = self.creature(id) else {
            return;
        };
        let stays = creature
            .player()
            .is_none_or(|player| player.trains || player.rank >= STAFF);
        if stays || self.tile_flags(creature.position()) & zone::NO_LOGOUT != 0 {
            return;
        }
        if idle >= (PATIENCE + 1) * MINUTE {
            self.send_away(id);
            return;
        }
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if !std::mem::replace(&mut player.warned, true) {
            let text = format!(
                "There was no variation in your behaviour for {PATIENCE} minutes. You will be \
                 disconnected in one minute if there is no change in your actions until then."
            );
            self.tell(id, MessageKind::Administrator, &text);
        }
    }

    /// Asks for a player to be taken out of the world and its client closed.
    pub fn send_away(&mut self, id: CreatureId) {
        let is_player = self.creature(id).is_some_and(|it| it.player().is_some());
        if is_player && !self.leavers.contains(&id) {
            self.leavers.push(id);
        }
    }

    /// Players to be taken out of the world.
    pub fn take_leavers(&mut self) -> Vec<CreatureId> {
        std::mem::take(&mut self.leavers)
    }

    /// Sends the client of a player a message that a script wrote, with its
    /// opcode. False if it is empty or too long.
    pub fn send(&mut self, id: CreatureId, message: &[u8]) -> bool {
        /// Well below the longest the client takes.
        const LONGEST: usize = 60_000;
        let fits = (1..=LONGEST).contains(&message.len());
        if fits {
            let message = message.into();
            self.emit(crate::GameEvent::Sent { id, message });
        }
        fits
    }

    /// Asks for a player to be saved now instead of within minutes.
    pub fn ask_save(&mut self, id: CreatureId) {
        if !self.to_save.contains(&id) {
            self.to_save.push(id);
        }
    }

    pub fn take_asked_saves(&mut self) -> Vec<CreatureId> {
        std::mem::take(&mut self.to_save)
    }
}
