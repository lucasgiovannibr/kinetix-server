// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Shortcuts for items: hotkeys, sorting, quick loot and the depot search.

use kinetix_core::{Position, Spot};

use crate::{
    ItemView,
    client::spot,
    wire::{Reader, WireError, Writer},
};

/// An item a player points to: where, its type and its place in the stack.
pub type Target = (Spot, u16, u8);

pub(crate) fn target(reader: &mut Reader<'_>) -> Result<Target, WireError> {
    Ok((spot(reader)?, reader.u16()?, reader.u8()?))
}

/// The tier comes only for types that have one.
fn with_tier(reader: &mut Reader<'_>) -> Result<(u16, Option<u8>), WireError> {
    let type_id = reader.u16()?;
    let tier = match reader.rest().is_empty() {
        true => None,
        false => Some(reader.u8()?),
    };
    Ok((type_id, tier))
}

/// Which of the containers of a category: for loot, or for the rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Assigned {
    pub category: u8,
    pub for_loot: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Handling {
    Equip {
        type_id: u16,
        tier: Option<u8>,
    },
    Rotate(Target),
    /// The criterion, from 0 to 7, containers first and nested ones too.
    Sort {
        window: u8,
        criterion: u8,
        containers_first: bool,
        nested: bool,
    },
    /// Sends what a window shows to the containers chosen for it.
    Distribute {
        window: u8,
        nested: bool,
    },
    Browse(Position),
    Loot {
        target: Target,
        around: bool,
    },
    Assign(Assigned, Target),
    Unassign(Assigned),
    OpenAssigned(Assigned),
    /// Whether the main backpack takes what no other container does.
    Fallback(bool),
    /// Takes only what is listed, or everything but that.
    LootList {
        only_listed: bool,
        types: Vec<u16>,
    },
    OpenSearch,
    CloseSearch,
    Search {
        type_id: u16,
        tier: u8,
    },
    OpenFound {
        in_inbox: bool,
        index: u8,
    },
    Retrieve {
        type_id: u16,
        tier: u8,
        from_inbox: bool,
    },
}

impl Handling {
    /// Whether [`read`](Self::read) knows an opcode.
    pub(crate) const fn knows(opcode: u8) -> bool {
        matches!(
            opcode,
            0x29 | 0x75 | 0x77 | 0x85 | 0x8F..=0x95 | 0xCB | 0xFF
        )
    }

    pub(crate) fn read(opcode: u8, reader: &mut Reader<'_>) -> Result<Self, WireError> {
        Ok(match opcode {
            0x29 => {
                let type_id = reader.u16()?;
                // One byte more when the type has tiers.
                let tier = if reader.rest().len() > 1 {
                    reader.u8()?
                } else {
                    0
                };
                Self::Retrieve {
                    type_id,
                    tier,
                    from_inbox: reader.u8()? != 1,
                }
            }
            0x75 => {
                let window = reader.u8()?;
                match reader.u8()? {
                    0 => Self::Sort {
                        window,
                        criterion: reader.u8()?,
                        containers_first: reader.u8()? != 0,
                        nested: reader.u8()? != 0,
                    },
                    1 => Self::Distribute {
                        window,
                        nested: reader.u8()? != 0,
                    },
                    _ => return Err(WireError::InvalidValue),
                }
            }
            0x77 => {
                let (type_id, tier) = with_tier(reader)?;
                Self::Equip { type_id, tier }
            }
            0x85 => Self::Rotate(target(reader)?),
            0x8F => match reader.u8()? {
                around @ (0 | 1) => Self::Loot {
                    target: target(reader)?,
                    around: around == 1,
                },
                // Everything around, wherever the player clicked.
                2 => Self::Loot {
                    target: (Spot::Body(0), 0, 0),
                    around: true,
                },
                _ => return Err(WireError::InvalidValue),
            },
            0x90 => {
                let action = reader.u8()?;
                if action == 3 {
                    return Ok(Self::Fallback(reader.u8()? != 0));
                }
                let assigned = Assigned {
                    category: reader.u8()?,
                    for_loot: action < 3,
                };
                match action {
                    0 | 4 => Self::Assign(assigned, target(reader)?),
                    1 | 5 => Self::Unassign(assigned),
                    2 | 6 => Self::OpenAssigned(assigned),
                    _ => return Err(WireError::InvalidValue),
                }
            }
            0x91 => {
                let only_listed = reader.u8()? != 0;
                let count = reader.u16()?;
                let types = (0..count).map(|_| reader.u16());
                Self::LootList {
                    only_listed,
                    types: types.collect::<Result<_, _>>()?,
                }
            }
            0x92 => Self::OpenSearch,
            0x93 => Self::CloseSearch,
            0x94 => {
                let (type_id, tier) = with_tier(reader)?;
                Self::Search {
                    type_id,
                    tier: tier.unwrap_or(0),
                }
            }
            0x95 => match spot(reader)? {
                Spot::Found { in_inbox, index } => Self::OpenFound { in_inbox, index },
                _ => return Err(WireError::InvalidValue),
            },
            0xCB => {
                let position = Position::new(reader.u16()?, reader.u16()?, reader.u8()?);
                Self::Browse(position)
            }
            0xFF => Self::Loot {
                target: target(reader)?,
                around: false,
            },
            _ => return Err(WireError::InvalidValue),
        })
    }
}

/// Containers chosen for each category: the type of the one for loot and of
/// the one for the rest, zero for none.
pub fn assigned_containers(writer: &mut Writer, uses_main: bool, chosen: &[(u8, u16, u16)]) {
    let count = u8::try_from(chosen.len()).unwrap_or(u8::MAX);
    writer.u8(0xC0).bool(uses_main).u8(count);
    for &(category, loot, rest) in chosen.iter().take(count.into()) {
        writer.u8(category).u16(loot).u16(rest);
    }
}

/// An item taken from a corpse with one click, for the hunt analyser.
pub fn looted(writer: &mut Writer, item: ItemView, name: &str) {
    writer.u8(0xCF).item(item).text(name);
}

/// Types in the depot: the tier, for those that have one, and how many.
pub fn depot_list(writer: &mut Writer, list: &[(u16, Option<u8>, u32)]) {
    let count = u16::try_from(list.len()).unwrap_or(u16::MAX);
    writer.u8(0x94).u16(count);
    for &(type_id, tier, units) in list.iter().take(count.into()) {
        writer.u16(type_id);
        if let Some(tier) = tier {
            writer.u8(tier);
        }
        writer.u16(u16::try_from(units).unwrap_or(u16::MAX));
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FoundView {
    pub type_id: u16,
    pub tier: Option<u8>,
    /// Units there are, and what is shown of them.
    pub depot: (u32, Vec<ItemView>),
    pub inbox: (u32, Vec<ItemView>),
    pub stash: u32,
}

pub fn found_in_depot(writer: &mut Writer, found: &FoundView) {
    writer.u8(0x99).u16(found.type_id);
    if let Some(tier) = found.tier {
        writer.u8(tier);
    }
    for (units, items) in [&found.depot, &found.inbox] {
        let count = u8::try_from(items.len()).unwrap_or(u8::MAX);
        writer.u32(*units).u8(count);
        for item in items.iter().take(count.into()) {
            writer.item(*item);
        }
    }
    writer.bool(found.stash > 0);
    if found.stash > 0 {
        writer.u16(found.type_id).u32(found.stash);
    }
}

pub fn depot_search_closed(writer: &mut Writer) {
    writer.u8(0x9A);
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used)]
    use super::*;

    fn read(bytes: &[u8]) -> Result<Handling, WireError> {
        let mut reader = Reader::new(bytes);
        let opcode = reader.u8()?;
        assert!(Handling::knows(opcode));
        Handling::read(opcode, &mut reader)
    }

    /// Layouts read from the 15.40 client.
    #[test]
    fn requests_are_read() {
        assert_eq!(
            read(&[0x77, 5, 1]),
            Ok(Handling::Equip {
                type_id: 261,
                tier: None
            })
        );
        assert_eq!(
            read(&[0x77, 5, 1, 3]),
            Ok(Handling::Equip {
                type_id: 261,
                tier: Some(3)
            })
        );
        assert_eq!(
            read(&[0x29, 5, 1, 3, 1]),
            Ok(Handling::Retrieve {
                type_id: 261,
                tier: 3,
                from_inbox: false
            })
        );
        assert_eq!(
            read(&[0x29, 5, 1, 0]),
            Ok(Handling::Retrieve {
                type_id: 261,
                tier: 0,
                from_inbox: true
            })
        );
        assert_eq!(
            read(&[0x75, 2, 0, 7, 1, 0]),
            Ok(Handling::Sort {
                window: 2,
                criterion: 7,
                containers_first: true,
                nested: false
            })
        );
        assert_eq!(
            read(&[0x95, 0xFF, 0xFF, 0x21, 0, 4]),
            Ok(Handling::OpenFound {
                in_inbox: true,
                index: 4
            })
        );
        assert_eq!(
            read(&[0x90, 5, 30]),
            Ok(Handling::Unassign(Assigned {
                category: 30,
                for_loot: false
            }))
        );
        assert_eq!(
            read(&[0x91, 1, 2, 0, 9, 0, 8, 0]),
            Ok(Handling::LootList {
                only_listed: true,
                types: vec![9, 8]
            })
        );
        assert!(read(&[0x91, 1, 2, 0, 9, 0]).is_err());
        assert!(read(&[0x75, 2, 9, 0]).is_err());
    }

    #[test]
    fn answers_have_the_exact_bytes() {
        let mut writer = Writer::default();
        assigned_containers(&mut writer, true, &[(30, 7, 0)]);
        depot_list(&mut writer, &[(9, None, 70_000), (8, Some(2), 1)]);
        let found = FoundView {
            type_id: 9,
            tier: None,
            depot: (0, Vec::new()),
            inbox: (0, Vec::new()),
            stash: 5,
        };
        found_in_depot(&mut writer, &found);
        let expected = [
            &[0xC0, 1, 1, 30, 7, 0, 0, 0][..],
            &[0x94, 2, 0, 9, 0, 0xFF, 0xFF, 8, 0, 2, 1, 0],
            &[
                0x99, 9, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 9, 0, 5, 0, 0, 0,
            ],
        ];
        assert_eq!(writer.into_bytes(), expected.concat());
    }
}
