// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The game's own database, and what it shares with the website's.

mod account;
mod character;
mod chronicle;
mod coin_market;
mod data;
mod exiva;
mod friends;
mod guild;
mod health;
mod homecoming;
mod house;
mod item;
mod legacy;
mod login;
mod market;
mod proficiency;
mod progress;
mod purchase;
mod report;
mod social;
mod storage;
mod website;
mod wheel;

use std::time::Duration;

use sqlx::{
    ConnectOptions,
    mysql::{MySqlConnectOptions, MySqlPool, MySqlPoolOptions},
};
use storage::LOADS;
use thiserror::Error;

pub use account::AccountFacts;
pub use character::Character;
pub use chronicle::{Measure, Ranked, StoredChronicle, StoredFall, StoredVictim};
pub use data::Changes;
pub use exiva::StoredExiva;
pub use friends::{StoredFriend, StoredFriends};
pub use guild::Membership;
pub use health::{Health, Meter};
pub use house::Estate;
pub use legacy::ImportError;
pub use login::{LoginError, Pass};
pub use market::MarketState;
pub use proficiency::{StoredOffer, StoredPerk, StoredWeapon, StoredWeapons};
pub use progress::{Progress, Skill, StoredForging, StoredHunt, StoredPrey};
pub use purchase::{Bill, Charge, Gift, GiftAnswer, Goods};
pub use report::{Answer, Report, Waiting};
pub use social::{
    Asker, Circle, Deed, Found, Friendship, Invitation, Member, News, Notice, Openness, Portrait,
    Social,
};
pub use storage::{
    CharacterSave, Delivery, Known, LoadError, Opened, Request, Save, Storage, StorageError,
};
pub use wheel::{StoredGem, StoredWheel};

/// Where the databases are and how to enter them.
#[derive(Clone, Copy, Debug)]
pub struct Address<'a> {
    pub host: &'a str,
    pub port: u16,
    pub user: &'a str,
    pub password: &'a str,
    /// Id of the world, the same the website shows to the client.
    pub world: u32,
    /// The database of this world, shared with no other. Its tables are
    /// created when missing.
    pub name: &'a str,
    /// The database of the website, on the same server. The tables of accounts
    /// are created if it is empty. What the store
    /// sells, gifts of premium and the last visits are written there.
    pub website: &'a str,
}

impl Address<'_> {
    fn options(&self) -> MySqlConnectOptions {
        MySqlConnectOptions::new()
            .host(self.host)
            .port(self.port)
            .username(self.user)
            .password(self.password)
    }
}

#[derive(Debug, Error)]
pub enum OpenError {
    #[error(transparent)]
    Connection(#[from] sqlx::Error),
    #[error("could not update the tables: {0}")]
    Migration(#[from] sqlx::migrate::MigrateError),
    #[error("the database belongs to world {owner}, not to world {asked}")]
    AnotherWorld { owner: u32, asked: u32 },
    #[error("the database of the website is not empty and has no accounts: is it the right one?")]
    NoAccounts,
}

/// Both databases, ready for use.
#[derive(Clone, Debug)]
pub struct Database {
    game: MySqlPool,
    website: MySqlPool,
    /// Name of the first one, ready to be put in a query of the second.
    game_name: Box<str>,
    /// Whether the website still has the tables of the Canary server, with
    /// what may be brought over from them.
    has_old_game: bool,
    homecoming_days: u16,
}

impl Database {
    /// Whether opening the database would change its tables, which are of an
    /// older version. New databases have nothing to lose, so they do not.
    ///
    /// # Errors
    /// Fails if the database cannot be reached or refuses the user.
    pub async fn is_outdated(address: Address<'_>) -> Result<bool, OpenError> {
        let mut connection = address.options().database(address.name).connect().await?;
        let known: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.TABLES \
             WHERE TABLE_SCHEMA = DATABASE() AND TABLE_NAME = '_sqlx_migrations'",
        )
        .fetch_one(&mut connection)
        .await?;
        if known == 0 {
            return Ok(false);
        }
        let done: Vec<i64> = sqlx::query_scalar("SELECT version FROM _sqlx_migrations")
            .fetch_all(&mut connection)
            .await?;
        let all = sqlx::migrate!();
        Ok(all.iter().any(|one| !done.contains(&one.version)))
    }

    /// Connects to both and brings the tables of the game up to date.
    ///
    /// # Errors
    /// Fails if a database cannot be reached or refuses the user.
    pub async fn open(address: Address<'_>) -> Result<Self, OpenError> {
        let options = address.options();
        let pool = |connections| {
            MySqlPoolOptions::new()
                .max_connections(connections)
                .acquire_timeout(Duration::from_secs(5))
        };
        // One for each character read at the same time, for a ranking, and to
        // spare.
        let game = pool(LOADS + 4)
            .connect_with(options.clone().database(address.name))
            .await?;
        let website = pool(LOADS + 8)
            .connect_with(options.database(address.website))
            .await?;
        Self::from_pools(address.world, game, website).await
    }

    /// Uses connections opened elsewhere, as the tests do.
    ///
    /// # Errors
    /// Fails if the tables cannot be brought up to date or belong to another
    /// world.
    pub async fn from_pools(
        world: u32,
        game: MySqlPool,
        website: MySqlPool,
    ) -> Result<Self, OpenError> {
        sqlx::migrate!().run(&game).await?;
        // Only the first server to open the database writes the row.
        sqlx::query("INSERT IGNORE INTO world (id) VALUES (?)")
            .bind(world)
            .execute(&game)
            .await?;
        let owner: u32 = sqlx::query_scalar("SELECT id FROM world")
            .fetch_one(&game)
            .await?;
        if owner != world {
            return Err(OpenError::AnotherWorld {
                owner,
                asked: world,
            });
        }
        if !website::prepare(&website).await? {
            return Err(OpenError::NoAccounts);
        }
        let has_old_game = website::has(&website, "player_items").await?;
        if !has_old_game {
            // Nothing to bring over, now or when the website adds its tables.
            sqlx::query(
                "UPDATE world SET guilds_imported_at = COALESCE(guilds_imported_at, UTC_TIMESTAMP()), \
                 data_imported_at = COALESCE(data_imported_at, UTC_TIMESTAMP()), \
                 houses_imported_at = COALESCE(houses_imported_at, UTC_TIMESTAMP()), \
                 market_imported_at = COALESCE(market_imported_at, UTC_TIMESTAMP())",
            )
            .execute(&game)
            .await?;
        }
        let name: String = sqlx::query_scalar("SELECT DATABASE()")
            .fetch_one(&game)
            .await?;
        let game_name = format!("`{}`", name.replace('`', "``")).into();
        Ok(Self {
            game,
            website,
            game_name,
            has_old_game,
            homecoming_days: 0,
        })
    }

    /// Gives something to accounts that come back after this many days; zero
    /// gives nothing.
    #[must_use]
    pub fn welcoming_after(mut self, days: u16) -> Self {
        self.homecoming_days = days;
        self
    }
}
