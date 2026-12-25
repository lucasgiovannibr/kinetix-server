// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What a character is known for: its titles, achievements, last deaths and
//! the players it killed.

use std::collections::BTreeMap;

use kinetix_core::{Data, ItemPlace};

use crate::{
    BossRank, ContainerId, Creature, CreatureId, GameEvent, MessageKind, Player, Refusal, World,
    player::STAFF, slot,
};

const DAY: u64 = 24 * 60 * 60;
/// How long each thing is told about.
/// ASSUMED(15.40): the client shows whatever comes; the days are Canary's.
const FALLS_DAYS: u64 = 30;
const VICTIMS_DAYS: u64 = 70;
/// More than these are not kept, however recent they are.
const MOST_KEPT: usize = 200;

/// Where scripts and this module keep the titles a player has.
const CURRENT: &str = "titles.current-title";
const UNLOCKED: &str = "titles.unlocked.";

/// A death of a player.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Fall {
    /// Unix time.
    pub at: u64,
    pub level: u32,
    /// As in "a rat and by Ana"; empty when nobody did it.
    pub by: Box<str>,
}

/// A player killed by another.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Victim {
    pub at: u64,
    pub name: Box<str>,
    pub fair: bool,
}

/// What happened to a player, the latest last.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Chronicle {
    pub falls: Vec<Fall>,
    pub victims: Vec<Victim>,
}

impl Chronicle {
    fn note_fall(&mut self, fall: Fall) {
        let oldest = fall.at.saturating_sub(FALLS_DAYS * DAY);
        self.falls.retain(|it| it.at > oldest);
        if self.falls.len() >= MOST_KEPT {
            self.falls.remove(0);
        }
        self.falls.push(fall);
    }

    pub(crate) fn note_victim(&mut self, victim: Victim) {
        let oldest = victim.at.saturating_sub(VICTIMS_DAYS * DAY);
        self.victims.retain(|it| it.at > oldest);
        if self.victims.len() >= MOST_KEPT {
            self.victims.remove(0);
        }
        self.victims.push(victim);
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Achievement {
    pub id: u16,
    pub name: Box<str>,
    pub description: Box<str>,
    /// The client does not know the secret ones, so they are told whole.
    pub secret: bool,
    pub grade: u8,
    pub points: u8,
}

/// What everyone can be compared by, as the client numbers it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[repr(u8)]
pub enum Ranking {
    Experience = 0,
    Fist = 1,
    Club = 2,
    Sword = 3,
    Axe = 4,
    Distance = 5,
    Shielding = 6,
    Fishing = 7,
    Magic = 8,
    BossPoints = 14,
    /// ASSUMED(15.40): the number, as in Canary and on the official website.
    PhosphorusRecord = 18,
}

impl Ranking {
    pub const ALL: [Self; 11] = [
        Self::Experience,
        Self::Fist,
        Self::Club,
        Self::Sword,
        Self::Axe,
        Self::Distance,
        Self::Shielding,
        Self::Fishing,
        Self::Magic,
        Self::BossPoints,
        Self::PhosphorusRecord,
    ];

    #[must_use]
    pub fn numbered(number: u8) -> Option<Self> {
        Self::ALL.into_iter().find(|&it| it as u8 == number)
    }

    #[must_use]
    pub fn name(self) -> &'static str {
        match self {
            Self::Experience => "Experience Points",
            Self::Fist => "Fist Fighting",
            Self::Club => "Club Fighting",
            Self::Sword => "Sword Fighting",
            Self::Axe => "Axe Fighting",
            Self::Distance => "Distance Fighting",
            Self::Shielding => "Shielding",
            Self::Fishing => "Fishing",
            Self::Magic => "Magic Level",
            Self::BossPoints => "Boss Points",
            Self::PhosphorusRecord => "Phosphorus Record",
        }
    }
}

/// What gives a title.
#[derive(Clone, Copy, Debug)]
enum Merit {
    Gold(u64),
    Mounts(usize),
    Outfits(usize),
    Level(u32),
    /// The first of the world.
    First(Ranking),
    /// Everything about a class of the bestiary; all of them without one.
    Beasts(Option<&'static str>),
    /// So many bosses of a rank met; all of them without a number.
    Bosses(Option<BossRank>, Option<usize>),
    /// Days in a row with the daily reward.
    Streak(i64),
    LeadsGuild,
    /// An outfit with both addons, for men and for women.
    Dressed([u16; 2]),
    Kills(u16, u32),
    CharmPoints(u32),
    BossPoints(u32),
    /// Given by scripts alone.
    Script,
}

#[derive(Debug)]
pub struct Title {
    pub id: u8,
    pub name: &'static str,
    /// For women, when it is another one.
    woman: &'static str,
    pub description: &'static str,
    /// Whether it stays when what gave it is gone.
    pub permanent: bool,
    merit: Merit,
}

impl Title {
    #[must_use]
    pub fn name_for(&self, is_male: bool) -> &'static str {
        if is_male || self.woman.is_empty() {
            self.name
        } else {
            self.woman
        }
    }
}

const fn title(
    id: u8,
    (name, woman): (&'static str, &'static str),
    description: &'static str,
    permanent: bool,
    merit: Merit,
) -> Title {
    Title {
        id,
        name,
        woman,
        description,
        permanent,
        merit,
    }
}

/// ASSUMED(15.40): the client gets this list from the server. Numbers, texts
/// and most rules were collected by Canary.
pub static TITLES: &[Title] = &[
    title(
        1,
        ("Gold Hoarder", ""),
        "Earned at least 1,000,000 gold.",
        false,
        Merit::Gold(1_000_000),
    ),
    title(
        2,
        ("Platinum Hoarder", ""),
        "Earned at least 10,000,000 gold.",
        false,
        Merit::Gold(10_000_000),
    ),
    title(
        3,
        ("Crystal Hoarder", ""),
        "Earned at least 100,000,000 gold.",
        false,
        Merit::Gold(100_000_000),
    ),
    title(
        4,
        ("Beaststrider (Grade 1)", ""),
        "Unlocked 10 or more Mounts.",
        true,
        Merit::Mounts(10),
    ),
    title(
        5,
        ("Beaststrider (Grade 2)", ""),
        "Unlocked 20 or more Mounts.",
        true,
        Merit::Mounts(20),
    ),
    title(
        6,
        ("Beaststrider (Grade 3)", ""),
        "Unlocked 30 or more Mounts.",
        true,
        Merit::Mounts(30),
    ),
    title(
        7,
        ("Beaststrider (Grade 4)", ""),
        "Unlocked 40 or more Mounts.",
        true,
        Merit::Mounts(40),
    ),
    title(
        8,
        ("Beaststrider (Grade 5)", ""),
        "Unlocked 50 or more Mounts.",
        true,
        Merit::Mounts(50),
    ),
    title(
        9,
        ("Tibia's Topmodel (Grade 1)", ""),
        "Unlocked 10 or more Outfits.",
        true,
        Merit::Outfits(10),
    ),
    title(
        10,
        ("Tibia's Topmodel (Grade 2)", ""),
        "Unlocked 20 or more Outfits.",
        true,
        Merit::Outfits(20),
    ),
    title(
        11,
        ("Tibia's Topmodel (Grade 3)", ""),
        "Unlocked 30 or more Outfits.",
        true,
        Merit::Outfits(30),
    ),
    title(
        12,
        ("Tibia's Topmodel (Grade 4)", ""),
        "Unlocked 40 or more Outfits.",
        true,
        Merit::Outfits(40),
    ),
    title(
        13,
        ("Tibia's Topmodel (Grade 5)", ""),
        "Unlocked 50 or more Outfits.",
        true,
        Merit::Outfits(50),
    ),
    title(
        14,
        ("Trolltrasher", ""),
        "Reached level 50.",
        false,
        Merit::Level(50),
    ),
    title(
        15,
        ("Cyclopscamper", ""),
        "Reached level 100.",
        false,
        Merit::Level(100),
    ),
    title(
        16,
        ("Dragondouser", ""),
        "Reached level 200.",
        false,
        Merit::Level(200),
    ),
    title(
        17,
        ("Demondoom", ""),
        "Reached level 300.",
        false,
        Merit::Level(300),
    ),
    title(
        18,
        ("Drakenbane", ""),
        "Reached level 400.",
        false,
        Merit::Level(400),
    ),
    title(
        19,
        ("Silencer", ""),
        "Reached level 500.",
        false,
        Merit::Level(500),
    ),
    title(
        20,
        ("Exalted", ""),
        "Reached level 1000.",
        false,
        Merit::Level(1_000),
    ),
    title(
        21,
        ("Apex Predator", ""),
        "Highest Level on character's world.",
        false,
        Merit::First(Ranking::Experience),
    ),
    title(
        22,
        ("Big Boss", ""),
        "Highest score of accumulated boss points on character's world.",
        false,
        Merit::First(Ranking::BossPoints),
    ),
    title(
        23,
        ("Jack of all Taints", ""),
        "Highest score for killing Goshnar and his aspects on character's world.",
        false,
        Merit::Script,
    ),
    title(
        24,
        ("Legend of Fishing", ""),
        "Highest fishing level on character's world.",
        false,
        Merit::First(Ranking::Fishing),
    ),
    title(
        25,
        ("Legend of Magic", ""),
        "Highest magic level on character's world.",
        false,
        Merit::First(Ranking::Magic),
    ),
    title(
        26,
        ("Legend of Marksmanship", ""),
        "Highest distance level on character's world.",
        false,
        Merit::First(Ranking::Distance),
    ),
    title(
        27,
        ("Legend of the Axe", ""),
        "Highest axe level on character's world.",
        false,
        Merit::First(Ranking::Axe),
    ),
    title(
        28,
        ("Legend of the Club", ""),
        "Highest club level on character's world.",
        false,
        Merit::First(Ranking::Club),
    ),
    title(
        29,
        ("Legend of the Fist", ""),
        "Highest fist level on character's world.",
        false,
        Merit::First(Ranking::Fist),
    ),
    title(
        30,
        ("Legend of the Shield", ""),
        "Highest shielding level on character's world.",
        false,
        Merit::First(Ranking::Shielding),
    ),
    title(
        31,
        ("Legend of the Sword", ""),
        "Highest sword level on character's world.",
        false,
        Merit::First(Ranking::Sword),
    ),
    title(
        32,
        ("Prince Charming", "Princess Charming"),
        "Highest score of accumulated charm points on character's world.",
        false,
        Merit::Script,
    ),
    title(
        33,
        ("Reigning Drome Champion", ""),
        "Finished most recent Tibiadrome rota ranked in the top 5.",
        false,
        Merit::Script,
    ),
    title(
        34,
        ("Bipedantic", ""),
        "Unlocked All Humanoid Bestiary entries.",
        true,
        Merit::Beasts(Some("Humanoid")),
    ),
    title(
        35,
        ("Blood Moon Hunter", "Blood Moon Huntress"),
        "Unlocked All Lycanthrope Bestiary entries.",
        true,
        Merit::Beasts(Some("Lycanthrope")),
    ),
    title(
        36,
        ("Coldblooded", ""),
        "Unlocked All Amphibic Bestiary entries.",
        true,
        Merit::Beasts(Some("Amphibic")),
    ),
    title(
        37,
        ("Death from Below", ""),
        "Unlocked all Bird Bestiary entries.",
        true,
        Merit::Beasts(Some("Bird")),
    ),
    title(
        38,
        ("Demonator", ""),
        "Unlocked all Demon Bestiary entries.",
        true,
        Merit::Beasts(Some("Demon")),
    ),
    title(
        39,
        ("Dragonslayer", ""),
        "Unlocked all Dragon Bestiary entries.",
        true,
        Merit::Beasts(Some("Dragon")),
    ),
    title(
        40,
        ("Elementalist", ""),
        "Unlocked all Elemental Bestiary entries.",
        true,
        Merit::Beasts(Some("Elemental")),
    ),
    title(
        41,
        ("Exterminator", ""),
        "Unlocked all Vermin Bestiary entries.",
        true,
        Merit::Beasts(Some("Vermin")),
    ),
    title(
        42,
        ("Fey Swatter", ""),
        "Unlocked all Fey Bestiary entries.",
        true,
        Merit::Beasts(Some("Fey")),
    ),
    title(
        43,
        ("Ghosthunter", "Ghosthuntress"),
        "Unlocked all Undead Bestiary entries.",
        true,
        Merit::Beasts(Some("Undead")),
    ),
    title(
        44,
        ("Handyman", "Handywoman"),
        "Unlocked all Construct Bestiary entries.",
        true,
        Merit::Beasts(Some("Construct")),
    ),
    title(
        45,
        ("Huntsman", "Huntress"),
        "Unlocked all Mammal Bestiary entries.",
        true,
        Merit::Beasts(Some("Mammal")),
    ),
    title(
        46,
        ("Interdimensional Destroyer", ""),
        "Unlocked all Extra Dimensional Bestiary entries.",
        true,
        Merit::Beasts(Some("Extra Dimensional")),
    ),
    title(
        47,
        ("Manhunter", "Manhuntress"),
        "Unlocked all Human Bestiary entries.",
        true,
        Merit::Beasts(Some("Human")),
    ),
    title(
        48,
        ("Master of Illusion", "Mistress of Illusion"),
        "Unlocked all Magical Bestiary entries.",
        true,
        Merit::Beasts(Some("Magical")),
    ),
    title(
        49,
        ("Ooze Blues", ""),
        "Unlocked all Slime Bestiary entries.",
        true,
        Merit::Beasts(Some("Slime")),
    ),
    title(
        50,
        ("Sea Bane", ""),
        "Unlocked all Aquatic Bestiary entries.",
        true,
        Merit::Beasts(Some("Aquatic")),
    ),
    title(
        51,
        ("Snake Charmer", ""),
        "Unlocked all Reptile Bestiary entries.",
        true,
        Merit::Beasts(Some("Reptile")),
    ),
    title(
        52,
        ("Tumbler", ""),
        "Unlocked all Giant Bestiary entries.",
        true,
        Merit::Beasts(Some("Giant")),
    ),
    title(
        53,
        ("Weedkiller", ""),
        "Unlocked all Plant Bestiary entries.",
        true,
        Merit::Beasts(Some("Plant")),
    ),
    title(
        54,
        ("Executioner", ""),
        "Unlocked all Bestiary entries.",
        true,
        Merit::Beasts(None),
    ),
    title(
        55,
        ("Boss Annihilator", ""),
        "Unlocked all Nemesis bosses.",
        false,
        Merit::Bosses(Some(BossRank::Nemesis), None),
    ),
    title(
        56,
        ("Boss Destroyer", ""),
        "Unlocked 10 or more Archfoe bosses.",
        true,
        Merit::Bosses(Some(BossRank::Archfoe), Some(10)),
    ),
    title(
        57,
        ("Boss Devastator", ""),
        "Unlocked 10 or more Nemesis bosses.",
        true,
        Merit::Bosses(Some(BossRank::Nemesis), Some(10)),
    ),
    title(
        58,
        ("Boss Eraser", ""),
        "Unlocked all Archfoe bosses.",
        false,
        Merit::Bosses(Some(BossRank::Archfoe), None),
    ),
    title(
        59,
        ("Boss Executioner", ""),
        "Unlocked all bosses.",
        false,
        Merit::Bosses(None, None),
    ),
    title(
        60,
        ("Boss Hunter", ""),
        "Unlocked 10 or more Bane bosses.",
        true,
        Merit::Bosses(Some(BossRank::Bane), Some(10)),
    ),
    title(
        61,
        ("Boss Obliterator", ""),
        "Unlocked 40 or more Nemesis bosses.",
        true,
        Merit::Bosses(Some(BossRank::Nemesis), Some(40)),
    ),
    title(
        62,
        ("Boss Slayer", ""),
        "Unlocked all Bane bosses.",
        false,
        Merit::Bosses(Some(BossRank::Bane), None),
    ),
    title(
        63,
        ("Boss Smiter", ""),
        "Unlocked 40 or more Archfoe bosses.",
        true,
        Merit::Bosses(Some(BossRank::Archfoe), Some(40)),
    ),
    title(
        64,
        ("Boss Veteran", ""),
        "Unlocked 40 or more Bane bosses.",
        true,
        Merit::Bosses(Some(BossRank::Bane), Some(40)),
    ),
    title(
        65,
        ("Creature of Habit (Grade 1)", ""),
        "Reward Streak of at least 7 days of consecutive logins.",
        true,
        Merit::Streak(7),
    ),
    title(
        66,
        ("Creature of Habit (Grade 2)", ""),
        "Reward Streak of at least 30 days of consecutive logins.",
        true,
        Merit::Streak(30),
    ),
    title(
        67,
        ("Creature of Habit (Grade 3)", ""),
        "Reward Streak of at least 90 days of consecutive logins.",
        true,
        Merit::Streak(90),
    ),
    title(
        68,
        ("Creature of Habit (Grade 4)", ""),
        "Reward Streak of at least 180 days of consecutive logins.",
        true,
        Merit::Streak(180),
    ),
    title(
        69,
        ("Creature of Habit (Grade 5)", ""),
        "Reward Streak of at least 365 days of consecutive logins.",
        true,
        Merit::Streak(365),
    ),
    title(
        70,
        ("Aspiring Huntsman", "Aspiring Huntswoman"),
        "Invested 160,000 tasks points.",
        true,
        Merit::Script,
    ),
    title(
        71,
        ("Competent Beastslayer", ""),
        "Invested 320,000 tasks points.",
        true,
        Merit::Script,
    ),
    title(
        72,
        ("Feared Bountyhunter", ""),
        "Invested 430,000 tasks points.",
        true,
        Merit::Script,
    ),
    title(
        73,
        ("Dedicated Entrepreneur", ""),
        "Explored 50% of all the map areas.",
        false,
        Merit::Script,
    ),
    title(
        74,
        ("Globetrotter", ""),
        "Explored all map areas.",
        false,
        Merit::Script,
    ),
    title(
        75,
        ("Guild Leader", ""),
        "Leading a Guild.",
        false,
        Merit::LeadsGuild,
    ),
    title(
        76,
        ("Proconsul of Iksupan", ""),
        "Only a true devotee to the cause of the ancient Iks and their lost legacy may step up to the rank of proconsul.",
        true,
        Merit::Script,
    ),
    title(
        77,
        ("Admirer of the Crown", ""),
        "Adjust your crown and handle it.",
        true,
        Merit::Dressed([1457, 1456]),
    ),
    title(
        78,
        ("Big Spender", ""),
        "Unlocked the full Golden Outfit.",
        true,
        Merit::Dressed([1211, 1210]),
    ),
    title(
        79,
        ("Challenger of the Iks", ""),
        "Challenged Ahau, guardian of Iksupan, in traditional Iks warrior attire.",
        true,
        Merit::Script,
    ),
    title(
        80,
        ("Royal Bounacean Advisor", ""),
        "Called to the court of Bounac by Kesar the Younger himself.",
        true,
        Merit::Dressed([1437, 1436]),
    ),
    title(
        81,
        ("Aeternal", ""),
        "Awarded exclusively to stalwart heroes keeping the faith under all circumstances.",
        true,
        Merit::Script,
    ),
    title(
        82,
        ("Robinson Crusoe", ""),
        "Some discoveries are reserved to only the most experienced adventurers. Until the next frontier opens on the horizon.",
        true,
        Merit::Script,
    ),
    title(
        83,
        ("Chompmeister", ""),
        "Awarded only to true connoisseurs undertaking even the most exotic culinary escapades.",
        true,
        Merit::Script,
    ),
    title(
        84,
        ("Bringer of Rain", ""),
        "Forging through battle after battle like a true gladiator.",
        true,
        Merit::Script,
    ),
    title(
        85,
        ("Beastly", ""),
        "Reached 2000 charm points. Quite beastly!",
        true,
        Merit::CharmPoints(2_000),
    ),
    title(
        86,
        ("Midnight Hunter", ""),
        "When the hunter becomes the hunted, perseverance decides the game.",
        true,
        Merit::Kills(698, 25),
    ),
    title(
        87,
        ("Ratinator", ""),
        "Killing some snarky cave rats is helpful, killing over ten thousand of them is a statement.",
        true,
        Merit::Kills(56, 10_000),
    ),
    title(
        88,
        ("Doomsday Nemesis", ""),
        "Awarded for great help in the battle against Gaz'haragoth.",
        true,
        Merit::Kills(1003, 1),
    ),
    title(
        89,
        ("Hero of Bounac", ""),
        "You prevailed during the battle of Bounac and broke the siege that held Bounac's people in its firm grasp.",
        true,
        Merit::Kills(1957, 1),
    ),
    title(
        90,
        ("King of Demon", "Queen of Demon"),
        "Defeat Morshabaal 5 times.",
        true,
        Merit::Kills(2118, 5),
    ),
    title(
        91,
        ("Planegazer", ""),
        "Followed the trail of the Planestrider to the end.",
        true,
        Merit::Script,
    ),
    title(
        92,
        ("Time Traveller", ""),
        "Anywhere in time or space.",
        true,
        Merit::Script,
    ),
    title(
        93,
        ("Truly Boss", ""),
        "Reach 15,000 boss points.",
        true,
        Merit::BossPoints(15_000),
    ),
    title(
        94,
        ("Lamp Breaker", ""),
        "Defeated Mimar Haffar.",
        true,
        Merit::Script,
    ),
    title(
        95,
        ("Djinn Dominator", ""),
        "Defeated Mimar Haffar on difficulty 20 or higher.",
        true,
        Merit::Script,
    ),
    title(
        96,
        ("Pit Fighter", ""),
        "Defeated Maior Domus.",
        true,
        Merit::Script,
    ),
    title(
        97,
        ("Armor Breaker", ""),
        "Defeated Maior Domus on difficulty 20 or higher.",
        true,
        Merit::Script,
    ),
    title(
        98,
        ("Light Reaver", ""),
        "Defeated Phosphorus.",
        true,
        Merit::Script,
    ),
    title(
        99,
        ("Eclipse Bringer", ""),
        "Defeated Phosphorus on difficulty 20 or higher.",
        true,
        Merit::Script,
    ),
];

impl World {
    /// Lets scripts say which achievements there are.
    pub fn add_achievement(&mut self, achievement: Achievement) {
        self.achievements.insert(achievement.id, achievement);
    }

    /// The first of each ranking, which gives titles.
    pub fn set_champions(&mut self, champions: Vec<(Ranking, u32)>) {
        self.champions = champions;
    }

    /// The achievements of a player, with the unix time of each.
    #[must_use]
    pub fn achievements_of(&self, id: CreatureId) -> Vec<(&Achievement, u32)> {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return Vec::new();
        };
        let owned = self.achievements.values().filter_map(|achievement| {
            let name = format!("achievements.unlocked.{}", achievement.name);
            let at = match player.data.get(&name)? {
                Data::Whole(at) => u32::try_from(*at).unwrap_or(0),
                _ => 0,
            };
            Some((achievement, at))
        });
        owned.collect()
    }

    /// Counts one more of the times something has to be done for an
    /// achievement, which comes with the last one.
    pub(crate) fn strive(&mut self, id: CreatureId, achievement: u16, times: i64) {
        let Some(known) = self.achievements.get(&achievement) else {
            return;
        };
        // Under the name scripts keep it.
        let name = format!("achievements.{}-progress", known.name);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let done = match player.data.get(&name) {
            Some(&Data::Whole(done)) => done.saturating_add(1),
            _ => 1,
        };
        player.data.set(&name, Some(Data::Whole(done.min(times))));
        if done >= times {
            self.achieve(id, achievement);
        }
    }

    /// Gives an achievement to a player who does not have it yet.
    pub(crate) fn achieve(&mut self, id: CreatureId, achievement: u16) {
        let Some(achievement) = self.achievements.get(&achievement) else {
            return;
        };
        let name = format!("achievements.unlocked.{}", achievement.name);
        let text = format!(
            "Congratulations! You earned the achievement \"{}\".",
            achievement.name
        );
        let points = i64::from(self.achievement_points(id)) + i64::from(achievement.points);
        let at = i64::try_from(self.unix_time()).unwrap_or(i64::MAX);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        if player.data.get(&name).is_some() || !player.data.set(&name, Some(Data::Whole(at))) {
            return;
        }
        player
            .data
            .set("achievements.points", Some(Data::Whole(points)));
        self.tell(id, MessageKind::Event, &text);
    }

    #[must_use]
    pub fn achievement_points(&self, id: CreatureId) -> u16 {
        let player = self.creature(id).and_then(Creature::player);
        match player.and_then(|player| player.data.get("achievements.points")) {
            Some(Data::Whole(points)) => u16::try_from(*points).unwrap_or(0),
            _ => 0,
        }
    }

    fn deserves(&self, id: CreatureId, player: &Player, merit: Merit) -> bool {
        match merit {
            Merit::Gold(amount) => player.bank >= amount,
            Merit::Mounts(amount) => {
                let mounts = self.mounts_of(id).into_iter();
                mounts
                    .filter(|(_, offer)| *offer == crate::Offer::Owned)
                    .count()
                    >= amount
            }
            Merit::Outfits(amount) => {
                let outfits = self.outfits_of(id).into_iter();
                outfits
                    .filter(|(_, _, offer)| *offer == crate::Offer::Owned)
                    .count()
                    >= amount
            }
            Merit::Level(level) => player.level >= level,
            Merit::First(ranking) => self.champions.contains(&(ranking, player.character)),
            Merit::Beasts(class) => {
                let wanted = |name: &str| class.is_none_or(|class| class == name);
                let mut beasts = self.beasts().filter(|(it, _)| wanted(&it.class)).peekable();
                beasts.peek().is_some()
                    && beasts.all(|(beast, _)| beast.stage(player.hunts.kills(beast.race)) == 4)
            }
            Merit::Bosses(rank, amount) => {
                let bosses = self
                    .bosses()
                    .filter(|it| rank.is_none_or(|rank| it.rank == rank));
                let (mut all, mut met) = (0, 0);
                for boss in bosses {
                    all += 1;
                    met += usize::from(boss.rank.stage(player.hunts.kills(boss.race)) > 0);
                }
                all > 0 && met >= amount.unwrap_or(all)
            }
            Merit::Streak(days) => {
                let streak = player.data.get("daily-reward.streak");
                matches!(streak, Some(Data::Whole(streak)) if *streak >= days)
            }
            Merit::LeadsGuild => self.guild_rank(id).is_some_and(|rank| rank.level == 3),
            Merit::Dressed(looks) => looks.into_iter().any(|look| self.has_outfit(id, look, 3)),
            Merit::Kills(race, amount) => player.hunts.kills(race) >= amount,
            Merit::CharmPoints(points) => player.hunts.charm_points().earned >= points,
            Merit::BossPoints(points) => self.boss_points(id) >= points,
            Merit::Script => false,
        }
    }

    fn has_title(&self, id: CreatureId, title: &Title) -> bool {
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return false;
        };
        let kept = || player.data.get(&format!("{UNLOCKED}{}", title.name));
        // One that can be lost only counts while it is deserved, unless a
        // script gave it.
        let kept = || match title.merit {
            Merit::Script => kept().is_some(),
            _ => title.permanent && kept().is_some(),
        };
        self.deserves(id, player, title.merit) || kept()
    }

    /// Every title, with whether a player has it. The ones that are kept for
    /// good are noted.
    pub fn titles_of(&mut self, id: CreatureId) -> Vec<(&'static Title, bool)> {
        let own = TITLES
            .iter()
            .map(|title| (title, self.has_title(id, title)));
        let own: Vec<_> = own.collect();
        let unix = i64::try_from(self.unix_time()).unwrap_or(0);
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            for (title, _) in own.iter().filter(|(title, has)| *has && title.permanent) {
                let name = format!("{UNLOCKED}{}", title.name);
                if player.data.get(&name).is_none() {
                    player.data.set(&name, Some(Data::Whole(unix)));
                }
            }
        }
        own
    }

    /// Gives a title for good. False if there is no such title, or if it only
    /// lasts while it is deserved and it is not.
    pub fn give_title(&mut self, id: CreatureId, number: u8) -> bool {
        let Some(title) = TITLES.iter().find(|title| title.id == number) else {
            return false;
        };
        if !title.permanent && !matches!(title.merit, Merit::Script) {
            return self.has_title(id, title);
        }
        let unix = i64::try_from(self.unix_time()).unwrap_or(0);
        let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) else {
            return false;
        };
        let name = format!("{UNLOCKED}{}", title.name);
        if player.data.get(&name).is_none() {
            player.data.set(&name, Some(Data::Whole(unix)));
            let feat = crate::Feat::Title(title.name_for(player.is_male));
            self.celebrate_feat(id, feat);
        }
        true
    }

    /// The title a player shows, while it has it.
    #[must_use]
    pub fn title_of(&self, id: CreatureId) -> Option<&'static Title> {
        let player = self.creature(id)?.player()?;
        let Some(Data::Whole(number)) = player.data.get(CURRENT) else {
            return None;
        };
        let title = TITLES.iter().find(|title| i64::from(title.id) == *number)?;
        self.has_title(id, title).then_some(title)
    }

    /// Shows a title, or none with zero.
    ///
    /// # Errors
    /// Fails for one the player does not have.
    pub fn show_title(&mut self, id: CreatureId, number: u8) -> Result<(), Refusal> {
        let title = TITLES.iter().find(|title| title.id == number);
        if number != 0 && !title.is_some_and(|title| self.has_title(id, title)) {
            return Err(Refusal::NotPossible);
        }
        let player = self.creatures.get_mut(id).and_then(Creature::player_mut);
        let player = player.ok_or(Refusal::NotPossible)?;
        let value = (number != 0).then(|| Data::Whole(number.into()));
        player.data.set(CURRENT, value);
        self.emit(GameEvent::TitleChanged { id });
        Ok(())
    }

    /// What a player has of a ranking. Staff does not compete.
    #[must_use]
    pub fn boss_score(&self, id: CreatureId) -> u32 {
        let player = self.creature(id).and_then(Creature::player);
        let competes = player.is_some_and(|player| player.rank < STAFF);
        if competes { self.boss_points(id) } else { 0 }
    }

    /// Remembers a death by whoever gave the last blow and who hurt the most.
    pub(crate) fn note_fall(
        &mut self,
        id: CreatureId,
        killer: Option<CreatureId>,
        worst: Option<CreatureId>,
    ) {
        let killer = killer.and_then(|who| self.named(who));
        let worst = worst.and_then(|who| self.named(who));
        let by = match (killer, worst) {
            (Some(killer), Some(worst)) if killer.described != worst.described => {
                format!("{} and by {}", killer.described, worst.described)
            }
            (Some(one), _) | (None, Some(one)) => one.described.to_string(),
            (None, None) => String::new(),
        };
        let at = self.unix_time();
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            let level = player.level;
            player.chronicle.note_fall(Fall {
                at,
                level,
                by: by.into(),
            });
        }
    }

    /// Everything a player has, by where it is.
    #[must_use]
    pub fn riches(&self, id: CreatureId) -> Belongings {
        let mut own = Belongings {
            stash: self
                .stash(id)
                .map(|(type_id, amount)| (type_id, 0, amount))
                .collect(),
            ..Belongings::default()
        };
        let body = self.body(id).into_iter().flatten().zip(0_u8..);
        let mut held = BTreeMap::new();
        for (item, place) in body {
            let Some(item) = item else { continue };
            // What the store sold is a list of its own.
            if place == slot::STORE_INBOX {
                own.store = self.amounts(item.contents.into_iter(), BTreeMap::new());
                continue;
            }
            self.count_item(item, &mut held);
            for container in item
                .contents
                .map(|id| self.items.tree(id))
                .into_iter()
                .flatten()
            {
                self.count_inside(container, &mut held);
            }
        }
        own.carried = listed(held);
        let of = |wanted: fn(u8) -> bool| {
            let kept = self.kept(id).filter(move |&(number, _)| wanted(number));
            self.amounts(kept.map(|(_, kept)| kept), BTreeMap::new())
        };
        own.inbox = of(|number| number == ItemPlace::INBOX);
        own.depot = of(|number| number != ItemPlace::INBOX && number != ItemPlace::REWARDS);
        own
    }

    fn count_item(&self, item: &crate::Item, held: &mut BTreeMap<(u16, u8), u32>) {
        let units = held
            .entry((item.type_id, Self::tier_of_item(item)))
            .or_default();
        *units = units.saturating_add(self.pieces_of(item));
    }

    fn count_inside(&self, container: ContainerId, held: &mut BTreeMap<(u16, u8), u32>) {
        for item in self
            .container(container)
            .into_iter()
            .flat_map(|it| &it.items)
        {
            self.count_item(item, held);
        }
    }

    /// What is in containers, at any depth.
    pub(crate) fn amounts(
        &self,
        containers: impl Iterator<Item = ContainerId>,
        mut held: BTreeMap<(u16, u8), u32>,
    ) -> Amounts {
        for container in containers.flat_map(|id| self.items.tree(id)) {
            self.count_inside(container, &mut held);
        }
        listed(held)
    }
}

fn listed(held: BTreeMap<(u16, u8), u32>) -> Amounts {
    held.into_iter()
        .map(|((type_id, tier), units)| (type_id, tier, units))
        .collect()
}

/// Types with their tier and how many there are.
pub type Amounts = Vec<(u16, u8, u32)>;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Belongings {
    pub carried: Amounts,
    pub store: Amounts,
    pub stash: Amounts,
    pub depot: Amounts,
    pub inbox: Amounts,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn titles_have_one_number_and_name_each() {
        let numbers: std::collections::BTreeSet<_> = TITLES.iter().map(|it| it.id).collect();
        let names: std::collections::BTreeSet<_> = TITLES.iter().map(|it| it.name).collect();
        assert_eq!(numbers.len(), TITLES.len());
        assert_eq!(names.len(), TITLES.len());
        assert!(!numbers.contains(&0), "zero is for none");
    }

    #[test]
    fn old_deaths_are_forgotten() {
        let mut chronicle = Chronicle::default();
        let fall = |day: u64| Fall {
            at: day * DAY,
            ..Fall::default()
        };
        chronicle.note_fall(fall(1));
        chronicle.note_fall(fall(20));
        chronicle.note_fall(fall(40));
        assert_eq!(chronicle.falls, [fall(20), fall(40)]);
        for _ in 0..MOST_KEPT + 5 {
            chronicle.note_fall(fall(41));
        }
        assert_eq!(chronicle.falls.len(), MOST_KEPT);
    }
}
