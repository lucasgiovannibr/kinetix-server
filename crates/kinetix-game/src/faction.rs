// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Sides monsters take in fights of their own, as deeplings against
//! deathlings. Most have no side and only fight players.

use crate::{CreatureId, World};

/// The side of a kind of monster and who it fights.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Allegiance {
    side: u8,
    /// One bit for each side it fights.
    foes: u32,
}

impl Allegiance {
    /// The side of every player.
    pub const PLAYERS: u8 = 1;

    /// `side` zero is no side at all. `None` for sides that cannot be.
    #[must_use]
    pub fn new(side: u8, foes: &[u8]) -> Option<Self> {
        let mut all = 0;
        for &foe in foes {
            all |= 1_u32.checked_shl(foe.into())?;
        }
        (side < 32).then_some(Self { side, foes: all })
    }

    /// Whether it attacks who is on a side.
    const fn fights(self, side: u8) -> bool {
        if self.side == 0 {
            return side == Self::PLAYERS;
        }
        self.foes >> side & 1 != 0
    }
}

impl World {
    /// Whether a creature led by a monster has a quarrel with another.
    pub(crate) fn has_quarrel(&self, by: CreatureId, target: CreatureId) -> bool {
        let side = |id| {
            let leader = self.creature(self.leader(id))?;
            leader.monster().map(|it| it.kind.allegiance)
        };
        let players = Allegiance {
            side: Allegiance::PLAYERS,
            foes: 0,
        };
        side(by).is_none_or(|own| own.fights(side(target).unwrap_or(players).side))
    }
}
