// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Messages about fighting and about what changes on a creature.

use kinetix_core::{Outfit, Position};

use crate::{
    thing::{CreatureView, EchoView, IconView, Knowledge},
    wire::Writer,
};

pub fn creature_health(writer: &mut Writer, creature: u32, percent: u8) {
    writer.u8(0x8C).u32(creature).u8(percent);
}

pub fn creature_outfit(writer: &mut Writer, creature: u32, outfit: Outfit) {
    writer.u8(0x8E).u32(creature).outfit(outfit);
}

/// The speed without anything that changes it, and the one it has.
pub fn creature_speed(writer: &mut Writer, creature: u32, base: u16, current: u16) {
    writer.u8(0x8F).u32(creature).u16(base).u16(current);
}

pub fn creature_skull(writer: &mut Writer, creature: u32, skull: u8) {
    writer.u8(0x90).u32(creature).u8(skull);
}

/// Whether the player cannot walk through it.
pub fn creature_blocks(writer: &mut Writer, creature: u32, blocks: bool) {
    writer.u8(0x92).u32(creature).bool(blocks);
}

/// The frame of a fight between players; `0xFF` takes it away.
pub fn creature_frame(writer: &mut Writer, creature: u32, color: u8) {
    /// One that stays until told otherwise.
    const LASTING: u8 = 2;
    writer.u8(0x93).u32(creature).u8(LASTING).u8(color);
}

/// In how many fights with players it is.
pub fn open_fights(writer: &mut Writer, count: u8) {
    writer.u8(0xB8).u8(count);
}

pub fn creature_shield(writer: &mut Writer, creature: u32, shield: u8) {
    writer.u8(0x91).u32(creature).u8(shield);
}

/// What the party list shows about someone.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Companion {
    /// In hundredths.
    Mana(u8),
    /// Whether the list shows its health, mana and skull.
    Shown(bool),
    Vocation(u8),
}

/// Layout read from the 15.40 client (`CREATUREUPDATE`).
/// ASSUMED(15.40): what each kind means comes from Canary.
pub fn companion(writer: &mut Writer, creature: u32, news: Companion) {
    let (kind, value) = match news {
        Companion::Mana(percent) => (0x0B, percent),
        Companion::Shown(listed) => (0x0C, u8::from(listed)),
        Companion::Vocation(vocation) => (0x0D, vocation),
    };
    writer.u8(0x8B).u32(creature).u8(kind).u8(value);
}

pub fn creature_icons(writer: &mut Writer, creature: u32, icons: &[IconView]) {
    const ICONS: u8 = 0x0E;
    writer.u8(0x8B).u32(creature).u8(ICONS).icons(icons);
}

/// What an echo made of a monster, or nothing any more.
pub fn creature_echo(writer: &mut Writer, creature: u32, echo: Option<EchoView>) {
    const ECHO: u8 = 0x0F;
    writer.u8(0x8B).u32(creature).u8(ECHO).echo(echo);
}

/// Describes a creature again, or one that is not on the screen.
pub fn creature_again(writer: &mut Writer, creature: &CreatureView<'_>, knowledge: Knowledge) {
    const WHOLE: u8 = 0;
    writer.u8(0x8B).u32(creature.id).u8(WHOLE);
    writer.creature(creature, knowledge);
}

/// The player no longer attacks or follows anyone.
pub fn target_lost(writer: &mut Writer) {
    writer.u8(0xA3).u32(0).u32(0);
}

/// Milliseconds until a spell, or a group of them, can be cast again.
pub fn spell_waits(writer: &mut Writer, spell: u16, time: u32) {
    writer.u8(0xA4).u16(spell).u32(time);
}

pub fn group_waits(writer: &mut Writer, group: u8, time: u32) {
    writer.u8(0xA5).u8(group).u32(time);
}

/// Unjustified kills in a day, a week and a month: how far each is from a
/// mark, in hundredths, and how many are left. The last is the number of days
/// the mark still lasts.
pub fn unjustified(writer: &mut Writer, kills: [u8; 6], days: u8) {
    writer.u8(0xB7);
    for part in kills {
        writer.u8(part);
    }
    writer.u8(days);
}

/// What the window of a death tells, numbered as the client does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DeathWindow {
    /// The part of the usual loss it suffers, in hundredths, which is less
    /// after an unfair fight.
    Regular(u8),
    /// Killed by players with the Adventurer's Blessing.
    Blessed,
    /// In a place where nothing is lost.
    NoPenalty,
}

/// The player died. `can_redeem` tells whether a redemption of the store can
/// undo part of it.
pub fn dead(writer: &mut Writer, window: DeathWindow, can_redeem: bool) {
    writer.u8(0x28);
    match window {
        DeathWindow::Regular(part) => writer.u8(0).u8(part),
        DeathWindow::Blessed => writer.u8(1),
        DeathWindow::NoPenalty => writer.u8(2),
    };
    writer.bool(can_redeem);
}

/// Whether the player is where it rests.
pub fn resting(writer: &mut Writer, rests: bool) {
    writer.u8(0xA9).bool(rests);
}

/// What only monks have.
/// ASSUMED(15.40): Canary's layout; the one of the client was not extracted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Monk {
    Harmony(u8),
    Serene(bool),
    /// The number of its spell, if there is any.
    Virtue(Option<u16>),
}

pub fn monk(writer: &mut Writer, what: Monk) {
    writer.u8(0xC1);
    match what {
        Monk::Harmony(charges) => writer.u8(0).u8(charges),
        Monk::Serene(serene) => writer.u8(1).bool(serene),
        Monk::Virtue(None) => writer.u8(2).u8(0),
        Monk::Virtue(Some(spell)) => writer.u8(2).u8(1).u16(spell),
    };
}

/// Messages with an amount that floats over a tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum Counted {
    Dealt = 23,
    Received = 24,
    Healed = 25,
    Experience = 26,
    DealtByOthers = 27,
    HealedByOthers = 28,
    ExperienceOfOthers = 29,
    Mana = 43,
}

/// `amounts` come with the color each is shown in. Only damage has two.
pub fn counted(
    writer: &mut Writer,
    kind: Counted,
    position: Position,
    amounts: [(u64, u8); 2],
    text: &str,
) {
    let small = |amount: u64| i32::try_from(amount).unwrap_or(i32::MAX).cast_unsigned();
    let [(first, color), (second, second_color)] = amounts;
    writer.u8(0xB4).u8(kind as u8).position(position);
    match kind {
        Counted::Dealt | Counted::Received | Counted::DealtByOthers => {
            writer.u32(small(first)).u8(color);
            writer.u32(small(second)).u8(second_color);
        }
        Counted::Healed | Counted::HealedByOthers | Counted::Mana => {
            writer.u32(small(first)).u8(color);
        }
        Counted::Experience | Counted::ExperienceOfOthers => {
            writer.u64(first).u8(color);
        }
    }
    writer.text(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layout read from the 15.40 client (`MESSAGE`, function 14065f0a0).
    #[test]
    fn amounts_have_the_exact_bytes() {
        let here = Position::new(1, 2, 7);
        let amounts = [(258, 180), (3, 198)];
        let start = |kind| vec![0xB4, kind, 1, 0, 2, 0, 7];
        let hit = bytes(|w| counted(w, Counted::Dealt, here, amounts, "x"));
        let rest = [2, 1, 0, 0, 180, 3, 0, 0, 0, 198, 1, 0, b'x'];
        assert_eq!(hit, [start(0x17), rest.to_vec()].concat());
        let healed = bytes(|w| counted(w, Counted::Mana, here, amounts, "x"));
        let rest = [2, 1, 0, 0, 180, 1, 0, b'x'];
        assert_eq!(healed, [start(0x2B), rest.to_vec()].concat());
        let learned = bytes(|w| counted(w, Counted::Experience, here, amounts, "x"));
        let rest = [2, 1, 0, 0, 0, 0, 0, 0, 180, 1, 0, b'x'];
        assert_eq!(learned, [start(0x1A), rest.to_vec()].concat());
    }

    /// Layouts read from the 15.40 client.
    #[test]
    fn changes_of_creatures_have_the_exact_bytes() {
        assert_eq!(bytes(|w| creature_health(w, 9, 50)), [0x8C, 9, 0, 0, 0, 50]);
        assert_eq!(
            bytes(|w| creature_speed(w, 9, 110, 260)),
            [0x8F, 9, 0, 0, 0, 110, 0, 4, 1]
        );
        let icon = IconView {
            icon: 5,
            category: 1,
            count: 300,
        };
        assert_eq!(
            bytes(|w| creature_icons(w, 9, &[icon])),
            [0x8B, 9, 0, 0, 0, 14, 1, 5, 1, 44, 1, 0]
        );
        let echo = |echo| bytes(|w| creature_echo(w, 9, echo));
        assert_eq!(echo(Some(EchoView::Warden)), [0x8B, 9, 0, 0, 0, 15, 1, 0]);
        assert_eq!(
            echo(Some(EchoView::Empowered)),
            [0x8B, 9, 0, 0, 0, 15, 1, 1]
        );
        assert_eq!(echo(None), [0x8B, 9, 0, 0, 0, 15, 0]);
        let item = Outfit {
            item: 3000,
            ..Outfit::default()
        };
        assert_eq!(
            bytes(|w| creature_outfit(w, 9, item)),
            [0x8E, 9, 0, 0, 0, 0, 0, 0xB8, 0x0B, 0, 0]
        );
        let window = |window| bytes(|w| dead(w, window, true));
        assert_eq!(window(DeathWindow::Regular(100)), [0x28, 0, 100, 1]);
        assert_eq!(window(DeathWindow::Blessed), [0x28, 1, 1]);
        assert_eq!(window(DeathWindow::NoPenalty), [0x28, 2, 1]);
        assert_eq!(bytes(target_lost), [0xA3, 0, 0, 0, 0, 0, 0, 0, 0]);
    }
}
