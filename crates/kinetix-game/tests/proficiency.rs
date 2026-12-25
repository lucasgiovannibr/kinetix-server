// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players learn about their weapons.
#![allow(
    clippy::unwrap_used,
    clippy::indexing_slicing,
    clippy::cast_possible_truncation
)]

use kinetix_core::{Data, Element, ItemPlace, Position, StoredItem};
use kinetix_data::{
    gear::{Ammunition, Arm, FightSkill, Gear, Vocations},
    items::{ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
    proficiency::{Augment, Gain, Perk, Proficiencies, Talent, Use},
};
use kinetix_game::{
    Achievement, Aim, Beast, Blow, Boss, BossRank, Creature, CreatureId, CreatureKind, GameEvent,
    Masteries, MonsterKind, Origin, PerkOffer as Offer, Player, Refusal, ShapeAct, ShapeOrder,
    SpellRules, Strike, World, slot,
};

const GRASS: u16 = 1;
const SWORD: u16 = 2;
const CROSSBOW: u16 = 3;
const KNIFE: u16 = 4;
const ORB: u16 = 53_695;
/// Column of the protection zone.
const SAFE: u16 = 100;
const SPELL: u16 = 80;

fn perk(gain: Gain, amount: u32) -> Perk {
    Perk { gain, amount }
}

/// Grass whose first column is a protection zone, and a sword with these
/// perks, one level for each group.
fn world(levels: &[&[Perk]]) -> World {
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    types.insert(GRASS, ground);
    for id in [SWORD, CROSSBOW, KNIFE, ORB] {
        let kind = ItemType {
            takeable: true,
            wear: (id != ORB).then_some(Wear::Slot(slot::LEFT_HAND)),
            ..ItemType::default()
        };
        types.insert(id, kind);
    }
    let mut knights = Vocations::default();
    knights.add(4);
    knights.add(8);
    let sword = Gear {
        arm: Arm::Melee(FightSkill::Sword),
        attack: 40,
        vocations: knights,
        ..Gear::default()
    };
    types.set_gear(SWORD, sword);
    let crossbow = Gear {
        arm: Arm::Launcher(Ammunition::Bolt),
        ..Gear::default()
    };
    types.set_gear(CROSSBOW, crossbow);
    let knife = Gear {
        arm: Arm::Melee(FightSkill::Sword),
        ..Gear::default()
    };
    types.set_gear(KNIFE, knife);
    types.set_proficiency(SWORD, 1);
    types.set_proficiency(CROSSBOW, 1);
    let tiles: Vec<_> = (0..60)
        .map(|n| RawTile {
            position: Position::new(SAFE + n % 12, 98 + n / 12, 7),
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
    let mut proficiencies = Proficiencies::default();
    proficiencies.insert(1, levels.iter().map(|&perks| perks.into()).collect());
    world.proficiencies = proficiencies;
    world.choose_luck(7);
    world.set_time(10_000);
    world
}

fn stored(id: u64, type_id: u16, slot: u8) -> StoredItem {
    StoredItem {
        id,
        place: ItemPlace::Body(slot),
        type_id,
        count: 1,
        attributes: None,
    }
}

fn knight(world: &mut World, x: u16, weapon: u16) -> CreatureId {
    let mut player = Player::default();
    player.level = 100;
    player.vocation = 8;
    player.max_mana = 1_000;
    player.skills[FightSkill::Sword as usize].level = 100;
    player.character = u32::from(x);
    let mut creature = Creature::new("Ana", Position::new(x, 100, 7), 1_000_000);
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.equip(id, vec![stored(u64::from(x), weapon, slot::LEFT_HAND)]);
    id
}

/// A knight who knows its sword and picked the first perk of each level.
fn master(world: &mut World, x: u16) -> CreatureId {
    let id = knight(world, x, SWORD);
    assert!(world.study_weapon(id, SWORD, u32::MAX));
    let levels = world.weapon_levels(SWORD).len() as u8;
    let picks: Vec<_> = (0..levels).map(|level| (level, 0)).collect();
    world.pick_perks(id, SWORD, &picks);
    id
}

fn monster(world: &mut World, x: u16, kind: MonsterKind) -> CreatureId {
    world.define_monster(kind);
    let place = Position::new(x, 100, 7);
    world.create_monster("Dummy", place, None, true).unwrap()
}

fn dummy() -> MonsterKind {
    MonsterKind {
        name: "Dummy".into(),
        max_health: 1_000_000,
        ..MonsterKind::default()
    }
}

fn hit_with(world: &mut World, by: CreatureId, target: CreatureId, blow: Blow) -> u32 {
    let before = world.creature(target).unwrap().health();
    let strike = Strike {
        blow: Blow {
            amount: Some((100, 100)),
            ..blow
        },
        ..Strike::default()
    };
    world.strike(Some(by), Aim::Creature(target), &strike);
    before - world.creature(target).unwrap().health()
}

/// The damage of 100 without a critical hit, for those are drawn by luck.
fn plain_hit(world: &mut World, by: CreatureId, target: CreatureId, blow: &Blow) -> u32 {
    let hits = (0..60).map(|_| hit_with(world, by, target, blow.clone()));
    hits.min().unwrap()
}

fn refused(world: &mut World, reason: &Refusal) -> bool {
    world
        .take_events()
        .iter()
        .any(|event| matches!(event, GameEvent::Refused { reason: told, .. } if told == reason))
}

fn dust(world: &World, id: CreatureId) -> u16 {
    world.creature(id).unwrap().player().unwrap().forge.dust
}

fn order(level: u8, act: ShapeAct) -> ShapeOrder {
    ShapeOrder {
        weapon: SWORD,
        level,
        place: 0,
        act,
    }
}

/// Asks for something about a perk, after the pause between orders.
fn shape(world: &mut World, id: CreatureId, level: u8, act: ShapeAct) {
    world.set_time(world.now() + 1_000);
    world.take_events();
    world.shape_perk(id, order(level, act));
}

#[test]
fn levels_open_with_experience_until_the_weapon_is_mastered() {
    let mut world = world(&[&[perk(Gain::Attack, 1)], &[perk(Gain::Attack, 2)]]);
    for (id, achievement) in [(564, "The First of Many"), (565, "A Well-Honed Arsenal")] {
        world.add_achievement(Achievement {
            id,
            name: achievement.into(),
            description: "".into(),
            secret: false,
            grade: 1,
            points: 3,
        });
    }
    let id = knight(&mut world, 102, SWORD);
    // Only knights use this sword, so it takes less.
    assert_eq!(world.full_experience(SWORD), Some(300_000));
    assert_eq!(world.full_experience(CROSSBOW), Some(150_000));
    assert_eq!(world.full_experience(KNIFE), None);
    assert!(!world.study_weapon(id, KNIFE, 100));

    world.take_events();
    assert!(world.study_weapon(id, SWORD, 1_249));
    assert!(!world.may_pick(id, SWORD));
    assert!(world.study_weapon(id, SWORD, 1));
    assert!(world.may_pick(id, SWORD));
    let risen = GameEvent::ProficiencyRisen { id, weapon: SWORD };
    let events = world.take_events();
    assert_eq!(events.iter().filter(|&event| *event == risen).count(), 1);

    assert!(!world.has_mastered(id, SWORD));
    assert!(world.study_weapon(id, SWORD, u32::MAX));
    assert_eq!(world.mastery(id, SWORD).unwrap().experience, 300_000);
    assert!(world.has_mastered(id, SWORD));
    assert!(!world.study_weapon(id, SWORD, 1));
    let owned = world.achievements_of(id);
    assert_eq!(owned.len(), 1);
    assert_eq!(owned[0].0.id, 564);
    assert_eq!(world.achievement_points(id), 3);
}

#[test]
fn perks_are_picked_anywhere_but_changed_only_in_safety() {
    let levels: &[&[Perk]] = &[
        &[perk(Gain::Attack, 1), perk(Gain::Defense, 1)],
        &[perk(Gain::Attack, 2)],
    ];
    let mut world = world(levels);
    let id = knight(&mut world, 102, SWORD);
    world.pick_perks(id, SWORD, &[(0, 0)]);
    assert!(refused(&mut world, &Refusal::NotPossible), "knows nothing");
    world.study_weapon(id, SWORD, 1_250);
    for wrong in [&[(1, 0)][..], &[(0, 2)], &[(0, 0), (0, 1)], &[(200, 0)]] {
        world.pick_perks(id, SWORD, wrong);
        assert!(refused(&mut world, &Refusal::NotPossible), "{wrong:?}");
    }
    world.pick_perks(id, SWORD, &[(0, 1)]);
    assert_eq!(world.perk(id, Gain::Defense), 1);
    // Opening another level does not let the first one change.
    world.study_weapon(id, SWORD, 20_000);
    for wrong in [&[(0, 0), (1, 0)][..], &[(1, 0)], &[]] {
        world.pick_perks(id, SWORD, wrong);
        assert!(refused(&mut world, &Refusal::PerksOnlyInProtectionZone));
    }
    world.pick_perks(id, SWORD, &[(0, 1), (1, 0)]);
    assert_eq!(
        (world.perk(id, Gain::Defense), world.perk(id, Gain::Attack)),
        (1, 2)
    );

    let safe = knight(&mut world, SAFE, SWORD);
    world.study_weapon(safe, SWORD, 1_250);
    world.pick_perks(safe, SWORD, &[(0, 1)]);
    world.pick_perks(safe, SWORD, &[(0, 0)]);
    assert_eq!(world.perk(safe, Gain::Attack), 1);
    world.pick_perks(safe, SWORD, &[]);
    assert!(world.perks(safe).is_empty());
}

#[test]
fn perks_only_work_while_the_weapon_is_held() {
    let sword = Gain::Skill(FightSkill::Sword);
    let mut world = world(&[&[perk(sword, 3)]]);
    let id = master(&mut world, 102);
    let skill = FightSkill::Sword as usize;
    assert_eq!(world.skill_level(id, skill), 103);
    let held = world.worn_handle(id, slot::LEFT_HAND).unwrap();
    world.remove_item(held, None).unwrap();
    assert_eq!(world.skill_level(id, skill), 100);
    world.equip(id, vec![stored(900, SWORD, slot::LEFT_HAND)]);
    assert_eq!(world.skill_level(id, skill), 103);
}

#[test]
fn kills_teach_all_who_took_part_by_how_hard_the_monster_is() {
    let mut world = world(&[&[perk(Gain::Attack, 1)]]);
    let hunters = [102, 103].map(|x| knight(&mut world, x, SWORD));
    let without = knight(&mut world, 105, KNIFE);
    let known = |world: &World, id| world.mastery(id, SWORD).map_or(0, |it| it.experience);
    let kill = |world: &mut World, stars: u8, boss| {
        let beast = Beast {
            race: 500 + u16::from(stars),
            stars,
            steps: [10, 100, 1000],
            ..Beast::default()
        };
        let kind = MonsterKind {
            max_health: 300,
            beast: Some(beast.into()),
            boss,
            ..dummy()
        };
        let target = monster(world, 104, kind);
        for id in [hunters[0], without, hunters[1], hunters[0], hunters[0]] {
            hit_with(world, id, target, Blow::default());
        }
        while let Some(trigger) = world.take_trigger() {
            if let kinetix_game::Trigger::Death { id, .. } = trigger {
                world.bury(id);
            }
        }
    };
    kill(&mut world, 3, None);
    assert_eq!(hunters.map(|id| known(&world, id)), [100, 100]);
    assert_eq!(known(&world, without), 0);
    kill(&mut world, 0, None);
    assert_eq!(hunters.map(|id| known(&world, id)), [101, 101]);
    world.rates.proficiency = 2.0;
    let boss = Boss {
        race: 900,
        rank: BossRank::Bane,
    };
    kill(&mut world, 5, Some(boss));
    assert_eq!(hunters.map(|id| known(&world, id)), [1_101, 1_101]);
}

#[test]
fn days_in_a_row_with_rewards_sometimes_teach_twice_as_much() {
    let mut world = world(&[&[perk(Gain::Attack, 1)]]);
    let id = knight(&mut world, 102, SWORD);
    let player = world.creature_mut(id).unwrap().player_mut().unwrap();
    player
        .data
        .set("daily-reward.streak", Some(Data::Whole(400)));
    let beast = Beast {
        race: 500,
        stars: 3,
        steps: [10, 100, 1000],
        ..Beast::default()
    };
    world.define_monster(MonsterKind {
        max_health: 1,
        beast: Some(beast.into()),
        ..dummy()
    });
    const KILLS: u32 = 700;
    for _ in 0..KILLS {
        let place = Position::new(103, 100, 7);
        let target = world.create_monster("Dummy", place, None, true).unwrap();
        hit_with(&mut world, id, target, Blow::default());
        while let Some(trigger) = world.take_trigger() {
            if let kinetix_game::Trigger::Death { id, .. } = trigger {
                world.bury(id);
            }
        }
        world.take_events();
    }
    let known = world.mastery(id, SWORD).unwrap().experience;
    let twice = known / 100 - KILLS;
    assert!((25..=75).contains(&twice), "7% of them, not {twice}");
}

#[test]
fn damage_grows_with_who_is_hit_and_how_hurt_it_is() {
    let mut world = world(&[
        &[perk(Gain::Beasts(5), 1_000)],
        &[perk(Gain::PowerfulFoes, 2_000)],
        &[perk(Gain::AlphaStrike, 5_000)],
        &[perk(Gain::OmegaStrike, 3_000)],
    ]);
    let id = master(&mut world, 102);
    let blow = Blow {
        element: Element::Death,
        ..Blow::default()
    };
    let beast = |group| {
        let beast = Beast {
            race: 500 + u16::from(group),
            group,
            ..Beast::default()
        };
        Some(beast.into())
    };
    let target = monster(&mut world, 103, dummy());
    let set = |world: &mut World, target, percent: i32| {
        let lost = -10_000 * (100 - percent);
        world.creature_mut(target).unwrap().change_health(lost);
    };
    assert_eq!(plain_hit(&mut world, id, target, &blow), 150);
    set(&mut world, target, 95);
    assert_eq!(plain_hit(&mut world, id, target, &blow), 100);
    set(&mut world, target, 34);
    assert_eq!(plain_hit(&mut world, id, target, &blow), 130);

    let demon = MonsterKind {
        beast: beast(5),
        ..dummy()
    };
    let target = monster(&mut world, 104, demon);
    set(&mut world, target, 90);
    assert_eq!(plain_hit(&mut world, id, target, &blow), 110);
    let boss = MonsterKind {
        beast: beast(6),
        boss: Some(Boss {
            race: 900,
            rank: BossRank::Bane,
        }),
        ..dummy()
    };
    let target = monster(&mut world, 105, boss);
    set(&mut world, target, 90);
    assert_eq!(plain_hit(&mut world, id, target, &blow), 120);
}

#[test]
fn armor_and_resistances_can_be_pierced() {
    let mut world = world(&[
        &[perk(Gain::ArmorPenetration, 10_000)],
        &[perk(Gain::Pierce(Element::Death), 1_000)],
    ]);
    let id = master(&mut world, 102);
    let mut kind = MonsterKind {
        armor: 80,
        ..dummy()
    };
    kind.resistances.set(Element::Death, 50);
    let target = monster(&mut world, 103, kind);
    let steel = Blow {
        armored: true,
        ..Blow::default()
    };
    assert_eq!(plain_hit(&mut world, id, target, &steel), 100);
    let death = Blow {
        element: Element::Death,
        ..Blow::default()
    };
    assert_eq!(plain_hit(&mut world, id, target, &death), 60);
}

#[test]
fn part_of_a_skill_is_added_to_what_it_says() {
    let part = |of, amount| perk(Gain::Part(of, Talent::Best), amount);
    let mut world = world(&[
        &[part(Use::Attack, 2_000)],
        &[part(Use::Spell, 1_010)],
        &[part(Use::Healing, 100_000)],
    ]);
    let id = master(&mut world, 102);
    let target = monster(&mut world, 103, dummy());
    let attack = Blow {
        origin: Origin::Melee,
        ..Blow::default()
    };
    assert_eq!(plain_hit(&mut world, id, target, &attack), 120);
    let spell = Blow {
        spell: SPELL,
        ..Blow::default()
    };
    assert_eq!(plain_hit(&mut world, id, target, &spell), 111);
    let rune = Blow {
        rune: true,
        ..spell.clone()
    };
    assert_eq!(plain_hit(&mut world, id, target, &rune), 100);
    let cure = Strike {
        blow: Blow {
            element: Element::Healing,
            amount: Some((100, 100)),
            heals: true,
            aggressive: false,
            ..spell
        },
        ..Strike::default()
    };
    let creature = world.creature_mut(id).unwrap();
    creature.change_health(-5_000);
    let before = creature.health();
    world.strike(Some(id), Aim::Creature(id), &cure);
    assert_eq!(world.creature(id).unwrap().health() - before, 1_100);
}

#[test]
fn hits_and_kills_give_life_and_mana() {
    let mut world = world(&[
        &[perk(Gain::LifeOnHit, 7)],
        &[perk(Gain::ManaOnHit, 5)],
        &[perk(Gain::LifeOnKill, 30)],
        &[perk(Gain::ManaOnKill, 20)],
    ]);
    let id = master(&mut world, 102);
    let state = |world: &World| {
        let creature = world.creature(id).unwrap();
        (creature.health(), creature.player().unwrap().mana)
    };
    world.creature_mut(id).unwrap().change_health(-10_000);
    let (health, mana) = state(&world);
    let kind = MonsterKind {
        max_health: 150,
        ..dummy()
    };
    let target = monster(&mut world, 103, kind);
    hit_with(&mut world, id, target, Blow::default());
    assert_eq!(state(&world), (health + 7, mana + 5));
    hit_with(&mut world, id, target, Blow::default());
    assert_eq!(state(&world), (health + 44, mana + 30));
    // What hits nothing gives nothing.
    let mut immune = dummy();
    immune.resistances.set(Element::Death, 100);
    let target = monster(&mut world, 104, immune);
    let blow = Blow {
        element: Element::Death,
        ..Blow::default()
    };
    hit_with(&mut world, id, target, blow);
    assert_eq!(state(&world), (health + 44, mana + 30));
}

#[test]
fn critical_hits_grow_only_for_what_the_perk_says() {
    let mut world = world(&[
        &[perk(Gain::AttackCriticalChance, 9_500)],
        &[perk(Gain::ElementCriticalChance(Element::Fire), 9_500)],
        &[perk(Gain::RuneCriticalDamage, 4_000)],
        &[perk(Gain::Spell(SPELL, Augment::CriticalChance), 9_500)],
    ]);
    let id = master(&mut world, 102);
    let target = monster(&mut world, 103, dummy());
    let always = |world: &mut World, blow: Blow| {
        let mut hits = (0..40).map(|_| hit_with(world, id, target, blow.clone()));
        hits.all(|hit| hit > 100)
    };
    let fire = Blow {
        element: Element::Fire,
        ..Blow::default()
    };
    let attack = Blow {
        origin: Origin::Melee,
        ..Blow::default()
    };
    let spell = Blow {
        spell: SPELL,
        ..Blow::default()
    };
    assert!(always(&mut world, attack));
    assert!(always(&mut world, fire.clone()));
    assert!(always(&mut world, spell));
    assert!(!always(&mut world, Blow::default()));
    let rune = Blow { rune: true, ..fire };
    assert_eq!(hit_with(&mut world, id, target, rune), 150);
}

#[test]
fn spells_come_back_sooner_without_any_wheel() {
    let sooner = Gain::Spell(SPELL, Augment::Cooldown);
    let mut world = world(&[&[perk(sooner, 2_000)]]);
    let id = master(&mut world, 102);
    let rules = |number, cooldown| SpellRules {
        number,
        cooldown,
        ..SpellRules::default()
    };
    assert_eq!(world.altered(id, &rules(SPELL, 6_000)).cooldown, 4_000);
    assert_eq!(world.altered(id, &rules(SPELL, 3_000)).cooldown, 1_500);
    assert_eq!(world.altered(id, &rules(81, 6_000)).cooldown, 6_000);
}

#[test]
fn attack_spells_send_missiles_after_someone_near() {
    let homing = Gain::Homing {
        element: Element::Ice,
        missile: 71,
        times: 200,
    };
    let mut world = world(&[&[perk(homing, 10_000)]]);
    let id = master(&mut world, 102);
    let far = monster(&mut world, 107, dummy());
    let near = monster(&mut world, 104, dummy());
    let lost = |world: &World, id| 1_000_000 - world.creature(id).unwrap().health();
    let mut rules = SpellRules {
        aggressive: true,
        ..SpellRules::default()
    };
    world.pay_cast(id, &rules);
    assert_eq!((lost(&world, near), lost(&world, far)), (200, 0));
    world.attack(id, Some(far));
    world.pay_cast(id, &rules);
    assert_eq!((lost(&world, near), lost(&world, far)), (200, 200));
    rules.aggressive = false;
    world.pay_cast(id, &rules);
    assert_eq!((lost(&world, near), lost(&world, far)), (200, 200));
}

fn shaper(x: u16) -> (World, CreatureId) {
    let level: &[Perk] = &[perk(Gain::Attack, 1), perk(Gain::Defense, 1)];
    let mut world = world(&[level, level, level]);
    let id = knight(&mut world, x, SWORD);
    world.set_dust(id, 10_000);
    (world, id)
}

fn shapes(world: &World, id: CreatureId) -> Vec<(u8, u8)> {
    let shaped = &world.mastery(id, SWORD).unwrap().shaped;
    shaped.iter().map(|it| (it.level, it.rank)).collect()
}

#[test]
fn a_second_perk_is_shaped_only_with_the_weapon_mastered() {
    let (mut world, id) = shaper(SAFE);
    world.study_weapon(id, SWORD, 79_999);
    world.pick_perks(id, SWORD, &[(0, 0), (1, 0)]);
    shape(&mut world, id, 0, ShapeAct::Shape);
    assert!(refused(&mut world, &Refusal::ThirdLevelLocked));
    world.study_weapon(id, SWORD, 1);
    world.pick_perks(id, SWORD, &[(0, 0), (1, 0), (2, 0)]);
    shape(&mut world, id, 0, ShapeAct::Shape);
    assert_eq!(
        (shapes(&world, id), dust(&world, id)),
        (vec![(0, 0)], 9_750)
    );
    // The perk it was does nothing any more.
    assert_eq!(world.perk(id, Gain::Attack), 2);
    shape(&mut world, id, 1, ShapeAct::Shape);
    assert!(refused(&mut world, &Refusal::WeaponNotMastered));
    world.study_weapon(id, SWORD, u32::MAX);
    shape(&mut world, id, 1, ShapeAct::Shape);
    assert_eq!(dust(&world, id), 8_750);
    shape(&mut world, id, 2, ShapeAct::Shape);
    assert!(refused(&mut world, &Refusal::NotPossible), "only two");
    assert_eq!(dust(&world, id), 8_750);
    // Picking another perk loses what the first was turned into.
    world.pick_perks(id, SWORD, &[(0, 1), (1, 0), (2, 0)]);
    assert_eq!(shapes(&world, id), [(1, 0)]);
}

#[test]
fn refining_costs_more_each_time_and_an_orb_does_it_at_once() {
    let (mut world, id) = shaper(SAFE);
    world.study_weapon(id, SWORD, u32::MAX);
    world.pick_perks(id, SWORD, &[(0, 0), (1, 0)]);
    shape(&mut world, id, 0, ShapeAct::Shape);
    let mut left = dust(&world, id);
    for price in [125, 200, 275, 350, 425, 500, 575, 650, 725, 800] {
        shape(&mut world, id, 0, ShapeAct::Refine);
        left -= price;
        assert_eq!(dust(&world, id), left);
    }
    assert_eq!(shapes(&world, id), [(0, 10)]);
    for act in [ShapeAct::Refine, ShapeAct::Maximise] {
        shape(&mut world, id, 0, act);
        assert!(refused(&mut world, &Refusal::BestRank));
    }
    shape(&mut world, id, 1, ShapeAct::Shape);
    shape(&mut world, id, 1, ShapeAct::Maximise);
    assert!(refused(&mut world, &Refusal::NotPossible), "no orb");
    world.equip(id, vec![stored(901, ORB, slot::EXTRA)]);
    shape(&mut world, id, 1, ShapeAct::Maximise);
    assert_eq!(shapes(&world, id), [(0, 10), (1, 10)]);
    assert!(world.worn_handle(id, slot::EXTRA).is_none());
    shape(&mut world, id, 0, ShapeAct::Clear);
    assert_eq!(shapes(&world, id), [(1, 10)]);
    assert_eq!(world.perk(id, Gain::Attack), 1);
}

#[test]
fn reshaping_offers_three_others_that_are_good_for_once() {
    let (mut world, id) = shaper(SAFE);
    world.study_weapon(id, SWORD, u32::MAX);
    world.pick_perks(id, SWORD, &[(0, 0), (1, 0)]);
    shape(&mut world, id, 0, ShapeAct::Shape);
    shape(&mut world, id, 0, ShapeAct::Refine);
    let before = dust(&world, id);
    let old = world.mastery(id, SWORD).unwrap().shaped[0].option;
    shape(&mut world, id, 0, ShapeAct::Reshape);
    assert_eq!(dust(&world, id), before - 250);
    let offer = world.perk_offer(id).unwrap().clone();
    let mut options: Vec<_> = offer.shapes.iter().map(|it| it.option).collect();
    options.sort_unstable();
    options.dedup();
    assert_eq!(options.len(), 3);
    assert!(!options.contains(&old));
    assert!(offer.shapes.iter().all(|it| (1..=2).contains(&it.rank)));
    // Those of spells are only of knights.
    assert!(options.iter().all(|&it| it <= 50 || it > 250));
    shape(&mut world, id, 0, ShapeAct::Take(2));
    assert_eq!(world.mastery(id, SWORD).unwrap().shaped[0], offer.shapes[2]);
    shape(&mut world, id, 0, ShapeAct::Take(1));
    assert!(refused(&mut world, &Refusal::NotPossible));
    assert_eq!(world.mastery(id, SWORD).unwrap().shaped[0], offer.shapes[2]);
}

#[test]
fn an_offer_that_was_paid_for_waits_for_who_left() {
    let (mut world, id) = shaper(SAFE);
    world.study_weapon(id, SWORD, u32::MAX);
    world.pick_perks(id, SWORD, &[(0, 0)]);
    shape(&mut world, id, 0, ShapeAct::Shape);
    shape(&mut world, id, 0, ShapeAct::Reshape);
    let offered = |world: &mut World| {
        let events = world.take_events();
        events.contains(&GameEvent::PerksOffered { id })
    };
    assert!(offered(&mut world));
    let known = world.masteries(id).unwrap().clone();
    let owed = known.owed().unwrap().clone();

    let back = Offer::loaded(SWORD, owed.shapes.clone());
    let player = world.creature_mut(id).unwrap().player_mut().unwrap();
    player.masteries = Masteries::loaded(known.weapons.clone(), back);
    assert!(world.masteries(id).unwrap().owed().is_some());
    world.open_proficiency(id, SWORD);
    assert!(offered(&mut world));
    // Seen twice, it is not kept any longer, but it still can be taken.
    assert!(world.masteries(id).unwrap().owed().is_none());
    world.open_proficiency(id, SWORD);
    assert!(!offered(&mut world));
    shape(&mut world, id, 0, ShapeAct::Take(1));
    assert_eq!(world.mastery(id, SWORD).unwrap().shaped[0], owed.shapes[1]);

    let mut strange = owed.shapes;
    strange[2].option = 9_999;
    assert_eq!(Offer::loaded(SWORD, strange), None);
    assert_eq!(Offer::loaded(SWORD, Vec::new()), None);
}

#[test]
fn nothing_is_charged_when_shaping_is_refused() {
    let (mut world, id) = shaper(102);
    world.study_weapon(id, SWORD, u32::MAX);
    world.pick_perks(id, SWORD, &[(0, 0)]);
    shape(&mut world, id, 0, ShapeAct::Shape);
    assert!(refused(&mut world, &Refusal::PerksOnlyInProtectionZone));
    let (mut world, id) = shaper(SAFE);
    world.study_weapon(id, SWORD, u32::MAX);
    shape(&mut world, id, 0, ShapeAct::Shape);
    assert!(refused(&mut world, &Refusal::NotPossible), "not picked");
    world.pick_perks(id, SWORD, &[(0, 0)]);
    for act in [ShapeAct::Refine, ShapeAct::Reshape, ShapeAct::Clear] {
        shape(&mut world, id, 0, act);
        assert!(refused(&mut world, &Refusal::NotPossible), "not shaped");
    }
    assert_eq!(dust(&world, id), 10_000);
    world.set_dust(id, 249);
    shape(&mut world, id, 0, ShapeAct::Shape);
    assert!(refused(&mut world, &Refusal::NotEnoughDust));
    assert_eq!((dust(&world, id), shapes(&world, id)), (249, vec![]));
    // Orders one right after the other are not taken.
    world.set_dust(id, 10_000);
    shape(&mut world, id, 0, ShapeAct::Shape);
    world.shape_perk(id, order(0, ShapeAct::Refine));
    assert!(refused(&mut world, &Refusal::Exhausted));
}
