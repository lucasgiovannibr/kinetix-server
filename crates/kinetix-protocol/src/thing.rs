// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Items and creatures as the client reads them, on the map or elsewhere.

use kinetix_core::{Direction, Outfit};

use crate::wire::Writer;

/// Data the client expects after an item id. Which one is decided by the item
/// type, never by the server: a mismatch corrupts the rest of the message.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ItemExtra {
    Nothing,
    Count(u8),
    Fluid(u8),
    Container,
    Podium(PodiumView),
    Tier(u8),
    /// Charges left, and whether it was never used.
    Charges(u32, bool),
    /// Seconds left, and whether it was never used.
    Duration(u32, bool),
    /// Item inside a decoration kit.
    DecorationKit(u16),
}

/// What a podium shows on the map.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PodiumView {
    /// With the mount, which may be alone. All zeros for nothing.
    pub outfit: Outfit,
    pub direction: Direction,
    /// Whether the podium itself is shown.
    pub shown: bool,
}

impl Default for PodiumView {
    fn default() -> Self {
        Self {
            outfit: Outfit::default(),
            direction: Direction::South,
            shown: true,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ItemView {
    pub id: u16,
    pub extra: ItemExtra,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CreatureKind {
    /// Holds the vocation as the client numbers it.
    Player(u8),
    Monster,
    Npc,
    /// Serves the player who sees it, whose number it has.
    OwnServant(u32),
    /// Serves another player.
    Servant,
}

impl CreatureKind {
    fn code(self) -> u8 {
        match self {
            Self::Player(_) => 0,
            Self::Monster => 1,
            Self::Npc => 2,
            Self::OwnServant(_) => 3,
            Self::Servant => 4,
        }
    }
}

/// What the client draws around a monster because of an echo.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EchoView {
    Warden = 0,
    Empowered = 1,
}

/// An icon beside the name of a creature.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct IconView {
    pub icon: u8,
    pub category: u8,
    pub count: u16,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreatureView<'a> {
    pub id: u32,
    pub kind: CreatureKind,
    pub name: &'a str,
    pub health_percent: u8,
    pub direction: Direction,
    pub outfit: Outfit,
    pub speed: u16,
    /// Level and color.
    pub light: (u8, u8),
    pub icons: Vec<IconView>,
    pub echo: Option<EchoView>,
    pub skull: u8,
    /// Mark of the party.
    pub shield: u8,
    /// Mark of the guild, only told the first time a creature is seen.
    pub emblem: u8,
    /// Icon over the head of an NPC.
    pub bubble: u8,
    /// Who may inspect whom, as in [`inspection_state`](crate::inspection_state).
    pub inspection: u8,
    /// Color of the frame of a fight; `0xFF` for none.
    pub frame: u8,
    /// Whether the viewer cannot walk through it.
    pub blocks: bool,
}

/// What the client already has about a creature.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Knowledge {
    Known,
    /// Seen for the first time. The client drops the creature `forget`, zero
    /// for none, to make room.
    New {
        forget: u32,
    },
}

impl Writer {
    pub fn item(&mut self, item: ItemView) -> &mut Self {
        self.u16(item.id);
        match item.extra {
            ItemExtra::Nothing => self,
            ItemExtra::Count(value) | ItemExtra::Fluid(value) | ItemExtra::Tier(value) => {
                self.u8(value)
            }
            ItemExtra::Container => self.u8(0),
            ItemExtra::Podium(podium) => self
                .outfit(podium.outfit)
                .direction(podium.direction)
                .bool(podium.shown),
            ItemExtra::Charges(left, unused) | ItemExtra::Duration(left, unused) => {
                self.u32(left).bool(unused)
            }
            ItemExtra::DecorationKit(inside) => self.u16(inside),
        }
    }

    pub fn creature(&mut self, creature: &CreatureView<'_>, knowledge: Knowledge) -> &mut Self {
        const NEW: u16 = 0x61;
        const KNOWN: u16 = 0x62;
        match knowledge {
            Knowledge::Known => {
                self.u16(KNOWN).u32(creature.id);
            }
            Knowledge::New { forget } => {
                self.u16(NEW).u32(forget).u32(creature.id);
                self.u8(creature.kind.code());
                self.master(creature.kind);
                self.text(creature.name);
            }
        }
        self.u8(creature.health_percent);
        self.direction(creature.direction).outfit(creature.outfit);
        // Own light, then speed.
        self.u8(creature.light.0).u8(creature.light.1);
        self.u16(creature.speed);
        self.icons(&creature.icons).echo(creature.echo);
        self.u8(creature.skull).u8(creature.shield);
        if matches!(knowledge, Knowledge::New { .. }) {
            self.u8(creature.emblem);
        }
        self.u8(creature.kind.code());
        self.master(creature.kind);
        if let CreatureKind::Player(vocation) = creature.kind {
            self.u8(vocation);
        }
        // Speech bubble, colored mark and inspection state.
        self.u8(creature.bubble)
            .u8(creature.frame)
            .u8(creature.inspection);
        self.bool(creature.blocks)
    }

    fn master(&mut self, kind: CreatureKind) {
        if let CreatureKind::OwnServant(master) = kind {
            self.u32(master);
        }
    }

    /// A list, though no creature has more than one.
    pub(crate) fn echo(&mut self, echo: Option<EchoView>) -> &mut Self {
        match echo {
            Some(echo) => self.u8(1).u8(echo as u8),
            None => self.u8(0),
        }
    }

    pub(crate) fn icons(&mut self, icons: &[IconView]) -> &mut Self {
        let count = u8::try_from(icons.len()).unwrap_or(u8::MAX);
        self.u8(count);
        for icon in icons.iter().take(usize::from(count)) {
            self.u8(icon.icon).u8(icon.category).u16(icon.count);
            self.bool(false);
        }
        self
    }

    pub(crate) fn direction(&mut self, direction: Direction) -> &mut Self {
        self.u8(match direction.facing() {
            Direction::North => 0,
            Direction::East => 1,
            Direction::South => 2,
            _ => 3,
        })
    }

    /// An outfit on foot.
    pub(crate) fn figure(&mut self, outfit: Outfit) -> &mut Self {
        self.u16(outfit.look);
        if outfit.look == 0 {
            // Item shown instead of an outfit; none for the invisible.
            self.u16(outfit.item)
        } else {
            self.colors(outfit.colors).u8(outfit.addons)
        }
    }

    pub(crate) fn outfit(&mut self, outfit: Outfit) -> &mut Self {
        self.figure(outfit);
        self.u16(outfit.mount);
        if outfit.mount != 0 {
            self.colors(outfit.mount_colors);
        }
        self
    }

    pub(crate) fn colors(&mut self, colors: [u8; 4]) -> &mut Self {
        for color in colors {
            self.u8(color);
        }
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn knight() -> CreatureView<'static> {
        CreatureView {
            id: 0x1000_0008,
            kind: CreatureKind::Player(1),
            name: "Ana",
            health_percent: 100,
            direction: Direction::East,
            outfit: Outfit {
                look: 131,
                item: 0,
                colors: [1, 2, 3, 4],
                addons: 3,
                mount: 0,
                mount_colors: [0; 4],
            },
            speed: 110,
            light: (0, 0),
            icons: Vec::new(),
            echo: None,
            skull: 0,
            shield: 0,
            emblem: 0,
            bubble: 0,
            inspection: 0,
            frame: 0xFF,
            blocks: true,
        }
    }

    fn bytes(write: impl FnOnce(&mut Writer)) -> Vec<u8> {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes()
    }

    /// Layout read from the 15.40 client (`FULLMAP`, "criatura").
    #[test]
    fn creatures_have_the_exact_bytes() {
        let new = bytes(|w| {
            w.creature(&knight(), Knowledge::New { forget: 7 });
        });
        #[rustfmt::skip]
        let expected = [
            0x61, 0, 7, 0, 0, 0, 8, 0, 0, 0x10, 0, 3, 0, b'A', b'n', b'a',
            100, 1, 131, 0, 1, 2, 3, 4, 3, 0, 0,
            0, 0, 110, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0xFF, 0, 1,
        ];
        assert_eq!(new, expected);

        let mounted = CreatureView {
            outfit: Outfit {
                look: 0,
                mount: 300,
                mount_colors: [9, 8, 7, 6],
                ..Outfit::default()
            },
            kind: CreatureKind::Monster,
            frame: 0xFF,
            blocks: false,
            ..knight()
        };
        let known = bytes(|w| {
            w.creature(&mounted, Knowledge::Known);
        });
        #[rustfmt::skip]
        let expected = [
            0x62, 0, 8, 0, 0, 0x10, 100, 1, 0, 0, 0, 0, 44, 1, 9, 8, 7, 6,
            0, 0, 110, 0, 0, 0, 0, 0, 1, 0, 0xFF, 0, 0,
        ];
        assert_eq!(known, expected);
    }

    /// Layout read from the 15.40 client (`SETINVENTORY`, "item").
    #[test]
    fn items_have_the_exact_bytes() {
        let item = |extra| {
            bytes(|w| {
                w.item(ItemView { id: 0x0102, extra });
            })
        };
        assert_eq!(item(ItemExtra::Nothing), [2, 1]);
        assert_eq!(item(ItemExtra::Count(5)), [2, 1, 5]);
        assert_eq!(item(ItemExtra::Container), [2, 1, 0]);
        let empty = PodiumView::default();
        let bytes = item(ItemExtra::Podium(empty));
        assert_eq!(bytes, [2, 1, 0, 0, 0, 0, 0, 0, 2, 1]);
        let ridden = PodiumView {
            outfit: Outfit {
                look: 128,
                colors: [1, 2, 3, 4],
                addons: 3,
                mount: 9,
                mount_colors: [5, 6, 7, 8],
                item: 0,
            },
            direction: Direction::East,
            shown: false,
        };
        let expected = [2, 1, 128, 0, 1, 2, 3, 4, 3, 9, 0, 5, 6, 7, 8, 1, 0];
        assert_eq!(item(ItemExtra::Podium(ridden)), expected);
        assert_eq!(item(ItemExtra::Charges(3, true)), [2, 1, 3, 0, 0, 0, 1]);
        assert_eq!(item(ItemExtra::DecorationKit(9)), [2, 1, 9, 0]);
    }
}
