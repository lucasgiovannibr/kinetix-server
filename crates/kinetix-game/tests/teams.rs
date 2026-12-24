// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The team finder: who may list, see and join, and how a listing ends.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::Position;
use kinetix_game::{
    Channel, Creature, CreatureId, CreatureKind, GameEvent, Player, Refusal, TeamGoal, TeamOrder,
    TeamStatus, World,
};

const NOW: u32 = 1_000_000;

fn player(
    world: &mut World,
    name: &str,
    character: u32,
    (level, vocation): (u32, u8),
) -> CreatureId {
    let mut player = Player::default();
    player.level = level;
    player.vocation = vocation;
    player.character = character;
    player.premium_until = u32::MAX;
    let mut creature = Creature::new(name, Position::new(100, 100, 7), 500);
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

/// A knight, a druid and a sorcerer.
fn world() -> (World, [CreatureId; 3]) {
    let mut world = World::default();
    world.set_epoch(NOW.into());
    let ana = player(&mut world, "Ana", 1, (60, 8));
    let bia = player(&mut world, "Bia", 2, (50, 2));
    let eva = player(&mut world, "Eva", 3, (20, 1));
    (world, [ana, bia, eva])
}

/// Druids from level 30 to 70.
fn order() -> TeamOrder {
    TeamOrder {
        levels: (30, 70),
        vocations: 1 << 4,
        size: 4,
        free: 2,
        starts: 0,
        goal: TeamGoal::Other,
    }
}

fn refusals(world: &mut World) -> Vec<Refusal> {
    let events = world.take_events().into_iter();
    let refused = events.filter_map(|event| match event {
        GameEvent::Refused { reason, .. } => Some(reason),
        _ => None,
    });
    refused.collect()
}

#[test]
fn who_asks_is_accepted_or_rejected() {
    let (mut world, [ana, bia, eva]) = world();
    world.list_team(ana, order(), false);
    let channel = Channel::Team(20_000);
    assert!(world.may_join(ana, channel) && !world.may_join(bia, channel));
    assert_eq!(world.channel_name(ana, channel), "Ana's Team");
    let status = |world: &World, character| world.team_of(ana).unwrap().status_of(character);

    world.ask_to_join_team(eva, 1);
    assert_eq!(
        status(&world, 3),
        TeamStatus::None,
        "neither level nor vocation"
    );
    world.ask_to_join_team(ana, 1);
    world.ask_to_join_team(bia, 1);
    assert_eq!(status(&world, 2), TeamStatus::Pending);
    assert_eq!(world.team_of(ana).unwrap().members().len(), 2);
    assert!(!world.may_join(bia, channel));
    // Only the leader decides.
    world.judge_member(bia, 2, TeamStatus::Accepted);
    assert_eq!(status(&world, 2), TeamStatus::Pending);
    world.judge_member(ana, 2, TeamStatus::Accepted);
    assert_eq!(status(&world, 2), TeamStatus::Accepted);
    assert!(world.may_join(bia, channel));
    assert_eq!(world.welcoming_channels(bia).collect::<Vec<_>>(), [channel]);

    world.take_events();
    world.judge_member(ana, 2, TeamStatus::Rejected);
    let taken = GameEvent::ChannelTaken {
        id: Some(bia),
        number: 20_000,
    };
    assert!(world.take_events().contains(&taken));
    // There is no way around it.
    world.leave_team(bia, 1);
    world.ask_to_join_team(bia, 1);
    assert_eq!(status(&world, 2), TeamStatus::Rejected);
    // An invitation is accepted by joining.
    world.judge_member(ana, 2, TeamStatus::Invited);
    world.ask_to_join_team(bia, 1);
    assert_eq!(status(&world, 2), TeamStatus::Accepted);
    world.leave_team(bia, 1);
    assert_eq!(status(&world, 2), TeamStatus::None);
    // Nor does the leader leave or judge itself.
    world.leave_team(ana, 1);
    world.judge_member(ana, 1, TeamStatus::Rejected);
    assert_eq!(status(&world, 1), TeamStatus::Accepted);
}

#[test]
fn a_team_grows_with_who_is_accepted() {
    let (mut world, [ana, bia, eva]) = world();
    world.invite(ana, bia);
    world.join_party(bia, ana);
    let small = TeamOrder {
        size: 3,
        free: 2,
        vocations: 0,
        levels: (0, 0),
        ..order()
    };
    world.list_team(ana, small, true);
    let team = world.team_of(ana).unwrap();
    assert_eq!((team.order.size, team.order.free, team.used()), (4, 2, 2));
    assert_eq!(
        team.status_of(2),
        TeamStatus::Accepted,
        "came with the party"
    );
    world.ask_to_join_team(eva, 1);
    world.judge_member(ana, 3, TeamStatus::Accepted);
    assert_eq!(world.team_of(ana).unwrap().order.size, 5);
    // Changing the listing keeps who is in it.
    world.list_team(ana, order(), false);
    let team = world.team_of(ana).unwrap();
    assert_eq!((team.members().len(), team.order.size), (3, 5));
}

#[test]
fn only_premium_accounts_find_teams() {
    let (mut world, [ana, bia, _]) = world();
    let set = |world: &mut World, id, until| {
        let creature = world.creature_mut(id).unwrap();
        creature.player_mut().unwrap().premium_until = until;
    };
    set(&mut world, ana, 0);
    world.list_team(ana, order(), false);
    assert_eq!(refusals(&mut world), [Refusal::NeedsPremium]);
    assert!(world.team_of(ana).is_none());
    set(&mut world, ana, u32::MAX);
    set(&mut world, bia, 0);
    world.list_team(ana, order(), false);
    world.ask_to_join_team(bia, 1);
    assert_eq!(refusals(&mut world), [Refusal::NeedsPremium]);
    assert_eq!(world.listed_teams(bia).count(), 0);
    assert_eq!(world.listed_teams(ana).count(), 1);
}

#[test]
fn what_makes_no_sense_is_not_listed() {
    let (mut world, [ana, ..]) = world();
    let wrong = [
        TeamOrder {
            levels: (70, 30),
            ..order()
        },
        TeamOrder { free: 5, ..order() },
        TeamOrder {
            starts: NOW - 1800,
            ..order()
        },
        TeamOrder {
            starts: u32::MAX,
            ..order()
        },
    ];
    for order in wrong {
        world.list_team(ana, order, false);
        assert_eq!(refusals(&mut world), [Refusal::NotPossible]);
        assert!(world.team_of(ana).is_none());
    }
}

#[test]
fn a_listing_ends_with_its_time_or_its_leader() {
    let (mut world, [ana, bia, eva]) = world();
    let live = |world: &mut World, until: u64| {
        world.set_time(until);
        while world.take_due(until) {}
    };
    let soon = TeamOrder {
        starts: NOW + 60,
        ..order()
    };
    world.list_team(ana, soon, false);
    world.list_team(bia, order(), false);
    for id in [ana, bia] {
        world.note_activity(id);
    }
    live(&mut world, 1_858_000);
    assert!(world.team_of(ana).is_some());
    live(&mut world, 1_862_000);
    assert!(world.team_of(ana).is_none(), "half an hour after it began");
    assert!(world.team_of(bia).is_some(), "at once has no end");
    world.take_events();
    world.remove_creature(bia);
    assert_eq!(world.listed_teams(eva).count(), 0);
    let taken = GameEvent::ChannelTaken {
        id: None,
        number: 20_001,
    };
    assert!(world.take_events().contains(&taken));
}

#[test]
fn asking_for_the_list_too_often_is_refused_for_a_while() {
    let (mut world, [ana, ..]) = world();
    let mut ask = |now| {
        world.set_time(now);
        world.show_teams(ana);
        let shown = world
            .take_events()
            .into_iter()
            .find_map(|event| match event {
                GameEvent::TeamsShown { exceeded, .. } => Some(exceeded),
                _ => None,
            });
        shown.unwrap()
    };
    assert!((0..10).all(|_| !ask(20_000)));
    assert!(ask(20_500));
    assert!(!ask(30_000));
}
