// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The Exaltation Forge: equipment gets better by spending other equipment.
//!
//! Everything a request needs is checked before anything changes, so that no
//! item, gold or dust is lost halfway.

use kinetix_core::{Attribute, Attributes, Position};
use kinetix_data::items::Wear;

use crate::{Creature, CreatureId, GameEvent, Item, ItemHandle, Refusal, World, slot};

pub const SLIVER: u16 = 37_109;
pub const CORE: u16 = 37_110;
/// What the forge gives its results in.
const CHEST: u16 = 37_561;

/// Dust a player can keep before increasing it, each step and the end.
pub const FIRST_LIMIT: u16 = 100;
pub const LIMIT_STEP: u16 = 20;
pub const LAST_LIMIT: u16 = 4600;
/// Dust for the first step; one more for each step taken.
const STEP_DUST: u16 = 25;

const SLIVERS_MADE: u16 = 3;
const SLIVERS_DUST: u16 = 60;
const CORE_SLIVERS: u16 = 50;

const FUSION_DUST: u16 = 100;
const TRANSFER_DUST: u16 = 100;
const CONVERGENCE_FUSION_DUST: u16 = 130;
const CONVERGENCE_TRANSFER_DUST: u16 = 160;
/// How often a fusion works, and with a core spent on it.
const SUCCESS: u32 = 50;
const SUCCESS_WITH_CORE: u32 = 65;
/// How often a tier is lost after a failure with a core spent against it.
const LOSS_WITH_CORE: u32 = 50;

/// The class whose items can converge.
const BEST_CLASS: u8 = 4;
pub(crate) const BEST_TIER: u8 = 10;
/// What the history keeps.
const MOST_KEPT: usize = 90;
/// Tiles a player can be away from where it opened the window.
/// Without the forge the client only shows fusions and transfers, and tells to
/// visit it. ASSUMED(15.40): how near is near.
const REACH: u16 = 1;

/// What getting to a tier costs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TierCost {
    pub gold: u64,
    pub cores: u8,
    /// Zero for the classes that do not converge.
    pub converged_fusion: u64,
    pub converged_transfer: u64,
}

const fn cost(gold: u64, cores: u8, fusion: u64, transfer: u64) -> TierCost {
    TierCost {
        gold,
        cores,
        converged_fusion: fusion,
        converged_transfer: transfer,
    }
}

const MILLION: u64 = 1_000_000;

/// Costs of each class, from tier 1 on.
const COSTS: [&[TierCost]; 4] = [
    &[cost(25_000, 1, 0, 0)],
    &[cost(750_000, 1, 0, 0), cost(5 * MILLION, 1, 0, 0)],
    &[
        cost(4 * MILLION, 1, 0, 0),
        cost(10 * MILLION, 2, 0, 0),
        cost(20 * MILLION, 3, 0, 0),
    ],
    &[
        cost(8 * MILLION, 1, 55 * MILLION, 65 * MILLION),
        cost(20 * MILLION, 2, 110 * MILLION, 165 * MILLION),
        cost(40 * MILLION, 5, 170 * MILLION, 375 * MILLION),
        cost(65 * MILLION, 10, 300 * MILLION, 800 * MILLION),
        cost(100 * MILLION, 15, 875 * MILLION, 2_000 * MILLION),
        cost(250 * MILLION, 25, 2_350 * MILLION, 5_250 * MILLION),
        cost(750 * MILLION, 35, 6_950 * MILLION, 14_500 * MILLION),
        cost(2_500 * MILLION, 50, 21_250 * MILLION, 42_500 * MILLION),
        cost(8_000 * MILLION, 60, 50_000 * MILLION, 100_000 * MILLION),
        cost(15_000 * MILLION, 85, 125_000 * MILLION, 300_000 * MILLION),
    ],
];

/// The class each list of costs is for, from 1 on.
pub fn forge_costs() -> impl Iterator<Item = (u8, &'static [TierCost])> {
    (1..).zip(COSTS)
}

fn cost_of(class: u8, tier: u8) -> Option<&'static TierCost> {
    let costs = COSTS.get(usize::from(class).checked_sub(1)?)?;
    costs.get(usize::from(tier).checked_sub(1)?)
}

/// As the client numbers them in the history.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Work {
    #[default]
    Fusion = 0,
    Transfer = 1,
    Conversion = 2,
    ConvergedFusion = 3,
    ConvergedTransfer = 4,
}

impl Work {
    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        Some(match number {
            0 => Self::Fusion,
            1 => Self::Transfer,
            2 => Self::Conversion,
            3 => Self::ConvergedFusion,
            4 => Self::ConvergedTransfer,
            _ => return None,
        })
    }

    #[must_use]
    pub fn converges(self) -> bool {
        matches!(self, Self::ConvergedFusion | Self::ConvergedTransfer)
    }
}

/// What a fusion gave besides, as the client numbers it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Luck {
    #[default]
    None = 0,
    DustKept = 1,
    CoresKept = 2,
    GoldKept = 3,
    /// The second item stays, one tier lower.
    SecondLower = 4,
    SecondKept = 5,
    SecondHigher = 6,
    TwoTiers = 7,
    /// After a failure, the second item stays as it was.
    NothingLost = 8,
    DustRefilled = 9,
}

impl Luck {
    const ALL: [Self; 10] = [
        Self::None,
        Self::DustKept,
        Self::CoresKept,
        Self::GoldKept,
        Self::SecondLower,
        Self::SecondKept,
        Self::SecondHigher,
        Self::TwoTiers,
        Self::NothingLost,
        Self::DustRefilled,
    ];

    /// Out of ten thousand fusions that worked.
    /// ASSUMED(15.40): the chance of a refill is not published; it is the
    /// one of the other rare ones.
    const CHANCES: [(u32, Self); 8] = [
        (1600, Self::DustKept),
        (500, Self::CoresKept),
        (25, Self::GoldKept),
        (25, Self::SecondLower),
        (400, Self::SecondKept),
        (25, Self::SecondHigher),
        (25, Self::TwoTiers),
        (25, Self::DustRefilled),
    ];

    #[must_use]
    pub fn numbered(number: u8) -> Self {
        let found = Self::ALL.into_iter().find(|&luck| luck as u8 == number);
        found.unwrap_or_default()
    }

    /// Which one a number below ten thousand stands for.
    fn drawn(mut number: u32) -> Self {
        for (chance, luck) in Self::CHANCES {
            if number < chance {
                return luck;
            }
            number -= chance;
        }
        Self::None
    }
}

/// Something done at the forge.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Forging {
    /// Unix time.
    pub at: u64,
    pub work: Work,
    /// The two items and the tier of the first; for a conversion, what was
    /// made, or nothing if it was a higher limit.
    pub items: [u16; 2],
    pub tier: u8,
    pub worked: bool,
    pub luck: Luck,
    pub cores: u8,
    /// Cores that luck gave back.
    pub spared: u8,
    pub dust: u16,
    pub gold: u64,
    /// The amount made or the new limit.
    pub made: u16,
}

/// What a player has at the forge.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Forge {
    pub dust: u16,
    pub limit: u16,
    /// The latest last.
    pub history: Vec<Forging>,
    /// Where it opened the window.
    pub(crate) opened_at: Option<Position>,
}

impl Default for Forge {
    fn default() -> Self {
        Self {
            dust: 0,
            limit: FIRST_LIMIT,
            history: Vec::new(),
            opened_at: None,
        }
    }
}

impl Forge {
    /// Steps taken by the limit.
    #[must_use]
    pub fn level(&self) -> u8 {
        let steps = self.limit.saturating_sub(FIRST_LIMIT) / LIMIT_STEP;
        u8::try_from(steps).unwrap_or(u8::MAX)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeOrder {
    Fuse {
        first: u16,
        tier: u8,
        second: u16,
        /// Cores spent for it to work and not to lose the tier.
        luck_core: bool,
        safety_core: bool,
        converges: bool,
    },
    Transfer {
        from: u16,
        tier: u8,
        to: u16,
        converges: bool,
    },
    MakeSlivers,
    MakeCore,
    RaiseLimit,
}

/// Items that are alike for the forge.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct ForgeStock {
    pub class: u8,
    /// Only items that go in the same place converge.
    pub place: u8,
    pub type_id: u16,
    pub tier: u8,
    pub units: u16,
}

impl ForgeStock {
    /// Whether it can still be taken one tier further.
    #[must_use]
    pub fn can_rise(&self) -> bool {
        self.tier < last_tier(self.class)
    }

    #[must_use]
    pub fn converges(&self) -> bool {
        self.class == BEST_CLASS
    }
}

fn last_tier(class: u8) -> u8 {
    match class {
        BEST_CLASS => BEST_TIER,
        class => class,
    }
}

impl World {
    pub fn forge(&self, id: CreatureId) -> Option<&Forge> {
        Some(&self.creature(id)?.player()?.forge)
    }

    fn forge_mut(&mut self, id: CreatureId) -> Option<&mut Forge> {
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut)?;
        Some(&mut player.forge)
    }

    /// Slivers and cores a player has at hand.
    #[must_use]
    pub fn forge_parts(&self, id: CreatureId) -> [u32; 2] {
        [SLIVER, CORE].map(|type_id| self.has_at_hand(id, type_id))
    }

    /// Opens the window of a forge.
    pub fn open_forge(&mut self, id: CreatureId) {
        let here = self.creature(id).map(Creature::position);
        if let Some(forge) = self.forge_mut(id) {
            forge.opened_at = here;
            self.emit(GameEvent::ForgeShown { id });
        }
    }

    pub fn close_forge(&mut self, id: CreatureId) {
        if self
            .forge_mut(id)
            .is_some_and(|it| it.opened_at.take().is_some())
        {
            self.emit(GameEvent::ForgeClosed { id });
        }
    }

    /// Gives dust, as much as fits. Returns how much did.
    pub fn add_dust(&mut self, id: CreatureId, amount: u16) -> u16 {
        let Some(forge) = self.forge_mut(id) else {
            return 0;
        };
        let given = amount.min(forge.limit.saturating_sub(forge.dust));
        forge.dust += given;
        if given > 0 {
            self.emit(GameEvent::DustChanged { id });
        }
        given
    }

    /// Takes dust, all of it or nothing.
    pub(crate) fn charge_dust(&mut self, id: CreatureId, amount: u16) -> Result<(), Refusal> {
        let forge = self.forge_mut(id).ok_or(Refusal::NotPossible)?;
        let left = forge.dust.checked_sub(amount);
        forge.dust = left.ok_or(Refusal::NotEnoughDust)?;
        self.emit(GameEvent::DustChanged { id });
        Ok(())
    }

    /// Changes the dust to an amount, which staff may set above the limit.
    pub fn set_dust(&mut self, id: CreatureId, amount: u16) {
        if let Some(forge) = self.forge_mut(id) {
            forge.dust = amount;
            self.emit(GameEvent::DustChanged { id });
        }
    }

    pub fn set_dust_limit(&mut self, id: CreatureId, limit: u16) {
        if let Some(forge) = self.forge_mut(id) {
            forge.limit = limit.clamp(FIRST_LIMIT, LAST_LIMIT);
            self.emit(GameEvent::DustChanged { id });
        }
    }

    /// The items the forge takes: carried, not worn and without imbuements.
    fn forgeable(&self, id: CreatureId) -> impl Iterator<Item = (ItemHandle, &Item)> + '_ {
        let worn = self.body(id).into_iter();
        let worn = worn.flat_map(|body| body.iter().take(usize::from(slot::STORE_INBOX)));
        let holders = worn.flatten().filter_map(|item| item.contents);
        holders
            .flat_map(|container| self.items.tree(container))
            .flat_map(|container| self.inside(container))
            .filter_map(|handle| Some((handle, self.item_of(handle)?)))
            .filter(|(_, item)| {
                let class = self.types.get(item.type_id).map(|kind| kind.classification);
                class.is_some_and(|class| (1..=BEST_CLASS).contains(&class))
                    && !self.is_bound(item)
                    && self.imbued(item).flatten().next().is_none()
            })
    }

    pub(crate) fn tier_of(item: &Item) -> u8 {
        let tier = item.attributes.as_ref();
        let tier = tier.and_then(|own| own.number(Attributes::TIER));
        tier.and_then(|tier| u8::try_from(tier).ok()).unwrap_or(0)
    }

    /// What a player could use at the forge, in order.
    #[must_use]
    pub fn forge_stock(&self, id: CreatureId) -> Vec<ForgeStock> {
        let mut stock: Vec<ForgeStock> = Vec::new();
        for (_, item) in self.forgeable(id) {
            let Some(kind) = self.types.get(item.type_id) else {
                continue;
            };
            let found = ForgeStock {
                class: kind.classification,
                place: match kind.wear {
                    Some(Wear::Slot(place)) if place != slot::LEFT_HAND => place,
                    _ => 0,
                },
                type_id: item.type_id,
                tier: Self::tier_of(item),
                units: 1,
            };
            let alike = |it: &&mut ForgeStock| (it.type_id, it.tier) == (found.type_id, found.tier);
            match stock.iter_mut().find(alike) {
                Some(there) => there.units = there.units.saturating_add(1),
                None => stock.push(found),
            }
        }
        stock.sort_unstable();
        stock
    }

    /// An item of the forge, other than one already chosen.
    fn forge_item(
        &self,
        id: CreatureId,
        type_id: u16,
        tier: u8,
        other: Option<ItemHandle>,
    ) -> Option<ItemHandle> {
        self.forgeable(id)
            .find(|(handle, item)| {
                item.type_id == type_id
                    && Self::tier_of(item) == tier
                    && other.is_none_or(|other| other.number != handle.number)
            })
            .map(|(handle, _)| handle)
    }

    /// Does what a player asks at the forge.
    pub fn use_forge(&mut self, id: CreatureId, order: ForgeOrder) {
        const PAUSE: u64 = 250;
        let now = self.now;
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let here = creature.position();
        let Some(player) = creature.player_mut() else {
            return;
        };
        let is_near = player.forge.opened_at.is_some_and(|at| {
            here.z == at.z && here.x.abs_diff(at.x).max(here.y.abs_diff(at.y)) <= REACH
        });
        // Since the winter of 2024 these are done anywhere (tibia.com, news 8135).
        let is_conversion = matches!(
            order,
            ForgeOrder::MakeSlivers | ForgeOrder::MakeCore | ForgeOrder::RaiseLimit
        );
        if !is_near && !is_conversion {
            player.forge.opened_at = None;
            return self.emit(GameEvent::ForgeClosed { id });
        }
        if now < player.may_deal_at {
            return self.refuse(id, Refusal::Exhausted);
        }
        player.may_deal_at = now + PAUSE;
        // What the other one was shown must not change under its eyes.
        if player.barter.is_some() {
            return self.refuse(id, Refusal::NotPossible);
        }
        let result = match order {
            ForgeOrder::Fuse { .. } => self.fuse(id, order),
            ForgeOrder::Transfer {
                from,
                tier,
                to,
                converges,
            } => self.transfer_tier(id, (from, tier), to, converges),
            ForgeOrder::MakeSlivers => self.make_slivers(id),
            ForgeOrder::MakeCore => self.make_core(id),
            ForgeOrder::RaiseLimit => self.raise_limit(id),
        };
        match result {
            Ok(done) => {
                let unix = self.unix_time();
                if let Some(forge) = self.forge_mut(id) {
                    if forge.history.len() >= MOST_KEPT {
                        forge.history.remove(0);
                    }
                    forge.history.push(Forging { at: unix, ..done });
                }
                self.emit(GameEvent::Forged { id, done });
            }
            Err(reason) => self.refuse(id, reason),
        }
        // The window of who is away must not turn into the one of the forge.
        self.emit(if is_near {
            GameEvent::ForgeShown { id }
        } else {
            GameEvent::ForgeConverted { id }
        });
    }

    /// Whether a player could pay all of this.
    fn can_forge(&self, id: CreatureId, dust: u16, cores: u8, gold: u64) -> Result<(), Refusal> {
        let has = self.forge(id).map_or(0, |forge| forge.dust);
        if has < dust || self.has_at_hand(id, CORE) < cores.into() {
            return Err(Refusal::NotPossible);
        }
        if self.purse(id).saturating_add(self.bank(id)) < gold {
            return Err(Refusal::NotEnoughMoney);
        }
        Ok(())
    }

    fn spend_at_forge(
        &mut self,
        id: CreatureId,
        dust: u16,
        cores: u8,
        gold: u64,
    ) -> Result<(), Refusal> {
        let parts = [(CORE, u16::from(cores))];
        let parts = if cores > 0 { &parts[..] } else { &[] };
        self.pay_with_parts(id, parts, gold)
            .map_err(|_| Refusal::NotPossible)?;
        if let Some(forge) = self.forge_mut(id) {
            forge.dust = forge.dust.saturating_sub(dust);
        }
        Ok(())
    }

    fn set_tier(&mut self, item: ItemHandle, tier: u8) {
        let value = (tier > 0).then(|| Attribute::Number(tier.into()));
        self.set_attribute(item, Attributes::TIER, value);
    }

    /// The chest where the results go. It comes before anything is spent.
    fn forge_chest(&mut self, id: CreatureId) -> Result<ItemHandle, Refusal> {
        self.give(id, CHEST, 1)
    }

    fn put_in_chest(&mut self, chest: ItemHandle, item: ItemHandle) {
        let inside = self.item_of(chest).and_then(|chest| chest.contents);
        if let Some(inside) = inside {
            // If it did not fit, it stays where the player had it.
            let _ = self.put_inside(inside, item);
        }
    }

    fn fuse(&mut self, id: CreatureId, order: ForgeOrder) -> Result<Forging, Refusal> {
        let ForgeOrder::Fuse {
            first,
            tier,
            second,
            luck_core,
            safety_core,
            converges,
        } = order
        else {
            return Err(Refusal::NotPossible);
        };
        let one = self
            .forge_item(id, first, tier, None)
            .ok_or(Refusal::NotPossible)?;
        let other = self
            .forge_item(id, second, tier, Some(one))
            .ok_or(Refusal::NotPossible)?;
        let stock = self.forge_stock(id);
        let about = |type_id| {
            let mut stock = stock.iter();
            stock.find(|it| (it.type_id, it.tier) == (type_id, tier))
        };
        let (a, b) = about(first)
            .zip(about(second))
            .ok_or(Refusal::NotPossible)?;
        let fits = match converges {
            true => a.converges() && b.converges() && a.place == b.place,
            false => first == second,
        };
        if !fits || !a.can_rise() {
            return Err(Refusal::NotPossible);
        }
        let price = cost_of(a.class, tier + 1).ok_or(Refusal::NotPossible)?;
        let (dust, cores, gold) = match converges {
            true => (CONVERGENCE_FUSION_DUST, 0, price.converged_fusion),
            false => (
                FUSION_DUST,
                u8::from(luck_core) + u8::from(safety_core),
                price.gold,
            ),
        };
        // Everything is asked for, even if luck gives part of it back.
        self.can_forge(id, dust, cores, gold)?;
        let rate = if luck_core {
            SUCCESS_WITH_CORE
        } else {
            SUCCESS
        };
        let worked = converges || self.chance.percent(self.festivity.fusion(rate));
        let luck = if converges {
            Luck::None
        } else if worked {
            let luck = Luck::drawn(self.chance.between(0, 9_999));
            // There is no second tier to get at the end.
            match luck {
                Luck::TwoTiers if tier + 2 > last_tier(a.class) => Luck::None,
                luck => luck,
            }
        } else if safety_core && !self.chance.percent(LOSS_WITH_CORE) {
            Luck::NothingLost
        } else {
            Luck::None
        };
        let chest = self.forge_chest(id)?;
        let dust = if luck == Luck::DustKept { 0 } else { dust };
        let (cores, spared) = match luck {
            Luck::CoresKept => (0, cores),
            _ => (cores, 0),
        };
        let gold = if luck == Luck::GoldKept { 0 } else { gold };
        if let Err(reason) = self.spend_at_forge(id, dust, cores, gold) {
            let _ = self.remove_item(chest, None);
            return Err(reason);
        }
        if worked {
            let up = 1 + u8::from(luck == Luck::TwoTiers);
            self.set_tier(one, tier + up);
        }
        let left = match luck {
            Luck::SecondLower => Some(tier.saturating_sub(1)),
            Luck::SecondKept | Luck::NothingLost => Some(tier),
            Luck::SecondHigher => Some(tier + 1),
            // A failure takes a tier, or the item if it has none.
            _ if !worked => tier.checked_sub(1),
            _ => None,
        };
        match left {
            Some(left) => {
                self.set_tier(other, left);
                self.put_in_chest(chest, other);
            }
            None => self.remove_item(other, None)?,
        }
        self.put_in_chest(chest, one);
        if luck == Luck::DustRefilled
            && let Some(forge) = self.forge_mut(id)
        {
            forge.dust = forge.dust.max(forge.limit);
        }
        Ok(Forging {
            work: match converges {
                true => Work::ConvergedFusion,
                false => Work::Fusion,
            },
            items: [first, second],
            tier,
            worked,
            luck,
            cores,
            spared,
            dust,
            gold,
            ..Forging::default()
        })
    }

    fn transfer_tier(
        &mut self,
        id: CreatureId,
        (from, tier): (u16, u8),
        to: u16,
        converges: bool,
    ) -> Result<Forging, Refusal> {
        let class_of = |world: &Self, type_id| {
            let kind = world.types.get(type_id);
            kind.map_or(0, |kind| kind.classification)
        };
        let class = class_of(self, from);
        // Without convergence a tier is lost on the way.
        let result = if converges {
            tier
        } else {
            tier.saturating_sub(1)
        };
        if class == 0
            || class != class_of(self, to)
            || (converges && class != BEST_CLASS)
            || result == 0
            || tier > last_tier(class)
        {
            return Err(Refusal::NotPossible);
        }
        let giver = self
            .forge_item(id, from, tier, None)
            .ok_or(Refusal::NotPossible)?;
        let taker = self
            .forge_item(id, to, 0, Some(giver))
            .ok_or(Refusal::NotPossible)?;
        let whole = cost_of(class, tier).ok_or(Refusal::NotPossible)?;
        let cores = cost_of(class, result).ok_or(Refusal::NotPossible)?.cores;
        let (dust, gold) = match converges {
            true => (CONVERGENCE_TRANSFER_DUST, whole.converged_transfer),
            false => (TRANSFER_DUST, whole.gold),
        };
        self.can_forge(id, dust, cores, gold)?;
        let chest = self.forge_chest(id)?;
        if let Err(reason) = self.spend_at_forge(id, dust, cores, gold) {
            let _ = self.remove_item(chest, None);
            return Err(reason);
        }
        self.remove_item(giver, None)?;
        self.set_tier(taker, result);
        self.put_in_chest(chest, taker);
        Ok(Forging {
            work: match converges {
                true => Work::ConvergedTransfer,
                false => Work::Transfer,
            },
            items: [from, to],
            tier,
            worked: true,
            cores,
            dust,
            gold,
            ..Forging::default()
        })
    }

    fn make_slivers(&mut self, id: CreatureId) -> Result<Forging, Refusal> {
        self.can_forge(id, SLIVERS_DUST, 0, 0)?;
        self.give(id, SLIVER, SLIVERS_MADE.into())?;
        self.spend_at_forge(id, SLIVERS_DUST, 0, 0)?;
        Ok(Forging {
            work: Work::Conversion,
            items: [SLIVER, 0],
            worked: true,
            dust: SLIVERS_DUST,
            made: SLIVERS_MADE,
            ..Forging::default()
        })
    }

    fn make_core(&mut self, id: CreatureId) -> Result<Forging, Refusal> {
        if self.has_at_hand(id, SLIVER) < CORE_SLIVERS.into() {
            return Err(Refusal::NotPossible);
        }
        // It may take the place the slivers leave, but only if there is one.
        self.give(id, CORE, 1)?;
        self.pay_with_parts(id, &[(SLIVER, CORE_SLIVERS)], 0)
            .map_err(|_| Refusal::NotPossible)?;
        Ok(Forging {
            work: Work::Conversion,
            items: [CORE, 0],
            worked: true,
            made: 1,
            ..Forging::default()
        })
    }

    fn raise_limit(&mut self, id: CreatureId) -> Result<Forging, Refusal> {
        let forge = self.forge_mut(id).ok_or(Refusal::NotPossible)?;
        let dust = STEP_DUST + u16::from(forge.level());
        if forge.limit >= LAST_LIMIT || forge.dust < dust {
            return Err(Refusal::NotPossible);
        }
        forge.dust -= dust;
        forge.limit = (forge.limit + LIMIT_STEP).min(LAST_LIMIT);
        Ok(Forging {
            work: Work::Conversion,
            worked: true,
            dust,
            made: forge.limit,
            ..Forging::default()
        })
    }

    /// An entry of the history, as the client shows it.
    #[must_use]
    pub fn tell_forging(&self, done: &Forging) -> String {
        let [first, second] = done.items;
        match (done.work, first) {
            (Work::Conversion, SLIVER) => {
                return format!("Converted {} dust to {} slivers.", done.dust, done.made);
            }
            (Work::Conversion, CORE) => {
                return format!(
                    "Converted {CORE_SLIVERS} slivers to {} exalted core.",
                    done.made
                );
            }
            (Work::Conversion, _) => {
                return format!(
                    "Spent {} dust to increase the dust limit to {}.",
                    done.dust, done.made
                );
            }
            _ => {}
        }
        let is_fusion = matches!(done.work, Work::Fusion | Work::ConvergedFusion);
        let name = |type_id| {
            let types = self.item_types();
            format!("{} {}", types.article(type_id), types.name(type_id))
        };
        let tier = done.tier;
        let (partners, results) = if is_fusion {
            let raised = match (done.worked, done.luck) {
                (false, _) => "unchanged",
                (true, Luck::TwoTiers) => "tier + 2",
                (true, _) => "tier + 1",
            };
            let rest = match (done.worked, done.luck) {
                (_, Luck::SecondKept | Luck::NothingLost) => "unchanged",
                (_, Luck::SecondHigher) => "tier + 1",
                (_, Luck::SecondLower) if tier == 0 => "unchanged",
                (_, Luck::SecondLower) => "tier - 1",
                (false, _) if tier > 0 => "tier - 1",
                _ => "consumed",
            };
            ("Fusion", (raised.to_owned(), rest.to_owned()))
        } else {
            let result = if done.work.converges() {
                tier
            } else {
                tier.saturating_sub(1)
            };
            let taker = format!("{}, tier {result}", name(second));
            ("Transfer", ("consumed".to_owned(), taker))
        };
        let second_tier = if is_fusion { tier } else { 0 };
        format!(
            "{}{} <br><br>{partners} partners:<ul> <li>First item: {}, tier {tier}</li>\
             <li>Second item: {}, tier {second_tier}</li></ul><br>Result:<ul> \
             <li>First item: {}</li><li>Second item: {}</li></ul><br>Invested:<ul>\
             <li>{} cores</li><li>{} dust</li><li>{} gold</li></ul>",
            if done.worked {
                "Successful"
            } else {
                "Unsuccessful"
            },
            if done.work.converges() {
                " (convergence)"
            } else {
                ""
            },
            name(first),
            name(second),
            results.0,
            results.1,
            done.cores,
            done.dust,
            grouped(done.gold),
        )
    }
}

/// A number with a comma at every thousand.
fn grouped(number: u64) -> String {
    let digits = number.to_string();
    let mut text = String::new();
    for (index, digit) in digits.chars().enumerate() {
        if index > 0 && (digits.len() - index).is_multiple_of(3) {
            text.push(',');
        }
        text.push(digit);
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_costs_go_as_far_as_each_class() {
        for (class, costs) in forge_costs() {
            assert_eq!(costs.len(), usize::from(last_tier(class)));
            assert!(costs.windows(2).all(|pair| pair[0].gold < pair[1].gold));
            assert!(cost_of(class, 0).is_none() && cost_of(class, last_tier(class) + 1).is_none());
        }
        assert!(cost_of(0, 1).is_none());
    }

    #[test]
    fn large_numbers_are_easy_to_read() {
        assert_eq!(grouped(0), "0");
        assert_eq!(grouped(999), "999");
        assert_eq!(grouped(1_000), "1,000");
        assert_eq!(grouped(25_000_000), "25,000,000");
    }

    #[test]
    fn three_in_four_fusions_have_no_luck() {
        let drawn: Vec<_> = (0..10_000).map(Luck::drawn).collect();
        let none = drawn.iter().filter(|luck| **luck == Luck::None).count();
        assert_eq!(none, 7_375);
        assert!(!drawn.contains(&Luck::NothingLost));
    }
}
