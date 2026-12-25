// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Podiums, hirelings and the windows where players choose what they show.

use kinetix_core::{Position, Spot, Stand};
use kinetix_game::{
    Creature, CreatureId, Display, Offer, PodiumKind, Shown, World, podium_name, podium_outfit,
};
use kinetix_protocol::{
    self as protocol, Choice, Chosen, CreaturePodium, CreaturePodiumView, Races, WardrobeUse,
    WardrobeView,
};

use super::{Game, session::Session};

impl Game {
    /// Clothes chosen for a hireling or for a podium.
    pub(super) fn dress_other(&mut self, id: CreatureId, chosen: &Chosen) {
        if let &Chosen::Hireling { outfit, creature } = chosen {
            let mut world = self.world.borrow_mut();
            let npc = world.numbered(creature);
            let npc = npc.ok_or(kinetix_game::Refusal::NotPossible);
            if let Err(reason) = npc.and_then(|npc| world.dress_hireling(id, npc, outfit)) {
                world.refuse(id, reason);
            }
            return;
        }
        let &Chosen::Podium {
            outfit,
            position,
            type_id,
            stack,
            direction,
            shown,
        } = chosen
        else {
            return;
        };
        let display = Display {
            what: Shown::Outfit(outfit),
            direction,
            podium_shown: shown,
        };
        let place = (position, stack, type_id);
        let mut world = self.world.borrow_mut();
        world.show_on_podium(id, place, display, self.now());
    }

    pub(super) fn show_creature(&mut self, id: CreatureId, asked: CreaturePodium) {
        let mut world = self.world.borrow_mut();
        let Ok(race) = u16::try_from(asked.race) else {
            return world.refuse(id, kinetix_game::Refusal::NotPossible);
        };
        let display = Display {
            what: Shown::Creature {
                race,
                shown: asked.creature_shown,
            },
            direction: asked.direction,
            podium_shown: asked.podium_shown,
        };
        let place = (asked.position, asked.stack, asked.type_id);
        world.show_on_podium(id, place, display, self.now());
    }

    pub(super) fn open_podium(&mut self, id: CreatureId, at: (Spot, u8, u16)) {
        let now = self.now();
        self.world.borrow_mut().open_podium(id, at, now);
    }
}

/// What a hireling can wear, for its master to choose.
pub fn write_hireling(session: &mut Session, world: &World, id: CreatureId, npc: CreatureId) {
    let Some(hireling) = world.creature(npc) else {
        return;
    };
    let choice = |(look, name)| Choice {
        look,
        name,
        addons: Some(0),
        offer: None,
    };
    let looks = world.hireling_looks(id, npc).into_iter();
    let view = WardrobeView {
        outfit: hireling.outfit,
        outfits: looks.map(choice).collect(),
        ..WardrobeView::default()
    };
    // ASSUMED(15.40): the client only sends this number back; Canary gives
    // the one of its database.
    let creature = hireling.number();
    let what_for = WardrobeUse::Hireling { creature };
    session.write(|writer| protocol::wardrobe(writer, &view, what_for));
}

/// Where a podium is: its tile, its place there and its type.
pub type Place = (Position, u8, u16);

pub fn write_podium(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    kind: PodiumKind,
    place: Place,
    stand: &Stand,
) {
    match kind {
        PodiumKind::Renown => write_outfits(session, world, id, place, stand),
        PodiumKind::Tenacity | PodiumKind::Vigour => {
            write_creatures(session, world, id, kind, place, stand);
        }
    }
}

fn write_outfits(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    (position, stack, type_id): Place,
    stand: &Stand,
) {
    let Some(creature) = world.creature(id) else {
        return;
    };
    let choice = |look, name, addons| Choice {
        look,
        name,
        addons,
        offer: None,
    };
    let is_own = |offer| offer == Offer::Owned;
    let outfits = world.outfits_of(id).into_iter();
    let outfits = outfits.filter(|&(_, _, offer)| is_own(offer));
    let outfits: Vec<_> = outfits
        .map(|(it, addons, _)| choice(it.look, &*it.name, Some(addons)))
        .collect();
    let mounts = world.mounts_of(id).into_iter();
    let mounts = mounts.filter(|&(_, offer)| is_own(offer));
    // The same outfit for men and for women, so that either can be shown.
    let pairs: Vec<_> = outfits
        .iter()
        .filter_map(|own| {
            let other = world.counterpart(own.look)?.look;
            let is_male = creature.player()?.is_male;
            Some(match is_male {
                true => (own.look, other),
                false => (other, own.look),
            })
        })
        .collect();
    let is_empty = stand.outfit.look == 0 && stand.outfit.mount == 0;
    let view = WardrobeView {
        outfit: match is_empty {
            true => creature.outfit,
            false => stand.outfit,
        },
        familiar: 0,
        mounts: mounts
            .map(|(it, _)| choice(it.look, &*it.name, None))
            .collect(),
        outfits,
        familiars: Vec::new(),
        rides: stand.outfit.mount != 0,
    };
    let what_for = WardrobeUse::Podium {
        pairs: &pairs,
        position,
        type_id,
        stack,
        podium_shown: stand.shown,
        outfit_shown: is_empty || stand.outfit.look != 0,
        direction: stand.direction,
    };
    session.write(|writer| protocol::wardrobe(writer, &view, what_for));
}

fn write_creatures(
    session: &mut Session,
    world: &World,
    id: CreatureId,
    kind: PodiumKind,
    (position, stack, type_id): Place,
    stand: &Stand,
) {
    let knows = |race: &u16| world.knows_for_podium(id, kind, *race);
    let (chosen, races) = if kind == PodiumKind::Tenacity {
        let races = world.beasts().map(|(beast, _)| beast.race).filter(knows);
        (world.beast(stand.race), Races::Beasts(races.collect()))
    } else {
        let races = world.bosses().map(|boss| boss.race).filter(knows);
        let races = races.filter_map(|race| {
            let kind = world.boss(race)?;
            Some((race, podium_name(kind), podium_outfit(kind.outfit)))
        });
        (world.boss(stand.race), Races::Bosses(races.collect()))
    };
    let outfit = chosen.map(|kind| podium_outfit(kind.outfit));
    let view = CreaturePodiumView {
        outfit: outfit.unwrap_or_default(),
        race: stand.race,
        races,
        position,
        type_id,
        stack,
        podium_shown: stand.shown,
        creature_shown: stand.race == 0 || !stand.is_empty(),
        direction: stand.direction,
    };
    session.write(|writer| protocol::creature_podium(writer, &view));
}

/// Tells one player, or all who see another, whether they may look at each
/// other closely.
pub fn write_closeness(session: &mut Session, world: &World, viewer: CreatureId, id: CreatureId) {
    let number = world.creature(id).map(Creature::number);
    if let Some(number) = number.filter(|&it| viewer != id && session.known.has(it)) {
        let state = world.closeness_state(viewer, id);
        session.write(|writer| protocol::inspection_state(writer, number, state));
    }
}
