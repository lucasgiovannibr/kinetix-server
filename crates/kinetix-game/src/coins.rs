// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Coins of the account and what is bought with them.
//!
//! They are not of this world: the account pays outside, and the answer comes
//! later. Meanwhile a player cannot buy anything else. What was paid is only
//! kept once the player has what it bought; anything else is given back.

use kinetix_core::{CoinDetails, Coins, Price, Sibling, StoreEntry};

use crate::{CoinSale, Creature, CreatureId, GameEvent, Player, World};

/// What a player does with the coins of its account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Order {
    /// Looks at how many there are, as the website changes them too.
    Look,
    /// Buys something that the game gives.
    Buy {
        product: String,
        description: String,
        price: Price,
        goods: Wanted,
    },
    /// Gives transferable coins to the account of a character.
    Give { to: String, coins: u32 },
    /// Pays with transferable coins for something in the market.
    Sell { coins: u16, sale: CoinSale },
    /// Reads what a line of what was bought is about, by its number.
    Examine { line: u32 },
    /// Reads a page of what was bought, with this many lines.
    Read { page: u32, lines: u8 },
    /// Looks at who else of the account could be its main character.
    Siblings,
    /// Something was bought without coins.
    Note(StoreEntry),
}

/// What became of an [`Order`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Reply {
    /// There may be another number of coins now.
    Coins,
    /// What was bought is paid and has to be given now.
    Paid,
    TooFew,
    NameTaken,
    /// Nothing was done, for a reason that is not of the player.
    Failed,
    Given,
    /// Nobody has the name the coins were for.
    Nobody,
    /// It is of the same account.
    Oneself,
    Page {
        entries: Vec<StoreEntry>,
        /// Lines there are in all.
        total: u32,
    },
    /// What a line is about, if there is more to tell than what it says.
    Details {
        line: u32,
        details: Option<CoinDetails>,
    },
    /// Who could be the main character, unless that is not known.
    Siblings(Option<Vec<Sibling>>),
}

/// Who gives what is bought.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Wanted {
    /// The scripts, once it is paid.
    InGame,
    /// The account gets it along with the payment.
    Premium {
        days: u16,
    },
    Name(String),
    /// Another main character for the account, by its name.
    Main(String),
}

/// What a player has to do with coins.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Wallet {
    coins: Coins,
    /// Whether an answer about buying or giving is on its way.
    is_waiting: bool,
    /// Whether one about how many coins there are is.
    is_looking: bool,
    /// Whether one about what was bought is.
    is_reading: bool,
    /// Something paid that the player does not have yet.
    paid: Option<u64>,
    /// What the player has and is not saved with it yet.
    delivered: Vec<u64>,
}

/// The name of a product without what was said about one purchase, which is
/// written after it: `Hireling (Bob)`.
fn sold(description: &str) -> &str {
    let name = description.strip_suffix(')');
    let name = name.and_then(|name| name.rsplit_once(" ("));
    name.map_or(description, |(name, _)| name)
}

impl Player {
    #[must_use]
    pub fn coins(&self) -> Coins {
        self.wallet.coins
    }

    /// Purchases that are in this player's belongings since the last save.
    pub fn take_delivered(&mut self) -> Vec<u64> {
        std::mem::take(&mut self.wallet.delivered)
    }
}

impl World {
    #[must_use]
    pub fn coins(&self, id: CreatureId) -> Coins {
        let player = self.creature(id).and_then(Creature::player);
        player.map(Player::coins).unwrap_or_default()
    }

    /// Coins there are now, as the account says.
    pub fn set_coins(&mut self, id: CreatureId, coins: Coins) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            let known = std::mem::replace(&mut player.wallet.coins, coins);
            if known != coins && player.in_market {
                self.emit(GameEvent::MarketShown { id });
            }
        }
    }

    /// Whether a player waits to know if it paid.
    #[must_use]
    pub fn is_paying(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.wallet.is_waiting)
    }

    /// Until when an account that was just bought days has premium.
    pub fn set_premium(&mut self, id: CreatureId, until: u32) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.premium_until = until;
            self.emit(GameEvent::PremiumChanged { id });
        }
    }

    /// Asks for something to be done with coins. False if the player already
    /// waits for something like it.
    pub fn order(&mut self, id: CreatureId, order: Order) -> bool {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let waits = match order {
            Order::Buy { .. } | Order::Give { .. } | Order::Sell { .. } => {
                &mut player.wallet.is_waiting
            }
            Order::Look => &mut player.wallet.is_looking,
            Order::Read { .. } | Order::Examine { .. } | Order::Siblings => {
                &mut player.wallet.is_reading
            }
            Order::Note(_) => &mut false,
        };
        if std::mem::replace(waits, true) {
            return false;
        }
        self.orders.push((id, order));
        true
    }

    pub fn take_orders(&mut self) -> Vec<(CreatureId, Order)> {
        std::mem::take(&mut self.orders)
    }

    /// The answer about buying or giving came. With a number, something was
    /// paid and the player has to get it now.
    pub fn answer_payment(&mut self, id: CreatureId, paid: Option<u64>) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.wallet.is_waiting = false;
            player.wallet.paid = paid;
        }
    }

    pub fn answer_look(&mut self, id: CreatureId) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.wallet.is_looking = false;
        }
    }

    pub fn answer_reading(&mut self, id: CreatureId) {
        if let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) {
            player.wallet.is_reading = false;
        }
    }

    /// The player has what it paid for. It is saved at once, and only then it
    /// is final.
    pub fn keep_purchase(&mut self, id: CreatureId) -> bool {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let Some(number) = player.wallet.paid.take() else {
            return false;
        };
        player.wallet.delivered.push(number);
        self.ask_save(id);
        true
    }

    /// Something that was paid and not kept, to be given back.
    pub fn take_unkept(&mut self, id: CreatureId) -> Option<u64> {
        let player = self.creature_mut(id)?.player_mut()?;
        player.wallet.paid.take()
    }

    /// How many times something was bought in the store.
    #[must_use]
    pub fn sales(&self, product: &str) -> u32 {
        self.sales.get(sold(product)).copied().unwrap_or(0)
    }

    pub fn count_sales(&mut self, product: &str, more: u32) {
        let count = self.sales.entry(sold(product).into()).or_insert(0);
        *count = count.saturating_add(more);
    }
}

#[cfg(test)]
mod tests {
    use kinetix_core::Position;

    use super::*;
    use crate::CreatureKind;

    fn buy() -> Order {
        Order::Buy {
            product: "Donkey".into(),
            description: "Donkey".into(),
            price: Price::default(),
            goods: Wanted::InGame,
        }
    }

    #[test]
    fn one_purchase_at_a_time_and_only_what_is_kept_is_saved() {
        let mut world = World::default();
        let mut creature = Creature::new("Buyer", Position::new(100, 100, 7), 100);
        creature.kind = CreatureKind::Player(Box::default());
        let id = world.add_creature(creature);
        assert!(world.order(id, buy()));
        let gift = Order::Give {
            to: "Friend".into(),
            coins: 5,
        };
        assert!(!world.order(id, buy()) && !world.order(id, gift));
        assert!(world.order(id, Order::Look));
        assert_eq!(world.take_orders().len(), 2);

        world.answer_payment(id, Some(8));
        assert_eq!(world.take_unkept(id), Some(8));
        assert!(!world.keep_purchase(id));

        world.answer_payment(id, Some(9));
        assert!(world.keep_purchase(id));
        assert_eq!(world.take_unkept(id), None);
        assert_eq!(world.take_asked_saves(), [id]);
        let player = world.creature_mut(id).and_then(Creature::player_mut);
        assert_eq!(player.map(Player::take_delivered), Some(vec![9]));
    }

    #[test]
    fn sales_are_counted_by_product() {
        let mut world = World::default();
        world.count_sales("Hireling (Bob)", 3);
        world.count_sales("Hireling (Ann Lee)", 1);
        world.count_sales("Hireling", 1);
        assert_eq!(world.sales("Hireling"), 5);
        assert_eq!(world.sales("Mount"), 0);
    }
}
