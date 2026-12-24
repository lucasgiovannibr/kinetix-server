// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Podiums: furniture that shows an outfit, a mount or a creature its owner
//! has reason to be proud of.

use std::fmt::Write;

use kinetix_core::{Attribute, Attributes, Data, Direction, Outfit, Position, Spot, Stand};
use kinetix_data::wardrobe::Garment;

use crate::{
    Creature, CreatureId, GameEvent, ItemRef, Look, MessageKind, Refusal, World, item::Place,
    moving::Intent,
};

/// The head of this boss is an item too large for a podium: another one, and
/// another name, take its place.
const LARGE_HEAD: u16 = 35105;
const SMALL_HEAD: u16 = 39003;
const VIGOUR: u16 = 38707;
/// How much of a race has to be known: all of it.
const WHOLE_BEAST: u8 = 4;
/// Prowess, the first of the three steps.
/// ASSUMED(15.40): Canary asks for the second one, but the client lists a
/// boss with what it calls prowess.
pub(crate) const PROWESS: u8 = 2;

/// What each kind of podium shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PodiumKind {
    /// Outfits and mounts of its owner.
    Renown,
    /// Creatures of the bestiary.
    Tenacity,
    /// Bosses.
    Vigour,
}

impl PodiumKind {
    #[must_use]
    pub fn of(type_id: u16) -> Option<Self> {
        Some(match type_id {
            35973 | 35974 => Self::Renown,
            42367 | 42368 => Self::Tenacity,
            VIGOUR => Self::Vigour,
            _ => return None,
        })
    }
}

/// What a player puts on a podium.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Display {
    pub what: Shown,
    pub direction: Direction,
    pub podium_shown: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shown {
    Outfit(Outfit),
    /// Zero for the one it has already.
    Creature {
        race: u16,
        shown: bool,
    },
}

/// How a creature looks on a podium.
#[must_use]
pub fn podium_outfit(outfit: Outfit) -> Outfit {
    Outfit {
        item: match outfit.item {
            LARGE_HEAD => SMALL_HEAD,
            item => item,
        },
        ..outfit
    }
}

/// And what it is called there.
#[must_use]
pub fn podium_name(kind: &crate::MonsterKind) -> &str {
    match kind.outfit.item {
        LARGE_HEAD if kind.outfit.look == 0 => "Tentugly",
        _ => &kind.name,
    }
}

impl World {
    /// Gives a podium for the first boss a player knows well enough.
    pub(crate) fn reward_prowess(&mut self, id: CreatureId) {
        // The name Canary keeps it by, so that nobody gets a second one.
        const GIVEN: &str = "storage.30020";
        const TEXT: &str = "Congratulations! You have reached the Expertise level for your \
            first boss. As a reward, a free Podium of Vigour has been sent to your Store inbox. \
            You can place this podium in any house you own with this character. Use it to \
            display bosses for which you have reached at least the Expertise level.";
        let player = self.creature(id).and_then(Creature::player);
        if player.is_none_or(|player| player.data.get(GIVEN).is_some()) {
            return;
        }
        let inbox = self.body(id).and_then(|body| {
            let worn = body.get(usize::from(crate::slot::STORE_INBOX))?.as_ref()?;
            worn.contents
        });
        let Some((inbox, podium)) = inbox.zip(self.create_item(VIGOUR, 1)) else {
            return;
        };
        self.pack(podium);
        let given_at = i64::try_from(self.unix_time()).unwrap_or(0);
        let given_at = Some(Attribute::Number(given_at));
        self.set_attribute(podium, Attributes::STORE_TIME, given_at);
        if self.put_inside(inbox, podium).is_err() {
            return;
        }
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.data.set(GIVEN, Some(Data::Whole(1)));
        }
        self.tell(id, MessageKind::Highlight, TEXT);
    }

    /// Opens the window of a podium, walking to it first if needed.
    pub fn open_podium(&mut self, id: CreatureId, at: (Spot, u8, u16), now: u64) {
        self.act(id, Intent::OpenPodium(at.0, at.1, at.2), now, true);
    }

    /// Puts something on a podium.
    pub fn show_on_podium(
        &mut self,
        id: CreatureId,
        (position, stack, type_id): (Position, u8, u16),
        display: Display,
        now: u64,
    ) {
        let intent = Intent::SetPodium(position, stack, type_id, display);
        self.act(id, intent, now, true);
    }

    /// A podium a player may change, which has to be on the ground.
    fn own_podium(
        &mut self,
        id: CreatureId,
        (spot, stack, type_id): (Spot, u8, u16),
    ) -> Result<(PodiumKind, Position, u64, Stand), Refusal> {
        let kind = PodiumKind::of(type_id).ok_or(Refusal::NotPossible)?;
        let Spot::Tile(position) = spot else {
            return Err(Refusal::NotPossible);
        };
        let (place, number) = self.find(id, spot, stack, type_id, |_| Ok(()))?;
        let item = self.item(place, number).ok_or(Refusal::NotPossible)?;
        let marks = ItemRef::Own(item).marks();
        if marks.unique_id != 0 || marks.action_id == crate::barter::FASTENED {
            return Err(Refusal::NotPossible);
        }
        let stand = item.attributes().and_then(Stand::read).unwrap_or_default();
        self.may_carry(id, (place, place), false)?;
        Ok((kind, position, number, stand))
    }

    pub(crate) fn try_open_podium(
        &mut self,
        id: CreatureId,
        at: (Spot, u8, u16),
    ) -> Result<(), Refusal> {
        let (kind, position, _, stand) = self.own_podium(id, at)?;
        self.emit(GameEvent::PodiumOpened {
            id,
            kind,
            position,
            stack: at.1,
            type_id: at.2,
            stand,
        });
        Ok(())
    }

    pub(crate) fn try_set_podium(
        &mut self,
        id: CreatureId,
        at: (Spot, u8, u16),
        display: Display,
    ) -> Result<(), Refusal> {
        let (kind, position, number, mut stand) = self.own_podium(id, at)?;
        match (kind, display.what) {
            (PodiumKind::Renown, Shown::Outfit(outfit)) => {
                stand.outfit = self.wearable_on_podium(id, outfit)?;
            }
            (PodiumKind::Tenacity | PodiumKind::Vigour, Shown::Creature { race, shown }) => {
                if race != 0 {
                    // Canary trusts the client; what is there already may
                    // have been put by another player.
                    if race != stand.race && !self.knows_for_podium(id, kind, race) {
                        return Err(Refusal::NotPossible);
                    }
                    stand.race = race;
                }
                let creature = match kind {
                    PodiumKind::Vigour => self.boss(stand.race),
                    _ => self.beast(stand.race),
                };
                stand.outfit = match creature {
                    Some(creature) if shown => podium_outfit(creature.outfit),
                    _ => Outfit::default(),
                };
            }
            _ => return Err(Refusal::NotPossible),
        }
        stand.direction = display.direction.facing();
        stand.shown = display.podium_shown;
        self.set_stand(position, number, stand);
        Ok(())
    }

    /// Turns what is on a podium to its next side.
    pub(crate) fn try_turn_podium(
        &mut self,
        id: CreatureId,
        at: (Spot, u8, u16),
    ) -> Result<(), Refusal> {
        let (_, position, number, mut stand) = self.own_podium(id, at)?;
        if stand.is_empty() {
            return Err(Refusal::NotPossible);
        }
        stand.direction = match stand.direction {
            Direction::North => Direction::East,
            Direction::East => Direction::South,
            Direction::South => Direction::West,
            _ => Direction::North,
        };
        self.set_stand(position, number, stand);
        Ok(())
    }

    fn set_stand(&mut self, position: Position, number: u64, stand: Stand) {
        let place = Place::Ground(position);
        self.edit(place, number, |item| {
            stand.write(item.attributes.get_or_insert_default());
        });
        self.tell_item_changed(place, number);
    }

    /// Whether a player knows a creature well enough to show it.
    #[must_use]
    pub fn knows_for_podium(&self, id: CreatureId, kind: PodiumKind, race: u16) -> bool {
        match kind {
            PodiumKind::Renown => false,
            PodiumKind::Tenacity => self.beast_stage(id, race) >= WHOLE_BEAST,
            PodiumKind::Vigour => self.boss_stage(id, race) >= PROWESS,
        }
    }

    /// What a player may put on a podium of an outfit it asked for: only what
    /// it has, also as the other sex wears it.
    fn wearable_on_podium(&self, id: CreatureId, wanted: Outfit) -> Result<Outfit, Refusal> {
        let owns = |look| self.has_outfit(id, look, wanted.addons);
        let other = || {
            self.counterpart(wanted.look)
                .is_some_and(|it| owns(it.look))
        };
        if wanted.look != 0 && !owns(wanted.look) && !other() {
            return Err(Refusal::NotPossible);
        }
        if wanted.mount != 0 {
            let mut mounts = self.wardrobe.mounts.iter();
            let mount = mounts.find(|mount| mount.look == wanted.mount);
            if !mount.is_some_and(|mount| self.has_mount(id, mount.number)) {
                return Err(Refusal::NotPossible);
            }
        }
        let paint = |colors: [u8; 4]| colors.map(|it| it.min(crate::wardrobe::LAST_COLOR));
        Ok(Outfit {
            item: 0,
            colors: paint(wanted.colors),
            mount_colors: paint(wanted.mount_colors),
            ..wanted
        })
    }

    /// The same outfit as the other sex wears it.
    #[must_use]
    pub fn counterpart(&self, look: u16) -> Option<&Garment> {
        let outfits = &self.wardrobe.outfits;
        let own = outfits.iter().find(|outfit| outfit.look == look)?;
        // The few with two names say it in the word: nobleman, noblewoman.
        let common = |name: &str| name.replace("woman", "man");
        let name = common(&own.name);
        outfits
            .iter()
            .find(|other| other.fits != own.fits && common(&other.name) == name)
    }

    /// What follows the name of a podium: " displaying the Citizen outfit".
    pub(crate) fn describe_podium(&self, text: &mut String, look: &Look) {
        let Some(stand) = look.stand.filter(|stand| !stand.is_empty()) else {
            return;
        };
        let creature = match PodiumKind::of(look.type_id) {
            Some(PodiumKind::Renown) => {
                let named = |garments: &[Garment], look| {
                    let mut garments = garments.iter();
                    let found = garments.find(|it| it.look == look && look != 0);
                    found.map(|it| it.name.clone())
                };
                let outfit = named(&self.wardrobe.outfits, stand.outfit.look);
                let mount = named(&self.wardrobe.mounts, stand.outfit.mount);
                let _ = match (outfit, mount) {
                    (Some(outfit), Some(mount)) => {
                        write!(text, " displaying the {outfit} outfit on the {mount} mount")
                    }
                    (Some(outfit), None) => write!(text, " displaying the {outfit} outfit"),
                    (None, Some(mount)) => write!(text, " displaying the {mount} mount"),
                    (None, None) => Ok(()),
                };
                return;
            }
            Some(PodiumKind::Tenacity) => self.beast(stand.race),
            Some(PodiumKind::Vigour) => self.boss(stand.race),
            None => None,
        };
        if let Some(creature) = creature {
            let _ = write!(text, " displaying {}", podium_name(creature));
        }
    }
}
