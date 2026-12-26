// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Loads and saves characters, one request after the other.
//!
//! The order is what keeps items safe: a character that leaves and comes back
//! is always read after its last save. Only what changed is written, and an
//! item can only be in one place because its number is the key of the table.

use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc,
        atomic::{AtomicU64, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use kinetix_core::{
    CoinDetails, Coins, Data, GuildChange, GuildRecord, GuildWar, HouseState, ItemPlace,
    MarketChanges, OfferKey, Sibling, StoreEntry, StoredItem, Tenant,
};
use sqlx::{MySql, MySqlConnection, MySqlPool, QueryBuilder, Row};
use thiserror::Error;
use tokio::{
    sync::{mpsc, oneshot},
    task::{JoinHandle, JoinSet},
};
use tracing::{error, info, warn};

use crate::{
    Character, Database, ImportError, Pass,
    chronicle::{self, Measure, Ranked},
    coin_market,
    data::{self, Changes, Owner, Pending},
    guild,
    health::Meter,
    homecoming,
    house::{self, Estate},
    item::{self, attributes_to_json, item_from},
    legacy,
    market::{self, MarketState},
    progress::{self, Progress},
    purchase::{self, Bill, Charge, Gift, GiftAnswer},
    report::{self, Answer, Report, Waiting},
    social::{self, Asker, Deed, Social},
};

/// Saves written in one go when many are waiting.
const GROUPS: usize = 200;
/// How often what was refused is tried again by itself.
const RETRY: Duration = Duration::from_secs(30);
/// Characters read at the same time.
pub(crate) const LOADS: u32 = 8;
/// Rows written by one statement.
const BATCH: usize = 500;

/// What a save writes about a character.
#[derive(Clone, Debug, PartialEq)]
pub struct CharacterSave {
    pub character: u32,
    pub progress: Progress,
    /// Everything worn or carried, in order inside each container.
    pub items: Vec<StoredItem>,
    /// What scripts changed since the last save.
    pub data: Changes,
    /// Numbers of what was bought in the store and is now with it.
    pub purchases: Vec<u64>,
    /// The gift for coming back that is now with it.
    pub homecoming: Option<u64>,
    /// Whether the character has left the world.
    pub leaving: bool,
}

/// What a character who is not in the world gets.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Delivery {
    pub character: u32,
    /// Gold for the bank, or taken from there if negative.
    pub gold: i64,
    /// The outermost ones have to be kept somewhere, such as the inbox.
    pub items: Vec<StoredItem>,
}

/// What is written together: either all of it or nothing. Characters that may
/// have passed items to each other must come in the same one.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Save {
    pub characters: Vec<CharacterSave>,
    pub deliveries: Vec<Delivery>,
    pub guilds: Vec<GuildChange>,
    /// Houses that changed, whole.
    pub houses: Vec<HouseState>,
    /// Accounts that did not pay a rent, and until when they owe it.
    pub debts: Vec<(u32, u64)>,
    pub market: MarketChanges,
    /// What scripts changed about the world since the last save.
    pub world: Changes,
}

#[derive(Debug, Error)]
pub enum LoadError {
    /// Reading it now would bring back an old state.
    #[error("the last save of the character failed")]
    Unsaved,
    #[error("item {0} is not inside anything the character has")]
    LostItem(u64),
    #[error("could not bring the character over: {0}")]
    Import(#[from] ImportError),
    #[error("the storage is closed")]
    Closed,
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

#[derive(Debug, Error)]
pub enum StorageError {
    /// Another server took over; writing now would undo what it saves.
    #[error("another server was started on the same database")]
    Superseded,
    #[error("item {0} is in two places")]
    Duplicated(u64),
    /// The log has everything that is missing.
    #[error("{0} saves were refused until the end")]
    Refused(usize),
    #[error("could not bring the data of the world over: {0}")]
    Import(#[from] ImportError),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// A character found by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Known {
    pub tenant: Tenant,
    pub vocation: u8,
}

/// What can be asked of the storage.
#[derive(Debug)]
pub enum Request {
    Load {
        pass: Pass,
        reply: oneshot::Sender<Result<Character, LoadError>>,
    },
    /// Looks for a character, bringing it over from the old database if it is
    /// still only there.
    Find {
        name: String,
        reply: oneshot::Sender<Result<Option<Known>, LoadError>>,
    },
    Save(Save),
    /// The best characters in something, of these vocations or of all.
    Rank {
        measure: Measure,
        vocations: Vec<u8>,
        most: u32,
        reply: oneshot::Sender<Result<Vec<Ranked>, sqlx::Error>>,
    },
    /// Keeps what a player tells the staff.
    Report {
        report: Box<Report>,
        reply: oneshot::Sender<Result<Answer, sqlx::Error>>,
    },
    /// Reports nobody was done with, after the one with this number.
    Reports {
        after: u32,
        most: u8,
        reply: oneshot::Sender<Result<(Vec<Waiting>, u32), sqlx::Error>>,
    },
    /// Someone of the staff is done with a report.
    SettleReport {
        number: u32,
        by: (u32, String),
        reply: oneshot::Sender<Result<bool, sqlx::Error>>,
    },
    /// The coins of an account.
    Coins {
        account: u32,
        reply: oneshot::Sender<Result<Coins, sqlx::Error>>,
    },
    /// Takes coins for something of the store.
    Charge {
        bill: Box<Bill>,
        reply: oneshot::Sender<Result<Charge, sqlx::Error>>,
    },
    /// Gives back what was paid for something that could not be delivered.
    GiveBack {
        purchase: u64,
        reply: oneshot::Sender<Option<Coins>>,
    },
    /// Gives coins to another account.
    Gift {
        gift: Box<Gift>,
        reply: oneshot::Sender<Result<GiftAnswer, sqlx::Error>>,
    },
    /// A page of what an account did in the store.
    StoreHistory {
        account: u32,
        page: (u32, u8),
        reply: oneshot::Sender<Result<(Vec<StoreEntry>, u32), sqlx::Error>>,
    },
    /// Asks what a line of that is about.
    CoinDetails {
        account: u32,
        line: u32,
        reply: oneshot::Sender<Result<Option<CoinDetails>, sqlx::Error>>,
    },
    /// The characters of an account that are not its main one.
    Siblings {
        account: u32,
        reply: oneshot::Sender<Result<Vec<Sibling>, sqlx::Error>>,
    },
    /// Something a player does about the friends of its account.
    Befriend {
        by: Asker,
        deed: Deed,
        reply: oneshot::Sender<Result<Social, sqlx::Error>>,
    },
    /// Adds to that something not paid with coins.
    NoteInStore {
        account: u32,
        entry: StoreEntry,
    },
}

/// Sends requests to the storage. It finishes what was asked and closes when
/// every handle is gone.
#[derive(Clone, Debug)]
pub struct Storage {
    requests: Requests,
    first_item: u64,
}

/// Counts what is asked, so that it shows when the storage falls behind.
#[derive(Clone, Debug)]
struct Requests {
    queue: mpsc::UnboundedSender<Request>,
    meter: Arc<Meter>,
}

impl Requests {
    /// False if the storage is closed.
    fn send(&self, request: Request) -> bool {
        self.meter.asked();
        self.queue.send(request).is_ok()
    }
}

/// What starting the storage gives.
#[derive(Debug)]
pub struct Opened {
    pub storage: Storage,
    /// What scripts keep about the world.
    pub data: Vec<(String, Data)>,
    pub guilds: Vec<GuildRecord>,
    /// Those that are not over.
    pub wars: Vec<GuildWar>,
    pub estate: Estate,
    pub market: MarketState,
    /// How many times each thing was bought in the store, by its description.
    pub sales: Vec<(String, u32)>,
    /// Accounts that got coins from the market, as it happens.
    pub credited: mpsc::UnboundedReceiver<u32>,
    /// Ends when everything asked was done and every handle is gone.
    pub task: JoinHandle<Result<(), StorageError>>,
}

impl Storage {
    /// Starts the storage task and claims the database for this server.
    ///
    /// # Errors
    /// Fails if the database cannot be written.
    pub async fn start(database: Database) -> Result<Opened, StorageError> {
        /// Each start of the server has room for a trillion new items.
        const ITEMS_PER_RUN: u32 = 40;
        let run = sqlx::query("INSERT INTO server_runs () VALUES ()")
            .execute(&database.game)
            .await?
            .last_insert_id();
        let first_item = run << ITEMS_PER_RUN;
        // Only now, when no other server can change it any more.
        for purchase in purchase::open(&database.game).await? {
            purchase::give_back(&database, purchase).await?;
            warn!("purchase {purchase} was not delivered: its coins were given back");
        }
        let (_, owes) = coin_market::settle(&database).await;
        let sales = purchase::sales(&database.website).await?;
        let data = world_data(&database).await?;
        let (guilds, wars) = guilds(&database).await?;
        let (credits, credited) = mpsc::unbounded_channel();
        // The upper half is for items brought over from the old database.
        let next_import = AtomicU64::new(first_item | 1 << (ITEMS_PER_RUN - 1));
        let mut worker = Worker {
            importer: Importer {
                database: database.clone(),
                next_item: Arc::new(next_import),
            },
            database,
            run,
            // Numbered like items, which no two servers do alike.
            next_purchase: first_item,
            saved: HashMap::new(),
            saved_houses: HashMap::new(),
            held: Vec::new(),
            tried_at: Instant::now(),
            saves: 0,
            owes,
            credits,
            meter: Arc::default(),
        };
        let estate = worker.open_estate().await?;
        let market = worker.open_market().await?;
        let (storage, inbox) = Self::queue(first_item);
        worker.meter = Arc::clone(&storage.requests.meter);
        Ok(Opened {
            storage,
            data,
            guilds,
            wars,
            estate,
            market,
            sales,
            credited,
            task: tokio::spawn(worker.run(inbox)),
        })
    }

    /// Only the queue of requests, for whoever answers them: the storage task
    /// or a test.
    #[must_use]
    pub fn queue(first_item: u64) -> (Self, mpsc::UnboundedReceiver<Request>) {
        let (queue, inbox) = mpsc::unbounded_channel();
        let meter = Arc::default();
        let storage = Self {
            requests: Requests { queue, meter },
            first_item,
        };
        (storage, inbox)
    }

    /// Number for the first item created by this server; the next ones follow.
    #[must_use]
    pub fn first_item(&self) -> u64 {
        self.first_item
    }

    /// How the storage is doing. Having it does not keep the storage open.
    #[must_use]
    pub fn meter(&self) -> Arc<Meter> {
        Arc::clone(&self.requests.meter)
    }

    /// Reads a character, after every save asked before this call, whenever
    /// the result is awaited.
    pub fn load(
        &self,
        pass: Pass,
    ) -> impl Future<Output = Result<Character, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        // If the storage is closed the reply is dropped, which the answer tells.
        self.requests.send(Request::Load { pass, reply });
        let (asked, meter) = (Instant::now(), self.meter());
        async move {
            let loaded = answer.await.map_err(|_| LoadError::Closed)?;
            meter.loaded(asked.elapsed());
            loaded
        }
    }

    /// Looks for a character by its name, whoever it is.
    pub fn find(
        &self,
        name: String,
    ) -> impl Future<Output = Result<Option<Known>, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::Find { name, reply });
        async move { answer.await.map_err(|_| LoadError::Closed)? }
    }

    /// The best characters in something, of these vocations or of all.
    pub fn rank(
        &self,
        measure: Measure,
        vocations: Vec<u8>,
        most: u32,
    ) -> impl Future<Output = Result<Vec<Ranked>, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::Rank {
            measure,
            vocations,
            most,
            reply,
        });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// Keeps what a player tells the staff.
    pub fn report(
        &self,
        report: Report,
    ) -> impl Future<Output = Result<Answer, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        let report = Box::new(report);
        self.requests.send(Request::Report { report, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// The oldest reports waiting after the one with this number, and how many
    /// wait in all.
    pub fn reports(
        &self,
        after: u32,
        most: u8,
    ) -> impl Future<Output = Result<(Vec<Waiting>, u32), LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::Reports { after, most, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// Notes who of the staff was done with a report. False if someone had
    /// been before.
    pub fn settle_report(
        &self,
        number: u32,
        by: (u32, String),
    ) -> impl Future<Output = Result<bool, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests
            .send(Request::SettleReport { number, by, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// The coins of an account.
    pub fn coins(
        &self,
        account: u32,
    ) -> impl Future<Output = Result<Coins, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::Coins { account, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// Takes coins for something of the store. If it is not delivered, or not
    /// saved with the character, the coins have to go back.
    pub fn charge(
        &self,
        bill: Bill,
    ) -> impl Future<Output = Result<Charge, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        let bill = Box::new(bill);
        self.requests.send(Request::Charge { bill, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// Gives back what was paid for something that could not be delivered. It
    /// is tried until it works. The answer has the coins there are then.
    pub fn give_back(&self, purchase: u64) -> impl Future<Output = Option<Coins>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::GiveBack { purchase, reply });
        async move { answer.await.ok().flatten() }
    }

    /// Gives transferable coins to another account.
    pub fn gift(
        &self,
        gift: Gift,
    ) -> impl Future<Output = Result<GiftAnswer, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        let gift = Box::new(gift);
        self.requests.send(Request::Gift { gift, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// A page of what an account did in the store, from the newest, with its
    /// size, and how many lines there are in all.
    pub fn store_history(
        &self,
        account: u32,
        page: (u32, u8),
    ) -> impl Future<Output = Result<(Vec<StoreEntry>, u32), LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::StoreHistory {
            account,
            page,
            reply,
        });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// What a line of that is about, if it is of coins dealt in the market.
    pub fn coin_details(
        &self,
        account: u32,
        line: u32,
    ) -> impl Future<Output = Result<Option<CoinDetails>, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::CoinDetails {
            account,
            line,
            reply,
        });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// The characters of an account that are not its main one.
    pub fn siblings(
        &self,
        account: u32,
    ) -> impl Future<Output = Result<Vec<Sibling>, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::Siblings { account, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// Does something about the friends of an account and tells what to show.
    pub fn befriend(
        &self,
        by: Asker,
        deed: Deed,
    ) -> impl Future<Output = Result<Social, LoadError>> + Send + 'static {
        let (reply, answer) = oneshot::channel();
        self.requests.send(Request::Befriend { by, deed, reply });
        async move { Ok(answer.await.map_err(|_| LoadError::Closed)??) }
    }

    /// Adds to that something not paid with coins.
    pub fn note_in_store(&self, account: u32, entry: StoreEntry) {
        self.requests.send(Request::NoteInStore { account, entry });
    }

    pub fn save(&self, save: Save) {
        if !self.requests.send(Request::Save(save)) {
            error!("a save was lost: the storage is closed");
        }
    }
}

/// Who, or what, has an item in the database.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Holder {
    Character(u32),
    House(u32),
}

/// An item as it is in the database.
#[derive(Clone, Debug, PartialEq)]
struct SavedItem {
    holder: Holder,
    position: i32,
    item: StoredItem,
}

/// Items as they are in the database, by id.
type SavedItems = HashMap<u64, SavedItem>;

/// What the database has of a character.
#[derive(Debug)]
struct Saved {
    progress: Progress,
    items: SavedItems,
}

/// Reads characters and brings over those that are only in the old database.
/// Different ones may be read at the same time.
#[derive(Clone)]
struct Importer {
    database: Database,
    /// Number of the next item that is brought over.
    next_item: Arc<AtomicU64>,
}

/// Someone who waits to come in.
struct Waiter {
    pass: Pass,
    reply: oneshot::Sender<Result<Character, LoadError>>,
}

struct Worker {
    database: Database,
    run: u64,
    next_purchase: u64,
    importer: Importer,
    /// What the database has of each character in the world.
    saved: HashMap<u32, Saved>,
    /// The same of every house.
    saved_houses: HashMap<u32, SavedItems>,
    /// Saves that were refused, whole. No two of them have to do with each
    /// other: those that had were put together.
    held: Vec<Save>,
    /// When those were last tried again.
    tried_at: Instant,
    /// Number of the last save written.
    saves: u64,
    /// Whether accounts may still have to get coins of the market.
    owes: bool,
    credits: mpsc::UnboundedSender<u32>,
    meter: Arc<Meter>,
}

impl Importer {
    fn next_item(&self) -> u64 {
        self.next_item.fetch_add(1, Relaxed)
    }

    async fn load(&self, pass: Pass) -> Result<(Character, Saved), LoadError> {
        let mut connection = self.database.game.acquire().await?;
        let mut found = read_character(&mut connection, pass.character).await?;
        if let Some((character, _)) = &mut found {
            follow_website(&mut connection, character, &pass).await?;
        }
        if found.is_none() {
            self.bring_over(&mut connection, pass.character).await?;
            found = read_character(&mut connection, pass.character).await?;
        }
        let (mut character, saved) = found.ok_or(sqlx::Error::RowNotFound)?;
        if let Some(lost) = legacy::unreachable_item(&character.items) {
            return Err(LoadError::LostItem(lost));
        }
        // These belong to the website, which may have changed them.
        character.account = pass.account;
        character.premium_until = pass.premium_until;
        character.rank = pass.rank;
        character.circle = social::circle(&mut connection, pass.account).await?;
        // The others read at the same time may need it.
        drop(connection);
        character.facts = crate::account::facts(&self.database, pass.account).await?;
        // Before the login is noted, which makes the account a present one.
        if let Some(gift) = homecoming::welcome(&self.database, &pass).await? {
            character.homecoming = Some(gift.number);
            character.premium_until = gift.premium_until;
        }
        Ok((character, saved))
    }

    async fn bring_over(
        &self,
        connection: &mut MySqlConnection,
        id: u32,
    ) -> Result<(), ImportError> {
        let mut character = legacy::read(&self.database, id, || self.next_item()).await?;
        info!(
            "bringing {:?} over from the old database, with {} items",
            character.name,
            character.items.len()
        );
        // Friends come with the first character of the account only: the list
        // may have changed since.
        let known: i64 = sqlx::query_scalar("SELECT COUNT(*) FROM characters WHERE account_id = ?")
            .bind(character.account)
            .fetch_one(&mut *connection)
            .await?;
        if known == 0 && self.database.has_old_game {
            let friends = legacy::friends(&self.database.website, character.account).await?;
            character.progress.friends = friends;
        }
        free_name(connection, id, &character.name).await?;
        let mut tries = 1;
        while let Err(problem) = write_new_character(connection, &character).await {
            // The database undid all of it, for the sake of another.
            if tries == 3 || !is_deadlock(&problem) {
                return Err(problem.into());
            }
            tries += 1;
        }
        Ok(())
    }

    /// Makes sure that a character is in the database of the game.
    async fn settle_in(&self, id: u32) -> Result<(), ImportError> {
        let known: Option<u32> = sqlx::query_scalar("SELECT id FROM characters WHERE id = ?")
            .bind(id)
            .fetch_optional(&self.database.game)
            .await?;
        if known.is_none() {
            let mut connection = self.database.game.acquire().await?;
            self.bring_over(&mut connection, id).await?;
        }
        Ok(())
    }
}

impl Worker {
    async fn run(
        mut self,
        mut inbox: mpsc::UnboundedReceiver<Request>,
    ) -> Result<(), StorageError> {
        let mut next = self.take(&mut inbox).await;
        while let Some(request) = next.take() {
            match request {
                Request::Load { pass, reply } => {
                    // Whoever waits right behind is read along. A save in
                    // between still has to come first.
                    let mut waiters = vec![Waiter { pass, reply }];
                    while waiters.len() < LOADS as usize {
                        match inbox.try_recv().inspect(|_| self.meter.taken()) {
                            Ok(Request::Load { pass, reply })
                                if waiters.iter().all(|it| it.pass.account != pass.account) =>
                            {
                                waiters.push(Waiter { pass, reply });
                            }
                            Ok(other) => {
                                next = Some(other);
                                break;
                            }
                            Err(_) => break,
                        }
                    }
                    self.load_all(waiters).await?;
                }
                Request::Find { name, reply } => {
                    let _ = reply.send(self.find(&name).await);
                }
                Request::Rank {
                    measure,
                    vocations,
                    most,
                    reply,
                } => {
                    // It may take long and changes nothing: nobody waits.
                    let pool = self.database.game.clone();
                    tokio::spawn(async move {
                        let ranked = chronicle::best(&pool, measure, &vocations, most).await;
                        let _ = reply.send(ranked);
                    });
                }
                Request::Report { report, reply } => {
                    let Database { game, website, .. } = self.database.clone();
                    tokio::spawn(async move {
                        let answer = report::file(&game, &website, *report).await;
                        let _ = reply.send(answer);
                    });
                }
                Request::Reports { after, most, reply } => {
                    let pool = self.database.game.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(report::waiting(&pool, after, most).await);
                    });
                }
                Request::SettleReport { number, by, reply } => {
                    let pool = self.database.game.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(report::settle(&pool, number, by).await);
                    });
                }
                Request::Coins { account, reply } => {
                    let website = self.database.website.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(purchase::coins(&website, account).await);
                    });
                }
                Request::Charge { bill, reply } => {
                    let id = (self.run, self.next_purchase);
                    self.next_purchase += 1;
                    tokio::spawn(charge(self.database.clone(), id, *bill, reply));
                }
                Request::GiveBack { purchase, reply } => {
                    let database = self.database.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(give_back(&database, purchase).await);
                    });
                }
                Request::Gift { gift, reply } => {
                    let website = self.database.website.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(purchase::give(&website, &gift).await);
                    });
                }
                Request::StoreHistory {
                    account,
                    page,
                    reply,
                } => {
                    let website = self.database.website.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(purchase::history(&website, account, page).await);
                    });
                }
                Request::CoinDetails {
                    account,
                    line,
                    reply,
                } => {
                    let game = self.database.game.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(coin_market::details(&game, account, line).await);
                    });
                }
                Request::Siblings { account, reply } => {
                    let database = self.database.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(purchase::siblings(&database, account).await);
                    });
                }
                Request::Befriend { by, deed, reply } => {
                    let database = self.database.clone();
                    tokio::spawn(async move {
                        let _ = reply.send(social::act(&database, &by, deed).await);
                    });
                }
                Request::NoteInStore { account, entry } => {
                    let website = self.database.website.clone();
                    tokio::spawn(async move {
                        let noted = purchase::note_alone(&website, account, &entry).await;
                        if let Err(problem) = noted {
                            warn!("could not note what was bought {entry:?}: {problem}");
                        }
                    });
                }
                Request::Save(first) => {
                    // What waits behind is written in the same go: the disk
                    // takes as long to confirm one save as to confirm many.
                    let mut groups = vec![first];
                    while groups.len() < GROUPS {
                        match inbox.try_recv().inspect(|_| self.meter.taken()) {
                            Ok(Request::Save(group)) => groups.push(group),
                            Ok(load) => {
                                next = Some(load);
                                break;
                            }
                            Err(_) => break,
                        }
                    }
                    let began = Instant::now();
                    self.save_all(groups).await?;
                    self.meter.saved(began.elapsed());
                    if !self.held.is_empty() && self.tried_at.elapsed() >= RETRY {
                        self.tried_at = Instant::now();
                        self.retry(|_| true).await?;
                    }
                    self.pay_coins().await;
                }
            }
            self.meter.refused(self.held.len());
            if next.is_none() {
                next = self.take(&mut inbox).await;
            }
        }
        self.retry(|_| true).await?;
        self.pay_coins().await;
        for save in &self.held {
            error!("lost at the end: {save:?}");
        }
        match self.held.len() {
            0 => Ok(()),
            refused => Err(StorageError::Refused(refused)),
        }
    }

    async fn take(&self, inbox: &mut mpsc::UnboundedReceiver<Request>) -> Option<Request> {
        inbox.recv().await.inspect(|_| self.meter.taken())
    }

    async fn load_all(&mut self, waiters: Vec<Waiter>) -> Result<(), StorageError> {
        let ids: Vec<u32> = waiters.iter().map(|it| it.pass.character).collect();
        self.retry(|save| ids.iter().any(|&id| save.concerns(id)))
            .await?;
        let mut loads = JoinSet::new();
        for Waiter { pass, reply } in waiters {
            if self.held.iter().any(|save| save.concerns(pass.character)) {
                let _ = reply.send(Err(LoadError::Unsaved));
                continue;
            }
            let importer = self.importer.clone();
            loads.spawn(async move { (importer.load(pass).await, reply) });
        }
        let mut entered = Vec::new();
        while let Some(loaded) = loads.join_next().await {
            let (loaded, reply) = match loaded {
                Ok(loaded) => loaded,
                // Its reply is gone too, which tells who waits.
                Err(problem) => {
                    error!("reading a character crashed: {problem}");
                    continue;
                }
            };
            let loaded = loaded.map(|(character, saved)| {
                entered.push(character.id);
                self.saved.insert(character.id, saved);
                character
            });
            // The client may have given up waiting, which is fine.
            let _ = reply.send(loaded);
        }
        self.note_logins(&entered).await;
        Ok(())
    }

    async fn find(&self, name: &str) -> Result<Option<Known>, LoadError> {
        if let Some(known) = self.tenant_named(name).await? {
            return Ok(Some(known));
        }
        let Some(id) = legacy::find(&self.database.website, name).await? else {
            return Ok(None);
        };
        self.importer.settle_in(id).await?;
        Ok(self.tenant_named(name).await?)
    }

    async fn tenant_named(&self, name: &str) -> Result<Option<Known>, sqlx::Error> {
        let query = "SELECT id, account_id, name, vocation FROM characters WHERE name = ?";
        let row = sqlx::query(query)
            .bind(name)
            .fetch_optional(&self.database.game)
            .await?;
        let Some(row) = row else { return Ok(None) };
        Ok(Some(Known {
            tenant: Tenant {
                character: row.try_get("id")?,
                account: row.try_get("account_id")?,
                name: row.try_get::<String, _>("name")?.into(),
            },
            vocation: row.try_get("vocation")?,
        }))
    }

    /// Done after the players are let in, who do not have to wait for it.
    async fn note_logins(&self, characters: &[u32]) {
        if characters.is_empty() {
            return;
        }
        let noted = "UPDATE characters SET last_login_at = UTC_TIMESTAMP() WHERE id IN (";
        if let Err(error) = update_these(&self.database.game, noted, characters).await {
            warn!("could not note the login of {characters:?}: {error}");
        }
        let told = "UPDATE players SET lastlogin = UNIX_TIMESTAMP() WHERE id IN (";
        if let Err(error) = update_these(&self.database.website, told, characters).await {
            warn!("the website does not know of the login of {characters:?}: {error}");
        }
    }

    /// Tells the website, which sees by it who still plays, that characters
    /// left. They are saved already, whatever happens here.
    async fn tell_logouts(&self, characters: &[u32]) {
        for some in characters.chunks(BATCH) {
            let told = "UPDATE players SET lastlogout = UNIX_TIMESTAMP() WHERE id IN (";
            if let Err(error) = update_these(&self.database.website, told, some).await {
                warn!("the website does not know that {some:?} left: {error}");
            }
        }
    }

    async fn save_all(&mut self, groups: Vec<Save>) -> Result<(), StorageError> {
        // What was refused before is tried apart, unless it has to do with
        // one of these.
        let alone = groups.len() == 1;
        let free = groups
            .iter()
            .all(|new| !self.held.iter().any(|old| old.is_tied_to(new)));
        if free && !alone {
            let all = merge(groups.iter().cloned());
            if self.save(&all).await?.is_ok() {
                return Ok(());
            }
        }
        // One refused group must not take the others down with it.
        for group in groups {
            let ties = |old: &mut Save| old.is_tied_to(&group);
            let old: Vec<_> = self.held.extract_if(.., ties).collect();
            let save = merge(old.into_iter().chain([group]));
            if let Err(problem) = self.save(&save).await? {
                self.hold(save, &problem);
            }
        }
        Ok(())
    }

    /// Keeps a refused save: nobody it concerns is read until it is written,
    /// and whatever has to do with it goes along.
    fn hold(&mut self, save: Save, problem: &StorageError) {
        let ids = save.characters.iter().map(|one| one.character);
        let ids: Vec<_> = ids.collect();
        // It answered, even if with a no.
        self.meter.reached(true);
        error!("characters {ids:?} were NOT saved and are barred until it works: {problem}");
        // It may have to do with others that had nothing to do with its parts.
        let ties = |old: &mut Save| old.is_tied_to(&save);
        let old: Vec<_> = self.held.extract_if(.., ties).collect();
        self.held.push(merge(old.into_iter().chain([save])));
    }

    /// Tries to write what was refused.
    async fn retry(&mut self, which: impl Fn(&Save) -> bool) -> Result<(), StorageError> {
        let chosen: Vec<_> = self.held.extract_if(.., |save| which(save)).collect();
        for save in chosen {
            let ids = save.characters.iter().map(|one| one.character);
            let ids: Vec<_> = ids.collect();
            match self.save(&save).await? {
                Ok(()) => info!("what was refused is saved now, of characters {ids:?}"),
                Err(problem) => self.hold(save, &problem),
            }
        }
        Ok(())
    }

    /// Writes a save in one go, insisting while the database is out of
    /// reach. The inner error tells why it was refused.
    async fn save(&mut self, save: &Save) -> Result<Result<(), StorageError>, StorageError> {
        const PAUSE: Duration = Duration::from_secs(1);
        let mut deliveries = save.deliveries.clone();
        while let Err(problem) = self.check_receivers(&mut deliveries).await {
            match problem {
                ImportError::Database(problem) if is_passing(&problem) => {
                    warn!("could not save, trying again: {problem}");
                    self.meter.reached(false);
                    tokio::time::sleep(PAUSE).await;
                }
                problem => return Ok(Err(problem.into())),
            }
        }
        let (after, houses) = match self.arrange(save, &deliveries) {
            Ok(after) => after,
            Err(problem) => return Ok(Err(problem)),
        };
        let number = self.saves + 1;
        loop {
            let written = self.try_save((&after, &houses), save, &deliveries, number);
            match written.await {
                Ok(()) => break,
                Err(StorageError::Superseded) => return Err(StorageError::Superseded),
                Err(StorageError::Database(problem)) if is_passing(&problem) => {
                    warn!("could not save, trying again: {problem}");
                    self.meter.reached(false);
                    tokio::time::sleep(PAUSE).await;
                    // The connection may have broken after everything was
                    // written.
                    let written = loop {
                        match self.last_written().await {
                            Ok(written) => break written,
                            Err(problem) => {
                                warn!("the database is still out of reach: {problem}");
                                tokio::time::sleep(PAUSE).await;
                            }
                        }
                    };
                    if written == number {
                        break;
                    }
                }
                Err(problem) => return Ok(Err(problem)),
            }
        }
        self.meter.reached(true);
        self.saves = number;
        self.owes |= !save.market.coins.is_empty();
        let mut left = Vec::new();
        for (character, items) in after {
            let id = character.character;
            if character.leaving {
                left.push(id);
                self.saved.remove(&id);
            } else {
                let progress = character.progress.clone();
                self.saved.insert(id, Saved { progress, items });
            }
        }
        self.saved_houses.extend(houses);
        self.tell_logouts(&left).await;
        Ok(Ok(()))
    }

    /// Pays accounts the coins that saves wrote they get. What fails waits for
    /// the next save.
    async fn pay_coins(&mut self) {
        if !self.owes {
            return;
        }
        let (accounts, is_left) = coin_market::settle(&self.database).await;
        self.owes = is_left;
        for account in accounts {
            // Nobody listens any more while the server closes.
            let _ = self.credits.send(account);
        }
    }

    /// Characters who get something may still be only in the old database, or
    /// not exist any more.
    async fn check_receivers(&self, deliveries: &mut Vec<Delivery>) -> Result<(), ImportError> {
        let mut gone = HashSet::new();
        for delivery in &*deliveries {
            let id = delivery.character;
            if self.saved.contains_key(&id) || gone.contains(&id) {
                continue;
            }
            match self.importer.settle_in(id).await {
                Ok(()) => {}
                Err(ImportError::Missing) => {
                    warn!("character {id} is gone and does not get {delivery:?}");
                    gone.insert(id);
                }
                Err(problem) => return Err(problem),
            }
        }
        deliveries.retain(|delivery| !gone.contains(&delivery.character));
        Ok(())
    }

    /// Reads the houses, brought from the old database once, along with
    /// everyone who has to do with them.
    async fn open_estate(&mut self) -> Result<Estate, StorageError> {
        let imported: bool = sqlx::query_scalar("SELECT houses_imported_at IS NOT NULL FROM world")
            .fetch_one(&self.database.game)
            .await?;
        if !imported {
            self.bring_houses_over().await?;
        }
        let mut connection = self.database.game.acquire().await?;
        let mut estate = house::read(&mut connection).await?;
        house::read_premium(&mut estate, &self.database.website).await?;
        let query = format!(
            "SELECT {} FROM items WHERE house_id IS NOT NULL ORDER BY position, id",
            item::COLUMNS
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query))
            .fetch_all(&mut *connection)
            .await?;
        let mut items: HashMap<u32, Vec<StoredItem>> = HashMap::new();
        for row in &rows {
            let (item, position) = item_from(row)?;
            let house = row.try_get("house_id")?;
            let holder = Holder::House(house);
            items.entry(house).or_default().push(item.clone());
            let saved = SavedItem {
                holder,
                position,
                item,
            };
            let house = self.saved_houses.entry(house).or_default();
            house.insert(saved.item.id, saved);
        }
        for state in &mut estate.houses {
            state.items = items.remove(&state.record.id).unwrap_or_default();
        }
        Ok(estate)
    }

    async fn bring_houses_over(&mut self) -> Result<(), StorageError> {
        legacy::tell_left_behind(&self.database.website)
            .await
            .map_err(ImportError::from)?;
        let next_item = || self.importer.next_item();
        let houses = legacy::houses(&self.database.website, next_item).await?;
        for record in houses.iter().map(|house| &house.record) {
            let owner = record.owner.as_ref();
            let bidder = record.offer.as_ref().map(|offer| &offer.by);
            for tenant in owner.into_iter().chain(bidder) {
                match self.importer.settle_in(tenant.character).await {
                    // It is dealt with when the houses are settled.
                    Ok(()) | Err(ImportError::Missing) => {}
                    Err(problem) => {
                        // Going on would take the house from its owner.
                        error!("character {} has to be repaired first", tenant.character);
                        return Err(problem.into());
                    }
                }
            }
        }
        let mut transaction = self.database.game.begin().await?;
        for state in &houses {
            house::write(&mut transaction, &state.record).await?;
            let holder = Holder::House(state.record.id);
            let items = positioned(&state.items, holder, &HashMap::new());
            write_items(&mut transaction, items.values(), false).await?;
        }
        sqlx::query("UPDATE world SET houses_imported_at = UTC_TIMESTAMP()")
            .execute(&mut *transaction)
            .await?;
        transaction.commit().await?;
        let items: usize = houses.iter().map(|house| house.items.len()).sum();
        info!("brought {} houses over, with {items} items", houses.len());
        Ok(())
    }

    /// Reads the market, brought from the old database once.
    async fn open_market(&mut self) -> Result<MarketState, StorageError> {
        let imported: bool = sqlx::query_scalar("SELECT market_imported_at IS NOT NULL FROM world")
            .fetch_one(&self.database.game)
            .await?;
        if !imported {
            let mut old = legacy::market(&self.database.website).await?;
            let mut gone = HashSet::new();
            let owners = old.offers.iter().filter_map(|(_, offer)| offer.as_ref());
            let owners: HashSet<u32> = owners.map(|offer| offer.by.character).collect();
            for character in owners {
                match self.importer.settle_in(character).await {
                    Ok(()) => {}
                    Err(ImportError::Missing) => {
                        gone.insert(character);
                    }
                    Err(problem) => {
                        // Going on would lose what it has for sale.
                        error!("character {character} has to be repaired first");
                        return Err(problem.into());
                    }
                }
            }
            old.offers.retain(|(_, offer)| {
                let owner = offer.as_ref().map(|offer| offer.by.character);
                owner.is_some_and(|owner| !gone.contains(&owner))
            });
            let mut transaction = self.database.game.begin().await?;
            market::write(&mut transaction, &old).await?;
            sqlx::query("UPDATE world SET market_imported_at = UTC_TIMESTAMP()")
                .execute(&mut *transaction)
                .await?;
            transaction.commit().await?;
            info!("brought {} offers of the market over", old.offers.len());
        }
        let mut connection = self.database.game.acquire().await?;
        Ok(market::read(&mut connection).await?)
    }

    async fn last_written(&self) -> Result<u64, sqlx::Error> {
        sqlx::query_scalar("SELECT saves FROM server_runs WHERE id = ?")
            .bind(self.run)
            .fetch_one(&self.database.game)
            .await
    }

    /// What the database has of these characters and houses.
    fn before(
        &self,
        characters: impl Iterator<Item = u32>,
        houses: &[HouseState],
    ) -> HashMap<u64, &SavedItem> {
        let characters = characters.filter_map(|id| self.saved.get(&id));
        let characters = characters.map(|saved| &saved.items);
        let houses = houses.iter();
        let houses = houses.filter_map(|house| self.saved_houses.get(&house.record.id));
        characters
            .chain(houses)
            .flatten()
            .map(|(&id, item)| (id, item))
            .collect()
    }

    /// Gives the items of each character and house their positions, making
    /// sure that none is in two places.
    fn arrange<'a>(
        &self,
        save: &'a Save,
        deliveries: &[Delivery],
    ) -> Result<(CharactersAfter<'a>, HashMap<u32, SavedItems>), StorageError> {
        let characters = &save.characters;
        let ids = characters.iter().map(|one| one.character);
        let before = self.before(ids, &save.houses);
        let after: Vec<_> = characters
            .iter()
            .map(|character| {
                let holder = Holder::Character(character.character);
                (character, positioned(&character.items, holder, &before))
            })
            .collect();
        let houses = save.houses.iter().map(|house| {
            let id = house.record.id;
            (id, positioned(&house.items, Holder::House(id), &before))
        });
        let houses = houses.collect();
        let mut seen = HashSet::new();
        let carried = characters.iter().flat_map(|character| &character.items);
        let delivered = deliveries.iter().flat_map(|delivery| &delivery.items);
        let on_floors = save.houses.iter().flat_map(|house| &house.items);
        let mut all = carried.chain(delivered).chain(on_floors);
        match all.find(|item| !seen.insert(item.id)) {
            Some(twice) => Err(StorageError::Duplicated(twice.id)),
            None => Ok((after, houses)),
        }
    }

    async fn try_save(
        &self,
        (after, houses): (&CharactersAfter<'_>, &HashMap<u32, SavedItems>),
        save: &Save,
        deliveries: &[Delivery],
        number: u64,
    ) -> Result<(), StorageError> {
        let ids = after.iter().map(|(character, _)| character.character);
        let before = self.before(ids, &save.houses);
        let mut transaction = self.database.game.begin().await?;
        // Shared, so that a new server waits for this save to finish.
        let latest: u32 =
            sqlx::query_scalar("SELECT id FROM server_runs ORDER BY id DESC LIMIT 1 FOR SHARE")
                .fetch_one(&mut *transaction)
                .await?;
        if u64::from(latest) != self.run {
            return Err(StorageError::Superseded);
        }
        sqlx::query("UPDATE server_runs SET saves = ? WHERE id = ?")
            .bind(number)
            .bind(self.run)
            .execute(&mut *transaction)
            .await?;
        for (character, _) in after {
            let id = character.character;
            let before = self.saved.get(&id).map(|saved| &saved.progress);
            if before.map(Progress::columns) != Some(character.progress.columns()) {
                update_character(&mut transaction, id, &character.progress).await?;
            }
            if character.leaving {
                sqlx::query("UPDATE characters SET last_logout_at = UTC_TIMESTAMP() WHERE id = ?")
                    .bind(id)
                    .execute(&mut *transaction)
                    .await?;
            }
            character
                .progress
                .write_rest(&mut transaction, id, before)
                .await?;
        }
        let mut delivered = SavedItems::new();
        for delivery in deliveries {
            delivered.extend(deliver(&mut transaction, delivery).await?);
        }
        for house in &save.houses {
            house::write(&mut transaction, &house.record).await?;
        }
        house::write_debts(&mut transaction, &save.debts).await?;
        market::write(&mut transaction, &save.market).await?;
        let items = || {
            let carried = after.iter().flat_map(|(_, items)| items);
            carried.chain(&delivered).chain(houses.values().flatten())
        };
        let left: HashSet<u64> = items().map(|(&id, _)| id).collect();
        let gone: Vec<u64> = before
            .keys()
            .copied()
            .filter(|id| !left.contains(id))
            .collect();
        delete_items(&mut transaction, &gone).await?;
        let changed = items().filter(|(id, item)| before.get(id).is_some_and(|old| old != item));
        write_items(&mut transaction, changed.map(|(_, item)| item), true).await?;
        let new = items().filter(|(id, _)| !before.contains_key(id));
        write_items(&mut transaction, new.map(|(_, item)| item), false).await?;
        guild::write(&mut transaction, &save.guilds).await?;
        let world = save.world.iter();
        let world = world.map(|(name, value)| (name, value.as_ref()));
        data::write(&mut transaction, Owner::World, world).await?;
        for character in &save.characters {
            let id = character.character;
            let changes = character
                .data
                .iter()
                .map(|(name, value)| (name, value.as_ref()));
            data::write(&mut transaction, Owner::Character(id), changes).await?;
        }
        let bought = save.characters.iter();
        let bought = bought.flat_map(|character| &character.purchases);
        purchase::deliver(&mut transaction, bought.copied()).await?;
        let returned = save.characters.iter();
        let returned = returned.filter_map(|character| character.homecoming);
        homecoming::deliver(&mut transaction, returned).await?;
        transaction.commit().await?;
        Ok(())
    }
}

/// Runs a statement that ends where the list of ids begins.
async fn update_these(pool: &MySqlPool, start: &str, ids: &[u32]) -> Result<(), sqlx::Error> {
    let mut query = QueryBuilder::<MySql>::new(start);
    let mut list = query.separated(", ");
    for &id in ids {
        list.push_bind(id);
    }
    query.push(")").build().execute(pool).await?;
    Ok(())
}

/// Charges, and if nobody can tell whether it worked, undoes it.
async fn charge(
    database: Database,
    id: (u64, u64),
    bill: Bill,
    reply: oneshot::Sender<Result<Charge, sqlx::Error>>,
) {
    let charged = purchase::charge(&database, id, &bill).await;
    let paid = matches!(charged, Ok(Charge::Paid { .. }));
    // The connection may have broken after everything was written.
    let doubtful = charged.is_err();
    let heard = reply.send(charged).is_ok();
    if doubtful || (paid && !heard) {
        give_back(&database, id.1).await;
    }
}

/// Gives coins back, insisting while the database is out of reach.
async fn give_back(database: &Database, purchase: u64) -> Option<Coins> {
    const PAUSE: Duration = Duration::from_secs(1);
    loop {
        match purchase::give_back(database, purchase).await {
            Ok(coins) => return coins,
            Err(problem) if is_passing(&problem) => {
                warn!("could not give coins back, trying again: {problem}");
                tokio::time::sleep(PAUSE).await;
            }
            Err(problem) => {
                error!("purchase {purchase} waits for the next start to be given back: {problem}");
                return None;
            }
        }
    }
}

/// Characters to be saved and the items each one has now.
type CharactersAfter<'a> = Vec<(&'a CharacterSave, SavedItems)>;

/// Something only the newest save has right. Two saves that write the same one
/// have to be written together, or in order.
#[derive(PartialEq, Eq, Hash)]
enum Subject<'a> {
    Character(u32),
    House(u32),
    Guild(u32),
    War(u32),
    Debtor(u32),
    Offer(OfferKey),
    World(&'a str),
}

impl Save {
    fn subjects(&self) -> impl Iterator<Item = Subject<'_>> {
        let characters = self.characters.iter();
        let characters = characters.map(|it| Subject::Character(it.character));
        let houses = self.houses.iter().map(|it| Subject::House(it.record.id));
        let guilds = self.guilds.iter().map(|change| match change {
            GuildChange::Bank { guild, .. } | GuildChange::Motto { guild, .. } => {
                Subject::Guild(*guild)
            }
            GuildChange::Kill { war, .. } | GuildChange::WarOver { war, .. } => Subject::War(*war),
        });
        let debtors = self.debts.iter().map(|&(id, _)| Subject::Debtor(id));
        let offers = self.market.offers.iter();
        let offers = offers.map(|&(key, _)| Subject::Offer(key));
        let world = self.world.iter().map(|(name, _)| Subject::World(name));
        let of_all = debtors.chain(offers).chain(world);
        characters.chain(houses).chain(guilds).chain(of_all)
    }

    fn has_character(&self, id: u32) -> bool {
        self.characters.iter().any(|one| one.character == id)
    }

    /// Whether a character is not what the database says, because of this.
    fn concerns(&self, id: u32) -> bool {
        self.has_character(id) || self.deliveries.iter().any(|it| it.character == id)
    }

    /// Whether writing one of them alone could undo or repeat the other.
    fn is_tied_to(&self, other: &Self) -> bool {
        let gives = |from: &Self, to: &Self| {
            let mut receivers = from.deliveries.iter();
            receivers.any(|delivery| to.has_character(delivery.character))
        };
        let subjects: HashSet<_> = self.subjects().collect();
        gives(self, other)
            || gives(other, self)
            || other.subjects().any(|subject| subjects.contains(&subject))
    }
}

/// Makes one save of many, from the oldest to the newest. Of what each one
/// writes whole only the last state matters; everything else adds up. An item
/// on its way to somebody that a later state still has stays where it is.
fn merge(saves: impl IntoIterator<Item = Save>) -> Save {
    let mut all = Save::default();
    let mut places = HashMap::new();
    let mut houses = HashMap::new();
    let mut world = Pending::new();
    for save in saves {
        settle(&mut all.deliveries, &save);
        for mut character in save.characters {
            let last = all.characters.len();
            let place = *places.entry(character.character).or_insert(last);
            if let Some(old) = all.characters.get_mut(place) {
                let mut data = std::mem::take(&mut old.data);
                data.append(&mut character.data);
                character.data = data;
                let mut purchases = std::mem::take(&mut old.purchases);
                purchases.append(&mut character.purchases);
                character.purchases = purchases;
                character.homecoming = character.homecoming.or(old.homecoming);
                *old = character;
            } else {
                all.characters.push(character);
            }
        }
        for house in save.houses {
            let last = all.houses.len();
            let place = *houses.entry(house.record.id).or_insert(last);
            match all.houses.get_mut(place) {
                Some(old) => *old = house,
                None => all.houses.push(house),
            }
        }
        all.deliveries.extend(save.deliveries);
        all.guilds.extend(save.guilds);
        all.debts.extend(save.debts);
        all.market.offers.extend(save.market.offers);
        all.market.deals.extend(save.market.deals);
        all.market.coins.extend(save.market.coins);
        world.extend(save.world);
    }
    for character in &mut all.characters {
        let data: Pending = character.data.drain(..).collect();
        character.data.extend(data);
    }
    all.world = world.into_iter().collect();
    all
}

/// Takes from older deliveries what a newer save still has elsewhere, which
/// would otherwise be refused for ever as being in two places.
fn settle(deliveries: &mut [Delivery], newer: &Save) {
    if deliveries.is_empty() {
        return;
    }
    let carried = newer.characters.iter().flat_map(|one| &one.items);
    let on_floors = newer.houses.iter().flat_map(|one| &one.items);
    let there: HashSet<u64> = carried.chain(on_floors).map(|item| item.id).collect();
    for delivery in deliveries {
        let taken = |item: &mut StoredItem| there.contains(&item.id);
        let gone: HashSet<u64> = delivery
            .items
            .extract_if(.., taken)
            .map(|item| item.id)
            .collect();
        if gone.is_empty() {
            continue;
        }
        warn!("items {gone:?} are not delivered: they are still with who had them");
        for item in &mut delivery.items {
            if matches!(item.place, ItemPlace::Inside(outer) if gone.contains(&outer)) {
                item.place = ItemPlace::Kept(ItemPlace::INBOX);
            }
        }
    }
}

/// The website may have given the character another name or account.
async fn follow_website(
    connection: &mut MySqlConnection,
    character: &mut Character,
    pass: &Pass,
) -> Result<(), sqlx::Error> {
    let same_name = pass.name.is_empty() || character.name == pass.name;
    if same_name && character.account == pass.account {
        return Ok(());
    }
    if !same_name {
        free_name(connection, character.id, &pass.name).await?;
        info!("{:?} is now called {:?}", character.name, pass.name);
        character.name.clone_from(&pass.name);
    }
    sqlx::query("UPDATE characters SET name = ?, account_id = ? WHERE id = ?")
        .bind(&*character.name)
        .bind(pass.account)
        .bind(character.id)
        .execute(&mut *connection)
        .await?;
    Ok(())
}

/// Names belong to the website: whoever still has here one that it gave to
/// another gets its own when it comes back.
async fn free_name(
    connection: &mut MySqlConnection,
    id: u32,
    name: &str,
) -> Result<(), sqlx::Error> {
    sqlx::query("UPDATE characters SET name = CONCAT('#', id) WHERE name = ? AND id <> ?")
        .bind(name)
        .bind(id)
        .execute(&mut *connection)
        .await?;
    Ok(())
}

/// Every guild and the wars between them, brought from the old database once.
async fn guilds(database: &Database) -> Result<(Vec<GuildRecord>, Vec<GuildWar>), sqlx::Error> {
    let mut transaction = database.game.begin().await?;
    let imported: bool = sqlx::query_scalar("SELECT guilds_imported_at IS NOT NULL FROM world")
        .fetch_one(&mut *transaction)
        .await?;
    if !imported {
        let count = legacy::bring_guilds_over(&database.website, &mut transaction).await?;
        info!("brought {count} guilds over");
        sqlx::query("UPDATE world SET guilds_imported_at = UTC_TIMESTAMP()")
            .execute(&mut *transaction)
            .await?;
    }
    let guilds = guild::read(&mut transaction, None).await?;
    transaction.commit().await?;
    Ok(guilds)
}

/// What scripts keep about the world, brought from the old database once.
async fn world_data(database: &Database) -> Result<Vec<(String, Data)>, StorageError> {
    let mut transaction = database.game.begin().await?;
    let imported: bool = sqlx::query_scalar("SELECT data_imported_at IS NOT NULL FROM world")
        .fetch_one(&mut *transaction)
        .await?;
    if !imported {
        let old = legacy::world_data(&database.website).await?;
        info!("bringing {} values of the world over", old.len());
        let values = old.iter().map(|(name, value)| (name, Some(value)));
        data::write(&mut transaction, Owner::World, values).await?;
        sqlx::query("UPDATE world SET data_imported_at = UTC_TIMESTAMP()")
            .execute(&mut *transaction)
            .await?;
    }
    let data = data::read(&mut transaction, Owner::World).await?;
    transaction.commit().await?;
    Ok(data)
}

/// The last state of each character. Older ones are already out of date.
/// Changes the bank of a character who is not in the world and gives the
/// items for it a place before everything else that is kept.
async fn deliver(
    connection: &mut MySqlConnection,
    delivery: &Delivery,
) -> Result<SavedItems, sqlx::Error> {
    let id = delivery.character;
    if delivery.gold < 0 {
        let cost = delivery.gold.unsigned_abs();
        sqlx::query(
            "UPDATE character_banks SET balance = IF(balance > ?, balance - ?, 0) \
             WHERE character_id = ?",
        )
        .bind(cost)
        .bind(cost)
        .bind(id)
        .execute(&mut *connection)
        .await?;
    }
    if delivery.gold > 0 {
        sqlx::query(
            "INSERT INTO character_banks (character_id, balance) VALUES (?, ?) \
             AS new ON DUPLICATE KEY UPDATE \
             balance = character_banks.balance + new.balance",
        )
        .bind(id)
        .bind(delivery.gold)
        .execute(&mut *connection)
        .await?;
    }
    if delivery.items.is_empty() {
        return Ok(SavedItems::new());
    }
    let first: i32 = sqlx::query_scalar(
        "SELECT COALESCE(MIN(position), 0) FROM items \
         WHERE character_id = ? AND kept_in IS NOT NULL",
    )
    .bind(id)
    .fetch_one(&mut *connection)
    .await?;
    let mut items = positioned(&delivery.items, Holder::Character(id), &HashMap::new());
    for item in items.values_mut() {
        if matches!(item.item.place, ItemPlace::Kept(_)) {
            item.position = item.position.saturating_add(first).saturating_sub(1);
        }
    }
    Ok(items)
}

/// Problems that go away by themselves, unlike a refused value.
fn is_passing(problem: &sqlx::Error) -> bool {
    const PASSING: [u16; 11] = [
        1021, // The disk is full.
        1040, // Too many connections.
        1053, // Shutting down.
        1114, // A table is full.
        1205, // Waited too long for a lock.
        1213, // Deadlock.
        1290, // Read only for now.
        1317, // Interrupted.
        1836, // Read only for now.
        3024, // It took too long.
        3100, // Another server of the group did not answer.
    ];
    match problem {
        sqlx::Error::Io(_)
        | sqlx::Error::Tls(_)
        | sqlx::Error::Protocol(_)
        | sqlx::Error::PoolTimedOut
        | sqlx::Error::WorkerCrashed => true,
        _ => number_of(problem).is_some_and(|number| PASSING.contains(&number)),
    }
}

fn is_deadlock(problem: &sqlx::Error) -> bool {
    number_of(problem) == Some(1213)
}

/// What the database calls a problem, if it comes from there.
fn number_of(problem: &sqlx::Error) -> Option<u16> {
    let error = problem.as_database_error()?;
    let error = error.try_downcast_ref::<sqlx::mysql::MySqlDatabaseError>()?;
    Some(error.number())
}

/// Gives each item a position, keeping the ones it already had. Only their
/// order matters, so an item put in front takes a smaller number and no other
/// one has to be written again.
fn positioned(
    items: &[StoredItem],
    holder: Holder,
    before: &HashMap<u64, &SavedItem>,
) -> SavedItems {
    let mut following: HashMap<ItemPlace, i32> = HashMap::new();
    items
        .iter()
        .rev()
        .map(|item| {
            let position = if let ItemPlace::Body(slot) = item.place {
                i32::from(slot)
            } else {
                let known = before
                    .get(&item.id)
                    .filter(|old| old.item.place == item.place)
                    .map(|old| old.position);
                let next = following.get(&item.place).copied();
                let position = match (known, next) {
                    (Some(known), Some(next)) if known < next => known,
                    (_, Some(next)) => next.saturating_sub(1),
                    (known, None) => known.unwrap_or(0),
                };
                following.insert(item.place, position);
                position
            };
            let saved = SavedItem {
                holder,
                position,
                item: item.clone(),
            };
            (item.id, saved)
        })
        .collect()
}

async fn update_character(
    connection: &mut MySqlConnection,
    id: u32,
    progress: &Progress,
) -> Result<(), sqlx::Error> {
    let mut query = QueryBuilder::<MySql>::new("UPDATE characters SET ");
    let mut parts = query.separated(", ");
    for (column, value) in progress::COLUMNS.split(", ").zip(progress.columns()) {
        parts.push(column);
        parts.push_unseparated(" = ").push_bind_unseparated(value);
    }
    query.push(" WHERE id = ").push_bind(id);
    query.build().execute(connection).await?;
    Ok(())
}

async fn read_character(
    connection: &mut MySqlConnection,
    id: u32,
) -> Result<Option<(Character, Saved)>, sqlx::Error> {
    let query = format!(
        "SELECT id, account_id, name, {}, \
         COALESCE(TIMESTAMPDIFF(SECOND, '1970-01-01', last_login_at), 0) AS last_login, \
         COALESCE(TIMESTAMPDIFF(SECOND, '1970-01-01', last_logout_at), 0) AS last_logout \
         FROM characters WHERE id = ?",
        progress::COLUMNS
    );
    let row = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(id)
        .fetch_optional(&mut *connection)
        .await?;
    let Some(row) = row else { return Ok(None) };
    let mut character = Character::from_row(&row)?;
    character.progress.read_rest(&mut *connection, id).await?;
    character.data = data::read(&mut *connection, Owner::Character(id)).await?;
    let (items, saved) = read_items(&mut *connection, id).await?;
    character.items = items;
    character.guild = guild::read_membership(connection, id).await?;
    let saved = Saved {
        progress: character.progress.clone(),
        items: saved,
    };
    Ok(Some((character, saved)))
}

async fn read_items(
    connection: &mut MySqlConnection,
    character: u32,
) -> Result<(Vec<StoredItem>, SavedItems), sqlx::Error> {
    let query = format!(
        "SELECT {} FROM items WHERE character_id = ? ORDER BY position, id",
        item::COLUMNS
    );
    let rows = sqlx::query(sqlx::AssertSqlSafe(query))
        .bind(character)
        .fetch_all(connection)
        .await?;
    let mut items = Vec::with_capacity(rows.len());
    let mut saved = SavedItems::with_capacity(rows.len());
    for row in &rows {
        let (item, position) = item_from(row)?;
        items.push(item.clone());
        let row = SavedItem {
            holder: Holder::Character(character),
            position,
            item,
        };
        saved.insert(row.item.id, row);
    }
    Ok((items, saved))
}

async fn write_new_character(
    connection: &mut MySqlConnection,
    character: &Character,
) -> Result<(), sqlx::Error> {
    use sqlx::Connection;
    // Otherwise what is looked for and not found locks the room others that
    // are written at the same time go to. It holds for one transaction.
    sqlx::query("SET TRANSACTION ISOLATION LEVEL READ COMMITTED")
        .execute(&mut *connection)
        .await?;
    let mut transaction = connection.begin().await?;
    let id = character.id;
    let mut query = QueryBuilder::<MySql>::new("INSERT INTO characters (id, account_id, name, ");
    query.push(progress::COLUMNS);
    query.push(", last_login_at, last_logout_at) VALUES (");
    let mut values = query.separated(", ");
    values
        .push_bind(id)
        .push_bind(character.account)
        .push_bind(character.name.clone());
    for value in character.progress.columns() {
        values.push_bind(value);
    }
    for time in [character.last_login, character.last_logout] {
        // Zero means that it never happened.
        values
            .push("IF(")
            .push_bind_unseparated(time)
            .push_unseparated(" = 0, NULL, TIMESTAMPADD(SECOND, ")
            .push_bind_unseparated(time)
            .push_unseparated(", '1970-01-01'))");
    }
    query.push(")").build().execute(&mut *transaction).await?;
    let progress = &character.progress;
    progress.write_rest(&mut transaction, id, None).await?;

    let items = positioned(&character.items, Holder::Character(id), &HashMap::new());
    write_items(&mut transaction, items.values(), false).await?;
    let values = character.data.iter();
    let values = values.map(|(name, value)| (name, Some(value)));
    data::write(&mut transaction, Owner::Character(character.id), values).await?;
    transaction.commit().await
}

async fn delete_items(connection: &mut MySqlConnection, ids: &[u64]) -> Result<(), sqlx::Error> {
    for batch in ids.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new("DELETE FROM items WHERE id IN (");
        let mut list = query.separated(", ");
        for &id in batch {
            list.push_bind(id);
        }
        query.push(")").build().execute(&mut *connection).await?;
    }
    Ok(())
}

/// Writes items. Those not `known` to be there must not exist yet: finding one
/// means that it was duplicated, and nothing is written.
async fn write_items(
    connection: &mut MySqlConnection,
    items: impl Iterator<Item = &SavedItem>,
    known: bool,
) -> Result<(), sqlx::Error> {
    let items: Vec<_> = items.collect();
    for batch in items.chunks(BATCH) {
        let mut query = QueryBuilder::<MySql>::new("INSERT INTO items (");
        query.push(item::COLUMNS).push(") ");
        query.push_values(batch, |mut row, saved| {
            let item = &saved.item;
            let (container, kept, tile) = match item.place {
                ItemPlace::Inside(container) => (Some(container), None, None),
                ItemPlace::Kept(number) => (None, Some(number), None),
                ItemPlace::Body(_) => (None, None, None),
                ItemPlace::Tile(tile) => (None, None, Some(tile)),
            };
            let (character, house) = match saved.holder {
                Holder::Character(id) => (Some(id), None),
                Holder::House(id) => (None, Some(id)),
            };
            row.push_bind(item.id)
                .push_bind(character)
                .push_bind(house)
                .push_bind(container)
                .push_bind(kept)
                .push_bind(saved.position)
                .push_bind(item.type_id)
                .push_bind(item.count)
                .push_bind(item.attributes.as_deref().map(attributes_to_json))
                .push_bind(tile.map(|tile| tile.x))
                .push_bind(tile.map(|tile| tile.y))
                .push_bind(tile.map(|tile| tile.z));
        });
        if known {
            query.push(
                " AS new ON DUPLICATE KEY UPDATE character_id = new.character_id, \
                 house_id = new.house_id, x = new.x, y = new.y, z = new.z, \
                 container_id = new.container_id, kept_in = new.kept_in, \
                 position = new.position, \
                 type_id = new.type_id, count = new.count, attributes = new.attributes",
            );
        }
        query.build().execute(&mut *connection).await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn coin(id: u64) -> StoredItem {
        StoredItem {
            id,
            place: ItemPlace::Inside(1),
            type_id: 3031,
            count: 1,
            attributes: None,
        }
    }

    #[test]
    fn an_item_put_in_front_changes_no_other() {
        let first = positioned(
            &[coin(10), coin(11), coin(12)],
            Holder::Character(1),
            &HashMap::new(),
        );
        let before: HashMap<_, _> = first.iter().map(|(&id, item)| (id, item)).collect();
        let second = positioned(
            &[coin(13), coin(10), coin(12)],
            Holder::Character(1),
            &before,
        );
        assert_eq!((&second[&10], &second[&12]), (&first[&10], &first[&12]));
        assert!(second[&13].position < second[&10].position);

        // Any other change of order is kept as well.
        let shuffled = positioned(
            &[coin(12), coin(10), coin(11)],
            Holder::Character(1),
            &before,
        );
        assert!(shuffled[&12].position < shuffled[&10].position);
        assert!(shuffled[&10].position < shuffled[&11].position);
    }
}
