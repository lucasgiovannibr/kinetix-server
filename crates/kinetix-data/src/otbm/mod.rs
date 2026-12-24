// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! OTBM, the binary map format written by the community map editors.
//!
//! The file is a tree of nodes. It is read as a stream, so the 185 MB global
//! map never sits in memory as a whole.

mod node;
mod reader;

pub use reader::{
    MapHeader, MapVisitor, OtbmError, RawDetails, RawItem, RawTile, Town, Waypoint, read,
};
