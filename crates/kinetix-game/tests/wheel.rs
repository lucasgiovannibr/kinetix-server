// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The wheel of destiny: what may be asked of it and what it does in a fight.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use kinetix_core::{Data, Element, Position};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    notes::Notes,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Ailment, Aim, Blow, Creature, CreatureId, CreatureKind, GameEvent, Gem, GemOrder, MonsterKind,
    Origin, Player, Points, Quality, Refusal, SLICES, SpellFacts, SpellRules, Strike, Wheel, World,
    experience_for_level,
};

const GRASS: u16 = 1;
const BACKPACK: u16 = 2;
const RAW: [u16; 3] = [44_602, 44_603, 44_604];
const LESSER: u16 = 46_625;
const GREATER: u16 = 46_626;
const RICH: u64 = 1_000_000_000_000;
const DEATH: u16 = 261;

fn at(x: u16) -> Position {
    Position::new(100 + x, 100, 7)
}

/// A strip of grass whose first column is a protection zone.
fn world() -> World {
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    let plain = ItemType {
        takeable: true,
        weight: 100,
        ..ItemType::default()
    };
    let pile = ItemType {
        extra: Extra::Count,
        ..plain
    };
    let mut types = ItemTypes::default();
    types.insert(GRASS, ground);
    types.insert(
        BACKPACK,
        ItemType {
            extra: Extra::Container,
            capacity: 20,
            wear: Some(Wear::Slot(3)),
            ..plain
        },
    );
    let calm = Notes {
        mantra: 12,
        ..Notes::default()
    };
    types.set_notes(BACKPACK, calm);
    for id in RAW.into_iter().chain([LESSER, GREATER, 3031, 3035, 3043]) {
        types.insert(id, pile);
    }
    let tiles: Vec<_> = (0..60)
        .map(|n| RawTile {
            position: Position::new(100 + n % 12, 98 + n / 12, 7),
            flags: u32::from(n % 12 == 0),
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.choose_luck(7);
    world
}

fn someone(world: &mut World, vocation: u8, level: u32, position: Position) -> CreatureId {
    let character = 1 + world.players().count() as u32;
    let mut creature = Creature::new(format!("Player {character}"), position, 1000);
    let mut player = Player::default().with_bank(RICH);
    player.character = character;
    player.level = level;
    player.experience = experience_for_level(level);
    player.vocation = vocation;
    player.premium_until = u32::MAX;
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    let _ = world.give(id, BACKPACK, 1);
    id
}

fn knight(world: &mut World, level: u32) -> CreatureId {
    someone(world, 8, level, at(0))
}

fn with(slices: &[(usize, u16)]) -> Points {
    let mut points = [0; SLICES];
    for &(slice, amount) in slices {
        points[slice - 1] = amount;
    }
    points
}

fn wheel(world: &World, id: CreatureId) -> &Wheel {
    world.wheel(id).unwrap()
}

/// Everything that was refused since the last time.
fn refused(world: &mut World) -> Vec<Refusal> {
    let events = world.take_events().into_iter();
    events
        .filter_map(|event| match event {
            GameEvent::Refused { reason, .. } => Some(reason),
            _ => None,
        })
        .collect()
}

fn order(world: &mut World, id: CreatureId, order: GemOrder) {
    world.set_time(world.now() + 1000);
    world.use_gems(id, order);
}

/// Changes the wheel directly, as if it had been loaded.
fn load(world: &mut World, id: CreatureId, change: impl FnOnce(&mut Wheel)) {
    let creature = world.creature_mut(id).unwrap();
    let loaded = &mut creature.player_mut().unwrap().wheel;
    change(loaded);
    let (points, vessels) = (loaded.points, loaded.vessels());
    // Put again from nothing, which can be done anywhere.
    loaded.points = with(&[]);
    for gem in &mut loaded.gems {
        gem.vessel = None;
    }
    world.apply_wheel(id, &points, vessels);
    assert_eq!(refused(world), []);
}

fn target(world: &mut World, health: u32, position: Position) -> CreatureId {
    world.define_monster(MonsterKind {
        name: "Dummy".into(),
        max_health: health,
        ..MonsterKind::default()
    });
    world.create_monster("Dummy", position, None, true).unwrap()
}

/// Lets some seconds go by.
fn live(world: &mut World, seconds: u64) {
    let end = world.now() + seconds * 1000;
    while world.next_due_at().is_some_and(|due| due <= end) {
        let due = world.next_due_at().unwrap();
        world.set_time(due);
        world.take_due(due);
    }
    world.set_time(end);
}

fn hit(world: &mut World, by: CreatureId, target: CreatureId, blow: Blow) -> u32 {
    let before = world.creature(target).unwrap().health();
    let strike = Strike {
        blow,
        ..Strike::default()
    };
    world.strike(Some(by), Aim::Creature(target), &strike);
    before - world.creature(target).map_or(0, Creature::health)
}

fn blow(spell: u16, amount: u32) -> Blow {
    Blow {
        element: Element::Death,
        amount: Some((amount, amount)),
        spell,
        ..Blow::default()
    }
}

#[test]
fn only_promoted_premium_players_have_one() {
    let mut world = world();
    let young = knight(&mut world, 50);
    let plain = someone(&mut world, 4, 100, at(0));
    let ready = knight(&mut world, 51);
    let paths = [young, plain, ready].map(|id| world.wheel_path(id).is_some());
    assert_eq!(paths, [false, false, true]);
    world.apply_wheel(plain, &with(&[(15, 1)]), [None; 8]);
    assert_eq!(refused(&mut world), [Refusal::NotPossible]);
    let player = world.creature_mut(ready).unwrap().player_mut().unwrap();
    player.premium_until = 0;
    assert!(world.wheel_path(ready).is_none());
}

#[test]
fn points_are_put_all_or_nothing() {
    let mut world = world();
    let id = knight(&mut world, 150);
    assert_eq!(world.wheel_points(id), (100, 0));
    let health = world.creature(id).unwrap().max_health();
    let capacity = world.creature(id).unwrap().player().unwrap().capacity;
    world.apply_wheel(id, &with(&[(22, 50), (15, 50)]), [None; 8]);
    assert_eq!(refused(&mut world), []);
    let creature = world.creature(id).unwrap();
    assert_eq!(creature.max_health(), health + 150);
    assert_eq!(creature.player().unwrap().capacity, capacity + 250 * 100);

    // One too many, one that nothing leads to and one above its most.
    for wrong in [
        with(&[(22, 50), (15, 50), (16, 1)]),
        with(&[(22, 49), (28, 1)]),
        with(&[(15, 51)]),
    ] {
        world.apply_wheel(id, &wrong, [None; 8]);
        assert_eq!(refused(&mut world), [Refusal::NotPossible]);
        assert_eq!(wheel(&world, id).points, with(&[(22, 50), (15, 50)]));
    }
}

#[test]
fn points_are_only_taken_back_in_a_protection_zone() {
    let mut world = world();
    let id = someone(&mut world, 8, 150, at(3));
    world.apply_wheel(id, &with(&[(15, 10)]), [None; 8]);
    world.apply_wheel(id, &with(&[(15, 20)]), [None; 8]);
    assert_eq!(refused(&mut world), []);
    world.apply_wheel(id, &with(&[(15, 5)]), [None; 8]);
    assert_eq!(refused(&mut world), [Refusal::OnlyInProtectionZone]);
    assert_eq!(wheel(&world, id).points, with(&[(15, 20)]));
}

#[test]
fn scrolls_and_shrines_give_points() {
    let mut world = world();
    let id = knight(&mut world, 60);
    assert!(world.read_scroll(id, "basic") && world.read_scroll(id, "advanced"));
    assert!(!world.read_scroll(id, "basic"), "only once");
    assert!(!world.read_scroll(id, "unknown"));
    assert_eq!(world.wheel_points(id), (10, 25));
    let shop = "task-board.wheel.multiplier";
    let player = world.creature_mut(id).unwrap().player_mut().unwrap();
    player.data.set(shop, Some(Data::Whole(4)));
    assert_eq!(world.wheel_points(id), (10, 28));
    let player = world.creature_mut(id).unwrap().player_mut().unwrap();
    player.data.set(shop, None);
    world.set_shrines("storage.1", 11);
    let monk = someone(&mut world, 10, 60, at(0));
    for (who, seen, extra) in [(monk, 10, 0), (monk, 11, 10), (id, 11, 25)] {
        let player = world.creature_mut(who).unwrap().player_mut().unwrap();
        player.data.set("storage.1", Some(Data::Whole(seen)));
        assert_eq!(world.wheel_points(who).1, extra);
    }
}

#[test]
fn everyone_begins_with_some_gems_once() {
    let mut world = world();
    let id = knight(&mut world, 100);
    world.open_wheel(id);
    world.open_wheel(id);
    let gems = &wheel(&world, id).gems;
    let count = |quality| gems.iter().filter(|gem| gem.quality == quality).count();
    assert_eq!(Quality::ALL.map(count), [4, 4, 0]);
    let mut numbers: Vec<_> = gems.iter().map(|gem| gem.number).collect();
    numbers.dedup();
    assert_eq!(numbers.len(), 8);
}

#[test]
fn revealing_takes_the_gem_and_the_gold_together() {
    let mut world = world();
    let id = knight(&mut world, 100);
    let reveal = GemOrder::Reveal(Quality::Greater);
    order(&mut world, id, reveal);
    assert_eq!(world.bank(id), RICH, "without a gem nothing is paid");
    world.give(id, RAW[2], 2).unwrap();
    order(&mut world, id, reveal);
    assert_eq!(world.bank(id), RICH - 6_000_000);
    assert_eq!(world.gem_parts(id), [0, 0, 1, 0, 0]);
    assert_eq!(wheel(&world, id).gems.len(), 1);
    // Asked again at once, as a client that sends the same thing twice.
    world.use_gems(id, reveal);
    assert_eq!(wheel(&world, id).gems.len(), 1);
}

#[test]
fn a_gem_that_is_gone_stays_gone() {
    let mut world = world();
    let id = knight(&mut world, 100);
    world.open_wheel(id);
    let [first, second] = [0, 1].map(|place| wheel(&world, id).gems[place].number);
    order(&mut world, id, GemOrder::Lock(first));
    order(&mut world, id, GemOrder::Dismantle(first));
    assert_eq!(wheel(&world, id).gems.len(), 8, "it is locked");
    order(&mut world, id, GemOrder::Lock(first));
    order(&mut world, id, GemOrder::Dismantle(first));
    order(&mut world, id, GemOrder::Dismantle(first));
    assert_eq!(wheel(&world, id).gems.len(), 7);
    assert!(
        wheel(&world, id)
            .gems
            .iter()
            .any(|gem| gem.number == second)
    );
    assert!((1..=5).contains(&world.gem_parts(id)[3]));
}

#[test]
fn gems_go_only_where_they_fit() {
    let mut world = world();
    let id = knight(&mut world, 200);
    world.open_wheel(id);
    let numbers: Vec<_> = wheel(&world, id).gems.iter().map(|it| it.number).collect();
    let (lesser, regular) = (Some(numbers[0]), Some(numbers[4]));
    let points = with(&[(22, 50), (15, 50)]);
    let put = |world: &mut World, first, second, third| {
        let mut vessels = [None; 8];
        vessels[..3].copy_from_slice(&[first, second, third]);
        world.apply_wheel(id, &points, vessels);
        refused(world).is_empty()
    };
    let _ = world.take_events();
    assert!(!put(&mut world, regular, None, None), "another quality");
    assert!(!put(&mut world, Some(999), None, None), "nobody has it");
    assert!(put(&mut world, lesser, regular, None));
    let _ = world.take_events();
    order(&mut world, id, GemOrder::Dismantle(numbers[0]));
    assert_eq!(refused(&mut world), [Refusal::NotPossible], "it is in use");
    // The fourth vessel takes lesser gems too, but not the same one.
    let mut twice = [None; 8];
    twice[0] = lesser;
    twice[3] = lesser;
    world.apply_wheel(id, &points, twice);
    assert_eq!(refused(&mut world), [Refusal::NotPossible]);
    assert_eq!(wheel(&world, id).vessels()[..2], [lesser, regular]);
}

#[test]
fn another_mod_is_paid_for_when_asked() {
    let mut world = world();
    let id = knight(&mut world, 100);
    world.open_wheel(id);
    let gem = wheel(&world, id).gems[0];
    let (ask, take) = (
        GemOrder::Reshape {
            gem: gem.number,
            place: 0,
        },
        GemOrder::Accept {
            gem: gem.number,
            place: 0,
        },
    );
    order(&mut world, id, take);
    assert_eq!(wheel(&world, id).gems[0], gem, "nothing was offered");
    world.give(id, LESSER, 5).unwrap();
    order(
        &mut world,
        id,
        GemOrder::Reshape {
            gem: gem.number,
            place: 1,
        },
    );
    assert_eq!(world.bank(id), RICH, "it has a single mod");
    let _ = world.take_events();
    order(&mut world, id, ask);
    assert_eq!(world.bank(id), RICH - 125_000);
    let events = world.take_events().into_iter();
    let offered = events.filter_map(|event| match event {
        GameEvent::GemOffered { gem, .. } => Some(gem.mods[0]),
        _ => None,
    });
    let offered: Vec<_> = offered.collect();
    assert_ne!(offered, [gem.mods[0]]);
    assert_eq!(wheel(&world, id).gems[0], gem, "not taken yet");
    order(&mut world, id, take);
    assert_eq!(vec![wheel(&world, id).gems[0].mods[0]], offered);
    order(&mut world, id, take);
    assert_eq!(world.gem_parts(id)[3], 4);
}

#[test]
fn better_mods_cost_more_and_end_in_a_point() {
    let mut world = world();
    let id = knight(&mut world, 100);
    world.give(id, LESSER, 60).unwrap();
    let improve = GemOrder::Improve {
        supreme: false,
        number: 31,
    };
    for _ in 0..5 {
        order(&mut world, id, improve);
    }
    let own = wheel(&world, id);
    assert_eq!((own.basic_grades[31], own.mod_points()), (3, 1));
    assert_eq!(world.gem_parts(id)[3], 60 - 5 - 15 - 30);
    assert_eq!(world.bank(id), RICH - 37_000_000);
    // Those that do not exist or belong to others.
    for (supreme, number) in [(false, 32), (false, 200), (true, 60), (true, 255)] {
        order(&mut world, id, GemOrder::Improve { supreme, number });
    }
    assert_eq!(world.bank(id), RICH - 37_000_000);
}

#[test]
fn spells_cost_less_and_come_back_sooner() {
    let mut world = world();
    let id = knight(&mut world, 1000);
    let berserk = SpellRules {
        number: 105,
        mana: 340,
        cooldown: 6_000,
        groups: [(1, 2_000), (0, 0)],
        ..SpellRules::default()
    };
    for (number, vocation) in [(105, 8), (80, 8), (57, 7), (DEATH, 8)] {
        world.note_spell(SpellFacts {
            rules: SpellRules { number, ..berserk },
            vocations: vec![vocation],
            lesson: (number == 80).then(|| "spell.berserk".into()),
        });
    }
    assert_eq!(world.known_spells(id), [105]);
    assert_eq!(world.altered_spells(id), []);
    world.apply_wheel(id, &with(&[(16, 50)]), [None; 8]);
    assert_eq!(world.altered(id, &berserk).mana, 310);
    let changes = world.altered_spells(id);
    assert_eq!(changes.len(), 1);
    assert_eq!(
        (changes[0].spell, changes[0].kind, changes[0].by),
        (105, 0, -30)
    );
}

#[test]
fn stages_teach_spells() {
    let mut world = world();
    let id = knight(&mut world, 1000);
    assert_eq!(world.taught_by_wheel(id, DEATH), Some(false));
    assert_eq!(world.taught_by_wheel(id, 80), None);
    load(&mut world, id, |wheel| {
        wheel.points = with(&[(16, 50), (10, 75), (17, 75)])
    });
    assert_eq!(world.taught_by_wheel(id, DEATH), Some(true));
    let throw = SpellRules {
        number: DEATH,
        cooldown: 18_000,
        ..SpellRules::default()
    };
    assert_eq!(world.altered(id, &throw).cooldown, 18_000);
}

#[test]
fn blows_get_stronger() {
    let mut world = world();
    let id = someone(&mut world, 8, 1000, at(2));
    let whole = target(&mut world, 1_000_000, at(3));
    let base = hit(&mut world, id, whole, blow(105, 10_000));
    assert!(base == 10_000 || base == 11_000);
    // Both slices of the perk, and more to get a stage.
    let points = with(&[
        (16, 50),
        (17, 75),
        (11, 100),
        (15, 50),
        (14, 75),
        (13, 100),
        (19, 100),
        (25, 150),
        (31, 200),
    ]);
    world.apply_wheel(id, &points, [None; 8]);
    assert_eq!(refused(&mut world), []);
    let powers = wheel(&world, id).powers().clone();
    let boosted = powers.boost(105);
    let expected = |critical: u32| {
        10_000 * (100 + critical) / 100 * (10_000 + boosted.damage) / 10_000
            + u32::from(powers.flat)
    };
    let done = hit(&mut world, id, whole, blow(105, 10_000));
    assert!([expected(0), expected(10)].contains(&done), "{done}");
    assert!(powers.flat > 0 && boosted.damage == 1_000);
}

#[test]
fn a_throw_finishes_the_weak() {
    let mut world = world();
    let id = someone(&mut world, 8, 1000, at(2));
    world.apply_wheel(id, &with(&[(16, 50), (10, 75), (17, 75)]), [None; 8]);
    let flat = u32::from(wheel(&world, id).powers().flat);
    let weak = target(&mut world, 100_000, at(3));
    let done = hit(&mut world, id, weak, blow(DEATH, 1_000));
    assert!([1_000 + flat, 1_100 + flat].contains(&done));
    let mut left = blow(0, 70_000);
    left.origin = Origin::Script;
    hit(&mut world, id, weak, left);
    assert!(world.creature(weak).unwrap().health() < 30_000);
    let done = hit(&mut world, id, weak, blow(DEATH, 1_000));
    assert!([(1_000 + flat) * 2, (1_100 + flat) * 2].contains(&done));
}

#[test]
fn the_gift_of_life_saves_once() {
    let mut world = world();
    let id = someone(&mut world, 8, 1000, at(2));
    world.apply_wheel(id, &with(&[(15, 50), (14, 75), (9, 75)]), [None; 8]);
    assert_eq!(world.gift_of_life(id), Some((20, 30 * 3600)));
    let most = world.creature(id).unwrap().max_health();
    let kill = |world: &mut World, more: u32| {
        let health = world.creature(id).unwrap().health();
        world.finish_wound(
            id,
            [(Element::Death, health + more), Default::default()],
            None,
            kinetix_game::Mark::default(),
        );
        world.creature(id).map_or(0, Creature::health)
    };
    // What it gets back, less what the blow had beyond its health.
    assert_eq!(kill(&mut world, 10), most / 5 - 10);
    assert_eq!(world.gift_wait(id), Some((30 * 3600, 30 * 3600, false)));
    assert_eq!(kill(&mut world, 10), 0, "only once");
}

#[test]
fn no_gift_is_enough_for_the_largest_blows() {
    let mut world = world();
    let id = someone(&mut world, 8, 1000, at(2));
    world.apply_wheel(id, &with(&[(15, 50), (14, 75), (9, 75)]), [None; 8]);
    let health = world.creature(id).unwrap().health();
    let most = world.creature(id).unwrap().max_health();
    world.finish_wound(
        id,
        [(Element::Death, health + most / 5 + 1), Default::default()],
        None,
        kinetix_game::Mark::default(),
    );
    assert_eq!(world.creature(id).map_or(0, Creature::health), 0);
}

#[test]
fn a_crowd_makes_knights_stronger() {
    let mut world = world();
    let id = someone(&mut world, 8, 1000, at(5));
    load(&mut world, id, |wheel| {
        wheel.points = with(&[(15, 50), (14, 75), (13, 100), (7, 150), (1, 200)]);
    });
    let shield = world.skill_level(id, 5);
    let sword = world.skill_level(id, 2);
    let around = [(-1, -1), (0, -1), (1, -1), (-1, 0), (1, 0), (0, 1)];
    let monsters = around.map(|(dx, dy)| {
        let place = at(5).offset(dx, dy, 0).unwrap();
        target(&mut world, 1000, place)
    });
    hit(&mut world, id, monsters[0], blow(0, 1));
    live(&mut world, 3);
    assert_eq!(world.skill_level(id, 5), shield + 12);
    assert_eq!(world.skill_level(id, 2), sword + 2);
}

#[test]
fn gems_protect_from_their_element() {
    let mut world = world();
    let id = someone(&mut world, 8, 1000, at(2));
    load(&mut world, id, |wheel| {
        wheel.points = with(&[(22, 50)]);
        wheel.gems = vec![Gem {
            number: 1,
            quality: Quality::Lesser,
            mods: [3, 0, 0],
            locked: false,
            vessel: Some(0),
        }];
    });
    let monster = target(&mut world, 1000, at(3));
    let burn = |element| Blow {
        element,
        amount: Some((100, 100)),
        ..Blow::default()
    };
    let cold = hit(&mut world, monster, id, burn(Element::Ice));
    let hot = hit(&mut world, monster, id, burn(Element::Fire));
    assert_eq!(hot, cold * 98 / 100);
}

#[test]
fn a_monk_who_guides_shares_its_mantra() {
    let mut world = world();
    let monk = someone(&mut world, 10, 1000, at(2));
    let knight = someone(&mut world, 8, 1000, at(4));
    load(&mut world, monk, |wheel| {
        wheel.points = with(&[(15, 50), (14, 75), (13, 100), (7, 150), (1, 200)])
    });
    let monster = target(&mut world, 1000, at(3));
    let burn = |origin| Blow {
        element: Element::Fire,
        amount: Some((100, 100)),
        origin,
        ..Blow::default()
    };
    let alone = hit(&mut world, monster, knight, burn(Origin::Condition));
    let own = hit(&mut world, monster, knight, burn(Origin::Spell));
    assert_eq!((world.shared_mantra(knight), alone - own), (12, 12));
    world.invite(monk, knight);
    world.join_party(knight, monk);
    // Only one who fights guides the others, and not itself.
    assert_eq!(world.shared_mantra(knight), 12);
    let shown = GameEvent::SkillsChanged { id: knight };
    assert!(world.take_events().contains(&shown));
    hit(&mut world, monk, monster, blow(0, 1));
    assert_eq!(world.shared_mantra(knight), 24);
    assert!(world.take_events().contains(&shown));
    // Told of when it begins, not with every blow.
    hit(&mut world, monk, monster, blow(0, 1));
    assert!(!world.take_events().contains(&shown));
    assert_eq!(world.shared_mantra(monk), 12);
    let guided = hit(&mut world, monster, knight, burn(Origin::Spell));
    assert_eq!(alone - guided, 24);
    world.take_events();
    world.cure(monk, Ailment::InFight);
    assert_eq!(world.shared_mantra(knight), 12);
    assert!(world.take_events().contains(&shown));
}
