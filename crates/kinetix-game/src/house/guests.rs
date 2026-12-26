// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Lists of who may come in, as players write them: a name on each line, or
//! `Rank@Guild`. In all of them `*` stands for any letters and `?` for one.
//! Lines with `!` leave out who they match, and those with `#` are notes
//! (tibia.com, manual, houses).

/// Longest list and longest line. ASSUMED(15.40): as in Canary.
const MOST_LINES: usize = 100;
const LONGEST_LINE: usize = 100;

/// All in lowercase.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Entry {
    Player(Box<str>),
    Member { rank: Box<str>, guild: Box<str> },
}

impl Entry {
    fn read(line: &str) -> Option<Self> {
        Some(match line.split_once('@') {
            Some((rank, guild)) => match (rank.trim(), guild.trim()) {
                (_, "") => return None,
                (rank, guild) => Self::Member {
                    // A guild alone is all of it.
                    rank: if rank.is_empty() { "*" } else { rank }.into(),
                    guild: guild.into(),
                },
            },
            None if line.is_empty() => return None,
            None => Self::Player(line.into()),
        })
    }

    /// All that is given is in lowercase.
    fn is(&self, name: &str, guild: Option<&str>, rank: Option<&str>) -> bool {
        match self {
            Self::Player(known) => matches(known, name),
            Self::Member {
                rank: known,
                guild: of,
            } => {
                guild.is_some_and(|guild| matches(of, guild))
                    && matches(known, rank.unwrap_or_default())
            }
        }
    }
}

/// Whether a text is as a pattern tells.
fn matches(pattern: &str, text: &str) -> bool {
    let (mut pattern, mut text) = (pattern.chars(), text.chars());
    // Where to go on from if the last `*` has to take one letter more.
    let mut back = None;
    loop {
        let there = text.clone();
        match (pattern.next(), text.next()) {
            (None, None) => return true,
            (Some('*'), _) => {
                back = Some((pattern.clone(), there.clone()));
                text = there;
            }
            (Some('?'), Some(_)) => {}
            (Some(wanted), Some(found)) if wanted == found => {}
            _ => {
                let Some((after, mut from)) = back.take() else {
                    return false;
                };
                if from.next().is_none() {
                    return false;
                }
                (pattern, text) = (after.clone(), from.clone());
                back = Some((after, from));
            }
        }
    }
}

/// Names are looked at only when someone comes, so that a list made before a
/// character existed works too.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GuestList {
    invited: Vec<Entry>,
    left_out: Vec<Entry>,
}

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
        let mut list = Self::default();
        for line in text.lines().take(MOST_LINES) {
            let line = line.trim().to_lowercase();
            if line.starts_with('#') {
                continue;
            }
            let (entries, line) = match line.strip_prefix('!') {
                Some(line) => (&mut list.left_out, line.trim()),
                None => (&mut list.invited, &*line),
            };
            entries.extend(Entry::read(line));
        }
        list
    }

    pub fn has(&self, name: &str, guild: Option<&str>, rank: Option<&str>) -> bool {
        if self.invited.is_empty() {
            return false;
        }
        let name = name.to_lowercase();
        let [guild, rank] = [guild, rank].map(|it| it.map(str::to_lowercase));
        let is = |entry: &Entry| entry.is(&name, guild.as_deref(), rank.as_deref());
        // ASSUMED(15.40): wherever the line is, as the manual tells. Players
        // tell that it must come before the one that invites.
        self.invited.iter().any(is) && !self.left_out.iter().any(is)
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
    fn signs_stand_for_letters_and_leave_out() {
        let has = |list: &str, name| GuestList::read(list).has(name, Some("Knights"), Some("Vice"));
        assert!(has("santor*", "Santorius") && has("santor*", "Santor"));
        assert!(!has("santor*", "Xantor") && !has("santor", "Santora"));
        assert!(has("A?ocalypse", "Apocalypse") && !has("Hannibrag?", "Hannibrag"));
        assert!(has("a*b*a", "Aabaa Aabaa") && !has("a*b*a", "Ana") && !has("a*b", "Abba"));
        assert!(has("*@Knights", "Ana") && has("V*@Kni?hts", "Ana"));
        assert!(!has("*@Mages", "Ana") && !has("Leader@Knights", "Ana"));
        // Whoever is left out stays so, on whatever line it is.
        for list in ["*\n!Ana", "!Ana\n*@Knights", "Ana\n!*@Knights"] {
            assert!(!has(list, "Ana"), "{list}");
        }
        assert!(has("*\n!Ana", "Bia") && !has("!Ana", "Bia"));
        assert!(!has(&"*a".repeat(50), &"a".repeat(30)));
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
