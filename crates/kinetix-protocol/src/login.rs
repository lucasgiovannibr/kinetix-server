// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::fmt;

use thiserror::Error;

use crate::{
    rsa::{BLOCK, RsaError, RsaKey},
    wire::{Reader, WireError, Writer},
    xtea::XteaKey,
};

const CLIENT_VERSION: u32 = 1540;

mod opcode {
    pub const LOGIN: u8 = 0x0A;
    pub const LOGIN_REFUSED: u8 = 0x14;
    pub const CHALLENGE: u8 = 0x1F;
}

#[derive(Debug, Error)]
pub enum LoginError {
    #[error(transparent)]
    Wire(#[from] WireError),
    #[error(transparent)]
    Rsa(#[from] RsaError),
    #[error("expected a login message, got opcode {0:#04x}")]
    NotALogin(u8),
    #[error("the login block was encrypted with another key")]
    WrongKey,
    #[error("the login answers another challenge")]
    WrongChallenge,
}

/// Random values the client must send back, so an old login cannot be replayed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Challenge {
    pub timestamp: u32,
    pub random: u8,
}

impl Challenge {
    /// First message of the connection, sent by the server.
    #[must_use]
    pub fn message(self) -> Vec<u8> {
        let mut writer = Writer::new(opcode::CHALLENGE);
        writer.u32(self.timestamp).u8(self.random);
        writer.into_bytes()
    }
}

/// Proof of the web login. Hidden from logs: it grants access to the account.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionToken(pub String);

impl fmt::Debug for SessionToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SessionToken(hidden)")
    }
}

/// A client asking to enter the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameLogin {
    pub operating_system: u16,
    pub client_version: u32,
    pub key: XteaKey,
    pub session: SessionToken,
    pub character: String,
}

impl GameLogin {
    /// # Errors
    /// Fails if the message is malformed, uses another RSA key or does not
    /// answer `challenge`.
    pub fn parse(payload: &[u8], rsa: &RsaKey, challenge: Challenge) -> Result<Self, LoginError> {
        let mut reader = Reader::new(payload);
        let opcode = reader.u8()?;
        if opcode != opcode::LOGIN {
            return Err(LoginError::NotALogin(opcode));
        }
        let operating_system = reader.u16()?;
        let _protocol_version = reader.u16()?;
        let client_version = reader.u32()?;
        let _version_text = reader.text()?;
        let _assets = reader.text()?;
        let _preview = reader.u8()?;
        let block = rsa.decrypt(&reader.array::<BLOCK>()?)?;

        let mut secret = Reader::new(&block);
        if secret.u8()? != 0 {
            return Err(LoginError::WrongKey);
        }
        let key = XteaKey([secret.u32()?, secret.u32()?, secret.u32()?, secret.u32()?]);
        let _game_master = secret.u8()?;
        let session = SessionToken(secret.text()?);
        let character = secret.text()?;
        let answer = Challenge {
            timestamp: secret.u32()?,
            random: secret.u8()?,
        };
        if answer != challenge {
            return Err(LoginError::WrongChallenge);
        }
        Ok(Self {
            operating_system,
            client_version,
            key,
            session,
            character,
        })
    }

    #[must_use]
    pub fn is_supported_version(&self) -> bool {
        self.client_version == CLIENT_VERSION
    }
}

/// Tells the client why it cannot enter; it shows the text and disconnects.
#[must_use]
pub fn login_refused(reason: &str) -> Vec<u8> {
    let mut writer = Writer::new(opcode::LOGIN_REFUSED);
    writer.text(reason);
    // ASSUMED(15.40): the client reads a reason code here; its values are unknown.
    writer.u8(0);
    writer.into_bytes()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Layouts read from the 15.40 client: LOGINCHALLENGE and LOGINERROR.
    #[test]
    fn server_messages_have_the_exact_bytes() {
        let challenge = Challenge {
            timestamp: 0x0403_0201,
            random: 5,
        };
        assert_eq!(challenge.message(), [0x1F, 1, 2, 3, 4, 5]);
        assert_eq!(login_refused("No"), [0x14, 2, 0, b'N', b'o', 0]);
    }
}
