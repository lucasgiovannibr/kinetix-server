// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::{
    path::{Path, PathBuf},
    rc::Rc,
    time::Duration,
};

use kinetix_game::{CreatureId, Reply};
use mlua::{Function, IntoLuaMulti, Lua, Table};
use thiserror::Error;

use crate::{
    context::{Audience, Context, SharedWorld},
    native,
    object::Who,
    watch,
};

#[derive(Debug, Error)]
#[error("script error: {0}")]
pub struct ScriptError(#[from] mlua::Error);

/// Where scripts are read from.
#[derive(Clone, Debug)]
pub struct Folders {
    /// Scripts written for this server.
    pub own: PathBuf,
    /// The folder with what came from Canary, which runs through the bridge.
    pub ported: Option<PathBuf>,
    /// Whether the events of the year in that folder take place.
    pub festivals: bool,
}

/// How loading went.
#[derive(Clone, Debug, Default)]
pub struct Report {
    pub files: u32,
    /// Files that could not be run, with the reason.
    pub broken: Vec<String>,
    /// Script functions that can run.
    pub ready: u32,
    /// Script functions that need something the server does not have yet,
    /// which are not called.
    pub waiting: Vec<String>,
    /// What they need and how many need it, most needed first.
    pub missing: Vec<(String, u32)>,
    /// What scripts want to hear about that nothing tells yet, and how many
    /// times they ask for it.
    pub unheard: Vec<(String, u32)>,
}

/// Runs the scripts of one world.
pub struct Engine {
    lua: Lua,
    context: Rc<Context>,
    kinetix: Table,
}

const KINETIX: &str = include_str!("lua/kinetix.lua");
const CHECK: &str = include_str!("lua/check.lua");
/// In the order they run; each receives what the first one returned.
const BRIDGE: [(&str, &str); 40] = [
    ("constants", include_str!("lua/bridge/constants.lua")),
    ("settings", include_str!("lua/bridge/settings.lua")),
    ("names", include_str!("lua/bridge/names.lua")),
    ("messages", include_str!("lua/bridge/messages.lua")),
    ("classes", include_str!("lua/bridge/classes.lua")),
    ("things", include_str!("lua/bridge/things.lua")),
    ("places", include_str!("lua/bridge/places.lua")),
    ("combat", include_str!("lua/bridge/combat.lua")),
    ("spells", include_str!("lua/bridge/spells.lua")),
    ("life", include_str!("lua/bridge/life.lua")),
    ("powers", include_str!("lua/bridge/powers.lua")),
    ("wardrobe", include_str!("lua/bridge/wardrobe.lua")),
    ("monsters", include_str!("lua/bridge/monsters.lua")),
    ("forge", include_str!("lua/bridge/forge.lua")),
    ("money", include_str!("lua/bridge/money.lua")),
    ("parties", include_str!("lua/bridge/parties.lua")),
    ("guilds", include_str!("lua/bridge/guilds.lua")),
    ("guild_bank", include_str!("lua/bridge/guild_bank.lua")),
    ("houses", include_str!("lua/bridge/houses.lua")),
    ("npcs", include_str!("lua/bridge/npcs.lua")),
    ("achievements", include_str!("lua/bridge/achievements.lua")),
    ("events", include_str!("lua/bridge/events.lua")),
    ("zones", include_str!("lua/bridge/zones.lua")),
    ("signals", include_str!("lua/bridge/signals.lua")),
    ("bosses", include_str!("lua/bridge/bosses.lua")),
    ("records", include_str!("lua/bridge/records.lua")),
    ("festivals", include_str!("lua/bridge/festivals.lua")),
    ("hazard", include_str!("lua/bridge/hazard.lua")),
    ("soulpit", include_str!("lua/bridge/soulpit.lua")),
    ("taints", include_str!("lua/bridge/taints.lua")),
    ("echoes", include_str!("lua/bridge/echoes.lua")),
    (
        "hireling_goods",
        include_str!("lua/bridge/hireling_goods.lua"),
    ),
    ("hirelings", include_str!("lua/bridge/hirelings.lua")),
    ("boards", include_str!("lua/bridge/boards.lua")),
    ("purchases", include_str!("lua/bridge/purchases.lua")),
    ("arrival", include_str!("lua/bridge/arrival.lua")),
    ("staff", include_str!("lua/bridge/staff.lua")),
    ("quests", include_str!("lua/bridge/quests.lua")),
    ("storages", include_str!("lua/bridge/storages.lua")),
    ("loading", include_str!("lua/bridge/loading.lua")),
];

impl Engine {
    /// # Errors
    /// Fails if the Lua state cannot be prepared.
    pub fn new(world: SharedWorld, audience: Rc<dyn Audience>) -> Result<Self, ScriptError> {
        let lua = Lua::new();
        let context = Rc::new(Context::new(world, audience));
        lua.set_app_data(Rc::clone(&context));
        watch::install(&lua)?;
        let native = native::table(&lua)?;
        watch::functions(&lua, &native)?;
        let check: Table = lua.load(CHECK).set_name("@check").call(())?;
        let kinetix: Table = lua
            .load(KINETIX)
            .set_name("@kinetix")
            .call((native, check))?;
        context.set_runner(kinetix.get("run")?, kinetix.get("events")?);
        Ok(Self {
            lua,
            context,
            kinetix,
        })
    }

    /// Changes how long scripts may run without giving the game back.
    pub fn limit_scripts(&self, longest: Duration) {
        self.context.watch.set_longest(longest);
    }

    /// Runs all scripts, those of this server first, so that they are the ones
    /// to answer where both do.
    ///
    /// # Errors
    /// Fails if a folder cannot be read. A script with an error is only
    /// reported.
    pub fn load(&self, folders: &Folders) -> Result<Report, ScriptError> {
        let unheard = self.context.watch.over(|| self.load_files(folders))?;
        let report: Table = self.kinetix.get::<Function>("finish")?.call(())?;
        self.context.tidy();
        self.context.settle(&self.lua);
        // What loading left behind is no longer needed.
        self.lua.gc_collect()?;
        Ok(Report {
            files: report.get("files")?,
            broken: report.get("broken")?,
            ready: report.get("ready")?,
            waiting: report.get("waiting")?,
            missing: report
                .get::<Vec<Table>>("missing")?
                .into_iter()
                .map(|row| Ok((row.get(1)?, row.get(2)?)))
                .collect::<mlua::Result<_>>()?,
            unheard,
        })
    }

    /// Runs the files and tells what they want to hear about in vain.
    fn load_files(&self, folders: &Folders) -> Result<Vec<(String, u32)>, ScriptError> {
        // Scripts name files from their folder, so where that is has to be told
        // from what is inside it.
        let text = |path: &Path| {
            let path = std::path::absolute(path).unwrap_or_else(|_| path.to_owned());
            path.to_string_lossy().replace('\\', "/")
        };
        let load: Function = self.kinetix.get("load")?;
        load.call::<()>(text(&folders.own))?;
        let mut unheard = Vec::new();
        if let Some(ported) = &folders.ported {
            let parts = self.lua.create_table()?;
            for (name, source) in BRIDGE {
                let part = self.lua.load(source).set_name(format!("@bridge/{name}"));
                let part: mlua::Value = part.call((self.kinetix.clone(), parts.clone()))?;
                parts.set(name, part)?;
            }
            let load: Function = parts.get("loading")?;
            load.call::<()>((text(ported), folders.festivals))?;
            let ignored: Table = parts.get("ignored")?;
            for pair in ignored.pairs::<String, u32>() {
                unheard.push(pair?);
            }
            unheard.sort_by(|one, other| (other.1, &one.0).cmp(&(one.1, &other.0)));
        }
        Ok(unheard)
    }

    /// Tells the players and the scripts what happened. It must follow every
    /// change made outside of scripts.
    pub fn settle(&self, now: u64) {
        self.context.now.set(now);
        self.context.settle(&self.lua);
    }

    /// Time of the next pending timer.
    #[must_use]
    pub fn next_timer_at(&self) -> Option<u64> {
        self.context.next_timer_at()
    }

    /// Runs the timers that are due.
    pub fn run_timers(&self, now: u64) {
        self.context.now.set(now);
        while let Some(timer) = self.context.take_due_timer() {
            self.fire("timer", timer);
        }
    }

    /// Lets scripts take something a player said as a command. True if one
    /// did, and no one else should hear it.
    #[must_use]
    pub fn say(&self, id: CreatureId, text: &str, now: u64) -> bool {
        self.context.now.set(now);
        let (word, rest) = text.split_once(' ').unwrap_or((text, ""));
        let command = self.context.registry.borrow().command(word);
        let Some(command) = command else {
            return self.fire("say", (Who(id), text)) == Some(true);
        };
        let rank = {
            let world = self.context.world();
            let player = world.creature(id).and_then(kinetix_game::Creature::player);
            player.map_or(0, |player| player.rank)
        };
        // To others the command does not even exist.
        if rank < command.rank {
            return false;
        }
        if !self.context.is_waiting(command.number) {
            let arguments = (Who(id), word, rest.trim());
            self.context.call(&self.lua, command.number, arguments);
            self.context.settle(&self.lua);
        }
        true
    }

    /// Gives scripts a message of a client that nothing else understands. True
    /// if one did.
    #[must_use]
    pub fn receive(&self, id: CreatureId, opcode: u8, rest: &[u8], now: u64) -> bool {
        self.context.now.set(now);
        let Ok(rest) = self.lua.create_string(rest) else {
            return false;
        };
        self.fire("packet", (Who(id), opcode, rest)) == Some(true)
    }

    /// Tells scripts what became of something a player did in the store.
    pub fn store(&self, id: CreatureId, reply: &Reply, now: u64) {
        self.context.now.set(now);
        match native::told(&self.lua, reply) {
            Ok((kind, lines, total)) => {
                self.fire("store", (Who(id), kind, lines, total));
            }
            Err(error) => tracing::error!("an answer of the store was lost: {error}"),
        }
    }

    /// Tells scripts who has a name they asked about for a player: the
    /// character, how it is written and the vocation.
    pub fn named(&self, id: CreatureId, name: &str, found: Option<(u32, &str, u8)>, now: u64) {
        self.context.now.set(now);
        let (character, right, vocation) = match found {
            Some((character, right, vocation)) => (Some(character), Some(right), Some(vocation)),
            None => (None, None, None),
        };
        self.fire("named", (Who(id), name, character, right, vocation));
    }

    /// Tells scripts that a player entered. False if one of them turned the
    /// player away.
    #[must_use]
    pub fn login(&self, id: CreatureId, now: u64) -> bool {
        self.context.now.set(now);
        self.fire("login", Who(id)) != Some(false)
    }

    /// Tells scripts that a player is about to leave.
    pub fn logout(&self, id: CreatureId, now: u64) {
        self.context.now.set(now);
        self.fire("logout", Who(id));
        self.context.leave(&self.lua, id);
        self.context.settle(&self.lua);
    }

    /// Tells scripts that the server is open to players.
    pub fn startup(&self, now: u64) {
        self.context.now.set(now);
        self.fire("startup", ());
        // Scripts read a lot as the server starts, before anyone is in it.
        if let Err(error) = self.lua.gc_collect() {
            tracing::warn!("what scripts left as they started was kept: {error}");
        }
    }

    /// Tells scripts that the server is about to stop.
    pub fn shutdown(&self, now: u64) {
        self.context.now.set(now);
        self.fire("shutdown", ());
    }

    fn fire(&self, event: &str, arguments: impl IntoLuaMulti) -> Option<bool> {
        let answer: Option<Option<bool>> = self.context.fire(&self.lua, event, arguments);
        let answer = answer.map(|answer| answer.unwrap_or(false));
        self.context.settle(&self.lua);
        answer
    }

    /// Bytes Lua is using.
    #[must_use]
    pub fn memory(&self) -> usize {
        self.lua.used_memory()
    }

    /// Runs a piece of code with the API at hand, for tests and tools.
    ///
    /// # Errors
    /// Fails with the error of the script.
    pub fn run(&self, name: &str, source: &str) -> Result<(), ScriptError> {
        self.run_in(name, source, false)
    }

    /// The same, for a piece written as the scripts of Canary are.
    ///
    /// # Errors
    /// Fails if the script does.
    pub fn run_old(&self, name: &str, source: &str) -> Result<(), ScriptError> {
        self.run_in(name, source, true)
    }

    fn run_in(&self, name: &str, source: &str, for_canary: bool) -> Result<(), ScriptError> {
        let run: Function = self.kinetix.get("run_source")?;
        let watch = &self.context.watch;
        watch.over(|| run.call::<()>((name, source, for_canary)))?;
        self.context.tidy();
        self.context.settle(&self.lua);
        Ok(())
    }
}
