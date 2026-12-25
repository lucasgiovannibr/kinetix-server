// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Turning the perk of a weapon into another one, for dust.

use kinetix_data::{
    gear::{Arm, FightSkill},
    proficiency::{Augment, Gain, Perk, Talent, Use},
};

use super::Answer;
use crate::{Creature, CreatureId, GameEvent, MessageKind, Refusal, World};

/// Most perks of a weapon that can be shaped at once.
pub const MOST_SHAPED: usize = 2;
const BEST_RANK: u8 = 10;
/// Dust for the first and the second.
const SHAPE_PRICES: [u16; MOST_SHAPED] = [250, 1_000];
/// Steps the first one needs. The second needs the weapon mastered.
const FIRST_NEEDS: usize = 3;
/// For each rank, from the one it has.
const REFINE_PRICES: [u16; BEST_RANK as usize] = [125, 200, 275, 350, 425, 500, 575, 650, 725, 800];
const RESHAPE_PRICE: u16 = 250;
const OFFERS: usize = 3;
/// ASSUMED(15.40): the announcement only says that it is a small chance.
const BETTER_OFFER: u32 = 5;
const LUNAR_ASCENSION_ORB: u16 = 53_695;

/// What a perk was turned into.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shape {
    pub level: u8,
    pub place: u8,
    /// What it is now, as the client numbers it.
    pub option: u16,
    /// From 0 to 10.
    pub rank: u8,
}

impl Shape {
    /// Whether the numbers mean something, for what comes from outside.
    #[must_use]
    pub fn is_valid(&self) -> bool {
        self.rank <= BEST_RANK && effect(self.option).is_some()
    }

    pub(super) fn perk(&self) -> Option<Perk> {
        let (gain, (least, most)) = effect(self.option)?;
        // ASSUMED(15.40): every rank adds the same.
        let more = (most - least) * u32::from(self.rank.min(BEST_RANK));
        let steps = u32::from(BEST_RANK);
        Some(Perk {
            gain,
            amount: least + (more + steps / 2) / steps,
        })
    }
}

/// What a shaped perk may be changed for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Offer {
    pub weapon: u16,
    pub shapes: Vec<Shape>,
    pub(super) fate: Fate,
}

/// The client never tells that a player preferred the old perk, so an offer
/// comes back once more after the player left, and then no more.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Fate {
    /// Shown when it was paid for.
    Fresh,
    /// Came back with the player and was not shown yet.
    Waiting,
    /// Shown for the second time.
    Last,
}

impl Offer {
    /// One that was saved. `None` when the numbers mean nothing.
    #[must_use]
    pub fn loaded(weapon: u16, shapes: Vec<Shape>) -> Option<Self> {
        let first = shapes.first().map(|it| (it.level, it.place))?;
        let same = |it: &Shape| it.is_valid() && (it.level, it.place) == first;
        (shapes.len() <= OFFERS && shapes.iter().all(same)).then_some(Self {
            weapon,
            shapes,
            fate: Fate::Waiting,
        })
    }

    /// Whether it should be there when the player comes back.
    #[must_use]
    pub fn outlives(&self) -> bool {
        self.fate != Fate::Last
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShapeAct {
    /// Turns the perk into something drawn by luck.
    Shape,
    Refine,
    Maximise,
    /// Pays for other options.
    Reshape,
    /// Takes one of the options offered.
    Take(u8),
    /// Makes it what it was at first.
    Clear,
}

/// What a player asks about one perk of a weapon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ShapeOrder {
    pub weapon: u16,
    pub level: u8,
    pub place: u8,
    pub act: ShapeAct,
}

const KNIGHT: usize = 0;
const PALADIN: usize = 1;
const SORCERER: usize = 2;
const DRUID: usize = 3;
const MONK: usize = 4;
/// Numbers of each vocation, before and after its promotion.
const VOCATIONS: [[u8; 2]; 5] = [[4, 8], [3, 7], [1, 5], [2, 6], [9, 10]];
/// The spells of each vocation that can be made better.
const SPELLS: [[u16; 6]; 5] = [
    [80, 105, 106, 59, 316, 261],
    [124, 302, 303, 258, 57, 122],
    [13, 24, 240, 260, 310, 23],
    [43, 120, 263, 262, 317, 318],
    [289, 288, 294, 287, 301, 290],
];
const GREATER_FLURRY: u16 = 289;

/// What an option gives at its first and last ranks.
///
/// Options are numbered as the client has them: `1 + 50 * vocation + 10 *
/// augment + spell`, then the groups of the bestiary, then the others.
fn effect(option: u16) -> Option<(Gain, (u32, u32))> {
    let part = |of| Gain::Part(of, Talent::Best);
    Some(match option {
        1..=250 => {
            let number = usize::from(option - 1);
            let spell = *SPELLS.get(number / 50)?.get(number % 10)?;
            let (augment, range) = match number % 50 / 10 {
                0 => (Augment::CriticalChance, (100, 300)),
                1 => (Augment::CriticalDamage, (500, 2_000)),
                2 if spell == GREATER_FLURRY => (Augment::Damage, (100, 500)),
                2 => (Augment::Damage, (100, 300)),
                3 => (Augment::ManaLeech, (100, 600)),
                _ => (Augment::LifeLeech, (100, 1_200)),
            };
            (Gain::Spell(spell, augment), range)
        }
        251..=271 => (Gain::Beasts(u8::try_from(option - 250).ok()?), (50, 250)),
        281 => (Gain::RuneCriticalChance, (50, 150)),
        282 => (Gain::AttackCriticalChance, (50, 250)),
        283 => (Gain::RuneCriticalDamage, (200, 1_500)),
        284 => (Gain::AttackCriticalDamage, (300, 2_000)),
        285 => (Gain::LifeOnHit, (2, 12)),
        286 => (Gain::ManaOnKill, (4, 24)),
        287 => (Gain::LifeOnKill, (10, 50)),
        // ASSUMED(15.40): the order of these three.
        291 => (part(Use::Attack), (200, 1_000)),
        292 => (part(Use::Spell), (100, 800)),
        293 => (part(Use::Healing), (200, 1_000)),
        321 => (Gain::AlphaStrike, (200, 1_000)),
        322 => (Gain::OmegaStrike, (50, 250)),
        323 => (Gain::ArmorPenetration, (400, 1_000)),
        _ => return None,
    })
}

/// Every option for weapons of some vocations.
fn options(vocations: [bool; 5]) -> impl Iterator<Item = u16> {
    const LAST: u16 = 323;
    (1..=LAST).filter(move |&option| {
        let of_spell = option <= 250;
        let vocation = usize::from(option.saturating_sub(1) / 50);
        let fits = !of_spell || vocations.get(vocation) == Some(&true);
        fits && effect(option).is_some()
    })
}

impl World {
    /// Does what a player asks about one of its perks.
    pub fn shape_perk(&mut self, id: CreatureId, order: ShapeOrder) {
        const PAUSE: u64 = 250;
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if now < player.may_deal_at {
            return self.refuse(id, Refusal::Exhausted);
        }
        player.may_deal_at = now + PAUSE;
        let trades = player.barter.is_some();
        let result = if !self.may_change_perks(id) {
            Err(Refusal::PerksOnlyInProtectionZone)
        } else if trades {
            // What the other one was shown must not change under its eyes.
            Err(Refusal::NotPossible)
        } else {
            self.shape(id, order)
        };
        match result {
            Ok(()) => self.refresh_perks(id),
            Err(reason) => self.refuse(id, reason),
        }
        self.tell_perks(id, order.weapon);
    }

    fn shape(&mut self, id: CreatureId, order: ShapeOrder) -> Answer {
        let ShapeOrder {
            weapon,
            level,
            place,
            act,
        } = order;
        let mastery = self.mastery(id, weapon).ok_or(Refusal::NotPossible)?;
        let steps = self.steps(id, weapon);
        let picked = mastery.pick(level) == Some(place) && usize::from(level) < steps;
        if !picked {
            return Err(Refusal::NotPossible);
        }
        let count = mastery.shaped.len();
        let used: Vec<u16> = mastery.shaped.iter().map(|it| it.option).collect();
        let mut shaped = mastery.shaped.iter();
        let found = shaped.position(|it| (it.level, it.place) == (level, place));
        let current = found.and_then(|index| mastery.shaped.get(index)).copied();

        // An offer is only good until something else is done.
        let offer = self.masteries_mut(id).and_then(|it| it.offer.take());
        if act == ShapeAct::Shape {
            if current.is_some() {
                return Err(Refusal::NotPossible);
            }
            let price = *SHAPE_PRICES.get(count).ok_or(Refusal::NotPossible)?;
            if count == 0 && steps < FIRST_NEEDS {
                return Err(Refusal::ThirdLevelLocked);
            }
            if count > 0 && !self.has_mastered(id, weapon) {
                return Err(Refusal::WeaponNotMastered);
            }
            let options = self.draw_options(weapon, &used, 1);
            let option = *options.first().ok_or(Refusal::NotPossible)?;
            self.charge_dust(id, price)?;
            self.mastery_mut(id, weapon)?.shaped.push(Shape {
                level,
                place,
                option,
                rank: 0,
            });
            return Ok(());
        }
        let (index, current) = found.zip(current).ok_or(Refusal::NotPossible)?;
        let new = match act {
            ShapeAct::Shape => return Err(Refusal::NotPossible),
            ShapeAct::Refine => {
                let price = REFINE_PRICES.get(usize::from(current.rank));
                self.charge_dust(id, *price.ok_or(Refusal::BestRank)?)?;
                Some(Shape {
                    rank: current.rank + 1,
                    ..current
                })
            }
            ShapeAct::Maximise => {
                if current.rank >= BEST_RANK {
                    return Err(Refusal::BestRank);
                }
                self.pay_with_parts(id, &[(LUNAR_ASCENSION_ORB, 1)], 0)
                    .map_err(|text| {
                        self.tell(id, MessageKind::Failure, text);
                        Refusal::NotPossible
                    })?;
                Some(Shape {
                    rank: BEST_RANK,
                    ..current
                })
            }
            ShapeAct::Reshape => {
                let drawn = self.draw_options(weapon, &used, OFFERS);
                if drawn.len() < OFFERS {
                    return Err(Refusal::NotPossible);
                }
                self.charge_dust(id, RESHAPE_PRICE)?;
                let shapes = drawn.into_iter().map(|option| {
                    let better = self.chance.percent(BETTER_OFFER);
                    Shape {
                        option,
                        rank: (current.rank + u8::from(better)).min(BEST_RANK),
                        ..current
                    }
                });
                let shapes = shapes.collect();
                if let Some(masteries) = self.masteries_mut(id) {
                    masteries.offer = Some(Offer {
                        weapon,
                        shapes,
                        fate: Fate::Fresh,
                    });
                }
                self.emit(GameEvent::PerksOffered { id });
                return Ok(());
            }
            ShapeAct::Take(number) => {
                let offer = offer.filter(|it| it.weapon == weapon);
                let shapes = offer.map_or_else(Vec::new, |it| it.shapes);
                let taken = shapes.get(usize::from(number)).copied();
                let taken = taken.filter(|it| (it.level, it.place) == (level, place));
                Some(taken.ok_or(Refusal::NotPossible)?)
            }
            ShapeAct::Clear => None,
        };
        let shaped = &mut self.mastery_mut(id, weapon)?.shaped;
        match (new, shaped.get_mut(index)) {
            (Some(new), Some(shape)) => *shape = new,
            _ => {
                shaped.remove(index);
            }
        }
        Ok(())
    }

    /// Some different options for a weapon, other than those it has.
    fn draw_options(&mut self, weapon: u16, used: &[u16], count: usize) -> Vec<u16> {
        let possible = options(self.trained(weapon));
        let mut possible: Vec<u16> = possible.filter(|it| !used.contains(it)).collect();
        self.chance.shuffle(&mut possible);
        possible.truncate(count);
        possible
    }

    /// Which vocations a weapon is for, in the order of the client.
    ///
    /// ASSUMED(15.40): those who can use it, or whose spells it makes better,
    /// or else those who usually hold one of its kind.
    fn trained(&self, weapon: u16) -> [bool; 5] {
        let gear = self.types.gear(weapon);
        let known = VOCATIONS.map(|numbers| {
            let mask = gear.map(|gear| gear.vocations).filter(|it| it.0 != 0);
            mask.is_some_and(|mask| numbers.iter().any(|&it| mask.allow(it)))
        });
        if known.contains(&true) {
            return known;
        }
        let perks = self.weapon_levels(weapon).iter().flatten();
        let spells: Vec<u16> = perks
            .filter_map(|perk| match perk.gain {
                Gain::Spell(spell, _) => Some(spell),
                _ => None,
            })
            .collect();
        let known = VOCATIONS.map(|numbers| {
            let facts = spells.iter().filter_map(|spell| self.spells.get(spell));
            let mut casters = facts.flat_map(|facts| &facts.vocations);
            casters.any(|it| numbers.contains(it))
        });
        if known.contains(&true) {
            return known;
        }
        let usual: &[usize] = match gear.map(|gear| gear.arm) {
            Some(Arm::Melee(FightSkill::Fist)) => &[MONK],
            Some(Arm::Melee(_)) => &[KNIGHT],
            Some(Arm::Launcher(_) | Arm::Thrown) => &[PALADIN],
            Some(Arm::Wand) => &[SORCERER, DRUID],
            _ => &[],
        };
        std::array::from_fn(|place| usual.contains(&place))
    }

    /// Shows again what was paid for before the player left.
    pub(super) fn recall_offer(&mut self, id: CreatureId, weapon: u16) {
        let offer = self.perk_offer(id).filter(|it| it.weapon == weapon);
        let first = offer.filter(|it| it.fate == Fate::Waiting);
        let Some(first) = first.and_then(|it| it.shapes.first()).copied() else {
            return;
        };
        let shaped = self.mastery(id, weapon).map(|it| &it.shaped);
        let is_there = shaped.into_iter().flatten();
        let is_there = is_there
            .into_iter()
            .any(|it| (it.level, it.place) == (first.level, first.place));
        let Some(masteries) = self.masteries_mut(id) else {
            return;
        };
        if !is_there {
            masteries.offer = None;
            return;
        }
        if let Some(offer) = &mut masteries.offer {
            offer.fate = Fate::Last;
        }
        self.emit(GameEvent::PerksOffered { id });
    }

    /// What was offered for a perk and not taken yet.
    #[must_use]
    pub fn perk_offer(&self, id: CreatureId) -> Option<&Offer> {
        self.masteries(id)?.offer.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_option_of_the_client_means_something() {
        assert_eq!(options([true; 5]).count(), 5 * 5 * 6 + 21 + 13);
        assert_eq!(options([false; 5]).count(), 21 + 13);
        assert_eq!(options([true, false, false, false, false]).min(), Some(1));
    }

    #[test]
    fn ranks_go_from_the_least_to_the_most() {
        let at = |option, rank| {
            let shape = Shape {
                level: 0,
                place: 0,
                option,
                rank,
            };
            shape.perk().unwrap().amount
        };
        assert_eq!((at(285, 0), at(285, 5), at(285, 10)), (2, 7, 12));
        // Damage of Greater Flurry of Blows, the first spell of monks.
        let flurry = 1 + 50 * 4 + 10 * 2;
        assert_eq!((at(flurry, 0), at(flurry, 10)), (100, 500));
    }
}
