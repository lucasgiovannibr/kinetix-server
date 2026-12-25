// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players tell the staff, with what was really said or written: the
//! server remembers it, as the client could make it up.

use std::collections::VecDeque;

use kinetix_db::{Answer, LoadError, Report};
use kinetix_game::CreatureId;
use kinetix_protocol::{self as protocol, Flaw, Message, Offence, ReportRequest};
use tracing::warn;

use super::Game;

/// Statements and texts remembered. It takes about a megabyte.
const MOST_REMEMBERED: usize = 10_000;
/// Numbers of texts of items start here, far from those of the pages shown.
const FIRST_TEXT: u32 = 0x8000_0000;
/// Longest text taken from a client.
const LONGEST: usize = 1000;

/// Something a player said or wrote.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Quote {
    number: u32,
    /// The character, if it was in the world.
    author: Option<u32>,
    name: Box<str>,
    text: Box<str>,
    /// The character who can know it, if only one can.
    only: Option<u32>,
}

/// The last things players said, by the numbers the clients know.
#[derive(Default)]
pub struct Quotes {
    said: VecDeque<Quote>,
    written: VecDeque<Quote>,
    last: u32,
    last_text: u32,
}

fn remember(quotes: &mut VecDeque<Quote>, quote: Quote) {
    if quotes.len() >= MOST_REMEMBERED {
        quotes.pop_front();
    }
    quotes.push_back(quote);
}

impl Quotes {
    /// The number of something nobody can be reported for.
    pub fn next(&mut self) -> u32 {
        // Zero would mean a message without a number.
        self.last = match self.last + 1 {
            FIRST_TEXT => 1,
            next => next,
        };
        self.last
    }

    /// The number of what a player says: the same for all who hear it.
    pub fn say(&mut self, author: u32, name: &str, text: &str, only: Option<u32>) -> u32 {
        if let Some(last) = self.said.back()
            && last.number == self.last
            && last.author == Some(author)
            && last.only == only
            && *last.text == *text
        {
            return last.number;
        }
        let number = self.next();
        let quote = Quote {
            number,
            author: Some(author),
            name: name.into(),
            text: text.into(),
            only,
        };
        remember(&mut self.said, quote);
        number
    }

    /// The number of what is written on an item one player asked about.
    fn write(&mut self, name: &str, text: &str, only: u32) -> u32 {
        self.last_text = (self.last_text + 1) % FIRST_TEXT;
        let number = FIRST_TEXT | self.last_text;
        let quote = Quote {
            number,
            author: None,
            name: name.into(),
            text: text.into(),
            only: Some(only),
        };
        remember(&mut self.written, quote);
        number
    }

    fn find(&self, number: u32, reader: u32) -> Option<&Quote> {
        let quotes = match number {
            FIRST_TEXT.. => &self.written,
            _ => &self.said,
        };
        // The latest first, in case the numbers started again.
        let mut quotes = quotes.iter().rev();
        quotes.find(|it| it.number == number && it.only.is_none_or(|only| only == reader))
    }
}

/// What became of a report, for the player who made it.
pub type Reported = (CreatureId, Outcome, Result<Answer, LoadError>);

/// Whom or what it was about.
#[derive(Clone, Debug)]
pub enum Outcome {
    Flaw,
    Player(String),
}

fn shortened(text: &str) -> String {
    let text = text.chars().filter(|it| *it == '\n' || !it.is_control());
    text.take(LONGEST).collect()
}

impl Game {
    pub(super) fn act_on_report(&mut self, id: CreatureId, request: ReportRequest) {
        let world = self.world.borrow();
        let Some(creature) = world.creature(id) else {
            return;
        };
        let Some(character) = creature.player().map(|player| player.character) else {
            return;
        };
        let mut report = Report {
            reporter: (character, creature.name.to_string()),
            position: creature.position(),
            ..Report::default()
        };
        let outcome = match request {
            ReportRequest::AskText((spot, type_id, stack)) => {
                let written = world.written_by_player(id, spot, stack, type_id);
                drop(world);
                let Some((text, writer)) = written else {
                    return self.notify(id, "There is no text written by a player to report.");
                };
                let mut clients = self.clients.get();
                let number = clients.quotes.write(&writer, &text, character);
                if let Some(session) = clients.by_player.get_mut(&id) {
                    session.write(|out| protocol::text_to_report(out, number, &text, &writer));
                }
                return;
            }
            ReportRequest::Flaw { about, comment } => {
                report.comment = shortened(&comment);
                report.kind = match about {
                    Flaw::Map(place) => {
                        report.position = place;
                        1
                    }
                    Flaw::Typo { wrong, right } => {
                        report.words = shortened(&wrong);
                        report.translation = shortened(&right);
                        2
                    }
                    Flaw::Technical => 3,
                    Flaw::Other => 4,
                };
                Outcome::Flaw
            }
            ReportRequest::Player {
                offence,
                reason,
                name,
                comment,
                translation,
            } => {
                report.kind = 5 + offence.code();
                report.reason = reason;
                report.comment = shortened(&comment);
                report.translation = shortened(&translation);
                report.accused_name = name.trim().chars().take(64).collect();
                let clients = self.clients.get();
                let page = clients.by_player.get(&id);
                let page = page.and_then(|session| session.page.as_ref());
                match offence {
                    Offence::Statement(number) | Offence::Text(number) => {
                        // Who is accused comes from what is known here. What
                        // was forgotten is kept without the words.
                        if let Some(quote) = clients.quotes.find(number, character) {
                            report.words = quote.text.to_string();
                            report.accused = quote.author;
                            report.accused_name = quote.name.to_string();
                        } else if let (Offence::Text(_), Some(page)) =
                            (offence, page.filter(|page| page.number == number))
                        {
                            report.words = page.text.to_string();
                            report.accused_name = page.writer.to_string();
                        }
                    }
                    // Whoever has it named it, or let the store do it.
                    Offence::HirelingName(number) => {
                        let npc = world.numbered(number);
                        if let Some(hireling) = npc.and_then(|npc| world.hireling(npc)) {
                            report.accused_name = hireling.name.into();
                        }
                    }
                    Offence::Name | Offence::Bot => {}
                }
                if report.accused_name.is_empty() {
                    drop(clients);
                    drop(world);
                    return self.notify(id, "There is no text written by a player to report.");
                }
                Outcome::Player(report.accused_name.clone())
            }
        };
        drop(world);
        if !self.reporting.insert(id) {
            return self.notify(id, "Your report is being processed.");
        }
        let answer = self.storage.report(report);
        self.reports
            .spawn(async move { (id, outcome, answer.await) });
    }

    pub(super) fn finish_report(&mut self, reported: Result<Reported, tokio::task::JoinError>) {
        let (id, outcome, answer) = match reported {
            Ok(reported) => reported,
            Err(problem) => return tracing::error!("a report was lost: {problem}"),
        };
        self.reporting.remove(&id);
        if matches!(answer, Ok(Answer::Filed)) {
            self.call_staff();
        }
        let server = self.world.borrow().name.clone();
        let text = match (answer, outcome) {
            (Ok(Answer::Filed), Outcome::Flaw) => {
                format!("Your report has been sent to {server}.")
            }
            (Ok(Answer::Filed), Outcome::Player(name)) => format!(
                "Thank you for reporting {name}. Your report will be processed by {server} team \
                 as soon as possible."
            ),
            (Ok(Answer::Known), _) => "Your report is being processed.".to_owned(),
            (Ok(Answer::TooMany), _) => {
                "You have sent too many reports. Please try again later.".to_owned()
            }
            (Ok(Answer::Nobody), _) => "A player with this name does not exist.".to_owned(),
            (Err(problem), _) => {
                warn!("a report could not be kept: {problem}");
                "This is not possible right now. Please try again later.".to_owned()
            }
        };
        // ASSUMED(15.40): the kind of message is the one Canary uses.
        self.clients.get().message(id, Message::Event, &text);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_statement_has_one_number_for_all_and_is_forgotten_in_time() {
        let mut quotes = Quotes::default();
        let first = quotes.say(1, "Ana", "hello", None);
        assert_eq!(quotes.say(1, "Ana", "hello", None), first);
        assert_ne!(quotes.say(2, "Bia", "hello", None), first);
        let secret = quotes.say(1, "Ana", "psst", Some(3));
        assert!(quotes.find(secret, 2).is_none(), "it was not told");
        assert_eq!(quotes.find(secret, 3).unwrap().author, Some(1));
        let text = quotes.write("Ana", "for sale", 2);
        assert!(text >= FIRST_TEXT && quotes.find(text, 2).is_some());
        for turn in 0..MOST_REMEMBERED {
            quotes.say(1, "Ana", &turn.to_string(), None);
        }
        assert!(quotes.find(first, 2).is_none());
        assert_eq!(quotes.said.len(), MOST_REMEMBERED);
        quotes.last = FIRST_TEXT - 1;
        assert_eq!(quotes.next(), 1);
    }
}
