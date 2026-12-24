// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::fmt;

use rsa::{
    BoxedUint, PrivateKey, hazmat,
    pkcs1::{RsaPrivateKeyRef, der::SecretDocument},
    traits::PublicKeyParts,
};
use thiserror::Error;

/// Size of the encrypted block in the login message.
pub(crate) const BLOCK: usize = 128;
const KEY_BITS: u32 = 1024;
const PEM_LABEL: &str = "RSA PRIVATE KEY";

#[derive(Debug, Error)]
pub enum RsaError {
    #[error("invalid RSA private key: {0}")]
    InvalidKey(String),
    #[error("the client protocol needs a 1024-bit RSA key")]
    WrongSize,
    #[error("could not decrypt the login block")]
    Decryption,
}

/// The server's private key.
pub struct RsaKey(PrivateKey);

impl fmt::Debug for RsaKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("RsaKey(hidden)")
    }
}

impl RsaKey {
    /// Reads a PKCS#1 PEM key, with lines of any length.
    ///
    /// # Errors
    /// Fails if the text is not a valid 1024-bit key.
    pub fn from_pem(pem: &str) -> Result<Self, RsaError> {
        let invalid = |reason: &dyn fmt::Display| RsaError::InvalidKey(reason.to_string());
        let pem = rewrap(pem);
        let (label, document) = SecretDocument::from_pem(&pem).map_err(|e| invalid(&e))?;
        if label != PEM_LABEL {
            return Err(invalid(&format_args!("expected \"{PEM_LABEL}\"")));
        }
        let parts: RsaPrivateKeyRef<'_> = document.decode_msg().map_err(|e| invalid(&e))?;
        let number = |value: &[u8]| {
            BoxedUint::from_be_slice(value, KEY_BITS).map_err(|_| RsaError::WrongSize)
        };
        // The key most OT clients know has a 513-bit prime, which the usual
        // constructor refuses; this one runs the same checks on the key.
        let key = PrivateKey::from_components_with_wide_primes(
            number(parts.modulus.as_bytes())?,
            number(parts.public_exponent.as_bytes())?,
            number(parts.private_exponent.as_bytes())?,
            vec![
                number(parts.prime1.as_bytes())?,
                number(parts.prime2.as_bytes())?,
            ],
        )
        .map_err(|e| invalid(&e))?;
        if key.size() != BLOCK {
            return Err(RsaError::WrongSize);
        }
        Ok(Self(key))
    }

    /// Decrypts a login block. The client uses RSA without padding, so the
    /// operation is blinded to not leak the key through its timing.
    pub(crate) fn decrypt(&self, block: &[u8; BLOCK]) -> Result<Vec<u8>, RsaError> {
        let encrypted =
            BoxedUint::from_be_slice(block, KEY_BITS).map_err(|_| RsaError::Decryption)?;
        let plain = hazmat::rsa_decrypt_and_check(&self.0, Some(&mut rand::rng()), &encrypted)
            .map_err(|_| RsaError::Decryption)?;
        Ok(plain.to_be_bytes().into_vec())
    }
}

/// Rewrites the text with the 64-column lines the parser insists on; keys
/// shipped with other servers use 76.
fn rewrap(pem: &str) -> String {
    const COLUMNS: usize = 64;
    let mut out = String::with_capacity(pem.len() + 16);
    let mut column = 0;
    for line in pem.lines().map(str::trim) {
        if line.starts_with("-----") {
            if column > 0 {
                out.push('\n');
            }
            out.push_str(line);
            out.push('\n');
            column = 0;
            continue;
        }
        for character in line.chars() {
            if column == COLUMNS {
                out.push('\n');
                column = 0;
            }
            out.push(character);
            column += 1;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use rsa::{
        pkcs1::{EncodeRsaPrivateKey, LineEnding},
        traits::PrivateKeyParts,
    };

    use super::*;

    fn pem(bits: usize) -> String {
        let key = PrivateKey::new_unchecked(&mut rand::rng(), bits).unwrap();
        key.to_pkcs1_pem(LineEnding::LF).unwrap().to_string()
    }

    #[test]
    fn accepts_any_line_width() {
        let pem = pem(1024);
        let mut lines: Vec<_> = pem.lines().collect();
        let (header, footer) = (lines.remove(0), lines.pop().unwrap());
        let body = lines.concat();
        for width in [64, 76, body.len()] {
            let wrapped: Vec<_> = body
                .as_bytes()
                .chunks(width)
                .map(|line| std::str::from_utf8(line).unwrap())
                .collect();
            let text = format!("{header}\r\n{}\r\n{footer}", wrapped.join("\r\n"));
            assert!(RsaKey::from_pem(&text).is_ok(), "width {width}");
        }
    }

    #[test]
    fn accepts_primes_of_uneven_size() {
        let prime = |bits| {
            let key = PrivateKey::new_unchecked(&mut rand::rng(), bits).unwrap();
            let bytes = key.primes()[0].to_be_bytes();
            BoxedUint::from_be_slice(&bytes, KEY_BITS).unwrap()
        };
        let (p, q) = (prime(1026), prime(1022));
        assert_eq!((p.bit_width(), q.bit_width()), (513, 511));
        let one = BoxedUint::one();
        let totient = p
            .wrapping_sub(&one)
            .wrapping_mul(q.wrapping_sub(&one))
            .into_nz()
            .unwrap();
        let e = BoxedUint::from_be_slice(&[1, 0, 1], KEY_BITS).unwrap();
        let d = e.invert_mod(&totient).unwrap();
        let n = p.wrapping_mul(&q);
        let key = PrivateKey::from_components_with_wide_primes(n, e, d, vec![p, q]).unwrap();
        let pem = key.to_pkcs1_pem(LineEnding::LF).unwrap();
        let key = RsaKey::from_pem(&pem).unwrap();

        let mut message = [7; BLOCK];
        message[0] = 0;
        let number = BoxedUint::from_be_slice(&message, KEY_BITS).unwrap();
        let encrypted = hazmat::rsa_encrypt(&key.0, &number).unwrap().to_be_bytes();
        let block = <[u8; BLOCK]>::try_from(&encrypted[..]).unwrap();
        assert_eq!(key.decrypt(&block).unwrap(), message);
    }

    #[test]
    fn refuses_other_sizes_and_other_files() {
        assert!(matches!(
            RsaKey::from_pem(&pem(2048)),
            Err(RsaError::WrongSize)
        ));
        assert!(matches!(
            RsaKey::from_pem("not a key"),
            Err(RsaError::InvalidKey(_))
        ));
    }
}
