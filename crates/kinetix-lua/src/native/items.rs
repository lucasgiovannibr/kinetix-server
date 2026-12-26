// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::HashMap;

use kinetix_core::{Attribute, Attributes, ItemPlace};
use kinetix_data::{
    gear::{Ammunition, Arm, FightSkill, Gear},
    items::{Extra, Layer, Role},
};
use kinetix_game::{ItemHandle, ItemRef, Place, RuneNeeds, World};
use mlua::{IntoLua, Lua, Value};

use crate::{
    context::Context,
    object::{Thing, Who},
};

use super::{Natives, outcome, position, things};

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.add("item", |lua, (item, what): (Thing, String)| {
        let context = Context::of(lua)?;
        let world = context.world();
        describe(lua, &world, item.0, &what)
    })?;
    natives.ask("item_number", |_, item: Thing| item.0.number())?;
    natives.ask("item_position", |world, item: Thing| {
        let position = world.position_of(item.0);
        position.map_or((None, None, None), |at| {
            (Some(at.x), Some(at.y), Some(at.z))
        })
    })?;
    // What it is directly in: "tile", "player" or an item. Nothing for one
    // that is gone or was only created.
    natives.add("item_parent", |lua, item: Thing| {
        let context = Context::of(lua)?;
        let world = context.world();
        Ok(match world.place_of(item.0) {
            Some(Place::Ground(_)) => ("tile".into_lua(lua)?, Value::Nil),
            Some(Place::Body(id, slot)) => (Who(id).into_lua(lua)?, slot.into_lua(lua)?),
            Some(Place::Inside(container)) => {
                let holder = world.holder_of(container).map(Thing);
                (holder.into_lua(lua)?, Value::Nil)
            }
            Some(Place::Locker(_) | Place::Nowhere) | None => (Value::Nil, Value::Nil),
        })
    })?;
    natives.ask("item_carrier", |world, item: Thing| {
        world.carrier_of(item.0).map(Who)
    })?;
    natives.ask("item_contents", |world, item: Thing| {
        let contents = world.item_of(item.0)?.contents()?;
        Some(things(world.inside(contents)))
    })?;
    // A box of the depot, from 1 to 20, or the inbox.
    natives.ask("depot", |world, (who, number): (Who, Option<u8>)| {
        let number = number.unwrap_or(ItemPlace::INBOX);
        world.depot_item(who.0, number).map(Thing)
    })?;
    natives.ask(
        "stashed",
        |world, (who, type_id): (Who, Option<u16>)| match type_id {
            Some(type_id) => u64::from(world.stashed(who.0, type_id)),
            None => world
                .stash(who.0)
                .map(|(_, amount)| u64::from(amount))
                .sum(),
        },
    )?;
    natives.change("stash", |world, (who, type_id, amount): (Who, u16, u32)| {
        world.add_stashed(who.0, type_id, amount)
    })?;
    natives.change(
        "take_stashed",
        |world, (who, type_id, amount): (Who, u16, u32)| world.take_stashed(who.0, type_id, amount),
    )?;
    natives.change("open_stash", |world, (who, anywhere): (Who, bool)| {
        outcome(world.open_stash(who.0, anywhere))
    })?;
    natives.change("create", |world, (type_id, count): (u16, u16)| {
        world.create_item(type_id, count).map(Thing)
    })?;
    natives.change("copy", |world, item: Thing| {
        world.copy_item(item.0).map(Thing)
    })?;
    natives.change(
        "become",
        |world, (item, type_id, count): (Thing, u16, Option<u16>)| {
            outcome(world.become_type(item.0, type_id, count))
        },
    )?;
    natives.change("remove", |world, (item, count): (Thing, Option<u16>)| {
        outcome(world.remove_item(item.0, count))
    })?;
    natives.change(
        "lay_down",
        |world, (item, x, y, z): (Thing, u16, u16, u8)| {
            outcome(world.lay_down(position((x, y, z)), item.0))
        },
    )?;
    natives.change("put_inside", |world, (item, into): (Thing, Thing)| {
        let contents = world.item_of(into.0).and_then(kinetix_game::Item::contents);
        match contents {
            Some(contents) => outcome(world.put_inside(contents, item.0)),
            None => (false, Some("that is not a container".to_owned())),
        }
    })?;
    natives.change("hand_over", |world, (item, who): (Thing, Who)| {
        outcome(world.hand_over(who.0, item.0))
    })?;
    add_attributes(natives)?;
    add_types(natives)
}

fn add_attributes(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.add("attribute", |lua, (item, name): (Thing, String)| {
        let context = Context::of(lua)?;
        let world = context.world();
        let attributes = world
            .item_of(item.0)
            .and_then(kinetix_game::Item::attributes);
        match attributes.and_then(|attributes| attributes.get(&name)) {
            None => Ok(Value::Nil),
            Some(Attribute::Flag(flag)) => Ok(Value::Boolean(*flag)),
            Some(Attribute::Number(number)) => number.into_lua(lua),
            Some(Attribute::Real(number)) => Ok(Value::Number(*number)),
            Some(Attribute::Text(text)) => text.as_ref().into_lua(lua),
        }
    })?;
    natives.add(
        "set_attribute",
        |lua, (item, name, value): (Thing, String, Value)| {
            /// Longest name; the database keeps them with the item.
            const LONGEST: usize = 64;
            if name.is_empty() || name.len() > LONGEST {
                return Err(mlua::Error::runtime("a name needs 1 to 64 letters"));
            }
            let value = match value {
                Value::Nil => None,
                Value::Boolean(flag) => Some(Attribute::Flag(flag)),
                Value::Integer(number) => Some(Attribute::Number(number)),
                Value::Number(number) if number.is_finite() => Some(Attribute::Real(number)),
                Value::String(text) => Some(Attribute::Text(text.to_str()?.as_ref().into())),
                _ => return Err(mlua::Error::runtime("an item cannot keep that")),
            };
            // Scripts find items by these, so nothing else may be in them.
            let is_mark = [Attributes::ACTION_ID, Attributes::UNIQUE_ID].contains(&name.as_str());
            let is_valid = match &value {
                None => true,
                Some(Attribute::Number(number)) => u16::try_from(*number).is_ok(),
                Some(_) => false,
            };
            if is_mark && !is_valid {
                return Err(mlua::Error::runtime("a mark goes from 0 to 65535"));
            }
            let value = value.filter(|value| !is_mark || *value != Attribute::Number(0));
            let context = Context::of(lua)?;
            let done = context.world().set_attribute(item.0, &name, value);
            context.settle(lua);
            Ok(done)
        },
    )
}

fn add_types(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("describe_item", |world, (item, distance): (Thing, u16)| {
        let item = ItemRef::Own(world.item_of(item.0)?);
        Some(world.describe_item(&item, distance))
    })?;
    natives.ask(
        "describe_creature",
        |world, (who, viewer): (Who, Option<Who>)| {
            world.describe_creature(viewer.unwrap_or(who).0, who.0)
        },
    )?;
    natives.change("set_lasting", |world, (item, seconds): (Thing, u32)| {
        world.set_lasting(item.0, seconds);
    })?;
    // Who made a magic wall, for whom it stops.
    natives.change("sign_wall", |world, (item, who): (Thing, Who)| {
        world.sign_wall(item.0, who.0);
    })?;
    natives.change("stop_fading", |world, item: Thing| {
        world.stop_fading(item.0);
    })?;
    natives.change("resume_fading", |world, item: Thing| {
        world.resume_fading(item.0);
    })?;
    natives.ask("corpse_owner", |world, item: Thing| {
        world.corpse_owner(item.0)
    })?;
    // The container a player has open in a window.
    natives.ask("window", |world, (who, window): (Who, u8)| {
        world.shown_item(who.0, window).map(Thing)
    })?;
    // What a rune asks of who uses it, for the text of looking at it.
    natives.change(
        "note_rune",
        |world, (type_id, level, magic_level, who): (u16, u32, u16, String)| {
            let who = who.into();
            world.note_rune(
                type_id,
                RuneNeeds {
                    level,
                    magic_level,
                    who,
                },
            );
        },
    )?;
    natives.ask("type_named", |world, name: String| {
        world.item_types().find_by_name(&name)
    })?;
    natives.ask("types_ending", |world, end: String| {
        let types = world.item_types();
        let ends = |&id: &u16| types.name(id).ends_with(&end);
        (0..=u16::MAX).filter(ends).collect::<Vec<_>>()
    })?;
    natives.ask("types_with_role", |world, name: String| {
        let types = world.item_types();
        let has_role = |&id: &u16| types.get(id).is_some_and(|kind| role(kind.role) == name);
        (0..=u16::MAX).filter(has_role).collect::<Vec<_>>()
    })?;
    // How well one trains with each dummy, by type.
    natives.ask("dummies", |world, ()| {
        world.item_types().dummies().collect::<HashMap<_, _>>()
    })?;
    // One fact about a type; nothing for a type that does not exist.
    natives.add("type", |lua, (type_id, what): (u16, String)| {
        let context = Context::of(lua)?;
        let world = context.world();
        let types = world.item_types();
        let Some(kind) = types.get(type_id) else {
            return Ok(Value::Nil);
        };
        match what.as_str() {
            "exists" => true.into_lua(lua),
            "name" => types.name(type_id).into_lua(lua),
            "plural" => types.plural(type_id).into_lua(lua),
            "charges" => types.charges(type_id).into_lua(lua),
            // Nothing for the many that stay as they are.
            "worn_form" | "kept_form" => {
                let form = match what.as_str() {
                    "worn_form" => types.worn_form(type_id),
                    _ => types.kept_form(type_id),
                };
                (form != type_id).then_some(form).into_lua(lua)
            }
            "article" => types.article(type_id).into_lua(lua),
            "weight" => kind.weight.into_lua(lua),
            "stackable" => kind.stackable().into_lua(lua),
            "container" => kind.is_container().into_lua(lua),
            "fluid" => (kind.extra == Extra::Fluid).into_lua(lua),
            "charged" => (kind.extra == Extra::Charges).into_lua(lua),
            "category" => kind.category.into_lua(lua),
            "classification" => kind.classification.into_lua(lua),
            "imbuements" => types
                .notes(type_id)
                .map_or(0, |it| it.imbuements)
                .into_lua(lua),
            "source" => types.notes(type_id).map_or(0, |it| it.fluid).into_lua(lua),
            "destroyed" => types.notes(type_id).map(|it| it.destroyed).into_lua(lua),
            "description" => types
                .notes(type_id)
                .map_or("", |it| &it.description)
                .into_lua(lua),
            "readable" => types.paper(type_id).is_some().into_lua(lua),
            "writable" => types
                .paper(type_id)
                .is_some_and(|it| it.writable)
                .into_lua(lua),
            "arm" | "ammunition" | "attack" | "defense" | "extra_defense" | "armor"
            | "hit_chance" | "range" | "level" => {
                gear_fact(types.gear(type_id), &what).into_lua(lua)
            }
            "capacity" => kind.capacity.into_lua(lua),
            // Files forget to say that the ground stays where it is.
            "movable" => (!kind.fixed && kind.layer != Layer::Ground).into_lua(lua),
            "takeable" => kind.takeable.into_lua(lua),
            "blocks" => kind.blocks.into_lua(lua),
            "blocks_sight" => kind.blocks_sight.into_lua(lua),
            "avoided" => kind.avoided.into_lua(lua),
            "floor_change" => kind.floor_change.is_some().into_lua(lua),
            "raised" => kind.raised.into_lua(lua),
            "aimed" => kind.aimed.into_lua(lua),
            "quiver" => kind.quiver.into_lua(lua),
            "layer" => layer(kind.layer).into_lua(lua),
            "role" => role(kind.role).into_lua(lua),
            "decay" => types
                .decay(type_id)
                .map(|decay| decay.seconds)
                .into_lua(lua),
            "decays_into" => types
                .decay(type_id)
                .and_then(|decay| decay.into)
                .into_lua(lua),
            _ => Err(mlua::Error::runtime(format!(
                "nothing is known as '{what}' about a type"
            ))),
        }
    })
}

/// Numbers as scripts know them; nothing for what is not gear.
fn gear_fact(gear: Option<&Gear>, what: &str) -> Option<i32> {
    let gear = gear?;
    Some(match what {
        "arm" => match gear.arm {
            Arm::None => 0,
            Arm::Melee(FightSkill::Sword) => 1,
            Arm::Melee(FightSkill::Club) => 2,
            Arm::Melee(FightSkill::Axe) => 3,
            Arm::Melee(_) => 9,
            // Canary counts spellbooks as shields.
            Arm::Shield | Arm::Spellbook => 4,
            Arm::Launcher(_) => 5,
            Arm::Wand => 6,
            Arm::Ammunition(_) => 7,
            Arm::Thrown => 8,
        },
        "ammunition" => match gear.arm {
            Arm::Launcher(kind) | Arm::Ammunition(kind) => match kind {
                Ammunition::Bolt => 1,
                Ammunition::Arrow => 2,
            },
            _ => 0,
        },
        "attack" => gear.attack.into(),
        "defense" => gear.defense.into(),
        "extra_defense" => gear.extra_defense.into(),
        "armor" => gear.armor.into(),
        "hit_chance" => gear.hit_chance.into(),
        "range" => gear.range.into(),
        "level" => gear.level.into(),
        _ => return None,
    })
}

fn layer(layer: Layer) -> &'static str {
    match layer {
        Layer::Ground => "ground",
        Layer::Border => "border",
        Layer::Bottom => "bottom",
        Layer::Top => "top",
        Layer::Loose => "loose",
    }
}

fn role(role: Role) -> &'static str {
    match role {
        Role::None => "none",
        Role::Bed => "bed",
        Role::Carpet => "carpet",
        Role::Corpse => "corpse",
        Role::Depot => "depot",
        Role::Door => "door",
        Role::Dummy => "dummy",
        Role::Field => "field",
        Role::Key => "key",
        Role::Ladder => "ladder",
        Role::Mailbox => "mailbox",
        Role::RewardChest => "reward_chest",
        Role::Rune => "rune",
        Role::Teleport => "teleport",
        Role::Trash => "trash",
    }
}

fn describe(lua: &Lua, world: &World, handle: ItemHandle, what: &str) -> mlua::Result<Value> {
    let Some(item) = world.item_of(handle) else {
        return Ok(Value::Nil);
    };
    let marks = ItemRef::Own(item).marks();
    match what {
        "type" => item.type_id().into_lua(lua),
        "count" => item.count().into_lua(lua),
        "action_id" => marks.action_id.into_lua(lua),
        "unique_id" => marks.unique_id.into_lua(lua),
        "weight" => world.weight_of(handle).into_lua(lua),
        "contains" => item.contents().is_some().into_lua(lua),
        "size" => {
            let inside = item.contents().and_then(|id| world.container(id));
            inside.map(|inside| inside.items().len()).into_lua(lua)
        }
        "capacity" => {
            let inside = item.contents().and_then(|id| world.container(id));
            inside.map(kinetix_game::Container::capacity).into_lua(lua)
        }
        "free_places" => item
            .contents()
            .map(|id| world.free_inside(id))
            .into_lua(lua),
        _ => Err(mlua::Error::runtime(format!(
            "nothing is known as '{what}' about an item"
        ))),
    }
}
