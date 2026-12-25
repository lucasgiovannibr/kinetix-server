// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players do with the coins of their account, which is not of this
//! world: it is asked here and told to the scripts once it is answered.

use std::time::Duration;

use kinetix_core::{Coins, StoreEntry};
use kinetix_db::{Bill, Charge, Gift, GiftAnswer, Goods, LoadError};
use kinetix_game::{Creature, CreatureId, Order, Reply, Wanted};
use tokio::{task::JoinError, time::timeout};
use tracing::{error, info, warn};

use super::Game;

/// How long the server waits for what is on its way before it closes. What is
/// left is given back when it opens again.
const PATIENCE: Duration = Duration::from_secs(10);

pub type Answered = (CreatureId, Answer);

pub enum Answer {
    Coins(Result<Coins, LoadError>),
    Charge(Result<Charge, LoadError>),
    Gift(Result<GiftAnswer, LoadError>),
    History(Result<(Vec<StoreEntry>, u32), LoadError>),
    /// Coins that were given back.
    Back(Option<Coins>),
}

impl Game {
    /// Asks for what players did since the last time.
    pub(super) fn start_orders(&mut self) {
        let orders = self.world.borrow_mut().take_orders();
        for (id, order) in orders {
            self.start_order(id, order);
        }
    }

    fn start_order(&mut self, id: CreatureId, order: Order) {
        let world = self.world.borrow();
        let Some(creature) = world.creature(id) else {
            return;
        };
        let Some((account, character)) = creature.player().map(|it| (it.account, it.character))
        else {
            return;
        };
        match order {
            Order::Look => {
                let coins = self.storage.coins(account);
                self.orders
                    .spawn(async move { (id, Answer::Coins(coins.await)) });
            }
            Order::Buy {
                product,
                description,
                price,
                goods,
            } => {
                let charge = self.storage.charge(Bill {
                    account,
                    character,
                    product,
                    description,
                    price,
                    goods: match goods {
                        Wanted::InGame => Goods::InGame,
                        Wanted::Premium { days } => Goods::Premium { days },
                        Wanted::Name(name) => Goods::Name(name),
                    },
                });
                self.orders
                    .spawn(async move { (id, Answer::Charge(charge.await)) });
            }
            Order::Give { to, coins } => {
                let gift = self.storage.gift(Gift {
                    from: (account, creature.name.to_string()),
                    to,
                    coins,
                });
                self.orders
                    .spawn(async move { (id, Answer::Gift(gift.await)) });
            }
            Order::Read { page, lines } => {
                let history = self.storage.store_history(account, (page, lines));
                self.orders
                    .spawn(async move { (id, Answer::History(history.await)) });
            }
            Order::Note(entry) => self.storage.note_in_store(account, entry),
        }
    }

    pub(super) fn finish_order(&mut self, answered: Result<Answered, JoinError>) {
        let (id, answer) = match answered {
            Ok(answered) => answered,
            Err(problem) => return error!("an answer of the store was lost: {problem}"),
        };
        let reply = match answer {
            Answer::Coins(coins) => {
                self.world.borrow_mut().answer_look(id);
                match coins {
                    Ok(coins) => self.world.borrow_mut().set_coins(id, coins),
                    Err(problem) => return warn!("coins could not be read: {problem}"),
                }
                Reply::Coins
            }
            Answer::History(history) => {
                self.world.borrow_mut().answer_reading(id);
                match history {
                    Ok((entries, total)) => Reply::Page { entries, total },
                    Err(problem) => return warn!("purchases could not be read: {problem}"),
                }
            }
            Answer::Back(None) => return,
            Answer::Back(Some(coins)) => {
                self.world.borrow_mut().set_coins(id, coins);
                Reply::Coins
            }
            Answer::Charge(charge) => return self.finish_charge(id, charge),
            Answer::Gift(gift) => self.finish_gift(id, gift),
        };
        self.reply(id, &reply);
    }

    fn reply(&self, id: CreatureId, reply: &Reply) {
        if self.world.borrow().creature(id).is_some() {
            self.scripts.store(id, reply, self.now());
        }
    }

    fn finish_charge(&mut self, id: CreatureId, charge: Result<Charge, LoadError>) {
        let mut paid = None;
        let reply = match charge {
            Ok(Charge::Paid {
                number,
                coins,
                premium_until,
            }) => {
                paid = Some(number);
                let mut world = self.world.borrow_mut();
                world.set_coins(id, coins);
                if let Some(until) = premium_until {
                    world.set_premium(id, until);
                }
                Reply::Paid
            }
            Ok(Charge::TooFew(coins)) => {
                self.world.borrow_mut().set_coins(id, coins);
                Reply::TooFew
            }
            Ok(Charge::NameTaken) => Reply::NameTaken,
            Ok(Charge::Gone) => Reply::Failed,
            Err(problem) => {
                warn!("a purchase could not be charged: {problem}");
                Reply::Failed
            }
        };
        self.world.borrow_mut().answer_payment(id, paid);
        let is_here = self.world.borrow().creature(id).is_some();
        self.reply(id, &reply);
        // Whoever left did not get it, nor who the scripts could not give to.
        let unkept = match is_here {
            true => self.world.borrow_mut().take_unkept(id),
            false => paid,
        };
        if let Some(number) = unkept {
            info!("purchase {number} was not delivered: its coins go back");
            let back = self.storage.give_back(number);
            self.orders
                .spawn(async move { (id, Answer::Back(back.await)) });
        }
    }

    fn finish_gift(&mut self, id: CreatureId, gift: Result<GiftAnswer, LoadError>) -> Reply {
        let mut world = self.world.borrow_mut();
        world.answer_payment(id, None);
        match gift {
            Ok(GiftAnswer::Given { coins, to }) => {
                world.set_coins(id, coins);
                drop(world);
                self.look_again(to);
                Reply::Given
            }
            Ok(GiftAnswer::TooFew(coins)) => {
                world.set_coins(id, coins);
                Reply::TooFew
            }
            Ok(GiftAnswer::Nobody) => Reply::Nobody,
            Ok(GiftAnswer::Oneself) => Reply::Oneself,
            Err(problem) => {
                warn!("coins could not be given: {problem}");
                Reply::Failed
            }
        }
    }

    /// Whoever of an account is here sees how many coins it has now.
    fn look_again(&mut self, account: u32) {
        for id in self.everyone() {
            let mut world = self.world.borrow_mut();
            let player = world.creature(id).and_then(Creature::player);
            if player.is_some_and(|player| player.account == account) {
                world.order(id, Order::Look);
            }
        }
    }

    /// Lets everyone have what is being paid before the server closes.
    pub(super) async fn finish_orders(&mut self) {
        let all = async {
            while let Some(answered) = self.orders.join_next().await {
                self.finish_order(answered);
            }
        };
        if timeout(PATIENCE, all).await.is_err() {
            warn!("some purchases have no answer: they are settled at the next start");
        }
    }
}
