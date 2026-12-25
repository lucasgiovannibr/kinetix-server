// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The hazard of Gnomprona with the scripts of Canary. Needs its folder, as
//! `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::indexing_slicing)]

mod common;

use std::{env, fs, path::PathBuf};

use common::Game;
use kinetix_core::Position;
use kinetix_data::{
    items::ItemTypes,
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{Creature, CreatureId, CreatureKind, Player, World};
use kinetix_lua::{Folders, Report};

const GRASS: u16 = 4526;
const POD: u16 = 39176;
/// In the gardens, and just out of them.
const INSIDE: Position = Position::new(33_510, 32_750, 13);
const OUTSIDE: Position = Position::new(33_495, 32_750, 13);

fn start() -> (Game, Report) {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let tiles: Vec<_> = (33_490..33_530)
        .flat_map(|x| (32_740..32_760).map(move |y| Position::new(x, y, 13)))
        .map(|position| RawTile {
            position,
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1_000);
    let mounts = String::from_utf8(read("data/XML/mounts.xml")).unwrap();
    world.wardrobe.read(&mounts).unwrap();
    let mut game = Game::new(world, OUTSIDE);
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    let report = game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    let player = game.player;
    // Its mount is only for who has premium.
    let premium = |world: &mut World| {
        let tester = world.creature_mut(player).unwrap().player_mut().unwrap();
        tester.premium_until = u32::MAX;
    };
    premium(&mut game.world.borrow_mut());
    enter(&mut game, player);
    (game, report)
}

fn enter(game: &mut Game, id: CreatureId) {
    game.world.borrow_mut().equip(id, Vec::new());
    assert!(game.engine.login(id, game.now));
    game.wait(3_000);
}

/// Someone else, called Friend, whose character is number 8.
fn friend(game: &mut Game) -> CreatureId {
    let mut player = Player::default();
    player.character = 8;
    player.rank = 1;
    player.level = 300;
    let mut creature = Creature::new("Friend", INSIDE, 100_000);
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = game.world.borrow_mut().add_creature(creature);
    enter(game, id);
    id
}

/// Runs a script that knows `me`, the `area` and where it begins.
fn check(game: &Game, source: &str) {
    let source = format!(
        "local me, area = Player('Tester'), Hazard.getByName('hazard.gnomprona-gardens')\n\
         local inside = Position(33510, 32750, 13)\n{source}"
    );
    game.engine.run_old("test", &source).unwrap();
    game.engine.settle(game.now);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn all_of_it_is_ready() {
    let (game, report) = start();
    for part in ["hazard", "gnomadness", "primal"] {
        let waiting = format!("{:?}", report.waiting).to_lowercase();
        assert!(!waiting.contains(part), "{part} still waits");
        let broken = format!("{:?}", report.broken).to_lowercase();
        assert!(!broken.contains(part), "{part} is broken");
    }
    check(
        &game,
        "
        assert(type(createPrimalPod) == 'function')
        assert(area:isInZone(inside) and not area:isInZone(Position(33495, 32750, 13)))
        assert(not area:isInZone(Position(33640, 32900, 15)), 'the room of the Magma Bubble')
        local lever = BossLever({ boss = { name = 'The Primal Menace', position = inside }, disableCooldown = true })
        assert(not lever.disableCooldown and lever.timeToFightAgain == 20 * 3600)
        ",
    );
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_level_follows_the_choice_and_the_party() {
    let (mut game, _) = start();
    check(
        &game,
        "
        assert(me:getHazardSystemPoints() == 0)
        me:teleportTo(inside)
        assert(me:getHazardSystemPoints() == 1)
        assert(not area:setPlayerCurrentLevel(me, 2), 'not unlocked')
        area:setPlayerMaxLevel(me, 20)
        assert(area:getPlayerMaxLevel(me) == 20, 'there is no last level')
        assert(area:setPlayerCurrentLevel(me, 15))
        assert(me:getHazardSystemPoints() == 15)
        ",
    );
    let other = friend(&mut game);
    {
        let mut world = game.world.borrow_mut();
        world.invite(game.player, other);
        world.join_party(other, game.player);
    }
    check(&game, "assert(me:getHazardSystemPoints() == 1)");
    // What was chosen is still there the next time.
    let player = game.player;
    game.world.borrow_mut().leave_party(other).unwrap();
    game.world.borrow_mut().set_hazard(player, 0);
    assert!(game.engine.login(player, game.now));
    check(&game, "assert(me:getHazardSystemPoints() == 15)");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn prizes_come_once_and_at_their_levels() {
    let (game, _) = start();
    check(
        &game,
        "
        area:setPlayerMaxLevel(me, 12)
        area:setPlayerCurrentLevel(me, 5)
        assert(not me:hasMount(202))
        area:setPlayerCurrentLevel(me, 6)
        assert(me:hasMount(202) and me:hasAchievement('Ripp-Ripp Hooray!'))
        assert(me:getItemCount(PRIMAL_BAG) == 0)
        area:setPlayerCurrentLevel(me, 12)
        area:setPlayerCurrentLevel(me, 12)
        assert(me:getItemCount(PRIMAL_BAG) == 1)
        ",
    );
}

#[test]
#[ignore = "needs the folder of Canary"]
fn pods_hurt_the_late_and_open_alone() {
    let (mut game, _) = start();
    let hero = friend(&mut game);
    let place = Position::new(33_512, 32_750, 13);
    let health = |game: &Game| game.world.borrow().creature(hero).unwrap().health();
    let walk = |game: &Game, to| {
        game.world.borrow_mut().teleport(hero, to).unwrap();
        game.engine.settle(game.now);
    };
    let grow = "createPrimalPod(Position(33512, 32750, 13))";
    check(&game, grow);
    assert!(game.types_at(place).contains(&POD));
    walk(&game, place);
    assert_eq!(health(&game), 100_000, "in time");
    assert!(!game.types_at(place).contains(&POD));

    walk(&game, INSIDE);
    check(&game, grow);
    game.wait(2_500);
    walk(&game, place);
    // A twentieth, one hundredth more at the first level, and 500.
    assert_eq!(health(&game), 100_000 - 5_050 - 500);

    walk(&game, INSIDE);
    check(&game, grow);
    game.wait(4_100);
    assert!(!game.types_at(place).contains(&POD));
    let world = game.world.borrow();
    let beast = world.creatures_at(place).next().unwrap();
    assert_eq!(&*world.creature(beast).unwrap().name, "Fungosaurus");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn the_boss_unlocks_the_next_level_for_who_was_at_the_last() {
    let (mut game, _) = start();
    friend(&mut game);
    let fight = |game: &Game| {
        check(
            game,
            "
            me:teleportTo(inside)
            local boss = Game.createMonster('The Primal Menace', Position(33512, 32750, 13), false, true)
            assert(boss:hazard())
            for _, player in ipairs({ me, Player('Friend') }) do
                for _ = 1, 40 do
                    doTargetCombatHealth(player, boss, COMBAT_PHYSICALDAMAGE, -5000, -5000)
                end
            end
            BOSS = boss:getId()
            ",
        );
        check(
            game,
            "local boss = Monster(BOSS) if boss then doTargetCombatHealth(me, boss, COMBAT_PHYSICALDAMAGE, -900000, -900000) end",
        );
        check(
            game,
            "local boss = Monster(BOSS) if boss then doTargetCombatHealth(me, boss, COMBAT_PHYSICALDAMAGE, -900000, -900000) end",
        );
        check(game, "assert(not Monster(BOSS), 'it is dead')");
    };
    // Friend chose less than it unlocked, so that is what everyone faced.
    check(&game, "area:setPlayerMaxLevel(Player('Friend'), 3)");
    fight(&game);
    check(
        &game,
        "
        assert(area:getPlayerMaxLevel(me) == 2, area:getPlayerMaxLevel(me))
        assert(area:getPlayerMaxLevel(Player('Friend')) == 3)
        ",
    );
}
