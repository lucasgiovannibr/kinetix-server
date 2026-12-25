// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The wheel of destiny: promotion points spent on slices, and gems that go
//! into its vessels.

mod board;
mod fight;
pub(crate) mod gems;
mod powers;

use kinetix_core::Data;

pub use board::{Domain, Points, SLICES};
pub(crate) use fight::Fervor;
pub use gems::{
    BASIC_MODS, Gem, LAST_GRADE, MOST_GEMS, Quality, SUPREME_MODS, VESSELS, basic_mods,
    supreme_mods,
};
pub use powers::{Boost, Path, Powers};

use crate::{
    Creature, CreatureId, GameEvent, MessageKind, Refusal, Vocation, World, spell::SpellRules,
};

/// Level from which on each one gives a point.
const FIRST_LEVEL: u32 = 50;
/// Items that teach more points once, and how many.
pub const SCROLLS: [(u16, &str, u8); 5] = [
    (43_946, "abridged", 3),
    (43_947, "basic", 5),
    (43_948, "revised", 9),
    (43_949, "extended", 13),
    (43_950, "advanced", 20),
];
/// Where the shops of the task board keep how many points were bought with
/// hunting task points and with those of elite bounties.
const TASK_SHOP: &str = "task-board.wheel.multiplier";
const ELITE_SHOP: &str = "task-board.elite-wheel.multiplier";
/// Points for monks who saw all the shrines.
const SHRINE_POINTS: u16 = 10;

/// What a character did with its wheel, and what it does for it now.
#[derive(Clone, Debug)]
pub struct Wheel {
    pub points: Points,
    pub gems: Vec<Gem>,
    pub basic_grades: [u8; BASIC_MODS],
    pub supreme_grades: [u8; SUPREME_MODS],
    /// One bit for each of [`SCROLLS`] already read.
    pub scrolls: u8,
    /// Whether it got the gems everyone begins with.
    pub began: bool,
    /// Seconds of fighting until the gift of life works again.
    pub gift_left: u32,
    /// Everything above added up. Empty while the wheel does not work.
    powers: Powers,
    /// Another mod paid for, until it is taken or something else is done.
    offer: Option<Offer>,
    moment: fight::Moment,
}

impl Default for Wheel {
    fn default() -> Self {
        Self {
            points: [0; SLICES],
            gems: Vec::new(),
            basic_grades: [0; BASIC_MODS],
            supreme_grades: [0; SUPREME_MODS],
            scrolls: 0,
            began: false,
            gift_left: 0,
            powers: Powers::default(),
            offer: None,
            moment: fight::Moment::default(),
        }
    }
}

#[derive(Clone, Copy, Debug)]
struct Offer {
    gem: u16,
    place: usize,
    number: u8,
}

/// What a player does with gems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GemOrder {
    Reveal(Quality),
    Dismantle(u16),
    /// Locks a gem, or unlocks it.
    Lock(u16),
    /// Pays for another mod in a place of a gem.
    Reshape {
        gem: u16,
        place: u8,
    },
    /// Takes the mod that was offered.
    Accept {
        gem: u16,
        place: u8,
    },
    /// Makes a mod better on all the gems that have it.
    Improve {
        supreme: bool,
        number: u8,
    },
}

/// A spell with words, as scripts describe it.
#[derive(Clone, Debug, Default)]
pub struct SpellFacts {
    pub rules: SpellRules,
    /// Who may learn it.
    pub vocations: Vec<u8>,
    /// The value that tells it was learned, when that is needed.
    pub lesson: Option<Box<str>>,
}

/// How a spell of someone differs from what everyone gets, as the client
/// shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpellChange {
    pub spell: u16,
    /// 0 mana, 1 wait, 2 and 3 the waits of its groups.
    pub kind: u8,
    pub by: i32,
}

type Answer<T = ()> = Result<T, Refusal>;

impl Wheel {
    #[must_use]
    pub fn powers(&self) -> &Powers {
        &self.powers
    }

    fn grade(&self, number: u8, supreme: bool) -> u8 {
        let grades: &[u8] = if supreme {
            &self.supreme_grades
        } else {
            &self.basic_grades
        };
        grades.get(usize::from(number)).copied().unwrap_or(0)
    }

    fn gem(&self, number: u16) -> Answer<&Gem> {
        let mut gems = self.gems.iter();
        gems.find(|gem| gem.number == number)
            .ok_or(Refusal::NotPossible)
    }

    fn gem_mut(&mut self, number: u16) -> Answer<&mut Gem> {
        let mut gems = self.gems.iter_mut();
        gems.find(|gem| gem.number == number)
            .ok_or(Refusal::NotPossible)
    }

    /// A number no gem has. Those of gems that are gone come back only after
    /// all the others.
    fn free_number(&self) -> u16 {
        let last = self.gems.last().map_or(0, |gem| gem.number);
        let taken = |number| self.gems.iter().any(|gem| gem.number == number);
        let next = (last..=u16::MAX).skip(1).chain(1..=last);
        next.into_iter()
            .find(|&number| !taken(number))
            .unwrap_or_default()
    }

    /// Undoes what could not have been done here, in a wheel that was loaded.
    /// Points taken back can be spent again.
    pub fn check_loaded(&mut self) {
        if !board::is_valid(&self.points) {
            self.points = [0; SLICES];
        }
        let mut taken = [false; 8];
        for gem in &mut self.gems {
            let vessel = gem.vessel.map(usize::from);
            let fits = vessel.and_then(|it| VESSELS.get(it)) == Some(&gem.quality);
            let free = vessel.and_then(|it| taken.get_mut(it));
            if !fits || free.is_none_or(|it| std::mem::replace(it, true)) {
                gem.vessel = None;
            }
        }
        for grade in self.basic_grades.iter_mut().chain(&mut self.supreme_grades) {
            *grade = (*grade).min(LAST_GRADE);
        }
    }

    /// The gem in each vessel.
    #[must_use]
    pub fn vessels(&self) -> [Option<u16>; 8] {
        let mut vessels = [None; 8];
        for gem in &self.gems {
            if let Some(vessel) = gem.vessel.and_then(|it| vessels.get_mut(usize::from(it))) {
                *vessel = Some(gem.number);
            }
        }
        vessels
    }

    /// Points that come with mods of the last grade.
    #[must_use]
    pub fn mod_points(&self) -> u16 {
        let grades = self.basic_grades.iter().chain(&self.supreme_grades);
        let done = grades.filter(|&&grade| grade >= LAST_GRADE).count();
        u16::try_from(done).unwrap_or(u16::MAX)
    }
}

impl World {
    pub fn wheel(&self, id: CreatureId) -> Option<&Wheel> {
        Some(&self.creature(id)?.player()?.wheel)
    }

    fn wheel_mut(&mut self, id: CreatureId) -> Option<&mut Wheel> {
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut)?;
        Some(&mut player.wheel)
    }

    /// What the wheel of a creature gives it now.
    pub(crate) fn powers(&self, id: CreatureId) -> Option<&Powers> {
        let powers = &self.wheel(id)?.powers;
        powers.path.is_some().then_some(powers)
    }

    /// The wheel of a player, if it may use one.
    #[must_use]
    pub fn wheel_path(&self, id: CreatureId) -> Option<Path> {
        let player = self.creature(id)?.player()?;
        let ready = player.level > FIRST_LEVEL
            && Vocation::get(player.vocation).promoted
            && self.is_premium(id);
        Path::of(player.vocation).filter(|_| ready)
    }

    /// Points from the level, and those from elsewhere but not from mods.
    #[must_use]
    pub fn wheel_points(&self, id: CreatureId) -> (u16, u16) {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return (0, 0);
        };
        let level = player.level.saturating_sub(FIRST_LEVEL);
        if level == 0 {
            return (0, 0);
        }
        let read = (0..).zip(SCROLLS);
        let read = read.filter(|(place, _)| player.wheel.scrolls >> place & 1 == 1);
        let mut extra: u16 = read.map(|(_, (_, _, points))| u16::from(points)).sum();
        extra = extra.saturating_add(self.bought_points(id));
        extra = extra.saturating_add(self.shop_points(player, ELITE_SHOP));
        if self.saw_shrines(id) {
            extra = extra.saturating_add(SHRINE_POINTS);
        }
        (u16::try_from(level).unwrap_or(u16::MAX), extra)
    }

    /// Points bought in the shop of hunting tasks.
    #[must_use]
    pub fn bought_points(&self, id: CreatureId) -> u16 {
        let player = self.creature(id).and_then(Creature::player);
        player.map_or(0, |player| self.shop_points(player, TASK_SHOP))
    }

    fn shop_points(&self, player: &crate::Player, shop: &str) -> u16 {
        const MOST: i64 = 50;
        // What is kept is the number of the next one to buy.
        let bought = match player.data.get(shop) {
            Some(Data::Whole(next)) => next.saturating_sub(1).clamp(0, MOST),
            _ => 0,
        };
        u16::try_from(bought).unwrap_or(0)
    }

    /// Tells which value scripts keep about the shrines of monks, and from
    /// when on all were seen.
    pub fn set_shrines(&mut self, name: &str, all: i64) {
        self.shrines = Some((name.into(), all));
    }

    #[must_use]
    pub fn saw_shrines(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        let (Some(player), Some((name, all))) = (player, &self.shrines) else {
            return false;
        };
        let seen = match player.data.get(name) {
            Some(Data::Whole(seen)) => *seen,
            _ => 0,
        };
        self.is_monk(id) && seen >= *all
    }

    /// Reads a scroll that teaches more points. False if it was read before.
    pub fn read_scroll(&mut self, id: CreatureId, name: &str) -> bool {
        let place = SCROLLS.iter().position(|(_, known, _)| *known == name);
        let (Some(place), Some(_)) = (place, self.wheel_path(id)) else {
            return false;
        };
        let Some(wheel) = self.wheel_mut(id) else {
            return false;
        };
        let bit = 1 << place;
        let new = wheel.scrolls & bit == 0;
        wheel.scrolls |= bit;
        new
    }

    /// Shows the wheel to its owner, who gets some gems the first time.
    pub fn open_wheel(&mut self, id: CreatureId) {
        const FIRST_GEMS: [(Quality, usize); 2] = [(Quality::Lesser, 4), (Quality::Regular, 4)];
        if let Some(path) = self.wheel_path(id)
            && self.wheel(id).is_some_and(|wheel| !wheel.began)
        {
            for (quality, count) in FIRST_GEMS {
                for _ in 0..count {
                    self.add_gem(id, path, quality);
                }
            }
            if let Some(wheel) = self.wheel_mut(id) {
                wheel.began = true;
            }
        }
        self.emit(GameEvent::WheelShown { id });
    }

    /// Whether points may be taken from slices here, or else only added.
    #[must_use]
    pub fn may_undo_wheel(&self, id: CreatureId) -> bool {
        self.creature(id)
            .is_some_and(|it| self.is_safe_zone(it.position))
    }

    /// Puts the points and gems as asked, all of it or nothing.
    pub fn apply_wheel(&mut self, id: CreatureId, points: &Points, vessels: [Option<u16>; 8]) {
        let result = self.check_wheel(id, points, vessels);
        match result {
            Err(reason) => self.refuse(id, reason),
            Ok(()) => {
                if let Some(wheel) = self.wheel_mut(id) {
                    wheel.points = *points;
                    for gem in &mut wheel.gems {
                        let vessel = vessels.iter().position(|it| *it == Some(gem.number));
                        gem.vessel = vessel.and_then(|vessel| u8::try_from(vessel).ok());
                    }
                }
                self.refresh_wheel(id);
            }
        }
        // Also when refused, for the client shows what was asked.
        self.emit(GameEvent::WheelShown { id });
    }

    fn check_wheel(
        &self,
        id: CreatureId,
        points: &Points,
        vessels: [Option<u16>; 8],
    ) -> Answer<()> {
        self.wheel_path(id).ok_or(Refusal::NotPossible)?;
        let wheel = self.wheel(id).ok_or(Refusal::NotPossible)?;
        let (own, extra) = self.wheel_points(id);
        let most = u32::from(own) + u32::from(extra) + u32::from(wheel.mod_points());
        if !board::is_valid(points) || board::total(points) > most {
            return Err(Refusal::NotPossible);
        }
        for (place, (vessel, quality)) in vessels.iter().zip(VESSELS).enumerate() {
            let Some(number) = *vessel else { continue };
            let twice = vessels.iter().skip(place + 1).any(|it| *it == *vessel);
            if twice || wheel.gem(number)?.quality != quality {
                return Err(Refusal::NotPossible);
            }
        }
        let takes = wheel.points.iter().zip(points).any(|(old, new)| new < old);
        // ASSUMED(15.40): a gem may be put in an empty vessel anywhere, as
        // points can be added.
        let mut gems = wheel.vessels().into_iter().zip(vessels);
        let moves = gems.any(|(old, new)| old.is_some() && old != new);
        if (takes || moves) && !self.may_undo_wheel(id) {
            return Err(Refusal::OnlyInProtectionZone);
        }
        Ok(())
    }

    /// Adds up again what the wheel gives, after anything it depends on
    /// changed.
    pub(crate) fn refresh_wheel(&mut self, id: CreatureId) {
        let path = self.wheel_path(id);
        let Some(wheel) = self.wheel_mut(id) else {
            return;
        };
        let powers = path.map_or_else(Powers::default, |path| Powers::of(path, wheel));
        // ASSUMED(15.40): who falls below the level its points came from keeps
        // them where they are, but cannot add more.
        if powers == wheel.powers {
            return;
        }
        wheel.powers = powers;
        self.refresh_limits(id);
        self.tell_once(GameEvent::SkillsChanged { id });
        self.show_mantra(id);
        self.tell_once(GameEvent::SpellsAltered { id });
        self.tell_once(GameEvent::GiftChanged { id });
    }

    /// Does what a player asks at the workshops of gems.
    pub fn use_gems(&mut self, id: CreatureId, order: GemOrder) {
        const PAUSE: u64 = 250;
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if now < player.may_deal_at {
            return self.refuse(id, Refusal::Exhausted);
        }
        player.may_deal_at = now + PAUSE;
        // What the other one was shown must not change under its eyes.
        if player.barter.is_some() {
            return self.refuse(id, Refusal::NotPossible);
        }
        // An offer is only good until something else is done.
        let offer = player.wheel.offer.take();
        let result = match self.wheel_path(id) {
            None => Err(Refusal::NotPossible),
            Some(_) if !self.may_undo_wheel(id) => Err(Refusal::OnlyInProtectionZone),
            Some(path) => match order {
                GemOrder::Reveal(quality) => self.reveal(id, path, quality),
                GemOrder::Dismantle(gem) => self.dismantle(id, gem),
                GemOrder::Lock(gem) => self.lock_gem(id, gem),
                GemOrder::Reshape { gem, place } => self.reshape(id, path, gem, place),
                GemOrder::Accept { gem, place } => self.accept_mod(id, offer, gem, place),
                GemOrder::Improve { supreme, number } => {
                    self.improve_mod(id, path, supreme, number)
                }
            },
        };
        if let Err(reason) = result {
            self.refuse(id, reason);
        }
        self.emit(GameEvent::WheelShown { id });
    }

    fn charge_gems(&mut self, id: CreatureId, price: (u64, u16, u16)) -> Answer {
        let (gold, part, count) = price;
        self.pay_with_parts(id, &[(part, count)], gold)
            .map_err(|text| {
                self.tell(id, MessageKind::Failure, text);
                Refusal::NotPossible
            })
    }

    fn reveal(&mut self, id: CreatureId, path: Path, quality: Quality) -> Answer {
        if self
            .wheel(id)
            .is_none_or(|wheel| wheel.gems.len() >= MOST_GEMS)
        {
            return Err(Refusal::NotPossible);
        }
        let [lesser, regular, greater] = gems::unrevealed(path);
        let raw = match quality {
            Quality::Lesser => lesser,
            Quality::Regular => regular,
            Quality::Greater => greater,
        };
        self.charge_gems(id, (quality.price(), raw, 1))?;
        if let Some(gem) = self.add_gem(id, path, quality) {
            self.emit(GameEvent::GemRevealed { id, gem });
        }
        Ok(())
    }

    /// Draws the mods of a new gem.
    fn add_gem(&mut self, id: CreatureId, path: Path, quality: Quality) -> Option<u16> {
        let first = self.draw_mod(path, 0, &[])?;
        let mut mods = [first, 0, 0];
        if quality > Quality::Lesser {
            mods[1] = self.draw_mod(path, 1, &[first])?;
        }
        if quality > Quality::Regular {
            mods[2] = self.draw_mod(path, 2, &[])?;
        }
        let wheel = self.wheel_mut(id)?;
        let number = wheel.free_number();
        wheel.gems.push(Gem {
            number,
            quality,
            mods,
            locked: false,
            vessel: None,
        });
        Some(number)
    }

    /// A mod for a place of a gem, other than some.
    fn draw_mod(&mut self, path: Path, place: usize, but: &[u8]) -> Option<u8> {
        let mut possible: Vec<u8> = match place {
            0 => gems::FIRST_MODS.to_vec(),
            1 => gems::SECOND_MODS.to_vec(),
            _ => supreme_mods(path).collect(),
        };
        possible.retain(|it| !but.contains(it));
        self.chance.pick(&possible).copied()
    }

    fn dismantle(&mut self, id: CreatureId, number: u16) -> Answer {
        let gem = *self.wheel(id).ok_or(Refusal::NotPossible)?.gem(number)?;
        if gem.locked || gem.vessel.is_some() {
            return Err(Refusal::NotPossible);
        }
        let (fragment, count) = match gem.quality {
            Quality::Lesser => (gems::LESSER_FRAGMENT, self.chance.between(1, 5)),
            Quality::Regular => (gems::LESSER_FRAGMENT, self.chance.between(2, 10)),
            Quality::Greater => (gems::GREATER_FRAGMENT, self.chance.between(1, 5)),
        };
        // Nothing is lost when there is no room for what it gives.
        self.give(id, fragment, count)?;
        if let Some(wheel) = self.wheel_mut(id) {
            wheel.gems.retain(|gem| gem.number != number);
        }
        Ok(())
    }

    fn lock_gem(&mut self, id: CreatureId, number: u16) -> Answer {
        let wheel = self.wheel_mut(id).ok_or(Refusal::NotPossible)?;
        let gem = wheel.gem_mut(number)?;
        gem.locked = !gem.locked;
        Ok(())
    }

    fn reshape(&mut self, id: CreatureId, path: Path, number: u16, place: u8) -> Answer {
        let gem = *self.wheel(id).ok_or(Refusal::NotPossible)?.gem(number)?;
        let place = usize::from(place);
        let price = gems::RESHAPES.get(place).copied();
        let price = price.filter(|_| !gem.locked && place < gem.quality.mods());
        let price = price.ok_or(Refusal::NotPossible)?;
        // Basic mods are not repeated in a gem, nor is the one it had.
        let (basic, supreme) = gem.mods.split_at(2);
        let but = if place < 2 { basic } else { supreme };
        let drawn = self
            .draw_mod(path, place, but)
            .ok_or(Refusal::NotPossible)?;
        self.charge_gems(id, price)?;
        if let Some(wheel) = self.wheel_mut(id) {
            wheel.offer = Some(Offer {
                gem: number,
                place,
                number: drawn,
            });
        }
        let mut offered = gem;
        offered.set_mod(place, drawn);
        self.emit(GameEvent::GemOffered { id, gem: offered });
        Ok(())
    }

    fn accept_mod(
        &mut self,
        id: CreatureId,
        offer: Option<Offer>,
        number: u16,
        place: u8,
    ) -> Answer {
        let offer = offer
            .filter(|it| it.gem == number && it.place == usize::from(place))
            .ok_or(Refusal::NotPossible)?;
        let wheel = self.wheel_mut(id).ok_or(Refusal::NotPossible)?;
        wheel.gem_mut(number)?.set_mod(offer.place, offer.number);
        self.refresh_wheel(id);
        Ok(())
    }

    fn improve_mod(&mut self, id: CreatureId, path: Path, supreme: bool, number: u8) -> Answer {
        let exists = if supreme {
            supreme_mods(path).any(|known| known == number)
        } else {
            gems::is_basic(number)
        };
        let grade = self
            .wheel(id)
            .filter(|_| exists)
            .map(|wheel| wheel.grade(number, supreme));
        let price = grade.and_then(|grade| gems::grade_price(supreme, grade));
        self.charge_gems(id, price.ok_or(Refusal::NotPossible)?)?;
        if let Some(wheel) = self.wheel_mut(id) {
            let grades: &mut [u8] = if supreme {
                &mut wheel.supreme_grades
            } else {
                &mut wheel.basic_grades
            };
            if let Some(grade) = grades.get_mut(usize::from(number)) {
                *grade += 1;
            }
        }
        self.refresh_wheel(id);
        Ok(())
    }

    /// Units of each kind of gem and fragment a player has at hand, from
    /// lesser gems to greater fragments.
    #[must_use]
    pub fn gem_parts(&self, id: CreatureId) -> [u32; 5] {
        let path = self.creature(id).and_then(Creature::player);
        let path = path.and_then(|player| Path::of(player.vocation));
        let raw = path.map_or([0; 3], gems::unrevealed);
        let [lesser, regular, greater] = raw;
        [
            lesser,
            regular,
            greater,
            gems::LESSER_FRAGMENT,
            gems::GREATER_FRAGMENT,
        ]
        .map(|type_id| self.has_at_hand(id, type_id))
    }

    /// Remembers a spell, to tell who knows it and how it differs for
    /// someone.
    pub fn note_spell(&mut self, facts: SpellFacts) {
        if facts.rules.number != 0 {
            self.spells.insert(facts.rules.number, facts);
        }
    }

    /// The spells a player can cast, once its level allows it.
    #[must_use]
    pub fn known_spells(&self, id: CreatureId) -> Vec<u16> {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return Vec::new();
        };
        let known = self.spells.iter().filter(|(number, facts)| {
            let learned = || match self.taught_by_wheel(id, **number) {
                Some(taught) => taught,
                None => {
                    let lesson = facts.lesson.as_deref();
                    lesson.is_none_or(|name| player.data.get(name).is_some())
                }
            };
            facts.vocations.contains(&player.vocation) && learned()
        });
        known.map(|(&number, _)| number).collect()
    }

    /// Whether the wheel of a player taught it a spell; `None` for those no
    /// wheel teaches.
    #[must_use]
    pub fn taught_by_wheel(&self, id: CreatureId, spell: u16) -> Option<bool> {
        Powers::lesson(spell)?;
        Some(
            self.powers(id)
                .is_some_and(|powers| powers.mastery_of(spell) > 0),
        )
    }

    /// What a spell costs a player, with what the wheel and its weapon change.
    #[must_use]
    pub fn altered(&self, id: CreatureId, rules: &SpellRules) -> SpellRules {
        let mut rules = base_rules(*rules);
        if rules.number == 0 {
            return rules;
        }
        let mut sooner = self.perk_cooldown(id, rules.number);
        if let Some(powers) = self.powers(id) {
            let boost = powers.boost(rules.number);
            rules.mana = rules.mana.saturating_sub(boost.mana);
            sooner += boost.cooldown + powers.stage_cooldown(rules.number);
            let focuses = fight::FOCUS_SPELLS.contains(&rules.number);
            if focuses && powers.second_as(Path::Sorcerer) {
                sooner += fight::FOCUS_SOONER;
            }
        }
        if sooner == 0 {
            return rules;
        }
        let before = rules.cooldown;
        // Never less than half, whatever is added up.
        rules.cooldown = before.saturating_sub(sooner).max(before / 2);
        // ASSUMED(15.40): a group that only a few spells share waits as long
        // as the spell itself, or a shorter wait would be worth nothing.
        const COMMON_GROUPS: u8 = 3;
        for (group, wait) in &mut rules.groups {
            if *group > COMMON_GROUPS && *wait == before {
                *wait = rules.cooldown;
            }
        }
        rules
    }

    /// Every spell the wheel or a weapon makes cost less or come back sooner.
    #[must_use]
    pub fn altered_spells(&self, id: CreatureId) -> Vec<SpellChange> {
        if self.powers(id).is_none() && self.perks(id).is_empty() {
            return Vec::new();
        }
        let mut changes = Vec::new();
        for (&spell, SpellFacts { rules, .. }) in &self.spells {
            let (before, after) = (base_rules(*rules), self.altered(id, rules));
            for (kind, old, new) in [
                (0, before.mana, after.mana),
                (1, before.cooldown, after.cooldown),
                (2, before.groups[0].1, after.groups[0].1),
                (3, before.groups[1].1, after.groups[1].1),
            ] {
                if old != new {
                    let by = i64::from(new) - i64::from(old);
                    let by = i32::try_from(by).unwrap_or(0);
                    changes.push(SpellChange { spell, kind, by });
                }
            }
        }
        changes
    }
}

/// The script of this one says how long to wait only when it is cast.
fn base_rules(mut rules: SpellRules) -> SpellRules {
    const DIVINE_GRENADE: u16 = 258;
    if rules.number == DIVINE_GRENADE {
        rules.cooldown = 26_000;
    }
    rules
}
