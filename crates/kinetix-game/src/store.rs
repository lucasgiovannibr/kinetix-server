// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::{HashMap, HashSet};

use kinetix_core::Data;

/// Values scripts keep under names, remembering which ones have to be saved.
#[derive(Debug, Default)]
pub struct Store {
    values: HashMap<Box<str>, Data>,
    changed: HashSet<Box<str>>,
}

/// New values by name; `None` for those that no longer exist.
pub type Changes = Vec<(String, Option<Data>)>;

impl Store {
    #[must_use]
    pub fn loaded(values: Vec<(String, Data)>) -> Self {
        Self {
            values: values
                .into_iter()
                .map(|(name, value)| (name.into(), value))
                .collect(),
            changed: HashSet::new(),
        }
    }

    #[must_use]
    pub fn get(&self, name: &str) -> Option<&Data> {
        self.values.get(name)
    }

    /// Keeps a value, or forgets it. False if the name cannot be used.
    pub fn set(&mut self, name: &str, value: Option<Data>) -> bool {
        if !Data::is_name(name) {
            return false;
        }
        if self.values.get(name) == value.as_ref() {
            return true;
        }
        match value {
            Some(value) => self.values.insert(name.into(), value),
            None => self.values.remove(name),
        };
        self.changed.insert(name.into());
        true
    }

    /// Names that begin with `prefix`, in no particular order.
    pub fn names<'a>(&'a self, prefix: &'a str) -> impl Iterator<Item = &'a str> {
        self.values
            .keys()
            .map(AsRef::as_ref)
            .filter(move |name: &&str| name.starts_with(prefix))
    }

    #[must_use]
    pub fn has_changes(&self) -> bool {
        !self.changed.is_empty()
    }

    /// What changed since the last call.
    pub fn take_changes(&mut self) -> Changes {
        self.changed
            .drain()
            .map(|name| {
                let value = self.values.get(&name).cloned();
                (name.into(), value)
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changed_is_saved() {
        let mut store = Store::loaded(vec![("a".into(), Data::Whole(1))]);
        assert!(store.set("a", Some(Data::Whole(1))) && !store.has_changes());
        assert!(store.set("a", None) && store.set("b.c", Some(Data::Flag(true))));
        let mut changes = store.take_changes();
        changes.sort_by(|one, other| one.0.cmp(&other.0));
        let expected = [("a".into(), None), ("b.c".into(), Some(Data::Flag(true)))];
        assert_eq!(changes, expected);
        assert!(!store.has_changes());
        assert_eq!(store.names("b.").collect::<Vec<_>>(), ["b.c"]);
        assert!(!store.set("", None) && !store.set(&"x".repeat(191), None));
    }
}
