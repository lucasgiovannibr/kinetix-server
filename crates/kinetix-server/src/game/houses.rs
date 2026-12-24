// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Houses, as the Cyclopedia shows and sells them.

use kinetix_core::Tenant;
use kinetix_game::{
    BidAnswer, Creature, CreatureId, House, HouseList, MOST_GUILDHALLS, MOST_HOUSES,
    TransferAnswer, World,
};
use kinetix_protocol::{
    self as protocol, BestBid, HouseAction, HouseLimits, HouseResult, HouseStatus, HouseView, Plans,
};

use super::{Game, mail::Sought, session::Session};

/// A house to be given to a character still to be found.
#[derive(Clone, Copy, Debug)]
pub struct Bequest {
    by: CreatureId,
    house: u32,
    price: u64,
    date: u64,
}

impl Bequest {
    pub fn by(&self) -> CreatureId {
        self.by
    }
}

impl Game {
    pub fn act_on_house(&mut self, id: CreatureId, action: HouseAction) {
        let mut world = self.world.borrow_mut();
        let answer = |result: Result<(), TransferAnswer>| result.err().map_or(0, |it| it as u8);
        let (house, result) = match action {
            HouseAction::List(town) => {
                let found = world.towns().find(|(_, name, _)| *name == town);
                let found = found.map(|(number, ..)| number);
                drop(world);
                // Without a name, those the player has to do with.
                if town.is_empty() || found.is_some() {
                    self.list_houses(id, found);
                }
                return;
            }
            HouseAction::Bid { house, limit } => {
                let result = match world.bid(id, house, limit) {
                    (BidAnswer::Fine, best) => HouseResult::BidMade(best),
                    (reason, _) => HouseResult::BidRefused(reason as u8),
                };
                let town = world.house_of_client(house).map(|it| it.plan.town);
                drop(world);
                self.tell_result(id, house, result);
                if let HouseResult::BidMade(_) = result {
                    self.list_houses(id, town);
                }
                return;
            }
            HouseAction::MoveOut { house, date } => {
                let result = world.move_out(id, house, date.into());
                (house, HouseResult::MoveOut(answer(result)))
            }
            HouseAction::Transfer {
                house,
                date,
                to,
                price,
            } => {
                if let Err(reason) = world.may_transfer(id, house) {
                    drop(world);
                    let result = HouseResult::Transfer(reason as u8);
                    return self.finish_action(id, house, result);
                }
                let bequest = Bequest {
                    by: id,
                    house,
                    price,
                    date: date.into(),
                };
                let found = world.player_named(&to);
                let heir = found.and_then(|found| tenant(&world, found));
                drop(world);
                if heir.is_some() {
                    return self.bequeath(bequest, heir);
                }
                // Every search is a question to the database. Nothing is lost
                // with it, so that saves do not wait.
                let waiting = self.seeking.entry(id).or_default();
                if *waiting >= super::friends::MOST_SOUGHT {
                    return;
                }
                *waiting += 1;
                let find = self.storage.find(to);
                self.seeks
                    .spawn(async move { (Sought::Heir(bequest), find.await) });
                return;
            }
            HouseAction::KeepInstead(house) => {
                let result = world.keep_house(id, house, false);
                (house, HouseResult::KeepInstead(answer(result)))
            }
            HouseAction::CancelTransfer(house) => {
                let result = world.keep_house(id, house, true);
                (house, HouseResult::CancelTransfer(answer(result)))
            }
            HouseAction::Accept(house) => {
                let result = world.accept_house(id, house);
                (house, HouseResult::Accept(result as u8))
            }
            HouseAction::Reject(house) => {
                let result = world.reject_house(id, house);
                (house, HouseResult::Reject(answer(result)))
            }
        };
        drop(world);
        self.finish_action(id, house, result);
    }

    /// Goes on with a transfer, now that it is known who gets the house.
    pub fn bequeath(&mut self, bequest: Bequest, heir: Option<Tenant>) {
        let Bequest {
            by,
            house,
            price,
            date,
        } = bequest;
        let result = match heir {
            Some(heir) => {
                let mut world = self.world.borrow_mut();
                world.transfer_house(by, house, heir, price, date)
            }
            None => Err(TransferAnswer::NobodyWithThatName),
        };
        let reason = result.err().map_or(0, |reason| reason as u8);
        self.finish_action(by, house, HouseResult::Transfer(reason));
    }

    fn finish_action(&self, id: CreatureId, house: u32, result: HouseResult) {
        self.tell_result(id, house, result);
        self.list_houses(id, None);
    }

    fn tell_result(&self, id: CreatureId, house: u32, result: HouseResult) {
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::house_result(writer, house, result));
        }
    }

    fn list_houses(&self, id: CreatureId, town: Option<u32>) {
        let world = self.world.borrow();
        let houses = world.houses().filter(|house| match town {
            Some(town) => house.plan.town == town,
            None => world.is_concerned(id, house),
        });
        let views: Vec<_> = houses.map(|house| view_of(&world, id, house)).collect();
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(|writer| protocol::houses(writer, &views));
        }
    }
}

fn tenant(world: &World, id: CreatureId) -> Option<Tenant> {
    let creature = world.creature(id)?;
    let player = creature.player()?;
    Some(Tenant {
        character: player.character,
        account: player.account,
        name: creature.name.as_ref().into(),
    })
}

/// The client counts the seconds in 32 bits.
fn time(seconds: u64) -> u32 {
    u32::try_from(seconds).unwrap_or(u32::MAX)
}

fn view_of<'a>(world: &World, id: CreatureId, house: &'a House) -> HouseView<'a> {
    let player = world.creature(id).and_then(Creature::player);
    let is_own =
        |tenant: &Tenant| player.is_some_and(|player| player.character == tenant.character);
    let record = house.record();
    let offer = record.offer.as_ref();
    let state = match &record.owner {
        None => HouseStatus::Auctioned {
            reason: world.may_bid(id, house) as u8,
            best: offer.map(|offer| BestBid {
                by: &offer.by.name,
                ends_at: time(record.due),
                price: offer.price,
                limit: is_own(&offer.by).then_some(offer.limit),
            }),
        },
        Some(owner) => HouseStatus::Owned {
            owner: &owner.name,
            is_own: is_own(owner),
            paid_until: time(record.paid_until),
            plans: match offer {
                Some(offer) => Plans::Transfer {
                    date: time(record.due),
                    to: &offer.by.name,
                    price: offer.price,
                    reason: is_own(&offer.by).then(|| world.may_accept(id, house) as u8),
                },
                None if record.due != 0 => Plans::Leave {
                    date: time(record.due),
                },
                None => Plans::Stay,
            },
        },
    };
    HouseView {
        id: house.plan.client_id,
        state,
    }
}

/// How many houses a player has and may have, and which are for auction.
pub fn write_limits(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let count = |guildhalls| {
        let count = world.houses_of_account(player.account, guildhalls);
        u8::try_from(count).unwrap_or(u8::MAX)
    };
    let numbers = |which: &dyn Fn(&House) -> bool| {
        // Some are not in the client.
        let houses = world.houses().filter(|house| house.plan.client_id != 0);
        let houses = houses.filter(|house| which(house));
        houses.map(|house| house.plan.client_id).collect()
    };
    let is_own = |house: &House| {
        let owner = house.owner();
        owner.is_some_and(|owner| owner.character == player.character)
    };
    let most = |most: usize| u8::try_from(most).unwrap_or(u8::MAX);
    let limits = HouseLimits {
        debt_until: time(world.rent_debt(player.account)),
        houses: count(false),
        guildhalls: count(true),
        most_houses: most(MOST_HOUSES),
        most_guildhalls: most(MOST_GUILDHALLS),
        own: numbers(&is_own),
        auctioned: numbers(&|house| house.owner().is_none()),
    };
    session.write(|writer| protocol::house_limits(writer, &limits));
}

/// ASSUMED(15.40): the client tells the lists apart only by their names, so
/// the first number has no use, as in Canary.
pub fn write_list(session: &mut Session, world: &World, house: u32, list: HouseList) {
    if let Some(found) = world.house(house) {
        let text = found.list(list);
        session.write(|writer| protocol::list_editor(writer, 0, house, text));
    }
}
