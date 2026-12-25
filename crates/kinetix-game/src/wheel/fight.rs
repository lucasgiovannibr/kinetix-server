// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the wheel does in a fight, which depends on the moment: how hurt
//! someone is, who is around and what was cast before.

use kinetix_core::{Element, Position};
use kinetix_data::{gear::Arm, items::Wear};

use super::{Domain, Path};
use crate::{
    Ailment, Creature, CreatureId, GameEvent, MessageKind, Virtue, World,
    combat::{Blow, Strike, direction_between, effect},
    heed::{Hurt, Origin},
    inventory::slot,
    path::distance,
    spell::Wait,
};

/// What is true only for a while.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct Moment {
    /// Monsters right beside the player when it last looked.
    crowd: u8,
    avatar_until: u64,
    focus_until: u64,
    /// The sanctuary of a monk, and hundredths it adds.
    sanctuary: (u64, u8),
    /// Middle of the field a paladin called, and until when it is there.
    field: Option<(Position, u64)>,
    /// Whether the wait for the gift of life is passing.
    gift_runs: bool,
}

const TWIN_BURSTS: [u16; 2] = [262, 263];
const EXECUTIONERS_THROW: u16 = 261;
const DIVINE_GRENADE: u16 = 258;
const GREAT_DEATH_BEAM: u16 = 260;
const BEAMS: [u16; 3] = [22, 23, GREAT_DEATH_BEAM];
/// Heals the caster too, with the healing link.
const LINKED: [u16; 2] = [84, 242];
/// Hell's Core and Rage of the Skies.
pub(super) const FOCUS_SPELLS: [u16; 2] = [24, 119];
pub(super) const FOCUS_SOONER: u32 = 2_000;
const FOCUS_GROUP: u8 = 7;
const FOCUS_MS: u64 = 12_000;

mod shown {
    pub const WATER_DROP: u16 = 243;
}

/// Hundredths of a percent.
const WHOLE: u32 = 10_000;

/// Part of an amount, in hundredths of a percent.
fn part(amount: u32, share: u32) -> u32 {
    let part = u64::from(amount) * u64::from(share) / u64::from(WHOLE);
    u32::try_from(part).unwrap_or(u32::MAX)
}

fn of_stage(stage: u8, values: [u32; 3]) -> u32 {
    let place = usize::from(stage).checked_sub(1);
    let value = place.and_then(|place| values.get(place));
    value.copied().unwrap_or(0)
}

/// What a wheel adds to all the hits of a blow.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Fervor {
    /// More damage, in hundredths of a percent.
    pub damage: u32,
    pub critical_chance: u32,
    pub critical_damage: u32,
    pub life_leech: u32,
    pub mana_leech: u32,
}

impl World {
    fn stage(&self, id: CreatureId, path: Path, domain: Domain) -> u8 {
        let powers = self.powers(id);
        powers.map_or(0, |powers| powers.stage_as(path, domain))
    }

    fn has_first(&self, id: CreatureId, path: Path) -> bool {
        self.powers(id).is_some_and(|it| it.first_as(path))
    }

    fn has_second(&self, id: CreatureId, path: Path) -> bool {
        self.powers(id).is_some_and(|it| it.second_as(path))
    }

    fn moment(&self, id: CreatureId) -> Moment {
        self.wheel(id).map(|wheel| wheel.moment).unwrap_or_default()
    }

    fn moment_mut(&mut self, id: CreatureId) -> Option<&mut Moment> {
        Some(&mut self.wheel_mut(id)?.moment)
    }

    /// The stage of the avatar a player is now, or zero.
    fn avatar(&self, id: CreatureId) -> u8 {
        let forged = self.transcends(id);
        if self.moment(id).avatar_until <= self.now {
            return forged;
        }
        let powers = self.powers(id);
        let own = powers.map_or(0, |powers| powers.stage(Domain::Purple));
        own.max(forged)
    }

    pub fn become_avatar(&mut self, id: CreatureId, lasts_ms: u32) {
        let until = self.now + u64::from(lasts_ms);
        if let Some(moment) = self.moment_mut(id) {
            moment.avatar_until = until;
            self.tell_once(GameEvent::SkillsChanged { id });
        }
    }

    /// Milliseconds a player goes on being an avatar.
    #[must_use]
    pub fn avatar_left(&self, id: CreatureId) -> u64 {
        self.moment(id).avatar_until.saturating_sub(self.now)
    }

    /// Remembers where a paladin called its field.
    pub fn call_field(&mut self, id: CreatureId) {
        const LASTS_MS: u64 = 5_000;
        let until = self.now + LASTS_MS;
        let here = self.creature(id).map(Creature::position);
        if let Some(moment) = self.moment_mut(id) {
            moment.field = here.map(|here| (here, until));
        }
    }

    /// Edge that comes from the wheel, or from being an avatar.
    pub(crate) fn wheel_edge(&self, id: CreatureId) -> kinetix_data::gear::Edge {
        let mut edge = kinetix_data::gear::Edge::default();
        if let Some(powers) = self.powers(id) {
            edge.life_leech = powers.life_leech;
            edge.mana_leech = powers.mana_leech;
            edge.critical_damage = powers.critical_damage;
            if powers.second_as(Path::Paladin) && self.shoots(id) == Some(true) {
                edge.critical_damage += 1_000;
            }
        }
        let avatar = self.avatar(id);
        if avatar > 0 {
            edge.critical_chance = 10_000;
            edge.critical_damage += u16::from(avatar) * 500;
        }
        edge
    }

    /// Whether what a player shoots with takes bolts, or else arrows.
    fn shoots(&self, id: CreatureId) -> Option<bool> {
        use kinetix_data::gear::Ammunition;
        match self.weapon(id)?.2.arm {
            Arm::Launcher(Ammunition::Bolt) => Some(true),
            Arm::Launcher(_) => Some(false),
            _ => None,
        }
    }

    /// Levels the wheel adds to a skill.
    pub(crate) fn wheel_skill(&self, id: CreatureId, skill: usize) -> i64 {
        const FEWEST: u8 = 5;
        const MOST: u8 = 8;
        let Some(powers) = self.powers(id) else {
            return 0;
        };
        let own = i64::from(powers.skill);
        let crowd = self.moment(id).crowd;
        let crowd = i64::from(crowd.min(MOST).saturating_sub(FEWEST - 1));
        match (powers.path, skill) {
            (Some(Path::Knight), 1..=3) => own + if powers.first { crowd } else { 0 },
            (Some(Path::Knight), 5) if powers.first => crowd * 6,
            (Some(Path::Paladin), 4) => {
                own + if powers.first && crowd_free(self.moment(id)) {
                    3
                } else {
                    0
                }
            }
            (Some(Path::Monk), 0) => own,
            _ => 0,
        }
    }

    /// Magic levels the wheel adds, to all or to what is of an element.
    pub(crate) fn wheel_magic(&self, id: CreatureId) -> i64 {
        let powers = self.powers(id);
        let powers = powers.filter(|it| matches!(it.path, Some(Path::Sorcerer | Path::Druid)));
        powers.map_or(0, |powers| powers.skill.into())
    }

    pub(crate) fn wheel_magic_of(&self, id: CreatureId, element: Element) -> i32 {
        let surrounded = matches!(element, Element::Holy | Element::Healing)
            && self.has_first(id, Path::Paladin)
            && !crowd_free(self.moment(id));
        if surrounded { 3 } else { 0 }
    }

    /// Hundredths of the magic level a rune is used with. `own` tells whether
    /// the vocation can make that rune.
    pub fn runic_mastery(&mut self, id: CreatureId, own: bool) -> u32 {
        const CHANCE: u32 = 25;
        let masters = self.has_first(id, Path::Sorcerer) || self.has_second(id, Path::Druid);
        if !masters || !self.chance.percent(CHANCE) {
            return 100;
        }
        if own { 120 } else { 110 }
    }

    /// The stage of Lord of Destruction, which makes stances better.
    #[must_use]
    pub fn destruction(&self, id: CreatureId) -> u8 {
        self.stage(id, Path::Sorcerer, Domain::Blue)
    }

    /// Percent more for each charge of harmony.
    pub(crate) fn ascetic(&self, id: CreatureId) -> u8 {
        self.stage(id, Path::Monk, Domain::Blue)
    }

    /// Hundredths of a percent that `path` gets from the virtue of a monk in
    /// the party, given what it is worth with and without Guiding Presence.
    ///
    /// ASSUMED(15.40): values and rules from Canary.
    fn virtue_bonus(&self, id: CreatureId, path: Path, bonus: (u32, u32)) -> u32 {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return 0;
        };
        if player.party.is_none() {
            return 0;
        }
        let path_of = |id| {
            let player = self.creature(id).and_then(Creature::player)?;
            Path::of(player.vocation)
        };
        let worth = |monk| {
            let guides =
                self.has_first(monk, Path::Monk) && self.has_condition(monk, Ailment::InFight);
            if guides { bonus.1 } else { bonus.0 }
        };
        let own = Path::of(player.vocation);
        let mut near = self
            .companions(id)
            .filter(|&other| self.is_beside(id, other));
        if own == Some(Path::Monk) {
            let serene = player.virtue != Virtue::None && self.is_serene(id);
            let helps = serene && near.any(|other| path_of(other) == Some(path));
            return if helps { worth(id) } else { 0 };
        }
        if own != Some(path) {
            return 0;
        }
        near.filter(|&other| {
            let monk = self.creature(other).and_then(Creature::player);
            path_of(other) == Some(Path::Monk)
                && monk.is_some_and(|monk| monk.virtue != Virtue::None)
        })
        .map(worth)
        .max()
        .unwrap_or(0)
    }

    /// Whether two are within sight of each other.
    fn is_beside(&self, one: CreatureId, other: CreatureId) -> bool {
        let (Some(one), Some(other)) = (self.creature(one), self.creature(other)) else {
            return false;
        };
        let (one, other) = (one.position, other.position);
        one.z == other.z && one.x.abs_diff(other.x) <= 8 && one.y.abs_diff(other.y) <= 6
    }

    fn are_adjacent(&self, one: CreatureId, other: CreatureId) -> bool {
        let (Some(one), Some(other)) = (self.creature(one), self.creature(other)) else {
            return false;
        };
        one.position.z == other.position.z && distance(one.position, other.position) <= 1
    }

    /// Hundredths of its health a creature has left, rounded.
    fn health_left(&self, id: CreatureId) -> u32 {
        let Some(creature) = self.creature(id) else {
            return 0;
        };
        let most = u64::from(creature.max_health().max(1));
        let left = (u64::from(creature.health()) * 100 + most / 2) / most;
        u32::try_from(left).unwrap_or(100)
    }

    /// What makes all the hits of a blow better. `targets` is how many a beam
    /// goes through, zero for those beside it.
    pub(crate) fn fervor(&mut self, by: CreatureId, blow: &Blow, targets: u32) -> Fervor {
        let Some(powers) = self.powers(by) else {
            return Fervor::default();
        };
        let boost = powers.boost(blow.spell);
        let mut fervor = Fervor {
            damage: boost.damage,
            critical_chance: boost.critical_chance,
            critical_damage: boost.critical_damage,
            life_leech: boost.life_leech,
            mana_leech: 0,
        };
        let moment = self.moment(by);
        let beams = self.stage(by, Path::Sorcerer, Domain::Red);
        if BEAMS.contains(&blow.spell) && beams > 0 {
            fervor.damage += of_stage(beams, [1_000, 1_200, 1_400]) * targets.min(3);
            if blow.spell == GREAT_DEATH_BEAM {
                fervor.damage += u32::from(beams - 1) * 600;
            }
        }
        if let Some((middle, until)) = moment.field
            && until > self.now
            && let Some(here) = self.creature(by).map(Creature::position)
            && here.z == middle.z
            && distance(here, middle) <= 1
        {
            let stage = self.stage(by, Path::Paladin, Domain::Blue);
            fervor.damage += of_stage(stage, [800, 1_000, 1_200]);
        }
        let casts = blow.spell != 0 && blow.origin == Origin::Spell;
        if casts && moment.focus_until >= self.now.max(1) {
            fervor.damage += 3_500;
            // Everything the same spell hits gets it, but nothing later.
            let now = self.now;
            if let Some(moment) = self.moment_mut(by) {
                moment.focus_until = now;
            }
        }
        if blow.natural {
            let stage = self.destruction(by);
            let stance = self.creature(by).and_then(|it| it.player()?.stance);
            match blow.element {
                Element::Energy if stance == Some(Element::Energy) => {
                    fervor.critical_chance += of_stage(stage, [200, 300, 400]);
                }
                Element::Death if stance == Some(Element::Death) => {
                    fervor.critical_damage += of_stage(stage, [1_500, 2_550, 3_000]);
                }
                _ => {}
            }
        }
        fervor
    }

    /// The tiles beside a beam, and what part of the damage reaches them.
    pub(crate) fn beside_beam(
        &self,
        by: CreatureId,
        blow: &Blow,
        tiles: &[Position],
    ) -> Option<(Vec<Position>, u32)> {
        if !BEAMS.contains(&blow.spell) {
            return None;
        }
        let stage = self.stage(by, Path::Sorcerer, Domain::Red);
        let share = of_stage(stage, [25, 40, 70]);
        let from = self.creature(by)?.position;
        let ahead = direction_between(from, *tiles.first()?)?;
        let (x, y) = ahead.offset();
        let mut beside: Vec<Position> = Vec::new();
        for tile in tiles {
            for (dx, dy) in [(-y, x), (y, -x)] {
                let Some(place) = tile.offset(dx, dy, 0) else {
                    continue;
                };
                let traits = self.traits(place);
                let reaches = traits.has_ground()
                    && !traits.blocks_sight()
                    && !self.is_safe_zone(place)
                    && self.has_clear_line(from, place);
                if reaches && !tiles.contains(&place) && !beside.contains(&place) {
                    beside.push(place);
                }
            }
        }
        (share > 0).then_some((beside, share))
    }

    /// A beam makes other spells come back sooner for each it goes through.
    pub(crate) fn follow_beam(&mut self, by: CreatureId, strike: &Strike, targets: usize) {
        let spell = strike.blow.spell;
        if !BEAMS.contains(&spell) || self.stage(by, Path::Sorcerer, Domain::Red) == 0 {
            return;
        }
        let sooner = u32::try_from(targets.min(3)).unwrap_or(0) * 1_000;
        if sooner > 0 {
            self.hasten(
                by,
                sooner,
                |wait| matches!(wait, Wait::Spell(other) if !BEAMS.contains(&other)),
            );
        }
    }

    /// Resistance an attacker ignores, in whole hundredths.
    pub(crate) fn pierce(&self, by: CreatureId, element: Element) -> i32 {
        let pierces = matches!(element, Element::Physical | Element::Holy)
            && self.has_second(by, Path::Paladin)
            && self.shoots(by) == Some(false);
        if pierces { 4 } else { 0 }
    }

    /// What the gems and the avatar of a target let through.
    pub(crate) fn wheel_guard(&self, id: CreatureId, element: Element, amount: u32) -> u32 {
        let resistance = self.powers(id).map_or(0, |it| it.resistance(element));
        let through = 10_000 - i32::from(resistance);
        let through = u32::try_from(through).unwrap_or(0);
        let avatar = WHOLE - u32::from(self.avatar(id)) * 500;
        part(part(amount, through), avatar)
    }

    /// The damage of a blow after what depends on both sides. It already went
    /// through the defenses.
    pub(crate) fn temper(
        &self,
        by: Option<CreatureId>,
        target: CreatureId,
        blow: &Blow,
        fervor: Fervor,
        parts: &mut Hurt,
    ) {
        let mut more = |share: u32| {
            for (_, amount) in parts.iter_mut() {
                *amount = part(*amount, share);
            }
        };
        if fervor.damage > 0 {
            more(WHOLE + fervor.damage);
        }
        let calm = self.stage(target, Path::Knight, Domain::Blue);
        if calm > 0 && by != Some(target) {
            let less = missing_steps(calm, self.creature(target));
            let less = if self.has_shield(target) {
                less * 2
            } else {
                less
            };
            more(WHOLE - (less * 100).min(WHOLE));
        }
        let guarded = self.virtue_bonus(target, Path::Knight, (300, 400));
        if guarded > 0 {
            more(WHOLE - guarded);
        }
        let Some(by) = by.filter(|&by| by != target) else {
            return;
        };
        let party = match blow.origin {
            Origin::Melee | Origin::Ranged => self.virtue_bonus(by, Path::Paladin, (600, 800)),
            Origin::Spell => self.virtue_bonus(by, Path::Sorcerer, (600, 800)),
            _ => 0,
        };
        if party > 0 {
            more(WHOLE + party);
        }
        let Some(powers) = self.powers(by) else {
            return;
        };
        let mut flat = u32::from(powers.flat);
        if blow.origin == Origin::Melee {
            flat += self.mantra(by) * u32::from(self.ascetic(by));
        }
        for (_, amount) in parts.iter_mut().filter(|(_, amount)| *amount > 0) {
            *amount = amount.saturating_add(flat);
        }
        let mut more = |share: u32| {
            for (_, amount) in parts.iter_mut() {
                *amount = part(*amount, share);
            }
        };
        let (beside, blessed) = self.sanctuary_bonus(by, target);
        more(WHOLE + beside);
        more(WHOLE + blessed);
        let fierce = self.stage(by, Path::Knight, Domain::Blue);
        if fierce > 0 {
            let steps = missing_steps(fierce, self.creature(target));
            let held = self
                .weapon(by)
                .and_then(|(_, item, _)| self.types.get(item));
            let both = held.is_some_and(|it| it.wear == Some(Wear::BothHands));
            more(WHOLE + steps * if both { 200 } else { 100 });
        }
        let left = self.health_left(target);
        let stage = powers.mastery_of(blow.spell);
        let share = match blow.spell {
            spell if TWIN_BURSTS.contains(&spell) && left > 60 => {
                of_stage(stage, [2_000, 4_000, 6_000])
            }
            EXECUTIONERS_THROW if left <= 30 => of_stage(stage, [10_000, 12_500, 15_000]),
            // ASSUMED(15.40): the first stage is the usual damage.
            DIVINE_GRENADE => of_stage(stage, [0, 1_600, 3_200]),
            _ => 0,
        };
        more(WHOLE + share);
    }

    /// What a monk adds to who is beside it, and what its sanctuary adds to
    /// everyone.
    fn sanctuary_bonus(&self, by: CreatureId, target: CreatureId) -> (u32, u32) {
        if !self.has_second(by, Path::Monk) {
            return (0, 0);
        }
        let beside = by != target && self.are_adjacent(by, target);
        let (until, more) = self.moment(by).sanctuary;
        let blessed = if until > self.now { more } else { 0 };
        (if beside { 1_000 } else { 0 }, u32::from(blessed) * 100)
    }

    /// Mantra of everything a player wears.
    pub(crate) fn mantra(&self, id: CreatureId) -> u32 {
        let body = self.body(id).into_iter().flatten();
        let worn = body.take(usize::from(slot::STORE_INBOX)).flatten();
        worn.filter_map(|item| self.types.notes(item.type_id))
            .map(|notes| u32::from(notes.mantra))
            .sum()
    }

    /// The mantra of a player with that of the monk who guides its party. The
    /// one with the most counts, and only while it fights.
    ///
    /// ASSUMED(15.40): the whole of it, at any distance. It was announced as
    /// half while the vocation was tested, and wikis give all of it since the
    /// changes of 2026.
    #[must_use]
    pub fn shared_mantra(&self, id: CreatureId) -> u32 {
        let own = self.mantra(id);
        let guides = |id: CreatureId| {
            self.has_first(id, Path::Monk) && self.has_condition(id, Ailment::InFight)
        };
        let others = self.companions(id).filter(|&other| guides(other));
        let best = others.map(|other| self.mantra(other)).max().unwrap_or(0);
        if guides(id) && own >= best {
            return own;
        }
        own.saturating_add(best)
    }

    /// Tells the party of a monk that the mantra it shares may be another.
    pub(crate) fn show_mantra(&mut self, id: CreatureId) {
        let player = self.creature(id).and_then(Creature::player);
        if player.and_then(|it| Path::of(it.vocation)) == Some(Path::Monk) {
            for other in self.companions(id).chain([id]).collect::<Vec<_>>() {
                self.tell_once(GameEvent::SkillsChanged { id: other });
            }
        }
    }

    /// The healing of a spell or rune with what the wheel adds.
    pub(crate) fn wheel_healing(
        &mut self,
        by: CreatureId,
        target: CreatureId,
        blow: &Blow,
        amount: u32,
    ) -> u32 {
        if blow.spell == 0 {
            return amount;
        }
        let party = self.virtue_bonus(by, Path::Druid, (1_200, 1_600));
        let Some(powers) = self.powers(by) else {
            return part(amount, WHOLE + party);
        };
        let flat = u32::from(powers.flat);
        let amount = part(amount, WHOLE + powers.boost(blow.spell).heal);
        let mut amount = amount.saturating_add(flat);
        if by != target && LINKED.contains(&blow.spell) && self.has_first(by, Path::Druid) {
            self.heal(by, part(amount, 2_500), None, Origin::Spell);
        }
        amount = part(amount, WHOLE + party);
        let (beside, blessed) = self.sanctuary_bonus(by, target);
        amount = part(part(amount, WHOLE + beside), WHOLE + blessed);
        if !blow.rune && self.has_second(by, Path::Knight) {
            let more = if self.has_shield(by) { 2_000 } else { 1_000 };
            amount = part(amount, WHOLE + more);
        }
        let blessing = self.stage(by, Path::Druid, Domain::Red);
        if blessing > 0 {
            let edge = self.edge(by);
            if !blow.rune && self.chance.one_in(edge.critical_chance.into(), WHOLE) {
                amount = part(amount, WHOLE + u32::from(edge.critical_damage));
                if let Some(at) = self.creature(target).map(Creature::position) {
                    self.show_effect(at, effect::CRITICAL);
                }
            }
            if by != target {
                let more = of_stage(blessing, [500, 750, 1_000]);
                amount = match self.health_left(target) {
                    0..30 => part(amount, WHOLE + more * 2),
                    30..60 => part(amount, WHOLE + more),
                    _ => amount,
                };
            }
        }
        amount
    }

    /// After a spell was cast and paid for.
    pub(crate) fn follow_cast(&mut self, id: CreatureId, groups: [(u8, u32); 2]) {
        let focuses = groups.iter().any(|&(group, _)| group == FOCUS_GROUP);
        if focuses && self.has_second(id, Path::Sorcerer) {
            let until = self.now + FOCUS_MS;
            if let Some(moment) = self.moment_mut(id) {
                moment.focus_until = until;
            }
        }
    }

    /// A monk who spends its harmony makes a sanctuary around it.
    pub(crate) fn begin_sanctuary(&mut self, id: CreatureId, spent: u8) {
        const LASTS_MS: u64 = 5_000;
        const SANCTUARY: u16 = 49_890;
        let now = self.now;
        if spent == 0 || !self.has_second(id, Path::Monk) || self.moment(id).sanctuary.0 > now {
            return;
        }
        if let Some(moment) = self.moment_mut(id) {
            moment.sanctuary = (now + LASTS_MS, spent * 2);
        }
        if let Some(here) = self.creature(id).map(Creature::position)
            && let Some(sign) = self.create_item(SANCTUARY, 1)
        {
            // It is only there to be seen, and goes away by itself.
            let _ = self.lay_down(here, sign);
        }
    }

    /// Hundredths of the health someone gets back from the gift of life, and
    /// seconds of fighting until the next one.
    #[must_use]
    pub fn gift_of_life(&self, id: CreatureId) -> Option<(u32, u32)> {
        const HOUR: u32 = 3600;
        let stage = self.powers(id)?.stage(Domain::Green);
        (stage > 0).then(|| {
            (
                of_stage(stage, [20, 25, 30]),
                of_stage(stage, [30 * HOUR, 20 * HOUR, 10 * HOUR]),
            )
        })
    }

    /// Saves a player from a deadly wound, if it still has its gift. Returns
    /// the health it is left with.
    pub(crate) fn save_by_gift(&mut self, id: CreatureId, parts: &Hurt) -> u32 {
        let Some((share, wait)) = self.gift_of_life(id) else {
            return 0;
        };
        let total: u64 = parts.iter().map(|&(_, amount)| u64::from(amount)).sum();
        let agony = parts.iter().any(|it| it.0 == Element::Agony && it.1 > 0);
        let Some(creature) = self.creature(id) else {
            return 0;
        };
        let (left, most) = (
            u64::from(creature.health()),
            u64::from(creature.max_health()),
        );
        let survives = total >= left && (total - left) * 100 < most * u64::from(share);
        let ready = self.wheel(id).is_some_and(|wheel| wheel.gift_left == 0);
        if left == 0 || agony || !survives || !ready {
            return 0;
        }
        let here = creature.position;
        let most_mana = creature.player().map_or(0, |player| player.max_mana);
        if let Some(wheel) = self.wheel_mut(id) {
            wheel.gift_left = wait;
        }
        let part = |whole: u32| crate::combat::share(whole, share);
        let health = part(u32::try_from(most).unwrap_or(u32::MAX));
        self.tell(
            id,
            MessageKind::Event,
            "That was close! Fortunately, you were saved by the Gift of Life.",
        );
        self.celebrate_feat(id, crate::Feat::Moment(crate::Moment::SavedByGift));
        self.show_effect(here, shown::WATER_DROP);
        self.finish_healing(id, health, None);
        self.give_mana(id, part(most_mana), None);
        self.hasten(id, 60_000, |_| true);
        self.tell_once(GameEvent::GiftChanged { id });
        // What the blow had beyond its health comes out of what it got.
        let over = u32::try_from(total - left).unwrap_or(u32::MAX);
        health.saturating_sub(over).max(1)
    }

    /// Seconds until the gift of life works again, how long it takes in all
    /// and whether the time is passing.
    #[must_use]
    pub fn gift_wait(&self, id: CreatureId) -> Option<(u32, u32, bool)> {
        let (_, wait) = self.gift_of_life(id)?;
        let left = self.wheel(id)?.gift_left;
        Some((left.min(wait), wait, self.is_fighting(id)))
    }

    /// Makes some waits end sooner.
    pub(crate) fn hasten(&mut self, id: CreatureId, by: u32, chosen: impl Fn(Wait) -> bool) {
        let now = self.now;
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let mut changed = Vec::new();
        for (wait, until) in &mut player.waits {
            if chosen(*wait) && *until > now {
                *until = until.saturating_sub(by.into()).max(now);
                let left = u32::try_from(*until - now).unwrap_or(u32::MAX);
                changed.push((*wait, left));
            }
        }
        player.waits.retain(|&(_, until)| until > now);
        for (wait, left) in changed {
            self.tell_wait(id, wait, left);
        }
    }

    /// Once a second: what depends on what is around, and what comes back
    /// with time.
    pub(crate) fn review_wheel(&mut self, id: CreatureId) {
        // Premium time may have ended.
        let works = self.wheel_path(id).is_some();
        if works != self.powers(id).is_some() {
            self.refresh_wheel(id);
        }
        if self.powers(id).is_none() {
            return;
        }
        let fights = self.is_fighting(id);
        let gift = self.gift_of_life(id).is_some();
        let crowd = self.count_crowd(id, fights);
        let now = self.now;
        let Some(wheel) = self.wheel_mut(id) else {
            return;
        };
        let moment = &mut wheel.moment;
        let mut moved = std::mem::replace(&mut moment.crowd, crowd) != crowd;
        if moment.avatar_until > 0 && moment.avatar_until <= now {
            moment.avatar_until = 0;
            moved = true;
        }
        let waits = gift && wheel.gift_left > 0;
        let runs = waits && fights;
        let turned = std::mem::replace(&mut moment.gift_runs, runs) != runs;
        if runs {
            wheel.gift_left -= 1;
        }
        let ended = runs && wheel.gift_left == 0;
        if moved {
            self.tell_once(GameEvent::SkillsChanged { id });
        }
        if turned || ended {
            self.tell_once(GameEvent::GiftChanged { id });
        }
    }

    /// Monsters beside a player, as far as its wheel cares.
    fn count_crowd(&self, id: CreatureId, fights: bool) -> u8 {
        let Some(powers) = self.powers(id).filter(|powers| powers.first) else {
            return 0;
        };
        let cares = match powers.path {
            Some(Path::Knight) => fights,
            Some(Path::Paladin) => true,
            _ => false,
        };
        let Some(here) = self.creature(id).filter(|_| cares).map(Creature::position) else {
            return 0;
        };
        let around = self.creatures_around(here, 1, here.z..=here.z);
        let monsters = around.filter(|&other| {
            let master = self.creature(self.leader(other));
            self.creature(other)
                .is_some_and(|it| it.monster().is_some())
                && master.is_none_or(|it| it.player().is_none())
        });
        u8::try_from(monsters.count()).unwrap_or(u8::MAX)
    }
}

fn crowd_free(moment: Moment) -> bool {
    moment.crowd == 0
}

/// How many whole steps of health someone is missing.
fn missing_steps(stage: u8, creature: Option<&Creature>) -> u32 {
    let step = of_stage(stage, [14, 12, 10]).max(1);
    let Some(creature) = creature else { return 0 };
    let most = u64::from(creature.max_health().max(1));
    let missing = most.saturating_sub(creature.health().into());
    u32::try_from(missing * 100 / (most * u64::from(step))).unwrap_or(0)
}
