// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Guilds: who is a mate or an enemy, the bank, and wars.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Element, GuildChange, GuildRank, GuildRecord, GuildSeat, GuildWar, Position};
use kinetix_data::{
    items::{ItemType, ItemTypes, Layer},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Channel, Creature, CreatureId, CreatureKind, Emblem, GameEvent, Player, Refusal, World,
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

fn guild(id: u32, name: &str, bank: u64) -> GuildRecord {
    let rank = |level: u8| GuildRank {
        id: id * 10 + u32::from(level),
        name: format!("Level {level}").into(),
        level,
    };
    GuildRecord {
        id,
        name: name.into(),
        bank,
        members: 2,
        ranks: vec![rank(3), rank(2), rank(1)],
        ..GuildRecord::default()
    }
}

/// Ana leads the Knights, where Bia is; Caio leads the Mages. Davi has none.
fn four(wars: Vec<GuildWar>) -> (World, [CreatureId; 4]) {
    let mut world = world();
    world.load_guilds(vec![guild(1, "Knights", 500), guild(2, "Mages", 0)], wars);
    let people = [
        ("Ana", Some((1, 13))),
        ("Bia", Some((1, 11))),
        ("Caio", Some((2, 23))),
        ("Davi", None),
    ];
    let mut x = 4;
    let people = people.map(|(name, place)| {
        x += 1;
        let id = player(&mut world, name, (60, 4), at(x, 5));
        let seat = place.map(|(guild, rank)| GuildSeat {
            guild,
            rank,
            nick: "".into(),
        });
        world.set_guild(id, seat);
        id
    });
    (world, people)
}

fn war(kill_limit: u32) -> GuildWar {
    GuildWar {
        id: 7,
        guilds: [2, 1],
        kill_limit,
        ..GuildWar::default()
    }
}

fn kill(world: &mut World, killer: CreatureId, victim: CreatureId) {
    let hurt = [(Element::Pure, 100_000), (Element::Pure, 0)];
    world.finish_wound(victim, hurt, Some(killer), kinetix_game::Mark::default());
    world.take_fallen();
}

fn news(world: &mut World, id: CreatureId) -> Vec<String> {
    let events = world.take_events().into_iter();
    let texts = events.filter_map(|event| match event {
        GameEvent::Told { id: to, text, .. } if to == id => Some(text.to_string()),
        _ => None,
    });
    texts.collect()
}

#[test]
fn emblems_tell_mates_enemies_and_others() {
    let (world, [ana, bia, caio, davi]) = four(Vec::new());
    assert_eq!(world.emblem_seen(ana, bia), Emblem::Member);
    assert_eq!(world.emblem_seen(ana, ana), Emblem::Member);
    assert_eq!(world.emblem_seen(ana, caio), Emblem::Other);
    assert_eq!(world.emblem_seen(davi, caio), Emblem::Other);
    assert_eq!(world.emblem_seen(caio, davi), Emblem::None);
    let (world, [ana, bia, caio, davi]) = four(vec![war(0)]);
    assert_eq!(world.emblem_seen(ana, bia), Emblem::Ally);
    assert_eq!(world.emblem_seen(ana, caio), Emblem::Enemy);
    assert_eq!(world.emblem_seen(davi, caio), Emblem::Neutral);
}

#[test]
fn a_war_that_reached_its_time_is_over() {
    let mut over = war(0);
    over.ends_at = 1;
    let (mut world, [ana, _, caio, _]) = four(vec![over]);
    world.set_time(1_800_000_000_000);
    assert_eq!(world.emblem_seen(ana, caio), Emblem::Other);
}

#[test]
fn only_mates_share_the_channel_named_after_the_guild() {
    let (world, [ana, bia, caio, davi]) = four(Vec::new());
    assert_eq!(world.channel_name(bia, Channel::Guild), "Knights");
    assert!(world.may_join(ana, Channel::Guild) && !world.may_join(davi, Channel::Guild));
    assert!(world.share_channel(ana, bia, Channel::Guild));
    assert!(!world.share_channel(ana, caio, Channel::Guild));
}

#[test]
fn only_who_answers_for_the_guild_writes_its_message() {
    let (mut world, [ana, bia, _, davi]) = four(Vec::new());
    for nobody in [bia, davi] {
        assert_eq!(world.write_motto(nobody, "Mine"), Err(Refusal::NotPossible));
    }
    let long = format!("  To\u{7} war {}", "é".repeat(400));
    world.write_motto(ana, &long).unwrap();
    let motto = &world.guild(1).unwrap().motto;
    assert!(motto.starts_with("To war") && motto.chars().count() <= 255);
    assert!(motto.len() <= 1020);
    assert_eq!(world.take_guild_changes().len(), 1);
    assert!(!world.has_guild_changes());
}

#[test]
fn gold_never_appears_or_vanishes_in_the_bank_of_the_guild() {
    let (mut world, [ana, bia, caio, davi]) = four(Vec::new());
    world.set_bank(bia, 100);
    assert_eq!(world.give_to_guild(bia, 101), Err(Refusal::NotEnoughMoney));
    assert_eq!(world.give_to_guild(davi, 0), Err(Refusal::NotPossible));
    world.give_to_guild(bia, 100).unwrap();
    assert_eq!((world.bank(bia), world.guild(1).unwrap().bank), (0, 600));
    assert_eq!(world.take_from_guild(bia, 1), Err(Refusal::NotPossible));
    assert_eq!(world.take_from_guild(caio, 1), Err(Refusal::NotEnoughMoney));
    assert_eq!(
        world.take_from_guild(ana, 601),
        Err(Refusal::NotEnoughMoney)
    );
    world.take_from_guild(ana, 50).unwrap();
    assert_eq!(world.send_to_guild(1, 1, 10), Err(Refusal::NotPossible));
    assert_eq!(world.send_to_guild(1, 9, 10), Err(Refusal::NotPossible));
    assert_eq!(world.send_to_guild(2, 1, 1), Err(Refusal::NotEnoughMoney));
    world.send_to_guild(1, 2, 300).unwrap();
    let banks = [1, 2].map(|guild| world.guild(guild).unwrap().bank);
    assert_eq!((world.bank(ana), banks), (50, [250, 300]));
    // Whoever moved gold is saved with the guilds.
    let traders = world.take_traders();
    assert!(traders.contains(&ana) && traders.contains(&bia));
    let bank = |guild, gold| GuildChange::Bank { guild, gold };
    assert_eq!(world.take_guild_changes(), [bank(1, 250), bank(2, 300)]);
}

#[test]
fn killing_a_mate_or_an_enemy_in_war_is_no_murder() {
    let (mut world, [ana, bia, caio, davi]) = four(vec![war(0)]);
    for (victim, murders) in [(bia, 0), (caio, 0), (davi, 1)] {
        kill(&mut world, ana, victim);
        let killer = world.creature(ana).unwrap().player().unwrap();
        assert_eq!(killer.kills.len(), murders);
    }
}

#[test]
fn a_war_counts_its_dead_until_someone_wins() {
    let (mut world, [ana, bia, caio, davi]) = four(vec![war(1)]);
    kill(&mut world, ana, davi);
    assert!(!world.has_guild_changes());
    world.take_events();
    kill(&mut world, caio, bia);
    let told = news(&mut world, ana);
    let score = "Bia was killed by Caio. The new score is: Knights 0:1 Mages (frags limit: 1)";
    assert!(told.iter().any(|text| text == score), "{told:?}");
    let won = "Mages has just won the war against Knights.";
    assert!(told.iter().any(|text| text == won), "{told:?}");
    let changes = world.take_guild_changes();
    assert!(matches!(
        changes[..],
        [
            GuildChange::Kill { war: 7, by: 2, .. },
            GuildChange::WarOver { war: 7, .. }
        ]
    ));
    assert_eq!(world.emblem_seen(ana, caio), Emblem::Other);
}

#[test]
fn news_from_the_website_do_not_touch_the_gold() {
    let (mut world, [ana, ..]) = four(vec![war(0)]);
    world.take_from_guild(ana, 100).unwrap();
    let mut news = guild(1, "Knights", 500);
    news.motto = "New".into();
    let mut old = war(0);
    old.kills = [9, 9];
    world.refresh_guild(news, &[old]);
    let guild = world.guild(1).unwrap();
    assert_eq!((guild.bank, &*guild.motto), (400, "New"));
}
