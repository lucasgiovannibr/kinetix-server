// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Hirelings: servants who live in a lamp and work in the house of their
//! master.
//!
//! The lamp is the hireling. Everything about one is written on it, and while
//! it works the lamp is kept by the house, where nobody can reach it. There is
//! always one lamp, in one place, saved like any other item: a hireling
//! cannot be lost or be in two places.

use std::sync::Arc;

use kinetix_core::{Attribute, Attributes, Data, ItemPlace, Outfit, Position};

use crate::{
    Creature, CreatureId, GameEvent, HouseAccess, Item, ItemHandle, Player, Refusal, World,
    house::DESCRIPTION, inventory::slot, item::Place,
};

pub const HIRELING_LAMP: u16 = 29432;
/// The kind of NPC they are, which scripts define.
const KIND: &str = "hireling";
pub const MOST_HIRELINGS: usize = 10;

/// ASSUMED(15.40): the first colors are those of Canary.
const FIRST_COLORS: [u8; 4] = [97, 34, 3, 116];
const LAST_COLOR: u8 = 132;

const SMOKE: u16 = 170;
const TELEPORT: u16 = 11;

/// What hirelings learn. A player pays once and all of its own know it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Job {
    Banker,
    Trader,
    Cook,
    Steward,
}

impl Job {
    /// In the order of the numbers the client has for them.
    pub const ALL: [Self; 4] = [Self::Banker, Self::Trader, Self::Cook, Self::Steward];

    /// How scripts call it.
    #[must_use]
    pub const fn key(self) -> &'static str {
        match self {
            Self::Banker => "banker",
            Self::Trader => "trader",
            Self::Cook => "cooker",
            Self::Steward => "steward",
        }
    }

    const fn bit(self) -> u8 {
        1 << self as u8
    }
}

/// Clothes of a hireling: how scripts call them, their name in the store, and
/// how they look on a woman and on a man.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dress {
    pub key: &'static str,
    pub name: &'static str,
    looks: (u16, u16),
}

const fn dress(key: &'static str, name: &'static str, looks: (u16, u16)) -> Dress {
    Dress { key, name, looks }
}

/// The first one is of everyone. The place in this list is what is saved.
pub const DRESSES: [Dress; 10] = [
    dress("citizen", "Citizen", (1107, 1108)),
    dress("banker", "Banker Dress", (1109, 1110)),
    dress("trader", "Trader Dress", (1111, 1112)),
    dress("cooker", "Cook Dress", (1113, 1114)),
    dress("steward", "Steward Dress", (1115, 1116)),
    dress("servant", "Servant Dress", (1117, 1118)),
    dress("bonelord", "Bonelord Dress", (1123, 1124)),
    dress("dragon", "Dragon Dress", (1125, 1126)),
    dress("hydra", "Hydra Dress", (1129, 1130)),
    dress("ferumbras", "Ferumbras Dress", (1131, 1132)),
];

impl Dress {
    #[must_use]
    pub const fn look(&self, is_male: bool) -> u16 {
        if is_male { self.looks.1 } else { self.looks.0 }
    }

    /// The place in the list of the one that has a look.
    fn of_look(look: u16) -> Option<usize> {
        let mut all = DRESSES.iter();
        all.position(|it| look != 0 && (it.looks.0 == look || it.looks.1 == look))
    }
}

/// What is written on a lamp.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Hireling {
    pub name: Box<str>,
    pub is_male: bool,
    /// Which of [`DRESSES`] it wears.
    dress: usize,
    colors: [u8; 4],
    /// One bit for each [`Job`]. It is a copy of what its master has, so that
    /// guests are served when the master is not in the world.
    jobs: u8,
}

impl Hireling {
    #[must_use]
    pub fn new(name: &str, is_male: bool) -> Self {
        Self {
            name: name.into(),
            is_male,
            dress: 0,
            colors: FIRST_COLORS,
            jobs: 0,
        }
    }

    /// Dresses it as an outfit tells. What it cannot wear is not changed.
    #[must_use]
    pub fn dressed_as(mut self, look: u16, colors: [u8; 4]) -> Self {
        self.dress = Dress::of_look(look).unwrap_or(self.dress);
        self.colors = colors.map(|color| color.min(LAST_COLOR));
        self
    }

    /// What a lamp tells. Damaged parts are as those of a new one.
    #[must_use]
    pub fn read(attributes: &Attributes) -> Option<Self> {
        let name = attributes.text(Attributes::HIRELING_NAME)?;
        let is_male = attributes.get(Attributes::HIRELING_MALE) == Some(&Attribute::Flag(true));
        let mut read = Self::new(name, is_male);
        if let Some(packed) = attributes.number(Attributes::HIRELING_LOOK) {
            let (look, colors) = Attributes::unpack_hireling_look(packed);
            read = read.dressed_as(look, colors);
        }
        let jobs = attributes.number(Attributes::HIRELING_JOBS).unwrap_or(0);
        read.jobs = jobs.to_le_bytes()[0];
        Some(read)
    }

    pub fn write(&self, attributes: &mut Attributes) {
        let look = Attributes::pack_hireling_look(self.outfit().look, self.colors);
        let text = format!(
            "This mysterious lamp summons your very own personal hireling.\nThis item cannot be \
             traded.\nThis magic lamp is the home of {}.",
            self.name
        );
        attributes.set(
            Attributes::HIRELING_NAME,
            Attribute::Text(self.name.clone()),
        );
        attributes.set(Attributes::HIRELING_MALE, Attribute::Flag(self.is_male));
        attributes.set(Attributes::HIRELING_LOOK, Attribute::Number(look));
        attributes.set(
            Attributes::HIRELING_JOBS,
            Attribute::Number(self.jobs.into()),
        );
        attributes.set(DESCRIPTION, Attribute::Text(text.into()));
    }

    #[must_use]
    pub fn outfit(&self) -> Outfit {
        let dress = DRESSES.get(self.dress);
        Outfit {
            look: dress.map_or(0, |dress| dress.look(self.is_male)),
            colors: self.colors,
            ..Outfit::default()
        }
    }

    #[must_use]
    pub fn knows(&self, job: Job) -> bool {
        self.jobs & job.bit() != 0
    }
}

/// A hireling at work: its lamp, kept by the house, and the place it has
/// there. Until scripts tell what hirelings are nobody stands there.
#[derive(Debug)]
pub(crate) struct Servant {
    pub lamp: Item,
    pub place: Position,
    pub npc: Option<CreatureId>,
}

/// A hireling of a player, wherever it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct OwnHireling {
    /// The number of its lamp.
    pub number: u64,
    pub is_working: bool,
    /// Whether the lamp says who lives in it. One that came from the old
    /// server does not.
    is_told: bool,
    pub hireling: Hireling,
}

fn told(lamp: &Item) -> Option<Hireling> {
    Hireling::read(lamp.attributes()?).filter(|_| lamp.type_id == HIRELING_LAMP)
}

fn owned(data: Option<&Data>) -> u32 {
    match data {
        // Canary only tells that there is one.
        Some(Data::Flag(true)) => 1,
        Some(&Data::Whole(count)) => u32::try_from(count).unwrap_or(0),
        _ => 0,
    }
}

impl Player {
    /// Whether its hirelings know a job.
    #[must_use]
    pub fn has_job(&self, job: Job) -> bool {
        owned(self.data.get(&format!("hireling-skills.{}", job.key()))) > 0
    }

    /// How many of a dress it has, each for one hireling.
    #[must_use]
    pub fn dresses(&self, dress: &Dress) -> u32 {
        owned(self.data.get(&format!("hireling-outfits.{}", dress.key)))
    }

    fn jobs(&self) -> u8 {
        let known = Job::ALL.into_iter().filter(|&job| self.has_job(job));
        known.fold(0, |jobs, job| jobs | job.bit())
    }
}

impl World {
    pub(crate) fn store_inbox(&self, id: CreatureId) -> Option<Place> {
        let worn = self.body(id)?.get(usize::from(slot::STORE_INBOX))?;
        Some(Place::Inside(worn.as_ref()?.contents?))
    }

    fn character(&self, id: CreatureId) -> Option<u32> {
        Some(self.creature(id)?.player()?.character)
    }

    /// Every hireling of a player: first those in their lamps.
    #[must_use]
    pub fn hirelings(&self, id: CreatureId) -> Vec<OwnHireling> {
        let own = |lamp: &Item, is_working| {
            Some(OwnHireling {
                number: lamp.id,
                is_working,
                is_told: lamp.attributes()?.text(DESCRIPTION).is_some(),
                hireling: told(lamp)?,
            })
        };
        let inside = match self.store_inbox(id) {
            Some(Place::Inside(inbox)) => self.items.containers.get(inbox),
            _ => None,
        };
        let resting = inside.into_iter().flat_map(|inbox| &inbox.items);
        let resting = resting.filter_map(|lamp| own(lamp, false));
        let master = self.character(id);
        let houses = self.houses().filter(|house| {
            let owner = house.owner().map(|owner| owner.character);
            master.is_some() && owner == master
        });
        let working = houses.flat_map(|house| &house.servants);
        let mut all: Vec<_> = resting.collect();
        all.extend(working.filter_map(|it| own(&it.lamp, true)));
        all
    }

    /// The lamp of a hireling of a player that is inside of it.
    #[must_use]
    pub fn hireling_lamp(&self, id: CreatureId, number: u64) -> Option<ItemHandle> {
        let place = self.store_inbox(id)?;
        self.item(place, number)
            .filter(|lamp| told(lamp).is_some())?;
        Some(ItemHandle { number, place })
    }

    /// Gives a player a new hireling, in its lamp. Returns its number.
    ///
    /// # Errors
    /// Fails for who has as many as there can be.
    pub fn hire(&mut self, id: CreatureId, name: &str, is_male: bool) -> Result<u64, Refusal> {
        let inbox = self.store_inbox(id).ok_or(Refusal::NotPossible)?;
        if self.hirelings(id).len() >= MOST_HIRELINGS {
            return Err(Refusal::TooManyHirelings);
        }
        let mut hireling = Hireling::new(name, is_male);
        let player = self.creature(id).and_then(Creature::player);
        hireling.jobs = player.map_or(0, Player::jobs);
        let bought = i64::try_from(self.unix_time()).unwrap_or(0);
        let lamp = self
            .create_item(HIRELING_LAMP, 1)
            .ok_or(Refusal::NotPossible)?;
        let number = lamp.number;
        self.edit(lamp.place, number, |lamp| {
            let attributes = lamp.attributes.get_or_insert_default();
            hireling.write(attributes);
            attributes.set(Attributes::STORE_TIME, Attribute::Number(bought));
        });
        self.transfer_whole(lamp.place, number, inbox);
        self.note_change(Some(id));
        Ok(number)
    }

    /// Calls a hireling out of its lamp, to where its master stands.
    ///
    /// # Errors
    /// Fails outside of the own house and where there is no place for one.
    pub fn summon_hireling(&mut self, id: CreatureId, lamp: ItemHandle) -> Result<(), Refusal> {
        let from = self.whereabouts(lamp).ok_or(Refusal::NotPossible)?;
        if self.store_inbox(id) != Some(from) {
            return Err(Refusal::NotPossible);
        }
        let place = self.creature(id).map(Creature::position);
        let place = place.ok_or(Refusal::NotPossible)?;
        let house = self.house_at(place).ok_or(Refusal::HirelingOnlyInHouse)?;
        // A house of a guild is of its leader.
        let owner = house.owner().map(|owner| owner.character);
        if owner.is_none() || owner != self.character(id) {
            return Err(Refusal::HirelingInOtherHouse);
        }
        if house.door_at(place).is_some() {
            return Err(Refusal::HirelingOnDoor);
        }
        if house.servants.iter().any(|it| it.place == place) {
            return Err(Refusal::HirelingThere);
        }
        let number = house.plan.id;
        let mut hireling = self
            .item_of(lamp)
            .and_then(told)
            .ok_or(Refusal::NotPossible)?;
        let player = self.creature(id).and_then(Creature::player);
        hireling.jobs = player.map_or(0, Player::jobs);
        let mut lamp = self
            .take(from, lamp.number, 1)
            .ok_or(Refusal::NotPossible)?;
        hireling.write(lamp.attributes.get_or_insert_default());
        let npc = self.stand(&hireling, place);
        if let Some(house) = self.house_mut(number) {
            house.servants.push(Servant { lamp, place, npc });
        }
        self.note_change(Some(id));
        self.tell_effect(place, TELEPORT);
        Ok(())
    }

    /// Puts the servant of a lamp in its place.
    fn stand(&mut self, hireling: &Hireling, place: Position) -> Option<CreatureId> {
        let kind = Arc::clone(self.npc_kind(KIND)?);
        let mut npc = Creature::npc_of(kind, place);
        npc.name = Arc::from(&*hireling.name);
        npc.outfit = hireling.outfit();
        let id = self.place(npc);
        self.emit(GameEvent::Appeared {
            id,
            position: place,
        });
        self.wake(id);
        Some(id)
    }

    /// Once it is known what hirelings are, those of every house go to work.
    /// Returns how many.
    pub fn settle_hirelings(&mut self) -> usize {
        let waiting: Vec<_> = self
            .houses()
            .flat_map(|house| house.servants.iter().map(|it| (house.plan.id, it)))
            .filter(|(_, it)| it.npc.is_none())
            .filter_map(|(house, it)| Some((house, it.lamp.id, it.place, told(&it.lamp)?)))
            .collect();
        let mut settled = 0;
        for (house, number, place, hireling) in waiting {
            let npc = self.stand(&hireling, place);
            settled += usize::from(npc.is_some());
            let mut servants = self.servants_mut(house).iter_mut();
            if let Some(servant) = servants.find(|it| it.lamp.id == number) {
                servant.npc = npc;
            }
        }
        settled
    }

    fn servants_mut(&mut self, house: u32) -> &mut [Servant] {
        let house = self.house_mut(house);
        house.map_or(&mut [], |house| &mut house.servants)
    }

    /// The house where a hireling works, and what is written on its lamp.
    fn servant(&self, npc: CreatureId) -> Option<(u32, &Servant)> {
        // Most creatures are not one, and there are many houses.
        let place = self.creature(npc)?.npc()?.home;
        let house = self.house_at(place)?;
        let servant = house.servants.iter().find(|it| it.npc == Some(npc))?;
        Some((house.plan.id, servant))
    }

    /// Who a hireling is, if a creature is one.
    #[must_use]
    pub fn hireling(&self, npc: CreatureId) -> Option<Hireling> {
        told(&self.servant(npc)?.1.lamp)
    }

    /// Whether a player is the master of a hireling.
    #[must_use]
    pub fn is_master(&self, id: CreatureId, npc: CreatureId) -> bool {
        let house = self.servant(npc).and_then(|(house, _)| self.house(house));
        let owner = house.and_then(|house| house.owner());
        owner.is_some_and(|owner| self.character(id) == Some(owner.character))
    }

    /// Whether a hireling serves someone: those who may be in the house, and
    /// are there. Any other creature serves everyone.
    pub(crate) fn serves(&self, npc: CreatureId, id: CreatureId) -> bool {
        let Some((house, _)) = self.servant(npc) else {
            return true;
        };
        let place = self.creature(id).map(Creature::position);
        let here = place.and_then(|place| self.house_at(place));
        here.is_some_and(|here| {
            here.plan.id == house && self.house_access(id, here) > HouseAccess::None
        })
    }

    /// Sends a hireling back to its lamp.
    ///
    /// # Errors
    /// Fails for who is not its master.
    pub fn dismiss_hireling(&mut self, id: CreatureId, npc: CreatureId) -> Result<(), Refusal> {
        if !self.is_master(id, npc) {
            return Err(Refusal::NotMaster);
        }
        let inbox = self.store_inbox(id).ok_or(Refusal::NotPossible)?;
        let house = self.servant(npc).map(|(house, _)| house);
        let house = house.and_then(|house| self.house_mut(house));
        let house = house.ok_or(Refusal::NotPossible)?;
        let there = house.servants.iter().position(|it| it.npc == Some(npc));
        let servant = there.map(|index| house.servants.remove(index));
        let servant = servant.ok_or(Refusal::NotPossible)?;
        self.put(inbox, servant.lamp);
        self.note_change(Some(id));
        self.remove_creature(npc);
        self.tell_effect(servant.place, SMOKE);
        Ok(())
    }

    /// Takes the lamps of a house that is not of the same owner any more.
    pub(crate) fn dismiss_all(&mut self, house: u32) -> Vec<Item> {
        let house = self.house_mut(house);
        let servants = house.map(|house| std::mem::take(&mut house.servants));
        let mut lamps = Vec::new();
        for servant in servants.into_iter().flatten() {
            if let Some(npc) = servant.npc {
                self.remove_creature(npc);
            }
            lamps.push(servant.lamp);
        }
        lamps
    }

    /// Lamps that came to the inbox while their master was away go to where
    /// lamps are kept.
    pub(crate) fn collect_lamps(&mut self, id: CreatureId) {
        let (Some(from), Some(to)) = (self.inbox(id), self.store_inbox(id)) else {
            return;
        };
        let items = self.items.containers.get(from).into_iter();
        let lamps = items.flat_map(|inbox| &inbox.items);
        let lamps: Vec<_> = lamps
            .filter(|item| told(item).is_some())
            .map(|item| item.id)
            .collect();
        for lamp in lamps {
            self.transfer_whole(Place::Inside(from), lamp, to);
        }
    }

    /// Changes what is written on a lamp of a player, whether or not its
    /// hireling is out. False if there is no such lamp.
    fn rewrite(&mut self, id: CreatureId, number: u64, change: impl Fn(&mut Hireling)) -> bool {
        let Some(own) = self
            .hirelings(id)
            .into_iter()
            .find(|it| it.number == number)
        else {
            return false;
        };
        let mut hireling = own.hireling;
        change(&mut hireling);
        if !own.is_working {
            let Some(inbox) = self.store_inbox(id) else {
                return false;
            };
            self.edit(inbox, number, |lamp| {
                hireling.write(lamp.attributes.get_or_insert_default());
            });
            self.note_change(Some(id));
            return true;
        }
        let house = self.houses().find_map(|house| {
            let mut servants = house.servants.iter();
            servants.find(|it| it.lamp.id == number)?;
            Some(house.plan.id)
        });
        let Some(house) = house else {
            return false;
        };
        let mut servants = self.servants_mut(house).iter_mut();
        let Some(servant) = servants.find(|it| it.lamp.id == number) else {
            return false;
        };
        hireling.write(servant.lamp.attributes.get_or_insert_default());
        let npc = servant.npc;
        if let Some(npc) = npc
            && let Some(creature) = self.creature_mut(npc)
            && creature.outfit != hireling.outfit()
        {
            creature.outfit = hireling.outfit();
            self.emit(GameEvent::OutfitChanged { id: npc });
        }
        true
    }

    /// Whether the hireling with a number can be changed by the store, which
    /// asks for it to be in its lamp.
    fn rests(&self, id: CreatureId, number: u64) -> bool {
        self.hireling_lamp(id, number).is_some()
    }

    /// Gives another name to a hireling that is in its lamp.
    pub fn rename_hireling(&mut self, id: CreatureId, number: u64, name: &str) -> bool {
        self.rests(id, number) && self.rewrite(id, number, |it| it.name = name.into())
    }

    /// Makes a man of a woman, or the other way, of a hireling that is in its
    /// lamp. It keeps its clothes.
    pub fn change_hireling_sex(&mut self, id: CreatureId, number: u64) -> bool {
        self.rests(id, number) && self.rewrite(id, number, |it| it.is_male = !it.is_male)
    }

    /// The hirelings of a player know what it paid for, those at work too.
    pub fn teach_hirelings(&mut self, id: CreatureId) {
        let player = self.creature(id).and_then(Creature::player);
        let Some(jobs) = player.map(Player::jobs) else {
            return;
        };
        for own in self.hirelings(id) {
            if own.hireling.jobs != jobs || !own.is_told {
                self.rewrite(id, own.number, |it| it.jobs = jobs);
            }
        }
    }

    /// The clothes a hireling can wear: each one bought is for one hireling.
    #[must_use]
    pub fn hireling_looks(&self, id: CreatureId, npc: CreatureId) -> Vec<(u16, &'static str)> {
        let player = self.creature(id).and_then(Creature::player);
        let servant = self.servant(npc).map(|(_, servant)| servant);
        let hireling = servant.and_then(|servant| told(&servant.lamp));
        let (Some(player), Some(servant), Some(hireling)) = (player, servant, hireling) else {
            return Vec::new();
        };
        let mut others = self.hirelings(id);
        others.retain(|it| it.number != servant.lamp.id);
        let free = |index: usize, dress: &Dress| {
            let worn = others.iter().filter(|it| it.hireling.dress == index);
            let worn = u32::try_from(worn.count()).unwrap_or(u32::MAX);
            index == 0 || player.dresses(dress) > worn
        };
        let all = DRESSES.iter().enumerate();
        all.filter(|&(index, dress)| free(index, dress))
            .map(|(_, dress)| (dress.look(hireling.is_male), dress.name))
            .collect()
    }

    /// Shows its master the clothes of a hireling.
    ///
    /// # Errors
    /// Fails for who is not its master.
    pub fn show_hireling_looks(&mut self, id: CreatureId, npc: CreatureId) -> Result<(), Refusal> {
        if !self.is_master(id, npc) {
            return Err(Refusal::NotMaster);
        }
        self.emit(GameEvent::HirelingLooksShown { id, npc });
        Ok(())
    }

    /// Changes the clothes of a hireling.
    ///
    /// # Errors
    /// Fails for who is not its master or is far from it, and for clothes it
    /// cannot wear.
    pub fn dress_hireling(
        &mut self,
        id: CreatureId,
        npc: CreatureId,
        wanted: Outfit,
    ) -> Result<(), Refusal> {
        if !self.is_master(id, npc) {
            return Err(Refusal::NotMaster);
        }
        let looks = self.hireling_looks(id, npc);
        let is_free = looks.iter().any(|&(look, _)| look == wanted.look);
        if !is_free || !self.is_near_enough_to_talk(npc, id) {
            return Err(Refusal::NotPossible);
        }
        let number = self.servant(npc).map(|(_, servant)| servant.lamp.id);
        let number = number.ok_or(Refusal::NotPossible)?;
        self.rewrite(id, number, |it| {
            *it = it.clone().dressed_as(wanted.look, wanted.colors);
        });
        Ok(())
    }

    fn tell_effect(&mut self, position: Position, effect: u16) {
        self.emit(GameEvent::Effect {
            position,
            effect,
            only: None,
        });
    }
}

/// How the lamp of someone at work is saved.
pub(crate) fn saved(servant: &Servant) -> (ItemPlace, &Item) {
    (ItemPlace::Tile(servant.place), &servant.lamp)
}
