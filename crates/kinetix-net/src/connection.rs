// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::{io, time::Duration};

use kinetix_protocol::{
    Cipher, FrameError, HEADER_LENGTH, LoginError, Opener, Sealer, WireError, body_length,
};
use thiserror::Error;
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    net::{
        TcpStream,
        tcp::{OwnedReadHalf, OwnedWriteHalf},
    },
    time::timeout,
};

/// Largest message accepted from a client, which only ever sends small ones.
const MAX_RECEIVED: usize = 8 * 1024;

#[derive(Debug, Error)]
pub enum ConnectionError {
    #[error(transparent)]
    Io(#[from] io::Error),
    #[error(transparent)]
    Frame(#[from] FrameError),
    #[error(transparent)]
    Message(#[from] WireError),
    #[error(transparent)]
    Login(#[from] LoginError),
    #[error("message larger than allowed")]
    TooLarge,
    #[error("connection meant for another world")]
    WrongWorld,
    #[error("a browser, not a game client")]
    Browser,
    #[error("the client took too long to answer")]
    TimedOut,
    #[error("the client sends too many messages")]
    Flood,
}

/// An encrypted connection, after the handshake.
#[derive(Debug)]
pub struct Connection {
    pub incoming: Incoming,
    pub outgoing: Outgoing,
}

impl Connection {
    pub(crate) fn new(stream: TcpStream, cipher: Cipher) -> Self {
        let (reader, writer) = stream.into_split();
        Self {
            incoming: Incoming {
                reader,
                opener: cipher.opener,
                buffer: Vec::new(),
            },
            outgoing: Outgoing {
                writer,
                sealer: cipher.sealer,
            },
        }
    }
}

/// What comes from the client.
#[derive(Debug)]
pub struct Incoming {
    reader: OwnedReadHalf,
    opener: Opener,
    buffer: Vec<u8>,
}

impl Incoming {
    /// Waits for the next message.
    ///
    /// # Errors
    /// Fails if the client is gone or sends something invalid; the connection
    /// must be dropped then.
    pub async fn receive(&mut self) -> Result<&[u8], ConnectionError> {
        let mut header = [0; HEADER_LENGTH];
        self.reader.read_exact(&mut header).await?;
        read_body(&mut self.reader, header, &mut self.buffer).await?;
        Ok(self.opener.open(&mut self.buffer)?)
    }
}

/// A client that takes nothing for this long is gone, or holds its place on
/// purpose.
const SEND_LIMIT: Duration = Duration::from_secs(15);

/// What goes to the client.
#[derive(Debug)]
pub struct Outgoing {
    writer: OwnedWriteHalf,
    sealer: Sealer,
}

impl Outgoing {
    /// # Errors
    /// Fails if the payload does not fit a message or the client is gone.
    pub async fn send(&mut self, payload: &[u8]) -> Result<(), ConnectionError> {
        let message = self.sealer.seal(payload)?;
        timeout(SEND_LIMIT, self.writer.write_all(&message))
            .await
            .map_err(|_| ConnectionError::TimedOut)??;
        Ok(())
    }

    /// Finishes sending and closes.
    ///
    /// # Errors
    /// Fails if the client is already gone.
    pub async fn close(mut self) -> Result<(), ConnectionError> {
        timeout(SEND_LIMIT, self.writer.shutdown())
            .await
            .map_err(|_| ConnectionError::TimedOut)??;
        Ok(())
    }
}

pub(crate) async fn read_body(
    stream: &mut (impl AsyncRead + Unpin),
    header: [u8; HEADER_LENGTH],
    buffer: &mut Vec<u8>,
) -> Result<(), ConnectionError> {
    let length = body_length(header);
    if length > MAX_RECEIVED {
        return Err(ConnectionError::TooLarge);
    }
    buffer.resize(length, 0);
    stream.read_exact(buffer).await?;
    Ok(())
}
