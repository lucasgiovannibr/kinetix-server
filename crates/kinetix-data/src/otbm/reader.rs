// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::io::Read;

use kinetix_core::{MAX_FLOOR, Position};
use thiserror::Error;

use super::node::NodeReader;

const NEWEST_VERSION: u32 = 5;
const MAX_CONTAINER_DEPTH: u8 = 16;

mod node_type {
    pub const MAP_DATA: u8 = 2;
    pub const TILE_AREA: u8 = 4;
    pub const TILE: u8 = 5;
    pub const ITEM: u8 = 6;
    pub const TOWNS: u8 = 12;
    pub const TOWN: u8 = 13;
    pub const HOUSE_TILE: u8 = 14;
    pub const WAYPOINTS: u8 = 15;
    pub const WAYPOINT: u8 = 16;
    pub const TILE_ZONE: u8 = 19;
}

mod attribute {
    pub const DESCRIPTION: u8 = 1;
    pub const TILE_FLAGS: u8 = 3;
    pub const ACTION_ID: u8 = 4;
    pub const UNIQUE_ID: u8 = 5;
    pub const TEXT: u8 = 6;
    pub const ITEM_DESCRIPTION: u8 = 7;
    pub const TELEPORT_DESTINATION: u8 = 8;
    pub const ITEM: u8 = 9;
    pub const DEPOT_ID: u8 = 10;
    pub const MONSTER_FILE: u8 = 11;
    pub const HOUSE_FILE: u8 = 13;
    pub const HOUSE_DOOR_ID: u8 = 14;
    pub const COUNT: u8 = 15;
    pub const CHARGES: u8 = 22;
    pub const NPC_FILE: u8 = 23;
    pub const ZONE_FILE: u8 = 24;
}

#[derive(Debug, Error)]
pub enum OtbmError {
    #[error("could not read the map file: {0}")]
    Io(#[from] std::io::Error),
    #[error("not an OTBM file")]
    NotOtbm,
    #[error("unsupported OTBM version {0}")]
    UnsupportedVersion(u32),
    #[error("the file ends too early, at byte {offset}")]
    UnexpectedEnd { offset: u64 },
    #[error("a node ends in the middle of a value, at byte {offset}")]
    TruncatedNode { offset: u64 },
    #[error("expected the end of a node at byte {offset}")]
    ExpectedNodeEnd { offset: u64 },
    #[error("unexpected node type {found} at byte {offset}")]
    UnexpectedNode { found: u8, offset: u64 },
    #[error("unknown attribute {id} at byte {offset}")]
    UnknownAttribute { id: u8, offset: u64 },
    #[error("tile outside the world at byte {offset}")]
    OutsideWorld { offset: u64 },
    #[error("containers nested too deeply at byte {offset}")]
    NestedTooDeep { offset: u64 },
    #[error("the map has more distinct contents than supported")]
    TooLarge,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MapHeader {
    pub version: u32,
    pub width: u16,
    pub height: u16,
    pub monster_file: Option<String>,
    pub npc_file: Option<String>,
    pub house_file: Option<String>,
    pub zone_file: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Town {
    pub id: u32,
    pub name: String,
    pub temple: Position,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Waypoint {
    pub name: String,
    pub position: Position,
}

/// An item as written in the file. Most have nothing beyond the type.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawItem {
    pub type_id: u16,
    pub details: Option<Box<RawDetails>>,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawDetails {
    /// Stack count or charges; the file never uses both.
    pub amount: u16,
    pub action_id: u16,
    pub unique_id: u16,
    pub door_or_depot_id: u16,
    pub destination: Option<Position>,
    pub text: String,
    pub contents: Vec<RawItem>,
}

/// One tile, valid only during the visitor call: the buffers are reused.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RawTile {
    pub position: Position,
    /// Flags exactly as stored in the file.
    pub flags: u32,
    pub house_id: u32,
    pub items: Vec<RawItem>,
    pub zones: Vec<u16>,
}

/// Receives the map while it is read.
pub trait MapVisitor {
    /// # Errors
    /// Any error stops the reading.
    fn tile(&mut self, tile: &RawTile) -> Result<(), OtbmError>;
    fn town(&mut self, _town: Town) {}
    fn waypoint(&mut self, _waypoint: Waypoint) {}
}

/// Reads a whole map, handing each tile, town and waypoint to `visitor`.
///
/// # Errors
/// Fails on I/O problems and on anything not understood in the file: guessing
/// would misplace everything that follows.
pub fn read<R: Read>(source: R, visitor: &mut impl MapVisitor) -> Result<MapHeader, OtbmError> {
    let mut reader = NodeReader::new(source);
    let mut magic = [0; 4];
    for byte in &mut magic {
        *byte = reader.raw_byte()?;
    }
    if magic != *b"OTBM" && magic != [0; 4] {
        return Err(OtbmError::NotOtbm);
    }

    reader.start_node()?.ok_or(OtbmError::NotOtbm)?;
    let mut header = MapHeader {
        version: reader.u32()?,
        width: reader.u16()?,
        height: reader.u16()?,
        ..MapHeader::default()
    };
    if header.version > NEWEST_VERSION {
        return Err(OtbmError::UnsupportedVersion(header.version));
    }
    // Version of the item list used by the editor; item types come from the client files instead.
    reader.u32()?;
    reader.u32()?;

    while let Some(found) = reader.start_node()? {
        if found != node_type::MAP_DATA {
            return Err(unexpected(found, &reader));
        }
        read_header_attributes(&mut reader, &mut header)?;
        while let Some(found) = reader.start_node()? {
            match found {
                node_type::TILE_AREA => read_area(&mut reader, visitor)?,
                node_type::TOWNS => read_towns(&mut reader, visitor)?,
                node_type::WAYPOINTS => read_waypoints(&mut reader, visitor)?,
                _ => return Err(unexpected(found, &reader)),
            }
            reader.end_node()?;
        }
        reader.end_node()?;
    }
    reader.end_node()?;
    Ok(header)
}

fn unexpected<R: Read>(found: u8, reader: &NodeReader<R>) -> OtbmError {
    OtbmError::UnexpectedNode {
        found,
        offset: reader.offset(),
    }
}

fn unknown_attribute<R: Read>(id: u8, reader: &NodeReader<R>) -> OtbmError {
    OtbmError::UnknownAttribute {
        id,
        offset: reader.offset(),
    }
}

fn read_header_attributes<R: Read>(
    reader: &mut NodeReader<R>,
    header: &mut MapHeader,
) -> Result<(), OtbmError> {
    while let Some(id) = reader.attribute()? {
        let value = reader.string()?;
        match id {
            attribute::DESCRIPTION => {}
            attribute::MONSTER_FILE => header.monster_file = Some(value),
            attribute::NPC_FILE => header.npc_file = Some(value),
            attribute::HOUSE_FILE => header.house_file = Some(value),
            attribute::ZONE_FILE => header.zone_file = Some(value),
            _ => return Err(unknown_attribute(id, reader)),
        }
    }
    Ok(())
}

fn read_position<R: Read>(reader: &mut NodeReader<R>) -> Result<Position, OtbmError> {
    Ok(Position::new(reader.u16()?, reader.u16()?, reader.u8()?))
}

fn read_area<R: Read>(
    reader: &mut NodeReader<R>,
    visitor: &mut impl MapVisitor,
) -> Result<(), OtbmError> {
    let base = read_position(reader)?;
    let mut tile = RawTile::default();
    while let Some(kind) = reader.start_node()? {
        if kind != node_type::TILE && kind != node_type::HOUSE_TILE {
            return Err(unexpected(kind, reader));
        }
        tile.items.clear();
        tile.zones.clear();
        tile.flags = 0;
        tile.position = tile_position(base, reader.u8()?, reader.u8()?).ok_or_else(|| {
            OtbmError::OutsideWorld {
                offset: reader.offset(),
            }
        })?;
        tile.house_id = if kind == node_type::HOUSE_TILE {
            reader.u32()?
        } else {
            0
        };

        while let Some(id) = reader.attribute()? {
            match id {
                attribute::TILE_FLAGS => tile.flags = reader.u32()?,
                attribute::ITEM => tile.items.push(RawItem {
                    type_id: reader.u16()?,
                    details: None,
                }),
                _ => return Err(unknown_attribute(id, reader)),
            }
        }

        while let Some(child) = reader.start_node()? {
            match child {
                node_type::ITEM => tile.items.push(read_item(reader, 0)?),
                node_type::TILE_ZONE => {
                    for _ in 0..reader.u16()? {
                        tile.zones.push(reader.u16()?);
                    }
                }
                _ => return Err(unexpected(child, reader)),
            }
            reader.end_node()?;
        }
        reader.end_node()?;
        visitor.tile(&tile)?;
    }
    Ok(())
}

fn tile_position(base: Position, dx: u8, dy: u8) -> Option<Position> {
    let x = base.x.checked_add(u16::from(dx))?;
    let y = base.y.checked_add(u16::from(dy))?;
    (base.z <= MAX_FLOOR).then(|| Position::new(x, y, base.z))
}

fn read_item<R: Read>(reader: &mut NodeReader<R>, depth: u8) -> Result<RawItem, OtbmError> {
    if depth > MAX_CONTAINER_DEPTH {
        return Err(OtbmError::NestedTooDeep {
            offset: reader.offset(),
        });
    }
    let type_id = reader.u16()?;
    let mut details = RawDetails::default();
    while let Some(id) = reader.attribute()? {
        match id {
            attribute::ACTION_ID => details.action_id = reader.u16()?,
            attribute::UNIQUE_ID => details.unique_id = reader.u16()?,
            attribute::TEXT => details.text = reader.string()?,
            attribute::ITEM_DESCRIPTION => {
                // Editor note; the game takes descriptions from the item type.
                reader.string()?;
            }
            attribute::TELEPORT_DESTINATION => details.destination = Some(read_position(reader)?),
            attribute::DEPOT_ID => details.door_or_depot_id = reader.u16()?,
            attribute::HOUSE_DOOR_ID => details.door_or_depot_id = u16::from(reader.u8()?),
            attribute::COUNT => details.amount = u16::from(reader.u8()?),
            attribute::CHARGES => details.amount = reader.u16()?,
            _ => return Err(unknown_attribute(id, reader)),
        }
    }
    while let Some(child) = reader.start_node()? {
        if child != node_type::ITEM {
            return Err(unexpected(child, reader));
        }
        details.contents.push(read_item(reader, depth + 1)?);
        reader.end_node()?;
    }
    let details = (details != RawDetails::default()).then(|| Box::new(details));
    Ok(RawItem { type_id, details })
}

fn read_towns<R: Read>(
    reader: &mut NodeReader<R>,
    visitor: &mut impl MapVisitor,
) -> Result<(), OtbmError> {
    while let Some(found) = reader.start_node()? {
        if found != node_type::TOWN {
            return Err(unexpected(found, reader));
        }
        let town = Town {
            id: reader.u32()?,
            name: reader.string()?,
            temple: read_position(reader)?,
        };
        reader.end_node()?;
        visitor.town(town);
    }
    Ok(())
}

fn read_waypoints<R: Read>(
    reader: &mut NodeReader<R>,
    visitor: &mut impl MapVisitor,
) -> Result<(), OtbmError> {
    while let Some(found) = reader.start_node()? {
        if found != node_type::WAYPOINT {
            return Err(unexpected(found, reader));
        }
        let waypoint = Waypoint {
            name: reader.string()?,
            position: read_position(reader)?,
        };
        reader.end_node()?;
        visitor.waypoint(waypoint);
    }
    Ok(())
}
