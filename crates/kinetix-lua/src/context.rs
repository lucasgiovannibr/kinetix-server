// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::{
    cell::{Cell, RefCell, RefMut},
    cmp::Reverse,
    collections::BinaryHeap,
    rc::Rc,
};

use kinetix_core::{Element, Position, Spot};
use kinetix_game::{
    CreatureId, GameEvent, Hurt, ItemHandle, Period, Refusal, Trigger, UseOn, UseOrder, World,
};
use mlua::{FromLuaMulti, Function, IntoLua, IntoLuaMulti, Lua, Table, Value};

use crate::{
    object::{Thing, Who},
    registry::{Event, Registry},
    watch::Watch,
};

/// The world, shared between the engine and the functions of one thread.
pub type SharedWorld = Rc<RefCell<World>>;

/// Whoever tells the players what happens. It is called after every single
/// change, so the world is still as each event describes it.
pub trait Audience {
    fn tell(&self, world: &World, events: Vec<GameEvent>);
}

/// Events may trigger events; beyond this a script is calling itself forever.
const MAX_DEPTH: u32 = 32;

/// What the functions given to Lua can reach.
pub struct Context {
    world: SharedWorld,
    audience: Rc<dyn Audience>,
    pub registry: RefCell<Registry>,
    /// Stops what never ends.
    pub watch: Watch,
    /// Runs a handler by its number.
    run: RefCell<Option<Function>>,
    /// Handlers of what is not about one item, by name.
    events: RefCell<Option<Table>>,
    /// Handlers running inside each other.
    depth: Cell<u32>,
    /// Game time in milliseconds.
    pub now: Cell<u64>,
    /// When each timer ends, soonest first.
    timers: RefCell<BinaryHeap<Reverse<(u64, u32)>>>,
    last_timer: Cell<u32>,
}

impl Context {
    pub fn new(world: SharedWorld, audience: Rc<dyn Audience>) -> Self {
        Self {
            world,
            audience,
            registry: RefCell::default(),
            watch: Watch::default(),
            run: RefCell::default(),
            events: RefCell::default(),
            depth: Cell::default(),
            now: Cell::default(),
            timers: RefCell::default(),
            last_timer: Cell::default(),
        }
    }

    pub fn of(lua: &Lua) -> mlua::Result<Rc<Self>> {
        lua.app_data_ref::<Rc<Self>>()
            .map(|context| Rc::clone(&context))
            .ok_or_else(|| mlua::Error::runtime("the game is not available"))
    }

    pub fn set_runner(&self, run: Function, events: Table) {
        *self.run.borrow_mut() = Some(run);
        *self.events.borrow_mut() = Some(events);
    }

    /// How many handlers are running inside each other.
    pub fn depth(&self) -> u32 {
        self.depth.get()
    }

    /// The world, for as long as one operation takes. No Lua may run meanwhile.
    pub fn world(&self) -> RefMut<'_, World> {
        self.world.borrow_mut()
    }

    /// Starts a timer and tells its number.
    pub fn start_timer(&self, delay: u64) -> u32 {
        let number = self.last_timer.get().wrapping_add(1);
        self.last_timer.set(number);
        let when = self.now.get().saturating_add(delay);
        self.timers.borrow_mut().push(Reverse((when, number)));
        number
    }

    pub fn next_timer_at(&self) -> Option<u64> {
        let timers = self.timers.borrow();
        timers.peek().map(|&Reverse((when, _))| when)
    }

    pub fn take_due_timer(&self) -> Option<u32> {
        let mut timers = self.timers.borrow_mut();
        let &Reverse((when, number)) = timers.peek()?;
        if when > self.now.get() {
            return None;
        }
        timers.pop();
        Some(number)
    }

    /// Tells what happened and lets scripts answer, until all is quiet. It
    /// must follow every change to the world.
    pub fn settle(&self, lua: &Lua) {
        loop {
            let events = self.world().take_events();
            if !events.is_empty() {
                self.audience.tell(&self.world.borrow(), events);
            }
            let trigger = self.world().take_trigger();
            match trigger {
                None => return,
                Some(Trigger::Use {
                    id,
                    order,
                    may_walk,
                    now,
                }) => self.answer_use(lua, id, order, may_walk, now),
                Some(Trigger::Step { id, from, to }) => {
                    if from != to {
                        self.answer_step(lua, Event::StepOut, id, from, from);
                    }
                    self.answer_step(lua, Event::StepIn, id, to, from);
                }
                Some(trigger) => self.answer_life(lua, trigger),
            }
        }
    }

    /// Answers to what happens to creatures.
    fn answer_life(&self, lua: &Lua, trigger: Trigger) {
        match trigger {
            Trigger::Use { .. } | Trigger::Step { .. } => {}
            Trigger::Laid { item, at } => self.answer_item(lua, Event::Laid, item, at),
            Trigger::Lifted { item, at } => self.answer_item(lua, Event::Lifted, item, at),
            Trigger::Worn { id, item, slot, on } => {
                let event = if on { Event::Worn } else { Event::TakenOff };
                if let Some(number) = self.wear_handler(event, item) {
                    self.call(lua, number, (Who(id), Thing(item), slot));
                }
            }
            Trigger::Hurt {
                id,
                by,
                parts,
                origin,
                mark,
            } => {
                let [one, two] = parts;
                let told = (
                    Who(id),
                    by.map(Who),
                    (one.0 as u8, one.1),
                    (two.0 as u8, two.1),
                );
                let (who, by, one, two) = told;
                let answer: Option<HurtAnswer> = self.fire(
                    lua,
                    "hurt",
                    (who, by, one.0, one.1, two.0, two.1, origin as u8),
                );
                let parts = answer.and_then(changed_hurt).unwrap_or(parts);
                self.world()
                    .go_on_hurting(id, parts, by.map(|by| by.0), mark);
            }
            Trigger::Dying {
                id,
                by,
                parts,
                mark,
            } => {
                let stopped = self.fire(lua, "dying", (Who(id), by.map(Who))) == Some(Some(false));
                if !stopped {
                    self.world().finish_wound(id, parts, by, mark);
                }
            }
            Trigger::Heard {
                id,
                by,
                text,
                privately,
            } => {
                self.fire::<()>(lua, "heard", (Who(id), Who(by), &*text, privately));
            }
            Trigger::Period(period) => {
                // As scripts number them.
                let number: u8 = match period {
                    Period::Day => 0,
                    Period::Night => 1,
                    Period::Sunset => 2,
                    Period::Sunrise => 3,
                };
                self.fire::<()>(lua, "period", number);
            }
            Trigger::Party { id, party, joined } => {
                self.fire::<()>(lua, "party", (Who(id), party.0, joined));
            }
            Trigger::Parted { id, by } => {
                self.fire::<()>(lua, "parted", (Who(id), Who(by)));
                self.world().end_talk(id, by);
            }
            Trigger::Buying {
                id,
                npc,
                deal,
                price,
            } => {
                let told = (Who(npc), Who(id), deal.type_id, deal.amount, deal.count);
                let (npc, who, type_id, amount, count) = told;
                let told = (
                    npc,
                    who,
                    type_id,
                    amount,
                    count,
                    deal.option,
                    deal.in_bags,
                    price,
                );
                self.fire::<()>(lua, "buying", told);
            }
            Trigger::Sold {
                id,
                npc,
                deal,
                count,
                price,
            } => {
                let told = (
                    Who(npc),
                    Who(id),
                    deal.type_id,
                    deal.amount,
                    count,
                    deal.option,
                    price,
                );
                self.fire::<()>(lua, "sold", told);
            }
            Trigger::Echo { id, fallen } => {
                let (race, points) = fallen.unzip();
                self.fire::<()>(lua, "echo", (Who(id), race, points));
            }
            Trigger::Region {
                id,
                region,
                entered,
            } => {
                self.fire::<()>(lua, "region", (Who(id), region, entered));
            }
            Trigger::Think { id } => {
                self.fire::<()>(lua, "think", Who(id));
            }
            Trigger::Attacked { id, by } => {
                self.fire::<()>(lua, "attacked", (Who(id), Who(by)));
            }
            Trigger::Struck { id, by } => {
                self.fire::<()>(lua, "struck", (Who(id), Who(by)));
            }
            Trigger::Born { id } => {
                self.fire::<()>(lua, "born", Who(id));
            }
            Trigger::Death {
                id,
                corpse,
                killer,
                worst,
            } => {
                let told = (Who(id), corpse.map(Thing), killer.map(Who), worst.map(Who));
                self.fire::<()>(lua, "death", told);
                self.leave(lua, id);
                self.world().bury(id);
            }
            Trigger::Advance {
                id,
                skill,
                from,
                to,
            } => {
                self.fire::<()>(lua, "advance", (Who(id), skill, from, to));
            }
            Trigger::Cast {
                id,
                target,
                name,
                amount: (least, most),
            } => {
                let told = (Who(id), target.map(Who), &*name, least, most);
                self.fire::<()>(lua, "cast", told);
            }
            Trigger::Weapon {
                id,
                target,
                type_id,
            } => {
                self.fire::<()>(lua, "weapon", (Who(id), Who(target), type_id));
            }
        }
    }

    /// Tells the regions around a creature that it is about to go away.
    pub fn leave(&self, lua: &Lua, id: CreatureId) {
        let regions: Vec<usize> = {
            let world = self.world();
            let here = world.creature(id).map(kinetix_game::Creature::position);
            here.map_or_else(Vec::new, |here| world.regions_at(here).collect())
        };
        for region in regions {
            self.fire::<()>(lua, "region", (Who(id), region, false));
        }
    }

    /// Runs the common handler of an event. `None` after an error.
    pub fn fire<R: FromLuaMulti>(
        &self,
        lua: &Lua,
        event: &str,
        arguments: impl IntoLuaMulti,
    ) -> Option<R> {
        let number = {
            let events = self.events.borrow();
            events.as_ref()?.get::<u32>(event)
        };
        match number {
            Ok(number) => self.run(lua, number, arguments),
            Err(error) => {
                tracing::error!("the event {event} is not known: {error}");
                None
            }
        }
    }

    fn answer_use(&self, lua: &Lua, id: CreatureId, order: UseOrder, may_walk: bool, now: u64) {
        let pointed = self.world().used(id, &order);
        let Some(pointed) = pointed else {
            return self.world().refuse(id, Refusal::NotPossible);
        };
        let handler = self.registry.borrow().find(Event::Use, &pointed.marks);
        let Some(handler) = handler.filter(|handler| !self.is_waiting(handler.number)) else {
            return self.world().use_by_default(id, order);
        };
        let aimed = self.world().aim(id, order, handler.far, may_walk, now);
        match aimed {
            Ok(true) => {}
            Ok(false) => return,
            Err(reason) => return self.world().refuse(id, reason),
        }
        let (item, target) = {
            let mut world = self.world();
            world.note_use(id, &order, now);
            let target = match order.on {
                UseOn::Itself { .. } => None,
                UseOn::Creature(target) => Some(Aim::Creature(target)),
                UseOn::Thing {
                    spot,
                    stack,
                    type_id,
                } => world
                    .aimed_item(id, spot, stack, type_id)
                    .and_then(|target| world.hold(&target))
                    .map(Aim::Item),
            };
            (world.hold(&pointed), target)
        };
        let Some(item) = item else {
            return self.world().refuse(id, Refusal::NotPossible);
        };
        let from = coordinates(order.spot);
        let to = match order.on {
            UseOn::Itself { .. } => from,
            UseOn::Thing { spot, .. } => coordinates(spot),
            UseOn::Creature(target) => {
                let world = self.world();
                let position = world.creature(target).map(kinetix_game::Creature::position);
                position.map_or(from, |position| coordinates(Spot::Tile(position)))
            }
        };
        let arguments = (
            Who(id),
            Thing(item),
            (from.0, from.1, from.2),
            target,
            (to.0, to.1, to.2),
        );
        let (player, item, from, target, to) = arguments;
        let answered = self.call(
            lua,
            handler.number,
            (
                player, item, from.0, from.1, from.2, target, to.0, to.1, to.2,
            ),
        );
        // After an error something may already have happened, so the common
        // answer does not follow.
        if answered == Some(false) {
            self.world().use_by_default(id, order);
        }
    }

    fn answer_step(&self, lua: &Lua, event: Event, id: CreatureId, at: Position, from: Position) {
        let answers: Vec<(u32, Option<ItemHandle>)> = {
            let registry = self.registry.borrow();
            let mut world = self.world();
            let place = registry.at(event, at).map(|handler| (handler.number, None));
            let found: Vec<_> = world
                .marks_at(at)
                .enumerate()
                .filter_map(|(index, marks)| {
                    let marks = kinetix_game::Marks {
                        position: None,
                        ..marks
                    };
                    Some((registry.find(event, &marks)?.number, index))
                })
                .collect();
            let items = found.into_iter().filter_map(|(number, index)| {
                let pointed = world.point_at(at, index)?;
                Some((number, Some(world.hold(&pointed)?)))
            });
            place.into_iter().chain(items).collect()
        };
        for (number, item) in answers {
            let still_there = {
                let world = self.world();
                let creature = world.creature(id);
                // An answer may have taken the creature somewhere else.
                creature
                    .is_some_and(|creature| event == Event::StepOut || creature.position() == at)
            };
            if !still_there {
                return;
            }
            if self.is_waiting(number) {
                continue;
            }
            let item = item.map(Thing);
            self.call(
                lua,
                number,
                (Who(id), item, at.x, at.y, at.z, from.x, from.y, from.z),
            );
        }
    }

    /// The script that answers for an item, if it can run.
    fn handler_of(&self, event: Event, item: ItemHandle) -> Option<u32> {
        let marks = kinetix_game::Marks {
            position: None,
            ..self.world().marks_of(item)?
        };
        let number = self.registry.borrow().find(event, &marks)?.number;
        (!self.is_waiting(number)).then_some(number)
    }

    /// The same for something put on or taken off, which may have turned into
    /// another type by that: scripts may name either.
    fn wear_handler(&self, event: Event, item: ItemHandle) -> Option<u32> {
        let marks = self.world().marks_of(item)?;
        let forms = {
            let world = self.world();
            let types = world.item_types();
            let kept = types.kept_form(marks.type_id);
            [marks.type_id, kept, types.worn_form(kept)]
        };
        // Asking whether it waits needs the registry again.
        let number = {
            let registry = self.registry.borrow();
            forms.into_iter().find_map(|type_id| {
                let marks = kinetix_game::Marks {
                    position: None,
                    type_id,
                    ..marks
                };
                registry.find(event, &marks).map(|found| found.number)
            })
        }?;
        (!self.is_waiting(number)).then_some(number)
    }

    /// Something was put on a tile, for which the things there answer, or
    /// taken from it, for which it answers itself.
    fn answer_item(&self, lua: &Lua, event: Event, moved: ItemHandle, at: Position) {
        if event == Event::Lifted {
            if let Some(number) = self.handler_of(event, moved) {
                self.call(lua, number, (Thing(moved), None::<Thing>, at.x, at.y, at.z));
            }
            return;
        }
        let there: Vec<_> = {
            let mut world = self.world();
            let registry = self.registry.borrow();
            let place = registry.at(event, at).map(|handler| (handler.number, None));
            let found = world.marks_at(at).enumerate();
            let found = found.filter_map(|(index, marks)| {
                let marks = kinetix_game::Marks {
                    position: None,
                    ..marks
                };
                Some((registry.find(event, &marks)?.number, index))
            });
            let found: Vec<_> = found.collect();
            let items = found.into_iter().filter_map(|(number, index)| {
                let pointed = world.point_at(at, index)?;
                Some((number, Some(world.hold(&pointed)?)))
            });
            place.into_iter().chain(items).collect()
        };
        for (number, item) in there {
            let is_there = {
                let world = self.world();
                world.item_of(moved).is_some()
            };
            // It does not meet itself, and an answer may have ended it.
            if !is_there {
                return;
            }
            if item.is_some_and(|item| item == moved) || self.is_waiting(number) {
                continue;
            }
            let item = item.map(Thing);
            self.call(lua, number, (Thing(moved), item, at.x, at.y, at.z));
        }
    }

    /// Whether a handler depends on something that does not exist yet.
    pub fn is_waiting(&self, number: u32) -> bool {
        let waiting = self.registry.borrow_mut().is_waiting(number);
        if let Some(Some(reason)) = &waiting {
            tracing::warn!("a script was needed and cannot run yet: {reason}");
        }
        waiting.is_some()
    }

    /// Runs a handler. `None` after an error, which is only logged: one bad
    /// script must not stop the game.
    pub fn call(&self, lua: &Lua, number: u32, arguments: impl IntoLuaMulti) -> Option<bool> {
        let answer: Option<bool> = self.run(lua, number, arguments)?;
        Some(answer.unwrap_or(false))
    }

    fn run<R: FromLuaMulti>(
        &self,
        lua: &Lua,
        number: u32,
        arguments: impl IntoLuaMulti,
    ) -> Option<R> {
        let run = self.run.borrow().clone()?;
        if self.depth.get() >= MAX_DEPTH {
            tracing::error!("scripts are calling each other without end");
            return None;
        }
        self.depth.set(self.depth.get() + 1);
        let result = arguments.into_lua_multi(lua).and_then(|mut arguments| {
            arguments.push_front(number.into_lua(lua)?);
            self.watch.over(|| run.call::<R>(arguments))
        });
        self.depth.set(self.depth.get() - 1);
        self.tidy();
        match result {
            Ok(answer) => Some(answer),
            Err(error) => {
                tracing::error!("script error: {error}");
                None
            }
        }
    }

    /// Ends what scripts created and gave to no one, once none is running.
    pub fn tidy(&self) {
        if self.depth.get() == 0 {
            self.world().forget_loose_items();
        }
    }
}

/// Element and amount, twice.
type HurtAnswer = (Option<u8>, Option<f64>, Option<u8>, Option<f64>);

/// The damage a script wants instead. `None` if it said nothing.
fn changed_hurt((one, first, two, second): HurtAnswer) -> Option<Hurt> {
    let amount = |amount: f64| {
        #[expect(
            clippy::cast_possible_truncation,
            clippy::cast_sign_loss,
            reason = "the sign does not matter and too much stops at the most"
        )]
        let amount = amount.abs().round() as u32;
        amount
    };
    let first = (Element::numbered(one?)?, amount(first?));
    let second = two
        .and_then(Element::numbered)
        .zip(second.map(amount))
        .unwrap_or_default();
    Some([first, second])
}

/// What a player points an item at.
enum Aim {
    Creature(CreatureId),
    Item(ItemHandle),
}

impl IntoLua for Aim {
    fn into_lua(self, lua: &Lua) -> mlua::Result<Value> {
        match self {
            Self::Creature(id) => Who(id).into_lua(lua),
            Self::Item(item) => Thing(item).into_lua(lua),
        }
    }
}

/// A place in the numbers the client uses, as old scripts receive it.
fn coordinates(spot: Spot) -> (u16, u16, u8) {
    const CARRIED: u16 = 0xFFFF;
    const WINDOW: u16 = 0x40;
    match spot {
        Spot::Tile(position) => (position.x, position.y, position.z),
        Spot::Body(slot) => (CARRIED, slot.into(), 0),
        Spot::Window { window, index } => (CARRIED, WINDOW | u16::from(window), index),
        Spot::Found { in_inbox, index } => (CARRIED, 0x20 + u16::from(in_inbox), index),
    }
}
