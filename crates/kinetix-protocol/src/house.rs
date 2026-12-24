// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Houses: the lists of who may come in, and the auctions of the Cyclopedia.

use crate::wire::{Reader, WireError, Writer};

/// What a player wants to do with houses. Those are the numbers the client
/// knows them by.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HouseAction {
    /// The houses of a town, or those one has to do with if it is empty.
    List(String),
    Bid {
        house: u32,
        limit: u64,
    },
    MoveOut {
        house: u32,
        /// Unix time.
        date: u32,
    },
    Transfer {
        house: u32,
        date: u32,
        to: String,
        price: u64,
    },
    KeepInstead(u32),
    CancelTransfer(u32),
    Accept(u32),
    Reject(u32),
}

impl HouseAction {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => Self::List(reader.text()?),
            1 => Self::Bid {
                house: reader.u32()?,
                limit: reader.u64()?,
            },
            2 => Self::MoveOut {
                house: reader.u32()?,
                date: reader.u32()?,
            },
            3 => Self::Transfer {
                house: reader.u32()?,
                date: reader.u32()?,
                to: reader.text()?,
                price: reader.u64()?,
            },
            4 => Self::KeepInstead(reader.u32()?),
            5 => Self::CancelTransfer(reader.u32()?),
            6 => Self::Accept(reader.u32()?),
            7 => Self::Reject(reader.u32()?),
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// How what a player wanted to do with a house ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HouseResult {
    /// Tells whether the player has the best bid now.
    BidMade(bool),
    BidRefused(u8),
    MoveOut(u8),
    Transfer(u8),
    KeepInstead(u8),
    CancelTransfer(u8),
    Accept(u8),
    Reject(u8),
}

/// The numbers of the reasons are those of the client; zero is success.
pub fn house_result(writer: &mut Writer, house: u32, result: HouseResult) {
    writer.u8(0xC3).u32(house);
    let (action, reason) = match result {
        HouseResult::BidMade(best) => {
            // It comes after a zero, for no reason to refuse.
            writer.u8(1).u8(0).bool(!best);
            return;
        }
        HouseResult::BidRefused(reason) => (1, reason),
        HouseResult::MoveOut(reason) => (2, reason),
        HouseResult::Transfer(reason) => (3, reason),
        HouseResult::KeepInstead(reason) => (4, reason),
        HouseResult::CancelTransfer(reason) => (5, reason),
        HouseResult::Accept(reason) => (6, reason),
        HouseResult::Reject(reason) => (7, reason),
    };
    writer.u8(action).u8(reason);
}

/// What a player has and may have.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HouseLimits {
    /// Until when no other house can be had; zero if it can.
    pub debt_until: u32,
    pub houses: u8,
    pub guildhalls: u8,
    pub most_houses: u8,
    pub most_guildhalls: u8,
    pub own: Vec<u32>,
    pub auctioned: Vec<u32>,
}

/// ASSUMED(15.40): the order of the six numbers, as Canary has it. It tells
/// the houses of this world from those of all; the account has only these.
pub fn house_limits(writer: &mut Writer, limits: &HouseLimits) {
    writer
        .u8(0xC6)
        .u32(limits.debt_until)
        .u8(limits.houses)
        .u8(limits.houses)
        .u8(limits.guildhalls)
        .u8(limits.most_houses)
        .u8(limits.most_houses)
        .u8(limits.most_guildhalls);
    let own = limits.own.iter().take(u8::MAX.into());
    writer.u8(u8::try_from(own.len()).unwrap_or(u8::MAX));
    for &house in own {
        writer.u32(house);
    }
    let auctioned = limits.auctioned.iter().take(u16::MAX.into());
    writer.u16(u16::try_from(auctioned.len()).unwrap_or(u16::MAX));
    for &house in auctioned {
        writer.u32(house);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct HouseView<'a> {
    pub id: u32,
    pub state: HouseStatus<'a>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HouseStatus<'a> {
    Auctioned {
        /// Why the player cannot bid; zero if nothing prevents it.
        reason: u8,
        best: Option<BestBid<'a>>,
    },
    Owned {
        owner: &'a str,
        is_own: bool,
        paid_until: u32,
        plans: Plans<'a>,
    },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct BestBid<'a> {
    pub by: &'a str,
    pub ends_at: u32,
    pub price: u64,
    /// Only for whoever made it.
    pub limit: Option<u64>,
}

/// What an owner is about to do.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Plans<'a> {
    Stay,
    Leave {
        date: u32,
    },
    Transfer {
        date: u32,
        to: &'a str,
        price: u64,
        /// Why it cannot be accepted, for the one who gets it.
        reason: Option<u8>,
    },
}

pub fn houses(writer: &mut Writer, houses: &[HouseView<'_>]) {
    let listed = houses.iter().take(u16::MAX.into());
    let count = u16::try_from(listed.len()).unwrap_or(u16::MAX);
    writer.u8(0xC7).u16(count);
    for house in listed {
        // Never closed for repairs.
        writer.u32(house.id).bool(true);
        match &house.state {
            HouseStatus::Auctioned { reason, best } => {
                let limit = best.as_ref().and_then(|best| best.limit);
                let by = best.as_ref().map_or("", |best| best.by);
                writer.u8(0).text(by).bool(limit.is_some()).u8(*reason);
                if let Some(best) = best {
                    writer.u32(best.ends_at).u64(best.price);
                }
                if let Some(limit) = limit {
                    writer.u64(limit);
                }
            }
            HouseStatus::Owned {
                owner,
                is_own,
                paid_until,
                plans,
            } => {
                let state = match plans {
                    Plans::Stay => 2,
                    Plans::Transfer { .. } => 3,
                    Plans::Leave { .. } => 4,
                };
                writer.u8(state).text(owner).u32(*paid_until).bool(*is_own);
                if *is_own {
                    // Nothing prevents leaving nor transferring it.
                    writer.u8(0).u8(0);
                }
                match plans {
                    Plans::Stay => continue,
                    Plans::Leave { date } => {
                        writer.u32(*date);
                    }
                    Plans::Transfer {
                        date,
                        to,
                        price,
                        reason,
                    } => {
                        // ASSUMED(15.40): the flag, always false in Canary.
                        writer.u32(*date).text(to).bool(false).u64(*price);
                        writer.bool(reason.is_some());
                        if let Some(reason) = reason {
                            // Nor rejecting it.
                            writer.u8(*reason).u8(0);
                        }
                    }
                }
                if *is_own {
                    writer.u8(0);
                }
            }
        }
    }
}

/// Opens the window where a list of a house is written. The client sends both
/// numbers back.
pub fn list_editor(writer: &mut Writer, kind: u8, number: u32, text: &str) {
    writer.u8(0x97).u8(kind).u32(number).text(text);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn written(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        // Every message starts after another one.
        let mut writer = Writer::new(0);
        write(&mut writer);
        writer.into_bytes().split_off(1)
    }

    #[test]
    fn a_bid_ends_with_who_is_ahead() {
        let bytes = |result| written(|writer| house_result(writer, 5, result));
        assert_eq!(
            bytes(HouseResult::BidMade(true)),
            [0xC3, 5, 0, 0, 0, 1, 0, 0]
        );
        assert_eq!(
            bytes(HouseResult::BidMade(false)),
            [0xC3, 5, 0, 0, 0, 1, 0, 1]
        );
        assert_eq!(
            bytes(HouseResult::BidRefused(10)),
            [0xC3, 5, 0, 0, 0, 1, 10]
        );
        assert_eq!(bytes(HouseResult::Accept(0)), [0xC3, 5, 0, 0, 0, 6, 0]);
    }

    #[test]
    fn every_state_has_its_own_fields() {
        let bytes = |state| {
            let house = HouseView { id: 1, state };
            // Only what comes after the number of the house.
            written(|writer| houses(writer, &[house])).split_off(8)
        };
        let nobody = HouseStatus::Auctioned {
            reason: 5,
            best: None,
        };
        assert_eq!(bytes(nobody), [0, 0, 0, 0, 5]);
        let best = BestBid {
            by: "A",
            ends_at: 1,
            price: 2,
            limit: Some(3),
        };
        let own = HouseStatus::Auctioned {
            reason: 0,
            best: Some(best),
        };
        let expected = [
            &[0, 1, 0, b'A', 1, 0, 1, 0, 0, 0][..],
            &[2, 0, 0, 0, 0, 0, 0, 0],
            &[3, 0, 0, 0, 0, 0, 0, 0],
        ];
        assert_eq!(bytes(own), expected.concat());
        let owned = |is_own, plans| HouseStatus::Owned {
            owner: "A",
            is_own,
            paid_until: 9,
            plans,
        };
        let stay = bytes(owned(false, Plans::Stay));
        assert_eq!(stay, [2, 1, 0, b'A', 9, 0, 0, 0, 0]);
        let leave = bytes(owned(true, Plans::Leave { date: 7 }));
        assert_eq!(leave, [4, 1, 0, b'A', 9, 0, 0, 0, 1, 0, 0, 7, 0, 0, 0, 0]);
        let transfer = Plans::Transfer {
            date: 7,
            to: "B",
            price: 4,
            reason: Some(9),
        };
        let expected = [
            &[3, 1, 0, b'A', 9, 0, 0, 0, 0][..],
            &[7, 0, 0, 0, 1, 0, b'B', 0],
            &[4, 0, 0, 0, 0, 0, 0, 0, 1, 9, 0],
        ];
        assert_eq!(bytes(owned(false, transfer)), expected.concat());
    }
}
