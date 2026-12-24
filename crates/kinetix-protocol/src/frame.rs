// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Framing of the current protocol:
//!
//! `u16 blocks | u32 check | u8 padding | payload | padding bytes`
//!
//! `blocks` counts the 8-byte blocks after `check`. Before the keys are agreed
//! `check` is an Adler-32 of them; afterwards it is a sequence number and the
//! blocks are encrypted.

use thiserror::Error;

use crate::xtea::XteaKey;

pub const HEADER_LENGTH: usize = 2;
const CHECK_LENGTH: usize = 4;
const BLOCK: usize = 8;
/// Largest payload in one message, below the client's 64 KB buffer.
pub const MAX_PAYLOAD: usize = 60_000;
/// A client that announces the world name already numbers its messages: the
/// login is number 0 and has no checksum, the first encrypted one is number 1.
/// ASSUMED(15.40): seen in `OTClient` and Canary, not yet in the official client.
const LOGIN_SEQUENCE: u32 = 0;
/// The top bit of the sequence marks a compressed message.
const LAST_SEQUENCE: u32 = 0x7FFF_FFFF;

#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum FrameError {
    #[error("message with an invalid size")]
    InvalidSize,
    #[error("message with an invalid checksum")]
    InvalidChecksum,
    #[error("message out of sequence")]
    OutOfSequence,
}

/// Length of what follows a header.
#[must_use]
pub fn body_length(header: [u8; HEADER_LENGTH]) -> usize {
    usize::from(u16::from_le_bytes(header)) * BLOCK + CHECK_LENGTH
}

/// Wraps a payload sent before the keys are agreed.
///
/// # Errors
/// Fails if the payload is empty or too large.
pub fn seal_plain(payload: &[u8]) -> Result<Vec<u8>, FrameError> {
    let blocks = pad(payload)?;
    assemble(adler32(&blocks), &blocks)
}

/// Unwraps the body of a message received before the keys are agreed.
///
/// # Errors
/// Fails if the sizes or the checksum do not match.
pub fn open_plain(body: &[u8]) -> Result<&[u8], FrameError> {
    let (check, blocks) = body
        .split_first_chunk::<CHECK_LENGTH>()
        .ok_or(FrameError::InvalidSize)?;
    let check = u32::from_le_bytes(*check);
    if check != LOGIN_SEQUENCE && check != adler32(blocks) {
        return Err(FrameError::InvalidChecksum);
    }
    unpad(blocks)
}

/// Encrypts what the server sends after login.
#[derive(Debug)]
pub struct Sealer {
    key: XteaKey,
    sent: u32,
}

impl Sealer {
    /// # Errors
    /// Fails if the payload is empty or too large.
    pub fn seal(&mut self, payload: &[u8]) -> Result<Vec<u8>, FrameError> {
        let mut blocks = pad(payload)?;
        self.key.encrypt(&mut blocks);
        self.sent = next_sequence(self.sent);
        assemble(self.sent, &blocks)
    }
}

/// Decrypts what the client sends after login.
#[derive(Debug)]
pub struct Opener {
    key: XteaKey,
    received: u32,
}

impl Opener {
    /// Decrypts a body in place and returns its payload.
    ///
    /// # Errors
    /// Fails if the size is wrong or a message was lost, repeated or forged.
    pub fn open<'a>(&mut self, body: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        let (check, blocks) = body
            .split_first_chunk_mut::<CHECK_LENGTH>()
            .ok_or(FrameError::InvalidSize)?;
        let expected = next_sequence(self.received);
        if u32::from_le_bytes(*check) != expected {
            return Err(FrameError::OutOfSequence);
        }
        self.received = expected;
        if blocks.len() % BLOCK != 0 {
            return Err(FrameError::InvalidSize);
        }
        self.key.decrypt(blocks);
        unpad(blocks)
    }
}

/// Both directions of a connection. They are independent, so each can be used
/// by its own task.
#[derive(Debug)]
pub struct Cipher {
    pub sealer: Sealer,
    pub opener: Opener,
}

impl Cipher {
    #[must_use]
    pub fn new(key: XteaKey) -> Self {
        Self {
            sealer: Sealer {
                key: key.clone(),
                sent: 0,
            },
            opener: Opener { key, received: 0 },
        }
    }

    /// # Errors
    /// See [`Sealer::seal`].
    pub fn seal(&mut self, payload: &[u8]) -> Result<Vec<u8>, FrameError> {
        self.sealer.seal(payload)
    }

    /// # Errors
    /// See [`Opener::open`].
    pub fn open<'a>(&mut self, body: &'a mut [u8]) -> Result<&'a [u8], FrameError> {
        self.opener.open(body)
    }
}

fn next_sequence(current: u32) -> u32 {
    if current >= LAST_SEQUENCE {
        1
    } else {
        current + 1
    }
}

fn pad(payload: &[u8]) -> Result<Vec<u8>, FrameError> {
    if payload.is_empty() || payload.len() > MAX_PAYLOAD {
        return Err(FrameError::InvalidSize);
    }
    let length = (payload.len() + 1).next_multiple_of(BLOCK);
    let padding = length - payload.len() - 1;
    let mut blocks = Vec::with_capacity(length);
    blocks.push(u8::try_from(padding).map_err(|_| FrameError::InvalidSize)?);
    blocks.extend_from_slice(payload);
    blocks.resize(length, 0);
    Ok(blocks)
}

fn unpad(blocks: &[u8]) -> Result<&[u8], FrameError> {
    let (&padding, rest) = blocks.split_first().ok_or(FrameError::InvalidSize)?;
    let length = rest
        .len()
        .checked_sub(usize::from(padding))
        .filter(|&length| length > 0)
        .ok_or(FrameError::InvalidSize)?;
    rest.get(..length).ok_or(FrameError::InvalidSize)
}

fn assemble(check: u32, blocks: &[u8]) -> Result<Vec<u8>, FrameError> {
    let count = u16::try_from(blocks.len() / BLOCK).map_err(|_| FrameError::InvalidSize)?;
    let mut message = Vec::with_capacity(HEADER_LENGTH + CHECK_LENGTH + blocks.len());
    message.extend(count.to_le_bytes());
    message.extend(check.to_le_bytes());
    message.extend_from_slice(blocks);
    Ok(message)
}

fn adler32(data: &[u8]) -> u32 {
    const MODULUS: u32 = 65_521;
    let (a, b) = data.iter().fold((1, 0), |(a, b), &byte| {
        let a = (a + u32::from(byte)) % MODULUS;
        (a, (b + a) % MODULUS)
    });
    b << 16 | a
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    const KEY: XteaKey = XteaKey([1, 2, 3, 4]);

    #[test]
    fn adler_matches_the_reference_value() {
        assert_eq!(adler32(b"Wikipedia"), 0x11E6_0398);
    }

    #[test]
    fn refuses_a_changed_or_repeated_message() {
        let mut plain = seal_plain(b"hello").unwrap();
        plain[8] ^= 1;
        assert_eq!(open_plain(&plain[2..]), Err(FrameError::InvalidChecksum));

        let (mut server, mut client) = (Cipher::new(KEY), Cipher::new(KEY));
        let message = server.seal(b"hello").unwrap();
        assert_eq!(client.open(&mut message[2..].to_vec()), Ok(&b"hello"[..]));
        assert_eq!(
            client.open(&mut message[2..].to_vec()),
            Err(FrameError::OutOfSequence)
        );
    }

    #[test]
    fn a_login_may_carry_its_number_instead_of_a_checksum() {
        let mut login = seal_plain(b"hello").unwrap();
        login[2..6].fill(0);
        assert_eq!(open_plain(&login[2..]), Ok(&b"hello"[..]));
        login[2] = 1;
        assert_eq!(open_plain(&login[2..]), Err(FrameError::InvalidChecksum));
    }

    #[test]
    fn refuses_empty_and_oversized_payloads() {
        assert!(seal_plain(&[]).is_err());
        assert!(seal_plain(&vec![0; MAX_PAYLOAD + 1]).is_err());
        assert!(seal_plain(&vec![0; MAX_PAYLOAD]).is_ok());
    }

    proptest! {
        #[test]
        fn any_payload_survives(payload in proptest::collection::vec(any::<u8>(), 1..300)) {
            let (mut server, mut client) = (Cipher::new(KEY), Cipher::new(KEY));
            let mut message = server.seal(&payload).unwrap();
            let header = [message[0], message[1]];
            prop_assert_eq!(body_length(header), message.len() - HEADER_LENGTH);
            prop_assert_eq!(client.open(&mut message[2..]).unwrap(), &payload[..]);
        }

        #[test]
        fn random_bodies_never_panic(mut body in proptest::collection::vec(any::<u8>(), 0..64)) {
            let _ = open_plain(&body);
            let _ = Cipher::new(KEY).open(&mut body);
        }
    }
}
