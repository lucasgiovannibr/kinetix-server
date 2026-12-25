// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Stops scripts that never end, which would freeze the game for everyone.
//!
//! A clock on another thread could not reach into Lua, so Lua itself looks at
//! the time every few thousand instructions.

use std::{
    cell::Cell,
    time::{Duration, Instant},
};

use mlua::{HookTriggers, Lua, Table, VmState};

use crate::context::Context;

/// How long scripts may run without giving the game back. Common ones take far
/// less than a millisecond.
const LONGEST: Duration = Duration::from_secs(3);
/// How many instructions of Lua pass between two looks at the clock.
const STRIDE: u32 = 10_000;
/// A script that did less than this is not in a loop: the computer is slow.
const FEWEST_LOOKS: u32 = 10;
/// Whoever called a stopped script may go on this many times. Beyond that all
/// that is running is lost, as something only catches the error to try again.
const PARDONS: u32 = 3;

pub struct Watch {
    longest: Cell<Duration>,
    /// When what is running began. `None` while nothing is.
    since: Cell<Option<Instant>>,
    looks: Cell<u32>,
    stopped: Cell<u32>,
}

impl Default for Watch {
    fn default() -> Self {
        Self {
            longest: Cell::new(LONGEST),
            since: Cell::default(),
            looks: Cell::default(),
            stopped: Cell::default(),
        }
    }
}

impl Watch {
    pub fn set_longest(&self, longest: Duration) {
        self.longest.set(longest);
    }

    /// Begins to count anew, as when the next of several scripts is run.
    pub fn restart(&self) {
        self.since.set(Some(Instant::now()));
        self.looks.set(0);
        self.stopped.set(0);
    }

    /// Runs something that may run scripts. What it calls in turn shares its
    /// time.
    pub fn over<R>(&self, run: impl FnOnce() -> R) -> R {
        if self.since.get().is_some() {
            return run();
        }
        self.restart();
        let result = run();
        self.since.set(None);
        self.stopped.set(0);
        result
    }

    /// Whether what is running must stop.
    pub fn is_over(&self) -> bool {
        let Some(since) = self.since.get() else {
            return false;
        };
        self.looks.set(self.looks.get().saturating_add(1));
        if self.is_lost() {
            return true;
        }
        if self.looks.get() < FEWEST_LOOKS || since.elapsed() < self.longest.get() {
            return false;
        }
        let stopped = self.stopped.get() + 1;
        self.restart();
        self.stopped.set(stopped);
        true
    }

    /// Whether nothing of what is running may go on.
    pub fn is_lost(&self) -> bool {
        self.stopped.get() > PARDONS
    }
}

/// The functions about it that scripts are run with.
pub fn functions(lua: &Lua, natives: &Table) -> mlua::Result<()> {
    // Each file and each listener has its own time, unless one runs another.
    let next = |lua: &Lua, ()| {
        let context = Context::of(lua)?;
        if context.depth() <= 1 {
            context.watch.restart();
        }
        Ok(())
    };
    natives.set("next_script", lua.create_function(next)?)?;
    let is_lost = |lua: &Lua, ()| Ok(Context::of(lua)?.watch.is_lost());
    natives.set("is_lost", lua.create_function(is_lost)?)
}

/// Has scripts looked at while they run.
pub fn install(lua: &Lua) -> mlua::Result<()> {
    // Code LuaJIT turned into machine code cannot be stopped. Scripts here are
    // short and mostly call the server, so they hardly gain from it: 0 to 8 %
    // in a test with every monster and spell.
    lua.load("jit.off() jit.flush()").exec()?;
    let triggers = HookTriggers::new().every_nth_instruction(STRIDE);
    lua.set_global_hook(triggers, move |lua, place| {
        if !Context::of(lua)?.watch.is_over() {
            return Ok(VmState::Continue);
        }
        let line = place.current_line().unwrap_or_default();
        let source = place.source();
        let file = source.short_src.as_deref().unwrap_or("a script");
        Err(mlua::Error::runtime(format!(
            "{file}:{line}: stopped, as it seems to never end"
        )))
    })
}
