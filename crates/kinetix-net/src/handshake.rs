// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use kinetix_protocol::{
    Challenge, Cipher, GameLogin, HEADER_LENGTH, RsaKey, open_plain, seal_plain,
};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::timeout,
};

use crate::connection::{Connection, ConnectionError, read_body};

#[derive(Debug)]
pub struct HandshakeConfig {
    pub rsa: RsaKey,
    pub world_name: String,
    /// Time a client has to complete the login.
    pub deadline: Duration,
}

/// Runs the login handshake on a new socket.
///
/// The server speaks first with a challenge; the client answers with its
/// session and the key that encrypts everything from then on.
///
/// # Errors
/// Fails if the client is too slow or sends anything invalid.
pub async fn accept(
    stream: TcpStream,
    config: &HandshakeConfig,
) -> Result<(GameLogin, Connection), ConnectionError> {
    timeout(config.deadline, handshake(stream, config))
        .await
        .map_err(|_| ConnectionError::TimedOut)?
}

async fn handshake(
    mut stream: TcpStream,
    config: &HandshakeConfig,
) -> Result<(GameLogin, Connection), ConnectionError> {
    stream.set_nodelay(true)?;
    let challenge = new_challenge();
    stream.write_all(&seal_plain(&challenge.message())?).await?;

    let mut header = [0; HEADER_LENGTH];
    stream.read_exact(&mut header).await?;
    if starts_with_world_name(header) {
        skip_world_name(&mut stream, header, &config.world_name).await?;
        stream.read_exact(&mut header).await?;
    }
    let mut body = Vec::new();
    read_body(&mut stream, header, &mut body).await?;
    let login = GameLogin::parse(open_plain(&body)?, &config.rsa, challenge)?;
    let cipher = Cipher::new(login.key.clone());
    Ok((login, Connection::new(stream, cipher)))
}

fn new_challenge() -> Challenge {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs());
    Challenge {
        // Only has to differ between logins, so the low 32 bits are enough.
        timestamp: u32::try_from(seconds & u64::from(u32::MAX)).unwrap_or_default(),
        random: rand::random(),
    }
}

/// Some clients first send the world name and a line break, for proxies.
/// A login message is far below 256 blocks, so its second byte is always zero.
fn starts_with_world_name([_, second]: [u8; HEADER_LENGTH]) -> bool {
    second != 0
}

async fn skip_world_name(
    stream: &mut TcpStream,
    start: [u8; HEADER_LENGTH],
    world_name: &str,
) -> Result<(), ConnectionError> {
    let mut expected = world_name.as_bytes().to_vec();
    expected.push(b'\n');
    let mut line = start.to_vec();
    line.resize(expected.len().max(HEADER_LENGTH), 0);
    if let Some(rest) = line.get_mut(HEADER_LENGTH..) {
        stream.read_exact(rest).await?;
    }
    if line.eq_ignore_ascii_case(&expected) {
        Ok(())
    } else if is_browser(&line) {
        Err(ConnectionError::Browser)
    } else {
        Err(ConnectionError::WrongWorld)
    }
}

/// Whether a line that names no world of ours opens a web request, plain or
/// encrypted (a TLS handshake).
fn is_browser(line: &[u8]) -> bool {
    const OPENINGS: [&[u8]; 5] = [b"GET ", b"HEAD ", b"POST ", b"OPTIONS ", &[0x16, 0x03]];
    OPENINGS.iter().any(|opening| line.starts_with(opening))
}
