// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Blows, conditions and spells. Scripts describe them once and use them many
//! times, so that casting does not read tables again.

use std::sync::Arc;

use kinetix_core::{Element, Outfit, Position, Resistances};
use kinetix_game::{
    Affliction, Ailment, Aim, Area, Blow, Creature, Dose, GameEvent, Heeds, Hurt, Origin,
    SpellRules, Strength, Strike, Work,
};
use mlua::{FromLua, Lua, Table, UserData, Value};

use crate::{context::Context, object::Who};

use super::{Natives, position};

/// Something of the engine that scripts only hold.
#[derive(Clone)]
pub struct Held<T>(pub T);

impl<T: 'static> UserData for Held<T> {}

impl<T: Clone + 'static> FromLua for Held<T> {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        value
            .as_userdata()
            .and_then(|held| held.borrow::<Self>().ok().map(|held| held.clone()))
            .ok_or_else(|| mlua::Error::runtime("this is not what is expected here"))
    }
}

pub fn element(number: u8) -> mlua::Result<Element> {
    Element::numbered(number).ok_or_else(|| mlua::Error::runtime("there is no such damage"))
}

pub fn ailment(number: u8) -> mlua::Result<Ailment> {
    Ailment::numbered(number).ok_or_else(|| mlua::Error::runtime("there is no such condition"))
}

/// How something looks, with the names scripts give to each part.
pub fn outfit(table: &Table) -> mlua::Result<Outfit> {
    let part = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<u8>>(name)?.unwrap_or(0));
    let whole = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<u16>>(name)?.unwrap_or(0));
    Ok(Outfit {
        look: whole("lookType")?,
        item: whole("lookTypeEx")?,
        colors: [
            part("lookHead")?,
            part("lookBody")?,
            part("lookLegs")?,
            part("lookFeet")?,
        ],
        addons: part("lookAddons")?,
        mount: whole("lookMount")?,
        mount_colors: [
            part("lookMountHead")?,
            part("lookMountBody")?,
            part("lookMountLegs")?,
            part("lookMountFeet")?,
        ],
    })
}

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.add("area", |_, (straight, diagonal): (Tiles, Tiles)| {
        Ok(Held(Arc::new(Area::new(straight.0, diagonal.0))))
    })?;
    natives.add("affliction", |_, table: Table| {
        Ok(Held(affliction(&table)?))
    })?;
    natives.add("strike", |_, table: Table| {
        Ok(Held(Forged {
            strike: Arc::new(strike(&table)?),
            tells: table.get::<Option<bool>>("tells")?.unwrap_or(false),
        }))
    })?;
    natives.add("hit", hit)?;
    natives.add("spell_rules", |_, table: Table| Ok(Held(rules(&table)?)))?;
    natives.change("may_cast", |world, (who, rules): (Who, Rules)| {
        world.may_cast(who.0, &rules.0)
    })?;
    natives.change(
        "may_cast_at",
        |world, (who, rules, x, y, z): (Who, Rules, u16, u16, u8)| {
            world.may_cast_at(who.0, &rules.0, position((x, y, z)))
        },
    )?;
    natives.change("pay_cast", |world, (who, rules): (Who, Rules)| {
        world.pay_cast(who.0, &rules.0);
    })?;
    natives.change("chant", |world, (who, text): (Who, String)| {
        if let Some(position) = world.creature(who.0).map(Creature::position) {
            world.announce(GameEvent::Chanted {
                id: who.0,
                position,
                text: text.into(),
            });
        }
    })?;
    natives.change("may_find", |world, (who, target): (Who, Who)| {
        world.may_find(who.0, target.0)
    })?;
    // What the configuration of the server says that scripts also ask for.
    natives.add("world_setting", |lua, name: String| {
        let context = Context::of(lua)?;
        let world = context.world();
        let rates = &world.rates;
        let first = rates.experience.first().map_or(1.0, |&(_, rate)| rate);
        let number = match name.as_str() {
            "SERVER_NAME" => return Ok(Value::String(lua.create_string(world.name.as_ref())?)),
            // By level, which scripts ask for each player in another way.
            "RATE_EXPERIENCE" => first,
            "RATE_SKILL" => rates.skill,
            "RATE_MAGIC" => rates.magic,
            "RATE_LOOT" => rates.loot,
            _ => return Ok(Value::Nil),
        };
        Ok(Value::Number(number))
    })?;
    natives.ask("realm", |world, ()| {
        use kinetix_game::Realm;
        // As the configuration of Canary calls them.
        match world.realm {
            Realm::Open => "open-pvp",
            Realm::Optional => "optional-pvp",
            Realm::RetroOpen => "retro-open-pvp",
            Realm::Hardcore => "hardcore-pvp",
            Realm::RetroHardcore => "retro-hardcore-pvp",
        }
    })?;
    natives.ask("may_harm", |world, (who, target): (Who, Who)| {
        world.may_harm(who.0, target.0).is_ok()
    })?;
    natives.change("script_weapon", |world, type_id: u16| {
        world.scripted_weapons.insert(type_id);
    })?;
    // The skill a player attacks with, the attack of the weapon and how much
    // of it is of an element.
    natives.ask("weapon_facts", |world, who: Who| {
        let facts = world.weapon_facts(who.0);
        (
            facts.skill,
            facts.attack,
            facts.element.map(|(element, _)| element as u8),
            facts.element.map(|(_, attack)| attack),
        )
    })?;
    natives.ask("damage_of_weapon", |world, who: Who| {
        world.weapon_damage(who.0).1
    })?;
    natives.change("wear_charge", |world, who: Who| world.wear_charge(who.0))?;
    natives.change("note_supply", |world, (who, type_id): (Who, u16)| {
        world.note_supply(who.0, type_id);
    })?;
    add_conditions(natives)?;
    add_hurting(natives)
}

type Rules = Held<SpellRules>;

fn add_conditions(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change(
        "afflict",
        |world, (who, what, by): (Who, Held<Affliction>, Option<Who>)| {
            world.afflict(who.0, &what.0, by.map(|by| by.0))
        },
    )?;
    natives.ask(
        "condition",
        |world, (who, kind, slot, variant): (Who, u8, Option<i8>, Option<u32>)| {
            let creature = world.creature(who.0)?;
            let found = creature
                .conditions()
                .iter()
                .filter(|it| {
                    it.kind as u8 == kind
                        && slot.is_none_or(|slot| it.slot == slot)
                        && variant.is_none_or(|variant| it.variant == variant)
                })
                .max_by_key(|it| it.ends_at)?;
            let left = (found.ends_at != u64::MAX).then(|| world.time_left(found));
            Some(vec![
                Some(u64::from(found.variant)),
                Some(u64::from(found.is_buff)),
                left,
            ])
        },
    )?;
    natives.change(
        "end_condition",
        |world, (who, kind, slot, variant): (Who, u8, Option<i8>, Option<u32>)| {
            world.end_conditions(who.0, |it| {
                it.kind as u8 == kind
                    && slot.is_none_or(|slot| it.slot == slot)
                    && variant.is_none_or(|variant| it.variant == variant)
            })
        },
    )
}

fn add_hurting(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.change("heed", |world, (who, what, wanted): (Who, String, bool)| {
        if let Some(what) = Heeds::named(&what) {
            world.heed(who.0, what, wanted);
        }
    })?;
    natives.change(
        "heal",
        |world, (who, amount, by): (Who, u32, Option<Who>)| {
            world.heal(who.0, amount, by.map(|by| by.0), Origin::Script);
        },
    )?;
    natives.change(
        "give_mana",
        |world, (who, amount, by): (Who, u32, Option<Who>)| {
            world.give_mana(who.0, amount, by.map(|by| by.0));
        },
    )?;
    // Damage nothing protects from.
    natives.change(
        "hurt",
        |world, (who, kind, amount, by): (Who, u8, u32, Option<Who>)| {
            let parts: Hurt = [(element(kind)?, amount), Default::default()];
            world.go_on_hurting(
                who.0,
                parts,
                by.map(|by| by.0),
                kinetix_game::Mark::default(),
            );
            mlua::Result::Ok(())
        },
    )
}

/// Tiles relative to a center: x and y, one after the other.
struct Tiles(Vec<(i8, i8)>);

impl FromLua for Tiles {
    fn from_lua(value: Value, lua: &Lua) -> mlua::Result<Self> {
        let numbers = Option::<Vec<i8>>::from_lua(value, lua)?.unwrap_or_default();
        Ok(Self(
            numbers.as_chunks().0.iter().map(|&[x, y]| (x, y)).collect(),
        ))
    }
}

#[derive(Clone)]
struct Forged {
    strike: Arc<Strike>,
    /// Whether the script wants to know what was reached.
    tells: bool,
}

type Hit = (
    Option<Who>,
    Held<Forged>,
    Option<Who>,
    Option<u16>,
    Option<u16>,
    Option<u8>,
    Option<u32>,
    Option<u32>,
    Option<u8>,
    Option<u32>,
    Option<u32>,
    Option<u16>,
    Option<bool>,
);

/// Carries out a strike on a creature or a tile, with these amounts.
fn hit(
    lua: &Lua,
    (by, forged, target, x, y, z, least, most, kind, second_least, second_most, spell, rune): Hit,
) -> mlua::Result<(Option<Table>, Option<Vec<Who>>)> {
    let aim = match (target, x.zip(y).zip(z)) {
        (Some(target), _) => Aim::Creature(target.0),
        (None, Some(((x, y), z))) => Aim::Tile(position((x, y, z))),
        _ => return Err(mlua::Error::runtime("there is nothing to hit")),
    };
    let ordered = |least: u32, most: u32| (least.min(most), least.max(most));
    let Forged { strike, tells } = forged.0;
    let mut strike = Strike::clone(&strike);
    strike.blow.spell = spell.unwrap_or(0);
    strike.blow.rune = rune.unwrap_or(false);
    if let (Some(least), Some(most)) = (least, most) {
        strike.blow.amount = Some(ordered(least, most));
    }
    if let (Some(kind), Some(least), Some(most)) = (kind, second_least, second_most) {
        strike.blow.second = Some((element(kind)?, ordered(least, most)));
    }
    let context = Context::of(lua)?;
    let struck = context.world().strike(by.map(|by| by.0), aim, &strike);
    context.settle(lua);
    if !tells {
        return Ok((None, None));
    }
    let tiles = lua.create_table()?;
    for tile in struck.tiles {
        tiles.raw_push(coordinates(lua, tile)?)?;
    }
    let creatures = struck.creatures.into_iter().map(Who).collect();
    Ok((Some(tiles), Some(creatures)))
}

fn coordinates(lua: &Lua, position: Position) -> mlua::Result<Table> {
    let table = lua.create_table()?;
    table.raw_set("x", position.x)?;
    table.raw_set("y", position.y)?;
    table.raw_set("z", position.z)?;
    Ok(table)
}

fn strike(table: &Table) -> mlua::Result<Strike> {
    let flag = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<bool>>(name)?.unwrap_or(false));
    let number = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<u16>>(name)?.unwrap_or(0));
    let afflictions: Option<Vec<Held<Affliction>>> = table.get("afflictions")?;
    let cures: Option<Vec<u8>> = table.get("cures")?;
    let area: Option<Held<Arc<Area>>> = table.get("area")?;
    Ok(Strike {
        blow: Blow {
            element: element(table.get::<Option<u8>>("element")?.unwrap_or(0))?,
            amount: None,
            second: None,
            heals: flag("heals")?,
            defended: flag("defended")?,
            armored: flag("armored")?,
            natural: flag("natural")?,
            spell: 0,
            rune: false,
            effect: number("effect")?,
            afflictions: afflictions
                .unwrap_or_default()
                .into_iter()
                .map(|held| held.0)
                .collect(),
            cures: cures
                .unwrap_or_default()
                .into_iter()
                .map(ailment)
                .collect::<mlua::Result<_>>()?,
            origin: table
                .get::<Option<u8>>("origin")?
                .map_or(Origin::Spell, Origin::numbered),
            aggressive: table.get::<Option<bool>>("aggressive")?.unwrap_or(true),
        },
        area: area.map(|area| area.0),
        missile: number("missile")?,
        leaves: Some(number("leaves")?).filter(|&item| item != 0),
        only_top: flag("only_top")?,
    })
}

fn affliction(table: &Table) -> mlua::Result<Affliction> {
    let kind = ailment(table.get("kind")?)?;
    let every_ms = table.get::<Option<u32>>("every")?.unwrap_or(2000);
    let delayed = table.get::<Option<bool>>("delayed")?.unwrap_or(false);
    let damage = |dose| Work::Damage {
        dose,
        every_ms,
        delayed,
    };
    let work = if let Some(rounds) = table.get::<Option<Vec<u32>>>("rounds")? {
        damage(Dose::Rounds(rounds))
    } else if let Some((least, most)) = pair::<u32>(table, "total")? {
        damage(Dose::Fading {
            total: (least.min(most), least.max(most)),
            first: table.get::<Option<u32>>("first")?.unwrap_or(0),
        })
    } else if let Some(speed) = table.get::<Option<Vec<f64>>>("speed")? {
        let part = |index: usize| speed.get(index).copied().unwrap_or(0.0);
        Work::Speed {
            low: (part(0), part(1)),
            high: (part(2), part(3)),
        }
    } else if let Some(look) = table.get::<Option<Table>>("outfit")? {
        Work::Outfit(outfit(&look)?)
    } else if let Some((level, color)) = pair::<u8>(table, "light")? {
        Work::Light { level, color }
    } else if let Some(given) = table.get::<Option<Vec<u32>>>("regeneration")? {
        let part = |index: usize| given.get(index).copied().unwrap_or(0);
        Work::Regeneration {
            health: (part(0), part(1)),
            mana: (part(2), part(3)),
        }
    } else if let Some(whole) = table.get::<Option<u32>>("shield")? {
        Work::Shield(whole)
    } else if let Some(changes) = table.get::<Option<Table>>("strength")? {
        Work::Strength(Box::new(strength(&changes)?))
    } else {
        Work::Nothing
    };
    Ok(Affliction {
        kind,
        slot: table.get::<Option<i8>>("slot")?.unwrap_or(0),
        variant: table.get::<Option<u32>>("variant")?.unwrap_or(0),
        lasts_ms: table.get("lasts")?,
        work,
        is_buff: table.get::<Option<bool>>("buff")?.unwrap_or(false),
    })
}

fn pair<T: FromLua + Copy>(table: &Table, name: &str) -> mlua::Result<Option<(T, T)>> {
    let values: Option<Vec<T>> = table.get(name)?;
    Ok(values.and_then(|values| Some((*values.first()?, *values.get(1)?))))
}

fn strength(table: &Table) -> mlua::Result<Strength> {
    let plain = Strength::default();
    let mut strength = plain.clone();
    let percent = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<u16>>(name)?.unwrap_or(100));
    for (index, (extra, hundredths)) in strength
        .skills
        .iter_mut()
        .zip(&mut strength.skills_percent)
        .enumerate()
    {
        *extra = table
            .get::<Option<i16>>(format!("skill{index}"))?
            .unwrap_or(0);
        *hundredths = percent(&format!("skill{index}_percent"))?;
    }
    strength.magic = table.get::<Option<i16>>("magic")?.unwrap_or(0);
    strength.magic_percent = percent("magic_percent")?;
    strength.max_health = table.get::<Option<i32>>("max_health")?.unwrap_or(0);
    strength.max_health_percent = percent("max_health_percent")?;
    strength.max_mana = table.get::<Option<i32>>("max_mana")?.unwrap_or(0);
    strength.max_mana_percent = percent("max_mana_percent")?;
    strength.dealt_percent = percent("dealt_percent")?;
    strength.received_percent = percent("received_percent")?;
    strength.heals_percent = percent("heals_percent")?;
    strength.healed_percent = percent("healed_percent")?;
    for (name, part) in [
        ("critical_chance", &mut strength.edge.critical_chance),
        ("critical_damage", &mut strength.edge.critical_damage),
        ("life_leech", &mut strength.edge.life_leech),
        ("mana_leech", &mut strength.edge.mana_leech),
    ] {
        *part = table.get::<Option<u16>>(name)?.unwrap_or(0);
    }
    if let Some(protections) = table.get::<Option<Table>>("resistances")? {
        strength.resistances = resistances(&protections)?;
    }
    if let Some(amplified) = table.get::<Option<Table>>("amplified")? {
        strength.amplified = resistances(&amplified)?;
    }
    let charm_chance = table.get::<Option<u16>>("charm_chance")?;
    strength.charm_chance = charm_chance.unwrap_or(0).min(100) * 100;
    Ok(strength)
}

/// Percentages by the number of each element.
pub fn resistances(table: &Table) -> mlua::Result<Resistances> {
    let mut resistances = Resistances::default();
    for pair in table.pairs::<u8, f64>() {
        let (kind, percent) = pair?;
        #[expect(clippy::cast_possible_truncation, reason = "kept in range right here")]
        let percent = percent.clamp(-100.0, 100.0) as i8;
        resistances.set(element(kind)?, percent);
    }
    Ok(resistances)
}

fn rules(table: &Table) -> mlua::Result<SpellRules> {
    let flag = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<bool>>(name)?.unwrap_or(false));
    let number = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<u32>>(name)?.unwrap_or(0));
    let small = |name: &str| Ok::<_, mlua::Error>(table.get::<Option<u8>>(name)?.unwrap_or(0));
    let group = |kind: &str, time: &str| Ok::<_, mlua::Error>((small(kind)?, number(time)?));
    Ok(SpellRules {
        number: table.get::<Option<u16>>("number")?.unwrap_or(0),
        level: number("level")?,
        magic_level: table.get::<Option<u16>>("magic_level")?.unwrap_or(0),
        mana: number("mana")?,
        mana_percent: small("mana_percent")?,
        soul: small("soul")?,
        cooldown: number("cooldown")?,
        groups: [
            group("group", "group_cooldown")?,
            group("second_group", "second_cooldown")?,
        ],
        premium: flag("premium")?,
        aggressive: flag("aggressive")?,
        needs_weapon: flag("needs_weapon")?,
        needs_target: flag("needs_target")?,
        range: small("range")?,
        needs_free_tile: flag("needs_free_tile")?,
        needs_open_tile: flag("needs_open_tile")?,
    })
}
