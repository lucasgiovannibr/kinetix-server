// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players may do to each other in each kind of world.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use std::sync::Arc;

use kinetix_core::{Direction, Position};
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer, Role},
    map::BaseMap,
    otbm::{RawItem, RawTile, Town},
};
use kinetix_game::{
    Affliction, Ailment, Aim, Area, Blow, Creature, CreatureId, CreatureKind, Frame, GameEvent,
    Player, Realm, Refusal, Skill, Skull, Stance, Strike, Tactics, Trigger, World,
};

const GRASS: u16 = 1;
const FIRE: u16 = 2118;
const CALM_FIRE: u16 = 21465;
const WALL: u16 = 2128;
const SOFT_WALL: u16 = 10181;
const SAFE: u32 = 1;

const ITEMS: &str = r#"<items>
<item id="2118" name="fire field"><attribute key="field" value="fire"><attribute key="damage" value="20"/><attribute key="ticks" value="2000"/><attribute key="count" value="3"/></attribute></item>
<item id="21465" name="fire field"/>
<item id="2128" name="magic wall"/>
<item id="10181" name="magic wall"/>
</items>"#;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// A meadow whose first column is a protection zone.
fn world(realm: Realm) -> World {
    let field = ItemType {
        fixed: true,
        role: Role::Field,
        ..ItemType::default()
    };
    let wall = ItemType {
        blocks: true,
        ..field
    };
    let grass = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    let mut types = ItemTypes::default();
    for (id, kind) in [
        (GRASS, grass),
        (FIRE, field),
        (CALM_FIRE, field),
        (WALL, wall),
        (SOFT_WALL, wall),
    ] {
        types.insert(id, kind);
    }
    types.apply_xml(ITEMS.as_bytes()).unwrap();
    let tiles: Vec<_> = (0..20 * 20)
        .map(|n| RawTile {
            position: at(n % 20, n / 20),
            flags: if n % 20 == 0 { SAFE } else { 0 },
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let mut map = BaseMap::from_tiles(&tiles, &types).unwrap();
    map.towns.push(Town {
        id: 1,
        name: "Meadow".into(),
        temple: at(0, 0),
    });
    let mut world = World::new(map, types);
    world.choose_luck(1);
    world.set_epoch(1_000_000_000);
    world.realm = realm;
    world
}

fn knight(world: &mut World, character: u32, position: Position) -> CreatureId {
    leveled(world, character, 50, position)
}

fn leveled(world: &mut World, character: u32, level: u32, position: Position) -> CreatureId {
    let name = format!("Player {character}");
    let mut creature = Creature::new(name.as_str(), position, 1_000);
    creature.speed = 200;
    let mut player = Player::default();
    player.character = character;
    player.level = level;
    player.experience = kinetix_game::experience_for_level(level);
    player.vocation = 4;
    player.town = 1;
    player.stamina_minutes = 2000;
    player.skills = [Skill {
        level: 60,
        tries: 0,
    }; 7];
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

fn seen(world: &World, id: CreatureId) -> &Player {
    world.creature(id).unwrap().player().unwrap()
}

fn chooses(world: &mut World, id: CreatureId, stance: Stance, secure: bool) {
    let tactics = Tactics {
        chases: false,
        secure,
        pvp: stance as u8,
    };
    world.set_tactics(id, tactics);
}

fn hit(amount: u32) -> Strike {
    Strike {
        blow: Blow {
            amount: Some((amount, amount)),
            aggressive: true,
            ..Blow::default()
        },
        ..Strike::default()
    }
}

/// A blast around a tile.
fn blast(amount: u32) -> Strike {
    Strike {
        area: Some(Arc::new(Area::circle(2))),
        ..hit(amount)
    }
}

fn live(world: &mut World, seconds: u64) {
    let end = world.now() + seconds * 1000;
    loop {
        while let Some(trigger) = world.take_trigger() {
            if let Trigger::Death { id, .. } = trigger {
                world.bury(id);
            }
        }
        world.take_events();
        match world.next_due_at().filter(|&when| when <= end) {
            Some(when) => assert!(world.take_due(when)),
            None => return world.set_time(end),
        }
    }
}

/// How much health a strike of one player took from another.
fn strikes(world: &mut World, by: CreatureId, target: CreatureId, strike: &Strike) -> u32 {
    let before = world.creature(target).unwrap().health();
    let place = world.creature(target).unwrap().position();
    let aim = match strike.area {
        Some(_) => Aim::Tile(place),
        None => Aim::Creature(target),
    };
    world.strike(Some(by), aim, strike);
    before - world.creature(target).unwrap().health()
}

/// Kills a player and brings it back.
fn kills(world: &mut World, by: CreatureId, target: CreatureId) {
    world.strike(Some(by), Aim::Creature(target), &hit(100_000));
    live(world, 1);
    assert_eq!(world.creature(target).unwrap().health(), 0);
    world.take_fallen();
    live(world, 1);
}

fn befriend(world: &mut World, one: CreatureId, other: CreatureId) {
    world.invite(one, other);
    world.join_party(other, one);
    assert!(world.are_companions(one, other));
}

#[test]
fn a_blast_reaches_only_whom_the_mode_covers() {
    let mut world = world(Realm::Open);
    let one = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(9, 5));
    let friend = knight(&mut world, 3, at(5, 9));
    befriend(&mut world, one, friend);
    let bolt = blast(50);

    chooses(&mut world, one, Stance::Dove, true);
    assert_eq!(strikes(&mut world, one, other, &bolt), 0);
    assert_eq!(world.skull_seen(other, one), Skull::None);
    chooses(&mut world, one, Stance::RedFist, true);
    assert!(strikes(&mut world, one, other, &bolt) > 0);
    assert_eq!(world.skull_seen(other, one), Skull::White);
    assert_eq!(strikes(&mut world, one, friend, &bolt), 0, "never friends");

    // The other may answer in any mode, and so may its friends in some.
    chooses(&mut world, other, Stance::Dove, true);
    assert!(strikes(&mut world, other, one, &bolt) > 0);
    assert_eq!(world.skull_seen(one, other), Skull::None);
    let ally = knight(&mut world, 4, at(9, 9));
    befriend(&mut world, other, ally);
    chooses(&mut world, ally, Stance::Dove, true);
    assert_eq!(strikes(&mut world, ally, one, &bolt), 0);
    chooses(&mut world, ally, Stance::WhiteHand, true);
    assert!(strikes(&mut world, ally, one, &bolt) > 0);
    // Only the one attacked sees that mark.
    assert_eq!(world.skull_seen(one, ally), Skull::Yellow);
    assert_eq!(world.skull_seen(other, ally), Skull::None);
    let stranger = knight(&mut world, 5, at(12, 12));
    chooses(&mut world, stranger, Stance::WhiteHand, true);
    assert_eq!(strikes(&mut world, stranger, one, &bolt), 0);
    chooses(&mut world, stranger, Stance::YellowHand, true);
    assert!(strikes(&mut world, stranger, one, &bolt) > 0);
}

#[test]
fn the_secure_mode_decides_who_may_be_aimed_at() {
    let mut world = world(Realm::Open);
    let one = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(6, 5));
    let target = |world: &World| world.creature(one).unwrap().target();
    chooses(&mut world, one, Stance::YellowHand, true);
    world.attack(one, Some(other));
    assert_eq!(target(&world), None);
    chooses(&mut world, one, Stance::Dove, false);
    world.attack(one, Some(other));
    assert_eq!(target(&world), Some(other));
    world.attack(one, None);
    befriend(&mut world, one, other);
    world.attack(one, Some(other));
    assert_eq!(target(&world), None, "a friend is no target");
    // In the retro worlds it is.
    world.realm = Realm::RetroOpen;
    world.attack(one, Some(other));
    assert_eq!(target(&world), Some(other));
}

#[test]
fn players_walk_through_whom_they_do_not_fight() {
    let mut world = world(Realm::Open);
    let one = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(6, 5));
    assert!(world.lets_pass(other, one));
    chooses(&mut world, other, Stance::RedFist, true);
    assert!(!world.lets_pass(other, one) && world.lets_pass(one, other));
    // Standing in the way is an attack.
    world.follow_path(one, [Direction::East], world.now() + 1000);
    assert_eq!(world.creature(one).unwrap().position(), at(5, 5));
    assert_eq!(world.skull_seen(one, other), Skull::White);
    assert!(!world.lets_pass(one, other), "now it attacked first");

    let weak = leveled(&mut world, 3, 7, at(7, 5));
    assert!(world.lets_pass(other, weak) && world.lets_pass(weak, other));
    for realm in [Realm::RetroOpen, Realm::Hardcore, Realm::RetroHardcore] {
        world.realm = realm;
        assert!(!world.lets_pass(other, one), "{realm:?}");
    }
    world.realm = Realm::Optional;
    assert!(world.lets_pass(other, one));
    world.realm = Realm::Hardcore;
    world.teleport(other, at(0, 5)).unwrap();
    assert!(world.lets_pass(other, one), "in a protection zone");
}

#[test]
fn a_wall_stops_only_some() {
    let mut world = world(Realm::Open);
    let maker = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(8, 5));
    let build = |world: &mut World| {
        let wall = world.create_item(SOFT_WALL, 1).unwrap();
        world.sign_wall(wall, maker);
        world.lay_down(at(7, 5), wall).unwrap();
        wall
    };
    let shown = |world: &World, viewer| {
        let item = world.stack(at(7, 5)).unwrap().last().unwrap();
        world.type_seen(viewer, &item)
    };
    let steps = |world: &mut World| {
        world.follow_path(other, [Direction::West], world.now() + 1000);
        world.creature(other).unwrap().position()
    };
    chooses(&mut world, maker, Stance::RedFist, true);
    let wall = build(&mut world);
    assert_eq!(world.item_of(wall).unwrap().type_id(), WALL);
    assert_eq!((shown(&world, other), steps(&mut world)), (WALL, at(8, 5)));
    assert_eq!(world.skull_seen(other, maker), Skull::White);
    live(&mut world, 70);

    // The mode counts as it was when the wall was made.
    chooses(&mut world, maker, Stance::Dove, true);
    assert_eq!(shown(&world, other), WALL);
    world.remove_item(wall, None).unwrap();
    build(&mut world);
    chooses(&mut world, maker, Stance::RedFist, true);
    assert_eq!(shown(&world, other), SOFT_WALL);
    assert_eq!(steps(&mut world), at(7, 5));
}

#[test]
fn fields_harm_as_each_world_says() {
    for (realm, kept, soon, late) in [
        (Realm::Optional, CALM_FIRE, false, false),
        (Realm::RetroOpen, FIRE, true, false),
        (Realm::Hardcore, FIRE, true, true),
    ] {
        for (wait, burns) in [(0, soon), (6, late)] {
            let mut world = world(realm);
            let maker = knight(&mut world, 1, at(5, 5));
            let other = knight(&mut world, 2, at(8, 5));
            let strike = Strike {
                leaves: Some(FIRE),
                area: Some(Arc::new(Area::circle(1))),
                blow: Blow {
                    aggressive: true,
                    ..Blow::default()
                },
                ..Strike::default()
            };
            world.strike(Some(maker), Aim::Tile(at(7, 9)), &strike);
            let item = world.stack(at(7, 9)).unwrap().last().unwrap().type_id();
            assert_eq!(item, kept, "{realm:?}");
            live(&mut world, wait);
            world.teleport(other, at(7, 9)).unwrap();
            let is_burning = world.has_condition(other, Ailment::Fire);
            assert_eq!(is_burning, burns, "{realm:?} after {wait} s");
        }
    }
}

#[test]
fn defending_locks_only_in_some_worlds() {
    for (realm, locks) in [
        (Realm::Open, false),
        (Realm::RetroOpen, true),
        (Realm::Hardcore, true),
    ] {
        let mut world = world(realm);
        let one = knight(&mut world, 1, at(2, 5));
        let other = knight(&mut world, 2, at(1, 5));
        strikes(&mut world, one, other, &hit(5));
        strikes(&mut world, other, one, &hit(5));
        world.follow_path(other, [Direction::West], world.now() + 1000);
        let hid = world.creature(other).unwrap().position() == at(0, 5);
        assert_eq!(hid, !locks, "{realm:?}");
        let marked = world.skull_seen(other, one) != Skull::None;
        assert_eq!(marked, realm == Realm::Open, "{realm:?}");
    }
}

#[test]
fn paralysing_is_what_marks_in_the_older_worlds() {
    let mut world = world(Realm::RetroOpen);
    let one = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(6, 5));
    let strike = Strike {
        blow: Blow {
            aggressive: true,
            afflictions: vec![Affliction::simple(Ailment::Paralyze, Some(5_000))],
            ..Blow::default()
        },
        ..Strike::default()
    };
    strikes(&mut world, one, other, &strike);
    assert_eq!(world.skull_seen(other, one), Skull::White);
}

#[test]
fn a_death_is_split_and_can_be_avenged() {
    let mut world = world(Realm::Open);
    let killers: Vec<_> = (1..=10)
        .map(|n| knight(&mut world, n, at(4 + u16::try_from(n).unwrap(), 5)))
        .collect();
    let victim = knight(&mut world, 20, at(8, 7));
    for &killer in &killers {
        assert!(strikes(&mut world, killer, victim, &hit(20)) > 0);
    }
    kills(&mut world, killers[0], victim);
    let parts: Vec<_> = killers
        .iter()
        .map(|&id| seen(&world, id).kills.first().map_or(0, |kill| kill.part))
        .collect();
    assert!(parts.iter().all(|&part| part > 0), "{parts:?}");
    let sum: u32 = parts.iter().map(|&part| u32::from(part)).sum();
    assert!(sum <= 500, "{parts:?}");
    assert_eq!(parts[0], 100, "it did most");

    // The marks of the fight end; the wish for revenge does not.
    live(&mut world, 16 * 60);
    let killer = killers[1];
    assert_eq!(world.skull_seen(victim, killer), Skull::Orange);
    assert_eq!(world.skull_seen(killer, killer), Skull::Orange);
    assert_eq!(world.skull_seen(killers[2], killer), Skull::None);
    let killer_before = seen(&world, killer).kills.len();
    kills(&mut world, victim, killer);
    assert!(seen(&world, victim).kills.is_empty(), "revenge is fair");
    assert_eq!(seen(&world, killer).kills.len(), killer_before);
    live(&mut world, 16 * 60);
    assert_eq!(world.skull_seen(victim, killer), Skull::None, "once");
    assert_eq!(world.skull_seen(victim, killers[2]), Skull::Orange);
}

#[test]
fn a_black_skull_attacks_only_who_has_a_mark() {
    let mut world = world(Realm::Open);
    let one = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(6, 5));
    for _ in 0..6 {
        kills(&mut world, one, other);
    }
    assert_eq!(seen(&world, one).skull, Skull::Black);
    let third = knight(&mut world, 3, at(7, 5));
    assert_eq!(strikes(&mut world, one, third, &hit(50)), 0);
    chooses(&mut world, one, Stance::RedFist, true);
    assert_eq!(world.stance(one), Stance::YellowHand);
    // It takes the whole of a blow, twice what the others do.
    let whole = strikes(&mut world, third, one, &hit(100));
    let half = strikes(&mut world, one, third, &hit(100));
    // Rounding may take one.
    assert!(whole.abs_diff(half * 2) <= 1, "{whole} {half}");
}

#[test]
fn friends_are_joined_and_fights_have_frames() {
    let mut world = world(Realm::Open);
    let one = knight(&mut world, 1, at(5, 5));
    let other = knight(&mut world, 2, at(6, 5));
    let friend = knight(&mut world, 3, at(7, 5));
    let far = knight(&mut world, 4, at(8, 5));
    befriend(&mut world, other, friend);
    world.join_fights(friend, other);
    assert_eq!(world.count_fights(friend), 0, "there is no fight yet");
    strikes(&mut world, one, other, &hit(5));
    assert_eq!(world.frame_seen(other, one), Frame::Own);
    assert_eq!(world.frame_seen(one, one), Frame::Own);
    assert_eq!(world.frame_seen(friend, one), Frame::Friends);
    assert_eq!(world.frame_seen(far, one), Frame::Others);
    assert_eq!(world.frame_seen(one, far), Frame::None);

    world.take_events();
    chooses(&mut world, friend, Stance::Dove, true);
    world.join_fights(friend, other);
    let refused = |event: &GameEvent| {
        matches!(
            event,
            GameEvent::Refused {
                reason: Refusal::SecureMode,
                ..
            }
        )
    };
    assert!(world.take_events().iter().any(refused));
    chooses(&mut world, friend, Stance::WhiteHand, true);
    world.join_fights(friend, other);
    assert_eq!(world.count_fights(friend), 1);
    assert_eq!(world.count_fights(one), 2);
    // Strangers join nobody.
    world.join_fights(far, other);
    assert_eq!(world.count_fights(far), 0);
    live(&mut world, 70);
    assert_eq!(world.count_fights(one), 0);
    assert_eq!(world.frame_seen(far, one), Frame::None);
}

#[test]
fn killing_players_teaches_only_in_retro_hardcore() {
    for (realm, learns) in [(Realm::Hardcore, false), (Realm::RetroHardcore, true)] {
        let mut world = world(realm);
        let one = knight(&mut world, 1, at(5, 5));
        let other = knight(&mut world, 2, at(6, 5));
        let before = seen(&world, one).experience;
        kills(&mut world, one, other);
        assert_eq!(seen(&world, one).experience > before, learns, "{realm:?}");
        assert!(seen(&world, one).kills.is_empty());
        assert_eq!(world.skull_seen(other, one), Skull::None);
        // Somebody much weaker teaches nothing.
        let weak = leveled(&mut world, 3, 30, at(7, 5));
        let before = seen(&world, one).experience;
        kills(&mut world, one, weak);
        assert_eq!(seen(&world, one).experience, before);
    }
}
