// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Houses and who has to do with them.

use std::collections::{BTreeMap, HashMap};

use kinetix_core::{Funds, HouseOffer, HouseRecord, HouseState, Tenant};
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder, Row, mysql::MySqlRow};

use crate::character::number;

/// All there is to know about houses when the server starts.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Estate {
    pub houses: Vec<HouseState>,
    /// Accounts that owe a rent, and until when.
    pub debts: Vec<(u32, u64)>,
    /// What each owner has, and who is to be one.
    pub funds: HashMap<u32, Funds>,
    /// Who leads each guild.
    pub leaders: HashMap<u32, Tenant>,
}

/// Every house, still without the items.
pub async fn read(connection: &mut MySqlConnection) -> Result<Estate, sqlx::Error> {
    let rows = sqlx::query(
        "SELECT h.*, o.name AS owner_name, o.account_id AS owner_account, \
         b.name AS offer_name, b.account_id AS offer_account FROM houses h \
         LEFT JOIN characters o ON o.id = h.owner_id \
         LEFT JOIN characters b ON b.id = h.offer_by ORDER BY h.id",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut houses = BTreeMap::new();
    for row in &rows {
        let record = record_from(row)?;
        houses.insert(record.id, record);
    }
    let doors = sqlx::query("SELECT house_id, door, guests FROM house_doors ORDER BY door")
        .fetch_all(&mut *connection)
        .await?;
    for row in &doors {
        if let Some(record) = houses.get_mut(&number(row, "house_id")?) {
            let guests: String = row.try_get("guests")?;
            record.doors.push((number(row, "door")?, guests.into()));
        }
    }
    let debts = sqlx::query("SELECT account_id, ends_at FROM house_debts")
        .fetch_all(&mut *connection)
        .await?;
    let debts = debts
        .iter()
        .map(|row| Ok((number(row, "account_id")?, number(row, "ends_at")?)))
        .collect::<Result<_, sqlx::Error>>()?;
    let rows = sqlx::query(
        "SELECT h.owner_id, COALESCE(b.balance, 0) AS balance, \
         COALESCE(m.guild_id, 0) AS guild_id \
         FROM (SELECT owner_id FROM houses WHERE owner_id IS NOT NULL \
         UNION SELECT offer_by FROM houses WHERE offer_by IS NOT NULL) h \
         LEFT JOIN character_banks b ON b.character_id = h.owner_id \
         LEFT JOIN guild_members m ON m.character_id = h.owner_id",
    )
    .fetch_all(&mut *connection)
    .await?;
    let mut funds = HashMap::with_capacity(rows.len());
    for row in &rows {
        let own = Funds {
            bank: number(row, "balance")?,
            guild: number(row, "guild_id")?,
            premium_until: None,
        };
        funds.insert(number(row, "owner_id")?, own);
    }
    let rows = sqlx::query(
        "SELECT m.guild_id, c.id, c.account_id, c.name FROM guild_members m \
         JOIN guild_ranks r ON r.id = m.rank_id AND r.level = 3 \
         JOIN characters c ON c.id = m.character_id ORDER BY m.joined_at DESC, c.id DESC",
    )
    .fetch_all(connection)
    .await?;
    let mut leaders = HashMap::with_capacity(rows.len());
    for row in &rows {
        let leader = Tenant {
            character: number(row, "id")?,
            account: number(row, "account_id")?,
            name: row.try_get::<String, _>("name")?.into(),
        };
        // Of many, the one who has been there for longer comes last.
        leaders.insert(number(row, "guild_id")?, leader);
    }
    let houses = houses.into_values().map(|record| HouseState {
        record,
        items: Vec::new(),
    });
    Ok(Estate {
        houses: houses.collect(),
        debts,
        funds,
        leaders,
    })
}

/// Learns until when those who have to do with houses have premium, which the
/// website keeps. Of an account it does not know, nothing is told.
pub async fn read_premium(estate: &mut Estate, website: &MySqlPool) -> Result<(), sqlx::Error> {
    let records = estate.houses.iter().map(|house| &house.record);
    let tenants = records.flat_map(|record| {
        let offer = record.offer.as_ref().map(|offer| &offer.by);
        record.owner.iter().chain(offer)
    });
    let accounts: HashMap<u32, u32> = tenants
        .filter(|tenant| tenant.account != 0)
        .map(|tenant| (tenant.character, tenant.account))
        .collect();
    let mut wanted: Vec<u32> = accounts.values().copied().collect();
    wanted.sort_unstable();
    wanted.dedup();
    let mut ends = HashMap::with_capacity(wanted.len());
    for some in wanted.chunks(1_000) {
        let mut query =
            QueryBuilder::<MySql>::new("SELECT id, lastday FROM accounts WHERE id IN (");
        let mut list = query.separated(", ");
        for account in some {
            list.push_bind(account);
        }
        query.push(")");
        for row in &query.build().fetch_all(website).await? {
            ends.insert(number::<u32>(row, "id")?, number::<u64>(row, "lastday")?);
        }
    }
    for (character, own) in &mut estate.funds {
        let account = accounts.get(character);
        own.premium_until = account.and_then(|account| ends.get(account).copied());
    }
    Ok(())
}

fn record_from(row: &MySqlRow) -> Result<HouseRecord, sqlx::Error> {
    // One that was deleted comes without name.
    let tenant = |id: &str, name: &str, account: &str| {
        let Some(character) = row.try_get::<Option<u32>, _>(id)? else {
            return Ok::<_, sqlx::Error>(None);
        };
        let name = row.try_get::<Option<String>, _>(name)?;
        let account = row.try_get::<Option<u32>, _>(account)?;
        Ok(Some(Tenant {
            character,
            account: account.unwrap_or(0),
            name: name.unwrap_or_default().into(),
        }))
    };
    let offer = match tenant("offer_by", "offer_name", "offer_account")? {
        Some(by) => Some(HouseOffer {
            by,
            price: row.try_get("offer_price")?,
            limit: row.try_get("offer_limit")?,
            guild: row.try_get::<Option<u32>, _>("offer_guild")?.unwrap_or(0),
            accepted: row.try_get("offer_accepted")?,
        }),
        None => None,
    };
    Ok(HouseRecord {
        id: number(row, "id")?,
        owner: tenant("owner_id", "owner_name", "owner_account")?,
        guild: row.try_get::<Option<u32>, _>("guild_id")?.unwrap_or(0),
        offer,
        due: row.try_get("due")?,
        paid_until: row.try_get("paid_until")?,
        warnings: number(row, "warnings")?,
        guests: row.try_get::<String, _>("guests")?.into(),
        subowners: row.try_get::<String, _>("subowners")?.into(),
        doors: Vec::new(),
    })
}

/// Writes a house, except for the items.
pub async fn write(
    connection: &mut MySqlConnection,
    record: &HouseRecord,
) -> Result<(), sqlx::Error> {
    let some = |number: u32| (number != 0).then_some(number);
    let offer = record.offer.as_ref();
    sqlx::query(
        "INSERT INTO houses (id, owner_id, guild_id, paid_until, warnings, guests, subowners, \
         due, offer_by, offer_price, offer_limit, offer_guild, offer_accepted) \
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?) \
         AS new ON DUPLICATE KEY UPDATE owner_id = new.owner_id, guild_id = new.guild_id, \
         paid_until = new.paid_until, warnings = new.warnings, guests = new.guests, \
         subowners = new.subowners, due = new.due, offer_by = new.offer_by, \
         offer_price = new.offer_price, offer_limit = new.offer_limit, \
         offer_guild = new.offer_guild, offer_accepted = new.offer_accepted",
    )
    .bind(record.id)
    .bind(record.owner.as_ref().map(|owner| owner.character))
    .bind(some(record.guild))
    .bind(record.paid_until)
    .bind(record.warnings)
    .bind(record.guests.as_ref())
    .bind(record.subowners.as_ref())
    .bind(record.due)
    .bind(offer.map(|offer| offer.by.character))
    .bind(offer.map_or(0, |offer| offer.price))
    .bind(offer.map_or(0, |offer| offer.limit))
    .bind(offer.and_then(|offer| some(offer.guild)))
    .bind(offer.is_some_and(|offer| offer.accepted))
    .execute(&mut *connection)
    .await?;
    sqlx::query("DELETE FROM house_doors WHERE house_id = ?")
        .bind(record.id)
        .execute(&mut *connection)
        .await?;
    for (door, guests) in &record.doors {
        sqlx::query("INSERT INTO house_doors (house_id, door, guests) VALUES (?, ?, ?)")
            .bind(record.id)
            .bind(door)
            .bind(guests.as_ref())
            .execute(&mut *connection)
            .await?;
    }
    Ok(())
}

pub async fn write_debts(
    connection: &mut MySqlConnection,
    debts: &[(u32, u64)],
) -> Result<(), sqlx::Error> {
    for (account, ends_at) in debts {
        sqlx::query(
            "INSERT INTO house_debts (account_id, ends_at) VALUES (?, ?) \
             AS new ON DUPLICATE KEY UPDATE ends_at = new.ends_at",
        )
        .bind(account)
        .bind(ends_at)
        .execute(&mut *connection)
        .await?;
    }
    Ok(())
}
