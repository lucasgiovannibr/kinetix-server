// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Prey: monsters a player chose to be better at hunting for a while.

use crate::{Creature, CreatureId, GameEvent, MessageKind, Refusal, World};

pub const PREYS: usize = 3;
/// Monsters to choose from.
const CHOICES: usize = 9;
/// Seconds of hunting that a bonus lasts.
pub const LASTS: u16 = 2 * 60 * 60;
const FREE_LIST_EVERY: u64 = 20 * 60 * 60;
/// ASSUMED(15.40): CipSoft only told of 200 (tibia.com, news 5264); the wiki of
/// the official game has the patch of 17 December 2019 that lowered it.
const LIST_PRICE_PER_LEVEL: u32 = 150;
/// Cards for another bonus and for choosing any monster.
pub const BONUS_CARDS: u8 = 1;
pub const ANY_CARDS: u8 = 5;
/// The most cards a player gets to have, by the official manual.
pub const MOST_CARDS: u32 = 52;
const MOST_STARS: u8 = 10;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreyBonus {
    Damage,
    Defense,
    Experience,
    Loot,
}

impl PreyBonus {
    pub const ALL: [Self; 4] = [Self::Damage, Self::Defense, Self::Experience, Self::Loot];

    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL.get(usize::from(number)).copied()
    }

    /// How much more, in a hundred.
    #[must_use]
    pub fn percent(self, stars: u8) -> u16 {
        let stars = u16::from(stars);
        match self {
            Self::Damage => 2 * stars + 5,
            Self::Defense => 2 * stars + 10,
            Self::Experience | Self::Loot => 3 * stars + 10,
        }
    }
}

/// What to do when the time is over.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PreyRenewal {
    #[default]
    None,
    /// Another bonus for the same monster.
    NewBonus,
    /// The same bonus for the same monster.
    Same,
}

impl PreyRenewal {
    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        [Self::None, Self::NewBonus, Self::Same]
            .into_iter()
            .find(|it| *it as u8 == number)
    }

    fn cards(self) -> u8 {
        match self {
            Self::None => 0,
            Self::NewBonus => BONUS_CARDS,
            Self::Same => ANY_CARDS,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Prey {
    /// The monster hunted; zero for none.
    pub race: u16,
    /// The bonus and its stars.
    pub bonus: Option<(PreyBonus, u8)>,
    /// How much hunting it still lasts.
    pub seconds: u16,
    pub choices: Vec<u16>,
    /// Paid to choose any monster.
    pub any: bool,
    pub renewal: PreyRenewal,
    /// Unix time from which another list costs nothing.
    pub free_at: u64,
}

impl Prey {
    #[must_use]
    pub fn is_active(&self) -> bool {
        self.race != 0 && self.seconds > 0
    }
}

/// What a player does with one of its preys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PreyOrder {
    NewList,
    NewBonus,
    Choose(u8),
    PayForAny,
    ChooseAny(u16),
    Renew(PreyRenewal),
}

/// Preys and what they are paid with.
#[derive(Debug, Default)]
pub struct Preys {
    pub slots: [Prey; PREYS],
    pub cards: u32,
    /// Whether the second and the third were bought.
    pub bought: [bool; PREYS - 1],
}

impl World {
    fn preys_mut(&mut self, id: CreatureId) -> Option<&mut Preys> {
        let player = self.creatures.get_mut(id)?.player_mut()?;
        Some(&mut player.preys)
    }

    fn prey_mut(&mut self, id: CreatureId, slot: usize) -> Option<&mut Prey> {
        self.preys_mut(id)?.slots.get_mut(slot)
    }

    #[must_use]
    pub fn is_prey_open(&self, id: CreatureId, slot: usize) -> bool {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return false;
        };
        let bought = |slot| player.preys.bought.get(slot).is_some_and(|&it| it);
        match slot.checked_sub(1) {
            None => true,
            Some(0) => player.is_premium(self.unix_time()) || bought(0),
            Some(other) => bought(other),
        }
    }

    /// The prey that buying one opens: who has no premium time buys the
    /// second and then the third.
    #[must_use]
    pub fn prey_for_sale(&self, id: CreatureId) -> Option<usize> {
        (1..PREYS).find(|&slot| !self.is_prey_open(id, slot))
    }

    /// How much a player has of a bonus against a race, in a hundred.
    #[must_use]
    pub fn prey_bonus(&self, id: CreatureId, race: u16, wanted: PreyBonus) -> u16 {
        let player = self.creature(id).and_then(Creature::player);
        let preys = player.filter(|_| race != 0).map(|player| &player.preys);
        let found = preys
            .into_iter()
            .flat_map(|preys| preys.slots.iter().enumerate());
        let mut found = found.filter(|(_, prey)| prey.is_active() && prey.race == race);
        let bonus =
            found.find_map(|(slot, prey)| prey.bonus.filter(|_| self.is_prey_open(id, slot)));
        match bonus {
            Some((kind, stars)) if kind == wanted => kind.percent(stars),
            _ => 0,
        }
    }

    /// The race of the bestiary of a wild monster.
    pub(crate) fn race_of(&self, id: CreatureId) -> u16 {
        let creature = self.creature(id).filter(|it| it.master.is_none());
        let beast = creature.and_then(Creature::monster);
        beast
            .and_then(|monster| monster.kind.beast.as_deref())
            .map_or(0, |beast| beast.race)
    }

    /// Damage from one creature to another with what preys change, in a
    /// hundred of what it was.
    pub(crate) fn prey_damage(&self, by: CreatureId, target: CreatureId) -> u32 {
        let more = self.prey_bonus(by, self.race_of(target), PreyBonus::Damage);
        let less = self.prey_bonus(target, self.race_of(by), PreyBonus::Defense);
        (100 + u32::from(more)).saturating_sub(less.into())
    }

    /// Gold for another list.
    #[must_use]
    pub fn prey_list_price(&self, id: CreatureId) -> u32 {
        let level = self.level_of(id).map_or(1, |(level, _)| level);
        level.saturating_mul(LIST_PRICE_PER_LEVEL)
    }

    pub fn add_prey_cards(&mut self, id: CreatureId, amount: u32) {
        if let Some(preys) = self.preys_mut(id) {
            // Who has more from before keeps them.
            let most = preys.cards.max(MOST_CARDS);
            preys.cards = preys.cards.saturating_add(amount).min(most);
            self.tell_once(GameEvent::PreysChanged { id });
        }
    }

    /// Opens for good the next prey that is closed.
    pub fn buy_prey(&mut self, id: CreatureId) {
        let Some(slot) = self.prey_for_sale(id) else {
            return;
        };
        let place = self
            .preys_mut(id)
            .and_then(|preys| preys.bought.get_mut(slot - 1));
        if let Some(bought) = place {
            *bought = true;
            self.fill_preys(id);
            self.tell_once(GameEvent::PreysChanged { id });
        }
    }

    /// Gives a list to each open prey that never had one. The next ones are
    /// asked for.
    pub fn fill_preys(&mut self, id: CreatureId) {
        for slot in 0..PREYS {
            let empty = self.prey_mut(id, slot).is_some_and(|prey| {
                let has = prey.is_active() || prey.any || !prey.choices.is_empty();
                !has && prey.free_at == 0
            });
            if empty && self.is_prey_open(id, slot) {
                self.list_prey(id, slot);
            }
        }
    }

    fn spend_cards(&mut self, id: CreatureId, cards: u8) -> Result<(), Refusal> {
        let preys = self.preys_mut(id).ok_or(Refusal::Impossible)?;
        let left = preys.cards.checked_sub(cards.into());
        preys.cards = left.ok_or(Refusal::NotEnoughPreyCards)?;
        Ok(())
    }

    /// Draws monsters to choose from: the stronger the player, the harder
    /// they are.
    fn list_prey(&mut self, id: CreatureId, slot: usize) {
        let level = self.level_of(id).map_or(1, |(level, _)| level);
        // How many of up to one star, two, three and more.
        let wanted = match level {
            0..100 => [3, 3, 2, 1],
            100..300 => [1, 3, 3, 2],
            300..500 => [1, 2, 3, 3],
            _ => [1, 1, 3, 4],
        };
        let mut taken: Vec<u16> = Vec::new();
        if let Some(preys) = self.preys_mut(id) {
            for prey in &preys.slots {
                taken.push(prey.race);
                taken.extend(&prey.choices);
            }
        }
        let mut stars: [Vec<u16>; 4] = Default::default();
        for (beast, kind) in self.beasts() {
            let place = usize::from(beast.stars.clamp(1, 4)) - 1;
            if kind.preyable
                && kind.experience > 0
                && !taken.contains(&beast.race)
                && let Some(list) = stars.get_mut(place)
            {
                list.push(beast.race);
            }
        }
        let mut choices = Vec::with_capacity(CHOICES);
        let mut others = Vec::new();
        for (mut races, count) in stars.into_iter().zip(wanted) {
            self.chance.shuffle(&mut races);
            others.extend(races.split_off(races.len().min(count)));
            choices.extend(races);
        }
        // Few monsters of some kind are made up for with any others.
        self.chance.shuffle(&mut others);
        choices.extend(
            others
                .into_iter()
                .take(CHOICES - choices.len().min(CHOICES)),
        );
        if let Some(prey) = self.prey_mut(id, slot) {
            prey.choices = choices;
        }
    }

    /// Another bonus: never the same kind once it is the best, and always
    /// with more stars.
    fn draw_bonus(&mut self, id: CreatureId, slot: usize) {
        let old = self.prey_mut(id, slot).and_then(|prey| prey.bonus);
        let (kind, stars) = old.map_or((None, 1), |(kind, stars)| (Some(kind), stars));
        let mut kinds = PreyBonus::ALL.to_vec();
        kinds.retain(|&it| stars < MOST_STARS || Some(it) != kind);
        let kind = self.chance.pick(&kinds).copied();
        let least = u32::from(stars + 1).min(MOST_STARS.into());
        let stars = self.chance.between(least, MOST_STARS.into());
        let stars = u8::try_from(stars).unwrap_or(MOST_STARS);
        if let Some(prey) = self.prey_mut(id, slot) {
            prey.bonus = kind.map(|kind| (kind, stars));
        }
    }

    fn hunt_prey(&mut self, id: CreatureId, slot: usize, race: u16) -> Result<(), Refusal> {
        let kind = self.beast(race).ok_or(Refusal::Impossible)?;
        if !kind.preyable {
            return Err(Refusal::Impossible);
        }
        let preys = self.preys_mut(id).ok_or(Refusal::Impossible)?;
        let mut others = preys.slots.iter().filter(|prey| prey.is_active());
        if others.any(|prey| prey.race == race) {
            return Err(Refusal::PreyTaken);
        }
        if self
            .prey_mut(id, slot)
            .is_some_and(|prey| prey.bonus.is_none())
        {
            self.draw_bonus(id, slot);
        }
        if let Some(prey) = self.prey_mut(id, slot) {
            prey.race = race;
            prey.seconds = LASTS;
            prey.any = false;
            prey.choices.clear();
        }
        Ok(())
    }

    /// Does what a player asked about a prey, or tells why not.
    pub fn order_prey(&mut self, id: CreatureId, slot: u8, order: PreyOrder) {
        if let Err(reason) = self.try_prey(id, slot.into(), order) {
            self.refuse(id, reason);
        }
        // Even when nothing changed, since the client waits for an answer.
        self.tell_once(GameEvent::PreysChanged { id });
    }

    fn try_prey(&mut self, id: CreatureId, slot: usize, order: PreyOrder) -> Result<(), Refusal> {
        if !self.is_prey_open(id, slot) {
            return Err(Refusal::PreyLocked);
        }
        // Only who has a vocation left the island where all begin.
        if self
            .creature(id)
            .and_then(Creature::player)
            .is_none_or(|it| it.vocation == 0)
        {
            return Err(Refusal::NoPreyYet);
        }
        let unix = self.unix_time();
        let prey = self.prey_mut(id, slot).ok_or(Refusal::Impossible)?;
        let active = prey.is_active();
        match order {
            PreyOrder::NewList => {
                if prey.free_at <= unix {
                    prey.free_at = unix + FREE_LIST_EVERY;
                } else {
                    self.pay(id, self.prey_list_price(id).into(), true)?;
                }
                if let Some(prey) = self.prey_mut(id, slot) {
                    prey.race = 0;
                    prey.seconds = 0;
                    prey.any = false;
                }
                self.list_prey(id, slot);
            }
            PreyOrder::NewBonus => {
                if !active {
                    return Err(Refusal::Impossible);
                }
                self.spend_cards(id, BONUS_CARDS)?;
                self.draw_bonus(id, slot);
                if let Some(prey) = self.prey_mut(id, slot) {
                    prey.seconds = LASTS;
                }
            }
            PreyOrder::Choose(index) => {
                let race = prey.choices.get(usize::from(index)).copied();
                let race = race.filter(|_| !active && !prey.any);
                self.hunt_prey(id, slot, race.ok_or(Refusal::Impossible)?)?;
            }
            PreyOrder::PayForAny => {
                if prey.any {
                    return Err(Refusal::Impossible);
                }
                self.spend_cards(id, ANY_CARDS)?;
                if let Some(prey) = self.prey_mut(id, slot) {
                    prey.any = true;
                    prey.race = 0;
                    prey.seconds = 0;
                }
            }
            PreyOrder::ChooseAny(race) => {
                if active || !prey.any {
                    return Err(Refusal::Impossible);
                }
                self.hunt_prey(id, slot, race)?;
            }
            PreyOrder::Renew(renewal) => {
                let cards = self.preys_mut(id).map_or(0, |preys| preys.cards);
                if cards < renewal.cards().into() {
                    return Err(Refusal::NotEnoughPreyCards);
                }
                if let Some(prey) = self.prey_mut(id, slot) {
                    prey.renewal = renewal;
                }
            }
        }
        Ok(())
    }

    /// Takes time that a player hunted from its preys.
    pub(crate) fn pass_prey_time(&mut self, id: CreatureId, seconds: u16) {
        for slot in 0..PREYS {
            if !self.is_prey_open(id, slot) {
                continue;
            }
            let Some(prey) = self.prey_mut(id, slot).filter(|prey| prey.is_active()) else {
                continue;
            };
            prey.seconds = prey.seconds.saturating_sub(seconds);
            let left = prey.seconds;
            if left > 0 {
                let slot = u8::try_from(slot).unwrap_or(0);
                self.emit(GameEvent::PreyTime {
                    id,
                    slot,
                    seconds: left,
                });
                continue;
            }
            self.end_prey(id, slot);
            self.tell_once(GameEvent::PreysChanged { id });
        }
    }

    fn end_prey(&mut self, id: CreatureId, slot: usize) {
        let renewal = self
            .prey_mut(id, slot)
            .map_or(PreyRenewal::None, |prey| prey.renewal);
        let text = if renewal == PreyRenewal::None {
            "Your prey bonus has expired."
        } else if self.spend_cards(id, renewal.cards()).is_ok() {
            if renewal == PreyRenewal::NewBonus {
                self.draw_bonus(id, slot);
            }
            if let Some(prey) = self.prey_mut(id, slot) {
                prey.seconds = LASTS;
            }
            "Your prey bonus was renewed."
        } else {
            "You do not have enough prey wildcards to renew your prey bonus."
        };
        self.tell(id, MessageKind::Status, text);
        let over = self.prey_mut(id, slot).filter(|prey| prey.seconds == 0);
        if let Some(prey) = over {
            prey.race = 0;
            prey.bonus = None;
            prey.renewal = PreyRenewal::None;
            // By the official manual another list is needed now. It was used,
            // so it is not given one again as a new prey is.
            prey.choices.clear();
            prey.free_at = prey.free_at.max(1);
        }
    }
}
