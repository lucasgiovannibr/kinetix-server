// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Kinds of monster, read once from the tables scripts describe them with.

use std::sync::Arc;

use kinetix_core::{Element, Position, Resistances};
use kinetix_data::{items::ItemTypes, raids::Happening};
use kinetix_game::{
    Act, Affliction, Ailment, Allegiance, Area, Attack, Beast, Blow, Boss, BossRank, Calling,
    Creature, CreatureId, Dose, Drop, Ground, Heeds, MonsterKind, Odds, Preference, PreyBonus,
    Race, RaidRefusal, Strike, Voices, Work, most_melee_damage,
};
use mlua::{Table, Value};

use crate::{context::Context, object::Who};

use super::{
    Natives, all,
    combat::{ailment, element, outfit},
    position,
};

/// How often something happens when the script does not say.
const EVERY_MS: u32 = 2000;
/// How long what is not told lasts.
const LASTS_MS: u32 = 10_000;
const FEAR_MS: u32 = 6000;

/// A boss, how much more likely everything is, who fought it and, for each of
/// them, the items with odds of their own and those odds.
type Shares = (Who, f64, Vec<Who>, Vec<Vec<u16>>, Vec<Vec<f64>>);

/// Corners, sizes and whether each one is hastened.
type Grounds = (Vec<[u16; 3]>, Vec<[u16; 2]>, Vec<bool>);

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    // What is wrong with it is returned, one line each; it is kept anyway.
    natives.add("define_monster", |lua, (name, mask): (String, Table)| {
        let context = Context::of(lua)?;
        let mut world = context.world();
        let mut notes = Vec::new();
        let kind = read(&name, &mask, world.item_types(), &mut notes)?;
        world.define_monster(kind);
        Ok(notes)
    })?;
    natives.change(
        "create_monster",
        |world, (name, x, y, z, master, anywhere): (String, u16, u16, u8, Option<Who>, bool)| {
            world
                .create_monster(
                    &name,
                    position((x, y, z)),
                    master.map(|master| master.0),
                    anywhere,
                )
                .map(Who)
        },
    )?;
    // Nothing if it started, or the number Canary gives to why not.
    natives.change("start_raid", |world, name: String| {
        world.start_raid(&name).err().map(|refusal| match refusal {
            RaidRefusal::Unknown => 70,
            RaidRefusal::AlreadyComing => 71,
        })
    })?;
    // Name, whether it is there now, in how many seconds it comes and whether
    // players are told.
    natives.ask("raids", |world, (): ()| {
        let raids = world.raids().map(|news| {
            let seconds = news.starts_in.map(|seconds| seconds.to_string());
            vec![
                news.raid.name.to_string(),
                news.is_running.to_string(),
                seconds.unwrap_or_default(),
                news.raid.is_announced().to_string(),
            ]
        });
        raids.collect::<Vec<_>>()
    })?;
    // Seconds from midnight of unix time to the server save.
    natives.change("set_server_save", |world, seconds: u32| {
        world.set_server_save(seconds.into());
    })?;
    // Name and place of the monsters of a raid.
    natives.ask("raid_monsters", |world, name: String| {
        let raid = world.raids().find(|news| *news.raid.name == *name);
        let steps = raid.map_or(&[][..], |news| &news.raid.steps);
        let mut monsters = Vec::new();
        for step in steps {
            if let Happening::Wave {
                areas,
                monsters: bands,
            } = &step.what
            {
                let Some((from, to)) = areas.first() else {
                    continue;
                };
                let middle = [from.x.midpoint(to.x), from.y.midpoint(to.y), from.z.into()];
                monsters.extend(bands.iter().map(|band| {
                    let place = middle.iter().map(ToString::to_string);
                    std::iter::once(band.name.to_string())
                        .chain(place)
                        .collect::<Vec<_>>()
                }));
            }
        }
        monsters
    })?;
    natives.change("heed_kind", |world, (name, what): (String, String)| {
        Heeds::named(&what).is_some_and(|what| world.heed_kind(&name, what))
    })?;
    natives.change("remove_creature", |world, who: Who| {
        // Players leave through their connection.
        let is_player = world
            .creature(who.0)
            .is_none_or(|creature| creature.player().is_some());
        !is_player && world.remove_creature(who.0).is_some()
    })?;
    natives.ask("is_barren", |world, who: Who| world.is_barren(who.0))?;
    natives.change("set_barren", |world, (who, barren): (Who, bool)| {
        world.set_barren(who.0, barren);
    })?;
    natives.change("set_counted", |world, (who, counted): (Who, bool)| {
        world.set_counted(who.0, counted);
    })?;
    natives.ask("fighters", |world, who: Who| {
        let fighters = world.fighters(who.0).into_iter();
        fighters.map(Who).collect::<Vec<_>>()
    })?;
    // Some items may be more likely for some of the fighters: for each one, a
    // list of types and another of how much. Gives the types each one got.
    natives.change(
        "share_spoils",
        |world, (boss, times, fighters, items, odds): Shares| {
            let own = items.into_iter().zip(odds).map(|(items, odds)| {
                let odds = odds.into_iter().map(|times| times.max(0.0));
                items.into_iter().zip(odds).collect::<Odds>()
            });
            let own: Vec<_> = fighters.iter().map(|who| who.0).zip(own).collect();
            let given = world.share_spoils(boss.0, times.max(0.0), &own);
            let given = fighters.iter().map(|who| {
                let own = given.iter().find(|(it, _)| *it == who.0);
                own.map_or_else(Vec::new, |(_, types)| types.clone())
            });
            given.collect::<Vec<_>>()
        },
    )?;
    // Number in the bestiary, place and seconds of some, after the first ones.
    natives.ask("birthplaces", |world, (after, most): (usize, usize)| {
        let some = world.birthplaces().skip(after).take(most);
        let places = some.map(|(race, at, seconds)| {
            vec![race.into(), at.x.into(), at.y.into(), at.z.into(), seconds]
        });
        places.collect::<Vec<Vec<u32>>>()
    })?;
    // Each part of the map: its corner, width and height, and whether monsters
    // return faster there.
    natives.change(
        "hasten_births",
        |world, (corners, sizes, hastened): Grounds| {
            let parts = corners.into_iter().zip(sizes).zip(hastened);
            let grounds = parts.map(|((corner, [width, height]), hastened)| Ground {
                corner: Position::new(
                    corner[0],
                    corner[1],
                    u8::try_from(corner[2]).unwrap_or(u8::MAX),
                ),
                width,
                height,
                hastened,
            });
            world.hasten_births(grounds.collect())
        },
    )?;
    natives.ask("monster_count", |world, ()| world.monster_count())?;
    natives.ask("monster_key", |world, who: Who| {
        let monster = world.creature(who.0)?.monster()?;
        Some(monster.kind.key.to_string())
    })?;
    // Each thing it may leave: type, chance, least, most, action and text;
    // what comes inside is not told.
    natives.ask("hunted", |world, (who, race): (Who, u16)| {
        world.hunts(who.0).map_or(0, |hunts| hunts.kills(race))
    })?;
    natives.ask("beast_stage", |world, (who, race): (Who, u16)| {
        world.beast_stage(who.0, race)
    })?;
    natives.change(
        "count_kills",
        |world, (who, name, amount): (Who, String, u32)| {
            let kind = world.monster_kind(&name).cloned();
            if let Some(kind) = &kind {
                world.count_kills(who.0, kind, amount);
            }
            kind.is_some()
        },
    )?;
    natives.change(
        "add_charm_points",
        |world, (who, points, echoes): (Who, u32, u32)| {
            world.add_charm_points(who.0, points, echoes);
        },
    )?;
    natives.change("expand_charms", |world, who: Who| {
        world.expand_charms(who.0)
    })?;
    natives.ask("has_charm_expansion", |world, who: Who| {
        world.hunts(who.0).is_some_and(|hunts| hunts.expansion)
    })?;
    // The race a charm of a player works against, and how strong it is, in
    // hundredths of a percent.
    natives.ask("charm_of", |world, (who, charm): (Who, u8)| {
        let mut owned = world
            .hunts(who.0)
            .into_iter()
            .flat_map(|hunts| hunts.owned());
        let (charm, own) = owned.find(|(it, _)| *it as u8 == charm)?;
        Some(vec![u32::from(own.race), charm.strength(own.tier)])
    })?;
    natives.ask("world_name", |world, ()| world.name.to_string())?;
    natives.ask("boosted_names", |world, ()| {
        let today = world.boosted();
        let name = |kind: Option<&std::sync::Arc<MonsterKind>>| kind.map(|it| it.name.to_string());
        vec![name(world.beast(today.beast)), name(world.boss(today.boss))]
    })?;
    natives.ask("boosted", |world, ()| {
        let today = world.boosted();
        vec![today.beast, today.boss]
    })?;
    natives.ask("boss_stage", |world, (who, race): (Who, u16)| {
        world.boss_stage(who.0, race)
    })?;
    // The boss in a place, from 1, and what more it leaves, in a hundred.
    natives.ask("boss_place", |world, (who, place): (Who, usize)| {
        let player = world.creature(who.0).and_then(Creature::player)?;
        let race = *player.boss_places.chosen.get(place.checked_sub(1)?)?;
        Some(vec![race, world.boss_place_bonus(who.0, race)])
    })?;
    natives.ask("prey_bonus", |world, (who, race, kind): (Who, u16, u8)| {
        PreyBonus::numbered(kind).map_or(0, |kind| world.prey_bonus(who.0, race, kind))
    })?;
    natives.ask("prey_cards", |world, who: Who| {
        let player = world.creature(who.0).and_then(Creature::player);
        player.map_or(0, |player| player.preys.cards)
    })?;
    natives.ask("all_preys_open", |world, who: Who| {
        world.is_prey_open(who.0, kinetix_game::PREYS - 1)
    })?;
    natives.change("add_prey_cards", |world, (who, amount): (Who, u32)| {
        world.add_prey_cards(who.0, amount);
    })?;
    natives.change("open_all_preys", |world, who: Who| {
        world.open_all_preys(who.0)
    })?;
    natives.ask("monster_loot", |world, name: String| {
        let kind = world.monster_kind(&name);
        let drops = kind.iter().flat_map(|kind| &kind.loot);
        let rows = drops.map(|drop| {
            vec![
                u32::from(drop.type_id),
                drop.chance,
                drop.count.0.into(),
                drop.count.1.into(),
                drop.action_id.into(),
            ]
        });
        rows.collect::<Vec<_>>()
    })?;
    // Returns what is wrong with it.
    natives.add("add_loot", |lua, (name, loot): (String, Table)| {
        let context = Context::of(lua)?;
        let mut world = context.world();
        let mut notes = Vec::new();
        let loot = read_loot(&loot, world.item_types(), &mut notes)?;
        world.add_loot(&name, loot);
        Ok(notes)
    })?;
    natives.change(
        "set_kind_light",
        |world, (name, level, color): (String, u8, u8)| world.set_kind_light(&name, (level, color)),
    )?;
    natives.change("add_defense", |world, (who, amount): (Who, i32)| {
        world.add_defense(who.0, amount);
    })?;
    natives.ask("defense", |world, who: Who| world.defense(who.0))?;
    natives.change(
        "add_reflection",
        |world, (who, element, percent): (Who, u8, i8)| {
            let element = Element::numbered(element);
            element.is_some_and(|element| {
                world.add_reflection(who.0, element, percent);
                true
            })
        },
    )?;
    natives.change("challenge", |world, (who, by): (Who, Who)| {
        /// ASSUMED(15.40): how long it lasts, as in Canary.
        const TIME_MS: u32 = 8_000;
        world.challenge(who.0, by.0, TIME_MS)
    })?;
    natives.ask("is_challenged", |world, who: Who| {
        world.is_challenged(who.0)
    })?;
    natives.change("settle_here", |world, who: Who| world.settle_here(who.0))?;
    natives.ask("monster_home", |world, who: Who| {
        let monster = world
            .creature(who.0)
            .and_then(kinetix_game::Creature::monster);
        monster.map_or((None, None, None), |monster| {
            let home = monster.home;
            (Some(home.x), Some(home.y), Some(home.z))
        })
    })?;
    natives.ask("summons", |world, who: Who| {
        let ids: Vec<CreatureId> = world.summons(who.0).collect();
        all(ids)
    })?;
    natives.change("set_master", |world, (who, master): (Who, Option<Who>)| {
        world.set_master(who.0, master.map(|master| master.0));
    })?;
    natives.change("set_target", |world, (who, target): (Who, Option<Who>)| {
        world.set_target(who.0, target.map(|target| target.0));
    })?;
    natives.ask("monster_kind", |world, (name, what): (String, String)| {
        let kind = world.monster_kind(&name)?;
        Some(match what.as_str() {
            "name" => Fact::Text(kind.name.to_string()),
            "description" => Fact::Text(kind.description.to_string()),
            "health" => Fact::Number(kind.max_health.into()),
            "experience" => Fact::Number(kind.experience),
            "speed" => Fact::Number(kind.speed.into()),
            "corpse" => Fact::Number(kind.corpse.into()),
            "mana" => Fact::Number(kind.mana.into()),
            "armor" => Fact::Number(kind.armor.into()),
            "defense" => Fact::Number(kind.defense.into()),
            "distance" => Fact::Number(kind.distance.into()),
            "summonable" => Fact::Flag(kind.summonable),
            "convinceable" => Fact::Flag(kind.convinceable),
            "illusionable" => Fact::Flag(kind.illusionable),
            "hostile" => Fact::Flag(kind.hostile),
            "attackable" => Fact::Flag(kind.attackable),
            "pushable" => Fact::Flag(kind.pushable),
            "shy" => Fact::Flag(kind.shy),
            "forgeable" => Fact::Flag(kind.forgeable),
            "look" => Fact::Number(kind.outfit.look.into()),
            "light" => Fact::Number(kind.light.0.into()),
            "light_color" => Fact::Number(kind.light.1.into()),
            _ => return None,
        })
    })
}

enum Fact {
    Text(String),
    Number(u64),
    Flag(bool),
}

impl mlua::IntoLua for Fact {
    fn into_lua(self, lua: &mlua::Lua) -> mlua::Result<Value> {
        match self {
            Self::Text(text) => text.into_lua(lua),
            Self::Number(number) => number.into_lua(lua),
            Self::Flag(flag) => flag.into_lua(lua),
        }
    }
}

/// Values of a table, in the shapes this file needs.
pub trait Fields {
    fn number(&self, name: &str) -> mlua::Result<Option<f64>>;
    fn flag(&self, name: &str) -> mlua::Result<Option<bool>>;

    fn whole(&self, name: &str, usual: u32) -> mlua::Result<u32> {
        let number = self.number(name)?.unwrap_or_else(|| usual.into());
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "negative amounts mean the same as positive ones"
        )]
        let whole = number.abs().round() as u32;
        Ok(whole)
    }

    fn small<T: TryFrom<u32>>(&self, name: &str, usual: u32) -> mlua::Result<T> {
        T::try_from(self.whole(name, usual)?)
            .map_err(|_| mlua::Error::runtime(format!("{name} is too large")))
    }
}

impl Fields for Table {
    fn number(&self, name: &str) -> mlua::Result<Option<f64>> {
        // Some scripts write `false` for none.
        match self.get(name)? {
            Value::Nil | Value::Boolean(false) => Ok(None),
            Value::Integer(value) => Ok(i32::try_from(value).ok().map(f64::from)),
            Value::Number(value) => Ok(Some(value)),
            other => Err(mlua::Error::runtime(format!(
                "{name} is a {}, not a number",
                other.type_name()
            ))),
        }
    }

    fn flag(&self, name: &str) -> mlua::Result<Option<bool>> {
        self.get(name)
    }
}

fn read(
    name: &str,
    mask: &Table,
    types: &ItemTypes,
    notes: &mut Vec<String>,
) -> mlua::Result<MonsterKind> {
    let usual = MonsterKind::default();
    // A variant has the same name as the kind it comes from.
    let usual_name = name.split_once('|').map_or(name, |(_, name)| name);
    let part = |name: &str| mask.get::<Option<Table>>(name);
    let race: Option<String> = mask.get("race")?;
    let race = race.map_or(Some(usual.race), |race| Race::named(&race));
    let mut kind = MonsterKind {
        key: name.into(),
        name: mask
            .get::<Option<String>>("name")?
            .map_or_else(|| usual_name.into(), Into::into),
        description: mask
            .get::<Option<String>>("description")?
            .unwrap_or_default()
            .into(),
        race: race.unwrap_or_else(|| {
            notes.push("its race does not exist".to_owned());
            usual.race
        }),
        max_health: mask.whole("maxHealth", mask.whole("health", 100)?)?.max(1),
        experience: mask.whole("experience", 0)?.into(),
        speed: mask.small("speed", 110)?,
        corpse: mask.small("corpse", 0)?,
        mana: mask.whole("manaCost", 0)?,
        ..usual
    };
    if let Some(look) = part("outfit")? {
        kind.outfit = outfit(&look)?;
    }
    if let Some(boss) = part("bosstiary")?
        && let Some(race) = boss.get::<Option<u16>>("bossRaceId")?
        && race > 0
    {
        let rank = BossRank::numbered(boss.small("bossRace", 0)?).unwrap_or_default();
        kind.boss = Some(Boss { race, rank });
    }
    if let (Some(page), Some(race)) = (part("Bestiary")?, mask.get::<Option<u16>>("raceId")?) {
        let first = page.whole("FirstUnlock", 1)?;
        let second = page.whole("SecondUnlock", first)?;
        kind.beast = Some(Box::new(Beast {
            race,
            group: page.small("race", 0)?,
            class: page
                .get::<Option<String>>("class")?
                .unwrap_or_default()
                .into(),
            steps: [first, second, page.whole("toKill", second)?],
            points: page.small("CharmsPoints", 0)?,
            stars: page.small("Stars", 0)?,
            occurrence: page.small("Occurrence", 0)?,
            places: page
                .get::<Option<String>>("Locations")?
                .unwrap_or_default()
                .into(),
        }));
    }
    if let Some(light) = part("light")? {
        kind.light = (light.small("level", 0)?, light.small("color", 0)?);
    }
    if let Some(change) = part("changeTarget")? {
        kind.retarget_ms = change.whole("interval", 0)?;
        kind.retarget_chance = percent(&change, "chance", 0)?;
    }
    if let Some(weights) = part("strategiesTarget")? {
        kind.preference = Preference {
            nearest: percent(&weights, "nearest", 0)?,
            weakest: percent(&weights, "health", 0)?,
            most_harmful: percent(&weights, "damage", 0)?,
            random: percent(&weights, "random", 0)?,
        };
    }
    if let Some(flags) = part("flags")? {
        read_flags(&mut kind, &flags)?;
        let exclusive = flags.flag("isPreyExclusive")?.unwrap_or(false);
        kind.forgeable = flags.flag("isForgeCreature")?.unwrap_or(true);
        kind.preyable = !exclusive && flags.flag("isPreyable")?.unwrap_or(true);
    }
    let foes: Option<Vec<u8>> = mask.get("enemyFactions")?;
    let foes = foes.unwrap_or_default();
    match Allegiance::new(mask.small("faction", 0)?, &foes) {
        Some(allegiance) => kind.allegiance = allegiance,
        None => notes.push("it takes a side that does not exist".to_owned()),
    }
    if let Some(voices) = part("voices")? {
        kind.voices = self::voices(&voices)?;
    }
    if let Some(loot) = part("loot")? {
        kind.loot = read_loot(&loot, types, notes)?;
    }
    for (name, place) in [
        ("elements", &mut kind.resistances),
        ("reflects", &mut kind.reflects),
        ("heals", &mut kind.heals),
    ] {
        if let Some(rows) = part(name)? {
            read_percents(place, &rows, notes)?;
        }
    }
    if let Some(immunities) = part("immunities")? {
        read_immunities(&mut kind, &immunities, notes)?;
    }
    if let Some(attacks) = part("attacks")? {
        kind.attacks = read_attacks(&attacks, true, notes)?;
    }
    if let Some(defenses) = part("defenses")? {
        kind.armor = defenses.whole("armor", 0)?;
        kind.defense = defenses.whole("defense", 0)?;
        kind.mitigation = defenses.number("mitigation")?.unwrap_or(0.0);
        kind.defenses = read_attacks(&defenses, false, notes)?;
    }
    if let Some(summon) = part("summon")? {
        kind.most_summons = summon.small("maxSummons", 0)?;
        for row in part_of(&summon, "summons")? {
            let row = row?;
            kind.callings.push(Calling {
                name: row.get::<String>("name")?.into(),
                every_ms: row.whole("interval", EVERY_MS)?,
                chance: percent(&row, "chance", 100)?,
                most: row.small("count", kind.most_summons.into())?,
            });
        }
    }
    Ok(kind)
}

/// Reads a part of something for each element.
fn read_percents(
    place: &mut Resistances,
    rows: &Table,
    notes: &mut Vec<String>,
) -> mlua::Result<()> {
    for row in rows.sequence_values::<Table>() {
        let row = row?;
        let number: Option<u8> = row.get("type")?;
        let percent = row.number("percent")?.unwrap_or(0.0).clamp(-100.0, 100.0);
        #[expect(clippy::cast_possible_truncation, reason = "kept in range right above")]
        let percent = percent as i8;
        match number.and_then(Element::numbered) {
            Some(element) => place.set(element, percent),
            None => notes.push("it names a damage that does not exist".to_owned()),
        }
    }
    Ok(())
}

fn part_of(
    table: &Table,
    name: &str,
) -> mlua::Result<impl Iterator<Item = mlua::Result<Table>> + use<>> {
    let part: Option<Table> = table.get(name)?;
    let rows: Vec<mlua::Result<Table>> = part
        .map(|part| part.sequence_values::<Table>().collect())
        .unwrap_or_default();
    Ok(rows.into_iter())
}

pub fn voices(table: &Table) -> mlua::Result<Option<Voices>> {
    let lines: Vec<_> = table
        .sequence_values::<Table>()
        .map(|line| {
            let line = line?;
            let text: String = line.get("text")?;
            Ok((text.into(), line.flag("yell")?.unwrap_or(false)))
        })
        .collect::<mlua::Result<_>>()?;
    Ok((!lines.is_empty()).then_some(Voices {
        every_ms: table.whole("interval", EVERY_MS)?,
        chance: percent(table, "chance", 0)?,
        lines,
    }))
}

fn percent(table: &Table, name: &str, usual: u32) -> mlua::Result<u8> {
    let percent = table.whole(name, usual)?.min(100);
    Ok(u8::try_from(percent).unwrap_or(100))
}

fn read_flags(kind: &mut MonsterKind, flags: &Table) -> mlua::Result<()> {
    let set = |place: &mut bool, name: &str| {
        if let Some(value) = flags.flag(name)? {
            *place = value;
        }
        Ok::<_, mlua::Error>(())
    };
    set(&mut kind.reward_boss, "rewardBoss")?;
    set(&mut kind.summonable, "summonable")?;
    set(&mut kind.attackable, "attackable")?;
    set(&mut kind.hostile, "hostile")?;
    set(&mut kind.convinceable, "convinceable")?;
    set(&mut kind.pushable, "pushable")?;
    set(&mut kind.illusionable, "illusionable")?;
    set(&mut kind.pushes_items, "canPushItems")?;
    set(&mut kind.pushes_creatures, "canPushCreatures")?;
    set(&mut kind.hides_health, "healthHidden")?;
    set(&mut kind.shy, "isBlockable")?;
    set(&mut kind.familiar, "familiar")?;
    // What can be pushed around does not push others.
    kind.pushable &= !kind.pushes_creatures;
    kind.steady = percent(flags, "staticAttackChance", 95)?;
    kind.distance = flags.small::<u8>("targetDistance", 1)?.max(1);
    kind.critical_chance = flags.small::<u16>("critChance", 0)?.saturating_mul(100);
    kind.flees_below = flags.whole("runHealth", 0)?;
    let mut crosses = Resistances::default();
    for (name, element) in [
        ("canWalkOnEnergy", Element::Energy),
        ("canWalkOnFire", Element::Fire),
        ("canWalkOnPoison", Element::Earth),
    ] {
        if flags.flag(name)?.unwrap_or(true) {
            crosses.set(element, 100);
        }
    }
    kind.crosses = crosses;
    Ok(())
}

fn read_immunities(
    kind: &mut MonsterKind,
    immunities: &Table,
    notes: &mut Vec<String>,
) -> mlua::Result<()> {
    for row in immunities.sequence_values::<Table>() {
        let row = row?;
        let name: String = row.get("type")?;
        let (element, ailment) = match name.as_str() {
            "physical" => (Some(Element::Physical), Some(Ailment::Bleeding)),
            "energy" => (Some(Element::Energy), Some(Ailment::Energy)),
            "fire" => (Some(Element::Fire), Some(Ailment::Fire)),
            "poison" | "earth" => (Some(Element::Earth), Some(Ailment::Poison)),
            "drown" => (Some(Element::Drown), Some(Ailment::Drown)),
            "ice" => (Some(Element::Ice), Some(Ailment::Freezing)),
            "holy" => (Some(Element::Holy), Some(Ailment::Dazzled)),
            "death" => (Some(Element::Death), Some(Ailment::Cursed)),
            "lifedrain" => (Some(Element::LifeDrain), None),
            "manadrain" => (Some(Element::ManaDrain), None),
            "paralyze" => (None, Some(Ailment::Paralyze)),
            "outfit" => (None, Some(Ailment::Outfit)),
            "drunk" => (None, Some(Ailment::Drunk)),
            "invisible" | "invisibility" => (None, Some(Ailment::Invisible)),
            "bleed" => (None, Some(Ailment::Bleeding)),
            _ => {
                notes.push(format!("nothing is immune to '{name}'"));
                continue;
            }
        };
        if row.flag("combat")?.unwrap_or(false)
            && let Some(element) = element
        {
            kind.resistances.set(element, 100);
        }
        if row.flag("condition")?.unwrap_or(false)
            && let Some(ailment) = ailment
        {
            kind.immunities.push(ailment);
        }
    }
    Ok(())
}

fn read_loot(loot: &Table, types: &ItemTypes, notes: &mut Vec<String>) -> mlua::Result<Vec<Drop>> {
    let mut drops = Vec::new();
    for row in loot.sequence_values::<Table>() {
        let row = row?;
        let named: Option<String> = row.get("name")?;
        let type_id = match (&named, row.number("id")?) {
            (Some(name), None) => types.find_by_name(name),
            _ => Some(row.small("id", 0)?),
        };
        let Some(type_id) = type_id.filter(|&id| types.get(id).is_some()) else {
            let name = named.unwrap_or_else(|| "an unknown number".to_owned());
            notes.push(format!("it drops what does not exist: {name}"));
            continue;
        };
        let least = row.whole("minCount", 1)?.clamp(1, 100);
        let most = row.whole("maxCount", 1)?.clamp(least, 100);
        let amount = |count: u32| u16::try_from(count).unwrap_or(1);
        let text: Option<String> = row.get("text")?;
        drops.push(Drop {
            type_id,
            chance: row.whole("chance", 0)?,
            count: (amount(least), amount(most)),
            inside: match row.get::<Option<Table>>("child")? {
                Some(child) => read_loot(&child, types, notes)?,
                None => Vec::new(),
            },
            action_id: match row.number("aid")? {
                Some(_) => row.small("aid", 0)?,
                None => row.small("actionId", 0)?,
            },
            unique: row.flag("unique")?.unwrap_or(false),
            text: text.filter(|text| !text.is_empty()).map(Into::into),
        });
    }
    Ok(drops)
}

fn read_attacks(
    rows: &Table,
    attacking: bool,
    notes: &mut Vec<String>,
) -> mlua::Result<Vec<Attack>> {
    let mut attacks = Vec::new();
    for row in rows.sequence_values::<Table>() {
        let row = row?;
        let name: Option<String> = row.get("name")?;
        let Some(name) = name else {
            notes.push("one of its attacks has no name".to_owned());
            continue;
        };
        attacks.push(Attack {
            every_ms: row.whole("interval", EVERY_MS)?.max(1),
            chance: percent(&row, "chance", 100)?,
            range: row.small("range", 0)?,
            act: read_act(&name.to_ascii_lowercase(), &row, attacking, notes)?,
        });
    }
    Ok(attacks)
}

fn amount(row: &Table) -> mlua::Result<(u32, u32)> {
    let least = row.whole("minDamage", 0)?;
    let most = row.whole("maxDamage", 0)?;
    Ok((least.min(most), least.max(most)))
}

fn lasting(row: &Table, usual: u32) -> mlua::Result<Option<u32>> {
    Ok(Some(row.whole("duration", usual)?))
}

fn read_act(
    name: &str,
    row: &Table,
    attacking: bool,
    notes: &mut Vec<String>,
) -> mlua::Result<Act> {
    let mut blow = Blow {
        effect: row.small("effect", 0)?,
        aggressive: attacking,
        ..Blow::default()
    };
    let mut leaves = None;
    match name {
        "melee" => {
            let (skill, attack) = (row.whole("skill", 0)?, row.whole("attack", 0)?);
            blow.amount = Some(if skill > 0 && attack > 0 {
                (0, most_melee_damage(skill, attack))
            } else {
                amount(row)?
            });
            blow.defended = true;
            blow.armored = true;
            blow.origin = kinetix_game::Origin::Melee;
        }
        "combat" => {
            blow.element = element(row.get::<Option<u8>>("type")?.unwrap_or(0))?;
            blow.amount = Some(amount(row)?);
            if blow.element == Element::Healing {
                blow.heals = true;
                blow.aggressive = false;
            }
            blow.armored = blow.element == Element::Physical;
        }
        "speed" => {
            let change = match row.number("speedChange")? {
                Some(change) => change,
                None => row.number("speed")?.unwrap_or(0.0),
            };
            // What it becomes, in parts of what it was.
            let times = 1.0 + change.max(-1000.0) / 1000.0;
            let kind = if change >= 0.0 {
                blow.aggressive = false;
                Ailment::Haste
            } else {
                Ailment::Paralyze
            };
            blow.afflictions.push(Affliction {
                work: Work::Speed {
                    low: (times / 2.0, 40.0),
                    high: (times, 40.0),
                },
                ..Affliction::simple(kind, lasting(row, LASTS_MS)?)
            });
        }
        "outfit" => {
            blow.aggressive = false;
            let look: Option<String> = row.get("outfitMonster")?;
            blow.afflictions.push(Affliction {
                work: Work::Disguise {
                    monster: look.map(Into::into),
                    item: row.small("outfitItem", 0)?,
                },
                ..Affliction::simple(Ailment::Outfit, lasting(row, LASTS_MS)?)
            });
        }
        "invisible" => {
            blow.aggressive = false;
            blow.afflictions.push(Affliction::simple(
                Ailment::Invisible,
                lasting(row, LASTS_MS)?,
            ));
        }
        "drunk" => blow
            .afflictions
            .push(Affliction::simple(Ailment::Drunk, lasting(row, LASTS_MS)?)),
        "fear" | "soulwars fear" => blow
            .afflictions
            .push(Affliction::simple(Ailment::Feared, lasting(row, FEAR_MS)?)),
        "firefield" => leaves = Some(2118),
        "poisonfield" => leaves = Some(2121),
        "energyfield" => leaves = Some(2122),
        "condition" => {
            let kind = ailment(row.get::<Option<u8>>("type")?.unwrap_or(0))?;
            let total = amount(row)?;
            let first = row.whole("startDamage", 0)?;
            blow.afflictions.push(poison(
                kind,
                total,
                if first > total.0 { 0 } else { first },
                row.whole("interval", EVERY_MS)?,
            ));
        }
        // Only something to see. ASSUMED(15.40): the second should make who it
        // hits weaker, as it did long ago, but no source tells by how much.
        "effect" | "strength" => {}
        _ => {
            return Ok(Act::Script {
                name: name.into(),
                amount: amount(row)?,
            });
        }
    }
    if let Some(with) = row.get::<Option<Table>>("condition")? {
        let total = with.whole("totalDamage", 0)?;
        match with.get::<Option<u8>>("type")?.and_then(Ailment::numbered) {
            Some(kind) if total > 0 => blow.afflictions.push(poison(
                kind,
                (total, total),
                0,
                with.whole("interval", EVERY_MS)?,
            )),
            _ => notes.push(format!("the condition of its '{name}' does not exist")),
        }
    }
    aimed(name, row, blow, leaves)
}

/// Puts a blow where the script wants it.
fn aimed(name: &str, row: &Table, blow: Blow, leaves: Option<u16>) -> mlua::Result<Act> {
    let length: u8 = row.small("length", 0)?;
    let radius: u8 = row.small("radius", 0)?;
    let area = if length > 0 {
        Some(Area::wave(length, row.small("spread", 0)?))
    } else if radius > 0 {
        Some(Area::circle(radius))
    } else {
        None
    };
    let strike = Strike {
        blow,
        area: area.map(Arc::new),
        missile: row.small("shootEffect", 0)?,
        leaves,
        only_top: false,
    };
    Ok(if name == "melee" {
        Act::Melee(strike)
    } else if length > 0 {
        Act::Ahead(strike)
    } else if row.flag("target")?.unwrap_or(false)
        // Without an area around it, a blow has nobody else to hit.
        || strike.blow.aggressive && strike.area.is_none()
    {
        Act::AtTarget(strike)
    } else {
        Act::AtSelf(strike)
    })
}

fn poison(kind: Ailment, total: (u32, u32), first: u32, every_ms: u32) -> Affliction {
    Affliction {
        work: Work::Damage {
            dose: Dose::Fading { total, first },
            every_ms,
            delayed: true,
        },
        ..Affliction::simple(kind, None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_blow_without_an_area_is_for_the_target() {
        let lua = mlua::Lua::new();
        let act = |row: &str, attacking| {
            let row = lua.load(row).eval::<Table>().unwrap();
            read_act("combat", &row, attacking, &mut Vec::new()).unwrap()
        };
        let thorn = "{ type = 1, minDamage = -4, maxDamage = -9, range = 3, target = false }";
        assert!(matches!(act(thorn, true), Act::AtTarget(_)));
        let burst = "{ type = 1, minDamage = -4, maxDamage = -9, radius = 3, target = false }";
        assert!(matches!(act(burst, true), Act::AtSelf(_)));
        assert!(matches!(act(thorn, false), Act::AtSelf(_)));
    }
}
