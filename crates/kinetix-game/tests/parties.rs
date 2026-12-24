// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Parties: who may join, who leads and how experience is split.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Element, Position};
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, GameEvent, MonsterKind, Player, Refusal, Shield, Skull,
    World,
};

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn world() -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(1, ground);
    let tiles: Vec<_> = (0..50 * 50)
        .map(|n| RawTile {
            position: at(n % 50, n / 50),
            items: vec![RawItem {
                type_id: 1,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.set_time(1_000_000);
    world
}

fn player(world: &mut World, name: &str, (level, vocation): (u32, u8), at: Position) -> CreatureId {
    let mut player = Player::default();
    player.level = level;
    player.experience = kinetix_game::experience_for_level(level);
    player.vocation = vocation;
    player.stamina_minutes = 30 * 60;
    player.character = name.bytes().map(u32::from).sum();
    let mut creature = Creature::new(name, at, 500);
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

/// A knight who leads and a druid who follows.
fn pair() -> (World, CreatureId, CreatureId) {
    let mut world = world();
    let ana = player(&mut world, "Ana", (60, 4), at(5, 5));
    let bia = player(&mut world, "Bia", (50, 2), at(6, 5));
    world.invite(ana, bia);
    world.join_party(bia, ana);
    (world, ana, bia)
}

fn experience(world: &World, id: CreatureId) -> u64 {
    let creature = world.creature(id).unwrap();
    creature.player().unwrap().experience - kinetix_game::experience_for_level(level(world, id))
}

fn level(world: &World, id: CreatureId) -> u32 {
    world.creature(id).unwrap().player().unwrap().level
}

/// Someone kills a monster worth 200 points.
fn hunt(world: &mut World, by: CreatureId) {
    world.define_monster(MonsterKind {
        name: "Rat".into(),
        max_health: 10,
        experience: 200,
        ..MonsterKind::default()
    });
    let rat = world.create_monster("Rat", at(7, 7), None, false).unwrap();
    world.finish_wound(
        rat,
        [(Element::Physical, 10), (Element::Physical, 0)],
        Some(by),
        kinetix_game::Mark::default(),
    );
}

#[test]
fn only_the_invited_join() {
    let mut world = world();
    let ana = player(&mut world, "Ana", (60, 4), at(5, 5));
    let bia = player(&mut world, "Bia", (50, 2), at(6, 5));
    let eva = player(&mut world, "Eva", (50, 2), at(6, 6));
    world.join_party(bia, ana);
    assert_eq!(world.party_of(bia), None);
    world.invite(ana, ana);
    assert_eq!(world.party_of(ana), None, "nobody invites itself");
    world.invite(ana, bia);
    assert_eq!(world.shield_seen(ana, bia), Shield::Invited);
    assert_eq!(world.shield_seen(bia, ana), Shield::Inviter);
    assert_eq!(world.shield_seen(eva, ana), Shield::Stranger);
    world.join_party(eva, ana);
    assert_eq!(world.party_of(eva), None);
    world.join_party(bia, ana);
    assert!(world.are_companions(ana, bia));
    assert_eq!(world.shield_seen(bia, ana), Shield::Leader);
    assert_eq!(world.shield_seen(ana, bia), Shield::Member);
    assert_eq!(world.skull_seen(ana, bia), Skull::Green);
    // Only the leader invites.
    world.invite(bia, eva);
    assert_eq!(world.shield_seen(bia, eva), Shield::None);
}

#[test]
fn an_empty_party_ends() {
    let mut world = world();
    let ana = player(&mut world, "Ana", (60, 4), at(5, 5));
    let bia = player(&mut world, "Bia", (50, 2), at(6, 5));
    world.invite(ana, bia);
    world.revoke_invitation(ana, bia);
    assert_eq!(world.party_of(ana), None);
    world.invite(ana, bia);
    world.remove_creature(bia);
    assert_eq!(world.party_of(ana), None, "its only guest left the game");
}

#[test]
fn accepting_another_invitation_leaves_the_own_guests() {
    let mut world = world();
    let ana = player(&mut world, "Ana", (60, 4), at(5, 5));
    let bia = player(&mut world, "Bia", (50, 2), at(6, 5));
    let eva = player(&mut world, "Eva", (50, 2), at(6, 6));
    world.invite(ana, eva);
    world.invite(bia, eva);
    world.join_party(eva, bia);
    assert!(world.are_companions(bia, eva));
    assert_eq!(world.party_of(ana), None);
}

#[test]
fn the_next_one_leads_when_the_leader_goes() {
    let (mut world, ana, bia) = pair();
    let eva = player(&mut world, "Eva", (50, 2), at(6, 6));
    world.invite(ana, eva);
    world.join_party(eva, ana);
    world.remove_creature(ana);
    assert_eq!(world.shield_seen(eva, bia), Shield::Leader);
    assert!(world.are_companions(bia, eva));
    world.remove_creature(bia);
    assert_eq!(world.party_of(eva), None);
}

#[test]
fn nobody_leaves_during_a_fight() {
    let (mut world, ana, bia) = pair();
    hunt(&mut world, bia);
    let rat = world.create_monster("Rat", at(6, 6), None, false).unwrap();
    world.attack(bia, Some(rat));
    let later = world.now() + 3000;
    while world.take_due(later) {}
    assert_eq!(world.leave_party(bia), Err(Refusal::CannotLeaveParty));
    assert_eq!(world.leave_party(ana), Ok(()));
    assert_eq!(world.party_of(bia), None);
}

#[test]
fn experience_is_shared_only_while_all_take_part() {
    let (mut world, ana, bia) = pair();
    world.share_experience(bia, true);
    assert!(!world.party(world.party_of(ana).unwrap()).unwrap().shares());
    world.share_experience(ana, true);
    hunt(&mut world, ana);
    assert_eq!((experience(&world, ana), experience(&world, bia)), (200, 0));
    assert_eq!(world.shield_seen(ana, bia), Shield::MemberAtFault);
    // The druid heals the knight, and now both take part. Two vocations are
    // worth 35% more.
    world.finish_wound(
        ana,
        [(Element::Physical, 100), (Element::Physical, 0)],
        None,
        kinetix_game::Mark::default(),
    );
    world.heal(ana, 50, Some(bia), kinetix_game::Origin::Spell);
    hunt(&mut world, ana);
    assert_eq!(
        (experience(&world, ana), experience(&world, bia)),
        (335, 135)
    );
    assert_eq!(world.shield_seen(ana, bia), Shield::MemberSharing);
}

#[test]
fn a_wide_spread_of_levels_does_not_share() {
    let mut world = world();
    let ana = player(&mut world, "Ana", (90, 4), at(5, 5));
    let bia = player(&mut world, "Bia", (59, 2), at(6, 5));
    world.invite(ana, bia);
    world.join_party(bia, ana);
    world.finish_wound(
        ana,
        [(Element::Physical, 100), (Element::Physical, 0)],
        None,
        kinetix_game::Mark::default(),
    );
    world.heal(ana, 50, Some(bia), kinetix_game::Origin::Spell);
    world.share_experience(ana, true);
    hunt(&mut world, ana);
    assert_eq!((experience(&world, ana), experience(&world, bia)), (200, 0));
}

#[test]
fn companions_hear_of_each_other() {
    let (mut world, ana, bia) = pair();
    let events = world.take_events();
    for (id, of) in [(ana, bia), (bia, ana)] {
        assert!(events.contains(&GameEvent::Companion { id, of, is: true }));
    }
    world.part_from_party(bia);
    let events = world.take_events();
    for (id, of) in [(ana, bia), (bia, ana)] {
        assert!(events.contains(&GameEvent::Companion { id, of, is: false }));
    }
}
