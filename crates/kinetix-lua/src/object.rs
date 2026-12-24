// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_game::{CreatureId, ItemHandle};
use mlua::{
    AnyUserData, FromLua, Function, IntoLua, Lua, MetaMethod, UserData, UserDataFields,
    UserDataMethods, Value,
};

/// What a Lua object refers to: never the thing itself, which may be gone.
#[derive(Clone, Copy, Debug)]
pub enum Target {
    Creature(CreatureId),
    Item(ItemHandle),
}

impl Target {
    fn is(self, other: Self) -> bool {
        match (self, other) {
            (Self::Creature(one), Self::Creature(other)) => one == other,
            (Self::Item(one), Self::Item(other)) => one.number() == other.number(),
            _ => false,
        }
    }
}

/// A Lua object. Each class is a type of its own because Lua finds methods by
/// type; what they are is up to the scripts in `lua/`.
struct Object<const CLASS: u8>(Target);

pub const PLAYER: u8 = 0;
pub const ITEM: u8 = 1;
/// How many classes there are; see `lua/bridge/things.lua` for the others.
pub const CLASSES: u8 = 8;

/// Where the function that finds a member of a class is kept.
pub fn finder(class: u8) -> String {
    format!("kinetix.class.{class}")
}

impl<const CLASS: u8> UserData for Object<CLASS> {
    fn add_fields<F: UserDataFields<Self>>(fields: &mut F) {
        fields.add_meta_field_with("__index", |lua| {
            lua.named_registry_value::<Function>(&finder(CLASS))
        });
    }

    fn add_methods<M: UserDataMethods<Self>>(methods: &mut M) {
        methods.add_meta_function(MetaMethod::Eq, |_, (one, other): (Value, Value)| {
            let one = read(&one);
            Ok(one
                .zip(read(&other))
                .is_some_and(|((_, one), (_, other))| one.is(other)))
        });
    }
}

/// Class and target of a value, if it is one of our objects.
pub fn read(value: &Value) -> Option<(u8, Target)> {
    fn of<const CLASS: u8>(object: &AnyUserData) -> Option<(u8, Target)> {
        Some((CLASS, object.borrow::<Object<CLASS>>().ok()?.0))
    }
    let object = value.as_userdata()?;
    of::<0>(object)
        .or_else(|| of::<1>(object))
        .or_else(|| of::<2>(object))
        .or_else(|| of::<3>(object))
        .or_else(|| of::<4>(object))
        .or_else(|| of::<5>(object))
        .or_else(|| of::<6>(object))
        .or_else(|| of::<7>(object))
}

pub fn make(lua: &Lua, class: u8, target: Target) -> mlua::Result<Value> {
    let object = match class {
        0 => lua.create_userdata(Object::<0>(target)),
        1 => lua.create_userdata(Object::<1>(target)),
        2 => lua.create_userdata(Object::<2>(target)),
        3 => lua.create_userdata(Object::<3>(target)),
        4 => lua.create_userdata(Object::<4>(target)),
        5 => lua.create_userdata(Object::<5>(target)),
        6 => lua.create_userdata(Object::<6>(target)),
        7 => lua.create_userdata(Object::<7>(target)),
        _ => Err(mlua::Error::runtime("there is no such class")),
    };
    object.map(Value::UserData)
}

/// A creature given to a function by a script.
#[derive(Clone, Copy)]
pub struct Who(pub CreatureId);

/// An item given to a function by a script.
#[derive(Clone, Copy)]
pub struct Thing(pub ItemHandle);

fn expected(value: &Value, to: &str) -> mlua::Error {
    mlua::Error::FromLuaConversionError {
        from: value.type_name(),
        to: to.to_owned(),
        message: None,
    }
}

impl FromLua for Who {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match read(&value) {
            Some((_, Target::Creature(id))) => Ok(Self(id)),
            _ => Err(expected(&value, "creature")),
        }
    }
}

impl FromLua for Thing {
    fn from_lua(value: Value, _: &Lua) -> mlua::Result<Self> {
        match read(&value) {
            Some((_, Target::Item(item))) => Ok(Self(item)),
            _ => Err(expected(&value, "item")),
        }
    }
}

impl IntoLua for Who {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        make(lua, PLAYER, Target::Creature(self.0))
    }
}

impl IntoLua for Thing {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        make(lua, ITEM, Target::Item(self.0))
    }
}
