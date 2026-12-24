// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The wheel of destiny, which the old server kept in three ways: points in
//! bytes, gems among the values of scripts and a wait in a numbered value.

use std::collections::BTreeMap;

use kinetix_core::Data;
use sqlx::MySqlPool;

use crate::{Character, StoredGem};

const WHEEL: &str = "wheel-of-destiny.";
/// Seconds until the gift of life works again.
const GIFT: &str = "storage.43200";
/// In the order of their bits.
const SCROLLS: [&str; 5] = ["abridged", "basic", "revised", "extended", "advanced"];
/// The quality that each vessel takes.
const VESSELS: [u8; 8] = [0, 1, 2, 0, 2, 1, 2, 2];

pub async fn take(character: &mut Character, old: &MySqlPool, id: u32) -> Result<(), sqlx::Error> {
    let points: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT slot FROM player_wheeldata WHERE player_id = ?")
            .bind(id)
            .fetch_optional(old)
            .await?;
    let points = points.unwrap_or_default();
    let points = points.as_chunks::<3>().0.iter();
    let mut points: Vec<_> = points
        .map(|&[slice, low, high]| (slice, u16::from_le_bytes([low, high])))
        .filter(|&(slice, points)| (1..=36).contains(&slice) && points > 0)
        .collect();
    points.sort_unstable();
    points.dedup_by_key(|it| it.0);
    take_data(character);
    character.progress.wheel.points = points;
    Ok(())
}

/// Takes what is among the values of scripts.
fn take_data(character: &mut Character) {
    let wheel = &mut character.progress.wheel;
    // Gems by their old names, and those names by vessel.
    let mut gems = BTreeMap::new();
    let mut vessels = BTreeMap::new();
    character.data.retain(|(name, value)| {
        if name == GIFT {
            if let Data::Whole(left) = value {
                wheel.gift_left = u32::try_from(*left).unwrap_or(0);
            }
            return false;
        }
        let Some(name) = name.strip_prefix(WHEEL) else {
            return true;
        };
        let parts: Vec<_> = name.split('.').collect();
        match (parts.as_slice(), value) {
            (["scrolls", scroll], _) => {
                if let Some(bit) = SCROLLS.iter().position(|known| known == scroll) {
                    wheel.scrolls |= 1 << bit;
                }
            }
            (["gems", "initialGems"], _) => wheel.began = true,
            (["gems", "revealed", name], Data::Map(facts)) => {
                if let Some(gem) = gem(facts) {
                    gems.insert((*name).to_owned(), gem);
                }
            }
            (["gems", "active", vessel], Data::Text(gem)) => {
                let vessel = vessel.strip_prefix("vessel");
                if let Some(vessel) = vessel.and_then(|it| it.parse::<u8>().ok()) {
                    vessels.insert(vessel, gem.clone());
                }
            }
            (["gems", kind @ ("Lesser" | "Greater"), number, "grade"], Data::Whole(grade)) => {
                let grade = u8::try_from(*grade).unwrap_or(0).min(3);
                if let Ok(number) = number.parse()
                    && grade > 0
                {
                    let supreme = u8::from(*kind == "Greater");
                    wheel.grades.push((supreme, number, grade));
                }
            }
            _ => {}
        }
        false
    });
    wheel.grades.sort_unstable();
    for (vessel, name) in vessels {
        let quality = VESSELS.get(usize::from(vessel));
        if let Some(gem) = gems.get_mut(&name)
            && quality == Some(&gem.quality)
            && gem.vessel == 0
        {
            gem.vessel = vessel + 1;
        }
    }
    wheel.gems = (1..)
        .zip(gems.into_values())
        .map(|(number, gem)| StoredGem { number, ..gem })
        .collect();
}

fn gem(facts: &BTreeMap<String, Data>) -> Option<StoredGem> {
    let number = |name: &str| match facts.get(name) {
        Some(Data::Whole(value)) => u8::try_from(*value).ok(),
        // The old server leaves out what is zero in some values.
        None => Some(0),
        _ => None,
    };
    let quality = number("quality").filter(|&quality| quality <= 2)?;
    let only = |least: u8, value: u8| if quality >= least { value } else { 0 };
    Some(StoredGem {
        number: 0,
        quality,
        first_mod: number("basicModifier1")?,
        second_mod: only(1, number("basicModifier2")?),
        supreme_mod: only(2, number("supremeModifier")?),
        is_locked: matches!(facts.get("locked"), Some(Data::Flag(true))).into(),
        vessel: 0,
    })
}
