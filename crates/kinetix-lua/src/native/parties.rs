// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What scripts know about parties and change in them.

use kinetix_game::{Party, PartyId, Prized, World};

use super::{Natives, all};
use crate::object::Who;

pub fn add(natives: &Natives<'_>) -> mlua::Result<()> {
    natives.ask("party_of", |world, who: Who| {
        world.party_of(who.0).map(|party| party.0)
    })?;
    // Everyone, the leader first; nothing for a party that ended.
    natives.ask("party_people", |world, party: u32| {
        let party = world.party(PartyId(party))?;
        Some(all(party.people().iter().copied()))
    })?;
    natives.ask("party_invited", |world, party: u32| {
        let party = world.party(PartyId(party))?;
        Some(all(party.invited().iter().copied()))
    })?;
    natives.ask("party_shares", |world, party: u32| {
        let party = world.party(PartyId(party));
        (
            party.is_some_and(Party::shares),
            party.is_some_and(Party::is_sharing),
        )
    })?;
    natives.change("party_invite", |world, (leader, other): (Who, Who)| {
        world.invite(leader.0, other.0);
        world
            .party_of(leader.0)
            .and_then(|party| world.party(party))
            .is_some_and(|party| party.invited().contains(&other.0))
    })?;
    natives.change("party_revoke", |world, (leader, other): (Who, Who)| {
        world.revoke_invitation(leader.0, other.0);
    })?;
    natives.change("party_join", |world, (who, leader): (Who, Who)| {
        world.join_party(who.0, leader.0);
        world.are_companions(who.0, leader.0)
    })?;
    natives.change("party_lead", |world, (leader, other): (Who, Who)| {
        world.pass_leadership(leader.0, other.0);
    })?;
    natives.change("party_leave", |world, who: Who| {
        world.part_from_party(who.0);
    })?;
    natives.change("party_disband", |world, party: u32| {
        world.disband(PartyId(party));
    })?;
    natives.change(
        "party_share",
        |world: &mut World, (party, shares): (u32, bool)| {
            world.set_sharing(PartyId(party), shares);
        },
    )?;
    natives.change("party_favor", |world, percent: u16| {
        world.party_favor = percent;
    })?;
    natives.change("party_teach", |world, (party, amount): (u32, u64)| {
        world.split_experience(PartyId(party), amount, amount, Prized::default());
    })
}
