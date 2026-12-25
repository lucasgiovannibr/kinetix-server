// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What an account earns by staying: points of loyalty, their title and the
//! help they give to skills, and badges.

use kinetix_core::Data;

use crate::{
    Creature, CreatureId, GameEvent, MessageKind, Player, Skill, Vocation, World,
    level_for_experience,
};

const DAY: u64 = 86_400;
const YEAR: u64 = 365 * DAY;
/// Points that make every skill learned a twentieth larger, up to a half.
const POINTS_A_STEP: u32 = 360;
const PERCENT_A_STEP: u32 = 5;
const MOST_PERCENT: u32 = 50;

const TITLES: [(u32, &str); 11] = [
    (50, "Scout of Tibia"),
    (100, "Sentinel of Tibia"),
    (200, "Steward of Tibia"),
    (400, "Warden of Tibia"),
    (1_000, "Squire of Tibia"),
    (2_000, "Warrior of Tibia"),
    (3_000, "Keeper of Tibia"),
    (4_000, "Guardian of Tibia"),
    (5_000, "Sage of Tibia"),
    (6_000, "Savant of Tibia"),
    (7_000, "Enlightened of Tibia"),
];

/// Where a badge given by the staff, or brought from the old server, is kept.
const UNLOCKED: &str = "badges.unlocked.";

/// What an account has to be proud of, as known when a character came in.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Standing {
    /// Days of premium that were bought and are already used.
    pub points: u32,
    pub years: u32,
    /// Levels of all its characters together.
    pub levels: u32,
    /// The highest of each vocation: knight, paladin, sorcerer, druid, monk.
    pub best: [u32; 5],
}

impl Standing {
    /// `premium` has the days bought and when premium ends; `characters` have
    /// a vocation and their experience.
    #[must_use]
    pub fn new(
        now: u64,
        created_at: u64,
        (bought, until): (u32, u64),
        characters: impl IntoIterator<Item = (u8, u64)>,
    ) -> Self {
        let left = u32::try_from(until.saturating_sub(now).div_ceil(DAY)).unwrap_or(u32::MAX);
        // An account without a date of birth is a new one.
        let age = if created_at == 0 {
            0
        } else {
            now.saturating_sub(created_at)
        };
        let mut standing = Self {
            points: bought.saturating_sub(left),
            years: u32::try_from(age / YEAR).unwrap_or(u32::MAX),
            ..Self::default()
        };
        for (vocation, experience) in characters {
            let level = level_for_experience(experience);
            standing.levels = standing.levels.saturating_add(level);
            let place = match Vocation::base_of(vocation) {
                4 => 0,
                3 => 1,
                1 => 2,
                2 => 3,
                9 => 4,
                _ => continue,
            };
            if let Some(best) = standing.best.get_mut(place) {
                *best = level.max(*best);
            }
        }
        standing
    }

    /// Its title, or nothing below the first one.
    #[must_use]
    pub fn title(&self) -> &'static str {
        let earned = TITLES
            .iter()
            .rev()
            .find(|(points, _)| self.points >= *points);
        earned.map_or("", |&(_, title)| title)
    }

    /// How much larger it makes what was learned, in a hundred.
    #[must_use]
    pub fn percent(&self) -> u32 {
        (self.points / POINTS_A_STEP * PERCENT_A_STEP).min(MOST_PERCENT)
    }
}

/// What earns a badge.
#[derive(Clone, Copy, Debug)]
enum Feat {
    Years(u32),
    Points(u32),
    Levels(u32),
    /// Every vocation at this level.
    Vocations(u32),
    /// Tournaments, which are no longer held.
    Tournament,
}

#[derive(Clone, Copy, Debug)]
pub struct Badge {
    pub id: u32,
    pub name: &'static str,
    feat: Feat,
}

const fn badge(id: u32, name: &'static str, feat: Feat) -> Badge {
    Badge { id, name, feat }
}

pub const BADGES: [Badge; 21] = [
    badge(1, "Fledgeling Hero", Feat::Years(1)),
    badge(2, "Veteran Hero", Feat::Years(5)),
    badge(3, "Senior Hero", Feat::Years(10)),
    badge(4, "Ancient Hero", Feat::Years(15)),
    badge(5, "Exalted Hero", Feat::Years(20)),
    badge(6, "Tibia Loyalist (Grade 1)", Feat::Points(100)),
    badge(7, "Tibia Loyalist (Grade 2)", Feat::Points(1_000)),
    badge(8, "Tibia Loyalist (Grade 3)", Feat::Points(5_000)),
    badge(9, "Global Player (Grade 1)", Feat::Levels(500)),
    badge(10, "Global Player (Grade 2)", Feat::Levels(1_000)),
    badge(11, "Global Player (Grade 3)", Feat::Levels(2_000)),
    // ASSUMED(15.40): the text says all vocations, so the monk counts too.
    badge(12, "Master Class (Grade 1)", Feat::Vocations(100)),
    badge(13, "Master Class (Grade 2)", Feat::Vocations(250)),
    badge(14, "Master Class (Grade 3)", Feat::Vocations(500)),
    badge(15, "Freshman of the Tournament", Feat::Tournament),
    badge(16, "Regular of the Tournament", Feat::Tournament),
    badge(17, "Hero of the Tournament", Feat::Tournament),
    badge(18, "Tournament Competitor", Feat::Tournament),
    badge(19, "Tournament Challenger", Feat::Tournament),
    badge(20, "Tournament Master", Feat::Tournament),
    badge(21, "Tournament Champion", Feat::Tournament),
];

impl Badge {
    fn is_earned(&self, by: &Standing) -> bool {
        match self.feat {
            Feat::Years(years) => by.years >= years,
            Feat::Points(points) => by.points >= points,
            Feat::Levels(levels) => by.levels >= levels,
            Feat::Vocations(level) => by.best.iter().all(|&best| best >= level),
            Feat::Tournament => false,
        }
    }

    /// Whether an account has it, by what it did or by the names under which
    /// those it was given are kept.
    #[must_use]
    pub fn is_owned(&self, by: &Standing, given: &[String]) -> bool {
        self.is_earned(by) || given.contains(&self.key())
    }

    #[must_use]
    pub fn is_among(&self, numbers: &[u8]) -> bool {
        numbers.iter().any(|&number| u32::from(number) == self.id)
    }

    /// What earns it, as the client shows.
    #[must_use]
    pub fn description(&self) -> String {
        match self.feat {
            Feat::Years(1) => "The account is older than 1 year.".into(),
            Feat::Years(years) => format!("The account is older than {years} years."),
            Feat::Points(points) => format!("The account has over {points} loyalty points."),
            Feat::Levels(levels) => {
                format!("All character levels add up to {levels} or more.")
            }
            Feat::Vocations(level) => format!("All vocations have reached level {level}."),
            Feat::Tournament => match self.id {
                15 => "Participated in 1 Tournament.",
                16 => "Participated in 5 Tournaments.",
                17 => "Participated in 10 Tournaments.",
                18 => "Earned at least 1000 Tournament points.",
                19 => "Earned at least 2500 Tournament points.",
                20 => "Earned at least 5000 Tournament points.",
                _ => "Earned at least 10000 Tournament points.",
            }
            .into(),
        }
    }

    fn key(&self) -> String {
        // The first one is misspelled where the old server keeps it.
        let name = if self.id == 1 {
            "Fledegeling Hero"
        } else {
            self.name
        };
        format!("{UNLOCKED}{name}")
    }
}

impl Player {
    #[must_use]
    pub fn badges(&self) -> Vec<&'static Badge> {
        let owned = |badge: &&Badge| {
            badge.is_earned(&self.standing) || self.data.get(&badge.key()).is_some()
        };
        BADGES.iter().filter(owned).collect()
    }

    /// The level of a skill, or of magic, with what loyalty adds.
    #[must_use]
    pub fn loyal_level(&self, skill: Option<usize>) -> u16 {
        skill.map_or_else(|| self.loyal_magic(), |skill| self.loyal_skill(skill))
    }

    /// The level of a skill once loyalty makes everything spent on it larger.
    pub(crate) fn loyal_skill(&self, skill: usize) -> u16 {
        let vocation = Vocation::get(self.vocation);
        self.skills.get(skill).map_or(0, |&known| {
            enlarge(known, self.standing.percent(), |level| {
                vocation.tries_for(skill, level)
            })
        })
    }

    pub(crate) fn loyal_magic(&self) -> u16 {
        let vocation = Vocation::get(self.vocation);
        enlarge(self.magic, self.standing.percent(), |level| {
            vocation.mana_for(level)
        })
    }
}

fn enlarge(mut known: Skill, percent: u32, needed: impl Fn(u16) -> u64) -> u16 {
    if percent == 0 {
        return known.level;
    }
    let spent = (0..=known.level).fold(known.tries, |all, level| all.saturating_add(needed(level)));
    let more = u128::from(spent) * u128::from(percent) / 100;
    let more = u64::try_from(more).unwrap_or(u64::MAX);
    crate::growth::climb(&mut known, more, needed);
    known.level
}

impl World {
    /// Tells a player what its loyalty gives.
    pub fn greet_loyal(&mut self, id: CreatureId) {
        let player = self.creature(id).and_then(Creature::player);
        let Some(standing) = player.map(|player| player.standing) else {
            return;
        };
        let (percent, points) = (standing.percent(), standing.points);
        if percent > 0 {
            let text = format!(
                "Due to your long-term loyalty to Tibia you currently benefit from a {percent}% \
                 bonus on all of your skills. (You have {points} loyalty points)"
            );
            self.tell(id, MessageKind::Status, &text);
        }
    }

    /// Gives a badge that nothing else earns. False when there is no such
    /// badge or the player already has it.
    pub fn give_badge(&mut self, id: CreatureId, number: u32) -> bool {
        let Some(badge) = BADGES.iter().find(|it| it.id == number) else {
            return false;
        };
        let now = i64::try_from(self.unix_time()).unwrap_or(i64::MAX);
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut);
        let Some(player) = player.filter(|it| it.badges().iter().all(|own| own.id != number))
        else {
            return false;
        };
        player.data.set(&badge.key(), Some(Data::Whole(now)));
        true
    }

    /// Changes what loyalty is worth to a player.
    pub fn set_standing(&mut self, id: CreatureId, standing: Standing) {
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.standing = standing;
            self.tell_once(GameEvent::SkillsChanged { id });
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_used_premium_counts() {
        let now = 100 * YEAR;
        let standing = |bought, until| Standing::new(now, 0, (bought, until), []);
        assert_eq!(standing(400, 0).points, 400);
        assert_eq!(standing(400, now + 40 * DAY).points, 360);
        assert_eq!(standing(30, now + 90 * DAY).points, 0);
        let title = |points| {
            Standing {
                points,
                ..Standing::default()
            }
            .title()
        };
        assert_eq!(title(49), "");
        assert_eq!(title(5_999), "Sage of Tibia");
        let percent = |points| {
            Standing {
                points,
                ..Standing::default()
            }
            .percent()
        };
        assert_eq!([359, 360, 3_600, 9_000].map(percent), [0, 5, 50, 50]);
    }

    #[test]
    fn badges_follow_the_account() {
        let hundred = crate::experience_for_level(100);
        let all = [1, 2, 3, 4, 9, 8].map(|vocation| (vocation, hundred));
        let now = 100 * YEAR;
        let mut player = Player {
            standing: Standing::new(now, now - 6 * YEAR, (0, 0), all),
            ..Player::default()
        };
        let ids = |player: &Player| player.badges().iter().map(|it| it.id).collect::<Vec<_>>();
        assert_eq!(player.standing.levels, 600);
        assert_eq!(ids(&player), [1, 2, 9, 12]);
        player.data.set(
            "badges.unlocked.Hero of the Tournament",
            Some(Data::Whole(1)),
        );
        assert_eq!(ids(&player), [1, 2, 9, 12, 17]);
        let few = Standing::new(now, now, (0, 0), all.into_iter().take(4));
        player = Player {
            standing: few,
            ..Player::default()
        };
        assert!(ids(&player).is_empty());
    }

    #[test]
    fn loyalty_makes_skills_larger() {
        let mut player = Player {
            vocation: 4,
            ..Player::default()
        };
        player.skills[2] = Skill {
            level: 100,
            tries: 0,
        };
        player.magic = Skill { level: 8, tries: 0 };
        assert_eq!((player.loyal_skill(2), player.loyal_magic()), (100, 8));
        player.standing.points = 3_600;
        // Half as much effort again: a tenth more takes one level each.
        assert_eq!(player.loyal_skill(2), 104);
        assert_eq!(player.loyal_magic(), 8);
        assert_eq!(player.skills[2].level, 100);
    }
}
