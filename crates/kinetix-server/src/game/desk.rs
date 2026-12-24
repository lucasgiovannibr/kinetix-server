// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Where the staff reads what players reported, in windows of the client.

use std::collections::{HashMap, HashSet};

use kinetix_db::{LoadError, Report, Waiting};
use kinetix_game::{Creature, CreatureId, STAFF};
use kinetix_protocol::{self as protocol, Dialog, DialogAnswer, Message};
use tokio::task::JoinSet;
use tracing::warn;

use super::Game;

/// What someone of the staff says to read the reports.
const COMMAND: &str = "/reports";
/// Reports in each list.
const PAGE: u8 = 10;
/// Letters of a report in each window.
const PART: usize = 600;
/// Numbers of the two windows, far from those scripts give to theirs.
const LIST: u32 = 0xFFFF_FF01;
const DETAILS: u32 = 0xFFFF_FF02;

const OPEN: u8 = 1;
const NEXT: u8 = 2;
const CLOSE: u8 = 3;

const DONE: u8 = 1;
const GO: u8 = 2;
const MORE: u8 = 3;
const BACK: u8 = 4;

/// The reports someone is reading.
#[derive(Debug)]
struct Desk {
    /// The list begins after the report with this number.
    after: u32,
    reports: Vec<Waiting>,
    /// How many wait in all.
    total: u32,
    /// The one being read and the part of it shown.
    open: Option<(usize, usize)>,
}

/// What was asked to the database.
#[derive(Debug)]
pub enum Errand {
    /// Only how many wait, for who has just come.
    Count(Result<u32, LoadError>),
    List(u32, Result<(Vec<Waiting>, u32), LoadError>),
    /// The list to go back to, and whether nobody else had been done with it.
    Settled(u32, Result<bool, LoadError>),
}

#[derive(Default)]
pub struct Desks {
    open: HashMap<CreatureId, Desk>,
    busy: HashSet<CreatureId>,
    pub errands: JoinSet<(CreatureId, Errand)>,
}

impl Desks {
    pub fn forget(&mut self, id: CreatureId) {
        self.open.remove(&id);
        self.busy.remove(&id);
    }
}

/// The kinds, as the table numbers them.
const fn kind(report: &Report) -> &'static str {
    match report.kind {
        1 => "Map",
        2 => "Typo",
        3 => "Technical",
        5 => "Name",
        6 => "Statement",
        7 => "Bot",
        8 => "Hireling",
        9 => "Text",
        _ => "Other",
    }
}

/// The rules, as the client numbers them.
const fn rule(reason: u8) -> &'static str {
    match reason {
        0 => "offensive name",
        2 => "name with advertising",
        3 => "name with a religious or political view",
        4 => "name supporting a rule violation",
        5 => "offensive statement",
        6 => "spamming",
        7 => "advertising",
        8 => "off-topic, religious or political statement",
        9 => "language restriction",
        10 => "personal data of others",
        11 => "supporting a rule violation",
        12 => "bug abuse",
        13 => "unofficial software",
        14 => "pretending to be the staff",
        15 => "wrong information or boycott",
        16 => "false information to the staff",
        18 => "stealing accounts or data",
        19 => "attacking the service",
        20 => "breaking the law or the agreement",
        _ => "not known",
    }
}

fn age(seconds: u64) -> String {
    let (count, unit) = match seconds {
        0..3_600 => (seconds / 60, "minute"),
        3_600..86_400 => (seconds / 3_600, "hour"),
        _ => (seconds / 86_400, "day"),
    };
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {unit}{plural} ago")
}

/// All there is to know about a report.
fn describe(waiting: &Waiting) -> String {
    let report = &waiting.report;
    // A line break of a player must not look like another line of the report.
    let line = |name: &str, text: &str| match text.trim() {
        "" => String::new(),
        text => format!("\n{name}: {}", text.replace('\n', " ")),
    };
    let mut text = format!(
        "{} reported by {}, {}.",
        kind(report),
        report.reporter.1,
        age(waiting.age)
    );
    text += &line("Against", &report.accused_name);
    if waiting.against > 1 {
        text += &format!(" ({} reports waiting)", waiting.against);
    }
    if report.accused.is_some() || !report.accused_name.is_empty() {
        text += &line("Rule", rule(report.reason));
    }
    let (words, translation) = match report.kind {
        2 => ("Written", "Should be"),
        _ => ("Words", "Translation"),
    };
    text += &line(words, &report.words);
    text += &line(translation, &report.translation);
    text += &line("Comment", &report.comment);
    let place = report.position;
    text += &format!("\nPlace: {}, {}, {}", place.x, place.y, place.z);
    text
}

/// One part of a text, and whether there is more after it.
fn part_of(text: &str, part: usize) -> (String, bool) {
    let mut letters = text.chars().skip(part.saturating_mul(PART));
    let shown = letters.by_ref().take(PART).collect();
    (shown, letters.next().is_some())
}

impl Game {
    fn is_staff(&self, id: CreatureId) -> bool {
        let world = self.world.borrow();
        let player = world.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.rank >= STAFF)
    }

    /// Opens the list if this is what was said by someone who may read it.
    pub(super) fn call_for_reports(&mut self, id: CreatureId, text: &str) -> bool {
        let called = text.eq_ignore_ascii_case(COMMAND) && self.is_staff(id);
        if called {
            self.list_reports(id, 0);
        }
        called
    }

    /// Tells someone of the staff who has just come how many reports wait.
    pub(super) fn count_reports(&mut self, id: CreatureId) {
        if self.is_staff(id) {
            let answer = self.storage.reports(0, 0);
            self.desks.errands.spawn(async move {
                let count = answer.await.map(|(_, total)| total);
                (id, Errand::Count(count))
            });
        }
    }

    /// Tells the staff in the world that there is something new to read.
    pub(super) fn call_staff(&self) {
        let ids: Vec<_> = self.players.values().copied().collect();
        for id in ids.into_iter().filter(|&id| self.is_staff(id)) {
            self.tell_staff(id, "There is a new report. Say /reports to read it.");
        }
    }

    fn tell_staff(&self, id: CreatureId, text: &str) {
        self.clients.get().message(id, Message::Event, text);
    }

    fn list_reports(&mut self, id: CreatureId, after: u32) {
        if !self.desks.busy.insert(id) {
            return;
        }
        let answer = self.storage.reports(after, PAGE);
        self.desks
            .errands
            .spawn(async move { (id, Errand::List(after, answer.await)) });
    }

    pub(super) fn finish_errand(
        &mut self,
        done: Result<(CreatureId, Errand), tokio::task::JoinError>,
    ) {
        let (id, errand) = match done {
            Ok(done) => done,
            Err(problem) => return tracing::error!("reports could not be read: {problem}"),
        };
        if !matches!(errand, Errand::Count(_)) {
            self.desks.busy.remove(&id);
        }
        // It may have left meanwhile.
        if !self.clients.get().by_player.contains_key(&id) {
            return;
        }
        let problem = match errand {
            Errand::Count(Ok(0)) => return,
            Errand::Count(Ok(total)) => {
                let waiting = match total {
                    1 => "is 1 report".to_owned(),
                    _ => format!("are {total} reports"),
                };
                let text = format!("There {waiting} waiting. Say /reports to read.");
                return self.tell_staff(id, &text);
            }
            Errand::List(0, Ok((reports, _))) if reports.is_empty() => {
                self.desks.open.remove(&id);
                return self.tell_staff(id, "No report is waiting.");
            }
            // The last ones were handled: back to the first.
            Errand::List(_, Ok((reports, _))) if reports.is_empty() => {
                return self.list_reports(id, 0);
            }
            Errand::List(after, Ok((reports, total))) => {
                let desk = Desk {
                    after,
                    reports,
                    total,
                    open: None,
                };
                self.desks.open.insert(id, desk);
                return self.show_desk(id);
            }
            Errand::Settled(after, Ok(first)) => {
                if !first {
                    self.tell_staff(id, "Someone else was already done with this report.");
                }
                return self.list_reports(id, after);
            }
            Errand::Count(Err(problem))
            | Errand::List(_, Err(problem))
            | Errand::Settled(_, Err(problem)) => problem,
        };
        warn!("reports could not be read or handled: {problem}");
        self.tell_staff(
            id,
            "This is not possible right now. Please try again later.",
        );
    }

    /// Shows the list or the report being read.
    fn show_desk(&self, id: CreatureId) {
        let Some(desk) = self.desks.open.get(&id) else {
            return;
        };
        let mut clients = self.clients.get();
        let Some(session) = clients.by_player.get_mut(&id) else {
            return;
        };
        let open = desk.open.and_then(|(index, part)| {
            let report = desk.reports.get(index)?;
            Some((report, part))
        });
        if let Some((waiting, part)) = open {
            let (text, more) = part_of(&describe(waiting), part);
            let mut buttons = vec![(DONE, "Done"), (GO, "Go There")];
            if more {
                buttons.push((MORE, "More"));
            }
            buttons.push((BACK, "Back"));
            let details = Dialog {
                number: DETAILS,
                title: "Report",
                text: &text,
                buttons: &buttons,
                choices: &[],
            };
            return session.write(|out| protocol::dialog(out, &details));
        }
        let choices: Vec<_> = (0..)
            .zip(&desk.reports)
            .map(|(number, waiting)| {
                let report = &waiting.report;
                let name = match &*report.accused_name {
                    "" => &report.reporter.1,
                    name => name,
                };
                (number, format!("{}: {name}", kind(report)))
            })
            .collect();
        let mut buttons = vec![(OPEN, "Open")];
        if desk.reports.len() >= usize::from(PAGE) {
            buttons.push((NEXT, "Next"));
        }
        buttons.push((CLOSE, "Close"));
        let list = Dialog {
            number: LIST,
            title: "Reports",
            text: &format!("Waiting: {}. The oldest come first.", desk.total),
            buttons: &buttons,
            choices: &choices,
        };
        session.write(|out| protocol::dialog(out, &list));
    }

    /// Does what was pressed. False if it was in a window of a script.
    pub(super) fn act_at_desk(&mut self, id: CreatureId, answer: DialogAnswer) -> bool {
        if !matches!(answer.number, LIST | DETAILS) {
            return false;
        }
        let is_staff = self.is_staff(id);
        let Some(desk) = self.desks.open.get_mut(&id).filter(|_| is_staff) else {
            return true;
        };
        let after = desk.after;
        match (answer.number, answer.button, desk.open) {
            (LIST, OPEN, None) => {
                let index = usize::from(answer.choice);
                desk.open = desk.reports.get(index).map(|_| (index, 0));
                self.show_desk(id);
            }
            (LIST, NEXT, None) => {
                let last = desk.reports.last().map_or(0, |report| report.number);
                self.list_reports(id, last);
            }
            (LIST, CLOSE, _) => {
                self.desks.open.remove(&id);
            }
            (DETAILS, BACK, Some(_)) => {
                desk.open = None;
                self.show_desk(id);
            }
            (DETAILS, MORE, Some((index, part))) => {
                desk.open = Some((index, part.saturating_add(1)));
                self.show_desk(id);
            }
            (DETAILS, GO, Some((index, _))) => {
                let place = desk.reports.get(index).map(|it| it.report.position);
                self.desks.open.remove(&id);
                if let Some(place) = place {
                    self.trade(id, |world| world.teleport(id, place));
                }
            }
            (DETAILS, DONE, Some((index, _))) => {
                let number = desk.reports.get(index).map(|report| report.number);
                if let Some(number) = number {
                    self.settle_report(id, number, after);
                }
            }
            // It answers a window that is not there anymore.
            _ => {}
        }
        true
    }

    fn settle_report(&mut self, id: CreatureId, number: u32, after: u32) {
        let world = self.world.borrow();
        let by = world.creature(id).and_then(|creature| {
            let player = creature.player()?;
            Some((player.character, creature.name.to_string()))
        });
        drop(world);
        if let Some(by) = by
            && self.desks.busy.insert(id)
        {
            let answer = self.storage.settle_report(number, by);
            self.desks
                .errands
                .spawn(async move { (id, Errand::Settled(after, answer.await)) });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_is_told_in_parts() {
        let report = Report {
            kind: 6,
            reason: 5,
            reporter: (1, "Ana".into()),
            accused: Some(2),
            accused_name: "Bob".into(),
            words: "a bad word".into(),
            comment: "first\nPlace: 1, 1, 1".into(),
            ..Report::default()
        };
        let mut waiting = Waiting {
            number: 4,
            age: 7_200,
            against: 3,
            report,
        };
        assert_eq!(
            describe(&waiting),
            "Statement reported by Ana, 2 hours ago.\nAgainst: Bob (3 reports waiting)\n\
             Rule: offensive statement\nWords: a bad word\nComment: first Place: 1, 1, 1\n\
             Place: 0, 0, 0"
        );
        waiting.report.comment = "é".repeat(PART);
        let whole = describe(&waiting);
        let (first, more) = part_of(&whole, 0);
        assert!(more);
        let (second, more) = part_of(&whole, 1);
        assert!(!more);
        assert_eq!(first + &second, whole);
        assert_eq!([age(59), age(90_000)], ["0 minutes ago", "1 day ago"]);
    }
}
