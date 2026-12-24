// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Lists of who may come in, as players write them: a name on each line,
//! `@Guild`, `Rank@Guild` or `*` for everyone. Lines with `#` are notes.

/// Longest list and longest line. ASSUMED(15.40): as in Canary.
const MOST_LINES: usize = 100;
const LONGEST_LINE: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Everyone,
    /// All in lowercase.
    Player(Box<str>),
    Guild(Box<str>),
    Rank {
        rank: Box<str>,
        guild: Box<str>,
    },
}

/// Names are looked at only when someone comes, so that a list made before a
/// character existed works too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuestList(Vec<Entry>);

/// Leaves out what could not be shown back, and what goes over the limits.
pub fn clean(text: &str) -> Box<str> {
    let lines = text.lines().map(|line| {
        let line = line.chars().filter(|letter| !letter.is_control());
        let line: String = line.take(LONGEST_LINE).collect();
        line.trim().to_owned()
    });
    let lines = lines.filter(|line| !line.is_empty()).take(MOST_LINES);
    lines.collect::<Vec<_>>().join("\n").into()
}

impl GuestList {
    pub fn read(text: &str) -> Self {
        let lines = text.lines().take(MOST_LINES).filter_map(|line| {
            let line = line.trim().to_lowercase();
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            if line == "*" {
                return Some(Entry::Everyone);
            }
            Some(match line.split_once('@') {
                Some((rank, guild)) => match (rank.trim(), guild.trim()) {
                    (_, "") => return None,
                    ("", guild) => Entry::Guild(guild.into()),
                    (rank, guild) => Entry::Rank {
                        rank: rank.into(),
                        guild: guild.into(),
                    },
                },
                None => Entry::Player(line.into()),
            })
        });
        Self(lines.collect())
    }

    pub fn has(&self, name: &str, guild: Option<&str>, rank: Option<&str>) -> bool {
        if self.0.is_empty() {
            return false;
        }
        let name = name.to_lowercase();
        let is = |known: &str, other: Option<&str>| {
            other.is_some_and(|other| other.to_lowercase() == known)
        };
        self.0.iter().any(|entry| match entry {
            Entry::Everyone => true,
            Entry::Player(known) => **known == *name,
            Entry::Guild(known) => is(known, guild),
            Entry::Rank {
                rank: own,
                guild: of,
            } => is(of, guild) && is(own, rank),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_line_invites_someone() {
        let list = GuestList::read("# friends\nAna Maria\n@Knights\nLeader@Red Mages\n@\n");
        let has = |name, guild, rank| list.has(name, guild, rank);
        assert!(has("ana maria", None, None));
        assert!(!has("Ana", None, None) && !has("# friends", None, None));
        assert!(has("Bia", Some("knights"), Some("Member")));
        assert!(has("Caio", Some("Red Mages"), Some("leader")));
        assert!(!has("Davi", Some("Red Mages"), Some("Member")));
        assert!(!has("Davi", None, None));
        assert!(GuestList::read(" * ").has("Davi", None, None));
    }

    #[test]
    fn lists_are_kept_within_limits() {
        let long = format!("{}\n\n  Ana \u{7}\n", "x".repeat(500)) + &"y\n".repeat(500);
        let text = clean(&long);
        assert_eq!(text.lines().count(), MOST_LINES);
        assert!(text.lines().all(|line| line.len() <= LONGEST_LINE));
        assert_eq!(text.lines().nth(1), Some("Ana"));
    }
}
