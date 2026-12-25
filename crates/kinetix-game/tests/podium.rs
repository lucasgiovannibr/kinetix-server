// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players show of themselves: podiums, inspections and who may find
//! them.
#![allow(
    clippy::unwrap_used,
    clippy::field_reassign_with_default,
    clippy::panic
)]

use std::sync::Arc;

use kinetix_core::{Direction, GuildRank, GuildRecord, GuildSeat, Outfit, Position, Spot};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Beast, Boss, BossRank, ClosenessRequest, Creature, CreatureId, CreatureKind, Display,
    GameEvent, MonsterKind, Player, PodiumKind, Refusal, Shown, World, slot,
};

const GRASS: u16 = 1;
const WALL: u16 = 2;
const INBOX: u16 = 23396;
const KIT: u16 = 23398;
const RENOWN: u16 = 35973;
const TENACITY: u16 = 42367;
const VIGOUR: u16 = 38707;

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
    types.insert(GRASS, ground);
    let wall = ItemType {
        blocks: true,
        fixed: true,
        ..ItemType::default()
    };
    types.insert(WALL, wall);
    let podium = ItemType {
        extra: Extra::Podium,
        takeable: true,
        ..ItemType::default()
    };
    for id in [RENOWN, TENACITY, VIGOUR, KIT] {
        types.insert(id, podium);
    }
    let inbox = ItemType {
        extra: Extra::Container,
        capacity: 20,
        takeable: true,
        wear: Some(Wear::Slot(slot::STORE_INBOX)),
        ..ItemType::default()
    };
    types.insert(INBOX, inbox);
    types
        .apply_xml(
            r#"<items><item id="35973" article="a" name="podium of renown"/>
            <item id="42367" article="a" name="podium of tenacity"/>
            <item id="38707" article="a" name="podium of vigour"/></items>"#
                .as_bytes(),
        )
        .unwrap();
    let item = |type_id| RawItem {
        type_id,
        details: None,
    };
    let tiles: Vec<_> = (0..400)
        .map(|n| (n % 20, n / 20))
        .map(|(x, y)| RawTile {
            position: at(x, y),
            items: match (x, y) {
                (6, 5) => vec![item(GRASS), item(WALL)],
                _ => vec![item(GRASS)],
            },
            ..RawTile::default()
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world
        .wardrobe
        .read(
            r#"<all><outfit type="1" looktype="128" name="Citizen" unlocked="yes"/>
            <outfit type="0" looktype="136" name="Citizen" unlocked="yes"/>
            <outfit type="1" looktype="132" name="Nobleman"/>
            <outfit type="0" looktype="140" name="Noblewoman"/>
            <mount id="4" clientid="371" name="Black Sheep" speed="10"/></all>"#,
        )
        .unwrap();
    world
}

fn enter(world: &mut World, name: &str, character: u32, position: Position) -> CreatureId {
    let mut creature = Creature::new(name, position, 100);
    creature.speed = 200;
    let mut player = Player::default();
    player.character = character;
    player.level = 20;
    player.is_male = true;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.take_events();
    id
}

fn named(name: &str) -> MonsterKind {
    MonsterKind {
        name: name.into(),
        ..MonsterKind::default()
    }
}

fn put(world: &mut World, type_id: u16, position: Position) {
    let item = world.create_item(type_id, 1).unwrap();
    world.lay_down(position, item).unwrap();
}

fn seen(world: &World, position: Position) -> (kinetix_core::Stand, String) {
    let item = world.stack(position).unwrap().last().unwrap();
    let stand = item.look().stand.unwrap_or_default();
    (stand, world.describe_item(&item, 1))
}

fn refusal(world: &mut World) -> Option<Refusal> {
    let mut events = world.take_events().into_iter();
    events.find_map(|event| match event {
        GameEvent::Refused { reason, .. } => Some(reason),
        _ => None,
    })
}

fn show(what: Shown) -> Display {
    Display {
        what,
        direction: Direction::East,
        podium_shown: false,
    }
}

#[test]
fn a_podium_shows_only_what_its_owner_has() {
    let mut world = world();
    let hero = enter(&mut world, "Hero", 1, at(5, 5));
    let place = at(4, 5);
    put(&mut world, RENOWN, place);
    let spot = (place, 1, RENOWN);

    // Nothing to turn yet.
    world.rotate(hero, Spot::Tile(place), 1, RENOWN, 0);
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible));

    let citizen = Outfit {
        look: 128,
        colors: [1, 2, 3, 250],
        mount: 371,
        mount_colors: [9, 8, 7, 6],
        ..Outfit::default()
    };
    world.show_on_podium(hero, spot, show(Shown::Outfit(citizen)), 0);
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible), "no mount");
    world.give_mount(hero, 4);
    world.show_on_podium(hero, spot, show(Shown::Outfit(citizen)), 0);
    assert_eq!(refusal(&mut world), None);
    let (stand, text) = seen(&world, place);
    assert_eq!(stand.outfit.colors, [1, 2, 3, 132]);
    assert_eq!(stand.outfit.mount_colors, [9, 8, 7, 6]);
    assert_eq!((stand.direction, stand.shown), (Direction::East, false));
    assert_eq!(
        text,
        "a podium of renown displaying the Citizen outfit on the Black Sheep mount."
    );

    world.rotate(hero, Spot::Tile(place), 1, RENOWN, 0);
    let (turned, _) = seen(&world, place);
    assert_eq!(turned.direction, Direction::South);
    assert_eq!(turned.outfit, stand.outfit);

    // The other sex of an outfit, once it has the outfit.
    let noble = Outfit {
        look: 140,
        ..Outfit::default()
    };
    world.show_on_podium(hero, spot, show(Shown::Outfit(noble)), 0);
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible));
    world.give_outfit(hero, 132, 0);
    world.show_on_podium(hero, spot, show(Shown::Outfit(noble)), 0);
    assert_eq!(refusal(&mut world), None);
    let (_, text) = seen(&world, place);
    assert_eq!(text, "a podium of renown displaying the Noblewoman outfit.");

    // A creature has no place on this one.
    let creature = Shown::Creature {
        race: 1,
        shown: true,
    };
    world.show_on_podium(hero, spot, show(creature), 0);
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible));

    world.open_podium(hero, (Spot::Tile(place), 1, RENOWN), 0);
    let events = world.take_events();
    assert!(events.iter().any(|event| matches!(
        event,
        GameEvent::PodiumOpened {
            kind: PodiumKind::Renown,
            type_id: RENOWN,
            ..
        }
    )));
}

#[test]
fn creatures_stand_on_a_podium_once_they_are_known() {
    let mut world = world();
    let mut rat = named("Rat");
    rat.outfit.look = 21;
    rat.beast = Some(Box::new(Beast {
        race: 30,
        steps: [1, 2, 3],
        ..Beast::default()
    }));
    world.define_monster(rat);
    let mut head = named("Tentugly's Head");
    head.outfit.item = 35105;
    head.boss = Some(Boss {
        race: 40,
        rank: BossRank::Nemesis,
    });
    world.define_monster(head);
    let hero = enter(&mut world, "Hero", 1, at(5, 5));
    put(&mut world, TENACITY, at(4, 5));
    put(&mut world, VIGOUR, at(5, 4));
    let creature = |race| Shown::Creature { race, shown: true };

    let place = (at(4, 5), 1, TENACITY);
    let kill = |world: &mut World, name, times| {
        let kind = Arc::clone(world.monster_kind(name).unwrap());
        world.count_kills(hero, &kind, times);
    };
    kill(&mut world, "Rat", 2);
    world.show_on_podium(hero, place, show(creature(30)), 0);
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible));
    kill(&mut world, "Rat", 1);
    world.show_on_podium(hero, place, show(creature(30)), 0);
    assert_eq!(refusal(&mut world), None);
    let (stand, text) = seen(&world, at(4, 5));
    assert_eq!((stand.race, stand.outfit.look), (30, 21));
    assert_eq!(text, "a podium of tenacity displaying Rat.");
    // Hidden, it is still the one chosen; and no race means the same one.
    let hidden = Shown::Creature {
        race: 0,
        shown: false,
    };
    world.show_on_podium(hero, place, show(hidden), 0);
    let (stand, text) = seen(&world, at(4, 5));
    assert_eq!((stand.race, stand.outfit.look), (30, 0));
    assert_eq!(text, "a podium of tenacity.");

    let place = (at(5, 4), 1, VIGOUR);
    world.show_on_podium(hero, place, show(creature(40)), 0);
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible));
    kill(&mut world, "Tentugly's Head", 3);
    world.show_on_podium(hero, place, show(creature(40)), 0);
    let (stand, text) = seen(&world, at(5, 4));
    assert_eq!(stand.outfit.item, 39003);
    assert_eq!(text, "a podium of vigour displaying Tentugly.");
}

#[test]
fn the_first_boss_known_well_gives_one_podium() {
    let mut world = world();
    for race in [40, 41] {
        let mut boss = named(&format!("Boss {race}"));
        boss.boss = Some(Boss {
            race,
            rank: BossRank::Nemesis,
        });
        world.define_monster(boss);
    }
    let hero = enter(&mut world, "Hero", 1, at(5, 5));
    let gifts = |world: &World| {
        let inbox = world.worn_handle(hero, slot::STORE_INBOX).unwrap();
        let inside = world.item_of(inbox).unwrap().contents().unwrap();
        let inside = world.container(inside).unwrap().items();
        inside.map(|item| item.type_id()).collect::<Vec<_>>()
    };
    world.equip(hero, Vec::new());
    for (race, times, given) in [(40, 1, 0), (40, 2, 1), (41, 5, 1), (40, 9, 1)] {
        let kind = Arc::clone(world.boss(race).unwrap());
        world.count_kills(hero, &kind, times);
        assert_eq!(gifts(&world), vec![KIT; given]);
    }
}

#[test]
fn nobody_is_looked_at_without_leave() {
    let mut world = world();
    let ana = enter(&mut world, "Ana", 1, at(5, 5));
    let bia = enter(&mut world, "Bia", 2, at(7, 5));
    let far = enter(&mut world, "Far", 3, at(19, 19));
    assert_eq!(world.inspect(ana, bia), Err(Refusal::MayNotInspect));

    world.draw_near(ana, bia, ClosenessRequest::Ask);
    let asked = world.take_events();
    assert_eq!(asked.len(), 2, "Bia is told, and both see it");
    assert_eq!(world.closeness_state(ana, bia), 2);
    assert_eq!(world.closeness_state(bia, ana), 1);
    world.draw_near(ana, bia, ClosenessRequest::Ask);
    assert!(
        world.take_events().is_empty(),
        "asking again bothers nobody"
    );

    world.draw_near(bia, ana, ClosenessRequest::Allow);
    assert_eq!(world.inspect(ana, bia), Ok(()));
    assert_eq!(world.inspect(bia, ana), Err(Refusal::MayNotInspect));
    assert_eq!(world.closeness_state(ana, bia), 4);
    world.draw_near(bia, ana, ClosenessRequest::Revoke);
    assert_eq!(world.closeness_state(ana, bia), 0);
    assert!(world.inspect(ana, bia).is_err());

    world.open_to_all(bia, true);
    assert_eq!(world.inspect(ana, bia), Ok(()));
    assert!(world.inspect(far, bia).is_err(), "out of sight");
    world.take_events();
    world.draw_near(far, bia, ClosenessRequest::Allow);
    world.draw_near(bia, bia, ClosenessRequest::Allow);
    assert!(world.take_events().is_empty());
}

#[test]
fn a_player_chooses_who_finds_it() {
    let mut world = world();
    let guild = |id: u32, name: &str| GuildRecord {
        id,
        name: name.into(),
        ranks: vec![GuildRank {
            id: id * 10,
            name: "Member".into(),
            level: 1,
        }],
        ..GuildRecord::default()
    };
    world.load_guilds(vec![guild(1, "Knights"), guild(2, "Mages")], Vec::new());
    let ana = enter(&mut world, "Ana", 1, at(5, 5));
    let bia = enter(&mut world, "Bia", 2, at(7, 5));
    assert!(world.may_find(ana, bia), "only for optional PvP");
    world.realm = kinetix_game::Realm::Optional;
    world.take_events();
    assert!(!world.may_find(ana, bia));
    assert_eq!(
        world.take_events(),
        [GameEvent::SearchPrevented { id: bia }]
    );

    let rules = |world: &mut World, change: fn(&mut kinetix_game::ExivaRules)| {
        let player = world.creature_mut(bia).unwrap().player_mut().unwrap();
        player.exiva = kinetix_game::ExivaRules::default();
        change(&mut player.exiva);
    };
    rules(&mut world, |it| it.everyone = true);
    assert!(world.may_find(ana, bia));
    rules(&mut world, |it| it.players.push((1, "Ana".into())));
    assert!(world.may_find(ana, bia));
    rules(&mut world, |it| {
        it.players.push((1, "Ana".into()));
        it.listed_players = false;
    });
    assert!(!world.may_find(ana, bia));
    rules(&mut world, |_| ());
    world.befriend(bia, 1, "Ana");
    assert!(world.may_find(ana, bia), "a friend");
    world.unfriend(bia, 1);

    let join = |world: &mut World, id, guild| {
        let seat = GuildSeat {
            guild,
            rank: guild * 10,
            nick: "".into(),
        };
        world.set_guild(id, Some(seat));
    };
    join(&mut world, ana, 1);
    assert!(!world.may_find(ana, bia));
    rules(&mut world, |it| it.guilds.push((1, "Knights".into())));
    assert!(world.may_find(ana, bia), "of a guild it named");
    rules(&mut world, |_| ());
    join(&mut world, bia, 1);
    assert!(world.may_find(ana, bia), "of its own guild");
}

#[test]
fn in_optional_pvp_players_leave_each_other_alone() {
    let mut world = world();
    let ana = enter(&mut world, "Ana", 1, at(5, 5));
    let bia = enter(&mut world, "Bia", 2, at(7, 5));
    assert_eq!(world.may_harm(ana, bia), Ok(()));
    world.realm = kinetix_game::Realm::Optional;
    assert_eq!(world.may_harm(ana, bia), Err(Refusal::CannotAttackPlayer));
}

#[test]
fn a_player_turns_to_a_wall_only_if_it_wants() {
    let mut world = world();
    let hero = enter(&mut world, "Hero", 1, at(5, 5));
    let facing = |world: &World| world.creature(hero).unwrap().direction();
    assert_eq!(facing(&world), Direction::South);
    world.follow_path(hero, vec![Direction::East], 0);
    assert_eq!(world.creature(hero).unwrap().position(), at(5, 5));
    assert_eq!(facing(&world), Direction::South);
    world
        .creature_mut(hero)
        .unwrap()
        .player_mut()
        .unwrap()
        .turns_when_blocked = true;
    world.take_events();
    world.follow_path(hero, vec![Direction::East], 5000);
    assert_eq!(facing(&world), Direction::East);
    let events = world.take_events();
    assert!(events.contains(&GameEvent::Turned { id: hero }));
    assert!(world.jump(hero, at(9, 9)).is_err(), "only for the staff");
}
