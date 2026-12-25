// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Hirelings, which the old server kept apart from their lamps. Here the lamp
//! is the hireling: each one goes back to its own, or gets one.

use std::collections::HashMap;

use kinetix_core::{Attribute, Attributes, ItemPlace, StoredItem};
use sqlx::{MySqlPool, Row};

use crate::{Character, character::number};

const LAMP: u16 = 29432;
/// Under this name a lamp has the number of who lives in it.
const LIVES_HERE: &str = "custom.Hireling";
const MALE: u8 = 1;

/// Writes on the lamps who lives in them. Where the ones that were out stood
/// is not known to be in a house of the same owner any more: they come home,
/// to be called again.
pub async fn take(
    character: &mut Character,
    old: &MySqlPool,
    id: u32,
    mut next_id: impl FnMut() -> u64,
) -> Result<(), sqlx::Error> {
    let rows = sqlx::query(
        "SELECT id, COALESCE(name, '') AS name, sex, looktype, lookhead, lookbody, looklegs, \
         lookfeet FROM player_hirelings WHERE player_id = ? ORDER BY id",
    )
    .bind(id)
    .fetch_all(old)
    .await?;
    let mut living = HashMap::new();
    for row in &rows {
        let color = |name| Ok::<_, sqlx::Error>(number::<u8>(row, name).unwrap_or(0));
        let colors = [
            color("lookhead")?,
            color("lookbody")?,
            color("looklegs")?,
            color("lookfeet")?,
        ];
        let name: String = row.try_get("name")?;
        let look = number(row, "looktype").unwrap_or(0);
        let sex: u8 = number(row, "sex")?;
        let facts = [
            (Attributes::HIRELING_NAME, Attribute::Text(name.into())),
            (Attributes::HIRELING_MALE, Attribute::Flag(sex == MALE)),
            (
                Attributes::HIRELING_LOOK,
                Attribute::Number(Attributes::pack_hireling_look(look, colors)),
            ),
        ];
        living.insert(number::<i64>(row, "id")?, facts);
    }
    for item in &mut character.items {
        let Some(attributes) = item.attributes.as_mut().filter(|_| item.type_id == LAMP) else {
            continue;
        };
        let lives = attributes.number(LIVES_HERE);
        // A second lamp of the same one stays empty.
        if let Some(facts) = lives.and_then(|number| living.remove(&number)) {
            for (name, fact) in facts {
                attributes.set(name, fact);
            }
        }
        attributes.remove(LIVES_HERE);
    }
    let mut homeless: Vec<_> = living.into_iter().collect();
    homeless.sort_unstable_by_key(|(number, _)| *number);
    for (_, facts) in homeless {
        let mut attributes = Attributes::default();
        for (name, fact) in facts {
            attributes.set(name, fact);
        }
        character.items.push(StoredItem {
            id: next_id(),
            // The game takes them from there to where lamps are kept.
            place: ItemPlace::Kept(ItemPlace::INBOX),
            type_id: LAMP,
            count: 1,
            attributes: Some(Box::new(attributes)),
        });
    }
    Ok(())
}
