// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What was learned about weapons, which the old server kept among the values
//! of scripts, with a whole copy of each perk.

use std::collections::BTreeMap;

use kinetix_core::Data;

use crate::{Character, StoredPerk, StoredWeapon};

const WEAPONS: &str = "weapon-proficiency.";

pub fn take(character: &mut Character) {
    let weapons = &mut character.progress.weapons;
    character.data.retain(|(name, value)| {
        let Some(weapon) = name.strip_prefix(WEAPONS) else {
            return true;
        };
        if let (Ok(weapon), Data::Map(facts)) = (weapon.parse(), value) {
            weapons.insert(weapon, learned(facts));
        }
        false
    });
}

fn learned(facts: &BTreeMap<String, Data>) -> StoredWeapon {
    let experience = facts.get("experience").and_then(Data::whole).unwrap_or(0);
    let list = |name| match facts.get(name) {
        Some(Data::List(list)) => list.as_slice(),
        _ => &[],
    };
    let mut perks: Vec<_> = list("perks").iter().filter_map(perk).collect();
    perks.sort_by_key(|perk| perk.level);
    perks.dedup_by_key(|perk| perk.level);
    for shape in list("shaped") {
        let Some(place) = perk(shape) else {
            continue;
        };
        let picked = |it: &&mut StoredPerk| (it.level, it.place) == (place.level, place.place);
        if let Some(perk) = perks.iter_mut().find(picked) {
            perk.shape = small(shape, "option").unwrap_or(0);
            perk.rank = small(shape, "rank").unwrap_or(0);
        }
    }
    StoredWeapon {
        experience: u32::try_from(experience.max(0)).unwrap_or(u32::MAX),
        perks,
    }
}

/// The level and place of something said about a perk.
fn perk(value: &Data) -> Option<StoredPerk> {
    Some(StoredPerk {
        level: small(value, "level")?,
        place: small(value, "index")?,
        ..StoredPerk::default()
    })
}

fn small<T: TryFrom<i64>>(value: &Data, name: &str) -> Option<T> {
    match value {
        // The old server leaves out what is zero in some values.
        Data::Map(facts) => T::try_from(facts.get(name).map_or(Some(0), Data::whole)?).ok(),
        _ => None,
    }
}
