// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Training with exercise weapons and dummies, by the scripts the server runs.
#![allow(clippy::unwrap_used)]

mod common;

use std::fs;

use common::Game;
use kinetix_core::{Position, Spot};
use kinetix_data::{
    items::ItemTypes,
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{UseOn, World};
use kinetix_lua::Folders;

const GRASS: u16 = 106;
const SWORD: u16 = 28_552;
const ROD: u16 = 28_556;
const DUMMY: u16 = 28_558;
const CARPET: u16 = 5_589;
const EXPERT_DUMMY: u16 = 28_559;
const PROTECTION: u32 = 1;
const BACK: u8 = 3;
/// Between two hits.
const PACE: u64 = 2_000;

fn at(x: u16) -> Position {
    Position::new(1_000 + x, 1_000, 7)
}

/// A row of safe grass: the player at 1, a dummy at 2 and a better one at 0.
/// From 4 on it is not safe.
fn start() -> Game {
    let content = common::content();
    let read = |path: &str| fs::read(content.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("items/appearances.dat")).unwrap();
    types.apply_xml(&read("items/items.xml")).unwrap();
    let tiles: Vec<_> = (0..6)
        .map(|x| {
            let dummy = match x {
                0 => Some(EXPERT_DUMMY),
                2 => Some(DUMMY),
                _ => None,
            };
            let carpet = (x == 2).then_some(CARPET);
            let items = [GRASS]
                .into_iter()
                .chain(carpet)
                .chain(dummy)
                .map(|type_id| RawItem {
                    type_id,
                    details: None,
                });
            RawTile {
                position: at(x),
                flags: if x < 4 { PROTECTION } else { 0 },
                items: items.collect(),
                ..RawTile::default()
            }
        })
        .collect();
    let mut world = World::new(BaseMap::from_tiles(&tiles, &types).unwrap(), types);
    world.number_items_from(1_000);
    let mut game = Game::new(world, at(1));
    let folders = Folders {
        own: common::own_scripts(),
        ported: Some(content),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    let player = game.player;
    game.world.borrow_mut().equip(player, Vec::new());
    assert!(game.engine.login(player, game.now));
    game.live(3_000);
    game
}

fn check(game: &Game, source: &str) {
    let source = format!("local me = Player('Tester')\n{source}");
    game.engine.run_old("test", &source).unwrap();
    game.engine.settle(game.now);
}

/// Puts the weapon in the backpack, first in line, and opens it.
fn carry(game: &mut Game, weapon: u16) {
    check(
        game,
        &format!(
            "local bag = me:getSlotItem(CONST_SLOT_BACKPACK) or me:addItem(2854, 1)
             bag = Container(bag.uid)
             while bag:getSize() > 0 do bag:getItem(0):remove() end
             assert(bag:addItem({weapon}, ItemType({weapon}):getCharges()))
             for skill = SKILL_FIST, SKILL_SHIELD do me:setSkillLevel(skill, 60, 0) end"
        ),
    );
    let bag = {
        let world = game.world.borrow();
        world.worn(game.player, BACK).unwrap().type_id
    };
    game.use_from(Spot::Body(BACK), 0, bag, UseOn::Itself { window: 0 });
}

fn train(game: &mut Game, weapon: u16, x: u16, dummy: u16) {
    let on = UseOn::Thing {
        spot: Spot::Tile(at(x)),
        stack: game.index_of(at(x), dummy),
        type_id: dummy,
    };
    // Things are not used one right after the other.
    game.live(2_000);
    game.events();
    let spot = Spot::Window {
        window: 0,
        index: 0,
    };
    game.use_from(spot, 0, weapon, on);
}

fn charges(game: &Game, weapon: u16, left: u32) {
    check(
        game,
        &format!(
            "local left = me:getItemById({weapon}, true):getAttribute(ITEM_ATTRIBUTE_CHARGES)
             assert(left == {left}, 'charges left: ' .. left)"
        ),
    );
}

/// What the player was told about training; quests also talk.
fn told(game: &Game) -> Vec<String> {
    let mut told = game.told();
    told.retain(|text| !text.contains("questlog"));
    told
}

fn tries_of_all(game: &Game) -> u64 {
    let world = game.world.borrow();
    let player = world.creature(game.player).unwrap().player().unwrap();
    player.skills.iter().map(|skill| skill.tries).sum()
}

#[test]
#[ignore = "needs the content of the server"]
fn each_hit_takes_a_charge_and_trains() {
    let mut game = start();
    carry(&mut game, SWORD);
    charges(&game, SWORD, 500);
    let before = tries_of_all(&game);
    train(&mut game, SWORD, 2, DUMMY);
    assert_eq!(
        told(&game),
        ["You have started training on an exercise dummy."]
    );
    game.live(PACE * 4 + 100);
    charges(&game, SWORD, 495);
    // A charge is worth 7.2 hits.
    assert_eq!(tries_of_all(&game), before + 36);
}

#[test]
#[ignore = "needs the content of the server"]
fn a_dummy_on_a_carpet_can_be_used() {
    let mut game = start();
    carry(&mut game, SWORD);
    // The client takes the carpet for what one points at, as in the guild of
    // the adventurers.
    train(&mut game, SWORD, 2, CARPET);
    game.live(100);
    assert!(game.world.borrow().is_training(game.player));
    charges(&game, SWORD, 499);
}

#[test]
#[ignore = "needs the content of the server"]
fn a_better_dummy_gives_a_tenth_more() {
    let mut game = start();
    carry(&mut game, SWORD);
    let before = tries_of_all(&game);
    train(&mut game, SWORD, 0, EXPERT_DUMMY);
    game.live(PACE * 9 + 100);
    charges(&game, SWORD, 490);
    assert_eq!(tries_of_all(&game), before + 79);
}

#[test]
#[ignore = "needs the content of the server"]
fn who_walks_away_stops() {
    let mut game = start();
    carry(&mut game, ROD);
    train(&mut game, ROD, 2, DUMMY);
    game.live(PACE + 100);
    charges(&game, ROD, 498);
    game.place(at(3));
    game.events();
    game.live(PACE * 3);
    assert_eq!(told(&game), ["You have stopped training."]);
    charges(&game, ROD, 498);
}

#[test]
#[ignore = "needs the content of the server"]
fn using_something_stops_and_starting_again_takes_a_while() {
    let mut game = start();
    carry(&mut game, ROD);
    train(&mut game, ROD, 2, DUMMY);
    game.live(PACE + 100);
    assert!(game.world.borrow().is_training(game.player));
    charges(&game, ROD, 498);
    train(&mut game, ROD, 2, DUMMY);
    assert!(!game.world.borrow().is_training(game.player));
    assert_eq!(
        told(&game),
        ["This exercise dummy can only be used after a 30 seconds cooldown."]
    );
    game.live(PACE * 3);
    // One more hit came while the test waited to use it again.
    charges(&game, ROD, 497);
}

#[test]
#[ignore = "needs the content of the server"]
fn each_kind_of_weapon_trains_its_own_skill() {
    const FIST: u16 = 50_293;
    const BOW: u16 = 28_555;
    const SHIELD: u16 = 44_065;
    // Tries of ten charges.
    for (weapon, tries) in [(FIST, 72), (BOW, 43), (SHIELD, 144)] {
        let mut game = start();
        carry(&mut game, weapon);
        let before = tries_of_all(&game);
        train(&mut game, weapon, 2, DUMMY);
        game.live(PACE * 9 + 100);
        charges(&game, weapon, 490);
        assert_eq!(tries_of_all(&game), before + tries, "{weapon}");
    }
}

#[test]
#[ignore = "needs the content of the server"]
fn the_weapon_is_gone_after_the_last_charge() {
    let mut game = start();
    carry(&mut game, SWORD);
    check(
        &game,
        "me:getItemById(28552, true):setAttribute(ITEM_ATTRIBUTE_CHARGES, 2)",
    );
    train(&mut game, SWORD, 2, DUMMY);
    game.live(PACE * 3);
    assert_eq!(
        told(&game),
        [
            "You have started training on an exercise dummy.",
            "Your training weapon has disappeared."
        ]
    );
    check(
        &game,
        "assert(not me:getItemById(28552, true) and not me:isTraining())",
    );
}

#[test]
#[ignore = "needs the content of the server"]
fn only_a_safe_place_and_a_dummy_will_do() {
    let mut game = start();
    carry(&mut game, ROD);
    game.place(at(4));
    train(&mut game, ROD, 2, DUMMY);
    assert_eq!(told(&game), ["You need to be in a protection zone."]);
    game.live(PACE * 2);
    charges(&game, ROD, 500);
}
