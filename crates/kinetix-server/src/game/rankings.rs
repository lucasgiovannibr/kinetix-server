// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Who is the best at each thing. The database is asked from time to time,
//! not every time someone looks.

use std::{
    collections::{HashMap, VecDeque},
    sync::Arc,
};

use kinetix_db::{LoadError, Measure, Ranked};
use kinetix_game::{Creature, CreatureId, Ranking, Vocation, level_for_experience};
use kinetix_protocol::{self as protocol, RankedView, RankingRequest, RankingView};
use tracing::warn;

use super::{Game, profile::title_case, unix_time, view};

/// How long a ranking stays as it is.
/// ASSUMED(15.40): the client only shows when it was made.
const LASTS_SECONDS: u64 = 30 * 60;
/// Milliseconds between two times everything is ranked again.
pub const EVERY: u64 = LASTS_SECONDS * 1_000;
/// How many characters each one has.
const LENGTH: u32 = 1_000;
/// Entries of a page.
const ENTRIES: std::ops::RangeInclusive<u8> = 5..=30;
/// What the client asks for when its window opens, instead of a name.
const OWN_WORLD: &str = "OWN";
/// Vocations before their promotion, with the one after it.
const VOCATIONS: [(u8, u8); 6] = [(0, 0), (1, 5), (2, 6), (3, 7), (4, 8), (9, 10)];

/// A ranking and the base vocation it is about, if only one.
type Key = (Ranking, Option<u8>);
pub type Made = (Key, Result<Vec<Ranked>, LoadError>);

#[derive(Debug, Default)]
pub struct Rankings {
    made: HashMap<Key, (u64, Arc<[Ranked]>)>,
    /// Who waits for each one being made. The game itself, if nobody.
    waiting: HashMap<Key, Vec<(CreatureId, RankingRequest)>>,
    /// Those not asked to the database yet: it makes one at a time, and has
    /// strength left for the game.
    next: VecDeque<Key>,
}

fn measure(ranking: Ranking) -> Measure {
    match ranking {
        Ranking::Experience => Measure::Experience,
        Ranking::Magic => Measure::Skill(0),
        Ranking::BossPoints | Ranking::PhosphorusRecord => Measure::Score(ranking as u8),
        // From fist, 1, to fishing, 7, as in the database.
        skill => Measure::Skill(skill as u8),
    }
}

impl Game {
    /// Makes every ranking again, which also tells who the best ones are.
    pub(super) fn renew_rankings(&mut self) {
        for ranking in Ranking::ALL {
            self.make_ranking((ranking, None));
        }
    }

    fn make_ranking(&mut self, key: Key) {
        if self.rankings.waiting.contains_key(&key) {
            return;
        }
        self.rankings.waiting.insert(key, Vec::new());
        self.rankings.next.push_back(key);
        self.make_next_ranking();
    }

    /// Goes on to the next ranking, unless one is still being made.
    pub(super) fn make_next_ranking(&mut self) {
        if !self.ranks.is_empty() {
            return;
        }
        let Some(key) = self.rankings.next.pop_front() else {
            return;
        };
        let (ranking, vocation) = key;
        let vocations = VOCATIONS
            .into_iter()
            .find(|&(base, _)| Some(base) == vocation)
            .map(|(base, promoted)| vec![base, promoted])
            .unwrap_or_default();
        let made = self.storage.rank(measure(ranking), vocations, LENGTH);
        self.ranks.spawn(async move { (key, made.await) });
    }

    pub(super) fn show_ranking(&mut self, id: CreatureId, asked: RankingRequest) {
        let ranking = Ranking::numbered(asked.category);
        let vocation = asked.vocation.map(|number| {
            VOCATIONS
                .into_iter()
                .map(|(base, _)| base)
                .find(|&base| view::client_vocation(base) == number)
        });
        // Another world, a kind of world this one is not, or something nobody
        // is compared by.
        let world = ["", OWN_WORLD, &self.world.borrow().name].contains(&asked.world.as_str());
        let (Some(ranking), Some(vocation), true) = (
            ranking,
            vocation.map_or(Some(None), |it| it.map(Some)),
            world,
        ) else {
            return self.refuse_ranking(id);
        };
        let key = (ranking, vocation);
        match self.rankings.made.get(&key) {
            Some((at, list)) if at + LASTS_SECONDS > unix_time() => {
                let (at, list) = (*at, Arc::clone(list));
                self.write_ranking(id, &asked, at, &list);
            }
            _ => {
                self.make_ranking(key);
                if let Some(waiting) = self.rankings.waiting.get_mut(&key) {
                    waiting.retain(|(other, _)| *other != id);
                    waiting.push((id, asked));
                }
            }
        }
    }

    fn refuse_ranking(&self, id: CreatureId) {
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            session.write(protocol::no_ranking);
        }
    }

    pub(super) fn finish_ranking(&mut self, (key, made): Made) {
        let waiting = self.rankings.waiting.remove(&key).unwrap_or_default();
        let list: Arc<[Ranked]> = match made {
            Ok(list) => list.into(),
            Err(problem) => {
                warn!("a ranking could not be made: {problem}");
                for (id, _) in waiting {
                    self.refuse_ranking(id);
                }
                return;
            }
        };
        let now = unix_time();
        self.rankings.made.insert(key, (now, Arc::clone(&list)));
        let first = self.rankings.made.iter();
        let first = first.filter_map(|(&(ranking, vocation), (_, list))| {
            let first = list.first().filter(|_| vocation.is_none())?;
            Some((ranking, first.character))
        });
        let champions = first.collect();
        self.world.borrow_mut().set_champions(champions);
        for (id, asked) in waiting {
            self.write_ranking(id, &asked, now, &list);
        }
    }

    fn write_ranking(&self, id: CreatureId, asked: &RankingRequest, at: u64, list: &[Ranked]) {
        let world = self.world.borrow();
        let own = world.creature(id).and_then(Creature::player);
        let Some(own) = own.map(|player| player.character) else {
            return;
        };
        let mut clients = self.clients.get();
        let name = &world.name;
        let Some(session) = clients.by_player.get_mut(&id) else {
            return;
        };
        let entries = usize::from(asked.entries.clamp(*ENTRIES.start(), *ENTRIES.end()));
        let mine = list.iter().position(|it| it.character == own);
        let page = match (asked.own, mine) {
            (true, Some(place)) => place / entries,
            (true, None) => 0,
            (false, _) => usize::from(asked.page.max(1)) - 1,
        };
        let start = page * entries;
        let shown = list.iter().enumerate().skip(start).take(entries);
        let shown = shown.map(|(place, one)| RankedView {
            // Equal points are the same place.
            rank: u32::try_from(1 + list.partition_point(|it| it.points > one.points))
                .unwrap_or_else(|_| u32::try_from(place).unwrap_or(u32::MAX)),
            name: &one.name,
            vocation: view::client_vocation(one.vocation),
            level: u16::try_from(level_for_experience(one.experience)).unwrap_or(u16::MAX),
            is_own: one.character == own,
            points: one.points,
        });
        let own_row = mine
            .filter(|_| asked.own)
            .and_then(|place| u8::try_from(place.checked_sub(start)?).ok());
        let names = VOCATIONS.map(|(base, _)| title_case(Vocation::name_of(base)));
        let vocations: Vec<_> = VOCATIONS
            .iter()
            .zip(&names)
            .map(|(&(base, _), name)| (view::client_vocation(base), name.as_str()))
            .collect();
        let categories = Ranking::ALL.map(|ranking| (ranking as u8, ranking.name()));
        // The title of the column: skill level, points or score.
        let points_kind = match Ranking::numbered(asked.category) {
            Some(Ranking::Experience | Ranking::BossPoints) => 1,
            Some(Ranking::PhosphorusRecord) => 2,
            _ => 0,
        };
        let shown = RankingView {
            world: name,
            vocations: &vocations,
            categories: &categories,
            pages: u16::try_from(list.len().div_ceil(entries)).unwrap_or(u16::MAX),
            list: shown.collect(),
            own_row,
            points_kind,
            made_at: u32::try_from(at).unwrap_or(u32::MAX),
        };
        let asked = RankingRequest {
            page: u16::try_from(page + 1).unwrap_or(u16::MAX),
            ..asked.clone()
        };
        session.write(|writer| protocol::ranking(writer, &asked, &shown));
    }
}
