// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::{Data, StoredItem};
use sqlx::{Row, mysql::MySqlRow};

use crate::{Membership, Progress};

/// A character as stored.
#[derive(Clone, Debug, PartialEq)]
pub struct Character {
    pub id: u32,
    pub account: u32,
    pub name: String,
    /// Unix time when premium ends; in the past, or zero, without premium.
    pub premium_until: u32,
    /// Rank of the account, which belongs to the website too.
    pub rank: u8,
    /// Unix times of the last visit; zeros for who never came.
    pub last_login: u64,
    pub last_logout: u64,
    pub progress: Progress,
    /// Everything worn or carried; containers may come after their contents.
    pub items: Vec<StoredItem>,
    pub guild: Option<Membership>,
    /// The gift it has to get for coming back after a long time.
    pub homecoming: Option<u64>,
    /// What its account has done.
    pub facts: crate::AccountFacts,
    /// Who its account lets see what.
    pub circle: crate::Circle,
    /// What scripts keep about the character.
    pub data: Vec<(String, Data)>,
}

impl Character {
    /// Reads what is in the table of characters.
    pub(crate) fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            id: number(row, "id")?,
            account: number(row, "account_id")?,
            name: row.try_get("name")?,
            premium_until: 0,
            rank: 1,
            last_login: number(row, "last_login")?,
            last_logout: number(row, "last_logout")?,
            progress: Progress::from_row(row)?,
            items: Vec::new(),
            guild: None,
            homecoming: None,
            facts: crate::AccountFacts::default(),
            circle: crate::Circle::default(),
            data: Vec::new(),
        })
    }
}

/// Reads an integer column of any width and sign into the type the game uses.
/// A value that does not fit is an error: guessing would damage the character.
pub fn number<T>(row: &MySqlRow, column: &str) -> Result<T, sqlx::Error>
where
    T: TryFrom<i128>,
{
    use sqlx::{Column, TypeInfo};
    let unsigned = row
        .try_column(column)?
        .type_info()
        .name()
        .ends_with("UNSIGNED");
    let value = if unsigned {
        i128::from(row.try_get_unchecked::<u64, _>(column)?)
    } else {
        i128::from(row.try_get_unchecked::<i64, _>(column)?)
    };
    T::try_from(value).map_err(|_| invalid(column, &format!("{value} is out of range")))
}

pub fn invalid(column: &str, reason: &str) -> sqlx::Error {
    sqlx::Error::ColumnDecode {
        index: column.to_owned(),
        source: reason.into(),
    }
}
