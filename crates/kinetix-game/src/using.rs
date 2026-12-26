// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Using things. What happens is up to scripts, so the world only checks what
//! the player may reach and asks; see [`Trigger`].

use std::sync::Arc;

use kinetix_core::{Attributes, Position, Spot};
use kinetix_data::items::Layer;

use crate::{
    CreatureId, Deal, Feat, GameEvent, ItemHandle, Mark, MessageKind, Moment, PartyId, Refusal,
    World,
    depot::locker,
    heed::{Hurt, Origin},
    item::{ItemRef, Place},
    moving::Intent,
};

/// What a player uses, as the client describes it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct UseOrder {
    pub spot: Spot,
    /// Place in the stack of the tile, when it is on one.
    pub stack: u8,
    pub type_id: u16,
    pub on: UseOn,
}

/// What something is used on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UseOn {
    /// Nothing; a container opens in this window.
    Itself {
        window: u8,
    },
    Thing {
        spot: Spot,
        stack: u8,
        type_id: u16,
    },
    Creature(CreatureId),
}

/// Something that happened and that scripts may answer to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Trigger {
    /// A player reached an item and uses it. Whoever takes this must call
    /// [`World::use_by_default`] if no script does.
    Use {
        id: CreatureId,
        order: UseOrder,
        /// Whether the player may still walk to the target.
        may_walk: bool,
        now: u64,
    },
    /// A creature went from one tile to another, or appeared if both are the
    /// same.
    Step {
        id: CreatureId,
        from: Position,
        to: Position,
    },
    /// A creature is about to lose health and scripts may change how much.
    /// So it is for one that is about to get some back, as
    /// [`Element::Healing`](kinetix_core::Element::Healing).
    /// Whoever takes this must call [`World::go_on_hurting`].
    Hurt {
        id: CreatureId,
        by: Option<CreatureId>,
        parts: Hurt,
        origin: Origin,
        mark: Mark,
    },
    /// Something was put on a tile, or taken from there, as a player wanted.
    /// It may be anywhere by now.
    Laid {
        item: ItemHandle,
        at: Position,
    },
    Lifted {
        item: ItemHandle,
        at: Position,
    },
    /// A player put something on, or took it off.
    Worn {
        id: CreatureId,
        item: ItemHandle,
        slot: u8,
        on: bool,
    },
    /// A creature is about to die. Whoever takes this must call
    /// [`World::finish_wound`] unless a script stops it.
    Dying {
        id: CreatureId,
        by: Option<CreatureId>,
        parts: Hurt,
        mark: Mark,
    },
    /// A player woke an echo, or helped to defeat a warden: its race and the
    /// charm points given for the first one.
    Echo {
        id: CreatureId,
        fallen: Option<(u16, u32)>,
    },
    /// A creature got into a region, or out of it.
    Region {
        id: CreatureId,
        region: usize,
        entered: bool,
    },
    /// Something in the life of a creature that has a script for it.
    Think {
        id: CreatureId,
    },
    Born {
        id: CreatureId,
    },
    /// A player hurts a monster that has a script for it.
    Attacked {
        id: CreatureId,
        by: CreatureId,
    },
    /// A player for whom scripts asked hurts a monster.
    Struck {
        id: CreatureId,
        by: CreatureId,
    },
    /// A creature has no health left. Whoever takes this must call
    /// [`World::bury`] afterwards.
    Death {
        id: CreatureId,
        corpse: Option<ItemHandle>,
        /// Who gave the last blow, and who hurt it the most.
        killer: Option<CreatureId>,
        worst: Option<CreatureId>,
    },
    /// Another part of the day began.
    Period(crate::Period),
    /// A player says something close to an NPC, or to a monster that listens.
    Heard {
        id: CreatureId,
        by: CreatureId,
        text: Box<str>,
        /// In the window of the conversation.
        privately: bool,
    },
    /// A player joined a party or left it.
    Party {
        id: CreatureId,
        party: PartyId,
        joined: bool,
    },
    /// A player goes away from an NPC it talks to. Whoever takes this must
    /// call [`World::end_talk`] afterwards.
    Parted {
        id: CreatureId,
        by: CreatureId,
    },
    /// A player buys. Whoever takes this must call [`World::deliver`] unless
    /// a script does.
    Buying {
        id: CreatureId,
        npc: CreatureId,
        deal: Deal,
        price: u64,
    },
    /// A player sold this many.
    Sold {
        id: CreatureId,
        npc: CreatureId,
        deal: Deal,
        count: u32,
        price: u64,
    },
    /// A player got to a new level, in a skill if there is one.
    Advance {
        id: CreatureId,
        skill: Option<u8>,
        from: u32,
        to: u32,
    },
    /// A monster casts a spell that a script knows.
    Cast {
        id: CreatureId,
        target: Option<CreatureId>,
        name: Arc<str>,
        amount: (u32, u32),
    },
    /// A player attacks with something whose effect is up to a script.
    Weapon {
        id: CreatureId,
        target: CreatureId,
        type_id: u16,
    },
}

/// What scripts can be registered for about an item.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    pub type_id: u16,
    /// Zero for none, as in the two below.
    pub action_id: u16,
    pub unique_id: u16,
    pub position: Option<Position>,
}

/// An item pointed at, not yet independent of the base map.
#[derive(Clone, Copy, Debug)]
pub struct Pointed {
    pub marks: Marks,
    source: Source,
}

#[derive(Clone, Copy, Debug)]
enum Source {
    /// Place among the items of a tile.
    Tile(Position, usize),
    Handle(ItemHandle),
}

/// Milliseconds between uses.
/// ASSUMED(15.40): both from Canary.
const PAUSE: u64 = 200;
const PAUSE_AIMED: u64 = 1000;
/// Farthest target of what can be used at a distance.
const FAR_X: u16 = 7;
const FAR_Y: u16 = 5;

impl World {
    /// Uses an item for a player, walking to it first if needed.
    pub fn use_item(&mut self, id: CreatureId, order: UseOrder, now: u64) {
        self.act(id, Intent::Use(order), now, true);
    }

    pub(crate) fn try_use(
        &mut self,
        id: CreatureId,
        order: UseOrder,
        now: u64,
        may_walk: bool,
    ) -> Result<(), Refusal> {
        let kind = self.types.get(order.type_id).ok_or(Refusal::NotPossible)?;
        let aimed = !matches!(order.on, UseOn::Itself { .. });
        if aimed && !kind.aimed {
            return Err(Refusal::CannotUse);
        }
        let creature = self.creature(id).ok_or(Refusal::NotPossible)?;
        let player = creature.player().ok_or(Refusal::NotPossible)?;
        if now < player.may_use_at {
            return Err(Refusal::Exhausted);
        }
        let place = match order.spot {
            Spot::Tile(position) => Some(Place::Ground(position)),
            spot => self
                .carried_at(id, spot, order.type_id)
                .map(|(place, _)| place),
        };
        if let Some(place) = place {
            self.may_use_there(id, place, kind)?;
        }
        // What is inside a house is out of reach of who is not invited.
        if let UseOn::Thing {
            spot: Spot::Tile(target),
            ..
        } = order.on
            && !self.may_come_in(id, target)
        {
            return Err(Refusal::NotInvited);
        }
        if order.spot == Spot::Body(0) {
            self.tell_what_is_left(id, order.type_id);
        }
        self.triggers.push_back(Trigger::Use {
            id,
            order,
            may_walk,
            now,
        });
        Ok(())
    }

    /// For who uses something without seeing it.
    fn tell_what_is_left(&mut self, id: CreatureId, type_id: u16) {
        let text = match self.count_carried(id, type_id, None) {
            0 => return,
            1 => format!("Using the last {}...", self.types.name(type_id)),
            count => format!("Using one of {count} {}...", self.types.plural(type_id)),
        };
        self.tell(id, MessageKind::Hotkey, &text);
    }

    /// Next thing scripts may answer to. Take them all after every change.
    pub fn take_trigger(&mut self) -> Option<Trigger> {
        self.triggers.pop_front()
    }

    /// The item an order is about, if it is still there.
    #[must_use]
    pub fn used(&self, id: CreatureId, order: &UseOrder) -> Option<Pointed> {
        self.point(id, order.spot, order.stack, order.type_id)
    }

    /// Finds an item without changing anything.
    #[must_use]
    pub fn point(&self, id: CreatureId, spot: Spot, stack: u8, type_id: u16) -> Option<Pointed> {
        if let Spot::Tile(position) = spot {
            let index = self.pointed_index(position, usize::from(stack), type_id)?;
            return self.point_at(position, index);
        }
        let (place, number) = self.carried_at(id, spot, type_id)?;
        let marks = Marks {
            position: None,
            ..ItemRef::Own(self.item(place, number)?).marks()
        };
        Some(Pointed {
            marks,
            source: Source::Handle(ItemHandle { place, number }),
        })
    }

    /// An item of a tile, by its place among the others.
    #[must_use]
    pub fn point_at(&self, position: Position, index: usize) -> Option<Pointed> {
        let item = self.stack(position)?.nth(index)?;
        Some(Pointed {
            marks: Marks {
                position: Some(position),
                ..item.marks()
            },
            source: Source::Tile(position, index),
        })
    }

    /// What the target of an order is: the creature that covers the others,
    /// or an item.
    #[must_use]
    pub fn aimed_item(
        &self,
        id: CreatureId,
        spot: Spot,
        stack: u8,
        type_id: u16,
    ) -> Option<Pointed> {
        let Spot::Tile(position) = spot else {
            return self.point(id, spot, stack, type_id);
        };
        let pointed = self.point(id, spot, stack, type_id).or_else(|| {
            // Whatever is on top, as the client may be a step behind.
            let count = self.stack(position)?.count();
            let below = self.items_below(position);
            let top = if count > below {
                below
            } else {
                count.checked_sub(1)?
            };
            self.point_at(position, top)
        });
        let pointed = pointed?;
        let marked = pointed.marks.action_id | pointed.marks.unique_id != 0;
        if marked || self.layer(pointed.marks.type_id) != Layer::Border {
            return Some(pointed);
        }
        Some(self.standing_over(&pointed).unwrap_or(pointed))
    }

    /// The uppermost fixed thing over what was pointed at. A client points at
    /// the ground or its border even when a statue or a wall stands there.
    /// ASSUMED(15.40): what the official client points at then is not known.
    pub(crate) fn standing_over(&self, pointed: &Pointed) -> Option<Pointed> {
        let Source::Tile(position, index) = pointed.source else {
            return None;
        };
        let stands = |type_id| {
            let kind = self.types.get(type_id);
            kind.is_some_and(|kind| kind.layer == Layer::Bottom && !kind.overlooked)
        };
        let stack = self.stack(position)?.enumerate().skip(index + 1);
        let over = stack.filter(|(_, item)| stands(item.type_id())).last();
        self.point_at(position, over?.0)
    }

    pub(crate) fn pointed_item(&self, pointed: &Pointed) -> Option<ItemRef<'_>> {
        match pointed.source {
            Source::Tile(position, index) => self.stack(position)?.nth(index),
            Source::Handle(handle) => self.item_of(handle).map(ItemRef::Own),
        }
    }

    /// Makes what was pointed at independent of the base map.
    pub fn hold(&mut self, pointed: &Pointed) -> Option<ItemHandle> {
        match pointed.source {
            Source::Handle(handle) => Some(handle),
            Source::Tile(position, index) => {
                let number = self.own_ground_item(position, index)?;
                let place = Place::Ground(position);
                Some(ItemHandle { place, number })
            }
        }
    }

    /// Whether a player may use something on a target, walking there if it is
    /// too far. False while on the way.
    ///
    /// # Errors
    /// Tells why not.
    pub fn aim(
        &mut self,
        id: CreatureId,
        order: UseOrder,
        far: bool,
        may_walk: bool,
        now: u64,
    ) -> Result<bool, Refusal> {
        let target = match order.on {
            UseOn::Itself { .. } => return Ok(true),
            UseOn::Thing { spot, .. } => spot,
            UseOn::Creature(target) => {
                let target = self.creature(target).ok_or(Refusal::NotPossible)?;
                Spot::Tile(target.position())
            }
        };
        let Spot::Tile(position) = target else {
            return Ok(true);
        };
        let reached = if far {
            self.reach_far(id, position)
        } else {
            self.reach(id, target)
        };
        match reached {
            Err(Refusal::TooFarAway) if may_walk => {
                self.approach(id, position, Intent::Use(order), now)?;
                Ok(false)
            }
            reached => reached.map(|()| true),
        }
    }

    fn reach_far(&self, id: CreatureId, target: Position) -> Result<(), Refusal> {
        let here = self.creature(id).ok_or(Refusal::NotPossible)?.position();
        if target.z < here.z {
            return Err(Refusal::GoUpstairs);
        }
        if target.z > here.z {
            return Err(Refusal::GoDownstairs);
        }
        if here.x.abs_diff(target.x) > FAR_X || here.y.abs_diff(target.y) > FAR_Y {
            return Err(Refusal::TooFarAway);
        }
        if self.has_clear_line(here, target) {
            Ok(())
        } else {
            Err(Refusal::CannotThrow)
        }
    }

    /// Counts a use that is about to happen, so that the next one waits.
    pub fn note_use(&mut self, id: CreatureId, order: &UseOrder, now: u64) {
        let pause = match order.on {
            UseOn::Itself { .. } => PAUSE,
            _ => PAUSE_AIMED,
        };
        if let Some(player) = self.creature_mut(id).and_then(crate::Creature::player_mut) {
            player.may_use_at = now + pause;
        }
    }

    /// What using something does when no script takes care of it.
    pub fn use_by_default(&mut self, id: CreatureId, order: UseOrder) {
        let result = match order.on {
            UseOn::Itself { .. } if order.type_id == locker::STASH => self.open_stash(id, false),
            UseOn::Itself { .. } if order.type_id == locker::MARKET => self.enter_market(id),
            UseOn::Itself { .. } if order.type_id == crate::echo::ECHO => match order.spot {
                Spot::Tile(at) => self.use_echo(id, at),
                _ => Err(Refusal::CannotUse),
            },
            UseOn::Itself { .. } if self.types.paper(order.type_id).is_some() => {
                self.read_item(id, order.spot, order.stack, order.type_id)
            }
            UseOn::Itself { .. } if self.types.bed(order.type_id).is_some() => match order.spot {
                Spot::Tile(at) => self.use_bed(id, at, order.type_id),
                _ => Err(Refusal::CannotUse),
            },
            UseOn::Itself { window } => {
                self.try_open(id, order.spot, order.stack, order.type_id, window)
            }
            _ => Err(Refusal::CannotUse),
        };
        if let Err(reason) = result {
            self.refuse(id, reason);
        }
    }

    /// Tells a player why something cannot be done.
    pub fn refuse(&mut self, id: CreatureId, reason: Refusal) {
        self.emit(GameEvent::Refused { id, reason });
        match reason {
            Refusal::TooHeavy => self.advise(id, Moment::TooHeavy),
            Refusal::NotEnoughSoul => {
                self.celebrate_feat(id, Feat::Moment(Moment::NoSoul));
            }
            _ => {}
        }
    }

    /// Marks of an item, if it still exists.
    #[must_use]
    pub fn marks_of(&self, item: ItemHandle) -> Option<Marks> {
        Some(crate::ItemRef::Own(self.item_of(item)?).marks())
    }

    /// The marks of everything on a tile, from the bottom up.
    pub fn marks_at(&self, position: Position) -> impl Iterator<Item = Marks> + '_ {
        let stack = self.stack(position).into_iter().flatten();
        stack.map(move |item| Marks {
            position: Some(position),
            ..item.marks()
        })
    }

    /// Place among the items of a tile of the one on top that is not loose, or
    /// of the loose one on top, as scripts ask for them.
    #[must_use]
    pub fn top_item(&self, position: Position, loose: bool) -> Option<usize> {
        let below = self.items_below(position);
        if loose {
            return (self.stack(position)?.count() > below).then_some(below);
        }
        let ground = self
            .stack(position)?
            .take_while(|item| self.layer(item.type_id()) == Layer::Ground)
            .count();
        below.checked_sub(1).filter(|&index| index >= ground)
    }
}

impl ItemRef<'_> {
    /// Without the position, which the item does not know.
    #[must_use]
    pub fn marks(&self) -> Marks {
        let (action_id, unique_id) = match self {
            Self::Map(item) => item
                .details
                .map_or((0, 0), |details| (details.action_id, details.unique_id)),
            Self::Own(item) => {
                let number = |name| {
                    let attributes = item.attributes.as_deref()?;
                    u16::try_from(attributes.number(name)?).ok()
                };
                (
                    number(Attributes::ACTION_ID).unwrap_or(0),
                    number(Attributes::UNIQUE_ID).unwrap_or(0),
                )
            }
        };
        Marks {
            type_id: self.type_id(),
            action_id,
            unique_id,
            position: None,
        }
    }
}
