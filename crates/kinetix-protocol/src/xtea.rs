// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::fmt;

const DELTA: u32 = 0x9E37_79B9;
const ROUNDS: u32 = 32;

/// Session key chosen by the client.
#[derive(Clone, PartialEq, Eq)]
pub struct XteaKey(pub [u32; 4]);

impl fmt::Debug for XteaKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("XteaKey(hidden)")
    }
}

impl XteaKey {
    fn part(&self, sum: u32) -> u32 {
        let [a, b, c, d] = self.0;
        let key = match sum & 3 {
            0 => a,
            1 => b,
            2 => c,
            _ => d,
        };
        sum.wrapping_add(key)
    }

    /// Encrypts whole 8-byte blocks; a shorter tail is left as it is.
    pub(crate) fn encrypt(&self, data: &mut [u8]) {
        for block in data.as_chunks_mut::<8>().0 {
            let (mut left, mut right) = split(*block);
            let mut sum = 0u32;
            for _ in 0..ROUNDS {
                left = left.wrapping_add(mix(right) ^ self.part(sum));
                sum = sum.wrapping_add(DELTA);
                right = right.wrapping_add(mix(left) ^ self.part_high(sum));
            }
            *block = join(left, right);
        }
    }

    /// Decrypts whole 8-byte blocks; a shorter tail is left as it is.
    pub(crate) fn decrypt(&self, data: &mut [u8]) {
        for block in data.as_chunks_mut::<8>().0 {
            let (mut left, mut right) = split(*block);
            let mut sum = DELTA.wrapping_mul(ROUNDS);
            for _ in 0..ROUNDS {
                right = right.wrapping_sub(mix(left) ^ self.part_high(sum));
                sum = sum.wrapping_sub(DELTA);
                left = left.wrapping_sub(mix(right) ^ self.part(sum));
            }
            *block = join(left, right);
        }
    }

    fn part_high(&self, sum: u32) -> u32 {
        let [a, b, c, d] = self.0;
        let key = match (sum >> 11) & 3 {
            0 => a,
            1 => b,
            2 => c,
            _ => d,
        };
        sum.wrapping_add(key)
    }
}

fn mix(value: u32) -> u32 {
    ((value << 4) ^ (value >> 5)).wrapping_add(value)
}

fn split([a, b, c, d, e, f, g, h]: [u8; 8]) -> (u32, u32) {
    (
        u32::from_le_bytes([a, b, c, d]),
        u32::from_le_bytes([e, f, g, h]),
    )
}

fn join(left: u32, right: u32) -> [u8; 8] {
    let [a, b, c, d] = left.to_le_bytes();
    let [e, f, g, h] = right.to_le_bytes();
    [a, b, c, d, e, f, g, h]
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Published XTEA vector (key 00..0f, text "ABCDEFGH"), with each 32-bit
    /// word byte-swapped because this protocol is little-endian.
    #[test]
    fn matches_the_published_vector() {
        let key = XteaKey([0x0001_0203, 0x0405_0607, 0x0809_0A0B, 0x0C0D_0E0F]);
        let mut data = join(0x4142_4344, 0x4546_4748);
        key.encrypt(&mut data);
        assert_eq!(split(data), (0x497D_F3D0, 0x7261_2CB5));
        key.decrypt(&mut data);
        assert_eq!(split(data), (0x4142_4344, 0x4546_4748));
    }
}
