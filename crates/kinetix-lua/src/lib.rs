// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Lua scripting on top of the game world.
//!
//! The engine calls scripts and scripts call the engine back, so the world is
//! never borrowed while Lua runs: each function borrows it, does one thing and
//! lets go. Lua objects hold ids, which may stop matching at any time.
//!
//! `native` is the small set of functions Lua is given; `lua/kinetix.lua` makes
//! the API out of it, and `lua/bridge` the names that Canary's scripts expect.

mod context;
mod engine;
mod native;
mod object;
mod registry;
mod watch;

pub use context::{Audience, SharedWorld};
pub use engine::{Engine, Folders, Report, ScriptError};
