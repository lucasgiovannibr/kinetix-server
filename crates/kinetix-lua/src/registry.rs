// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::HashMap;

use kinetix_core::Position;
use kinetix_game::Marks;

/// What a script answers for.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Position(Position),
    Unique(u16),
    Action(u16),
    Type(u16),
}

/// One script function, by its number in Lua.
#[derive(Clone, Copy, Debug)]
pub struct Handler {
    pub number: u32,
    /// Its item may be used on things at a distance.
    pub far: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Event {
    Use,
    StepIn,
    StepOut,
    /// Something was put on the same tile.
    Laid,
    /// It was taken from a tile.
    Lifted,
    Worn,
    TakenOff,
}

/// A command players say.
#[derive(Clone, Copy, Debug)]
pub struct Command {
    pub number: u32,
    /// Lowest rank that may use it.
    pub rank: u8,
}

/// Who answers for what. The first script to ask for something keeps it.
#[derive(Debug, Default)]
pub struct Registry {
    handlers: HashMap<(Event, Key), Handler>,
    commands: HashMap<Box<str>, Command>,
    /// Handlers that cannot run yet and why; true once that was told.
    waiting: HashMap<u32, (Box<str>, bool)>,
}

impl Registry {
    /// False if someone else already answers for it.
    pub fn add(&mut self, event: Event, key: Key, handler: Handler) -> bool {
        use std::collections::hash_map::Entry;
        match self.handlers.entry((event, key)) {
            Entry::Occupied(_) => false,
            Entry::Vacant(entry) => {
                entry.insert(handler);
                true
            }
        }
    }

    pub fn add_command(&mut self, word: &str, command: Command) -> bool {
        if self.commands.contains_key(word) {
            return false;
        }
        self.commands.insert(word.into(), command);
        true
    }

    /// Who answers for an item: from the most particular to the most general.
    pub fn find(&self, event: Event, marks: &Marks) -> Option<Handler> {
        let place = marks.position.map(Key::Position);
        let unique = Some(marks.unique_id).filter(|&id| id != 0);
        let action = Some(marks.action_id).filter(|&id| id != 0);
        [
            place,
            unique.map(Key::Unique),
            action.map(Key::Action),
            Some(Key::Type(marks.type_id)),
        ]
        .into_iter()
        .flatten()
        .find_map(|key| self.handlers.get(&(event, key)))
        .copied()
    }

    pub fn at(&self, event: Event, position: Position) -> Option<Handler> {
        self.handlers
            .get(&(event, Key::Position(position)))
            .copied()
    }

    pub fn command(&self, word: &str) -> Option<Command> {
        self.commands.get(word).copied()
    }

    pub fn keep_waiting(&mut self, number: u32, reason: &str) {
        self.waiting.insert(number, (reason.into(), false));
    }

    /// Whether a handler cannot run yet, with the reason the first time only.
    pub fn is_waiting(&mut self, number: u32) -> Option<Option<Box<str>>> {
        let (reason, told) = self.waiting.get_mut(&number)?;
        let first = !std::mem::replace(told, true);
        Some(first.then(|| reason.clone()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_most_particular_answer_wins() {
        let mut registry = Registry::default();
        let here = Position::new(1, 2, 7);
        let handler = |number| Handler { number, far: false };
        let keys = [
            Key::Type(5),
            Key::Action(4),
            Key::Unique(3),
            Key::Position(here),
        ];
        for (number, key) in (0..).zip(keys) {
            assert!(registry.add(Event::Use, key, handler(number)));
            assert!(!registry.add(Event::Use, key, handler(99)));
        }
        let mut marks = Marks {
            type_id: 5,
            action_id: 4,
            unique_id: 3,
            position: Some(here),
        };
        let found = |marks: &Marks| registry.find(Event::Use, marks).map(|found| found.number);
        assert_eq!(found(&marks), Some(3));
        marks.position = None;
        assert_eq!(found(&marks), Some(2));
        marks.unique_id = 0;
        assert_eq!(found(&marks), Some(1));
        marks.action_id = 0;
        assert_eq!(found(&marks), Some(0));
        assert!(registry.find(Event::StepIn, &marks).is_none());
    }

    #[test]
    fn a_reason_to_wait_is_told_once() {
        let mut registry = Registry::default();
        registry.keep_waiting(1, "no such function");
        assert_eq!(registry.is_waiting(0), None);
        assert_eq!(
            registry.is_waiting(1),
            Some(Some("no such function".into()))
        );
        assert_eq!(registry.is_waiting(1), Some(None));
    }
}
