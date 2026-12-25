// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Outfits, mounts and familiars, which the old server kept packed in
//! numbered values.

use kinetix_core::Data;

use crate::Character;

const RESERVED: u32 = 10_000_000;
const OUTFITS: u32 = RESERVED + 1_000;
const MOUNTS: u32 = RESERVED + 2_001;
const RIDDEN: u32 = MOUNTS + 10;
const FAMILIARS: u32 = RESERVED + 3_000;
/// How many values outfits and familiars may take.
const MANY: u32 = 500;

/// Takes the packed values out of the data of scripts.
pub fn take(character: &mut Character) {
    let progress = &mut character.progress;
    character.data.retain(|(name, value)| {
        if name == "last-mount" {
            // The same as the one it rides, when it rides.
            if let (Data::Whole(number), 0) = (value, progress.mount) {
                progress.mount = u16::try_from(*number).unwrap_or(0);
            }
            return false;
        }
        let key = name.strip_prefix("storage.");
        let key: Option<u32> = key.and_then(|key| key.parse().ok());
        let (Some(key), Data::Whole(value)) = (key, value) else {
            return true;
        };
        let bits = u32::try_from(*value).unwrap_or(0);
        let [high, low] = [bits >> 16, bits & 0xFFFF].map(|half| u16::try_from(half).unwrap_or(0));
        match key {
            OUTFITS.. if key < OUTFITS + MANY => {
                let addons = u8::try_from(low).unwrap_or(0);
                if high != 0 && progress.outfits.iter().all(|&(look, _)| look != high) {
                    progress.outfits.push((high, addons));
                }
            }
            FAMILIARS.. if key < FAMILIARS + MANY => {
                if high != 0 && !progress.familiars.contains(&high) {
                    progress.familiars.push(high);
                }
            }
            RIDDEN => {
                if low != 0 {
                    progress.mount = low;
                }
            }
            MOUNTS..RIDDEN => {
                let first = (key - MOUNTS) * 31;
                let owned = (0..31).filter(|bit| bits & (1 << bit) != 0);
                let numbers = owned.filter_map(|bit| u16::try_from(first + bit + 1).ok());
                progress.mounts.extend(numbers);
            }
            _ => return true,
        }
        false
    });
    progress.outfits.sort_unstable();
    progress.mounts.sort_unstable();
    progress.familiars.sort_unstable();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::Progress;

    #[test]
    fn packed_values_become_a_wardrobe() {
        let number = |key: u32, value| (format!("storage.{key}"), Data::Whole(value));
        let mut character = Character {
            id: 1,
            account: 1,
            name: "Ana".into(),
            premium_until: 0,
            rank: 1,
            last_login: 0,
            last_logout: 0,
            progress: Progress::default(),
            items: Vec::new(),
            guild: None,
            homecoming: None,
            facts: crate::AccountFacts::default(),
            circle: crate::Circle::default(),
            data: vec![
                number(10_001_001, (128 << 16) | 3),
                number(10_002_001, 0b101),
                number(10_002_002, 1),
                number(10_003_001, 991 << 16),
                number(30_001, 7),
                ("last-mount".into(), Data::Whole(3)),
            ],
        };
        take(&mut character);
        let progress = &character.progress;
        assert_eq!(progress.outfits, [(128, 3)]);
        assert_eq!(progress.mounts, [1, 3, 32]);
        assert_eq!((progress.mount, &progress.familiars[..]), (3, &[991][..]));
        assert_eq!(character.data, [number(30_001, 7)]);
    }
}
