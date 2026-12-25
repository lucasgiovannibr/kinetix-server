// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Windows that tell about one thing: an item or the blessings.

use kinetix_game::{Creature, CreatureId, Look, Profession, Sheet, Skull, Vocation, World};
use kinetix_protocol::{self as protocol, BlessingsView, Inspected, Resource};
use tracing::debug;

use super::{Game, bestiary, prey, session::Session, view};

/// How far an NPC can be to be greeted by a click.
const GREETING_RANGE: u16 = 8;

impl Game {
    pub(super) fn inspect(&mut self, id: CreatureId, what: Inspected) {
        let world = self.world.borrow();
        let (look, in_cyclopedia) = match what {
            Inspected::Item(spot) => (world.examined(id, spot), false),
            Inspected::Type {
                type_id,
                count,
                in_cyclopedia,
            } => {
                let known = world.item_types().get(type_id).map(|_| Look {
                    type_id,
                    count: count.max(1).into(),
                    ..Look::default()
                });
                (known, in_cyclopedia)
            }
            Inspected::Mastery(weapon) => {
                drop(world);
                return self.world.borrow_mut().show_proficiency(id, weapon);
            }
        };
        let Some(look) = look else {
            drop(world);
            let mut world = self.world.borrow_mut();
            return world.refuse(id, kinetix_game::Refusal::NotPossible);
        };
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            write_inspection(session, &world, id, look, in_cyclopedia);
        }
    }

    pub(super) fn name_types(&self, id: CreatureId, asked: &[(u16, u8)]) {
        let world = self.world.borrow();
        let types = world.item_types();
        let names: Vec<_> = asked
            .iter()
            .map(|&(type_id, amount)| (type_id, amount, types.name(type_id)))
            .collect();
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::type_names(writer, &names));
        }
    }

    pub(super) fn show_blessings(&self, id: CreatureId) {
        let world = self.world.borrow();
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            write_blessings_dialog(session, &world, id);
        }
    }

    /// Tells how much a player has of something. What is not known here may
    /// be kept by a script.
    pub(super) fn tell_resource(&mut self, id: CreatureId, number: u8) {
        const PREY_CARDS: u8 = 0x0A;
        const FORGE: std::ops::RangeInclusive<u8> = 0x46..=0x48;
        const GEMS: std::ops::RangeInclusive<u8> = 0x51..=0x55;
        const CHARMS: std::ops::RangeInclusive<u8> = 0x1E..=0x21;
        {
            let world = self.world.borrow();
            let mut clients = self.clients.get();
            let Some(session) = clients.by_player.get_mut(&id) else {
                return;
            };
            let mut write = |resource, amount| {
                session.write(|writer| protocol::resource(writer, resource, amount));
            };
            match number {
                0 => return write(Resource::Bank, world.bank(id)),
                1 => return write(Resource::Purse, world.purse(id)),
                2 => {
                    let bank = world.guild_of(id).map_or(0, |guild| guild.bank);
                    return write(Resource::GuildBank, bank);
                }
                PREY_CARDS => return prey::write_cards(session, &world, id),
                number if FORGE.contains(&number) => {
                    return super::forge::write_parts(session, &world, id);
                }
                number if GEMS.contains(&number) => {
                    return super::wheel::write_parts(session, &world, id);
                }
                number if CHARMS.contains(&number) => {
                    return bestiary::write_funds(session, &world, id);
                }
                _ => {}
            }
        }
        if !self.scripts.receive(id, 0xED, &[number], self.now()) {
            debug!("the amount of {number:#04x} is not known");
        }
    }

    /// A click on an NPC says what a player would.
    pub(super) fn greet(&mut self, id: CreatureId, number: u32) {
        let world = self.world.borrow();
        let other = world.numbered(number);
        let npc = other.and_then(|other| world.creature(other));
        let place = world.creature(id).map(Creature::position);
        let near = npc
            .map(Creature::position)
            .zip(place)
            .is_some_and(|(npc, own)| {
                npc.z == own.z && npc.x.abs_diff(own.x).max(npc.y.abs_diff(own.y)) <= GREETING_RANGE
            });
        let wish = npc
            .and_then(Creature::npc)
            .map(|npc| match npc.kind.profession {
                Profession::Sailor => Some("sail"),
                _ if !npc.kind.goods.is_empty() => Some("trade"),
                _ => None,
            });
        let Some(wish) = wish.filter(|_| near) else {
            return;
        };
        drop(world);
        // Counted as talk, so that clicks cannot flood the chat.
        self.talk(id, protocol::Speech::Say, "hi");
        if let Some(wish) = wish {
            self.world.borrow_mut().address(id, wish, true);
        }
    }
}

/// Names of the properties, as the official client shows them.
/// ASSUMED(15.40): taken from Canary, as the server sends them.
/// Everything there is to say about an item.
pub fn about(world: &World, look: Look) -> Vec<(&'static str, String)> {
    let sheet = world.sheet(look.type_id, look.tier);
    let told = told(&sheet).into_iter();
    told.filter(|(_, value)| !value.is_empty())
        .map(|(name, value)| (name, value.to_owned()))
        .collect()
}

fn told(sheet: &Sheet) -> [(&'static str, &str); 26] {
    [
        ("Description", &sheet.description),
        ("Capacity", &sheet.capacity),
        ("Charges", &sheet.charges),
        ("Attack", &sheet.attack),
        ("Defence", &sheet.defense),
        ("Armor", &sheet.armor),
        ("Protection", &sheet.protection),
        ("Skill Boost", &sheet.skills),
        ("Magic Shield Capacity", &sheet.magic_shield),
        ("Perfect Shot", &sheet.perfect_shot),
        ("Damage Reflection", &sheet.reflect),
        ("Cleave", &sheet.cleave),
        ("Mantra", &sheet.mantra),
        ("Tier", &sheet.tier),
        ("Augments", &sheet.augments),
        ("Rune Spell Name", &sheet.spell),
        ("Expires", &sheet.duration),
        ("Weight", &sheet.weight),
        ("Required Level", &sheet.level),
        ("Required Magic Level", &sheet.magic_level),
        ("Professions", &sheet.wielders),
        ("Weapon Type", &sheet.arm),
        ("Classification", &sheet.classification),
        ("Elemental Bond", &sheet.bond),
        ("Imbuement Slots", &sheet.imbuements),
        ("Effect", &sheet.imbuement),
    ]
}

fn write_inspection(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    look: Look,
    in_cyclopedia: bool,
) {
    let types = world.item_types();
    let sheet = world.sheet(look.type_id, look.tier);
    let about: Vec<_> = told(&sheet)
        .into_iter()
        .filter(|(_, value)| !value.is_empty())
        .collect();
    let number = world.creature(id).map_or(0, Creature::number);
    let item = (types.name(look.type_id), view::item_view(look, types));
    session.write(|writer| protocol::inspection(writer, number, in_cyclopedia, item, &about));
}

pub fn write_blessings(session: &mut Session, world: &World, id: CreatureId) {
    let player = world.creature(id).and_then(Creature::player);
    let common = player.map_or(0, kinetix_game::Player::protections);
    let is_adventurer = world.has_adventurers_blessing(id);
    session.write(|writer| protocol::blessings(writer, common, is_adventurer));
}

fn write_blessings_dialog(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let promoted = Vocation::get(player.vocation).promoted;
    let common = player.protections();
    let each = world.realm.blessing_spares();
    let blessed = u16::from(common) * each / 100;
    let least = u8::try_from(blessed).unwrap_or(0) + if promoted { 30 } else { 0 };
    // Many attackers leave a fifth of the loss.
    let most = 100 - 100_u8.saturating_sub(least) / 5;
    let view = BlessingsView {
        blessings: player.blessings,
        has_twist: world.realm.has_twist(),
        is_adventurer: world.has_adventurers_blessing(id),
        is_promoted: promoted,
        spared: least,
        spared_from_players: (least, most),
        container_loss: world.backpack_loss(id),
        has_skull: player.skull >= Skull::Red,
        has_amulet: world.wears_amulet_of_loss(id),
    };
    session.write(|writer| protocol::blessings_dialog(writer, view));
}
