// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The list of friends of an account.

use sqlx::{MySql, MySqlConnection, QueryBuilder};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredFriend {
    pub character: u32,
    pub name: String,
    pub description: String,
    pub icon: u8,
    pub notify: bool,
    /// One bit for each group, the first one for group 1.
    pub groups: u8,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredFriends {
    pub list: Vec<StoredFriend>,
    /// Groups the account made, with their numbers.
    pub groups: Vec<(u8, String)>,
}

/// Those of the account of a character.
pub(crate) async fn read(
    connection: &mut MySqlConnection,
    character: u32,
) -> Result<StoredFriends, sqlx::Error> {
    type Row = (u32, String, String, u8, u8, u8);
    // The name it has now, if it is known here.
    let list: Vec<Row> = sqlx::query_as(
        "SELECT friends.character_id, COALESCE(now.name, friends.name), friends.description, \
         friends.icon, friends.notify, friends.in_groups FROM characters AS own \
         JOIN account_friends AS friends ON friends.account_id = own.account_id \
         LEFT JOIN characters AS now ON now.id = friends.character_id \
         WHERE own.id = ? ORDER BY friends.character_id",
    )
    .bind(character)
    .fetch_all(&mut *connection)
    .await?;
    let groups = sqlx::query_as(
        "SELECT made.number, made.name FROM characters AS own \
         JOIN account_friend_groups AS made ON made.account_id = own.account_id \
         WHERE own.id = ? ORDER BY made.number",
    )
    .bind(character)
    .fetch_all(connection)
    .await?;
    let list = list.into_iter();
    let list = list.map(
        |(character, name, description, icon, notify, groups)| StoredFriend {
            character,
            name,
            description,
            icon,
            notify: notify != 0,
            groups,
        },
    );
    Ok(StoredFriends {
        list: list.collect(),
        groups,
    })
}

/// Puts a list in the place of the one the account of a character had.
pub(crate) async fn write(
    connection: &mut MySqlConnection,
    character: u32,
    friends: &StoredFriends,
) -> Result<(), sqlx::Error> {
    let account: u32 = sqlx::query_scalar("SELECT account_id FROM characters WHERE id = ?")
        .bind(character)
        .fetch_one(&mut *connection)
        .await?;
    for delete in [
        "DELETE FROM account_friends WHERE account_id = ?",
        "DELETE FROM account_friend_groups WHERE account_id = ?",
    ] {
        sqlx::query(delete)
            .bind(account)
            .execute(&mut *connection)
            .await?;
    }
    if !friends.list.is_empty() {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO account_friends (account_id, character_id, name, description, icon, \
             notify, in_groups) ",
        );
        query.push_values(&friends.list, |mut row, friend| {
            row.push_bind(account)
                .push_bind(friend.character)
                .push_bind(friend.name.clone())
                .push_bind(friend.description.clone())
                .push_bind(friend.icon)
                .push_bind(friend.notify)
                .push_bind(friend.groups);
        });
        query.build().execute(&mut *connection).await?;
    }
    if !friends.groups.is_empty() {
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO account_friend_groups (account_id, number, name) ",
        );
        query.push_values(&friends.groups, |mut row, (number, name)| {
            row.push_bind(account)
                .push_bind(*number)
                .push_bind(name.clone());
        });
        query.build().execute(connection).await?;
    }
    Ok(())
}
