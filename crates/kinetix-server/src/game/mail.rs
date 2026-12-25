// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Takes letters and parcels to their receivers, in the world or not.

use kinetix_db::{Delivery, Known, LoadError};
use kinetix_game::{CreatureId, Posted, World};
use tracing::{error, warn};

use super::{Game, houses::Bequest};

const LATER: &str = "This is not possible right now. Please try again later.";

/// Why a character is looked for by its name.
pub enum Sought {
    /// It gets something posted.
    Receiver(Posted),
    /// It gets a house.
    Heir(Bequest),
    /// A player wants it in the list of friends.
    Friend(CreatureId),
    /// A player lets it find it with a spell.
    Listed(CreatureId),
    /// A script a player deals with has to know if it exists.
    Named(CreatureId, String),
}

/// What was looked for and whom it found, if anyone has that name.
pub type Found = (Sought, Result<Option<Known>, LoadError>);

impl Game {
    /// Looks for the receivers of what was just posted.
    pub fn collect_mail(&mut self) {
        let posted = self.world.borrow_mut().take_mail();
        for posted in posted {
            let found = self.world.borrow().player_named(&posted.to);
            if let Some(to) = found {
                self.world.borrow_mut().hand_mail(&posted, to);
            } else {
                let find = self.storage.find(posted.to.to_string());
                self.finds
                    .spawn(async move { (Sought::Receiver(posted), find.await) });
            }
        }
    }

    pub fn finish_find(&mut self, found: Result<Found, tokio::task::JoinError>) {
        let (sought, result) = match found {
            Ok(found) => found,
            Err(error) => return error!("a search crashed: {error}"),
        };
        if let Sought::Named(id, name) = sought {
            return self.finish_naming(id, &name, result);
        }
        let result = result.map(|found| found.map(|found| found.tenant));
        let posted = match sought {
            Sought::Named(..) => return,
            Sought::Receiver(posted) => posted,
            Sought::Heir(bequest) => {
                self.sought_one(bequest.by());
                let heir = result.unwrap_or_else(|problem| {
                    warn!("could not look for who gets a house: {problem}");
                    None
                });
                return self.bequeath(bequest, heir);
            }
            Sought::Friend(id) => return self.finish_seeking(id, result),
            Sought::Listed(id) => return self.finish_listing(id, result),
        };
        match result {
            Ok(Some(found)) => self.deliver(posted, found.character),
            Ok(None) => self.world.borrow_mut().return_mail(&posted),
            Err(problem) => {
                warn!("could not look for {:?}: {problem}", posted.to);
                self.world.borrow_mut().return_mail(&posted);
            }
        }
    }

    /// Looks for the names scripts asked about.
    pub fn collect_names(&mut self) {
        let sought = self.world.borrow_mut().take_sought();
        for (id, name) in sought {
            // Every search is a question to the database.
            let waiting = self.seeking.entry(id).or_default();
            if *waiting >= super::friends::MOST_SOUGHT {
                self.notify(id, LATER);
                continue;
            }
            *waiting += 1;
            let find = self.storage.find(name.clone());
            self.seeks
                .spawn(async move { (Sought::Named(id, name), find.await) });
        }
    }

    fn finish_naming(
        &mut self,
        id: CreatureId,
        name: &str,
        result: Result<Option<Known>, LoadError>,
    ) {
        self.sought_one(id);
        match result {
            Ok(found) => {
                let found = found.as_ref();
                let found = found.map(|it| (it.tenant.character, &*it.tenant.name, it.vocation));
                self.scripts.named(id, name, found, self.now());
            }
            Err(problem) => {
                warn!("could not look for {name:?}: {problem}");
                self.notify(id, LATER);
            }
        }
    }

    fn deliver(&mut self, posted: Posted, character: u32) {
        let present = present(&self.world.borrow(), character);
        if let Some(to) = present {
            return self.world.borrow_mut().hand_mail(&posted, to);
        }
        let mut arrivals = self.arrivals.values();
        if arrivals.any(|reading| reading.character == character) {
            // It was read already, but is not here yet.
            return self.held_mail.push((posted, character));
        }
        let items = self.world.borrow_mut().ship(&posted);
        if items.is_empty() {
            return;
        }
        let delivery = Delivery {
            character,
            gold: 0,
            items,
        };
        // In one go with whoever may have had it: it is with one of them.
        self.save_together(Vec::new(), true, false, vec![delivery]);
    }

    /// Before the world closes, finds a place for all that was posted.
    pub async fn finish_mail(&mut self) {
        self.collect_mail();
        // Nobody else comes in.
        self.arrivals.clear();
        while let Some(found) = self.finds.join_next().await {
            self.finish_find(found);
        }
        self.release_mail();
    }

    /// Tries again what was waiting for someone to arrive.
    pub fn release_mail(&mut self) {
        for (posted, character) in std::mem::take(&mut self.held_mail) {
            self.deliver(posted, character);
        }
    }
}

/// The player who controls a character, if it is in the world.
pub fn present(world: &World, character: u32) -> Option<CreatureId> {
    world.players().find_map(|(id, creature)| {
        let player = creature.player()?;
        (player.character == character).then_some(id)
    })
}
