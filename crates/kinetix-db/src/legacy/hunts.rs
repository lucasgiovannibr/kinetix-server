// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Kills and charms, which the old server kept among the values of scripts
//! and packed in bytes.

use kinetix_core::Data;
use sqlx::{MySqlPool, Row, mysql::MySqlRow};

use crate::{
    Character,
    character::number,
    progress::{StoredHunt, StoredPrey, races},
};

/// The value for each race comes after this one.
const KILLS: u32 = 61_305_000;
const RACES: u32 = 5_000;

/// Echoes that the tiers of a major charm gave.
const GIVEN: [u32; 3] = [50, 100, 200];
/// One bit for each major charm.
const MAJOR: u32 = 0b1_1100_1001_1000_0001_1011_1111;

/// Takes the kills out of the data of scripts.
pub fn take_kills(character: &mut Character) {
    let hunts = &mut character.progress.hunts;
    character.data.retain(|(name, value)| {
        let key = name.strip_prefix("storage.");
        let key: Option<u32> = key.and_then(|key| key.parse().ok());
        let race = key.and_then(|key| key.checked_sub(KILLS));
        let (Some(race), Data::Whole(kills)) = (race.filter(|&race| race < RACES), value) else {
            return true;
        };
        if let (Ok(race), Ok(kills)) = (u16::try_from(race), u32::try_from(*kills))
            && race > 0
            && kills > 0
        {
            hunts.push(StoredHunt {
                race,
                kills,
                ..StoredHunt::default()
            });
        }
        false
    });
    hunts.sort_unstable_by_key(|hunt| hunt.race);
}

/// Takes the races whose echo wardens were defeated out of the data of
/// scripts.
pub fn take_wardens(character: &mut Character) {
    const WARDENS: &str = "echo-wardens-defeated";
    let hunts = &mut character.progress.hunts;
    character.data.retain(|(name, value)| {
        let (WARDENS, Data::Map(races)) = (name.as_str(), value) else {
            return true;
        };
        let defeated = races.iter().filter(|(_, it)| **it == Data::Flag(true));
        for race in defeated.filter_map(|(race, _)| race.parse().ok()) {
            match hunts.iter_mut().find(|hunt| hunt.race == race) {
                Some(hunt) => hunt.warden = true,
                None => hunts.push(StoredHunt {
                    race,
                    warden: true,
                    ..StoredHunt::default()
                }),
            }
        }
        false
    });
    hunts.sort_unstable_by_key(|hunt| hunt.race);
}

pub async fn take_charms(
    character: &mut Character,
    old: &MySqlPool,
    id: u32,
) -> Result<(), sqlx::Error> {
    let row = sqlx::query(
        "SELECT max_charm_points, max_minor_charm_echoes, charm_expansion, charms, \
         `tracker list` AS tracked FROM player_charms WHERE player_id = ?",
    )
    .bind(id)
    .fetch_optional(old)
    .await?;
    let Some(row) = row else { return Ok(()) };
    let bytes = |column| row.try_get::<Option<Vec<u8>>, _>(column);
    let points: i64 = number(&row, "max_charm_points")?;
    let echoes: i64 = number(&row, "max_minor_charm_echoes")?;
    let progress = &mut character.progress;
    progress.charm_expansion = number::<i64>(&row, "charm_expansion")? != 0;
    progress.charms = unpack(&bytes("charms")?.unwrap_or_default());
    let given: u32 = progress
        .charms
        .iter()
        .filter(|(charm, _, _)| MAJOR >> charm & 1 == 1)
        .flat_map(|&(_, tier, _)| GIVEN.into_iter().take(tier.into()))
        .sum();
    progress.charm_points = u32::try_from(points).unwrap_or(0);
    let echoes = u32::try_from(echoes).unwrap_or(0);
    progress.charm_echoes = echoes.saturating_sub(given);
    let tracked = bytes("tracked")?.unwrap_or_default();
    for race in races(&tracked) {
        if let Some(hunt) = progress.hunts.iter_mut().find(|hunt| hunt.race == race) {
            hunt.tracked = true;
        }
    }
    Ok(())
}

/// Dust for the forge. What was done there was kept as text and stays behind.
pub async fn read_dust(old: &MySqlPool, id: u32) -> Result<(u16, u16), sqlx::Error> {
    const FIRST: i64 = 100;
    const STEP: i64 = 20;
    const LAST: i64 = 4600;
    let row = sqlx::query("SELECT forge_dusts, forge_dust_level FROM players WHERE id = ?");
    let row = row.bind(id).fetch_one(old).await?;
    let limit: i64 = number(&row, "forge_dust_level")?;
    // A limit was once raised by one; it goes up to the next step.
    let steps = (limit.clamp(FIRST, LAST) - FIRST + STEP - 1) / STEP;
    let limit = FIRST + steps * STEP;
    let dust: i64 = number(&row, "forge_dusts")?;
    let small = |value: i64| u16::try_from(value).unwrap_or(0);
    Ok((small(dust.clamp(0, limit)), small(limit)))
}

/// Preys, their cards and the bosses chosen.
pub async fn take_preys(
    character: &mut Character,
    old: &MySqlPool,
    id: u32,
) -> Result<(), sqlx::Error> {
    let progress = &mut character.progress;
    let cards = sqlx::query("SELECT prey_wildcard FROM players WHERE id = ?");
    let cards = cards.bind(id).fetch_one(old).await?;
    let cards: i64 = number(&cards, "prey_wildcard")?;
    progress.prey_cards = u32::try_from(cards).unwrap_or(0);
    let rows = sqlx::query(
        "SELECT slot, state, raceid, `option`, bonus_type, bonus_rarity, bonus_time, \
         free_reroll, monster_list FROM player_prey WHERE player_id = ? AND slot < 3 \
         ORDER BY slot",
    )
    .bind(id)
    .fetch_all(old)
    .await?;
    /// Numbers that the old server kept as text.
    fn text<T: std::str::FromStr + Default>(row: &MySqlRow, name: &str) -> Result<T, sqlx::Error> {
        let text: String = row.try_get(name)?;
        Ok(text.trim().parse().unwrap_or_default())
    }
    for row in &rows {
        /// What the old server called no bonus.
        const NO_BONUS: u8 = 4;
        const CHOOSING_ANY: u8 = 5;
        const LAST: usize = 2;
        let slot: usize = number(row, "slot")?;
        let state: u8 = number(row, "state")?;
        let kind: u8 = number(row, "bonus_type")?;
        let stars: u8 = number(row, "bonus_rarity")?;
        let free_at: u64 = number(row, "free_reroll")?;
        let list: Option<Vec<u8>> = row.try_get("monster_list")?;
        progress.bought_preys[1] |= slot == LAST && state != 0;
        progress
            .preys
            .resize_with(progress.preys.len().max(slot + 1), StoredPrey::default);
        if let Some(prey) = progress.preys.get_mut(slot) {
            *prey = StoredPrey {
                race: text(row, "raceid")?,
                bonus: if kind < NO_BONUS {
                    (kind, stars.min(10))
                } else {
                    (0, 0)
                },
                seconds: text(row, "bonus_time")?,
                renewal: number(row, "option")?,
                any: state == CHOOSING_ANY,
                free_at: free_at / 1000,
                choices: races(&list.unwrap_or_default()),
            };
        }
    }
    let row = sqlx::query(
        "SELECT bossIdSlotOne, bossIdSlotTwo, removeTimes, tracker FROM player_bosstiary \
         WHERE player_id = ?",
    )
    .bind(id)
    .fetch_optional(old)
    .await?;
    if let Some(row) = row {
        progress.bosses = [
            number(&row, "bossIdSlotOne")?,
            number(&row, "bossIdSlotTwo")?,
        ];
        // It counted from one.
        progress.boss_removals = number::<u8>(&row, "removeTimes")?.saturating_sub(1);
        for race in races(&row.try_get::<Vec<u8>, _>("tracker")?) {
            if let Some(hunt) = progress.hunts.iter_mut().find(|hunt| hunt.race == race) {
                hunt.tracked = true;
            }
        }
    }
    Ok(())
}

/// The names of the monsters whose soul was defeated. Only the scripts know
/// which race each one is, so they stay with the data until the first arrival.
pub async fn take_masteries(
    character: &mut Character,
    old: &MySqlPool,
    id: u32,
) -> Result<(), sqlx::Error> {
    let bytes: Option<Vec<u8>> =
        sqlx::query_scalar("SELECT animus_mastery FROM players WHERE id = ?")
            .bind(id)
            .fetch_one(old)
            .await?;
    let names = texts(&bytes.unwrap_or_default());
    if !names.is_empty() {
        let names = names.into_iter().map(Data::Text).collect();
        let place = "soulpit.brought".to_owned();
        character.data.push((place, Data::List(names)));
    }
    Ok(())
}

/// Texts one after the other, each with its length before it.
fn texts(mut bytes: &[u8]) -> Vec<String> {
    let mut found = Vec::new();
    while let Some((length, rest)) = bytes.split_first_chunk() {
        let Some((text, rest)) = rest.split_at_checked(u16::from_le_bytes(*length).into()) else {
            break;
        };
        found.push(String::from_utf8_lossy(text).into_owned());
        bytes = rest;
    }
    found
}

/// Two bytes of the race and one of the tier for each charm.
fn unpack(bytes: &[u8]) -> Vec<(u8, u8, u16)> {
    let charms = (0_u8..25).zip(bytes.as_chunks::<3>().0);
    charms
        .filter(|(_, [_, _, tier])| (1..=3).contains(tier))
        .map(|(charm, &[low, high, tier])| (charm, tier, u16::from_le_bytes([low, high])))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packed_charms_are_read() {
        let bytes = [0, 0, 0, 21, 0, 2, 44, 1, 3, 9, 0, 0];
        assert_eq!(unpack(&bytes), [(1, 2, 21), (2, 3, 300)]);
    }
}
