// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::HashMap;

use kinetix_core::Position;
use kinetix_game::{Channel, Creature, CreatureId, Page, World};
use kinetix_protocol::{Knowledge, MAX_PAYLOAD, Writer, sees};
use tokio::sync::mpsc;

use super::{SessionId, session_ended, social::Shown};

/// Creatures the client remembers at once.
/// ASSUMED(15.40): the limit used by Canary; the official one is unknown.
const MAX_KNOWN: usize = 1300;

/// The game's side of a connected client.
#[derive(Debug)]
pub struct Session {
    pub id: SessionId,
    outbox: mpsc::Sender<Vec<u8>>,
    pending: Vec<u8>,
    keeping_up: bool,
    pub known: Known,
    /// Chat channels the client has open.
    pub channels: Vec<Channel>,
    /// Whether the client lists the imbuements of what is worn.
    pub tracks_imbuements: bool,
    /// Characters of others it was shown, by their number in the database.
    pub shown: HashMap<u32, Shown>,
    /// The last page shown, which may be reported.
    pub page: Option<Page>,
}

impl Session {
    pub fn new(id: SessionId, outbox: mpsc::Sender<Vec<u8>>) -> Self {
        Self {
            id,
            outbox,
            pending: Vec::new(),
            keeping_up: true,
            known: Known::default(),
            channels: Vec::new(),
            tracks_imbuements: false,
            shown: HashMap::new(),
            page: None,
        }
    }

    /// Whether the client has a channel open.
    pub fn is_in(&self, channel: u16) -> bool {
        self.channels.iter().any(|it| it.number() == channel)
    }

    /// Adds messages to the next frame.
    pub fn write(&mut self, write: impl FnOnce(&mut Writer)) {
        let mut writer = Writer::default();
        write(&mut writer);
        self.append(&writer);
    }

    /// Like [`write`](Self::write), for messages that show creatures.
    pub fn write_seen(&mut self, write: impl FnOnce(&mut Writer, &mut Known)) {
        let mut writer = Writer::default();
        write(&mut writer, &mut self.known);
        self.append(&writer);
    }

    fn append(&mut self, writer: &Writer) {
        // A message never crosses frames.
        if self.pending.len() + writer.as_bytes().len() > MAX_PAYLOAD {
            self.flush();
        }
        self.pending.extend_from_slice(writer.as_bytes());
    }

    /// Hands the frame over. False if the client is gone or too slow.
    pub fn flush(&mut self) -> bool {
        if !self.pending.is_empty() {
            let frame = std::mem::take(&mut self.pending);
            self.keeping_up &= self.outbox.try_send(frame).is_ok();
        }
        self.keeping_up
    }

    /// Sends the client back to the character list and disconnects it.
    pub fn end(self) {
        self.close(false);
    }

    /// The same, for who went to train.
    pub fn end_to_train(self) {
        self.close(true);
    }

    fn close(mut self, trains: bool) {
        self.write(|writer| session_ended(writer, trains));
        self.flush();
    }
}

/// Creatures already described to the client, by the number it knows.
#[derive(Debug, Default)]
pub struct Known {
    creatures: HashMap<u32, CreatureId>,
}

impl Known {
    /// Whether the client can be told about it by its number alone.
    #[must_use]
    pub fn has(&self, number: u32) -> bool {
        self.creatures.contains_key(&number)
    }

    /// Registers a creature about to be shown to someone at `viewer`.
    pub fn meet(
        &mut self,
        number: u32,
        id: CreatureId,
        world: &World,
        viewer: Position,
    ) -> Knowledge {
        match self.creatures.insert(number, id) {
            Some(before) if before == id => return Knowledge::Known,
            // The same player after a new login, maybe with another look.
            Some(_) => return Knowledge::New { forget: number },
            None => {}
        }
        if self.creatures.len() <= MAX_KNOWN {
            return Knowledge::New { forget: 0 };
        }
        let gone = self.creatures.iter().find(|&(&other, &id)| {
            other != number
                && !world
                    .creature(id)
                    .map(Creature::position)
                    .is_some_and(|position| sees(viewer, position))
        });
        let forget = gone.map_or(0, |(&other, _)| other);
        self.creatures.remove(&forget);
        Knowledge::New { forget }
    }
}
