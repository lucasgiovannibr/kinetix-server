// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a character gets when its account comes back after a long time. The
//! premium is of the account, which has it already.

use kinetix_core::Position;

use crate::{Creature, CreatureId, MessageKind, Player, World};

const CAPITAL: &str = "Thais";
/// Towns of who has not reached the main continent.
const BEGINNERS: [&str; 6] = [
    "Dawnport",
    "Dawnport Tutorial",
    "Island of Destiny",
    "Newhaven",
    "Rookgaard",
    "Rookgaard Tutorial Island",
];
/// ASSUMED(15.40): the window only speaks of a free boost and a set of
/// blessings. These are the boost of the store and one of each blessing that
/// spares losses.
const BOOST: (u16, u32) = (50, 3600);
const MOST_OF_EACH: u8 = 5;

impl Player {
    /// The gift this player has and is not saved with yet.
    pub fn take_homecoming(&mut self) -> Option<u64> {
        self.homecoming.take()
    }
}

impl World {
    /// Where a character of this town appears when it comes back, if not where
    /// it was.
    #[must_use]
    pub fn homecoming_place(&self, town: u32) -> Option<Position> {
        let (_, own, _) = self.towns().find(|&(id, ..)| id == town)?;
        if BEGINNERS.contains(&own) {
            return None;
        }
        let (.., temple) = self.towns().find(|&(_, name, _)| name == CAPITAL)?;
        Some(temple)
    }

    /// Gives a character the gift of this number and saves it at once: until
    /// then it is given again if the server falls.
    pub fn welcome_back(&mut self, id: CreatureId, number: u64) {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        player.homecoming = Some(number);
        let (blessings, left) = (player.blessings, u32::from(player.boosts().store.1));
        let (percent, seconds) = BOOST;
        self.set_store_boost(id, Some(percent), Some(left.saturating_add(seconds)));
        for (blessing, amount) in (1..).zip(blessings).skip(1) {
            if amount < MOST_OF_EACH {
                self.set_blessing(id, blessing, amount + 1);
            }
        }
        // ASSUMED(15.40): the words after the login are not known.
        self.tell(
            id,
            MessageKind::Event,
            "Welcome back! You received 7 days of Premium Time, an XP boost and a set of blessings.",
        );
        self.ask_save(id);
    }
}
