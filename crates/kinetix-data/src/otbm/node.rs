// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::io::Read;

use super::OtbmError;

const ESCAPE: u8 = 0xFD;
const START: u8 = 0xFE;
const END: u8 = 0xFF;
const BUFFER_SIZE: usize = 256 * 1024;

/// Streams the node tree, removing the escape bytes.
pub(super) struct NodeReader<R> {
    source: R,
    buffer: Box<[u8]>,
    position: usize,
    filled: usize,
    /// File offset of `buffer[0]`, for error messages.
    base: u64,
}

impl<R: Read> NodeReader<R> {
    pub(super) fn new(source: R) -> Self {
        Self {
            source,
            buffer: vec![0; BUFFER_SIZE].into_boxed_slice(),
            position: 0,
            filled: 0,
            base: 0,
        }
    }

    pub(super) fn offset(&self) -> u64 {
        self.base + self.position as u64
    }

    #[inline]
    fn peek(&mut self) -> Result<u8, OtbmError> {
        if self.position == self.filled {
            self.refill()?;
        }
        match self.buffer.get(self.position) {
            Some(&byte) => Ok(byte),
            None => Err(OtbmError::UnexpectedEnd {
                offset: self.offset(),
            }),
        }
    }

    #[inline]
    pub(super) fn raw_byte(&mut self) -> Result<u8, OtbmError> {
        let byte = self.peek()?;
        self.position += 1;
        Ok(byte)
    }

    #[cold]
    fn refill(&mut self) -> Result<(), OtbmError> {
        self.base += self.filled as u64;
        self.position = 0;
        self.filled = 0;
        loop {
            match self.source.read(&mut self.buffer) {
                Ok(0) => {
                    return Err(OtbmError::UnexpectedEnd {
                        offset: self.offset(),
                    });
                }
                Ok(count) => {
                    self.filled = count;
                    return Ok(());
                }
                Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
                Err(error) => return Err(error.into()),
            }
        }
    }

    #[inline]
    pub(super) fn u8(&mut self) -> Result<u8, OtbmError> {
        match self.raw_byte()? {
            ESCAPE => self.raw_byte(),
            START | END => Err(OtbmError::TruncatedNode {
                offset: self.offset(),
            }),
            byte => Ok(byte),
        }
    }

    #[inline]
    pub(super) fn u16(&mut self) -> Result<u16, OtbmError> {
        Ok(u16::from_le_bytes([self.u8()?, self.u8()?]))
    }

    pub(super) fn u32(&mut self) -> Result<u32, OtbmError> {
        Ok(u32::from_le_bytes([
            self.u8()?,
            self.u8()?,
            self.u8()?,
            self.u8()?,
        ]))
    }

    pub(super) fn string(&mut self) -> Result<String, OtbmError> {
        let length = self.u16()?;
        let bytes = (0..length)
            .map(|_| self.u8())
            .collect::<Result<Vec<_>, _>>()?;
        // Editors write either UTF-8 or Latin-1, without saying which.
        Ok(String::from_utf8(bytes)
            .unwrap_or_else(|error| error.as_bytes().iter().copied().map(char::from).collect()))
    }

    /// Enters the next child node and returns its type, if there is one.
    #[inline]
    pub(super) fn start_node(&mut self) -> Result<Option<u8>, OtbmError> {
        if self.peek()? != START {
            return Ok(None);
        }
        self.position += 1;
        self.u8().map(Some)
    }

    #[inline]
    pub(super) fn end_node(&mut self) -> Result<(), OtbmError> {
        let offset = self.offset();
        if self.raw_byte()? == END {
            Ok(())
        } else {
            Err(OtbmError::ExpectedNodeEnd { offset })
        }
    }

    /// Returns the next attribute id, or `None` once the attributes are over.
    #[inline]
    pub(super) fn attribute(&mut self) -> Result<Option<u8>, OtbmError> {
        match self.peek()? {
            START | END => Ok(None),
            _ => self.u8().map(Some),
        }
    }
}
