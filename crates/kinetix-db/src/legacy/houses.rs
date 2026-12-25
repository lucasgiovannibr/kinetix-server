// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Houses of the old database, with everything on their floor.

use std::collections::BTreeMap;

use kinetix_core::{HouseOffer, HouseRecord, HouseState, ItemPlace, Position, StoredItem, Tenant};
use sqlx::{MySqlPool, Row};

use super::{Blob, Damage, ImportError, attributes_before};
use crate::character::number;

const GUESTS: i64 = 0x100;
const SUBOWNERS: i64 = 0x101;
/// States of a house: for auction and being handed over.
const AVAILABLE: u8 = 0;
const TRANSFER: u8 = 3;
/// Containers inside containers. More than any player can make by hand.
const DEEPEST: u8 = 100;

/// Reads every house. `next_id` gives a new number to each item.
pub async fn read(
    old: &MySqlPool,
    mut next_id: impl FnMut() -> u64,
) -> Result<Vec<HouseState>, ImportError> {
    let rows = sqlx::query(
        "SELECT houses.*, COALESCE(guildid, 0) AS guild, \
         COALESCE(transfer_status, 0) AS accepted FROM houses ORDER BY id",
    )
    .fetch_all(old)
    .await?;
    let mut houses = BTreeMap::new();
    // Names and accounts are read with the characters.
    let tenant = |character| Tenant {
        character,
        ..Tenant::default()
    };
    for row in &rows {
        let state: u8 = number(row, "state")?;
        let owner: u32 = number(row, "owner")?;
        let bidder: u32 = number(row, "bidder")?;
        let sold = if owner == 0 { AVAILABLE } else { TRANSFER };
        let accepted: i64 = number(row, "accepted")?;
        let offer = (bidder != 0 && state == sold)
            .then(|| {
                Ok::<_, sqlx::Error>(HouseOffer {
                    by: tenant(bidder),
                    price: match owner {
                        0 => number(row, "highest_bid")?,
                        _ => number(row, "internal_bid")?,
                    },
                    limit: number(row, "internal_bid")?,
                    // Not in the tables made by the website.
                    guild: match number(row, "bid_guild") {
                        Err(sqlx::Error::ColumnNotFound(_)) => 0,
                        guild => guild?,
                    },
                    accepted: owner == 0 || accepted != 0,
                })
            })
            .transpose()?;
        let leaves = owner != 0 && state > TRANSFER;
        let due: i64 = number(row, "bid_end_date")?;
        let id = number(row, "id")?;
        let record = HouseRecord {
            id,
            owner: (owner != 0).then(|| tenant(owner)),
            guild: match owner {
                0 => 0,
                _ => number(row, "guild")?,
            },
            due: match offer.is_some() || leaves {
                true => u64::try_from(due).unwrap_or(0),
                false => 0,
            },
            offer,
            paid_until: number(row, "paid")?,
            warnings: number::<i64>(row, "warnings")?
                .clamp(0, 7)
                .try_into()
                .unwrap_or(0),
            ..HouseRecord::default()
        };
        let items = Vec::new();
        houses.insert(id, HouseState { record, items });
    }
    // Nobody lives in the others, so nobody would miss it.
    let owned = |house: &&mut HouseState| house.record.owner.is_some();
    let lists = sqlx::query("SELECT house_id, listid, list FROM house_lists ORDER BY listid")
        .fetch_all(old)
        .await?;
    for row in &lists {
        let house = houses.get_mut(&number(row, "house_id")?);
        let Some(house) = house.filter(owned) else {
            continue;
        };
        let text: Box<str> = row.try_get::<String, _>("list")?.into();
        match number::<i64>(row, "listid")? {
            GUESTS => house.record.guests = text,
            SUBOWNERS => house.record.subowners = text,
            door => {
                if let Ok(door) = u8::try_from(door) {
                    house.record.doors.push((door, text));
                }
            }
        }
    }
    let tiles = sqlx::query("SELECT house_id, data FROM tile_store")
        .fetch_all(old)
        .await?;
    for row in &tiles {
        let id: u32 = number(row, "house_id")?;
        let Some(house) = houses.get_mut(&id).filter(owned) else {
            continue;
        };
        let tile: Vec<u8> = row.try_get("data")?;
        let items = tile_from(&tile, &mut next_id);
        let items = items.map_err(|damage| ImportError::DamagedHouse(id, format!("{damage:?}")))?;
        house.items.extend(items);
    }
    Ok(houses.into_values().collect())
}

/// Reads the items of a tile, from the bottom up.
fn tile_from(blob: &[u8], next_id: &mut impl FnMut() -> u64) -> Result<Vec<StoredItem>, Damage> {
    let mut blob = Blob(blob);
    let x = u16::from_le_bytes(blob.take()?);
    let y = u16::from_le_bytes(blob.take()?);
    let [z] = blob.take()?;
    let count = u32::from_le_bytes(blob.take()?);
    let mut items = Vec::new();
    let place = ItemPlace::Tile(Position::new(x, y, z));
    items_from(&mut blob, count, (place, 0), next_id, &mut items)?;
    // They were written from the last one to the first.
    items.reverse();
    Ok(items)
}

fn items_from(
    blob: &mut Blob<'_>,
    count: u32,
    (place, depth): (ItemPlace, u8),
    next_id: &mut impl FnMut() -> u64,
    items: &mut Vec<StoredItem>,
) -> Result<(), Damage> {
    if depth > DEEPEST {
        return Err(Damage::Malformed);
    }
    for _ in 0..count {
        let type_id = u16::from_le_bytes(blob.take()?);
        let id = next_id();
        let (amount, attributes, contents) = attributes_before(blob)?;
        items.push(StoredItem {
            id,
            place,
            type_id,
            count: amount.unwrap_or(1),
            attributes: (!attributes.is_empty()).then(|| Box::new(attributes)),
        });
        if let Some(contents) = contents {
            let inside = (ItemPlace::Inside(id), depth + 1);
            items_from(blob, contents, inside, next_id, items)?;
            if blob.take()? != [0] {
                return Err(Damage::Malformed);
            }
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn a_tile_is_read_from_the_bottom_up() {
        // A bag with 5 coins under 2 more, and a door before it.
        let tile = [
            &[10, 0, 20, 0, 7, 2, 0, 0, 0][..],
            &[0x26, 0x0B, 23, 2, 0, 0, 0],
            &[0xD7, 0x0B, 15, 5, 0],
            &[0xD7, 0x0B, 15, 2, 0],
            &[0],
            &[0x64, 0, 14, 3, 0],
        ]
        .concat();
        let mut last = 0;
        let mut next = || {
            last += 1;
            last
        };
        let items = tile_from(&tile, &mut next).unwrap();
        let floor = ItemPlace::Tile(Position::new(10, 20, 7));
        let shown: Vec<_> = items
            .iter()
            .map(|item| (item.place, item.type_id, item.count))
            .collect();
        let expected = [
            (floor, 100, 1),
            (ItemPlace::Inside(1), 3031, 2),
            (ItemPlace::Inside(1), 3031, 5),
            (floor, 2854, 1),
        ];
        assert_eq!(shown, expected);
    }

    proptest! {
        #[test]
        fn damaged_tiles_never_panic(blob in proptest::collection::vec(any::<u8>(), 0..80)) {
            let _ = tile_from(&blob, &mut || 1);
        }
    }
}
