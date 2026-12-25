// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Outfits, mounts and familiars of players.

use kinetix_core::Outfit;
use kinetix_data::wardrobe::Garment;

use crate::{Creature, CreatureId, Feat, GameEvent, Player, Refusal, World, player::STAFF};

/// What a player has to wear, ride and be accompanied by.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Closet {
    /// Looks, each with its addons as bits.
    pub outfits: Vec<(u16, u8)>,
    /// Mounts, by number.
    pub mounts: Vec<u16>,
    /// Looks of familiars.
    pub familiars: Vec<u16>,
    /// The mount it rides, or rode last, by number; zero for none.
    pub mount: u16,
    pub mount_colors: [u8; 4],
    /// Whether it rides any of its mounts, each time another.
    pub any_mount: bool,
    /// Look of its familiar, or zero for the usual one.
    pub familiar: u16,
    /// Whether it goes back to riding when it leaves the protection zone.
    pub rides_later: bool,
}

/// How something in the wardrobe is offered to a player.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Offer {
    Owned,
    InStore,
}

/// What a player asks to look like.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Dress {
    /// With the look of the mount, even if it does not want to ride.
    pub outfit: Outfit,
    pub rides: bool,
    pub any_mount: bool,
    pub familiar: u16,
}

/// The last color a client offers.
pub(crate) const LAST_COLOR: u8 = 132;

impl Player {
    pub fn is_premium(&self, unix: u64) -> bool {
        u64::from(self.premium_until) > unix || self.rank >= STAFF
    }

    fn addons(&self, outfit: &Garment) -> Option<u8> {
        const ALL: u8 = 3;
        if self.rank >= STAFF {
            return Some(ALL);
        }
        let owned = self.closet.outfits.iter();
        let owned = owned.copied().find(|&(look, _)| look == outfit.look);
        owned
            .map(|(_, addons)| addons)
            .or_else(|| outfit.free.then_some(0))
    }
}

impl World {
    fn dresser(&self, id: CreatureId) -> Option<&Player> {
        self.creature(id)?.player()
    }

    fn dresser_mut(&mut self, id: CreatureId) -> Option<&mut Player> {
        self.creatures.get_mut(id)?.player_mut()
    }

    /// Outfits a player can see, with the addons it has.
    #[must_use]
    pub fn outfits_of(&self, id: CreatureId) -> Vec<(&Garment, u8, Offer)> {
        const ALL_ADDONS: u8 = 3;
        let Some(player) = self.dresser(id) else {
            return Vec::new();
        };
        let premium = player.is_premium(self.unix_time());
        let fitting = self.wardrobe.outfits.iter();
        let fitting = fitting.filter(|outfit| (outfit.fits == 1) == player.is_male);
        fitting
            .filter_map(|outfit| match player.addons(outfit) {
                Some(addons) if premium || !outfit.premium => Some((outfit, addons, Offer::Owned)),
                _ if outfit.in_store => Some((outfit, ALL_ADDONS, Offer::InStore)),
                _ => None,
            })
            .collect()
    }

    /// Mounts a player can see.
    #[must_use]
    pub fn mounts_of(&self, id: CreatureId) -> Vec<(&Garment, Offer)> {
        let mounts = self.wardrobe.mounts.iter();
        mounts
            .filter_map(|mount| {
                if self.has_mount(id, mount.number) {
                    Some((mount, Offer::Owned))
                } else {
                    mount.in_store.then_some((mount, Offer::InStore))
                }
            })
            .collect()
    }

    #[must_use]
    pub fn familiars_of(&self, id: CreatureId) -> Vec<&Garment> {
        let familiars = self.wardrobe.familiars.iter();
        familiars
            .filter(|familiar| self.has_familiar(id, familiar.look))
            .collect()
    }

    /// Whether a player may wear an outfit with these addons.
    #[must_use]
    pub fn has_outfit(&self, id: CreatureId, look: u16, addons: u8) -> bool {
        let Some(player) = self.dresser(id) else {
            return false;
        };
        let mut outfits = self.wardrobe.outfits.iter();
        let Some(outfit) = outfits.find(|outfit| outfit.look == look) else {
            return false;
        };
        let staff = player.rank >= STAFF;
        ((outfit.fits == 1) == player.is_male || staff)
            && (!outfit.premium || player.is_premium(self.unix_time()))
            && player
                .addons(outfit)
                .is_some_and(|own| own & addons == addons)
    }

    #[must_use]
    pub fn has_mount(&self, id: CreatureId, number: u16) -> bool {
        let Some(player) = self.dresser(id) else {
            return false;
        };
        let mut mounts = self.wardrobe.mounts.iter();
        let Some(mount) = mounts.find(|mount| mount.number == number) else {
            return false;
        };
        player.rank >= STAFF
            || player.closet.mounts.contains(&number)
                && (!mount.premium || player.is_premium(self.unix_time()))
    }

    #[must_use]
    pub fn has_familiar(&self, id: CreatureId, look: u16) -> bool {
        let Some(player) = self.dresser(id) else {
            return false;
        };
        let mut familiars = self.wardrobe.familiars.iter();
        familiars.any(|familiar| {
            familiar.look == look
                && familiar.fits == player.vocation
                && (!familiar.premium || player.is_premium(self.unix_time()))
                && (familiar.free
                    || player.closet.familiars.contains(&look)
                    || player.rank >= STAFF)
        })
    }

    /// Gives an outfit, or more addons for one. False if there is no such
    /// outfit.
    pub fn give_outfit(&mut self, id: CreatureId, look: u16, addons: u8) -> bool {
        let mut known = self.wardrobe.outfits.iter();
        let Some((free, name)) = known
            .find(|it| it.look == look)
            .map(|it| (it.free, it.name.clone()))
        else {
            return false;
        };
        let Some(player) = self.dresser_mut(id) else {
            return false;
        };
        let outfits = &mut player.closet.outfits;
        let before = match outfits.iter_mut().find(|(known, _)| *known == look) {
            Some((_, owned)) => {
                let before = *owned;
                *owned |= addons;
                Some(before)
            }
            None => {
                outfits.push((look, addons));
                free.then_some(0)
            }
        };
        // A new outfit is told of as a whole, with its addons.
        let kinds = match before {
            None => vec![0],
            Some(before) => [1, 2]
                .into_iter()
                .filter(|addon| addons & !before & addon != 0)
                .collect(),
        };
        for kind in kinds {
            let name = name.as_ref().into();
            self.celebrate_feat(id, Feat::Look { look, name, kind });
        }
        true
    }

    /// Takes the addons, or the whole outfit without any. False if the player
    /// does not have it.
    pub fn take_outfit(&mut self, id: CreatureId, look: u16, addons: Option<u8>) -> bool {
        let Some(player) = self.dresser_mut(id) else {
            return false;
        };
        let outfits = &mut player.closet.outfits;
        let Some(index) = outfits.iter().position(|&(known, _)| known == look) else {
            return false;
        };
        match (addons, outfits.get_mut(index)) {
            (Some(addons), Some((_, owned))) => *owned &= !addons,
            _ => {
                outfits.remove(index);
            }
        }
        true
    }

    /// False if it had it already or there is no such mount.
    pub fn give_mount(&mut self, id: CreatureId, number: u16) -> bool {
        let mut mounts = self.wardrobe.mounts.iter();
        let mount = mounts.find(|it| it.number == number);
        let feat = mount.map(|it| Feat::Look {
            look: it.look,
            name: it.name.as_ref().into(),
            kind: 3,
        });
        match (self.dresser_mut(id), feat) {
            (Some(player), Some(feat)) if !player.closet.mounts.contains(&number) => {
                player.closet.mounts.push(number);
                self.celebrate_feat(id, feat);
                true
            }
            _ => false,
        }
    }

    pub fn take_mount(&mut self, id: CreatureId, number: u16) -> bool {
        let Some(player) = self.dresser_mut(id) else {
            return false;
        };
        let before = player.closet.mounts.len();
        player.closet.mounts.retain(|&known| known != number);
        let had = player.closet.mounts.len() < before;
        if had && player.closet.mount == number {
            player.closet.mount = 0;
            self.get_off(id);
        }
        had
    }

    pub fn give_familiar(&mut self, id: CreatureId, look: u16) -> bool {
        let exists = self.wardrobe.familiars.iter().any(|it| it.look == look);
        match self.dresser_mut(id) {
            Some(player) if exists && !player.closet.familiars.contains(&look) => {
                player.closet.familiars.push(look);
                true
            }
            _ => false,
        }
    }

    pub fn open_wardrobe(&mut self, id: CreatureId) {
        self.emit(GameEvent::WardrobeOpened { id });
    }

    #[must_use]
    pub fn is_premium(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.is_premium(self.unix_time()))
    }

    pub fn take_familiar(&mut self, id: CreatureId, look: u16) -> bool {
        let Some(player) = self.dresser_mut(id) else {
            return false;
        };
        let before = player.closet.familiars.len();
        player.closet.familiars.retain(|&known| known != look);
        if player.closet.familiar == look {
            player.closet.familiar = 0;
        }
        player.closet.familiars.len() != before
    }

    /// Changes how a player looks, as far as it may.
    ///
    /// # Errors
    /// Refuses what the player does not have.
    pub fn dress(&mut self, id: CreatureId, dress: Dress) -> Result<(), Refusal> {
        let wanted = dress.outfit;
        if !self.has_outfit(id, wanted.look, wanted.addons) {
            return Err(Refusal::NotPossible);
        }
        let mounts = &self.wardrobe.mounts;
        let mount = mounts.iter().find(|mount| mount.look == wanted.mount);
        let mount = mount.map(|mount| mount.number);
        let owns = mount.is_some_and(|mount| self.has_mount(id, mount));
        if dress.rides && wanted.mount != 0 && !owns {
            return Err(Refusal::NotPossible);
        }
        let familiar = self.has_familiar(id, dress.familiar);
        let paint = |colors: [u8; 4]| colors.map(|color| color.min(LAST_COLOR));
        let Some(creature) = self.creatures.get_mut(id) else {
            return Err(Refusal::NotPossible);
        };
        creature.outfit.look = wanted.look;
        creature.outfit.item = 0;
        creature.outfit.addons = wanted.addons;
        creature.outfit.colors = paint(wanted.colors);
        if let Some(player) = creature.player_mut() {
            let closet = &mut player.closet;
            closet.mount_colors = paint(wanted.mount_colors);
            closet.any_mount = dress.any_mount;
            if let Some(mount) = mount.filter(|_| owns) {
                closet.mount = mount;
            }
            if familiar {
                closet.familiar = dress.familiar;
            }
        }
        self.emit(GameEvent::OutfitChanged { id });
        if dress.rides {
            // Changing clothes in a protection zone leaves the mount for later.
            let _ = self.ride(id, true);
        } else {
            self.get_off(id);
        }
        Ok(())
    }

    /// Whether a creature rides its mount now.
    #[must_use]
    pub fn is_riding(&self, id: CreatureId) -> bool {
        self.creature(id).is_some_and(|it| it.outfit.mount != 0)
    }

    /// Gets on the mount a player rode last, or off it.
    ///
    /// # Errors
    /// Refuses in a protection zone and to who has no mount.
    pub fn ride(&mut self, id: CreatureId, rides: bool) -> Result<(), Refusal> {
        if !rides {
            self.get_off(id);
            return Ok(());
        }
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        let player = creature.player().ok_or(Refusal::NotPossible)?;
        let (place, look) = (creature.position(), creature.outfit.look);
        let closet = &player.closet;
        let (colors, last) = (closet.mount_colors, closet.mount);
        let number = if closet.any_mount {
            let owned = closet.mounts.iter().copied();
            let owned: Vec<_> = owned.filter(|&it| self.has_mount(id, it)).collect();
            self.chance.pick(&owned).copied().unwrap_or(0)
        } else {
            last
        };
        if !self.has_mount(id, number) || look == 0 {
            return Err(Refusal::NotPossible);
        }
        // ASSUMED(15.40): from Canary; whoever enters a protection zone gets
        // off, and back on when leaving it.
        if self.is_safe_zone(place) {
            if let Some(player) = self.dresser_mut(id) {
                player.closet.rides_later = true;
            }
            return Err(Refusal::ProtectionZone);
        }
        let mut mounts = self.wardrobe.mounts.iter();
        let look = mounts.find(|mount| mount.number == number);
        let look = look.map_or(0, |mount| mount.look);
        if let Some(creature) = self.creatures.get_mut(id) {
            creature.outfit.mount = look;
            creature.outfit.mount_colors = colors;
            if let Some(player) = creature.player_mut() {
                player.closet.mount = number;
                player.closet.rides_later = false;
            }
        }
        self.refresh_speed(id);
        self.emit(GameEvent::OutfitChanged { id });
        Ok(())
    }

    fn get_off(&mut self, id: CreatureId) {
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let rode = std::mem::take(&mut creature.outfit.mount) != 0;
        if let Some(player) = creature.player_mut() {
            player.closet.rides_later = false;
        }
        if rode {
            self.refresh_speed(id);
            self.emit(GameEvent::OutfitChanged { id });
        }
    }

    /// Gets off the mount in a protection zone and back on out of it.
    pub(crate) fn mind_mount(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id) else {
            return;
        };
        let Some(player) = creature.player() else {
            return;
        };
        let safe = self.is_safe_zone(creature.position());
        if safe && creature.outfit.mount != 0 && player.rank < STAFF {
            self.get_off(id);
            if let Some(player) = self.dresser_mut(id) {
                player.closet.rides_later = true;
            }
        } else if !safe && player.closet.rides_later {
            // It may have lost the mount meanwhile.
            let _ = self.ride(id, true);
        }
    }

    /// What the mount adds to the speed.
    pub(crate) fn mount_speed(&self, id: CreatureId) -> i32 {
        let look = self.creature(id).map_or(0, |it: &Creature| it.outfit.mount);
        if look == 0 {
            return 0;
        }
        let mut mounts = self.wardrobe.mounts.iter();
        let mount = mounts.find(|mount| mount.look == look);
        mount.map_or(0, |mount| mount.speed.into())
    }
}
