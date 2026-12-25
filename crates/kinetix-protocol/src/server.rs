// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Messages sent to a client inside the world. Each function appends one
//! message; several can share a frame.

use kinetix_core::{COIN_PACK, Direction, Position};

use crate::{
    map::Area,
    thing::{CreatureView, Knowledge},
    wire::Writer,
};

/// First messages of a session: who the player is and the client's own setup.
/// `stances` tells whether players choose whom they reach, and
/// `exiva_options` whether they choose who may find them.
pub fn enter_world(writer: &mut Writer, player: u32, stances: bool, exiva_options: bool) {
    /// Length of a server tick, in milliseconds.
    const BEAT: u16 = 50;
    writer.u8(0x17).u32(player).u16(BEAT);
    // Constants of the speed formula, which the client applies by itself.
    writer.decimal(857_360, 3);
    writer.decimal(261_290, 3);
    writer.decimal(-4_795_010, 3);
    // Optional PvP frames and expert mode.
    writer.bool(stances).bool(stances);
    // Store image address, coin package size and exiva options.
    writer.text("").u16(COIN_PACK).bool(exiva_options);
    // Bug reports: 1 would turn them off.
    writer.u8(0x1A).u8(0);
}

/// Time of the day in the world.
pub fn tibia_time(writer: &mut Writer, hour: u8, minute: u8) {
    writer.u8(0xEF).u8(hour).u8(minute);
}

/// Moves the client from the login screen into the world and sends the whole
/// surroundings of the player.
pub fn full_map(
    writer: &mut Writer,
    center: Position,
    entering: bool,
    tile: impl FnMut(&mut Writer, Position) -> bool,
) {
    if entering {
        writer.u8(0x0A).u8(0x0F);
    }
    writer.u8(0x64).position(center);
    Area::whole(center).write(writer, tile);
}

/// The tiles that come into view after a step on the same floor.
pub fn map_after_step(
    writer: &mut Writer,
    from: Position,
    to: Position,
    mut tile: impl FnMut(&mut Writer, Position) -> bool,
) {
    // The client moves its center one axis at a time: first y, still at the
    // old x, and then x.
    let halfway = Position { y: to.y, ..from };
    if to.y < from.y {
        writer.u8(0x65);
        Area::north_row(halfway).write(writer, &mut tile);
    } else if to.y > from.y {
        writer.u8(0x67);
        Area::south_row(halfway).write(writer, &mut tile);
    }
    if to.x > from.x {
        writer.u8(0x66);
        Area::east_column(to).write(writer, &mut tile);
    } else if to.x < from.x {
        writer.u8(0x68);
        Area::west_column(to).write(writer, &mut tile);
    }
}

pub fn thing_added(
    writer: &mut Writer,
    position: Position,
    index: u8,
    creature: &CreatureView<'_>,
    knowledge: Knowledge,
) {
    writer.u8(0x6A).position(position).u8(index);
    writer.creature(creature, knowledge);
}

pub fn thing_removed(writer: &mut Writer, position: Position, index: u8) {
    writer.u8(0x6C).position(position).u8(index);
}

pub fn creature_moved(writer: &mut Writer, from: Position, index: u8, to: Position) {
    writer.u8(0x6D).position(from).u8(index).position(to);
}

pub fn creature_turned(
    writer: &mut Writer,
    position: Position,
    index: u8,
    creature: &CreatureView<'_>,
) {
    writer.u8(0x6B).position(position).u8(index);
    writer.u16(0x63).u32(creature.id);
    writer.direction(creature.direction).bool(creature.blocks);
}

/// Refuses a step: the client goes back to where it was, facing `direction`.
pub fn snap_back(writer: &mut Writer, direction: Direction) {
    writer.u8(0xB5).direction(direction);
}

pub fn world_light(writer: &mut Writer, level: u8, color: u8) {
    writer.u8(0x82).u8(level).u8(color);
}

pub fn creature_light(writer: &mut Writer, creature: u32, level: u8, color: u8) {
    writer.u8(0x8D).u32(creature).u8(level).u8(color);
}

/// What adds to the experience, in hundredths, and its seconds left.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct BoostView {
    pub low_level: u16,
    pub store: (u16, u16),
    pub daily: (u16, u16),
    pub calendar: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub health: u32,
    pub max_health: u32,
    /// In hundredths of an ounce.
    pub free_capacity: u32,
    pub experience: u64,
    pub level: u16,
    /// Progress to the next level, in hundredths of a percent.
    pub level_progress: u16,
    pub mana: u32,
    pub max_mana: u32,
    pub soul: u8,
    pub stamina_minutes: u16,
    pub base_speed: u16,
    pub offline_training_minutes: u16,
    /// What the server gives, in hundredths.
    pub experience_rate: u16,
    /// What is left of it after a long hunt, or more when rested.
    pub stamina_rate: u16,
    pub boosts: BoostView,
    pub food_seconds: u16,
    /// What is left of the magic shield, and all it had.
    pub shield: (u32, u32),
}

pub fn stats(writer: &mut Writer, stats: &Stats) {
    writer.u8(0xA0).u32(stats.health).u32(stats.max_health);
    writer.u32(stats.free_capacity).u64(stats.experience);
    writer.u16(stats.level).u16(stats.level_progress);
    // Experience rates: base, low level, store and stamina.
    let boosts = &stats.boosts;
    writer.u16(stats.experience_rate).u16(boosts.low_level);
    writer.u16(boosts.store.0);
    writer.u16(stats.stamina_rate);
    writer.u32(stats.mana).u32(stats.max_mana).u8(stats.soul);
    writer.u16(stats.stamina_minutes).u16(stats.base_speed);
    // Seconds of food left.
    writer
        .u16(stats.food_seconds)
        .u16(stats.offline_training_minutes);
    // Store boost: seconds left, and whether it can be bought.
    writer.u16(boosts.store.1).bool(false);
    // Mana shield: left and total.
    writer.u32(stats.shield.0).u32(stats.shield.1);
    // Daily reward boost, its seconds and the calendar bonus.
    writer.u16(boosts.daily.0).u16(boosts.daily.1);
    writer.u16(boosts.calendar);
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skill {
    /// With everything that changes it.
    pub level: u16,
    pub base: u16,
    /// The base with what loyalty adds.
    pub loyal: u16,
    /// Progress to the next level, in hundredths of a percent.
    pub progress: u16,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skills {
    pub magic: Skill,
    /// Fist, club, sword, axe, distance, shielding and fishing.
    pub weapons: [Skill; 7],
    /// In hundredths of an ounce.
    pub capacity: u32,
    /// Added by the level to all damage and healing.
    pub flat_bonus: u16,
    /// The most a common attack does, and its element as the client numbers
    /// them.
    pub attack: (u16, u8),
    /// How much of it is of another element, in hundredths of a percent.
    pub converted: (u16, u8),
    /// Life leech, mana leech, critical chance and critical damage, in
    /// hundredths of a percent.
    pub edge: [u16; 4],
    pub defense: u16,
    pub armor: u16,
    pub mantra: u16,
    /// These too are in hundredths of a percent.
    pub onslaught: u16,
    pub mitigation: u16,
    pub dodge: u16,
    pub momentum: u16,
    pub transcendence: u16,
    pub amplification: u16,
}

pub fn skills(writer: &mut Writer, skills: &Skills) {
    writer.u8(0xA1);
    for skill in [skills.magic].iter().chain(&skills.weapons) {
        // Current, base and base with loyalty bonus.
        writer.u16(skill.level).u16(skill.base).u16(skill.loyal);
        writer.u16(skill.progress);
    }
    // Magic level bonuses by element.
    writer.u8(0);
    // Total and base capacity.
    // ASSUMED(15.40): the layout taken from the official client stops at the
    // first of these; the rest was only seen in OTClient and Canary.
    writer.u32(skills.capacity).u32(skills.capacity);
    writer.u16(skills.flat_bonus);
    writer.u16(skills.attack.0).u8(skills.attack.1);
    writer.decimal(skills.converted.0.into(), 4);
    writer.u8(skills.converted.1);
    for part in skills.edge {
        writer.decimal(part.into(), 4);
    }
    writer.decimal(skills.onslaught.into(), 4);
    writer.u16(skills.defense).u16(skills.armor);
    writer.u16(skills.mantra);
    writer.decimal(skills.mitigation.into(), 4);
    // Reflection comes after it.
    writer.decimal(skills.dodge.into(), 4).u16(0);
    // Resistances.
    writer.u8(0);
    for part in [skills.momentum, skills.transcendence, skills.amplification] {
        writer.decimal(part.into(), 4);
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Basics {
    /// Unix time when premium ends; zero without premium.
    pub premium_until: u32,
    pub vocation: u8,
    pub magic_shield: bool,
}

/// `spells` are those the character knows.
pub fn basic_data(writer: &mut Writer, basics: Basics, spells: &[u16]) {
    writer.u8(0x9F).bool(basics.premium_until != 0);
    writer.u32(basics.premium_until).u8(basics.vocation);
    // Whether the character left the beginners' island, which opens Prey.
    writer.bool(basics.vocation != 0);
    let count = u16::try_from(spells.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for &spell in spells.iter().take(count.into()) {
        writer.u16(spell);
    }
    writer.bool(basics.magic_shield);
}

/// Conditions shown beside the inventory, as a bit set, and which of the taints
/// of Bakragore there is: 1 to 10, or none.
pub fn player_states(writer: &mut Writer, states: u64, taint: u8) {
    writer.u8(0xA2).u64(states).u8(taint);
}

/// Combat controls.
pub fn tactics(writer: &mut Writer, chases: bool, secure: bool, pvp: u8) {
    writer.u8(0xA7).bool(chases).bool(secure).u8(pvp);
}

pub fn ping(writer: &mut Writer) {
    writer.u8(0x1D);
}

pub fn ping_back(writer: &mut Writer) {
    writer.u8(0x1E);
}

/// Asks what to train while away.
pub fn training_choice(writer: &mut Writer) {
    writer.u8(0x1B);
}

/// Sends the client back to the character list, and tells it whether the
/// character went to train.
pub fn session_ended(writer: &mut Writer, trains: bool) {
    writer.u8(0x18).bool(trains);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(write: impl FnOnce(&mut Writer)) -> usize {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes().len()
    }

    /// Sizes from the layouts of the 15.40 client. A field with the wrong size
    /// would make the client misread everything after it.
    #[test]
    fn fixed_messages_have_the_size_the_client_reads() {
        let login = 1 + 4 + 2 + 3 * 5 + 1 + 1 + 2 + 2 + 1;
        assert_eq!(length(|w| enter_world(w, 1, true, true)), login + 2);
        let experience = 4 + 4 + 4 + 8 + 2 + 2 + 4 * 2;
        let body = 4 + 4 + 1 + 5 * 2 + 2 + 1 - 2 + 4 + 4 + 3 * 2;
        assert_eq!(
            length(|w| stats(w, &Stats::default())),
            1 + experience + body
        );
        let skill_levels = 8 * 8 + 1 + 4 + 4;
        let combat = 2 + 2 + 1 + 5 + 1 + 5 * 5 + 3 * 2 + 5 + 5 + 2 + 1 + 3 * 5;
        assert_eq!(
            length(|w| skills(w, &Skills::default())),
            1 + skill_levels + combat
        );
        assert_eq!(
            length(|w| basic_data(w, Basics::default(), &[1, 2])),
            1 + 1 + 4 + 1 + 1 + 2 + 2 * 2 + 1
        );
        assert_eq!(length(|w| player_states(w, 0, 0)), 1 + 8 + 1);
    }

    #[test]
    fn a_diagonal_step_sends_the_row_at_the_old_column_first() {
        let from = Position::new(100, 100, 7);
        let to = Position::new(101, 99, 7);
        let mut rows = Vec::new();
        let mut writer = Writer::default();
        map_after_step(&mut writer, from, to, |_, position| {
            if position.z == 7 {
                rows.push((position.x, position.y));
            }
            false
        });
        let bytes = writer.into_bytes();
        assert_eq!(bytes[0], 0x65);
        assert_eq!((rows[0], rows[17]), ((92, 93), (109, 93)));
        assert_eq!((rows[18], rows[31]), ((110, 93), (110, 106)));
        assert_eq!(rows.len(), 18 + 14);
    }
}
