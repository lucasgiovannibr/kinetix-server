// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What changes from one kind of world to another: how much players may fight
//! each other and what it costs.

/// The five kinds of world of the official game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Realm {
    /// Free fights, with marks for who starts them and the expert modes.
    #[default]
    Open,
    /// Only guilds at war fight.
    Optional,
    /// Free fights, with the marks of older days and without expert modes.
    RetroOpen,
    /// Free fights without any mark.
    Hardcore,
    /// The same, with harsher deaths and experience for killing players.
    RetroHardcore,
}

/// The rules come from the official manual (combat) and support pages (retro
/// worlds).
impl Realm {
    /// Whether only a war lets players fight.
    #[must_use]
    pub fn is_peaceful(self) -> bool {
        self == Self::Optional
    }

    /// Whether players choose whom they reach, and see who fights whom.
    #[must_use]
    pub fn has_stances(self) -> bool {
        self == Self::Open
    }

    pub(crate) fn has_skulls(self) -> bool {
        matches!(self, Self::Open | Self::RetroOpen)
    }

    fn is_retro(self) -> bool {
        matches!(self, Self::RetroOpen | Self::RetroHardcore)
    }

    /// Whether even who answers an attack stays out of protection zones.
    pub(crate) fn locks_defenders(self) -> bool {
        !matches!(self, Self::Open | Self::Optional)
    }

    /// Whether leaving a magic field keeps a player out of protection zones.
    /// Where nobody is harmed by it, it does not.
    pub(crate) fn locks_field_makers(self) -> bool {
        matches!(self, Self::Open | Self::RetroOpen | Self::RetroHardcore)
    }

    /// For how long the field of a player burns others, in milliseconds.
    pub(crate) fn field_burns_for(self) -> Option<u64> {
        self.is_retro().then_some(5_000)
    }

    /// Whether the fields of a player harm itself too.
    pub(crate) fn field_burns_owner(self) -> bool {
        matches!(self, Self::Hardcore | Self::RetroHardcore)
    }

    /// Whether the Twist of Fate exists.
    #[must_use]
    pub fn has_twist(self) -> bool {
        !self.is_retro()
    }

    /// Whether a death can be redeemed.
    pub(crate) fn redeems(self) -> bool {
        self != Self::RetroHardcore
    }

    /// Whether dying against many costs less.
    pub(crate) fn is_fair(self) -> bool {
        !self.is_retro()
    }

    /// What each blessing spares, in hundredths of a percent.
    #[must_use]
    pub fn blessing_spares(self) -> u16 {
        if self == Self::RetroHardcore {
            631
        } else {
            800
        }
    }

    /// How much a death takes, compared to the others.
    pub(crate) fn harshness(self) -> f64 {
        if self == Self::RetroHardcore {
            1.16
        } else {
            1.0
        }
    }

    pub(crate) fn rewards_murder(self) -> bool {
        self == Self::RetroHardcore
    }
}
