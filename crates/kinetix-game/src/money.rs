// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Coins a player carries and the balance in the bank.

use crate::{Creature, CreatureId, GameEvent, Refusal, World};

/// Each coin and what it is worth, from the largest.
pub(crate) const COINS: [(u16, u64); 3] = [(CRYSTAL, 10_000), (PLATINUM, 100), (GOLD, 1)];
pub(crate) const GOLD: u16 = 3031;
const PLATINUM: u16 = 3035;
const CRYSTAL: u16 = 3043;

/// Gold a coin is worth; zero for anything else.
pub(crate) fn worth(type_id: u16) -> u64 {
    let coin = COINS.iter().find(|coin| coin.0 == type_id);
    coin.map_or(0, |coin| coin.1)
}

impl World {
    /// Gold in the coins a player carries.
    #[must_use]
    pub fn purse(&self, id: CreatureId) -> u64 {
        COINS
            .iter()
            .map(|&(coin, worth)| u64::from(self.count_carried(id, coin, None)) * worth)
            .sum()
    }

    /// Gold a player has in the bank.
    #[must_use]
    pub fn bank(&self, id: CreatureId) -> u64 {
        let player = self.creature(id).and_then(Creature::player);
        player.map_or(0, |player| player.bank)
    }

    /// Gold a player can pay with.
    #[must_use]
    pub fn wealth(&self, id: CreatureId) -> u64 {
        self.purse(id).saturating_add(self.bank(id))
    }

    /// Takes gold: first the coins and, if allowed, the rest from the bank
    /// (tibia.com, manual, trading).
    /// All of it or nothing. The change always comes back.
    ///
    /// # Errors
    /// Fails if the player does not have that much.
    pub fn pay(&mut self, id: CreatureId, amount: u64, with_bank: bool) -> Result<(), Refusal> {
        let purse = self.purse(id);
        let rest = amount.saturating_sub(purse);
        if rest > 0 && !(with_bank && rest <= self.bank(id)) {
            return Err(Refusal::NotEnoughMoney);
        }
        let mut left = amount - rest;
        // The small coins go first, so that the purse gets lighter.
        for (coin, worth) in COINS.into_iter().rev() {
            let carried = self.count_carried(id, coin, None);
            let needed = u32::try_from(left.div_ceil(worth)).unwrap_or(u32::MAX);
            let taken = carried.min(needed);
            if taken == 0 {
                continue;
            }
            self.take_carried(id, coin, taken, None)?;
            let value = u64::from(taken) * worth;
            if value >= left {
                let change = value - left;
                left = 0;
                self.earn(id, change);
                break;
            }
            left -= value;
        }
        debug_assert_eq!(left, 0, "the purse was counted right before");
        if rest > 0 {
            self.set_bank(id, self.bank(id) - rest);
        }
        Ok(())
    }

    /// Takes gold from the bank only.
    ///
    /// # Errors
    /// Fails if there is not that much in it.
    pub fn withdraw_from_bank(&mut self, id: CreatureId, amount: u64) -> Result<(), Refusal> {
        let balance = self.bank(id).checked_sub(amount);
        self.set_bank(id, balance.ok_or(Refusal::NotEnoughMoney)?);
        Ok(())
    }

    /// Puts coins a player carries in the bank.
    ///
    /// # Errors
    /// Fails if the player does not carry that much.
    pub fn deposit(&mut self, id: CreatureId, amount: u64) -> Result<(), Refusal> {
        let balance = self.bank(id).checked_add(amount);
        let balance = balance.ok_or(Refusal::NotPossible)?;
        let held = self.bank(id);
        self.pay(id, amount, false)?;
        // Change that found no room may have come in meanwhile.
        let extra = self.bank(id).saturating_sub(held);
        self.set_bank(id, balance.saturating_add(extra));
        Ok(())
    }

    /// Takes coins out of the bank.
    ///
    /// # Errors
    /// Fails if there is not that much in it or the player cannot carry it
    /// all; nothing changes.
    pub fn withdraw(&mut self, id: CreatureId, amount: u64) -> Result<(), Refusal> {
        let mut coins = Vec::new();
        let mut left = amount;
        for (coin, worth) in COINS {
            let count = u32::try_from(left / worth).map_err(|_| Refusal::TooHeavy)?;
            if count > 0 {
                coins.push((coin, count));
            }
            left %= worth;
        }
        if self.bank(id) < amount {
            return Err(Refusal::NotEnoughMoney);
        }
        self.give_all(id, &coins)?;
        self.withdraw_from_bank(id, amount)
    }

    /// Gives gold in as few coins as possible. What the player cannot carry
    /// goes to the bank; its amount is returned.
    pub fn earn(&mut self, id: CreatureId, amount: u64) -> u64 {
        let mut left = amount;
        for (coin, worth) in COINS {
            let coins = left / worth;
            let mut coins = u32::try_from(coins).unwrap_or(u32::MAX);
            while coins > 0 {
                let pile = coins.min(u32::from(crate::item::FULL_STACK));
                if self.give(id, coin, pile).is_err() {
                    break;
                }
                coins -= pile;
                left -= u64::from(pile) * worth;
            }
            if coins > 0 {
                break;
            }
        }
        if left > 0 {
            self.set_bank(id, self.bank(id).saturating_add(left));
        }
        left
    }

    pub fn set_bank(&mut self, id: CreatureId, balance: u64) {
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if player.bank == balance {
            return;
        }
        player.bank = balance;
        // It is saved along with whoever the money came from.
        self.traders.insert(id);
        self.emit(GameEvent::BankChanged { id });
    }

    /// Moves gold from one bank account to another, both in the world.
    ///
    /// # Errors
    /// Fails if there is not that much, for oneself, or for who has no
    /// vocation yet; nothing changes.
    pub fn transfer_money(
        &mut self,
        from: CreatureId,
        to: CreatureId,
        amount: u64,
    ) -> Result<(), Refusal> {
        let there = self.creature(to).and_then(Creature::player);
        let there = there.ok_or(Refusal::NotPossible)?;
        if from == to || amount == 0 || there.vocation == 0 {
            return Err(Refusal::NotPossible);
        }
        let balance = there.bank.checked_add(amount).ok_or(Refusal::NotPossible)?;
        self.withdraw_from_bank(from, amount)?;
        self.set_bank(to, balance);
        Ok(())
    }

    /// The same for a character who may be away. Both are saved together.
    ///
    /// # Errors
    /// Fails as [`transfer_money`](Self::transfer_money) does.
    pub fn send_money(
        &mut self,
        from: CreatureId,
        character: u32,
        vocation: u8,
        amount: u64,
    ) -> Result<(), Refusal> {
        if let Some(to) = self.player_of(character) {
            return self.transfer_money(from, to, amount);
        }
        // Payments are signed.
        if amount == 0 || vocation == 0 || i64::try_from(amount).is_err() {
            return Err(Refusal::NotPossible);
        }
        self.withdraw_from_bank(from, amount)?;
        self.pay_character(character, amount);
        Ok(())
    }

    /// Asks who has a name, for a script a player deals with. The answer
    /// comes later, as it may take the database. False if nobody can have it.
    pub fn seek_name(&mut self, id: CreatureId, name: &str) -> bool {
        const LONGEST: usize = 29;
        let name = name.trim();
        let may_exist = !name.is_empty() && name.chars().count() <= LONGEST;
        if may_exist {
            self.sought.push((id, name.to_owned()));
        }
        may_exist
    }

    /// Names asked for since the last call.
    pub fn take_sought(&mut self) -> Vec<(CreatureId, String)> {
        std::mem::take(&mut self.sought)
    }
}
