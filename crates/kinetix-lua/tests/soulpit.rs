// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The soulpit on the real map, from the core to the mastery. Needs the folder
//! of Canary, as `datapack.rs` does.
#![allow(clippy::unwrap_used, clippy::panic)]

mod common;

use std::{env, fs, fs::File, path::PathBuf};

use common::Game;
use kinetix_core::{Position, Spot};
use kinetix_data::{items::ItemTypes, map::BaseMap};
use kinetix_game::{Act, Ailment, Aim, Attack, Blow, CreatureId, Strike, UseOn, World};
use kinetix_lua::Folders;

const START: Position = Position::new(32_375, 31_158, 8);
const OBELISK: Position = Position::new(32_375, 31_157, 8);
const RAT: u16 = 21;

fn start() -> Game {
    let canary = PathBuf::from(env::var_os("KINETIX_CANARY").unwrap());
    let read = |path: &str| fs::read(canary.join(path)).unwrap();
    let mut types = ItemTypes::from_appearances(&read("data/items/appearances.dat")).unwrap();
    types.apply_xml(&read("data/items/items.xml")).unwrap();
    let map = File::open(canary.join("data-otservbr-global/world/otservbr.otbm")).unwrap();
    let mut world = World::new(BaseMap::load(map, &types).unwrap(), types);
    world.number_items_from(1_000);
    let game = Game::new(world, START);
    let folders = Folders {
        kinetix: common::own_scripts(),
        canary: Some(canary),
        festivals: false,
    };
    game.engine.load(&folders).unwrap();
    game.engine.startup(game.now);
    game.world.borrow_mut().equip(game.player, Vec::new());
    assert!(game.engine.login(game.player, game.now));
    game.world.borrow_mut().set_health(game.player, 100);
    game
}

fn is_in_pit(at: Position) -> bool {
    at.z == 8 && (32_362..=32_390).contains(&at.x) && (31_132..=31_153).contains(&at.y)
}

impl Game {
    /// Runs a script written for Canary.
    fn old(&self, source: &str) {
        self.engine.run_old("test", source).unwrap();
        self.engine.settle(self.now);
    }

    fn souls(&self) -> Vec<(CreatureId, u8)> {
        let world = self.world.borrow();
        let tiles = (32_362..=32_390)
            .flat_map(|x| (31_132..=31_153).map(move |y| Position::new(x, y, START.z)));
        let near = tiles.flat_map(|at| world.creatures_at(at));
        let alive = |id| world.creature(id).is_some_and(|it| it.health() > 0);
        near.filter(|&id| world.is_soul(id) && alive(id))
            .map(|id| (id, world.forge_stacks(id)))
            .collect()
    }

    fn stacks(&self) -> Vec<u8> {
        let mut stacks: Vec<_> = self.souls().into_iter().map(|it| it.1).collect();
        stacks.sort_unstable();
        stacks
    }

    fn kill(&self, id: CreatureId) {
        let blow = Blow {
            amount: Some((9_000_000, 9_000_000)),
            aggressive: true,
            ..Blow::default()
        };
        let strike = Strike {
            blow,
            ..Strike::default()
        };
        let lives = |world: &World| world.creature(id).is_some_and(|it| it.health() > 0);
        let mut world = self.world.borrow_mut();
        // A hit may be avoided.
        while lives(&world) {
            world.strike(Some(self.player), Aim::Creature(id), &strike);
        }
    }

    fn monster(&self, name: &str, at: Position) -> CreatureId {
        let mut world = self.world.borrow_mut();
        world.create_monster(name, at, None, true).unwrap()
    }

    /// Defeats all of a wave.
    fn clear(&mut self) {
        for (id, _) in self.souls() {
            self.kill(id);
        }
        self.engine.settle(self.now);
    }

    fn stay_alive(&self) {
        self.world.borrow_mut().set_health(self.player, 100);
    }

    /// Lets the next wave come.
    fn next_wave(&mut self) {
        for _ in 0..13 {
            self.stay_alive();
            self.live(500);
        }
    }

    /// Uses a core on the obelisk, from the floor beside it.
    fn offer(&mut self, name: &str) {
        self.old(&format!(
            r#"Game.createItem("{name}", 1, Position({}, {}, {}))"#,
            START.x, START.y, START.z
        ));
        let id = self.id_of(name);
        let onto = self.onto(OBELISK);
        self.use_at(START, id, onto);
    }

    /// The topmost thing of a tile.
    fn onto(&self, at: Position) -> UseOn {
        let type_id = *self.types_at(at).last().unwrap();
        UseOn::Thing {
            spot: Spot::Tile(at),
            stack: self.index_of(at, type_id),
            type_id,
        }
    }

    fn id_of(&self, name: &str) -> u16 {
        let world = self.world.borrow();
        world.item_types().find_by_name(name).unwrap()
    }

    fn mastered(&self, race: u16) -> bool {
        self.world.borrow().has_animus(self.player, race)
    }
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_fight_goes_from_the_core_to_the_mastery() {
    let mut game = start();
    game.old(
        r#"
        local callback = EventCallback("Test")
        function callback.monsterOnDropLoot(monster)
            Player("Tester"):sendTextMessage(MESSAGE_EVENT_ADVANCE, monster:getName() .. " left something")
        end
        callback:register()
    "#,
    );
    game.offer("rat soul core");
    assert!(is_in_pit(game.position()), "{:?}", game.told());
    let core = game.id_of("rat soul core");
    assert!(!game.types_at(START).contains(&core), "it was used up");
    assert!(game.types_at(OBELISK).contains(&47_379));
    let waves: [&[u8]; 4] = [
        &[1; 7],
        &[1, 1, 1, 1, 5, 5, 5],
        &[1, 1, 1, 1, 1, 15, 15],
        &[1, 1, 1, 5, 5, 5, 40],
    ];
    for wave in waves {
        assert!(game.souls().is_empty());
        game.next_wave();
        assert_eq!(game.stacks(), wave);
        // The next one waits for all of this one.
        game.next_wave();
        assert_eq!(game.stacks(), wave);
        assert!(!game.mastered(RAT));
        game.events();
        game.clear();
        let told = game.told().join("\n");
        assert!(!told.contains("left something"), "{told}");
    }
    let rat = game.monster("Rat", START);
    game.kill(rat);
    game.engine.settle(game.now);
    assert!(game.told().join("\n").contains("Rat left something"));
    game.live(1_500);
    assert!(game.mastered(RAT));
    let told = game.told().join("\n");
    assert!(told.contains("unlocked its animus mastery"), "{told}");
    assert!(!is_in_pit(game.position()));
    assert!(game.types_at(OBELISK).contains(&47_367));
    // Only the one outside counted.
    let world = game.world.borrow();
    assert_eq!(world.hunts(game.player).unwrap().kills(RAT), 1);
}

#[test]
#[ignore = "needs the folder of Canary"]
fn a_fight_ends_by_itself() {
    let mut game = start();
    // The time is over.
    game.offer("rat soul core");
    game.next_wave();
    for _ in 0..1_300 {
        game.stay_alive();
        game.live(500);
    }
    assert!(!is_in_pit(game.position()));
    assert!(game.souls().is_empty() && !game.mastered(RAT));
    // Everybody left.
    game.place(START);
    game.offer("rat soul core");
    game.next_wave();
    assert_eq!(game.souls().len(), 7);
    game.place(START);
    game.live(2_500);
    assert!(game.souls().is_empty() && !game.mastered(RAT));
    assert!(game.types_at(OBELISK).contains(&47_367));
    // Whoever comes in afterwards wins nothing from the fight before.
    game.place(Position::new(32_375, 31_151, 8));
    game.next_wave();
    assert!(!game.mastered(RAT));
}

#[test]
#[ignore = "needs the folder of Canary"]
fn scripts_give_and_take_masteries() {
    let game = start();
    game.old(
        r#"
        local player = Player("Tester")
        assert(player:addAnimusMastery("Rat") and player:hasAnimusMastery("rat"))
        assert(not player:addAnimusMastery("Rat"), "only once")
        assert(not player:addAnimusMastery("Nobody At All"))
        assert(player:removeAnimusMastery("Rat") and not player:hasAnimusMastery("Rat"))
        assert(SoulPit.canOpenWindow(player))
        assert(not SoulPit.startSoloFight(player, "Nobody At All"))
    "#,
    );
}

/// Uses a thing of the floor on a core beside it. Gives the difficulty of what
/// came of it, or 99 for an ominous core.
fn changed(game: &mut Game, what: u16, core: u16) -> i32 {
    let aside = Position::new(START.x, START.y + 1, START.z);
    let (x, y, z) = (START.x, START.y, START.z);
    game.old(&format!(
        r#"
        local player = Player("Tester")
        local bag = player:getSlotItem(CONST_SLOT_BACKPACK)
        if bag then bag:remove() end
        player:addItem(2854, 1)
        Game.createItem({what}, 1, Position({x}, {y}, {z}))
        Game.createItem({core}, 1, Position({x}, {}, {z}))
    "#,
        aside.y
    ));
    let onto = game.onto(aside);
    game.use_at(START, what, onto);
    let left = [
        game.types_at(START).contains(&what),
        game.types_at(aside).contains(&core),
    ];
    assert_eq!(left, [false, false], "both are used up");
    game.old(
        r#"
        local items = Player("Tester"):getSlotItem(CONST_SLOT_BACKPACK):getItems(true)
        assert(#items == 1 and items[1]:getCount() == 1, "one for both")
        local id = items[1]:getId()
        local kind = MonsterType((items[1]:getName():gsub(" soul core$", "")))
        assert(kind or id == 49163, items[1]:getName())
        local stars = id == 49163 and 99 or kind:BestiaryStars()
        Player("Tester"):sendTextMessage(MESSAGE_EVENT_ADVANCE, "stars: " .. stars)
    "#,
    );
    let told = game.told();
    let stars = told.iter().find_map(|text| text.strip_prefix("stars: "));
    stars.unwrap().parse().unwrap()
}

#[test]
#[ignore = "needs the folder of Canary"]
fn each_change_gives_one_core_of_the_right_difficulty() {
    const PRISM: u16 = 49_164;
    const EXALTED: u16 = 37_110;
    // One of three horses with the same name.
    const HORSE: u16 = 48_962;
    let mut game = start();
    let (rat, demon) = (game.id_of("rat soul core"), game.id_of("demon soul core"));
    let mut ominous = 0;
    for _ in 0..30 {
        assert!((0..=5).contains(&changed(&mut game, rat, demon)));
        for (what, core, stars) in [
            (PRISM, rat, 2),
            (PRISM, HORSE, 2),
            (EXALTED, demon, 3),
            (EXALTED, rat, 0),
        ] {
            let found = changed(&mut game, what, core);
            if what == PRISM && found == 99 {
                ominous += 1;
            } else {
                assert_eq!(found, stars, "{what} on {core}");
            }
        }
    }
    assert!(ominous < 12, "{ominous} are too many");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn only_fiendish_ones_leave_cores() {
    const TIMES: u32 = 400;
    let game = start();
    let demon = game.id_of("demon soul core");
    // Whoever is too tired gets nothing.
    game.old("Player('Tester'):setStamina(2520)");
    let count = |fiendish: bool| {
        let (mut own, mut others, mut prisms) = (0, 0, 0);
        for _ in 0..TIMES {
            let id = game.monster("Demon", Position::new(START.x, START.y + 2, START.z));
            let at = game.world.borrow().creature(id).unwrap().position();
            assert!(!fiendish || game.world.borrow_mut().make_fiendish(id));
            game.kill(id);
            game.engine.settle(game.now);
            game.events();
            game.old(&format!(
                r#"
                local tile, found = Tile(Position({}, {}, {})), {{}}
                for _, item in ipairs(tile:getItems()) do
                    if item:isContainer() then
                        for _, inside in ipairs(item:getItems(true)) do
                            if inside:getName():find("soul") then
                                found[#found + 1] = inside:getId()
                            end
                        end
                        item:remove()
                    end
                end
                Player("Tester"):sendTextMessage(MESSAGE_EVENT_ADVANCE, "left: " .. table.concat(found, " "))
            "#,
                at.x, at.y, at.z
            ));
            for id in game
                .told()
                .iter()
                .find_map(|it| it.strip_prefix("left: "))
                .unwrap()
                .split_whitespace()
            {
                match id.parse::<u16>().unwrap() {
                    49_164 => prisms += 1,
                    id if id == demon => own += 1,
                    _ => others += 1,
                }
            }
        }
        (own, others, prisms)
    };
    assert_eq!(count(false), (0, 0, 0));
    let (own, others, prisms) = count(true);
    // About 68, 12 and 16.
    assert!((38..=98).contains(&own), "{own}");
    assert!((1..=30).contains(&others), "{others}");
    assert!((3..=36).contains(&prisms), "{prisms}");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn an_oppressing_one_binds_frightens_and_weakens() {
    let mut game = start();
    game.place(Position::new(32_375, 31_145, 8));
    // Those near it are frightened and those farther are bound.
    let near = game.monster("Rat", Position::new(32_376, 31_145, 8));
    let far = game.monster("Rat", Position::new(32_375, 31_149, 8));
    for id in [near, far] {
        game.world.borrow_mut().embrace(id, 40, None);
        for name in ["soulpit oppression", "soulpit powerless"] {
            let attack = Attack {
                every_ms: 2_000,
                chance: 100,
                range: 0,
                act: Act::Script {
                    name: name.into(),
                    amount: (0, 0),
                },
            };
            game.world.borrow_mut().teach_attack(id, attack);
        }
    }
    // They stay where they are.
    game.old(
        r#"
        for _, monster in ipairs(SoulPit.zone:getMonsters()) do
            monster:changeSpeed(-monster:getSpeed())
        end
    "#,
    );
    let wanted = [
        Ailment::Rooted,
        Ailment::Feared,
        Ailment::IntenseHex,
        Ailment::Powerless,
    ];
    let mut seen = [false; 4];
    for _ in 0..80 {
        game.stay_alive();
        game.live(250);
        for (kind, seen) in wanted.iter().zip(&mut seen) {
            *seen |= game.world.borrow().has_condition(game.player, *kind);
        }
    }
    assert_eq!(seen, [true; 4], "{wanted:?}");
}

#[test]
#[ignore = "needs the folder of Canary"]
fn masteries_of_the_old_server_are_known_on_arrival() {
    let mut game = start();
    game.run(
        r#"world.players()[1]:set_data("soulpit.brought", { "rat", "dragon lord", "nobody at all" })"#,
    );
    assert!(!game.mastered(RAT));
    // Coming back inside the pit leads out of it.
    game.place(Position::new(32_375, 31_145, 8));
    assert!(game.engine.login(game.player, game.now));
    game.wait(3_000);
    assert!(game.mastered(RAT));
    assert_eq!(game.world.borrow().animus_count(game.player), 2);
    assert!(!is_in_pit(game.position()));
    game.run(r#"assert(world.players()[1]:data("soulpit.brought") == nil)"#);
}
