// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a character learned about weapons.

use std::collections::BTreeMap;

use sqlx::{MySql, MySqlConnection, QueryBuilder};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredWeapon {
    pub experience: u32,
    /// One for each level at most, in the order of the levels.
    pub perks: Vec<StoredPerk>,
}

/// The perk picked in a level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredPerk {
    pub level: u8,
    pub place: u8,
    /// What it was turned into, or zero, and its rank.
    pub shape: u16,
    pub rank: u8,
}

/// One of those a perk may be changed for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StoredOffer {
    pub weapon: u16,
    pub level: u8,
    pub place: u8,
    pub shape: u16,
    pub rank: u8,
}

/// By item type.
pub type StoredWeapons = BTreeMap<u16, StoredWeapon>;

pub async fn read(connection: &mut MySqlConnection, id: u32) -> Result<StoredWeapons, sqlx::Error> {
    let weapons: Vec<(u16, u32)> =
        sqlx::query_as("SELECT type_id, experience FROM character_weapons WHERE character_id = ?")
            .bind(id)
            .fetch_all(&mut *connection)
            .await?;
    let mut weapons: StoredWeapons = weapons
        .into_iter()
        .map(|(weapon, experience)| {
            let perks = Vec::new();
            (weapon, StoredWeapon { experience, perks })
        })
        .collect();
    let perks: Vec<(u16, u8, u8, u16, u8)> = sqlx::query_as(
        "SELECT type_id, level, place, shape, shape_rank FROM character_weapon_perks \
         WHERE character_id = ? ORDER BY type_id, level",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    for (weapon, level, place, shape, rank) in perks {
        if let Some(weapon) = weapons.get_mut(&weapon) {
            weapon.perks.push(StoredPerk {
                level,
                place,
                shape,
                rank,
            });
        }
    }
    Ok(weapons)
}

/// Writes only the weapons that are not as before.
pub async fn write(
    now: &StoredWeapons,
    before: Option<&StoredWeapons>,
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<(), sqlx::Error> {
    let nothing = StoredWeapons::new();
    let before = before.unwrap_or(&nothing);
    let gone = before.keys().copied();
    let gone: Vec<_> = gone.filter(|weapon| !now.contains_key(weapon)).collect();
    clear("character_weapons", &gone, connection, id).await?;

    let experience = |weapons: &StoredWeapons, weapon| Some(weapons.get(weapon)?.experience);
    let learned: Vec<_> = now
        .iter()
        .filter(|&(weapon, it)| experience(before, weapon) != Some(it.experience))
        .collect();
    if !learned.is_empty() {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO character_weapons (character_id, type_id, experience) ",
        );
        query.push_values(learned, |mut row, (weapon, it)| {
            row.push_bind(id).push_bind(*weapon);
            row.push_bind(it.experience);
        });
        query.push(" AS new ON DUPLICATE KEY UPDATE experience = new.experience");
        query.build().execute(&mut *connection).await?;
    }

    let perks = |weapon: u16| before.get(&weapon).map_or(&[][..], |it| &it.perks);
    let changed: Vec<_> = now
        .iter()
        .filter(|&(&weapon, it)| perks(weapon) != it.perks)
        .collect();
    let had = changed.iter().map(|&(&weapon, _)| weapon);
    let had: Vec<_> = had.filter(|&weapon| !perks(weapon).is_empty()).collect();
    clear("character_weapon_perks", &had, connection, id).await?;
    let picked: Vec<_> = changed
        .iter()
        .flat_map(|&(&weapon, it)| it.perks.iter().map(move |perk| (weapon, *perk)))
        .collect();
    if !picked.is_empty() {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO character_weapon_perks \
             (character_id, type_id, level, place, shape, shape_rank) ",
        );
        query.push_values(picked, |mut row, (weapon, perk)| {
            row.push_bind(id).push_bind(weapon);
            row.push_bind(perk.level).push_bind(perk.place);
            row.push_bind(perk.shape).push_bind(perk.rank);
        });
        query.build().execute(connection).await?;
    }
    Ok(())
}

pub async fn read_offers(
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<Vec<StoredOffer>, sqlx::Error> {
    let offers: Vec<(u16, u8, u8, u16, u8)> = sqlx::query_as(
        "SELECT type_id, level, place, shape, shape_rank FROM character_perk_offers \
         WHERE character_id = ? ORDER BY position",
    )
    .bind(id)
    .fetch_all(connection)
    .await?;
    let offers = offers.into_iter();
    let offers = offers.map(|(weapon, level, place, shape, rank)| StoredOffer {
        weapon,
        level,
        place,
        shape,
        rank,
    });
    Ok(offers.collect())
}

pub async fn write_offers(
    offers: &[StoredOffer],
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<(), sqlx::Error> {
    sqlx::query("DELETE FROM character_perk_offers WHERE character_id = ?")
        .bind(id)
        .execute(&mut *connection)
        .await?;
    if offers.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(
        "INSERT INTO character_perk_offers \
         (character_id, position, type_id, level, place, shape, shape_rank) ",
    );
    query.push_values((0_u8..).zip(offers), |mut row, (position, offer)| {
        row.push_bind(id).push_bind(position);
        row.push_bind(offer.weapon).push_bind(offer.level);
        row.push_bind(offer.place).push_bind(offer.shape);
        row.push_bind(offer.rank);
    });
    query.build().execute(connection).await?;
    Ok(())
}

/// Deletes what a table has about these weapons.
async fn clear(
    table: &'static str,
    weapons: &[u16],
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<(), sqlx::Error> {
    if weapons.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new("DELETE FROM ");
    query
        .push(table)
        .push(" WHERE character_id = ")
        .push_bind(id);
    query.push(" AND type_id IN (");
    let mut numbers = query.separated(", ");
    for &weapon in weapons {
        numbers.push_bind(weapon);
    }
    query.push(")");
    query.build().execute(connection).await?;
    Ok(())
}
