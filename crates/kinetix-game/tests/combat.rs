// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Hunts, grows, dies and comes back on a small hand-made map.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use std::sync::Arc;

use kinetix_core::{Direction, Element, Position, Resistances, Spot, StoredItem};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Role},
    map::BaseMap,
    otbm::{RawItem, RawTile, Town},
    spawns::Spawn,
};
use kinetix_game::{
    Act, Affliction, Ailment, Aim, Allegiance, Area, Attack, Beast, Blow, Boss, BossRank, Charm,
    CharmOrder, Creature, CreatureId, CreatureKind, Dose, Drop, Feat, GameEvent, Mark, MessageKind,
    Moment, MonsterKind, OwnCharm, Player, PreyOrder, Refusal, Skill, Skull, SpellRules, Strike,
    Tactics, Tally, Toll, Trigger, Work, World, slot,
};

const GRASS: u16 = 1;
const WALL: u16 = 2;
const SWORD: u16 = 3;
const CORPSE: u16 = 4;
const COIN: u16 = 5;
const FIRE: u16 = 6;
const EMBERS: u16 = 7;
const BOW: u16 = 8;
const ARROW: u16 = 9;
const BACKPACK: u16 = 10;
/// What the reward chest holds for each boss.
const REWARDS: u16 = 19202;
const CRATE: u16 = 11;
/// Its blows reach who stands beside the target.
const CLAYMORE: u16 = 12;
const POOL: u16 = 2889;
const MALE_CORPSE: u16 = 4240;

const SAFE: u32 = 1;
const SIZE: u16 = 24;
/// The corner where players fight for nothing.
const ARENA: Position = Position::new(123, 123, 7);
const PVP: u32 = 1 << 4;

const ITEMS: &str = r#"<items>
<item id="3" name="sword"><attribute key="weaponType" value="sword"/><attribute key="attack" value="50"/></item>
<item id="4" name="dead rat"><attribute key="decayTo" value="0"/><attribute key="duration" value="10"/></item>
<item id="5" name="gold coin" plural="gold coins"/>
<item id="6" name="fire field"><attribute key="type" value="magicfield"/><attribute key="decayTo" value="7"/><attribute key="duration" value="20"/>
  <attribute key="field" value="fire"><attribute key="damage" value="20"/><attribute key="ticks" value="2000"/><attribute key="count" value="3"/></attribute></item>
<item id="7" name="embers"/>
<item id="8" name="bow"><attribute key="weaponType" value="distance"/><attribute key="ammoType" value="arrow"/><attribute key="range" value="6"/></item>
<item id="9" name="arrow"><attribute key="weaponType" value="ammunition"/><attribute key="ammoType" value="arrow"/><attribute key="attack" value="25"/><attribute key="shootType" value="arrow"/><attribute key="maxhitchance" value="90"/></item>
<item id="12" name="claymore"><attribute key="weaponType" value="sword"/><attribute key="attack" value="50"/><attribute key="cleavepercent" value="50"/></item>
</items>"#;

fn types() -> ItemTypes {
    let plain = ItemType {
        takeable: true,
        ..ItemType::default()
    };
    let holder = ItemType {
        extra: Extra::Container,
        capacity: 10,
        ..plain
    };
    let pile = ItemType {
        extra: Extra::Count,
        ..plain
    };
    let mut types = ItemTypes::default();
    for (id, item) in [
        (
            GRASS,
            ItemType {
                layer: Layer::Ground,
                ground_speed: 150,
                ..ItemType::default()
            },
        ),
        (
            WALL,
            ItemType {
                blocks: true,
                blocks_sight: true,
                fixed: true,
                layer: Layer::Bottom,
                ..ItemType::default()
            },
        ),
        (SWORD, plain),
        (CLAYMORE, plain),
        (CORPSE, holder),
        (
            MALE_CORPSE,
            ItemType {
                role: Role::Corpse,
                ..holder
            },
        ),
        (BACKPACK, holder),
        (
            REWARDS,
            // As in the files: nobody can carry it.
            ItemType {
                takeable: false,
                fixed: true,
                ..holder
            },
        ),
        (COIN, pile),
        (
            FIRE,
            ItemType {
                avoided: true,
                fixed: true,
                role: Role::Field,
                ..ItemType::default()
            },
        ),
        (EMBERS, plain),
        (BOW, plain),
        (ARROW, pile),
        (
            CRATE,
            ItemType {
                blocks: true,
                ..plain
            },
        ),
        (POOL, plain),
    ] {
        types.insert(id, item);
    }
    types.apply_xml(ITEMS.as_bytes()).unwrap();
    types
}

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

/// A meadow with a protection zone in its first column and walls where asked.
fn world(walls: &[Position]) -> World {
    let types = types();
    let mut tiles: Vec<_> = (0..SIZE * SIZE)
        .map(|n| {
            let position = at(n % SIZE, n / SIZE);
            let mut items = vec![GRASS];
            if walls.contains(&position) {
                items.push(WALL);
            }
            RawTile {
                position,
                flags: match position {
                    ARENA => PVP,
                    _ if n % SIZE == 0 => SAFE,
                    _ => 0,
                },
                items: items
                    .into_iter()
                    .map(|type_id| RawItem {
                        type_id,
                        details: None,
                    })
                    .collect(),
                ..RawTile::default()
            }
        })
        .collect();
    tiles.shrink_to_fit();
    let mut map = BaseMap::from_tiles(&tiles, &types).unwrap();
    map.towns.push(Town {
        id: 1,
        name: "Meadow".into(),
        temple: at(0, 0),
    });
    let mut world = World::new(map, types);
    world.choose_luck(1);
    world.set_epoch(1_000_000_000);
    world
}

fn knight(name: &str, character: u32, level: u32, position: Position) -> Creature {
    let vocation = kinetix_game::Vocation::get(4);
    let mut creature = Creature::new(name, position, vocation.max_health(level));
    creature.speed = 200;
    let experience = kinetix_game::experience_for_level(level);
    let mut player = Player::default();
    player.character = character;
    player.level = level;
    player.experience = experience;
    player.vocation = 4;
    player.max_mana = vocation.max_mana(level);
    player.mana = player.max_mana;
    player.town = 1;
    player.is_male = true;
    player.stamina_minutes = 2000;
    player.skills = [Skill {
        level: 60,
        tries: 0,
    }; 7];
    creature.kind = CreatureKind::Player(Box::new(player));
    creature
}

fn item(type_id: u16, slot: u8, count: u16) -> StoredItem {
    StoredItem {
        id: u64::from(type_id) * 100 + u64::from(slot),
        place: kinetix_core::ItemPlace::Body(slot),
        type_id,
        count,
        attributes: Default::default(),
    }
}

fn bite(amount: (u32, u32)) -> Attack {
    Attack {
        every_ms: 1000,
        chance: 100,
        range: 0,
        act: Act::Melee(Strike {
            blow: Blow {
                amount: Some(amount),
                ..Blow::default()
            },
            ..Strike::default()
        }),
    }
}

fn rat() -> MonsterKind {
    MonsterKind {
        name: "Rat".into(),
        description: "a rat".into(),
        max_health: 60,
        experience: 20_000,
        speed: 200,
        corpse: CORPSE,
        loot: vec![Drop {
            type_id: COIN,
            chance: Drop::ALWAYS,
            count: (150, 150),
            inside: Vec::new(),
            action_id: 0,
            text: None,
            unique: false,
        }],
        attacks: vec![bite((5, 10))],
        ..MonsterKind::default()
    }
}

/// Lets time pass, burying the dead as the scripts would. Returns everything
/// that was told.
fn live(world: &mut World, seconds: u64) -> Vec<GameEvent> {
    let end = world.now() + seconds * 1000;
    let mut events = Vec::new();
    loop {
        while let Some(trigger) = world.take_trigger() {
            if let Trigger::Death { id, .. } = trigger {
                world.bury(id);
            }
        }
        events.extend(world.take_events());
        match world.next_due_at().filter(|&when| when <= end) {
            Some(when) => assert!(world.take_due(when)),
            None => {
                world.set_time(end);
                return events;
            }
        }
    }
}

fn told(events: &[GameEvent], kind: MessageKind) -> Vec<&str> {
    let texts = events.iter().filter_map(|event| match event {
        GameEvent::Told { kind: k, text, .. } if *k == kind => Some(&**text),
        _ => None,
    });
    texts.collect()
}

fn type_ids(world: &World, position: Position) -> Vec<u16> {
    let stack = world.stack(position).into_iter().flatten();
    stack.map(|item| item.type_id()).collect()
}

fn hurt(amount: u32) -> Strike {
    Strike {
        blow: Blow {
            amount: Some((amount, amount)),
            ..Blow::default()
        },
        ..Strike::default()
    }
}

#[test]
fn only_two_blows_are_blocked_in_a_round_and_spells_take_no_block() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 100, at(5, 5)));
    live(&mut world, 3);
    let health = |world: &World| world.creature(hero).unwrap().health();
    let mut hit = |defended| {
        let mut strike = hurt(1);
        strike.blow.defended = defended;
        let before = health(&world);
        world.strike(None, Aim::Creature(hero), &strike);
        before - health(&world)
    };
    let spells = [false; 3].map(&mut hit);
    let blows = [true; 3].map(&mut hit);
    assert_eq!((spells, blows), ([1; 3], [0, 0, 1]));
}

#[test]
fn bare_hands_attack_and_defend_as_the_client_tells() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 800, at(5, 5)));
    // The level gives 150; the rest is 7 x 64 / 28 and 20% more.
    assert_eq!(world.weapon_damage(hero), (150, 150 + 2 * 19));
    assert_eq!(world.attack_value(hero), 169);
    assert_eq!(world.defense(hero), 7 * 70 / 40);
}

#[test]
fn hunting_gives_experience_and_loot_and_the_monster_comes_back() {
    let mut world = world(&[]);
    world.define_monster(rat());
    let spawn = |name: &str| Spawn {
        name: name.into(),
        position: at(10, 10),
        seconds: 30,
    };
    let (born, unknown) = world.populate(&[spawn("Rat"), spawn("Unicorn")]);
    assert_eq!((born, unknown.len()), (1, 1));
    assert_eq!(world.next_due_at(), None, "nobody is there to wake it");

    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 10)));
    world.equip(hero, vec![item(SWORD, slot::LEFT_HAND, 1)]);
    let prey = world.creatures_at(at(10, 10)).next().unwrap();
    world.set_tactics(
        hero,
        Tactics {
            chases: true,
            ..Tactics::default()
        },
    );
    world.attack(hero, Some(prey));
    let events = live(&mut world, 25);

    assert!(world.creature(prey).is_none(), "the rat is dead");
    let player = world.creature(hero).unwrap().player().unwrap();
    assert!(player.level > 20 && player.skills[2].tries > 0);
    assert_eq!(player.stamina_minutes, 1999);
    let levels = told(&events, MessageKind::Event);
    assert!(levels[0].starts_with("You advanced from Level 20 to Level"));
    assert_eq!(
        told(&events, MessageKind::Loot),
        ["Loot of a rat: 150 gold coins."]
    );
    assert_eq!(world.creature(hero).unwrap().target(), None);
    // Nobody waits for it in the place where it is born.
    world.teleport(hero, at(23, 23)).unwrap();
    live(&mut world, 40);
    assert_eq!(world.creatures_at(at(10, 10)).count(), 1);
}

#[test]
fn monsters_return_twice_as_fast_in_an_improved_area() {
    use kinetix_game::Ground;
    let mut world = world(&[]);
    world.define_monster(rat());
    let spawn = |x| Spawn {
        name: "Rat".into(),
        position: at(x, 10),
        seconds: 60,
    };
    world.populate(&[spawn(5), spawn(15)]);
    let area = |x, width, hastened| Ground {
        corner: at(x, 5),
        width,
        height: 10,
        hastened,
    };
    // The small one inside the improved area is left out of it.
    let grounds = vec![area(0, 20, true), area(14, 3, false)];
    assert_eq!(world.hasten_births(grounds), 1);
    // Players near a birthplace are warned first, so nobody is around.
    for x in [5, 15] {
        let rat = world.creatures_at(at(x, 10)).next().unwrap();
        world.strike(None, Aim::Creature(rat), &hurt(500));
    }
    let count = |world: &World| [5, 15].map(|x| world.creatures_at(at(x, 10)).count());
    live(&mut world, 25);
    assert_eq!(count(&world), [0, 0]);
    live(&mut world, 10);
    assert_eq!(count(&world), [1, 0]);
    live(&mut world, 30);
    assert_eq!(count(&world), [1, 1]);
    assert_eq!(world.hasten_births(Vec::new()), 0);
}

#[test]
fn events_change_what_everyone_gets() {
    use kinetix_game::Festivity;
    let mut world = world(&[]);
    let mut rat = rat();
    // Only an event makes it certain.
    rat.loot.truncate(1);
    rat.loot[0].chance = 50_000;
    rat.loot[0].count = (1, 1);
    let mut boss = rat.clone();
    (boss.name, boss.key) = ("Rat King".into(), "".into());
    boss.boss = Some(kinetix_game::Boss {
        race: 77,
        rank: kinetix_game::BossRank::Bane,
    });
    world.define_monster(rat);
    world.define_monster(boss);
    let spawn = |name: &str, x| Spawn {
        name: name.into(),
        position: at(x, 10),
        seconds: 60,
    };
    world.populate(&[spawn("Rat", 5), spawn("Rat King", 15)]);
    world.celebrate(Festivity {
        skill: 200,
        loot: 200,
        births: 200,
        double_bosstiary: true,
        ..Festivity::default()
    });
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    world.train(hero, 2, 10);
    let player = world.creature(hero).unwrap().player().unwrap();
    assert_eq!(player.skills[2].tries, 20);
    world.take_events();
    for x in [5, 15] {
        let prey = world.creatures_at(at(x, 10)).next().unwrap();
        world.strike(Some(hero), Aim::Creature(prey), &hurt(500));
    }
    assert_eq!(world.hunts(hero).unwrap().kills(77), 2);
    // Nobody sees them come back.
    world.teleport(hero, at(23, 23)).unwrap();
    let events = live(&mut world, 35);
    let loot = told(&events, MessageKind::Loot);
    assert!(
        loot.len() == 2 && loot.iter().all(|it| it.ends_with(": gold coin.")),
        "{loot:?}"
    );
    let count = |world: &World| [5, 15].map(|x| world.creatures_at(at(x, 10)).count());
    assert_eq!(count(&world), [1, 0], "bosses take as long as always");
    live(&mut world, 30);
    assert_eq!(count(&world), [1, 1]);
}

#[test]
fn a_corpse_belongs_to_who_earned_it_and_rots() {
    let mut world = world(&[]);
    world.define_monster(rat());
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let other = world.add_creature(knight("Other", 2, 20, at(7, 5)));
    let rat = world.create_monster("rat", at(6, 5), None, true).unwrap();
    world.take_trigger();
    world.strike(Some(hero), Aim::Creature(rat), &hurt(500));
    live(&mut world, 1);
    let open = |world: &mut World, id| {
        use kinetix_core::Spot;
        let order = kinetix_game::UseOrder {
            spot: Spot::Tile(at(6, 5)),
            stack: 1,
            type_id: CORPSE,
            on: kinetix_game::UseOn::Itself { window: 0 },
        };
        world.use_by_default(id, order);
        world.window(id, 0).is_some()
    };
    assert!(type_ids(&world, at(6, 5)).contains(&CORPSE));
    assert!(!open(&mut world, other));
    assert!(open(&mut world, hero));
    // For ten seconds nobody moves it, not even its owner.
    let push = |world: &mut World, id| {
        let order = kinetix_game::MoveOrder {
            from: kinetix_core::Spot::Tile(at(6, 5)),
            stack: 1,
            type_id: CORPSE,
            to: kinetix_core::Spot::Tile(at(6, 6)),
            count: 1,
        };
        let now = world.now();
        world.move_item(id, order, now);
        type_ids(world, at(6, 6)).contains(&CORPSE)
    };
    assert!(!push(&mut world, other));
    assert!(!push(&mut world, hero));
    live(&mut world, 12);
    assert!(!type_ids(&world, at(6, 5)).contains(&CORPSE));
    assert_eq!(world.window(hero, 0), None);
}

#[test]
fn monsters_wake_chase_around_walls_and_kill() {
    let walls: Vec<_> = (5..15).map(|y| at(12, y)).collect();
    let mut world = world(&walls);
    world.define_monster(MonsterKind {
        attacks: vec![bite((400, 400))],
        ..rat()
    });
    let hero = world.add_creature(knight("Hero", 1, 30, at(8, 10)));
    world.equip(hero, vec![item(BACKPACK, 3, 1)]);
    let rat = world.create_monster("Rat", at(14, 10), None, true).unwrap();
    let experience = world.creature(hero).unwrap().player().unwrap().experience;

    let mut events = Vec::new();
    for _ in 0..40 {
        events.extend(live(&mut world, 1));
        if world.creature(hero).unwrap().health() == 0 {
            break;
        }
    }
    assert_eq!(world.creature(hero).unwrap().health(), 0);
    assert!(events.contains(&GameEvent::Died { id: hero }));
    let messages = told(&events, MessageKind::Event);
    assert_eq!(messages[0], "You are dead.");
    // The backpack always falls without a blessing.
    assert_eq!(world.worn(hero, 3), None);
    assert!(type_ids(&world, at(8, 10)).contains(&MALE_CORPSE));

    assert_eq!(world.take_fallen(), [hero]);
    let creature = world.creature(hero).unwrap();
    assert_eq!(creature.health(), creature.max_health());
    assert!(creature.player().unwrap().experience < experience);
    assert_eq!(world.return_place(hero), Some(at(0, 0)));
    world.remove_creature(hero);
    live(&mut world, 15);
    assert_eq!(world.next_due_at(), None, "alone, the rat sleeps");
    assert!(world.creature(rat).is_some());
}

#[test]
fn what_a_dead_player_left_is_no_loot() {
    let (mut world, one, other) = duel();
    for (id, number) in [(one, 1), (other, 2)] {
        let own = StoredItem {
            id: number,
            ..item(BACKPACK, 3, 1)
        };
        world.equip(id, vec![own]);
    }
    let whole = world.creature(other).unwrap().health();
    let hurt = [(Element::Physical, whole), (Element::Physical, 0)];
    world.finish_wound(other, hurt, None, kinetix_game::Mark::default());
    live(&mut world, 1);
    let place = at(6, 5);
    let stack = type_ids(&world, place)
        .iter()
        .position(|&it| it == MALE_CORPSE);
    let order = kinetix_game::UseOrder {
        spot: Spot::Tile(place),
        stack: u8::try_from(stack.unwrap()).unwrap(),
        type_id: MALE_CORPSE,
        on: kinetix_game::UseOn::Itself { window: 0 },
    };
    world.use_by_default(one, order);
    let order = kinetix_game::MoveOrder {
        from: Spot::Window {
            window: 0,
            index: 0,
        },
        stack: 0,
        type_id: BACKPACK,
        to: Spot::Body(3),
        count: 1,
    };
    let before = world.belongings(one).len();
    world.take_events();
    world.move_item(one, order, 60_000);
    let events = world.take_events();
    let after = world.belongings(one).len();
    assert_eq!(after, before + 1, "{events:?}");
    let gathered = |it: &GameEvent| matches!(it, GameEvent::Gathered { .. });
    assert!(!events.iter().any(gathered));
}

#[test]
fn protection_zones_are_safe() {
    let mut world = world(&[]);
    world.define_monster(rat());
    let hero = world.add_creature(knight("Hero", 1, 20, at(0, 5)));
    let rat = world.create_monster("Rat", at(1, 5), None, true).unwrap();
    live(&mut world, 10);
    let creature = world.creature(hero).unwrap();
    assert_eq!(creature.health(), creature.max_health());
    assert_eq!(
        world.may_harm(hero, rat),
        Err(Refusal::AttackFromProtectionZone)
    );
    assert_ne!(world.creature(rat).unwrap().position().x, 100);
}

#[test]
fn an_area_reaches_what_it_sees() {
    let mut world = world(&[at(11, 10)]);
    world.define_monster(rat());
    let mut there = Vec::new();
    for place in [at(8, 10), at(12, 10), at(10, 8), at(15, 15)] {
        there.push(world.create_monster("Rat", place, None, true).unwrap());
    }
    let hero = world.add_creature(knight("Hero", 1, 20, at(10, 10)));
    let strike = Strike {
        area: Some(Arc::new(Area::circle(4))),
        ..hurt(10)
    };
    let struck = world.strike(Some(hero), Aim::Tile(at(10, 10)), &strike);
    let mut creatures = struck.creatures;
    creatures.sort();
    // One is behind the wall, another too far, and nobody hurts itself.
    assert_eq!(creatures, [there[0], there[2]]);
}

#[test]
fn elements_and_immunities_count() {
    let mut world = world(&[]);
    let mut resistances = Resistances::default();
    resistances.set(Element::Fire, 50);
    resistances.set(Element::Ice, -10);
    resistances.set(Element::Earth, 100);
    world.define_monster(MonsterKind {
        max_health: 1000,
        resistances,
        ..rat()
    });
    let hero = world.add_creature(knight("Hero", 1, 20, at(10, 10)));
    let rat = world.create_monster("Rat", at(11, 10), None, true).unwrap();
    let mut lost = |element| {
        let before = world.creature(rat).unwrap().health();
        let mut strike = hurt(100);
        strike.blow.element = element;
        world.strike(Some(hero), Aim::Creature(rat), &strike);
        before - world.creature(rat).unwrap().health()
    };
    assert_eq!(lost(Element::Fire), 50);
    assert_eq!(lost(Element::Ice), 110);
    assert_eq!(lost(Element::Earth), 0);
    let poison = Affliction {
        work: Work::Damage {
            dose: Dose::Rounds(vec![5; 3]),
            every_ms: 1000,
            delayed: false,
        },
        ..Affliction::simple(Ailment::Poison, None)
    };
    assert!(!world.afflict(rat, &poison, None));
    assert!(world.afflict(hero, &poison, None));
    let before = world.creature(hero).unwrap().health();
    world.remove_creature(rat);
    live(&mut world, 6);
    assert_eq!(world.creature(hero).unwrap().health(), before - 15);
    assert!(!world.has_condition(hero, Ailment::Poison));
}

#[test]
fn haste_wears_off() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 20, at(10, 10)));
    let speed = |low, high, kind| Affliction {
        work: Work::Speed { low, high },
        ..Affliction::simple(kind, Some(5000))
    };
    let haste = speed((1.3, 40.0), (1.3, 40.0), Ailment::Haste);
    world.afflict(hero, &haste, None);
    // 160 above the least, thirty percent more.
    assert_eq!(world.creature(hero).unwrap().pace(), 248);
    let slow = speed((0.0, 40.0), (0.0, 40.0), Ailment::Paralyze);
    world.afflict(hero, &slow, None);
    assert_eq!(world.creature(hero).unwrap().pace(), 40);
    assert!(!world.has_condition(hero, Ailment::Haste));
    live(&mut world, 7);
    assert_eq!(world.creature(hero).unwrap().pace(), 200);
}

#[test]
fn fields_burn_and_turn_into_something_else() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let field = Strike {
        leaves: Some(FIRE),
        ..Strike::default()
    };
    world.strike(None, Aim::Tile(at(6, 5)), &field);
    assert_eq!(type_ids(&world, at(6, 5)), [GRASS, FIRE]);
    world.follow_path(hero, [Direction::East], 0);
    assert!(world.has_condition(hero, Ailment::Fire));
    let before = world.creature(hero).unwrap().health();
    live(&mut world, 10);
    assert_eq!(world.creature(hero).unwrap().health(), before - 60);
    live(&mut world, 11);
    assert_eq!(type_ids(&world, at(6, 5)), [GRASS, EMBERS]);
}

#[test]
fn shooting_spends_arrows() {
    let mut world = world(&[]);
    world.define_monster(MonsterKind {
        max_health: 10_000,
        speed: 0,
        ..rat()
    });
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let items = vec![item(BOW, slot::LEFT_HAND, 1), item(ARROW, slot::EXTRA, 20)];
    world.equip(hero, items);
    let rat = world.create_monster("Rat", at(9, 5), None, true).unwrap();
    world.attack(hero, Some(rat));
    let events = live(&mut world, 20);
    let shots = events
        .iter()
        .filter(|event| matches!(event, GameEvent::Missile { .. }))
        .count();
    assert!((9..=11).contains(&shots), "{shots}");
    let left = world.count_carried(hero, ARROW, None);
    assert_eq!(left as usize, 20 - shots);
    assert!(world.creature(rat).unwrap().health() < 10_000);
}

fn duel() -> (World, CreatureId, CreatureId) {
    let mut world = world(&[]);
    let one = world.add_creature(knight("One", 1, 50, at(5, 5)));
    let other = world.add_creature(knight("Other", 2, 50, at(6, 5)));
    (world, one, other)
}

#[test]
fn attacking_a_player_leaves_a_mark() {
    let (mut world, one, other) = duel();
    world.set_tactics(
        one,
        Tactics {
            secure: true,
            ..Tactics::default()
        },
    );
    world.attack(one, Some(other));
    assert_eq!(world.creature(one).unwrap().target(), None);
    world.set_tactics(one, Tactics::default());
    world.attack(one, Some(other));
    live(&mut world, 5);
    assert_eq!(world.skull_seen(other, one), Skull::White);
    assert_eq!(world.skull_seen(one, other), Skull::None);
    assert_eq!(world.may_leave(one), Err(Refusal::CannotLogoutFighting));
    // Answering is fair, and only the first one sees the yellow mark.
    world.attack(other, Some(one));
    live(&mut world, 5);
    assert_eq!(world.skull_seen(one, other), Skull::None);

    // It cannot hide while the fight lasts.
    world.attack(one, None);
    world.attack(other, None);
    world.teleport(one, at(1, 5)).unwrap();
    world.follow_path(one, [Direction::West], world.now() + 5000);
    assert_eq!(world.creature(one).unwrap().position(), at(1, 5));
    live(&mut world, 70);
    assert_eq!(world.skull_seen(other, one), Skull::None);
    assert_eq!(world.may_leave(one), Ok(()));
}

#[test]
fn killing_without_reason_ends_in_a_red_skull() {
    let (mut world, one, other) = duel();
    for kill in 1..=3 {
        world.strike(Some(one), Aim::Creature(other), &hurt(100_000));
        live(&mut world, 1);
        assert_eq!(world.creature(other).unwrap().health(), 0, "kill {kill}");
        world.take_fallen();
        live(&mut world, 1);
    }
    let player = world.creature(one).unwrap().player().unwrap();
    assert_eq!((player.kills.len(), player.skull), (3, Skull::Red));
    assert!(player.skull_until > world.unix_time());
}

#[test]
fn casting_costs_and_has_to_wait() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let spell = SpellRules {
        number: 1,
        level: 8,
        mana: 20,
        cooldown: 1000,
        groups: [(2, 1000), (0, 0)],
        ..SpellRules::default()
    };
    let mana = world.creature(hero).unwrap().player().unwrap().mana;
    assert!(world.may_cast(hero, &spell));
    world.pay_cast(hero, &spell);
    let player = world.creature(hero).unwrap().player().unwrap();
    assert_eq!((player.mana, player.magic.tries), (mana - 20, 20));
    assert!(!world.may_cast(hero, &spell));
    let related = SpellRules { number: 2, ..spell };
    assert!(!world.may_cast(hero, &related));
    live(&mut world, 1);
    assert!(world.may_cast(hero, &spell));
    let hard = SpellRules { level: 21, ..spell };
    world.take_events();
    assert!(!world.may_cast(hero, &hard));
    assert!(world.take_events().contains(&GameEvent::Refused {
        id: hero,
        reason: Refusal::NotEnoughLevel
    }));
}

#[test]
fn food_gives_strength() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    world.strike(None, Aim::Creature(hero), &hurt(100));
    let before = world.creature(hero).unwrap().health();
    assert!(world.feed(hero, 60));
    assert!(!world.feed(hero, 1200), "full");
    live(&mut world, 61);
    assert_eq!(world.creature(hero).unwrap().health(), before + 10);
}

#[test]
fn strong_monsters_push_what_is_in_their_way() {
    let mut walls: Vec<_> = (0..SIZE).map(|y| at(12, y)).collect();
    walls.retain(|&wall| wall != at(12, 10));
    let mut world = world(&walls);
    let crate_ = world.create_item(CRATE, 1).unwrap();
    world.lay_down(at(12, 10), crate_).unwrap();
    world.define_monster(rat());
    world.define_monster(MonsterKind {
        name: "Bear".into(),
        pushes_items: true,
        ..rat()
    });
    let hero = world.add_creature(knight("Hero", 1, 200, at(10, 10)));
    let rat = world.create_monster("Rat", at(14, 10), None, true).unwrap();
    live(&mut world, 10);
    assert!(world.creature(rat).unwrap().position().x > at(12, 0).x);
    let bear = world.create_monster("Bear", at(14, 9), None, true).unwrap();
    live(&mut world, 10);
    assert!(world.creature(bear).unwrap().position().x < at(12, 0).x);
    let hero = world.creature(hero).unwrap();
    assert!(hero.health() < hero.max_health());
}

#[test]
fn monsters_that_take_sides_fight_each_other() {
    const DEEP: u8 = 6;
    const DEAD: u8 = 7;
    const LION: u8 = 2;
    let sided = |name: &str, side, foes: &[u8]| MonsterKind {
        name: name.into(),
        max_health: 5_000,
        allegiance: Allegiance::new(side, foes).unwrap(),
        ..rat()
    };
    let mut world = world(&[]);
    world.define_monster(rat());
    world.define_monster(sided("Deepling", DEEP, &[Allegiance::PLAYERS, DEAD]));
    world.define_monster(sided("Deathling", DEAD, &[Allegiance::PLAYERS, DEEP]));
    world.define_monster(sided("Lion", LION, &[3]));
    // Someone watches from where they do not come.
    let hero = world.add_creature(knight("Hero", 1, 200, at(10, 0)));
    let mut born = |name: &str, x, y| world.create_monster(name, at(x, y), None, true).unwrap();
    let deep = born("Deepling", 9, 9);
    let dead = born("Deathling", 11, 9);
    let (rat, lion) = (born("Rat", 10, 10), born("Lion", 10, 8));
    let health = |world: &World, id| world.creature(id).unwrap().health();
    assert!(world.may_harm(deep, dead).is_ok() && world.may_harm(dead, deep).is_ok());
    for (by, target) in [
        (deep, rat),
        (rat, deep),
        (lion, deep),
        (lion, hero),
        (deep, deep),
    ] {
        assert_eq!(world.may_harm(by, target).is_ok(), by == target);
    }
    // Players may hurt all of them, and most of them players.
    assert!(world.may_harm(hero, lion).is_ok() && world.may_harm(deep, hero).is_ok());
    // Without a player near them they fight each other.
    world.set_target(deep, Some(dead));
    world.set_target(dead, Some(deep));
    live(&mut world, 3);
    assert!(health(&world, deep) < 5_000 && health(&world, dead) < 5_000);
    assert_eq!((health(&world, rat), health(&world, lion)), (60, 5_000));
}

#[test]
fn a_cleaving_weapon_reaches_who_stands_beside_the_target() {
    for (weapon, cleaves) in [(SWORD, false), (CLAYMORE, true)] {
        let mut world = world(&[]);
        world.define_monster(MonsterKind {
            max_health: 100_000,
            speed: 0,
            attacks: Vec::new(),
            ..rat()
        });
        let hero = world.add_creature(knight("Hero", 1, 200, at(10, 10)));
        let mut rat = |x, y| world.create_monster("Rat", at(x, y), None, true).unwrap();
        // Three in a row, one behind and one at the side of the hero.
        let row = [rat(10, 9), rat(9, 9), rat(11, 9), rat(10, 8), rat(9, 10)];
        let lost = |world: &World| row.map(|id| 100_000 - world.creature(id).unwrap().health());
        world.equip(hero, vec![item(weapon, slot::LEFT_HAND, 1)]);
        world.attack(hero, Some(row[0]));
        live(&mut world, 60);
        let first = lost(&world);
        assert!(first[0] > 0);
        if !cleaves {
            assert_eq!(first[1..], [0; 4]);
            continue;
        }
        // Half of each blow, but for what rounding changes.
        for side in [first[1], first[2]] {
            let half = first[0] / 2;
            assert!(side.abs_diff(half) < 60, "{side} of {half}");
        }
        assert_eq!(first[3..], [0; 2]);
        // From a corner, those between both.
        world.attack(hero, Some(row[1]));
        live(&mut world, 20);
        let after = lost(&world);
        assert!(after[0] > first[0] && after[4] > 0);
        assert_eq!((after[2], after[3]), (first[2], 0));
    }
}

#[test]
fn summons_serve_their_master() {
    let mut world = world(&[]);
    world.define_monster(rat());
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let wild = world.create_monster("Rat", at(9, 5), None, true).unwrap();
    let tame = world
        .create_monster("Rat", at(5, 6), Some(hero), true)
        .unwrap();
    assert!(world.may_harm(tame, hero).is_err());
    world.attack(hero, Some(wild));
    live(&mut world, 30);
    assert!(world.creature(wild).is_none());
    let player = world.creature(hero).unwrap().player().unwrap();
    assert!(player.level > 20, "what the summon does is for its master");
    world.teleport(hero, at(23, 23)).unwrap();
    live(&mut world, 3);
    assert!(world.creature(tame).is_none());
}

#[test]
fn players_wear_and_ride_only_what_they_have() {
    use kinetix_game::Dress;
    let mut world = world(&[]);
    world
        .wardrobe
        .read(
            r#"<all><outfit type="1" looktype="136" name="Citizen" unlocked="yes"/>
            <outfit type="1" looktype="138" name="Mage" from="store"/>
            <mount id="4" clientid="371" name="Black Sheep" speed="10"/></all>"#,
        )
        .unwrap();
    let hero = world.add_creature(knight("Hero", 1, 20, at(3, 5)));
    let mut dress = Dress::default();
    dress.outfit.look = 138;
    assert_eq!(world.dress(hero, dress), Err(Refusal::NotPossible));
    dress.outfit.look = 136;
    dress.outfit.colors = [200, 1, 2, 3];
    dress.outfit.mount = 371;
    dress.rides = true;
    assert_eq!(world.dress(hero, dress), Err(Refusal::NotPossible));
    assert!(world.give_mount(hero, 4) && !world.give_mount(hero, 4));
    assert!(!world.give_mount(hero, 5));
    assert_eq!(world.dress(hero, dress), Ok(()));
    let creature = world.creature(hero).unwrap();
    assert_eq!(creature.outfit.colors, [132, 1, 2, 3]);
    assert_eq!((creature.outfit.mount, creature.pace()), (371, 210));

    // Into the protection zone on foot, and riding again out of it.
    world.teleport(hero, at(0, 5)).unwrap();
    let creature = world.creature(hero).unwrap();
    assert_eq!((creature.outfit.mount, creature.pace()), (0, 200));
    assert_eq!(world.ride(hero, true), Err(Refusal::ProtectionZone));
    world.teleport(hero, at(3, 5)).unwrap();
    assert!(world.is_riding(hero));
    assert!(world.take_mount(hero, 4) && !world.is_riding(hero));

    world.take_events();
    assert!(world.give_outfit(hero, 138, 1) && world.give_outfit(hero, 138, 3));
    let kinds = feats(&mut world).into_iter().map(|feat| match feat {
        Feat::Look {
            look: 138, kind, ..
        } => kind,
        other => panic!("{other:?}"),
    });
    assert_eq!(
        kinds.collect::<Vec<_>>(),
        [0, 2],
        "the first addon came with it"
    );
    assert!(world.has_outfit(hero, 138, 3));
    assert!(world.take_outfit(hero, 138, Some(1)));
    assert!(world.has_outfit(hero, 138, 2) && !world.has_outfit(hero, 138, 3));
    assert!(!world.give_outfit(hero, 999, 0));
}

/// A rat with much health that is known after two kills.
fn known_rat(race: u16) -> MonsterKind {
    let mut kind = rat();
    kind.key = format!("rat {race}").into();
    kind.max_health = 1000;
    kind.beast = Some(Box::new(Beast {
        race,
        steps: [1, 2, 3],
        points: 5000,
        ..Beast::default()
    }));
    kind
}

#[test]
fn kills_fill_the_bestiary_and_pay_for_charms() {
    let mut world = world(&[]);
    world.define_monster(known_rat(21));
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let kind = Arc::clone(world.beast(21).unwrap());
    world.track_beast(hero, 21, true);
    assert!(world.hunts(hero).unwrap().tallies.is_empty());
    for (kills, stage) in [(1, 2), (2, 3)] {
        world.count_kills(hero, &kind, 1);
        assert_eq!(world.hunts(hero).unwrap().kills(21), kills);
        assert_eq!(world.beast_stage(hero, 21), stage);
    }
    let improve = |charm| CharmOrder::Improve(charm);
    world.order_charm(hero, improve(Charm::Wound));
    assert_eq!(
        world.hunts(hero).unwrap().charms[0].tier,
        0,
        "no points yet"
    );
    world.count_kills(hero, &kind, 1);
    world.take_events();
    for _ in 0..4 {
        world.order_charm(hero, improve(Charm::Wound));
    }
    let refused = |event: &GameEvent| matches!(event, GameEvent::Refused { .. });
    let events = world.take_events();
    assert_eq!(events.iter().filter(|it| refused(it)).count(), 1);
    let hunts = world.hunts(hero).unwrap();
    assert_eq!((hunts.charms[0].tier, hunts.charm_points().left), (3, 3200));
    assert_eq!(
        (hunts.charm_echoes().left, hunts.charm_echoes().earned),
        (350, 350)
    );

    // One that was not bought cannot be used, and a race takes only one.
    let assign = |charm| CharmOrder::Assign { charm, race: 21 };
    world.order_charm(hero, assign(Charm::Zap));
    world.order_charm(hero, assign(Charm::Wound));
    world.order_charm(hero, improve(Charm::Zap));
    world.order_charm(hero, assign(Charm::Zap));
    let hunts = world.hunts(hero).unwrap();
    assert_eq!((hunts.charms[0].race, hunts.charms[4].race), (21, 0));
    // Without gold it stays where it is.
    let hunts = |world: &mut World, was_reset| {
        let player = world.creature_mut(hero).unwrap().player_mut().unwrap();
        player.hunts.was_reset = was_reset;
    };
    hunts(&mut world, true);
    world.order_charm(hero, CharmOrder::Remove(Charm::Wound));
    world.order_charm(hero, CharmOrder::ResetAll);
    assert_eq!(world.hunts(hero).unwrap().charms[0].race, 21);
    world.set_bank(hero, 1_000_000);
    world.order_charm(hero, CharmOrder::ResetAll);
    let hunts = world.hunts(hero).unwrap();
    assert_eq!((hunts.charms[0].tier, hunts.charm_points().left), (0, 5000));
    assert_eq!(world.bank(hero), 900_000);

    // What the staff opens takes no points.
    world.open_charms(hero);
    let hunts = world.hunts(hero).unwrap();
    assert!(hunts.charms.iter().all(|own| own.tier == 1));
    assert_eq!(hunts.charm_points().left, 5000);
}

#[test]
fn taking_all_charms_back_costs_more_above_level_100() {
    let mut world = world(&[]);
    // The examples of the official game.
    let told = [
        (20, 100_000),
        (100, 100_000),
        (500, 4_500_000),
        (1000, 10_000_000),
        (2000, 21_000_000),
    ];
    for (number, (level, price)) in (1..).zip(told) {
        let hero = world.add_creature(knight("Hero", number, level, at(5, 5)));
        assert_eq!(world.charm_reset_price(hero), 0, "the first time");
        world.open_charms(hero);
        world.order_charm(hero, CharmOrder::ResetAll);
        let charms = world.hunts(hero).unwrap().charms;
        assert!(charms.iter().all(|own| own.tier == 0));
        assert_eq!(world.charm_reset_price(hero), price, "level {level}");
    }
}

#[test]
fn the_expansion_frees_charms_even_without_premium() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 100, at(5, 5)));
    assert_eq!(world.free_charm_places(hero), Some(2));
    world.expand_charms(hero);
    assert_eq!(world.free_charm_places(hero), None);
}

#[test]
fn preys_are_bought_one_at_a_time() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 100, at(5, 5)));
    let open = |world: &World| [0, 1, 2].map(|slot| world.is_prey_open(hero, slot));
    assert_eq!(open(&world), [true, false, false]);
    world.buy_prey(hero);
    assert_eq!(open(&world), [true, true, false]);
    world.buy_prey(hero);
    world.buy_prey(hero);
    assert_eq!(open(&world), [true; 3]);

    // Premium time already opens the second, but only while it lasts.
    let rich = world.add_creature(knight("Rich", 2, 100, at(6, 5)));
    let premium = |world: &mut World, until| {
        let player = world.creature_mut(rich).unwrap().player_mut().unwrap();
        player.premium_until = until;
    };
    let open = |world: &World| [0, 1, 2].map(|slot| world.is_prey_open(rich, slot));
    premium(&mut world, u32::MAX);
    world.buy_prey(rich);
    assert_eq!(open(&world), [true; 3]);
    assert_eq!(world.prey_for_sale(rich), None);
    premium(&mut world, 0);
    assert_eq!(open(&world), [true, false, true]);
}

/// The banners shown since the last time.
fn feats(world: &mut World) -> Vec<Feat> {
    let events = world.take_events().into_iter();
    let feats = events.filter_map(|event| match event {
        GameEvent::Feat { feat, .. } => Some(feat),
        _ => None,
    });
    feats.collect()
}

#[test]
fn what_a_player_achieves_is_shown_to_it() {
    let mut world = world(&[]);
    let hero = world.add_creature(knight("Hero", 1, 20, at(5, 5)));
    let foe = world.add_creature(knight("Foe", 2, 20, at(6, 5)));
    world.take_events();
    world.add_experience(hero, 100_000);
    let level = world.creature(hero).unwrap().player().unwrap().level;
    assert!(feats(&mut world).contains(&Feat::Level(level)));

    // Advice comes once; what stops a spell comes each time.
    for _ in 0..2 {
        world.refuse(hero, Refusal::TooHeavy);
        world.refuse(hero, Refusal::NotEnoughSoul);
    }
    let moment = Feat::Moment;
    let (heavy, soul) = (moment(Moment::TooHeavy), moment(Moment::NoSoul));
    assert_eq!(feats(&mut world), [heavy, soul.clone(), soul]);

    let health = world.creature(foe).unwrap().health();
    let parts = [(Element::Physical, health), Default::default()];
    world.finish_wound(foe, parts, Some(hero), Mark::default());
    world.take_fallen();
    let seen = feats(&mut world);
    assert!(seen.contains(&moment(Moment::KilledByPlayer)), "{seen:?}");
    assert!(seen.contains(&moment(Moment::KilledPlayer)), "{seen:?}");
}

/// How often something that was drawn many times came out.
#[test]
fn charms_work_as_often_as_they_say() {
    const TIMES: usize = 2000;
    let mut world = world(&[]);
    world.define_monster(known_rat(21));
    let mut knight = knight("Hero", 1, 500, at(5, 5));
    if let CreatureKind::Player(player) = &mut knight.kind {
        let hunts = &mut player.hunts;
        hunts.tallies.insert(
            21,
            Tally {
                kills: 9,
                ..Tally::default()
            },
        );
        for charm in [Charm::Wound, Charm::Numb] {
            hunts.charms[charm as usize] = OwnCharm { tier: 2, race: 21 };
        }
    }
    let hero = world.add_creature(knight);
    let near = |chance: usize, count: usize| {
        let expected = TIMES * chance / 100;
        count > expected * 7 / 10 && count < expected * 13 / 10
    };
    let mut stings = 0;
    for _ in 0..TIMES {
        let rat = world
            .create_monster("rat 21", at(6, 5), None, true)
            .unwrap();
        world.strike(Some(hero), Aim::Creature(rat), &hurt(1));
        let lost = 1000 - world.creature(rat).unwrap().health();
        // Five hundredths of its health.
        assert!(lost < 10 || (50..60).contains(&lost), "{lost}");
        stings += usize::from(lost >= 50);
        world.remove_creature(rat);
        world.take_events();
    }
    assert!(near(10, stings), "{stings}");

    let dodge = &mut world.creature_mut(hero).unwrap();
    let CreatureKind::Player(player) = &mut dodge.kind else {
        panic!("a player")
    };
    player.hunts.charms[Charm::Wound as usize].race = 0;
    player.hunts.charms[Charm::Dodge as usize] = OwnCharm { tier: 2, race: 21 };
    let rat = world
        .create_monster("rat 21", at(6, 5), None, true)
        .unwrap();
    let mut texts = Vec::new();
    for _ in 0..TIMES {
        world.strike(Some(rat), Aim::Creature(hero), &hurt(1));
        world.heal(hero, 10, None, kinetix_game::Origin::Spell);
        let events = world.take_events();
        texts.extend(
            told(&events, MessageKind::Failure)
                .iter()
                .map(|&it| it.to_owned()),
        );
        while world.take_trigger().is_some() {}
    }
    let count = |what: &str| texts.iter().filter(|text| text.contains(what)).count();
    assert!(near(10, count("dodge")), "{}", count("dodge"));
    assert!(near(9, count("numb")), "{}", count("numb"));
}

#[test]
fn a_prey_is_chosen_paid_for_and_ends() {
    let mut world = world(&[]);
    for race in 1..=40_u8 {
        let mut kind = known_rat(race.into());
        kind.beast.as_mut().unwrap().stars = race % 5;
        world.define_monster(kind);
    }
    let hero = world.add_creature(knight("Hero", 1, 150, at(5, 5)));
    world.fill_preys(hero);
    let prey = |world: &World, slot: usize| {
        let player = world.creature(hero).unwrap().player().unwrap();
        player.preys.slots[slot].clone()
    };
    let choices = prey(&world, 0).choices;
    assert_eq!(choices.len(), 9);
    assert!(prey(&world, 1).choices.is_empty(), "only for premium");
    let mut different = choices.clone();
    different.sort_unstable();
    different.dedup();
    assert_eq!(different.len(), 9);

    world.order_prey(hero, 1, PreyOrder::NewList);
    world.order_prey(hero, 0, PreyOrder::Choose(9));
    assert!(!prey(&world, 0).is_active());
    world.order_prey(hero, 0, PreyOrder::Choose(0));
    let chosen = prey(&world, 0);
    assert_eq!((chosen.race, chosen.seconds), (choices[0], 7200));
    let (kind, stars) = chosen.bonus.unwrap();
    assert_eq!(
        world.prey_bonus(hero, choices[0], kind),
        kind.percent(stars)
    );
    assert_eq!(world.prey_bonus(hero, choices[1], kind), 0);

    // Without cards nothing changes; with them the stars only grow.
    world.order_prey(hero, 0, PreyOrder::NewBonus);
    assert_eq!(prey(&world, 0), chosen);
    world.add_prey_cards(hero, 6);
    world.order_prey(hero, 0, PreyOrder::NewBonus);
    let (_, more) = prey(&world, 0).bonus.unwrap();
    assert!(more > stars || more == 10);
    // Any monster, once paid for and only once.
    world.order_prey(hero, 0, PreyOrder::ChooseAny(5));
    assert_eq!(prey(&world, 0).race, choices[0]);
    world.order_prey(hero, 0, PreyOrder::PayForAny);
    world.order_prey(hero, 0, PreyOrder::PayForAny);
    world.order_prey(hero, 0, PreyOrder::ChooseAny(999));
    assert!(prey(&world, 0).any);
    world.order_prey(hero, 0, PreyOrder::ChooseAny(5));
    assert_eq!(prey(&world, 0).race, 5);
    let cards = |world: &World| {
        let player = world.creature(hero).unwrap().player().unwrap();
        player.preys.cards
    };
    assert_eq!(cards(&world), 0);
    world.add_prey_cards(hero, 50);
    world.add_prey_cards(hero, 5);
    assert_eq!(cards(&world), 52, "no more than that");
    assert_eq!(world.prey_list_price(hero), 150 * 150);
}

#[test]
fn a_prey_that_ended_needs_another_list() {
    let mut world = world(&[]);
    for race in 1..=40_u8 {
        world.define_monster(known_rat(race.into()));
    }
    let hero = world.add_creature(knight("Hero", 1, 150, at(5, 5)));
    let prey = |world: &World| {
        let player = world.creature(hero).unwrap().player().unwrap();
        player.preys.slots[0].clone()
    };
    world.fill_preys(hero);
    world.order_prey(hero, 0, PreyOrder::Choose(0));
    assert!(prey(&world).is_active());
    let player = world.creature_mut(hero).unwrap().player_mut().unwrap();
    player.preys.slots[0].seconds = 1;
    let rat = Spawn {
        name: "Rat 1".into(),
        position: at(6, 5),
        seconds: 30,
    };
    assert_eq!(world.populate(&[rat]).0, 1);
    let rat = world.creatures_at(at(6, 5)).next().unwrap();
    let parts = [(Element::Physical, 10_000), Default::default()];
    world.finish_wound(rat, parts, Some(hero), Mark::default());
    live(&mut world, 1);
    assert_eq!(prey(&world).race, 0);
    // Coming back does not give one either.
    world.fill_preys(hero);
    assert!(prey(&world).choices.is_empty());
    world.order_prey(hero, 0, PreyOrder::NewList);
    assert_eq!(prey(&world).choices.len(), 9);
    // The free one is spent, and there is no gold for another.
    let choices = prey(&world).choices;
    world.order_prey(hero, 0, PreyOrder::NewList);
    assert_eq!(prey(&world).choices, choices);

    // Who did not choose a vocation yet chooses no prey.
    let player = world.creature_mut(hero).unwrap().player_mut().unwrap();
    player.vocation = 0;
    world.order_prey(hero, 0, PreyOrder::Choose(0));
    assert!(!prey(&world).is_active());
}

#[test]
fn bosses_give_points_and_take_places() {
    let mut world = world(&[]);
    for race in [500, 501, 502] {
        let mut boss = rat();
        boss.key = format!("boss {race}").into();
        boss.boss = Some(Boss {
            race,
            rank: BossRank::Nemesis,
        });
        world.define_monster(boss);
    }
    let hero = world.add_creature(knight("Hero", 1, 150, at(5, 5)));
    let kill = |world: &mut World, race, times| {
        let kind = Arc::clone(world.boss(race).unwrap());
        world.count_kills(hero, &kind, times);
    };
    assert!(world.place_boss(hero, 0, 500).is_err(), "never killed");
    world.take_events();
    kill(&mut world, 500, 1);
    kill(&mut world, 501, 5);
    let boss = |race, stage| Feat::Boss { race, stage };
    let beaten = Feat::Moment(Moment::BossDefeated);
    assert_eq!(
        feats(&mut world),
        [beaten.clone(), boss(500, 1), beaten.clone(), boss(501, 1)]
    );
    assert_eq!(world.boss_points(hero), 10 + 100);
    world.place_boss(hero, 0, 500).unwrap();
    assert!(world.place_boss(hero, 0, 501).is_err(), "taken");
    assert!(world.place_boss(hero, 1, 501).is_err(), "still closed");
    assert!(world.place_boss(hero, 7, 501).is_err());
    assert_eq!(world.boss_place_bonus(hero, 500), 36);
    assert_eq!(world.boss_place_bonus(hero, 501), 36 + 25);
    // The first time costs nothing, the next one does.
    world.place_boss(hero, 0, 0).unwrap();
    world.place_boss(hero, 0, 501).unwrap();
    assert_eq!(world.boss_removal_price(hero), 100_000);
    assert!(world.place_boss(hero, 0, 0).is_err(), "no gold");

    // Known better by the third one, and no better by the fourth.
    feats(&mut world);
    kill(&mut world, 500, 2);
    kill(&mut world, 500, 1);
    assert_eq!(feats(&mut world), [beaten.clone(), boss(500, 3), beaten]);
}

#[test]
fn scripts_decide_what_a_boss_leaves() {
    let mut world = world(&[]);
    let mut boss = rat();
    boss.reward_boss = true;
    boss.loot[0].chance = Drop::ALWAYS;
    world.define_monster(boss);
    let one = world.add_creature(knight("One", 1, 100, at(5, 5)));
    world.equip(one, Vec::new());
    let fallen = |world: &mut World, barren| {
        let boss = world.create_monster("rat", at(6, 5), None, true).unwrap();
        world.set_barren(boss, barren);
        assert!(world.share_spoils(boss, 1.0, &[]).is_empty(), "it lives");
        world.strike(Some(one), Aim::Creature(boss), &hurt(500));
        assert_eq!(world.fighters(boss), [one]);
        boss
    };
    // What has no chance for a player never comes, and it is shared once.
    let boss = fallen(&mut world, false);
    let none = vec![(one, vec![(COIN, 0.0)])];
    assert_eq!(world.share_spoils(boss, 1.0, &none), [(one, Vec::new())]);
    assert!(world.share_spoils(boss, 1.0, &[]).is_empty());
    live(&mut world, 1);
    assert_eq!(world.rewards(one), 0);
    let boss = fallen(&mut world, false);
    assert_eq!(world.share_spoils(boss, 1.0, &[]), [(one, vec![COIN])]);
    live(&mut world, 1);
    assert_eq!(world.rewards(one), 1);
    // One that leaves nothing gives nothing either.
    fallen(&mut world, true);
    live(&mut world, 1);
    assert_eq!(world.rewards(one), 1);
}

#[test]
fn a_corpse_is_of_the_character_who_did_the_most_damage() {
    let mut world = world(&[]);
    world.define_monster(rat());
    let hero = world.add_creature(knight("Hero", 1, 100, at(5, 5)));
    let other = world.add_creature(knight("Other", 2, 100, at(7, 5)));
    let helper = world.create_monster("rat", at(5, 6), None, true).unwrap();
    world.set_master(helper, Some(hero));
    let rat = world.create_monster("rat", at(6, 5), None, true).unwrap();
    // More than what each of the two others did, but not than both.
    world.strike(Some(hero), Aim::Creature(rat), &hurt(6));
    world.strike(Some(other), Aim::Creature(rat), &hurt(8));
    world.strike(Some(helper), Aim::Creature(rat), &hurt(6));
    world.strike(None, Aim::Creature(rat), &hurt(500));
    live(&mut world, 1);
    let inside = world
        .stack(at(6, 5))
        .into_iter()
        .flatten()
        .find_map(|item| match item {
            kinetix_game::ItemRef::Own(item) => item.contents(),
            kinetix_game::ItemRef::Map(_) => None,
        });
    let corpse = world.holder_of(inside.unwrap()).unwrap();
    assert_eq!(world.corpse_owner(corpse), Some(1));
}

/// A boss that rewards all who fight it, with much health.
fn big_boss(world: &mut World) -> CreatureId {
    let mut loot = rat().loot;
    for drop in &mut loot {
        drop.count = (50, 50);
    }
    world.define_monster(MonsterKind {
        reward_boss: true,
        max_health: 1_000,
        loot,
        ..rat()
    });
    world.create_monster("rat", at(6, 5), None, true).unwrap()
}

#[test]
fn healing_counts_against_a_boss_for_who_also_hurt_it() {
    let mut world = world(&[]);
    let boss = big_boss(&mut world);
    let [front, healer, idle] = [("Front", 1, 5), ("Healer", 2, 7), ("Idle", 3, 9)]
        .map(|(name, number, x)| world.add_creature(knight(name, number, 500, at(x, 5))));
    for id in [front, healer, idle] {
        world.equip(id, Vec::new());
    }
    world.strike(Some(front), Aim::Creature(boss), &hurt(400));
    world.strike(Some(boss), Aim::Creature(front), &hurt(300));
    for by in [healer, idle] {
        world.heal(front, 100, Some(by), kinetix_game::Origin::Script);
    }
    // One point is enough, even after the healing.
    world.strike(Some(healer), Aim::Creature(boss), &hurt(1));
    world.strike(None, Aim::Creature(boss), &hurt(5_000));
    let given = world.share_spoils(boss, 1.0, &[]);
    let who: Vec<_> = given.iter().map(|it| it.0).collect();
    assert_eq!(
        who,
        [front, healer],
        "the best first, and not who only healed"
    );
}

#[test]
fn who_dies_against_a_boss_and_comes_back_keeps_what_it_did() {
    let mut world = world(&[]);
    let boss = big_boss(&mut world);
    let one = world.add_creature(knight("One", 1, 100, at(5, 5)));
    let gone = world.add_creature(knight("Gone", 2, 100, at(7, 5)));
    for by in [one, gone] {
        world.strike(Some(by), Aim::Creature(boss), &hurt(100));
        world.remove_creature(by);
    }
    // One of them is in the game again, as another creature.
    let back = world.add_creature(knight("One", 1, 100, at(9, 9)));
    assert_ne!(back, one);
    world.equip(back, Vec::new());
    world.strike(None, Aim::Creature(boss), &hurt(5_000));
    assert_eq!(world.fighters(boss), [back]);
    assert_eq!(world.share_spoils(boss, 1.0, &[]).len(), 1);
    live(&mut world, 1);
    assert_eq!(world.rewards(back), 1);
}

#[test]
fn a_boss_that_is_taken_away_rewards_nobody() {
    let mut world = world(&[]);
    let boss = big_boss(&mut world);
    let one = world.add_creature(knight("One", 1, 100, at(5, 5)));
    world.equip(one, Vec::new());
    world.strike(Some(one), Aim::Creature(boss), &hurt(100));
    // As when someone else starts a fight in the room where the last one died.
    world.remove_creature(boss);
    assert_eq!(world.rewards(one), 0);
}

#[test]
fn the_corpse_of_a_boss_shows_each_one_its_own_share() {
    use kinetix_core::Spot;
    let mut world = world(&[]);
    let boss = big_boss(&mut world);
    let [one, two, other] = [("One", 1, 5), ("Two", 2, 7), ("Other", 3, 6)].map(|(name, id, x)| {
        let y = if x == 6 { 4 } else { 5 };
        world.add_creature(knight(name, id, 100, at(x, y)))
    });
    for id in [two, other] {
        world.equip(id, Vec::new());
    }
    world.equip(one, vec![item(BACKPACK, 3, 1)]);
    for by in [one, two] {
        world.strike(Some(by), Aim::Creature(boss), &hurt(100));
    }
    world.strike(None, Aim::Creature(boss), &hurt(5_000));
    live(&mut world, 1);
    let open = |world: &mut World, id, spot, type_id| {
        let order = kinetix_game::UseOrder {
            spot,
            stack: 1,
            type_id,
            on: kinetix_game::UseOn::Itself { window: 0 },
        };
        world.use_by_default(id, order);
        world.window(id, 0)
    };
    let within = Spot::Window {
        window: 0,
        index: 0,
    };
    let types = |world: &World, id| -> Vec<u16> {
        let shown = world.window(id, 0).and_then(|it| world.container(it));
        let items = shown.into_iter().flat_map(|it| it.items());
        items.map(|item| item.type_id()).collect()
    };
    // Who did not fight sees nothing.
    assert_eq!(open(&mut world, other, Spot::Tile(at(6, 5)), CORPSE), None);
    let mut bags = Vec::new();
    for id in [one, two] {
        let corpse = open(&mut world, id, Spot::Tile(at(6, 5)), CORPSE);
        assert_eq!(types(&world, id), [REWARDS]);
        bags.push(open(&mut world, id, within, REWARDS).unwrap());
        assert_eq!(types(&world, id), [COIN]);
        // From the bag one goes back to the corpse, not to the reward chest.
        world.open_parent(id, 0);
        assert_eq!(world.window(id, 0), corpse);
        open(&mut world, id, within, REWARDS);
    }
    assert_ne!(bags[0], bags[1]);
    // What one takes there is no longer in its chest, and the other keeps its.
    let left = |world: &World, bag| world.container(bag).unwrap().items().count();
    let order = kinetix_game::MoveOrder {
        from: within,
        stack: 0,
        type_id: COIN,
        to: Spot::Body(3),
        count: 50,
    };
    let now = world.now();
    world.move_item(one, order, now);
    assert_eq!((left(&world, bags[0]), left(&world, bags[1])), (0, 1));
    // Far from the corpse the window closes.
    world.teleport(two, at(12, 12)).unwrap();
    assert_eq!(world.window(two, 0), None);
    // Once the corpse is gone, so is the window, but the share waits.
    live(&mut world, 60);
    assert!(!type_ids(&world, at(6, 5)).contains(&CORPSE));
    assert_eq!(world.window(one, 0), None);
    assert_eq!(world.rewards(two), 1);
}

#[test]
fn quick_loot_takes_only_the_own_share_of_a_boss() {
    let mut world = world(&[]);
    let mut loot = rat().loot;
    for drop in &mut loot {
        drop.count = (50, 50);
    }
    world.define_monster(MonsterKind {
        reward_boss: true,
        corpse: MALE_CORPSE,
        loot,
        ..rat()
    });
    let boss = world.create_monster("rat", at(6, 5), None, true).unwrap();
    let [one, two, other] = [("One", 1, 5, 5), ("Two", 2, 7, 5), ("Other", 3, 6, 4)]
        .map(|(name, number, x, y)| world.add_creature(knight(name, number, 100, at(x, y))));
    for id in [one, two, other] {
        let mut own = item(BACKPACK, 3, 1);
        own.id += u64::from(id == two) + 2 * u64::from(id == other);
        world.equip(id, vec![own]);
        world.set_gathering_fallback(id, true);
    }
    for by in [one, two] {
        world.strike(Some(by), Aim::Creature(boss), &hurt(1));
    }
    world.strike(None, Aim::Creature(boss), &hurt(5_000));
    live(&mut world, 1);
    for _ in 0..2 {
        // The second time there is nothing left to take.
        for id in [other, one] {
            let now = world.now();
            world.quick_loot(id, false, (Spot::Tile(at(6, 5)), 1, MALE_CORPSE), now);
        }
        assert_eq!(world.count_carried(one, COIN, None), 50);
        assert_eq!(world.count_carried(other, COIN, None), 0);
        live(&mut world, 2);
    }
    assert_eq!(world.count_carried(two, COIN, None), 0);
    assert_eq!(world.rewards(two), 1);
}

#[test]
fn a_boss_leaves_something_in_the_chest_of_everyone_who_fought() {
    let mut world = world(&[]);
    let mut boss = rat();
    boss.reward_boss = true;
    let coin = boss.loot[0].clone();
    boss.loot.push(Drop {
        type_id: SWORD,
        count: (1, 1),
        unique: true,
        ..coin
    });
    world.define_monster(boss);
    let one = world.add_creature(knight("One", 1, 100, at(5, 5)));
    let two = world.add_creature(knight("Two", 2, 100, at(7, 5)));
    let none = world.add_creature(knight("None", 3, 100, at(9, 5)));
    for id in [one, two, none] {
        world.equip(id, Vec::new());
    }
    let boss = world.create_monster("rat", at(6, 5), None, true).unwrap();
    world.strike(Some(two), Aim::Creature(boss), &hurt(10));
    world.strike(Some(one), Aim::Creature(boss), &hurt(500));
    live(&mut world, 1);
    let kept = |world: &World, id| -> Vec<u16> {
        let mut types: Vec<_> = world
            .belongings(id)
            .iter()
            .map(|item| item.type_id)
            .collect();
        types.retain(|&id| id == SWORD || id == COIN);
        types
    };
    // Each draw is less likely than for one alone, but surely not unique for
    // whoever did little.
    assert!(!kept(&world, two).contains(&SWORD));
    assert!(kept(&world, none).is_empty());
    let mut found = kept(&world, one).len();
    for _ in 0..20 {
        let boss = world.create_monster("rat", at(6, 5), None, true).unwrap();
        world.strike(Some(one), Aim::Creature(boss), &hurt(500));
        live(&mut world, 1);
        found = found.max(kept(&world, one).len());
    }
    assert!(found >= 2, "coins and a sword");
    let types = |world: &World| world.stack(at(6, 5)).into_iter().flatten().count();
    assert!(types(&world) > 1, "the corpse lies there, empty");
    // What was given survives being saved, and old rewards do not wait.
    let saved = world.belongings(one);
    let later = world.add_creature(knight("One", 1, 100, at(5, 6)));
    assert_eq!(world.equip(later, saved.clone()), 0);
    assert_eq!(world.belongings(later).len(), saved.len());
}

/// The experience a player lost with the last blow, which comes from `by`.
fn dies(world: &mut World, id: CreatureId, by: CreatureId) -> u64 {
    let known = |world: &World| world.creature(id).unwrap().player().unwrap().experience;
    let before = known(world);
    world.strike(Some(by), Aim::Creature(id), &hurt(100_000));
    live(world, 1);
    assert_eq!(world.creature(id).unwrap().health(), 0);
    let lost = before - known(world);
    assert_eq!(world.take_fallen(), [id]);
    lost
}

#[test]
fn an_unfair_fight_costs_less() {
    let (mut world, one, other) = duel();
    let usual = dies(&mut world, other, one);
    assert_eq!(world.last_toll(other), Toll::Part(100));

    let (mut world, one, other) = duel();
    let third = world.add_creature(knight("Third", 3, 75, at(5, 6)));
    world.strike(Some(third), Aim::Creature(other), &hurt(20));
    let lost = dies(&mut world, other, one);
    // 50 against 125.
    assert_eq!(world.last_toll(other), Toll::Part(40));
    let expected = usual * 40 / 100;
    assert!(
        lost.abs_diff(expected) <= expected / 50,
        "{lost} {expected}"
    );

    // A monster does not make it unfair.
    let (mut world, _, other) = duel();
    world.define_monster(rat());
    let rat = world.create_monster("rat", at(7, 5), None, true).unwrap();
    assert_eq!(dies(&mut world, other, rat), usual);
    assert_eq!(world.last_toll(other), Toll::Part(100));
}

fn young() -> (World, CreatureId, CreatureId) {
    let mut world = world(&[]);
    let killer = world.add_creature(knight("Killer", 1, 50, at(5, 5)));
    let young = world.add_creature(knight("Young", 2, 20, at(6, 5)));
    (world, killer, young)
}

#[test]
fn players_cannot_harm_an_adventurer_until_it_attacks_first() {
    let (mut world, killer, young) = young();
    world.equip(young, vec![item(BACKPACK, 3, 1)]);
    world.set_blessing(young, 3, 1);
    // Answering an attack is not attacking first.
    world.strike(Some(killer), Aim::Creature(young), &hurt(20));
    world.strike(Some(young), Aim::Creature(killer), &hurt(5));
    assert!(world.has_adventurers_blessing(young));
    assert_eq!(dies(&mut world, young, killer), 0);
    assert_eq!(world.last_toll(young), Toll::Blessed);
    assert!(world.worn(young, 3).is_some());
    let player = world.creature(young).unwrap().player().unwrap();
    assert_eq!(player.blessings[2], 1);
    assert!(!world.can_redeem(young));
    // Nor does it protect the others.
    assert!(!world.has_adventurers_blessing(killer));

    live(&mut world, 70);
    let third = world.add_creature(knight("Third", 3, 20, at(7, 5)));
    world.strike(Some(young), Aim::Creature(third), &hurt(5));
    assert!(!world.has_adventurers_blessing(young));
    assert!(dies(&mut world, young, killer) > 0);
}

#[test]
fn the_adventurers_blessing_does_not_come_back() {
    let (mut world, killer, young) = young();
    let next = kinetix_game::experience_for_level(21);
    world.add_experience(young, next);
    assert!(!world.has_adventurers_blessing(young));
    world.take_experience(young, next);
    assert!(!world.has_adventurers_blessing(young));

    // Monsters respect nobody, and in optional PvP nobody has it.
    let other = world.add_creature(knight("Other", 3, 20, at(8, 5)));
    world.define_monster(rat());
    let rat = world.create_monster("rat", at(9, 5), None, true).unwrap();
    assert!(world.has_adventurers_blessing(other));
    assert!(dies(&mut world, other, rat) > 0);
    world.realm = kinetix_game::Realm::Optional;
    assert!(!world.has_adventurers_blessing(other));
    let _ = killer;
}

#[test]
fn nothing_is_lost_in_an_arena() {
    let (mut world, one, other) = duel();
    world.equip(other, vec![item(BACKPACK, 3, 1)]);
    for id in [one, other] {
        world.teleport(id, ARENA).unwrap();
    }
    assert_eq!(dies(&mut world, other, one), 0);
    assert_eq!(world.last_toll(other), Toll::Free);
    assert!(world.worn(other, 3).is_some());
    assert!(!type_ids(&world, ARENA).contains(&MALE_CORPSE));
}
