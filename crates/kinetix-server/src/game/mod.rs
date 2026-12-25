// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The game thread: the only owner of the world.

mod bestiary;
mod bosstiary;
mod character;
mod chat;
mod clients;
mod desk;
mod exiva;
mod forge;
mod friends;
mod handling;
mod houses;
mod hunt;
mod imbuing;
mod inspect;
mod mail;
mod market;
mod pace;
mod podium;
mod prey;
mod proficiency;
mod profile;
mod rankings;
mod report;
mod session;
mod social;
mod status;
mod store;
mod team;
mod trade;
mod view;
mod wheel;

use std::{
    cell::RefCell,
    collections::{HashMap, HashSet, VecDeque},
    net::IpAddr,
    rc::Rc,
    thread::{self, JoinHandle},
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

use anyhow::Context;
use kinetix_core::{MarketChanges, Spot};
use kinetix_data::spawns::Spawn;
use kinetix_db::{Character, Delivery, LoadError, Pass, Save, Storage};
use kinetix_game::{
    Creature, CreatureId, Deal, Demand, Dress, MoveOrder, Posted, Refusal, Stow, Tactics, UseOn,
    UseOrder, World,
};
use kinetix_lua::{Engine, Folders, Report, ScriptError, SharedWorld};
use kinetix_protocol::{
    Chosen, ClientMessage, MAX_THINGS, Stowed, login_refused, ping_back, session_ended,
};
use tokio::{
    sync::{mpsc, oneshot, watch},
    task::JoinSet,
    time::sleep,
};
use tracing::{debug, error, info, warn};

use character::{creature_from, resume, save_of};
use clients::Clients;
pub use pace::Beat;
use pace::{Pace, Part};
use rankings::Rankings;
use session::Session;

/// One login of one client. A character that logs in again gets another.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SessionId(pub u64);

/// Everything the rest of the server can ask of the game.
#[derive(Debug)]
pub enum Command {
    Enter {
        session: SessionId,
        pass: Pass,
        address: IpAddr,
        /// Where the messages for the client go. Dropping it disconnects.
        outbox: mpsc::Sender<Vec<u8>>,
    },
    Input {
        session: SessionId,
        message: ClientMessage,
    },
    Leave {
        session: SessionId,
    },
    Shutdown,
}

/// Time between saves of a player who stays in the world.
const SAVE_EVERY: u64 = 5 * 60 * 1000;

/// Starts the game thread and waits for its scripts to be loaded. It ends on
/// [`Command::Shutdown`] or when nobody can send commands anymore.
///
/// # Errors
/// Fails if the system cannot start the thread or the scripts cannot be read.
pub async fn start(
    world: World,
    (storage, credited): (Storage, mpsc::UnboundedReceiver<u32>),
    scripts: Folders,
    [monsters, npcs]: [Vec<Spawn>; 2],
    (commands, beats): (mpsc::Receiver<Command>, watch::Sender<Beat>),
) -> anyhow::Result<JoinHandle<()>> {
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_time()
        .build()?;
    let (ready, loaded) = oneshot::channel();
    let thread = thread::Builder::new().name("game".into()).spawn(move || {
        // Scripts belong to this thread, so they are born in it.
        let game = Game::new(world, storage).and_then(|mut game| {
            game.credited = credited;
            game.beats = beats;
            game.load_scripts(&scripts)?;
            game.populate(&monsters, &npcs);
            Ok(game)
        });
        match game {
            Ok(game) => {
                // Nobody waits any more only if the server gave up starting.
                let _ = ready.send(Ok(()));
                runtime.block_on(game.run(commands));
            }
            Err(error) => {
                let _ = ready.send(Err(error.to_string()));
            }
        }
    })?;
    loaded
        .await
        .context("the game thread crashed while loading scripts")?
        .map_err(anyhow::Error::msg)?;
    Ok(thread)
}

/// A client waiting for its character to be read.
struct Arrival {
    session: SessionId,
    character: u32,
    address: IpAddr,
    outbox: mpsc::Sender<Vec<u8>>,
}

/// A character being read, for whoever still waits for it. Even if nobody
/// does, someone may come back for it before the answer.
struct Reading {
    character: u32,
    client: Option<Arrival>,
}

struct Game {
    world: SharedWorld,
    scripts: Engine,
    clients: Rc<Clients>,
    storage: Storage,
    /// Characters being read, with the account of each. There is never more
    /// than one for an account, nor one while the account is in the world: an
    /// answer that comes late could bring back an old state.
    loads: JoinSet<(u32, Result<Character, LoadError>)>,
    /// Who waits for each load, by account. Nobody, if the client left.
    arrivals: HashMap<u32, Reading>,
    /// Searches for who gets what was posted.
    finds: JoinSet<mail::Found>,
    /// Searches for new friends and for who gets a house, and how many each player waits for. Nothing
    /// is lost with them, so that saves do not wait.
    seeks: JoinSet<mail::Found>,
    seeking: HashMap<CreatureId, usize>,
    rankings: Rankings,
    ranks: JoinSet<rankings::Made>,
    rankings_at: u64,
    /// What players do with their coins, on its way.
    orders: JoinSet<store::Answered>,
    /// Accounts that got coins from the market.
    credited: mpsc::UnboundedReceiver<u32>,
    /// How the turns go, for whoever watches the server.
    beats: watch::Sender<Beat>,
    /// What players told the staff, on its way to the database, and who waits
    /// to hear that it got there.
    reports: JoinSet<report::Reported>,
    reporting: HashSet<CreatureId>,
    desks: desk::Desks,
    socials: social::Socials,
    /// Mail for characters who were read and are about to arrive.
    held_mail: Vec<(Posted, u32)>,
    /// When to save each player next, in order.
    saves: VecDeque<(u64, CreatureId)>,
    /// When to save what scripts keep about the world, if nothing else is
    /// saved before.
    world_saved_at: u64,
    players: HashMap<SessionId, CreatureId>,
    /// Players without a client who cannot leave yet, because they fight.
    stranded: HashSet<CreatureId>,
    /// Clients of players who died, until they have read so.
    dead: HashMap<SessionId, Session>,
    started: Instant,
}

impl Game {
    fn new(world: World, storage: Storage) -> Result<Self, ScriptError> {
        let mut world = world;
        world.set_epoch(unix_time());
        let world = Rc::new(RefCell::new(world));
        let clients = Rc::new(Clients::default());
        let scripts = Engine::new(Rc::clone(&world), Rc::clone(&clients) as _)?;
        Ok(Self {
            world,
            scripts,
            clients,
            storage,
            loads: JoinSet::new(),
            arrivals: HashMap::new(),
            finds: JoinSet::new(),
            seeks: JoinSet::new(),
            seeking: HashMap::new(),
            rankings: Rankings::default(),
            ranks: JoinSet::new(),
            rankings_at: 0,
            orders: JoinSet::new(),
            credited: mpsc::unbounded_channel().1,
            beats: watch::Sender::default(),
            reports: JoinSet::new(),
            reporting: HashSet::new(),
            desks: desk::Desks::default(),
            socials: social::Socials::default(),
            held_mail: Vec::new(),
            saves: VecDeque::new(),
            world_saved_at: 0,
            players: HashMap::new(),
            stranded: HashSet::new(),
            dead: HashMap::new(),
            started: Instant::now(),
        })
    }

    fn load_scripts(&self, folders: &Folders) -> Result<(), ScriptError> {
        let start = Instant::now();
        let Report {
            files,
            broken,
            ready,
            waiting,
            missing,
            unheard,
        } = self.scripts.load(folders)?;
        info!(
            "scripts loaded in {:.2?}: {files} files, {ready} functions ready, {} MB",
            start.elapsed(),
            self.scripts.memory() / (1024 * 1024)
        );
        for reason in &broken {
            warn!("script with an error: {reason}");
        }
        if !waiting.is_empty() {
            let most: Vec<_> = missing
                .iter()
                .take(5)
                .map(|(name, count)| format!("{name} ({count})"))
                .collect();
            warn!(
                "{} script functions wait for what the server does not have yet, such as {}",
                waiting.len(),
                most.join(", ")
            );
        }
        for reason in &waiting {
            debug!("waiting: {reason}");
        }
        if !unheard.is_empty() {
            let all: Vec<_> = unheard
                .iter()
                .map(|(name, count)| format!("{name} ({count})"))
                .collect();
            warn!("nothing tells scripts yet about: {}", all.join(", "));
        }
        Ok(())
    }

    /// Puts everyone where they live, now that their kinds are known.
    fn populate(&self, monsters: &[Spawn], npcs: &[Spawn]) {
        let start = Instant::now();
        let (settled, strangers) = self.world.borrow_mut().settle_npcs(npcs);
        let (count, unknown) = self.world.borrow_mut().populate(monsters);
        self.world.borrow_mut().start_days();
        self.world.borrow_mut().start_influence();
        self.world.borrow_mut().choose_boosted();
        self.scripts.settle(self.now());
        if count > 0 {
            info!(
                "{count} monsters took their places in {:.2?}",
                start.elapsed()
            );
        }
        if settled > 0 {
            info!("{settled} NPCs took their places");
        }
        for (what, names) in [("monsters", unknown), ("NPCs", strangers)] {
            if names.is_empty() {
                continue;
            }
            let some: Vec<_> = names.iter().take(5).map(|name| &**name).collect();
            warn!(
                "{} kinds of {what} do not exist, such as {}",
                names.len(),
                some.join(", ")
            );
        }
    }

    async fn run(mut self, mut commands: mpsc::Receiver<Command>) {
        const IDLE: Duration = Duration::from_secs(1);
        self.scripts.startup(self.now());
        // What became of the houses, before anyone comes in.
        self.save_world();
        let mut pace = Pace::new();
        loop {
            let step = self.world.borrow().next_due_at();
            let next = step.into_iter().chain(self.scripts.next_timer_at()).min();
            let wait = next.map_or(IDLE, |when| {
                Duration::from_millis(when.saturating_sub(self.now())).min(IDLE)
            });
            // Set where answering what came may take long by itself.
            let mut woke = None;
            tokio::select! {
                command = commands.recv() => {
                    woke = Some(Instant::now());
                    match command {
                        Some(Command::Shutdown) | None => break,
                        Some(command) => self.handle(command),
                    }
                }
                Some(loaded) = self.loads.join_next() => {
                    woke = Some(Instant::now());
                    self.finish_load(loaded);
                    self.release_mail();
                }
                Some(found) = self.finds.join_next() => self.finish_find(found),
                Some(found) = self.seeks.join_next() => self.finish_find(found),
                Some(reported) = self.reports.join_next() => self.finish_report(reported),
                Some(answered) = self.orders.join_next() => self.finish_order(answered),
                Some(account) = self.credited.recv() => self.look_again(account),
                Some(done) = self.desks.errands.join_next() => self.finish_errand(done),
                Some(done) = self.socials.done.join_next() => self.finish_deed(done),
                Some(made) = self.ranks.join_next() => {
                    match made {
                        Ok(made) => self.finish_ranking(made),
                        Err(problem) => error!("a ranking was lost: {problem}"),
                    }
                    self.make_next_ranking();
                }
                () = sleep(wait) => {}
            }
            let woke = woke.unwrap_or_else(Instant::now);
            pace.wake(woke);
            pace.end(Part::Answers);
            let now = self.now();
            while self.take_due(now) {
                pace.end(Part::World);
                self.scripts.settle(now);
                pace.end(Part::Telling);
            }
            pace.end(Part::World);
            self.scripts.run_timers(now);
            pace.end(Part::Timers);
            if now >= self.rankings_at {
                self.rankings_at = now + rankings::EVERY;
                self.renew_rankings();
            }
            self.collect_mail();
            self.scripts.settle(now);
            self.start_orders();
            self.collect_names();
            self.let_go();
            let goes_on = self.meet_demands();
            pace.end(Part::Telling);
            self.save_due(now);
            pace.end(Part::Saving);
            self.flush();
            pace.end(Part::Sending);
            if let Some(beat) = pace.note(woke, self.players.len(), || self.scripts.memory()) {
                self.beats.send_replace(beat);
            }
            if !goes_on {
                break;
            }
        }
        self.scripts.shutdown(self.now());
        self.finish_mail().await;
        self.finish_orders().await;
        self.let_go();
        for id in self.everyone() {
            if let Some(session) = self.remove(id) {
                session.end();
            }
        }
        for (_, session) in self.dead.drain() {
            session.end();
        }
        self.world.borrow_mut().note_fading_in_houses();
        self.save_world();
        while self.reports.join_next().await.is_some() {}
        while self.desks.errands.join_next().await.is_some() {}
        while self.socials.done.join_next().await.is_some() {}
        info!("the world is closed");
    }

    /// Does what the staff asked of the server. False if it is to end.
    fn meet_demands(&mut self) -> bool {
        let demands = self.world.borrow_mut().take_demands();
        let mut goes_on = true;
        for demand in demands {
            match demand {
                Demand::Save => {
                    info!("saving everything, as the staff asked");
                    self.saves.iter_mut().for_each(|(when, _)| *when = 0);
                    self.world_saved_at = 0;
                }
                Demand::Close => {
                    info!("the world is only for the staff now");
                    for id in self.everyone() {
                        let world = self.world.borrow();
                        let player = world.creature(id).and_then(Creature::player);
                        let stays =
                            player.is_none_or(|player| world.why_shut(player.rank).is_none());
                        drop(world);
                        if !stays && let Some(session) = self.remove(id) {
                            session.end();
                        }
                    }
                }
                Demand::Shutdown => {
                    info!("ending, as the staff asked");
                    goes_on = false;
                }
            }
        }
        goes_on
    }

    /// Apart from the loop above, which must not hold the world while scripts run.
    fn take_due(&self, now: u64) -> bool {
        self.world.borrow_mut().take_due(now)
    }

    /// Every player in the world, with a client or not.
    fn everyone(&self) -> Vec<CreatureId> {
        let players = self.players.values().chain(&self.stranded);
        players.copied().collect()
    }

    /// Takes out of the world who died and who had only a fight to finish.
    fn let_go(&mut self) {
        let fallen = self.world.borrow_mut().take_fallen();
        for id in fallen {
            if let Some(mut session) = self.remove(id) {
                // Nobody else sends it what it was last told.
                session.flush();
                self.dead.insert(session.id, session);
            }
        }
        let leavers = self.world.borrow_mut().take_leavers();
        for id in leavers {
            let trains = self.world.borrow().trains_away(id);
            match self.remove(id) {
                Some(session) if trains => session.end_to_train(),
                Some(session) => session.end(),
                None => {}
            }
        }
        let world = self.world.borrow();
        let free: Vec<_> = self
            .stranded
            .iter()
            .copied()
            .filter(|&id| world.may_leave(id).is_ok())
            .collect();
        drop(world);
        for id in free {
            self.remove(id);
        }
    }

    /// The client is gone. Its player stays while it fights, so that nobody
    /// escapes by pulling the plug.
    fn lose_client(&mut self, id: CreatureId) {
        if self.world.borrow().may_leave(id).is_ok() {
            self.remove(id);
            return;
        }
        self.clients.get().leave_channels(&self.world.borrow(), id);
        let session = self.clients.get().by_player.remove(&id);
        if let Some(session) = session {
            self.players.remove(&session.id);
            self.stranded.insert(id);
            let mut world = self.world.borrow_mut();
            world.close_all(id);
            world.stop_walking(id);
            world.attack(id, None);
        }
    }

    fn now(&self) -> u64 {
        u64::try_from(self.started.elapsed().as_millis()).unwrap_or(u64::MAX)
    }

    fn handle(&mut self, command: Command) {
        self.world.borrow_mut().set_time(self.now());
        match command {
            Command::Enter {
                session,
                pass,
                address,
                outbox,
            } => self.arrive(session, pass, address, outbox),
            Command::Input { session, message } => {
                if let Some(&id) = self.players.get(&session) {
                    self.input(id, message);
                } else {
                    self.input_of_dead(session, &message);
                }
            }
            Command::Leave { session } => {
                if let Some(&id) = self.players.get(&session) {
                    self.lose_client(id);
                }
                self.dead.remove(&session);
                for Reading {
                    client: arrival, ..
                } in self.arrivals.values_mut()
                {
                    if arrival.as_ref().is_some_and(|it| it.session == session) {
                        *arrival = None;
                    }
                }
            }
            Command::Shutdown => {}
        }
        self.scripts.settle(self.now());
    }

    /// Does something with the player the client knows by a number.
    fn with_player(
        &self,
        id: CreatureId,
        number: u32,
        act: fn(&mut World, CreatureId, CreatureId),
    ) {
        let mut world = self.world.borrow_mut();
        if let Some(other) = world.numbered(number) {
            act(&mut world, id, other);
        }
    }

    fn input(&mut self, id: CreatureId, message: ClientMessage) {
        let now = self.now();
        // Only what the client sends by itself says nothing about the player.
        if message != ClientMessage::Ping {
            self.world.borrow_mut().note_activity(id);
        }
        match message {
            ClientMessage::Walk(direction) => {
                self.world.borrow_mut().follow_path(id, [direction], now)
            }
            ClientMessage::FollowPath(path) => self.world.borrow_mut().follow_path(id, path, now),
            ClientMessage::StopWalking => self.world.borrow_mut().stop_walking(id),
            ClientMessage::Turn(direction) => self.world.borrow_mut().turn(id, direction),
            ClientMessage::Ping => {
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    session.write(ping_back);
                }
            }
            ClientMessage::Quit => {
                let answer = self.world.borrow().may_leave(id);
                if let Err(reason) = answer {
                    self.world.borrow_mut().refuse(id, reason);
                } else if let Some(session) = self.remove(id) {
                    session.end();
                }
            }
            ClientMessage::Attack(number) => {
                let mut world = self.world.borrow_mut();
                let target = world.numbered(number);
                world.attack(id, target);
            }
            ClientMessage::Follow(number) => {
                let mut world = self.world.borrow_mut();
                let target = world.numbered(number);
                world.follow(id, target);
            }
            ClientMessage::InviteToParty(number) => {
                self.with_player(id, number, World::invite);
            }
            ClientMessage::JoinParty(number) => {
                self.with_player(id, number, World::join_party);
            }
            ClientMessage::RevokeInvitation(number) => {
                self.with_player(id, number, World::revoke_invitation);
            }
            ClientMessage::PassLeadership(number) => {
                self.with_player(id, number, World::pass_leadership);
            }
            ClientMessage::LeaveParty => {
                let mut world = self.world.borrow_mut();
                if let Err(reason) = world.leave_party(id) {
                    world.refuse(id, reason);
                }
            }
            ClientMessage::AskMotto => self.edit_motto(id),
            ClientMessage::WriteMotto(text) => {
                let mut world = self.world.borrow_mut();
                if let Err(reason) = world.write_motto(id, &text) {
                    world.refuse(id, reason);
                }
            }
            ClientMessage::WriteHouseList { house, text } => {
                let mut world = self.world.borrow_mut();
                if let Err(reason) = world.write_shown_list(id, house, &text) {
                    world.refuse(id, reason);
                }
            }
            ClientMessage::House(action) => self.act_on_house(id, action),
            ClientMessage::Bestiary(action) => self.act_on_bestiary(id, action),
            ClientMessage::Bosstiary(action) => self.act_on_bosstiary(id, action),
            ClientMessage::Prey(action) => self.act_on_prey(id, action),
            ClientMessage::OfferTrade {
                spot,
                type_id,
                stack,
                to,
            } => {
                let mut world = self.world.borrow_mut();
                match world.numbered(to) {
                    Some(other) => world.offer_trade(id, (spot, stack, type_id), other, now),
                    None => world.refuse(id, Refusal::NotPossible),
                }
            }
            ClientMessage::LookInTrade { theirs, index } => {
                self.world.borrow_mut().look_in_trade(id, theirs, index);
            }
            ClientMessage::AcceptTrade => self.world.borrow_mut().accept_trade(id),
            ClientMessage::RejectTrade => self.world.borrow_mut().cancel_trade(id),
            ClientMessage::OpenWheel(player) => self.open_wheel(id, player),
            ClientMessage::ApplyWheel(setup) => self.apply_wheel(id, &setup),
            ClientMessage::Gems(request) => self.act_on_gems(id, request),
            ClientMessage::Proficiency(request) => self.act_on_proficiency(id, request),
            ClientMessage::Hunt(request) => self.act_on_hunt(id, &request),
            ClientMessage::OwnTeam(request) => self.act_on_own_team(id, request),
            ClientMessage::Teams(request) => self.act_on_teams(id, request),
            ClientMessage::Forge(request) => self.act_on_forge(id, request),
            ClientMessage::AskForgeHistory(page) => self.show_forge_history(id, page),
            ClientMessage::Imbuing(request) => self.act_on_imbuing(id, request),
            ClientMessage::Market(action) => self.act_on_market(id, action),
            ClientMessage::Look {
                spot,
                type_id,
                stack,
            } => self.world.borrow_mut().look(id, spot, stack, type_id),
            ClientMessage::LookAtCreature(number) => {
                let mut world = self.world.borrow_mut();
                if let Some(other) = world.numbered(number) {
                    world.look_at_creature(id, other);
                }
            }
            ClientMessage::TogglePack {
                spot,
                type_id,
                stack,
            } => {
                let mut world = self.world.borrow_mut();
                world.pack_item(id, (spot, stack, type_id), now);
            }
            ClientMessage::ShareExperience(shares) => {
                self.world.borrow_mut().share_experience(id, shares);
            }
            ClientMessage::OpenWardrobe => {
                let world = self.world.borrow();
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    view::write_wardrobe(session, &world, id);
                }
            }
            ClientMessage::Dress(Chosen::Own {
                outfit,
                rides,
                familiar,
                any_mount,
            }) => {
                let dress = Dress {
                    outfit,
                    rides,
                    any_mount,
                    familiar,
                };
                let mut world = self.world.borrow_mut();
                if let Err(reason) = world.dress(id, dress) {
                    world.refuse(id, reason);
                }
            }
            ClientMessage::Ride(rides) => self.ride(id, rides),
            ClientMessage::Dress(chosen) => self.dress_other(id, &chosen),
            ClientMessage::OpenPodium {
                spot,
                type_id,
                stack,
            } => self.open_podium(id, (spot, stack, type_id)),
            ClientMessage::ShowCreature(asked) => self.show_creature(id, asked),
            ClientMessage::Report(request) => self.act_on_report(id, request),
            ClientMessage::Inspection(asked) => self.act_on_closeness(id, asked),
            ClientMessage::ExivaOptions(asked) => self.change_exiva(id, &asked),
            ClientMessage::AskPrices => {
                let world = self.world.borrow();
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    market::write_prices(session, &world);
                }
            }
            ClientMessage::TurnWhenBlocked(turns) => {
                let mut world = self.world.borrow_mut();
                let creature = world.creature_mut(id);
                if let Some(player) = creature.and_then(kinetix_game::Creature::player_mut) {
                    player.turns_when_blocked = turns;
                }
            }
            ClientMessage::Jump(to) => self.trade(id, |world| world.jump(id, to)),
            ClientMessage::TrainAway(choice) => {
                self.trade(id, |world| world.choose_training(id, choice));
            }
            ClientMessage::JoinFight(number) => {
                let mut world = self.world.borrow_mut();
                match world.numbered(number) {
                    Some(friend) => world.join_fights(id, friend),
                    None => world.refuse(id, Refusal::NotPossible),
                }
            }
            ClientMessage::Cancel => {
                let mut world = self.world.borrow_mut();
                world.stop_walking(id);
                world.attack(id, None);
            }
            ClientMessage::Tactics {
                chases,
                secure,
                pvp,
            } => {
                let tactics = Tactics {
                    chases,
                    secure,
                    pvp,
                };
                self.world.borrow_mut().set_tactics(id, tactics);
            }
            ClientMessage::MoveItem {
                from,
                type_id,
                stack,
                to,
                count,
            } => {
                let order = MoveOrder {
                    from,
                    stack,
                    type_id,
                    to,
                    count,
                };
                self.world.borrow_mut().move_item(id, order, now);
            }
            ClientMessage::UseItem {
                spot,
                type_id,
                stack,
                window,
            } => {
                let on = UseOn::Itself { window };
                self.use_item(id, (spot, type_id, stack), on, now);
            }
            ClientMessage::UseItemOn {
                spot,
                type_id,
                stack,
                target,
                target_type,
                target_stack,
            } => {
                let on = UseOn::Thing {
                    spot: target,
                    stack: target_stack,
                    type_id: target_type,
                };
                self.use_item(id, (spot, type_id, stack), on, now);
            }
            ClientMessage::UseItemOnCreature {
                spot,
                type_id,
                stack,
                creature,
            } => {
                let target = self.world.borrow().numbered(creature);
                match target {
                    Some(target) => {
                        let on = UseOn::Creature(target);
                        self.use_item(id, (spot, type_id, stack), on, now);
                    }
                    None => self.world.borrow_mut().refuse(id, Refusal::NotPossible),
                }
            }
            ClientMessage::CloseWindow(window) => self.world.borrow_mut().close(id, window),
            ClientMessage::WindowUp(window) => self.world.borrow_mut().open_parent(id, window),
            ClientMessage::TurnPage { window, first } => {
                self.world.borrow_mut().turn_page(id, window, first);
            }
            ClientMessage::Stow {
                spot,
                type_id,
                stack,
                what,
            } => {
                let what = match what {
                    Stowed::Units(units) => Stow::Units(units.into()),
                    Stowed::Contents => Stow::Contents,
                    Stowed::Alike => Stow::Alike,
                };
                self.trade(id, |world| world.stow(id, (spot, stack, type_id), what));
            }
            ClientMessage::Unstow { type_id, amount } => {
                self.trade(id, |world| world.unstow(id, type_id, amount));
            }
            ClientMessage::Talk { speech, text } => self.talk(id, speech, &text),
            ClientMessage::Buy {
                type_id,
                amount,
                count,
                ignores_weight: option,
                in_bags,
            } => {
                let deal = Deal {
                    type_id,
                    amount: amount.into(),
                    count,
                    option,
                    in_bags,
                };
                self.trade(id, |world| world.buy(id, deal));
            }
            ClientMessage::Sell {
                type_id,
                amount,
                count,
                keeps_worn: option,
            } => {
                let deal = Deal {
                    type_id,
                    amount: amount.into(),
                    count,
                    option,
                    in_bags: false,
                };
                self.trade(id, |world| world.sell(id, deal));
            }
            ClientMessage::LookInShop(type_id) => {
                self.world.borrow_mut().look_at_type(id, type_id);
            }
            ClientMessage::Handle(handling) => self.act_on_items(id, handling, now),
            ClientMessage::Friend(request) => self.act_on_friends(id, request),
            ClientMessage::Inspect(what) => self.inspect(id, what),
            ClientMessage::AskBlessings => self.show_blessings(id),
            ClientMessage::Greet(number) => self.greet(id, number),
            ClientMessage::AskResource(number) => self.tell_resource(id, number),
            ClientMessage::Social(request) => self.act_on_social(id, request),
            ClientMessage::AskProfile(request) => self.show_profile(id, request),
            ClientMessage::AskRanking(asked) => self.show_ranking(id, asked),
            ClientMessage::AskNames(asked) => self.name_types(id, &asked),
            ClientMessage::DisbandParty => self.trade(id, |world| world.end_party(id)),
            ClientMessage::OpenOwnChannel => self.world.borrow_mut().open_own_channel(id),
            ClientMessage::InviteToChannel {
                number,
                name,
                comes,
            } => {
                let channel = kinetix_game::Channel::from_number(number)
                    .unwrap_or(kinetix_game::Channel::Own(number));
                let mut world = self.world.borrow_mut();
                let found = world
                    .player_named(name.trim())
                    .filter(|&other| !world.hides_from(other, id));
                match found {
                    Some(other) if comes => world.invite_to(id, channel, other),
                    Some(other) => world.exclude_from(id, channel, other),
                    None => {
                        drop(world);
                        self.notify(id, "A player with this name is not online.");
                    }
                }
            }
            ClientMessage::CloseShop => self.world.borrow_mut().close_shop(id),
            ClientMessage::LeaveNpcs => self.world.borrow_mut().part_from_all(id),
            ClientMessage::ListChannels => self.list_channels(id),
            ClientMessage::OpenChannel(number) => self.open_channel(id, number),
            ClientMessage::CloseChannel(number) => self.close_channel(id, number),
            ClientMessage::OpenPrivate(name) => self.open_private(id, &name),
            ClientMessage::WritePage { number, text } => {
                let mut world = self.world.borrow_mut();
                if let Err(reason) = world.write_page(id, number, &text) {
                    world.refuse(id, reason);
                }
            }
            ClientMessage::Dialog(answer) => {
                if !self.act_at_desk(id, answer)
                    && !self.scripts.receive(id, 0xF9, &answer.bytes(), now)
                {
                    debug!("nobody waits for the answer to window {}", answer.number);
                }
            }
            ClientMessage::Other { opcode, rest } => {
                if !self.scripts.receive(id, opcode, &rest, now) {
                    debug!("message {opcode:#04x} is not handled yet");
                }
            }
            ClientMessage::ComeBack | ClientMessage::PingBack | ClientMessage::About => {}
        }
    }

    fn trade(&self, id: CreatureId, trade: impl FnOnce(&mut World) -> Result<(), Refusal>) {
        let mut world = self.world.borrow_mut();
        if let Err(reason) = trade(&mut world) {
            world.refuse(id, reason);
        }
    }

    /// Gets on the mount, or shows the wardrobe to who never chose one.
    fn ride(&mut self, id: CreatureId, rides: bool) {
        let mut world = self.world.borrow_mut();
        let Err(reason) = world.ride(id, rides) else {
            return;
        };
        let player = world.creature(id).and_then(kinetix_game::Creature::player);
        let chose = player.is_some_and(|player| world.has_mount(id, player.closet.mount));
        if chose {
            world.refuse(id, reason);
        } else if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            view::write_wardrobe(session, &world, id);
        }
    }

    fn input_of_dead(&mut self, session: SessionId, message: &ClientMessage) {
        match message {
            ClientMessage::ComeBack | ClientMessage::Quit => {
                if let Some(session) = self.dead.remove(&session) {
                    session.end();
                }
            }
            ClientMessage::Ping => {
                if let Some(session) = self.dead.get_mut(&session) {
                    session.write(ping_back);
                    session.flush();
                }
            }
            _ => {}
        }
    }

    fn use_item(
        &self,
        id: CreatureId,
        (spot, type_id, stack): (Spot, u16, u8),
        on: UseOn,
        now: u64,
    ) {
        let order = UseOrder {
            spot,
            stack,
            type_id,
            on,
        };
        self.world.borrow_mut().use_item(id, order, now);
    }

    /// Takes a player out of the world, saved. The client is still connected.
    fn remove(&mut self, id: CreatureId) -> Option<Session> {
        // NPCs forget whoever leaves.
        self.world.borrow_mut().part_from_all(id);
        self.scripts.settle(self.now());
        self.scripts.logout(id, self.now());
        self.save(id, true);
        self.clients.get().leave_channels(&self.world.borrow(), id);
        self.world.borrow_mut().remove_creature(id);
        self.stranded.remove(&id);
        self.seeking.remove(&id);
        self.desks.forget(id);
        self.socials.forget(id);
        let session = self.clients.get().by_player.remove(&id)?;
        self.players.remove(&session.id);
        Some(session)
    }

    /// Saves a player, along with everyone it may have exchanged items with.
    fn save(&mut self, id: CreatureId, leaving: bool) {
        let world = self.world.borrow();
        let others = world.has_traded(id) || has_common_changes(&world);
        drop(world);
        self.save_together(vec![id], others, leaving, Vec::new());
    }

    /// Saves what does not belong to one character, if there is anything new.
    fn save_world(&mut self) {
        let world = self.world.borrow();
        let others = has_common_changes(&world);
        let anything = others || world.data.has_changes();
        drop(world);
        if anything {
            self.save_together(Vec::new(), others, false, Vec::new());
        }
    }

    /// Writes characters and the world at once. With `others`, also everyone
    /// who traded, the guilds, whose gold came from those, and the houses,
    /// where they may have left something.
    fn save_together(
        &mut self,
        mut group: Vec<CreatureId>,
        others: bool,
        leaving: bool,
        mut deliveries: Vec<Delivery>,
    ) {
        let mut world = self.world.borrow_mut();
        let own = group.len();
        let (mut guilds, mut houses, mut debts) = (Vec::new(), Vec::new(), Vec::new());
        let mut market = MarketChanges::default();
        if others {
            for payment in world.take_payments() {
                let mut arrivals = self.arrivals.values();
                if arrivals.any(|reading| reading.character == payment.character) {
                    // It was read already: it gets this in the world.
                    world.keep_payment(payment);
                    continue;
                }
                deliveries.push(Delivery {
                    character: payment.character,
                    gold: payment.gold,
                    items: payment.items,
                });
            }
            houses = world.take_house_changes();
            market = world.take_market_changes();
            debts = world.take_debts();
            let traders = world.take_traders();
            let traders = traders.into_iter().filter(|id| !group.contains(id));
            let traders: Vec<_> = traders.collect();
            group.extend(traders);
            guilds = world.take_guild_changes();
        }
        let characters = group
            .into_iter()
            .enumerate()
            .filter_map(|(index, one)| save_of(&mut world, one, leaving && index < own))
            .collect();
        let save = Save {
            characters,
            deliveries,
            guilds,
            houses,
            debts,
            market,
            world: world.data.take_changes(),
        };
        self.storage.save(save);
    }

    fn save_due(&mut self, now: u64) {
        // What was posted is with nobody until its receiver is found, and has
        // to be saved along with who had it.
        if !self.finds.is_empty() {
            return;
        }
        while let Some((_, id)) = self.saves.pop_front_if(|(when, _)| *when <= now) {
            let present = self.world.borrow().creature(id).is_some();
            if present {
                self.save(id, false);
                self.saves.push_back((now + SAVE_EVERY, id));
            }
        }
        let asked = self.world.borrow_mut().take_asked_saves();
        for id in asked {
            if self.world.borrow().creature(id).is_some() {
                self.save(id, false);
            }
        }
        if now >= self.world_saved_at + SAVE_EVERY {
            self.world_saved_at = now;
            self.save_world();
        }
    }

    /// Receives a client: the character is either in the world, and changes
    /// hands, or has to be read first.
    fn arrive(
        &mut self,
        session: SessionId,
        pass: Pass,
        address: IpAddr,
        outbox: mpsc::Sender<Vec<u8>>,
    ) {
        if let Some(reason) = self.world.borrow().why_shut(pass.rank) {
            return refuse(&outbox, reason);
        }
        let one_only = "You may only login with one character\nof your account at the same time.";
        let online = self.everyone().into_iter().find_map(|id| {
            let world = self.world.borrow();
            let player = world.creature(id)?.player()?;
            (player.account == pass.account).then_some((id, player.character))
        });
        if let Some((id, character)) = online {
            if character != pass.character {
                return refuse(&outbox, one_only);
            }
            // The newest login takes the character over, as it is now.
            self.clients.get().leave_channels(&self.world.borrow(), id);
            let old = self.clients.get().by_player.remove(&id);
            if let Some(old) = old {
                self.players.remove(&old.id);
                old.end();
            }
            self.stranded.remove(&id);
            return self.show_world(id, session, address, outbox);
        }
        let account = pass.account;
        let arrival = Arrival {
            session,
            character: pass.character,
            address,
            outbox,
        };
        match self.arrivals.get_mut(&account) {
            Some(reading) if reading.character != arrival.character => {
                refuse(&arrival.outbox, one_only);
            }
            // The answer on its way serves the newest client.
            Some(reading) => reading.client = Some(arrival),
            None => {
                let reading = Reading {
                    character: arrival.character,
                    client: Some(arrival),
                };
                self.arrivals.insert(account, reading);
                let load = self.storage.load(pass);
                self.loads.spawn(async move { (account, load.await) });
            }
        }
    }

    fn finish_load(
        &mut self,
        loaded: Result<(u32, Result<Character, LoadError>), tokio::task::JoinError>,
    ) {
        let (account, result) = match loaded {
            Ok(loaded) => loaded,
            Err(error) => return error!("a load crashed: {error}"),
        };
        let reading = self.arrivals.remove(&account);
        let Some(arrival) = reading.and_then(|reading| reading.client) else {
            return;
        };
        match result {
            // The client gave up on one character and came back with another.
            Ok(character) if character.id != arrival.character => refuse(
                &arrival.outbox,
                "Your character could not be loaded. Please try again.",
            ),
            Ok(character) => self.enter(character, arrival),
            Err(error) => {
                warn!("could not load character {}: {error}", arrival.character);
                refuse(
                    &arrival.outbox,
                    "Your character could not be loaded. Please try again later.",
                );
            }
        }
        self.scripts.settle(self.now());
    }

    fn enter(&mut self, mut character: Character, arrival: Arrival) {
        let items = std::mem::take(&mut character.items);
        let temple = self.world.borrow().temple(character.progress.town);
        let creature = creature_from(&character, unix_time());
        // The world may have closed while the character was read.
        let rank = creature.player().map_or(0, |player| player.rank);
        if let Some(reason) = self.world.borrow().why_shut(rank) {
            return refuse(&arrival.outbox, reason);
        }
        let returned = character.homecoming;
        let welcome = returned.and_then(|_| {
            let world = self.world.borrow();
            world.homecoming_place(character.progress.town)
        });
        let places = [welcome, Some(character.progress.position), temple];
        let entered = self
            .world
            .borrow_mut()
            .enter(creature, places.into_iter().flatten());
        let Some(id) = entered else {
            error!(
                "no room for {:?} in town {}",
                character.name, character.progress.town
            );
            return refuse(
                &arrival.outbox,
                "Your character could not be placed. Please contact the staff.",
            );
        };
        let withheld = self.world.borrow_mut().equip(id, items);
        if withheld > 0 {
            warn!(
                "{:?} has {withheld} items this world does not know; they are kept",
                character.name
            );
        }
        resume(&mut self.world.borrow_mut(), id, &character);
        self.world.borrow_mut().get_up(id);
        // Only now it is known to which guild it belongs.
        self.world.borrow_mut().leave_foreign_house(id);
        self.world.borrow_mut().fill_preys(id);
        self.redraw_circle(&character.circle);
        self.saves.push_back((self.now() + SAVE_EVERY, id));
        self.show_world(id, arrival.session, arrival.address, arrival.outbox);
        // Now that the player sees it, scripts may answer to the arrival.
        self.scripts.settle(self.now());
        if !self.scripts.login(id, self.now())
            && let Some(session) = self.remove(id)
        {
            return session.end();
        }
        self.world.borrow_mut().greet_loyal(id);
        if let Some(number) = returned {
            self.world.borrow_mut().welcome_back(id, number);
        }
        self.count_reports(id);
    }

    /// Gives a client control of a player.
    fn show_world(
        &mut self,
        id: CreatureId,
        session: SessionId,
        address: IpAddr,
        outbox: mpsc::Sender<Vec<u8>>,
    ) {
        self.players.insert(session, id);
        let mut world = self.world.borrow_mut();
        if let Some(player) = world.creature_mut(id).and_then(Creature::player_mut) {
            player.address = Some(address);
        }
        world.close_all(id);
        world.note_activity(id);
        // Whoever is already here learns about the newcomer before the
        // newcomer has a session, which gets the whole scene at once instead.
        let events = world.take_events();
        let mut clients = self.clients.get();
        clients.tell(&world, events);
        let mut session = Session::new(session, outbox);
        view::write_entrance(&mut session, &world, id);
        clients.by_player.insert(id, session);
    }

    /// Sends what was written and lets go of clients that cannot keep up.
    fn flush(&mut self) {
        loop {
            let mut lost = Vec::new();
            for (&id, session) in &mut self.clients.get().by_player {
                if !session.flush() {
                    lost.push(id);
                }
            }
            if lost.is_empty() {
                return;
            }
            for id in lost {
                debug!("dropping a client that is gone or too slow");
                self.lose_client(id);
                // The others learn that the character left, in another turn.
                self.scripts.settle(self.now());
            }
        }
    }
}

fn refuse(outbox: &mpsc::Sender<Vec<u8>>, reason: &str) {
    // The channel is new and empty, so there is room.
    let _ = outbox.try_send(login_refused(reason));
}

/// Whether the client keeps the thing at this place of a stack.
fn is_kept(index: usize) -> Option<u8> {
    u8::try_from(index).ok().filter(|_| index < MAX_THINGS)
}

pub fn unix_time() -> u64 {
    // A clock before 1970 is not set yet.
    let elapsed = SystemTime::now().duration_since(UNIX_EPOCH);
    elapsed.map_or(0, |elapsed| elapsed.as_secs())
}

/// Whether something changed that is saved with whoever changed it.
fn has_common_changes(world: &World) -> bool {
    world.has_guild_changes() || world.has_house_changes() || world.has_market_changes()
}

#[cfg(test)]
mod tests;
