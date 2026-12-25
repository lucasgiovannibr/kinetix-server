// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a client is shown about bodies: health, conditions, skills and blows.

use kinetix_core::Element;
use kinetix_game::{
    Ailment, Creature, CreatureId, Dealt, EchoMark, Frame, Player, Skull, Tactics, TierPower, Toll,
    Virtue, World, flat_bonus, level_progress,
};
use kinetix_protocol::{
    self as protocol, BoostView, Counted, DeathWindow, EchoView, IconView, Monk, Skills, Stats,
    Writer,
};

use super::session::Session;

fn small(value: u32) -> u16 {
    u16::try_from(value).unwrap_or(u16::MAX)
}

pub fn write_stats(session: &mut Session, world: &World, id: CreatureId) {
    if let Some(stats) = stats_of(world, id) {
        session.write(|writer| protocol::stats(writer, &stats));
    }
}

/// The boosts of a player as the client shows them: with the rate of the world.
pub fn boosts_of(player: &Player, rate: u16, head_start: u16) -> BoostView {
    let boosts = player.boosts();
    let shown = |percent: u16| small(u32::from(percent) * u32::from(rate) / 100);
    // One with time left and nothing in it is shown as waiting.
    let timed = |(percent, seconds): (u16, u16)| {
        let works = seconds > 0 && !boosts.paused;
        (if works { shown(percent) } else { 0 }, seconds)
    };
    BoostView {
        low_level: shown(head_start),
        store: timed(boosts.store),
        daily: timed(boosts.daily),
        calendar: shown(boosts.calendar),
    }
}

fn stats_of(world: &World, id: CreatureId) -> Option<Stats> {
    let creature = world.creature(id)?;
    let player = creature.player()?;
    let food = world.food_left(id);
    let (experience_rate, stamina_rate) = world.experience_rates(id);
    Some(Stats {
        health: creature.health(),
        max_health: creature.max_health(),
        free_capacity: world.free_capacity(id),
        experience: player.experience,
        level: small(player.level),
        level_progress: level_progress(player.level, player.experience),
        mana: player.mana,
        max_mana: player.max_mana,
        soul: player.soul,
        stamina_minutes: player.stamina_minutes,
        base_speed: creature.speed,
        offline_training_minutes: player.offline_training_minutes,
        experience_rate,
        stamina_rate,
        boosts: boosts_of(player, experience_rate, world.head_start(id)),
        food_seconds: u16::try_from(food).unwrap_or(u16::MAX),
        shield: world.magic_shield(id).unwrap_or_default(),
    })
}

/// Elements as the client numbers them.
pub fn client_element(element: Element) -> u8 {
    match element {
        Element::Physical => 0,
        Element::Fire => 1,
        Element::Earth => 2,
        Element::Energy => 3,
        Element::Ice => 4,
        Element::Holy => 5,
        Element::Death => 6,
        Element::Healing => 7,
        Element::Drown => 8,
        Element::LifeDrain => 9,
        Element::ManaDrain => 10,
        Element::Agony => 11,
        Element::Pure | Element::Neutral => 12,
    }
}

pub fn write_skills(session: &mut Session, world: &World, id: CreatureId) {
    if let Some(player) = world.creature(id).and_then(Creature::player) {
        let skills = skills_of(world, id, player);
        session.write(|writer| protocol::skills(writer, &skills));
    }
}

/// Magic and then the other skills.
pub fn levels_of(
    world: &World,
    id: CreatureId,
    player: &Player,
) -> (protocol::Skill, [protocol::Skill; 7]) {
    let magic = protocol::Skill {
        level: world.magic_level(id),
        base: player.magic.level,
        loyal: player.loyal_level(None),
        progress: player.magic_progress(),
    };
    let mut index = 0;
    let skills = player.skills.map(|skill| {
        let shown = protocol::Skill {
            level: world.skill_level(id, index),
            base: skill.level,
            loyal: player.loyal_level(Some(index)),
            progress: player.skill_progress(index),
        };
        index += 1;
        shown
    });
    (magic, skills)
}

fn skills_of(world: &World, id: CreatureId, player: &Player) -> Skills {
    let (magic, weapons) = levels_of(world, id, player);
    let facts = world.weapon_facts(id);
    let (element, part) = facts.element.unwrap_or_default();
    let converted = u32::from(part) * 10_000 / u32::from(facts.attack.max(1));
    let edge = world.edge(id);
    let tier = |power| small(world.whole_tier_chance(id, power));
    let powers = world.wheel(id).map(kinetix_game::Wheel::powers);
    Skills {
        magic,
        weapons,
        capacity: player.capacity,
        flat_bonus: small(flat_bonus(player.level)),
        attack: (
            small(world.weapon_damage(id)),
            client_element(Element::Physical),
        ),
        converted: (small(converted), client_element(element)),
        edge: [
            edge.life_leech,
            edge.mana_leech,
            edge.critical_chance,
            edge.critical_damage,
        ],
        defense: small(world.defense(id)),
        armor: small(world.armor(id)),
        mantra: small(world.shared_mantra(id)),
        onslaught: tier(TierPower::Onslaught),
        // Smaller than ten thousand.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        mitigation: (world.mitigation(id) * 100.0).round().max(0.0) as u16,
        dodge: tier(TierPower::Ruse) + powers.map_or(0, |it| it.dodge),
        momentum: tier(TierPower::Momentum) + powers.map_or(0, |it| it.momentum),
        transcendence: tier(TierPower::Transcendence),
        amplification: tier(TierPower::Amplification),
    }
}

/// The icon of a condition beside the inventory, by its bit.
fn icon_of(kind: Ailment, limited_shield: bool) -> Option<u8> {
    Some(match kind {
        Ailment::Poison => 0,
        Ailment::Fire => 1,
        Ailment::Energy => 2,
        Ailment::Drunk => 3,
        Ailment::ManaShield if limited_shield => 26,
        Ailment::ManaShield => 4,
        Ailment::Paralyze => 5,
        Ailment::Haste => 6,
        Ailment::InFight => 7,
        Ailment::Drown => 8,
        Ailment::Freezing => 9,
        Ailment::Dazzled => 10,
        Ailment::Cursed => 11,
        Ailment::Bleeding => 15,
        Ailment::LesserHex => 16,
        Ailment::IntenseHex => 17,
        Ailment::GreaterHex => 18,
        Ailment::Rooted => 19,
        Ailment::Feared => 20,
        Ailment::Agony => 27,
        Ailment::Powerless => 28,
        _ => return None,
    })
}

/// Conditions and places a player is in, as the client shows them.
pub fn write_states(session: &mut Session, world: &World, id: CreatureId) {
    const FIGHT: u64 = 1 << 7;
    const BUFF: u64 = 1 << 12;
    const LOCKED: u64 = 1 << 13;
    const SAFE: u64 = 1 << 14;
    const FIRST_TAINT: u32 = 21;
    let Some(creature) = world.creature(id) else {
        return;
    };
    let limited_shield = world.magic_shield(id).is_some();
    let (mut states, mut taint) = (0, 0);
    for condition in creature.conditions() {
        if let Some(bit) = icon_of(condition.kind, limited_shield) {
            states |= 1 << bit;
        }
        if condition.is_buff {
            states |= BUFF;
        }
        if condition.kind == Ailment::GoshnarTaint && (1..=5).contains(&condition.variant) {
            states |= 1 << (FIRST_TAINT + condition.variant - 1);
        }
        if condition.kind == Ailment::Bakragore && (1..=10).contains(&condition.variant) {
            taint = u8::try_from(condition.variant).unwrap_or(0);
        }
    }
    let safe = world.is_safe_zone(creature.position());
    let rests = world.is_resting_area(creature.position());
    if safe {
        states = states & !FIGHT | SAFE;
    }
    if creature.player().is_some_and(Player::is_locked) {
        states = states & !FIGHT | LOCKED;
    }
    session.write(|writer| {
        protocol::player_states(writer, states, taint);
        protocol::resting(writer, rests);
    });
}

pub fn write_monk(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let virtue = match player.virtue {
        Virtue::None => None,
        Virtue::Harmony => Some(274),
        Virtue::Justice => Some(275),
        Virtue::Sustain => Some(276),
    };
    let (harmony, serene) = (player.harmony, world.is_serene(id));
    session.write(|writer| {
        protocol::monk(writer, Monk::Harmony(harmony));
        protocol::monk(writer, Monk::Serene(serene));
        protocol::monk(writer, Monk::Virtue(virtue));
    });
}

pub fn write_unjustified(session: &mut Session, world: &World, id: CreatureId) {
    const DAY: u64 = 24 * 60 * 60;
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let [(day, day_left), (week, week_left), (month, month_left)] = world.unjustified(id);
    let days = if player.skull >= Skull::Red {
        let left = player.skull_until.saturating_sub(world.unix_time());
        u8::try_from(left.div_ceil(DAY)).unwrap_or(u8::MAX)
    } else {
        0
    };
    let kills = [day, day_left, week, week_left, month, month_left];
    session.write(|writer| protocol::unjustified(writer, kills, days));
}

/// In how many fights with players it is.
pub fn write_fights(session: &mut Session, world: &World, id: CreatureId) {
    if world.realm.has_stances() {
        let count = world.count_fights(id);
        session.write(|writer| protocol::open_fights(writer, count));
    }
}

/// The color of the frame a player sees around someone.
/// ASSUMED(15.40): the shades are those of Canary; the manual only names
/// yellow, orange and brown.
pub fn frame_color(world: &World, viewer: CreatureId, id: CreatureId) -> u8 {
    match world.frame_seen(viewer, id) {
        Frame::None => 0xFF,
        Frame::Own => 210,
        Frame::Friends => 198,
        Frame::Others => 78,
    }
}

pub fn write_tactics(session: &mut Session, world: &World, id: CreatureId) {
    if let Some(player) = world.creature(id).and_then(Creature::player) {
        let Tactics {
            chases,
            secure,
            pvp: _,
        } = player.tactics;
        let pvp = world.stance(id) as u8;
        session.write(|writer| protocol::tactics(writer, chases, secure, pvp));
    }
}

pub fn icons_seen(world: &World, viewer: CreatureId, id: CreatureId) -> Vec<IconView> {
    let icons = world.icons_seen(viewer, id).into_iter();
    let icons = icons.map(|icon| IconView {
        icon: icon.icon,
        category: icon.category,
        count: icon.count,
    });
    icons.collect()
}

pub fn echo_seen(creature: &Creature) -> Option<EchoView> {
    creature.echo_mark().map(|mark| match mark {
        EchoMark::Warden => EchoView::Warden,
        EchoMark::Empowered => EchoView::Empowered,
    })
}

pub fn write_icons(session: &mut Session, world: &World, viewer: CreatureId, id: CreatureId) {
    if let Some(number) = world.creature(id).map(Creature::number) {
        let icons = icons_seen(world, viewer, id);
        session.write(|writer| protocol::creature_icons(writer, number, &icons));
    }
}

/// Where someone stands in what is told.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Doer,
    Victim,
    Both,
    Witness,
}

fn side_of(viewer: CreatureId, dealt: &Dealt) -> Side {
    let does = dealt.by.as_ref().is_some_and(|by| by.id == viewer);
    match (does, dealt.victim.id == viewer) {
        (true, true) => Side::Both,
        (true, false) => Side::Doer,
        (false, true) => Side::Victim,
        (false, false) => Side::Witness,
    }
}

fn capital(text: &str) -> String {
    let mut letters = text.chars();
    let first = letters.next().map(|first| first.to_uppercase());
    first.into_iter().flatten().chain(letters).collect()
}

fn units(amount: u32, one: &str) -> String {
    if amount == 1 {
        format!("{amount} {one}")
    } else {
        format!("{amount} {one}s")
    }
}

fn write_amounts(writer: &mut Writer, kind: Counted, dealt: &Dealt, text: &str) {
    let amounts = dealt.amounts.map(|(amount, color)| (amount.into(), color));
    protocol::counted(writer, kind, dealt.position, amounts, text);
}

/// ASSUMED(15.40): these texts come from Canary; the client only shows them.
pub fn write_blow(session: &mut Session, viewer: CreatureId, dealt: &Dealt) {
    let amount = dealt.amounts.iter().map(|&(amount, _)| amount).sum();
    let lost = if dealt.mana {
        format!("{amount} mana")
    } else {
        units(amount, "hitpoint")
    };
    let attack = match dealt.mark.critical {
        true => "critical attack",
        false => "attack",
    };
    let charm = dealt
        .mark
        .charm
        .map(|it| it.name().to_lowercase() + " charm");
    let onslaught = dealt.mark.onslaught.then(|| "Onslaught".into());
    let notes: Vec<String> = charm.into_iter().chain(onslaught).collect();
    let note = match notes.is_empty() {
        true => String::new(),
        false => format!(" ({})", notes.join(", ")),
    };
    let victim = capital(&dealt.victim.described);
    let by = dealt.by.as_ref().map(|by| &by.described);
    let (kind, text) = match (side_of(viewer, dealt), by) {
        (Side::Doer, _) => (
            Counted::Dealt,
            format!("{victim} loses {lost} due to your {attack}.{note}"),
        ),
        (Side::Both, _) => (
            Counted::Received,
            format!("You lose {lost} due to your own attack."),
        ),
        (Side::Victim, Some(by)) => (
            Counted::Received,
            format!("You lose {lost} due to an attack by {by}."),
        ),
        (Side::Victim, None) => (Counted::Received, format!("You lose {lost}.")),
        (Side::Witness, Some(by)) => (
            Counted::DealtByOthers,
            format!("{victim} loses {lost} due to an attack by {by}."),
        ),
        (Side::Witness, None) => (Counted::DealtByOthers, format!("{victim} loses {lost}.")),
    };
    session.write(|writer| write_amounts(writer, kind, dealt, &text));
}

pub fn write_healing(session: &mut Session, viewer: CreatureId, dealt: &Dealt) {
    let amount = dealt.amounts.iter().map(|&(amount, _)| amount).sum();
    let gained = if dealt.mana {
        format!("{amount} mana")
    } else {
        units(amount, "hitpoint")
    };
    let mine = if dealt.mana {
        Counted::Mana
    } else {
        Counted::Healed
    };
    let victim = capital(&dealt.victim.described);
    let by = dealt.by.as_ref().map(|by| &by.described);
    let (kind, text) = match (side_of(viewer, dealt), by) {
        (Side::Both, _) => (mine, format!("You heal yourself for {gained}.")),
        (Side::Doer, _) => (
            mine,
            format!("You heal {} for {gained}.", dealt.victim.described),
        ),
        (Side::Victim, Some(by)) => (mine, format!("You were healed by {by} for {gained}.")),
        (Side::Victim, None) => (mine, format!("You were healed for {gained}.")),
        (Side::Witness, Some(by)) => (
            Counted::HealedByOthers,
            format!("{victim} was healed by {by} for {gained}."),
        ),
        (Side::Witness, None) => (
            Counted::HealedByOthers,
            format!("{victim} was healed for {gained}."),
        ),
    };
    session.write(|writer| write_amounts(writer, kind, dealt, &text));
}

pub fn write_death(session: &mut Session, world: &World, id: CreatureId) {
    let (window, costs) = match world.last_toll(id) {
        Toll::Part(part) => (DeathWindow::Regular(part), true),
        Toll::Blessed => (DeathWindow::Blessed, false),
        Toll::Free => (DeathWindow::NoPenalty, false),
    };
    // What an earlier death took does not belong in this window.
    let can_redeem = costs && world.can_redeem(id);
    session.write(|writer| protocol::dead(writer, window, can_redeem));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts_are_well_written() {
        assert_eq!(capital("a rat"), "A rat");
        assert_eq!(capital(""), "");
        assert_eq!(units(1, "hitpoint"), "1 hitpoint");
        assert_eq!(units(20, "hitpoint"), "20 hitpoints");
    }
}
