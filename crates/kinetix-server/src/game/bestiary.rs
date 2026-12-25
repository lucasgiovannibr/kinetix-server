// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The bestiary and the charms, as their windows show them.

use std::collections::BTreeMap;

use kinetix_core::Element;
use kinetix_game::{Beast, Charm, CharmOrder, CreatureId, MonsterKind, OwnCharm, World};
use kinetix_protocol::{
    self as protocol, BeastView, BestiaryAction, CharmTarget, CharmView, LootView, RaceView,
    TrackedView,
};

use super::{Game, session::Session};

impl Game {
    pub fn act_on_bestiary(&mut self, id: CreatureId, action: BestiaryAction) {
        let mut world = self.world.borrow_mut();
        let charm = |number| Charm::numbered(number);
        let order = match action {
            BestiaryAction::ImproveCharm(number) => charm(number).map(CharmOrder::Improve),
            BestiaryAction::AssignCharm {
                charm: number,
                race,
            } => charm(number).map(|charm| CharmOrder::Assign { charm, race }),
            BestiaryAction::RemoveCharm(number) => charm(number).map(CharmOrder::Remove),
            BestiaryAction::ResetCharms => Some(CharmOrder::ResetAll),
            BestiaryAction::Track { race, on } => return world.track_beast(id, race, on),
            BestiaryAction::Open
            | BestiaryAction::ListClass(_)
            | BestiaryAction::ListRaces(_)
            | BestiaryAction::Show(_) => {
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    show(session, &world, id, action);
                }
                return;
            }
        };
        if let Some(order) = order {
            world.order_charm(id, order);
        }
    }
}

fn show(session: &mut Session, world: &World, id: CreatureId, action: BestiaryAction) {
    match action {
        BestiaryAction::Open => {
            let mut classes: BTreeMap<u8, (&str, u16, u16)> = BTreeMap::new();
            for (beast, _) in world.beasts() {
                let class = classes.entry(beast.group).or_insert((&beast.class, 0, 0));
                class.1 += 1;
                class.2 += u16::from(world.beast_stage(id, beast.race) > 0);
            }
            let classes: Vec<_> = classes.into_values().collect();
            session.write(|writer| protocol::bestiary_classes(writer, &classes));
            write_charms(session, world, id);
        }
        BestiaryAction::ListClass(class) => {
            let races = world.beasts().filter(|(beast, _)| *beast.class == *class);
            let races: Vec<_> = races
                .map(|(beast, _)| race_view(world, id, beast))
                .collect();
            if !races.is_empty() {
                let masteries = world.animus_count(id);
                session.write(|writer| {
                    protocol::bestiary_races(writer, &class, &races, masteries);
                });
            }
        }
        BestiaryAction::ListRaces(mut wanted) => {
            wanted.sort_unstable();
            wanted.dedup();
            let beasts = wanted
                .iter()
                .filter_map(|&race| world.beast(race)?.beast.as_deref());
            let views = beasts.map(|beast| race_view(world, id, beast));
            let known: Vec<_> = views.filter(|view| view.stage > 0).collect();
            let masteries = world.animus_count(id);
            session.write(|writer| protocol::bestiary_races(writer, "", &known, masteries));
        }
        BestiaryAction::Show(race) => {
            let kind = world.beast(race);
            if let Some((kind, beast)) = kind.and_then(|kind| Some((kind, kind.beast.as_deref()?)))
            {
                let view = beast_view(world, id, kind, beast);
                session.write(|writer| protocol::bestiary_page(writer, &view));
            }
        }
        _ => {}
    }
}

fn race_view(world: &World, id: CreatureId, beast: &Beast) -> RaceView {
    RaceView {
        race: beast.race,
        stage: world.beast_stage(id, beast.race),
        stars: beast.stars,
        occurrence: beast.occurrence,
        mastery: world.animus_bonus(id, beast.race),
        warden: world.has_defeated_warden(id, beast.race),
    }
}

/// How rare something is, by its chance in thousandths of a percent.
fn rarity(chance: u32) -> u8 {
    match chance {
        0..200 => 4,
        200..1_000 => 3,
        1_000..5_000 => 2,
        5_000..25_000 => 1,
        _ => 0,
    }
}

fn beast_view(world: &World, id: CreatureId, kind: &MonsterKind, beast: &Beast) -> BeastView {
    let kills = world.hunts(id).map_or(0, |hunts| hunts.kills(beast.race));
    let stage = beast.stage(kills);
    let loot = kind.loot.iter().map(|drop| {
        let rarity = rarity(drop.chance);
        // The rarer, the later it is known.
        let known = match stage {
            0 | 1 => false,
            2 => rarity < 2,
            3 => rarity < 3,
            _ => true,
        };
        let name = || world.item_types().name(drop.type_id).to_owned();
        LootView {
            known: known.then(|| (drop.type_id, name())),
            rarity,
            many: drop.count.1 > 1,
        }
    });
    let elements = [
        Element::Physical,
        Element::Fire,
        Element::Earth,
        Element::Energy,
        Element::Ice,
        Element::Holy,
        Element::Death,
        Element::Healing,
    ];
    // A small number of hundredths.
    #[allow(clippy::cast_possible_truncation)]
    let mitigation = (kind.mitigation * 100.0).round() as i32;
    BeastView {
        race: beast.race,
        class: beast.class.to_string(),
        stage,
        mastery: world.animus_bonus(id, beast.race),
        masteries: world.animus_count(id),
        warden: world.has_defeated_warden(id, beast.race),
        kills,
        steps: steps(beast),
        stars: beast.stars,
        occurrence: beast.occurrence,
        loot: loot.collect(),
        charm_points: beast.points,
        attacks: match (kind.hostile, kind.distance) {
            (false, _) => 2,
            (true, 0 | 1) => 0,
            _ => 1,
        },
        health: kind.max_health,
        experience: u32::try_from(kind.experience).unwrap_or(u32::MAX),
        speed: kind.speed,
        armor: u16::try_from(kind.armor).unwrap_or(u16::MAX),
        mitigation,
        elements: elements.map(|element| 100 - i16::from(kind.resistances.get(element))),
        places: beast.places.to_string(),
    }
}

fn steps(beast: &Beast) -> [u16; 3] {
    beast
        .steps
        .map(|step| u16::try_from(step).unwrap_or(u16::MAX))
}

/// The charms, what may get one and what there is to buy them with.
pub fn write_charms(session: &mut Session, world: &World, id: CreatureId) {
    let Some(hunts) = world.hunts(id) else { return };
    let price = world.charm_removal_price(id);
    let charms: Vec<_> = hunts
        .owned()
        .map(|(charm, OwnCharm { tier, race })| CharmView {
            charm: charm as u8,
            tier,
            used: (race != 0).then_some((race, price)),
        })
        .collect();
    let targets = hunts.tallies.keys().filter_map(|&race| {
        let stage = world.beast_stage(id, race);
        let used = |major| {
            let owned = hunts.owned();
            let mut used =
                owned.filter(|(charm, own)| own.race == race && charm.is_major() == major);
            used.next().is_some()
        };
        let (major, minor) = (used(true), used(false));
        // Whatever has both has no room for more.
        (stage >= 3 && !(major && minor)).then_some(CharmTarget {
            race,
            only_minor: stage < 4,
            charmed: (major || minor).then_some(major),
        })
    });
    let targets: Vec<_> = targets.collect();
    let free = world.free_charm_places(id);
    let reset = world.charm_reset_price(id);
    session.write(|writer| protocol::charms(writer, reset, &charms, free, &targets));
    write_funds(session, world, id);
}

pub fn write_funds(session: &mut Session, world: &World, id: CreatureId) {
    let Some(hunts) = world.hunts(id) else { return };
    let (points, echoes) = (hunts.charm_points(), hunts.charm_echoes());
    let funds = [points.left, echoes.left, points.earned, echoes.earned];
    session.write(|writer| protocol::charm_funds(writer, funds));
}

pub fn write_tracked(session: &mut Session, world: &World, id: CreatureId) {
    let Some(hunts) = world.hunts(id) else { return };
    let tracked = hunts.tallies.iter().filter(|(_, tally)| tally.tracked);
    let views = tracked.filter_map(|(&race, tally)| {
        let beast = world.beast(race)?.beast.as_deref()?;
        Some(TrackedView {
            race,
            kills: tally.kills,
            steps: steps(beast),
            complete: beast.stage(tally.kills) == 4,
        })
    });
    let views: Vec<_> = views.collect();
    session.write(|writer| protocol::tracked_beasts(writer, false, &views));
    let bosses = hunts.tallies.iter().filter(|(_, tally)| tally.tracked);
    let bosses = bosses.filter_map(|(&race, tally)| {
        let rank = world.boss(race)?.boss?.rank;
        Some(TrackedView {
            race,
            kills: tally.kills,
            steps: rank
                .steps()
                .map(|step| u16::try_from(step).unwrap_or(u16::MAX)),
            complete: rank.stage(tally.kills) == 3,
        })
    });
    let bosses: Vec<_> = bosses.collect();
    session.write(|writer| protocol::tracked_beasts(writer, true, &bosses));
}
