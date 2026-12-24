// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Friends of an account in the old database.

use sqlx::MySqlPool;

use crate::friends::{StoredFriend, StoredFriends};

/// The first number of a group made by an account, and the last.
const OWN_GROUPS: std::ops::RangeInclusive<u8> = 4..=8;

pub async fn read(old: &MySqlPool, account: u32) -> Result<StoredFriends, sqlx::Error> {
    type Row = (i64, String, String, i64, i64);
    let list: Vec<Row> = sqlx::query_as(
        "SELECT CAST(list.player_id AS SIGNED), players.name, list.description, \
         CAST(list.icon AS SIGNED), CAST(list.notify AS SIGNED) FROM account_viplist AS list \
         JOIN players ON players.id = list.player_id WHERE list.account_id = ? \
         ORDER BY list.player_id",
    )
    .bind(account)
    .fetch_all(old)
    .await?;
    let groups: Vec<(i64, String, i64)> = sqlx::query_as(
        "SELECT CAST(id AS SIGNED), name, CAST(customizable AS SIGNED) FROM account_vipgroups \
         WHERE account_id = ? ORDER BY customizable, id",
    )
    .bind(account)
    .fetch_all(old)
    .await?;
    let members: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT CAST(player_id AS SIGNED), CAST(vipgroup_id AS SIGNED) FROM account_vipgrouplist \
         WHERE account_id = ?",
    )
    .bind(account)
    .fetch_all(old)
    .await?;
    let mut friends = StoredFriends::default();
    // The three first ones were rows like the others.
    let mut numbers = Vec::new();
    let mut own = OWN_GROUPS;
    for (id, name, custom) in groups {
        let number = match name.as_str() {
            _ if custom != 0 => own.next(),
            "Enemies" => Some(1),
            "Friends" => Some(2),
            _ => Some(3),
        };
        let Some(number) = number else { continue };
        numbers.push((id, number));
        if custom != 0 {
            friends.groups.push((number, name));
        }
    }
    for (id, name, description, icon, notify) in list {
        let Ok(character) = u32::try_from(id) else {
            continue;
        };
        let in_groups = members.iter().filter(|member| member.0 == id);
        let bits = in_groups.filter_map(|&(_, group)| {
            let number = numbers.iter().find(|known| known.0 == group)?.1;
            Some(1_u8 << (number - 1))
        });
        friends.list.push(StoredFriend {
            character,
            name,
            description,
            icon: u8::try_from(icon).unwrap_or(0),
            notify: notify != 0,
            groups: bits.fold(0, |all, bit| all | bit),
        });
    }
    Ok(friends)
}
