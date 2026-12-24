// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Client connections: sockets, limits and the login handshake.

mod connection;
mod handshake;

pub use connection::{Connection, ConnectionError, Incoming, Outgoing};
pub use handshake::{HandshakeConfig, accept};
