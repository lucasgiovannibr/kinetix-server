// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use serde::{Deserialize, Serialize};

/// How a creature looks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Outfit {
    pub look: u16,
    /// Item it looks like, when `look` is zero.
    pub item: u16,
    /// Head, body, legs and feet.
    pub colors: [u8; 4],
    pub addons: u8,
    /// Zero when on foot.
    pub mount: u16,
    pub mount_colors: [u8; 4],
}
