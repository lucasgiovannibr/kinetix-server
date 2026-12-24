// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The window of the market.

use crate::wire::{Reader, WireError, Writer};

/// A type of item. The tier is there only for what the forge can improve.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Ware {
    pub type_id: u16,
    pub tier: Option<u8>,
}

/// How the client tells an offer from the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferId {
    /// Unix time when it ends, or when it ended.
    pub time: u32,
    pub number: u16,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketAction {
    Leave,
    /// What the player bought and sold.
    ShowHistory,
    ShowOwnOffers,
    Browse(Ware),
    Offer {
        sells: bool,
        ware: Ware,
        amount: u16,
        price: u64,
        anonymous: bool,
    },
    Cancel(OfferId),
    Accept {
        offer: OfferId,
        amount: u16,
    },
}

impl MarketAction {
    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        /// Bytes of an offer after its type and tier.
        const OFFER: usize = 2 + 8 + 1;
        Ok(match opcode {
            0xF4 => Self::Leave,
            0xF5 => match reader.u8()? {
                1 => Self::ShowHistory,
                2 => Self::ShowOwnOffers,
                3 => Self::Browse(ware(reader, 0)?),
                _ => return Err(WireError::InvalidValue),
            },
            0xF6 => Self::Offer {
                sells: match reader.u8()? {
                    0 => false,
                    1 => true,
                    _ => return Err(WireError::InvalidValue),
                },
                ware: ware(reader, OFFER)?,
                amount: reader.u16()?,
                price: reader.u64()?,
                anonymous: reader.u8()? != 0,
            },
            0xF7 => Self::Cancel(offer_id(reader)?),
            0xF8 => Self::Accept {
                offer: offer_id(reader)?,
                amount: reader.u16()?,
            },
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// The client only sends a tier for types that may have one, so whether it is
/// there shows in the length of what is left.
fn ware(reader: &mut Reader<'_>, after: usize) -> Result<Ware, WireError> {
    let type_id = reader.u16()?;
    let has_tier = reader.rest().len() > after;
    let tier = if has_tier { Some(reader.u8()?) } else { None };
    Ok(Ware { type_id, tier })
}

fn offer_id(reader: &mut Reader<'_>) -> Result<OfferId, WireError> {
    Ok(OfferId {
        time: reader.u32()?,
        number: reader.u16()?,
    })
}

fn write_ware(writer: &mut Writer, ware: Ware) {
    writer.u16(ware.type_id);
    if let Some(tier) = ware.tier {
        writer.u8(tier);
    }
}

/// Opens the market, or updates what the player can sell in it.
pub fn market(writer: &mut Writer, own_offers: u8, goods: &[(Ware, u16)]) {
    let count = u16::try_from(goods.len()).unwrap_or(u16::MAX);
    writer.u8(0xF6).u8(own_offers).u16(count);
    for &(ware, amount) in goods.iter().take(count.into()) {
        write_ware(writer, ware);
        writer.u16(amount);
    }
}

pub fn market_left(writer: &mut Writer) {
    writer.u8(0xF7);
}

/// What offers accepted in a day were worth.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct MarketDayView {
    pub deals: u32,
    pub total: u64,
    pub highest: u64,
    pub lowest: u64,
}

/// How many details the client expects, each one a text.
pub const MARKET_DETAILS: usize = 26;

/// Details of a type, in the order of the client: armor, attack, places
/// inside, defense, description, duration, protection, level, magic level,
/// vocations, words of a rune, skills, charges, kind of weapon, weight,
/// augments, places for imbuements, magic shield, cleave, reflection, perfect
/// shot, classification, elemental bond, mantra, effect of an imbuement and
/// tier. Then, the days it was bought and sold.
pub fn market_details(
    writer: &mut Writer,
    ware: Ware,
    details: [&str; MARKET_DETAILS],
    days: [&[MarketDayView]; 2],
) {
    writer.u8(0xF8);
    write_ware(writer, ware);
    for detail in details {
        writer.text(detail);
    }
    for days in days {
        let count = u8::try_from(days.len()).unwrap_or(u8::MAX);
        writer.u8(count);
        for day in days.iter().take(count.into()) {
            writer.u32(day.deals).u64(day.total);
            writer.u64(day.highest).u64(day.lowest);
        }
    }
}

/// How an offer is, or how it ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum OfferState {
    Active = 0,
    Cancelled = 1,
    Expired = 2,
    Accepted = 3,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OfferView<'a> {
    pub id: OfferId,
    pub ware: Ware,
    pub amount: u16,
    pub price: u64,
    /// Only shown when looking at a type.
    pub by: &'a str,
    /// Only shown in the history.
    pub state: OfferState,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MarketPage {
    History,
    OwnOffers,
    Type(Ware),
}

/// The offers to buy and to sell in a page of the market.
pub fn market_offers(writer: &mut Writer, page: MarketPage, offers: [&[OfferView<'_>]; 2]) {
    writer.u8(0xF9);
    match page {
        MarketPage::History => writer.u8(1),
        MarketPage::OwnOffers => writer.u8(2),
        MarketPage::Type(_) => writer.u8(3),
    };
    if let MarketPage::Type(ware) = page {
        write_ware(writer, ware);
    }
    for offers in offers {
        writer.u32(u32::try_from(offers.len()).unwrap_or(u32::MAX));
        for offer in offers {
            writer.u32(offer.id.time).u16(offer.id.number);
            if !matches!(page, MarketPage::Type(_)) {
                write_ware(writer, offer.ware);
            }
            writer.u16(offer.amount).u64(offer.price);
            match page {
                MarketPage::History => writer.u8(offer.state as u8),
                MarketPage::OwnOffers => writer,
                MarketPage::Type(_) => writer.text(offer.by),
            };
        }
    }
}

/// What types are worth in the market.
pub fn market_prices(writer: &mut Writer, prices: &[(Ware, u64)]) {
    let count = u16::try_from(prices.len()).unwrap_or(u16::MAX);
    writer.u8(0xCD).u16(count);
    for &(ware, price) in prices.iter().take(count.into()) {
        write_ware(writer, ware);
        writer.u64(price);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const PLAIN: Ware = Ware {
        type_id: 0x0102,
        tier: None,
    };
    const TIERED: Ware = Ware {
        type_id: 0x0102,
        tier: Some(3),
    };

    fn read(bytes: &[u8]) -> Result<MarketAction, WireError> {
        let (opcode, rest) = bytes.split_first().unwrap();
        MarketAction::read(*opcode, &mut Reader::new(rest))
    }

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layouts read from the 15.40 client (`MARKETBROWSE`, `MARKETCREATE`).
    #[test]
    fn a_tier_is_there_only_for_some_types() {
        assert_eq!(read(&[0xF5, 3, 2, 1]), Ok(MarketAction::Browse(PLAIN)));
        assert_eq!(read(&[0xF5, 3, 2, 1, 3]), Ok(MarketAction::Browse(TIERED)));
        let offer = |ware| {
            Ok(MarketAction::Offer {
                sells: true,
                ware,
                amount: 5,
                price: 7,
                anonymous: true,
            })
        };
        let rest = [5, 0, 7, 0, 0, 0, 0, 0, 0, 0, 1];
        let plain = [&[0xF6, 1, 2, 1][..], &rest].concat();
        assert_eq!(read(&plain), offer(PLAIN));
        let tiered = [&[0xF6, 1, 2, 1, 3][..], &rest].concat();
        assert_eq!(read(&tiered), offer(TIERED));
        assert_eq!(read(&plain[..9]), Err(WireError::Truncated));
        assert_eq!(read(&[0xF5, 4]), Err(WireError::InvalidValue));
    }

    /// Layout read from the 15.40 client (`MARKETBROWSE`).
    #[test]
    fn each_page_tells_something_else_about_its_offers() {
        let offer = OfferView {
            id: OfferId { time: 9, number: 1 },
            ware: TIERED,
            amount: 2,
            price: 5,
            by: "A",
            state: OfferState::Expired,
        };
        let start = [9, 0, 0, 0, 1, 0];
        let ware = [2, 1, 3];
        let units = [2, 0, 5, 0, 0, 0, 0, 0, 0, 0];
        let page = |page| bytes(|it| market_offers(it, page, [&[offer], &[]]));
        let one = [1, 0, 0, 0];
        let none = [0; 4];
        let history = [&[0xF9, 1][..], &one, &start, &ware, &units, &[2], &none];
        assert_eq!(page(MarketPage::History), history.concat());
        let own = [&[0xF9, 2][..], &one, &start, &ware, &units, &none];
        assert_eq!(page(MarketPage::OwnOffers), own.concat());
        let of_type = [
            &[0xF9, 3][..],
            &ware,
            &one,
            &start,
            &units,
            &[1, 0, b'A'],
            &none,
        ];
        assert_eq!(page(MarketPage::Type(TIERED)), of_type.concat());
    }

    /// Layout read from the 15.40 client (`MARKETDETAIL`).
    #[test]
    fn details_end_with_the_days() {
        let day = MarketDayView {
            deals: 1,
            ..MarketDayView::default()
        };
        let sent = bytes(|it| market_details(it, PLAIN, [""; MARKET_DETAILS], [&[], &[day]]));
        assert_eq!(sent.len(), 3 + 2 * MARKET_DETAILS + 1 + 1 + 4 + 3 * 8);
        assert_eq!(
            bytes(|it| market(it, 1, &[(TIERED, 4)]))[1..],
            [1, 1, 0, 2, 1, 3, 4, 0]
        );
    }
}
