// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The window of the Exaltation Forge.

use crate::wire::{Reader, WireError, Writer};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForgeRequest {
    Fuse {
        converges: bool,
        first: u16,
        tier: u8,
        second: u16,
        /// Cores for it to work and not to lose the tier.
        luck_core: bool,
        safety_core: bool,
    },
    Transfer {
        converges: bool,
        from: u16,
        tier: u8,
        to: u16,
    },
    MakeSlivers,
    MakeCore,
    RaiseLimit,
}

impl ForgeRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match reader.u8()? {
            0 => {
                let converges = reader.u8()? != 0;
                let (first, tier, second) = (reader.u16()?, reader.u8()?, reader.u16()?);
                // A convergence always works, so no cores are offered.
                let mut core = || Ok::<_, WireError>(!converges && reader.u8()? != 0);
                Self::Fuse {
                    converges,
                    first,
                    tier,
                    second,
                    luck_core: core()?,
                    safety_core: core()?,
                }
            }
            1 => Self::Transfer {
                converges: reader.u8()? != 0,
                from: reader.u16()?,
                tier: reader.u8()?,
                to: reader.u16()?,
            },
            2 => Self::MakeSlivers,
            3 => Self::MakeCore,
            4 => Self::RaiseLimit,
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// What getting to a tier costs: gold, cores and gold for each convergence.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TierPrice {
    pub gold: u64,
    pub cores: u8,
    pub converged_fusion: u64,
    pub converged_transfer: u64,
}

/// Prices of the classes, from tier 1 on, and the steps of the dust limit.
/// The last class has every tier, so it tells what does not depend on it.
pub fn forge_prices(writer: &mut Writer, classes: &[(u8, Vec<TierPrice>)], level: u8) {
    let count = |length: usize| u8::try_from(length).unwrap_or(u8::MAX);
    writer.u8(0x86).u8(count(classes.len()));
    for (class, prices) in classes {
        writer.u8(*class).u8(count(prices.len()));
        for (tier, price) in (0..).zip(prices) {
            writer.u8(tier).u64(price.gold);
        }
    }
    let every = classes.last().map_or(&[][..], |(_, prices)| prices);
    writer.u8(count(every.len()));
    for (tier, price) in (1..).zip(every) {
        writer.u8(tier).u8(price.cores);
    }
    writer.u8(count(every.len()));
    for (tier, price) in (0..).zip(every) {
        writer.u8(tier).u64(price.converged_fusion);
    }
    writer.u8(count(every.len()));
    for (tier, price) in (1..).zip(every) {
        writer.u8(tier).u64(price.converged_transfer);
    }
    writer.u8(level);
}

/// Items that are alike: type, tier and how many.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForgeItem {
    pub type_id: u16,
    pub tier: u8,
    pub units: u16,
}

/// Who gives a tier and who can take it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForgeGroup {
    pub givers: Vec<ForgeItem>,
    pub takers: Vec<ForgeItem>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForgeView {
    pub fusions: Vec<ForgeItem>,
    /// One list for each place of the body.
    pub converged_fusions: Vec<Vec<ForgeItem>>,
    pub transfers: Vec<ForgeGroup>,
    pub converged_transfers: Vec<ForgeGroup>,
    /// Steps of the dust limit.
    pub level: u8,
}

fn item(writer: &mut Writer, item: &ForgeItem) {
    writer.u16(item.type_id).u8(item.tier).u16(item.units);
}

fn groups(writer: &mut Writer, groups: &[ForgeGroup]) {
    let count = u8::try_from(groups.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    let length = |list: &[ForgeItem]| u16::try_from(list.len()).unwrap_or(u16::MAX);
    for group in groups.iter().take(count.into()) {
        writer.u16(length(&group.givers));
        for giver in &group.givers {
            item(writer, giver);
        }
        writer.u16(length(&group.takers));
        for taker in &group.takers {
            writer.u16(taker.type_id).u16(taker.units);
        }
    }
}

/// Opens the window with what can be used.
pub fn forge(writer: &mut Writer, view: &ForgeView) {
    writer.u8(0x87);
    writer.u16(u16::try_from(view.fusions.len()).unwrap_or(u16::MAX));
    for fusion in &view.fusions {
        // Each one only goes with others like it.
        item(writer.u8(1), fusion);
    }
    let count = u16::try_from(view.converged_fusions.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for place in &view.converged_fusions {
        let count = u8::try_from(place.len()).unwrap_or(u8::MAX);
        writer.u8(count);
        for fusion in place.iter().take(count.into()) {
            item(writer, fusion);
        }
    }
    groups(writer, &view.transfers);
    groups(writer, &view.converged_transfers);
    writer.u8(view.level);
}

pub fn forge_closed(writer: &mut Writer) {
    writer.u8(0x89);
}

/// What came of a fusion or a transfer.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ForgeResult {
    pub transfers: bool,
    pub converges: bool,
    pub worked: bool,
    /// The two items with their tiers.
    pub left: (u16, u8),
    pub right: (u16, u8),
    /// As the client numbers them, and how many cores were spared.
    pub luck: u8,
    pub cores: u8,
}

pub fn forge_result(writer: &mut Writer, result: &ForgeResult) {
    writer
        .u8(0x8A)
        .bool(result.transfers)
        .bool(result.converges);
    writer.bool(result.worked);
    for (type_id, tier) in [result.left, result.right] {
        writer.u16(type_id).u8(tier);
    }
    writer.u8(result.luck);
    match result.luck {
        2 => {
            writer.u8(result.cores);
        }
        4..=8 => {
            writer.u16(result.left.0).u8(result.left.1);
        }
        _ => {}
    }
}

/// An entry of the history: when, the kind of work, what is told and whether
/// it was lucky.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ForgeEntry {
    pub at: u32,
    pub work: u8,
    pub text: String,
    pub lucky: bool,
}

/// One page of the history, the first being zero.
pub fn forge_history(writer: &mut Writer, page: u16, pages: u16, entries: &[ForgeEntry]) {
    writer.u8(0x88).u16(page).u16(pages);
    let count = u8::try_from(entries.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for entry in entries.iter().take(count.into()) {
        writer.u32(entry.at).u8(entry.work).text(&entry.text);
        writer.bool(entry.lucky);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layouts read from the 15.40 client (`EXALTATIONBASEDATA`,
    /// `EXALTATIONDIALOGREFRESH`, `EXALTATIONRESULT`, `EXALTATIONHISTORY`).
    #[test]
    fn the_window_has_the_exact_bytes() {
        let price = |gold| TierPrice {
            gold,
            cores: 9,
            converged_fusion: 1,
            converged_transfer: 2,
        };
        let classes = [(1, vec![price(5)]), (4, vec![price(6), price(7)])];
        let sent = bytes(|w| forge_prices(w, &classes, 3));
        assert_eq!(
            sent.len(),
            1 + 1 + 2 + 9 + 2 + 18 + 1 + 4 + 1 + 18 + 1 + 18 + 1
        );
        assert_eq!(&sent[..6], [0x86, 2, 1, 1, 0, 5]);
        assert_eq!(&sent[33..38], [2, 1, 9, 2, 9]);

        let one = |type_id, tier| ForgeItem {
            type_id,
            tier,
            units: 2,
        };
        let group = ForgeGroup {
            givers: vec![one(5, 2)],
            takers: vec![one(6, 0)],
        };
        let view = ForgeView {
            fusions: vec![one(3, 1)],
            converged_fusions: vec![vec![one(4, 0)]],
            transfers: vec![group],
            converged_transfers: Vec::new(),
            level: 7,
        };
        assert_eq!(
            bytes(|w| forge(w, &view)),
            [
                0x87, 1, 0, 1, 3, 0, 1, 2, 0, 1, 0, 1, 4, 0, 0, 2, 0, 1, 1, 0, 5, 0, 2, 2, 0, 1, 0,
                6, 0, 2, 0, 0, 7
            ]
        );
        let mut result = ForgeResult {
            worked: true,
            left: (3, 1),
            right: (3, 2),
            luck: 2,
            cores: 1,
            ..ForgeResult::default()
        };
        assert_eq!(
            bytes(|w| forge_result(w, &result)),
            [0x8A, 0, 0, 1, 3, 0, 1, 3, 0, 2, 2, 1]
        );
        result.luck = 5;
        assert_eq!(bytes(|w| forge_result(w, &result)).len(), 14);
        let entry = ForgeEntry {
            at: 1,
            work: 3,
            text: "x".into(),
            lucky: true,
        };
        assert_eq!(
            bytes(|w| forge_history(w, 0, 1, &[entry])),
            [0x88, 0, 0, 1, 0, 1, 1, 0, 0, 0, 3, 1, 0, b'x', 1]
        );
    }

    #[test]
    fn requests_are_read_whole() {
        let read = |bytes: &[u8]| ForgeRequest::read(&mut Reader::new(bytes));
        assert_eq!(
            read(&[0, 0, 3, 0, 1, 3, 0, 1, 0]).unwrap(),
            ForgeRequest::Fuse {
                converges: false,
                first: 3,
                tier: 1,
                second: 3,
                luck_core: true,
                safety_core: false,
            }
        );
        // No cores when it converges.
        assert!(read(&[0, 1, 3, 0, 1, 3, 0]).is_ok());
        assert!(read(&[0, 0, 3, 0, 1, 3, 0]).is_err());
        assert!(read(&[1, 0, 3, 0, 1, 3, 0]).is_ok());
        assert!(read(&[5]).is_err());
    }
}
