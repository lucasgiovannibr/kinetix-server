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
    // Only the older kind of open world marks companions.
    assert_eq!(world.skull_seen(ana, bia), Skull::None);
    world.realm = kinetix_game::Realm::RetroOpen;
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
        let number = world.creature(id).unwrap().number();
        let listed = GameEvent::Companion {
            id,
            number,
            of,
            is: true,
        };
        assert!(events.contains(&listed));
    }
    world.part_from_party(bia);
    let events = world.take_events();
    for (id, of) in [(ana, bia), (bia, ana)] {
        let number = world.creature(id).unwrap().number();
        let listed = GameEvent::Companion {
            id,
            number,
            of,
            is: false,
        };
        assert!(events.contains(&listed));
    }
}

#[test]
fn what_serves_a_companion_is_on_the_list() {
    let (mut world, ana, bia) = pair();
    world.define_monster(MonsterKind {
        name: "Rat".into(),
        max_health: 10,
        ..MonsterKind::default()
    });
    world.take_events();
    let listed = |world: &mut World, id: CreatureId| -> Vec<(CreatureId, bool)> {
        let events = world.take_events().into_iter();
        let events = events.filter_map(|event| match event {
            GameEvent::Companion {
                id: who, of, is, ..
            } if who == id => Some((of, is)),
            _ => None,
        });
        events.collect()
    };
    let rat = world.create_monster("Rat", at(7, 7), Some(bia), false);
    let rat = rat.unwrap();
    assert_eq!(listed(&mut world, rat), [(ana, true), (bia, true)]);
    assert_eq!(world.followers(rat).collect::<Vec<_>>(), [ana, bia]);
    world.part_from_party(bia);
    let gone = listed(&mut world, rat);
    assert!(gone.contains(&(ana, false)) && gone.contains(&(bia, false)));
    world.invite(ana, bia);
    world.join_party(bia, ana);
    let back = listed(&mut world, rat);
    assert!(back.contains(&(ana, true)) && back.contains(&(bia, true)));
    // One that dies far away leaves the lists too.
    world.remove_creature(rat);
    assert_eq!(listed(&mut world, rat), [(ana, false), (bia, false)]);
}

#[test]
fn a_party_adds_up_its_hunt() {
    let (mut world, ana, bia) = pair();
    let party = world.party_of(ana).unwrap();
    world.define_npc(kinetix_game::NpcKind {
        name: "Sam".into(),
        currency: 3031,
        goods: vec![kinetix_game::Good {
            type_id: 1,
            amount: 0,
            name: "".into(),
            price: 7,
            offer: 3,
            needs: None,
        }]
        .into(),
        ..kinetix_game::NpcKind::default()
    });
    world.take_events();
    hunt(&mut world, ana);
    world.note_supply(bia, 1);
    world.note_supply(bia, 1);
    world.note_supply(bia, 999);
    let hurt = [(Element::Fire, 100), (Element::Physical, 50)];
    world.finish_wound(ana, hurt, None, kinetix_game::Mark::default());
    world.heal(ana, 120, Some(bia), kinetix_game::Origin::Script);
    world.set_time(1_003_500);
    let view = world.hunt(party).unwrap();
    assert_eq!((view.seconds, view.by_leader), (3, false));
    assert_eq!(view.leader, world.creature(ana).unwrap().number());
    let told = |view: &kinetix_game::HuntView, n: usize| {
        let it = view.hunters.get(n).unwrap();
        (it.in_party, it.supplies, it.damage, it.healing)
    };
    assert_eq!(told(&view, 0), (true, 0, 10, 0));
    assert_eq!(told(&view, 1), (true, 14, 0, 120));

    let events = world.take_events();
    let of = |id| {
        let events = events.iter().filter_map(move |event| match event {
            GameEvent::Impact { id: of, impact } if *of == id => Some(impact.clone()),
            _ => None,
        });
        events.collect::<Vec<_>>()
    };
    let received = |amount, element| kinetix_game::Impact::Received {
        amount,
        element,
        by: None,
    };
    let dealt = kinetix_game::Impact::Dealt {
        physical: 10,
        other: 0,
        element: Element::Physical,
    };
    assert_eq!(
        of(ana),
        [
            dealt,
            received(100, Element::Fire),
            received(50, Element::Physical)
        ]
    );
    assert_eq!(of(bia), [kinetix_game::Impact::Healed(120)]);

    // Who leaves is still told, and comes back to the same place.
    let eva = player(&mut world, "Eva", (50, 2), at(6, 6));
    world.invite(ana, eva);
    world.join_party(eva, ana);
    world.part_from_party(bia);
    let view = world.hunt(party).unwrap();
    assert_eq!(told(&view, 2), (false, 14, 0, 120));
    assert_eq!(view.hunters.len(), 3);
    world.reset_hunt(eva);
    assert_eq!(world.hunt(party).unwrap().hunters.len(), 3);
    world.reset_hunt(ana);
    let view = world.hunt(party).unwrap();
    assert_eq!((view.seconds, view.hunters.len()), (0, 2));
    assert_eq!(told(&view, 0), (true, 0, 0, 0));
}

#[test]
fn a_hunt_is_shown_once_a_second_and_only_if_it_changed() {
    let (mut world, ana, _) = pair();
    let mut now = 1_000_000;
    let mut shown = |world: &mut World| {
        world.take_events();
        now += 1_000;
        world.set_time(now);
        while world.take_due(now) {}
        let events = world.take_events().into_iter();
        let shown = events.filter(|it| matches!(it, GameEvent::HuntChanged { .. }));
        shown.count()
    };
    shown(&mut world);
    shown(&mut world);
    assert_eq!(shown(&mut world), 0);
    for _ in 0..20 {
        world.note_supply(ana, 1);
    }
    assert_eq!(shown(&mut world), 1);
    assert_eq!(shown(&mut world), 0);
}
