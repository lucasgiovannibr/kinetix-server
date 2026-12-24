// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Deaths, from the table the old server keeps for its website.

use sqlx::{MySqlPool, Row};

use crate::{StoredChronicle, StoredFall, StoredVictim, character::number};

/// Those of the last days, as the old server shows them.
pub async fn read(old: &MySqlPool, id: u32, name: &str) -> Result<StoredChronicle, sqlx::Error> {
    const MOST: u32 = 200;
    let falls = sqlx::query(
        "SELECT time, level, killed_by, mostdamage_by FROM player_deaths WHERE player_id = ? \
         AND time >= UNIX_TIMESTAMP() - 30 * 86400 ORDER BY time DESC LIMIT ?",
    )
    .bind(id)
    .bind(MOST)
    .fetch_all(old)
    .await?;
    let falls = falls.iter().rev().map(|row| {
        let (by, worst): (String, String) =
            (row.try_get("killed_by")?, row.try_get("mostdamage_by")?);
        let by = match (by.is_empty(), worst.is_empty() || worst == by) {
            (_, true) => by,
            (true, false) => worst,
            (false, false) => format!("{by} and by {worst}"),
        };
        Ok::<_, sqlx::Error>(StoredFall {
            at: number(row, "time")?,
            level: number(row, "level")?,
            by,
        })
    });
    let falls = falls.collect::<Result<_, _>>()?;
    let victims = sqlx::query(
        "SELECT d.time, p.name, d.killed_by, d.unjustified, d.mostdamage_unjustified \
         FROM player_deaths AS d JOIN players AS p ON p.id = d.player_id \
         WHERE ((d.killed_by = ? AND d.is_player = 1) \
         OR (d.mostdamage_by = ? AND d.mostdamage_is_player = 1)) \
         AND d.time >= UNIX_TIMESTAMP() - 70 * 86400 ORDER BY d.time DESC LIMIT ?",
    )
    .bind(name)
    .bind(name)
    .bind(MOST)
    .fetch_all(old)
    .await?;
    let victims = victims.iter().rev().map(|row| {
        let killed: String = row.try_get("killed_by")?;
        let unfair: i64 = if killed == name {
            number(row, "unjustified")?
        } else {
            number(row, "mostdamage_unjustified")?
        };
        Ok::<_, sqlx::Error>(StoredVictim {
            at: number(row, "time")?,
            name: row.try_get("name")?,
            fair: unfair == 0,
        })
    });
    let victims = victims.collect::<Result<_, _>>()?;
    Ok(StoredChronicle { falls, victims })
}
