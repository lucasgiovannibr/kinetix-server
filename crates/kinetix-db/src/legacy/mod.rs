// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Brings a character over from the tables of the Canary server, which the
//! website still uses. They are only read.

mod chronicle;
mod data;
mod friends;
mod guilds;
mod hirelings;
mod houses;
mod hunts;
mod market;
mod proficiency;
mod wardrobe;
mod wheel;

use std::collections::{HashMap, VecDeque};

use kinetix_core::{
    Attribute, Attributes, Direction, ItemPlace, Outfit, Position, Stand, StoredItem,
};
use sqlx::{MySqlPool, Row, mysql::MySqlRow};
use thiserror::Error;
use tracing::warn;

use crate::{Character, Database, Progress, Skill, character::number};

pub use data::of_world as world_data;
pub use friends::read as friends;
pub use guilds::bring_over as bring_guilds_over;
pub use houses::read as houses;
pub use market::read as market;

/// Why a character could not be brought over. Nothing is ever left behind
/// quietly: a character with something unknown stays where it is.
#[derive(Debug, Error)]
pub enum ImportError {
    #[error("the character is not in the old database")]
    Missing,
    #[error("item {0} is inside something that does not exist")]
    Orphan(i64),
    #[error("item {item} has data of an unknown kind ({tag})")]
    UnknownAttribute { item: i64, tag: u8 },
    #[error("item {0} has damaged data")]
    DamagedAttributes(i64),
    #[error("house {0} has a damaged tile ({1})")]
    DamagedHouse(u32, String),
    #[error("the value {0:?} is damaged")]
    DamagedData(String),
    #[error(transparent)]
    Database(#[from] sqlx::Error),
}

/// Tables that are not brought over yet, because nothing here uses them.
const LEFT_BEHIND: [&str; 3] = ["player_taskhunt", "forge_history", "daily_reward_history"];

/// Tells what stays in the old database, so that nobody finds it out later.
pub async fn tell_left_behind(old: &MySqlPool) -> Result<(), sqlx::Error> {
    for table in LEFT_BEHIND {
        let known: i64 = sqlx::query_scalar(
            "SELECT COUNT(*) FROM information_schema.tables \
             WHERE table_schema = DATABASE() AND table_name = ?",
        )
        .bind(table)
        .fetch_one(old)
        .await?;
        if known == 0 {
            continue;
        }
        let query = format!("SELECT COUNT(*) FROM {table}");
        let rows: i64 = sqlx::query_scalar(sqlx::AssertSqlSafe(query))
            .fetch_one(old)
            .await?;
        if rows > 0 {
            warn!("{rows} rows of {table} stay in the old database: nothing here uses them yet");
        }
    }
    Ok(())
}

/// Reads a character. `next_id` gives a new number to each item. Without the
/// tables of the old game, it is one that never played.
pub async fn read(
    database: &Database,
    id: u32,
    mut next_id: impl FnMut() -> u64,
) -> Result<Character, ImportError> {
    let old = &database.website;
    let row = sqlx::query(
        "SELECT id, account_id, name, sex, vocation, experience, health, mana, soul, \
         looktype, lookhead, lookbody, looklegs, lookfeet, lookaddons, \
         posx, posy, posz, town_id, stamina, offlinetraining_time, maglevel, manaspent, \
         skill_fist, skill_fist_tries, skill_club, skill_club_tries, \
         skill_sword, skill_sword_tries, skill_axe, skill_axe_tries, \
         skill_dist, skill_dist_tries, skill_shielding, skill_shielding_tries, \
         skill_fishing, skill_fishing_tries, lastlogin, lastlogout, skull, skulltime, \
         blessings1, blessings2, blessings3, blessings4, blessings5, blessings6, blessings7, \
         blessings8, balance, group_id, COALESCE(quickloot_fallback, 0) AS quickloot_fallback FROM players WHERE id = ?",
    )
    .bind(id)
    .fetch_optional(old)
    .await?
    .ok_or(ImportError::Missing)?;
    let mut character = character_from(&row)?;
    let (dust, limit) = hunts::read_dust(old, id).await?;
    character.progress.dust = dust;
    character.progress.dust_limit = limit;
    if !database.has_old_game {
        return Ok(character);
    }
    // The old server counts a month of them, by the second.
    character.progress.kills = sqlx::query("SELECT time FROM player_kills WHERE player_id = ?")
        .bind(id)
        .fetch_all(old)
        .await?
        .iter()
        .map(|row| number(row, "time").map(|at| (at, 100)))
        .collect::<Result<_, _>>()?;

    // The numbers of the old items are only their own inside each table.
    for (table, outermost) in [
        ("player_items", ItemPlace::Body as fn(u8) -> _),
        ("player_depotitems", in_depot),
        ("player_inboxitems", |_| ItemPlace::Kept(ItemPlace::INBOX)),
        ("player_rewards", |_| ItemPlace::Kept(ItemPlace::REWARDS)),
    ] {
        let query = format!(
            "SELECT pid, sid, itemtype, count, attributes FROM {table} \
             WHERE player_id = ? ORDER BY sid"
        );
        let rows = sqlx::query(sqlx::AssertSqlSafe(query))
            .bind(id)
            .fetch_all(old)
            .await?;
        let ids = rows
            .iter()
            .map(|row| Ok((number(row, "sid")?, next_id())))
            .collect::<Result<HashMap<i64, u64>, sqlx::Error>>()?;
        let items = rows.iter().map(|row| item_from(row, &ids, outermost));
        let items = items.collect::<Result<Vec<_>, _>>()?;
        if let Some(lost) = unreachable_item(&items) {
            let old = ids.iter().find(|&(_, &new)| new == lost);
            return Err(ImportError::Orphan(old.map_or(0, |(&old, _)| old)));
        }
        character.items.extend(items);
    }
    hirelings::take(&mut character, old, id, &mut next_id).await?;
    character.progress.stash =
        sqlx::query("SELECT item_id, item_count FROM player_stash WHERE player_id = ?")
            .bind(id)
            .fetch_all(old)
            .await?
            .iter()
            .map(|row| Ok((number(row, "item_id")?, number(row, "item_count")?)))
            .collect::<Result<_, sqlx::Error>>()?;
    character.progress.stash.sort_unstable();
    character.progress.chronicle = chronicle::read(old, id, &character.name).await?;
    character.data = data::of_character(old, id).await?;
    wardrobe::take(&mut character);
    hunts::take_kills(&mut character);
    hunts::take_wardens(&mut character);
    hunts::take_charms(&mut character, old, id).await?;
    hunts::take_masteries(&mut character, old, id).await?;
    hunts::take_preys(&mut character, old, id).await?;
    wheel::take(&mut character, old, id).await?;
    proficiency::take(&mut character);
    Ok(character)
}

/// Looks for a character that was not deleted.
pub async fn find(old: &MySqlPool, name: &str) -> Result<Option<u32>, sqlx::Error> {
    let row = sqlx::query("SELECT id FROM players WHERE name = ? AND deletion = 0")
        .bind(name)
        .fetch_optional(old)
        .await?;
    row.map(|row| number(&row, "id")).transpose()
}

/// The old server had boxes with other numbers too, all shown as the last one.
fn in_depot(number: u8) -> ItemPlace {
    let number = Some(number).filter(|number| (1..=ItemPlace::BOXES).contains(number));
    ItemPlace::Kept(number.unwrap_or(ItemPlace::BOXES))
}

/// An item inside of something that does not exist, if there is one.
pub fn unreachable_item(items: &[StoredItem]) -> Option<u64> {
    let mut inside: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut left: HashMap<u64, ()> = HashMap::with_capacity(items.len());
    let mut found = VecDeque::new();
    for item in items {
        left.insert(item.id, ());
        match item.place {
            ItemPlace::Body(_) | ItemPlace::Kept(_) | ItemPlace::Tile(_) => {
                found.push_back(item.id)
            }
            ItemPlace::Inside(container) => inside.entry(container).or_default().push(item.id),
        }
    }
    while let Some(id) = found.pop_front() {
        left.remove(&id);
        found.extend(inside.remove(&id).unwrap_or_default());
    }
    left.into_keys().next()
}

/// Red. The lighter ones end with the fight.
const LASTING_SKULL: u8 = 4;
/// The lowest group that does not compete with players.
const FIRST_STAFF: i64 = 4;

fn character_from(row: &MySqlRow) -> Result<Character, sqlx::Error> {
    let skill = |level, tries| {
        Ok::<_, sqlx::Error>(Skill {
            level: number(row, level)?,
            tries: number(row, tries)?,
        })
    };
    let blessing = |column| {
        // Some tables let it be negative.
        let amount: i64 = number(row, column)?;
        Ok::<_, sqlx::Error>(u8::try_from(amount.max(0)).unwrap_or(u8::MAX))
    };
    let skull: u8 = number(row, "skull")?;
    let skull_ends: i64 = number(row, "skulltime")?;
    let progress = Progress {
        loot_to_backpack: number::<i64>(row, "quickloot_fallback")? != 0,
        is_staff: number::<i64>(row, "group_id")? >= FIRST_STAFF,
        sex: number(row, "sex")?,
        vocation: number(row, "vocation")?,
        town: number(row, "town_id")?,
        experience: number(row, "experience")?,
        health: number(row, "health")?,
        mana: number(row, "mana")?,
        soul: number(row, "soul")?,
        stamina_minutes: number(row, "stamina")?,
        offline_training_seconds: number(row, "offlinetraining_time")?,
        position: Position::new(
            number(row, "posx")?,
            number(row, "posy")?,
            number(row, "posz")?,
        ),
        outfit: Outfit {
            look: number(row, "looktype")?,
            colors: [
                number(row, "lookhead")?,
                number(row, "lookbody")?,
                number(row, "looklegs")?,
                number(row, "lookfeet")?,
            ],
            addons: number(row, "lookaddons")?,
            ..Outfit::default()
        },
        magic: skill("maglevel", "manaspent")?,
        skills: [
            skill("skill_fist", "skill_fist_tries")?,
            skill("skill_club", "skill_club_tries")?,
            skill("skill_sword", "skill_sword_tries")?,
            skill("skill_axe", "skill_axe_tries")?,
            skill("skill_dist", "skill_dist_tries")?,
            skill("skill_shielding", "skill_shielding_tries")?,
            skill("skill_fishing", "skill_fishing_tries")?,
        ],
        bank: number(row, "balance")?,
        blessings: [
            blessing("blessings1")?,
            blessing("blessings2")?,
            blessing("blessings3")?,
            blessing("blessings4")?,
            blessing("blessings5")?,
            blessing("blessings6")?,
            blessing("blessings7")?,
            blessing("blessings8")?,
        ],
        skull: u64::try_from(skull_ends)
            .ok()
            .filter(|&ends| skull >= LASTING_SKULL && ends > 0)
            .map(|ends| (skull, ends)),
        ..Progress::default()
    };
    Ok(Character {
        id: number(row, "id")?,
        account: number(row, "account_id")?,
        name: row.try_get("name")?,
        premium_until: 0,
        rank: 1,
        last_login: number(row, "lastlogin")?,
        last_logout: number(row, "lastlogout")?,
        progress,
        items: Vec::new(),
        guild: None,
        homecoming: None,
        facts: crate::AccountFacts::default(),
        circle: crate::Circle::default(),
        data: Vec::new(),
    })
}

fn item_from(
    row: &MySqlRow,
    ids: &HashMap<i64, u64>,
    outermost: fn(u8) -> ItemPlace,
) -> Result<StoredItem, ImportError> {
    /// Smaller parents are slots or boxes; larger ones, the number of an item.
    const FIRST_ITEM: i64 = 100;
    let old: i64 = number(row, "sid")?;
    let parent: i64 = number(row, "pid")?;
    let place = match u8::try_from(parent) {
        Ok(slot) if parent < FIRST_ITEM => outermost(slot),
        _ => ItemPlace::Inside(*ids.get(&parent).ok_or(ImportError::Orphan(old))?),
    };
    let blob: Vec<u8> = row.try_get("attributes")?;
    let (count, attributes) = attributes_from(&blob).map_err(|damage| match damage {
        Damage::Unknown(tag) => ImportError::UnknownAttribute { item: old, tag },
        Damage::Malformed => ImportError::DamagedAttributes(old),
    })?;
    Ok(StoredItem {
        id: *ids.get(&old).ok_or(ImportError::Orphan(old))?,
        place,
        type_id: number(row, "itemtype")?,
        // The blob is what Canary trusts when both are there.
        count: match count {
            Some(count) => count,
            None => number(row, "count")?,
        },
        attributes: (!attributes.is_empty()).then(|| Box::new(attributes)),
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Damage {
    Unknown(u8),
    Malformed,
}

/// Reads the attributes of an old item: a sequence of tagged values. The
/// count comes apart, because it has a column of its own.
fn attributes_from(blob: &[u8]) -> Result<(Option<u16>, Attributes), Damage> {
    match attributes_before(&mut Blob(blob))? {
        (count, attributes, None) => Ok((count, attributes)),
        // Only on the floor of a house are contents written along.
        (_, _, Some(_)) => Err(Damage::Unknown(CONTENTS)),
    }
}

/// Followed by how many items are inside, and by each of them.
const CONTENTS: u8 = 23;

/// Reads attributes until they end or, telling how many, until the contents.
fn attributes_before(
    blob: &mut Blob<'_>,
) -> Result<(Option<u16>, Attributes, Option<u32>), Damage> {
    let mut count = None;
    let mut contents = None;
    let mut attributes = Attributes::default();
    while let Ok([tag]) = blob.take() {
        let (name, value) = match tag {
            0 => break,
            12 | 15 => {
                count = Some(u16::from(u8::from_le_bytes(blob.take()?)));
                continue;
            }
            22 => {
                count = Some(u16::from_le_bytes(blob.take()?));
                continue;
            }
            CONTENTS => {
                contents = Some(u32::from_le_bytes(blob.take()?));
                break;
            }
            37 | 41 => {
                blob.custom(&mut attributes)?;
                continue;
            }
            1 => ("store_time", blob.i64()?),
            4 => (Attributes::ACTION_ID, blob.u16()?),
            5 => ("unique_id", blob.u16()?),
            6 => (Attributes::TEXT, blob.text()?),
            7 => ("description", blob.text()?),
            10 => ("depot_id", blob.u16()?),
            14 => ("house_door", blob.u8()?),
            16 => (Attributes::DURATION, blob.i32()?),
            17 => ("decaying", blob.u8()?),
            18 => ("written_at", blob.i64()?),
            19 => ("written_by", blob.text()?),
            20 => (Attributes::SLEEPER, blob.u32()?),
            21 => (Attributes::SLEEPING_SINCE, blob.u32()?),
            24 => ("name", blob.text()?),
            25 => ("article", blob.text()?),
            26 => ("plural", blob.text()?),
            27 => ("weight", blob.u32()?),
            28 => ("attack", blob.i32()?),
            29 => ("defense", blob.i32()?),
            30 => ("extra_defense", blob.i32()?),
            31 => ("armor", blob.i32()?),
            32 => (
                "hit_chance",
                Attribute::Number(i8::from_le_bytes(blob.take()?).into()),
            ),
            33 => ("shoot_range", blob.u8()?),
            34 => ("special", blob.text()?),
            35 => ("imbuement_slots", blob.i32()?),
            36 => ("open_window", blob.u8()?),
            38 => ("loot_categories", blob.u32()?),
            39 => ("amount", blob.u16()?),
            40 => (Attributes::TIER, blob.u8()?),
            42 => ("store_category", blob.text()?),
            43 => ("owner", blob.u32()?),
            44 => ("obtain_categories", blob.u32()?),
            45 => ("mantra", blob.i32()?),
            unknown => return Err(Damage::Unknown(unknown)),
        };
        attributes.set(name, value);
    }
    Ok((count, attributes, contents))
}

struct Blob<'a>(&'a [u8]);

impl Blob<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Damage> {
        let (taken, rest) = self.0.split_first_chunk().ok_or(Damage::Malformed)?;
        self.0 = rest;
        Ok(*taken)
    }

    fn u8(&mut self) -> Result<Attribute, Damage> {
        self.take()
            .map(|bytes| Attribute::Number(u8::from_le_bytes(bytes).into()))
    }

    fn u16(&mut self) -> Result<Attribute, Damage> {
        self.take()
            .map(|bytes| Attribute::Number(u16::from_le_bytes(bytes).into()))
    }

    fn u32(&mut self) -> Result<Attribute, Damage> {
        self.take()
            .map(|bytes| Attribute::Number(u32::from_le_bytes(bytes).into()))
    }

    fn i32(&mut self) -> Result<Attribute, Damage> {
        self.take()
            .map(|bytes| Attribute::Number(i32::from_le_bytes(bytes).into()))
    }

    fn i64(&mut self) -> Result<Attribute, Damage> {
        self.take()
            .map(|bytes| Attribute::Number(i64::from_le_bytes(bytes)))
    }

    /// The old server stores the bytes the client sent, which are Latin-1.
    fn string(&mut self) -> Result<String, Damage> {
        let length = usize::from(u16::from_le_bytes(self.take()?));
        let (text, rest) = self.0.split_at_checked(length).ok_or(Damage::Malformed)?;
        self.0 = rest;
        Ok(text.iter().copied().map(char::from).collect())
    }

    fn text(&mut self) -> Result<Attribute, Damage> {
        self.string().map(|text| Attribute::Text(text.into()))
    }

    /// Values scripts attached under names of their own.
    fn custom(&mut self, attributes: &mut Attributes) -> Result<(), Damage> {
        for _ in 0..u64::from_le_bytes(self.take()?) {
            let name = self.string()?;
            let value = match self.take()? {
                [1] => self.text()?,
                [2] => self.i64()?,
                [3] => {
                    let real = f64::from_le_bytes(self.take()?);
                    if !real.is_finite() {
                        return Err(Damage::Malformed);
                    }
                    Attribute::Real(real)
                }
                [4] => Attribute::Flag(self.take::<1>()? != [0]),
                _ => return Err(Damage::Malformed),
            };
            // Imbuements are among them: the number in one byte, then the time.
            let place = match &*name {
                "500" => Some(0),
                "501" => Some(1),
                "502" => Some(2),
                _ => None,
            };
            let imbuement = place.and_then(|it: usize| Attributes::IMBUEMENTS.get(it));
            match (imbuement, &value) {
                (Some(&place), &Attribute::Number(packed)) => {
                    let number = u16::from(packed.to_le_bytes()[0]);
                    if let Ok(seconds) = u32::try_from(packed >> 8)
                        && number > 0
                        && seconds > 0
                    {
                        let packed = Attributes::pack_imbuement(number, seconds);
                        attributes.set(place, Attribute::Number(packed));
                    }
                }
                _ => attributes.set(format!("custom.{name}"), value),
            }
        }
        bring_podium(attributes);
        Ok(())
    }
}

/// Turns what the old server kept on a podium into what this one does.
fn bring_podium(attributes: &mut Attributes) {
    // Every podium that ever showed something has this one.
    if attributes.number("custom.PodiumVisible").is_none() {
        return;
    }
    let mut take = |name: &str| {
        let name = format!("custom.{name}");
        let value = attributes.number(&name).unwrap_or(0);
        attributes.remove(&name);
        value
    };
    let small = |value: i64| u8::try_from(value).unwrap_or(0);
    let wide = |value: i64| u16::try_from(value).unwrap_or(0);
    let mut colors = |start: &str| {
        ["Head", "Body", "Legs", "Feet"].map(|part| small(take(&format!("{start}{part}"))))
    };
    let (own, mount) = (colors("Look"), colors("LookMount"));
    let mut outfit = Outfit {
        look: wide(take("LookType")),
        item: wide(take("LookTypeEx")),
        colors: own,
        addons: small(take("LookAddons")),
        mount: wide(take("LookMount")),
        mount_colors: mount,
    };
    if outfit.look != 0 {
        outfit.item = 0;
    }
    let stand = Stand {
        outfit,
        race: wide(take("PodiumMonsterRaceId")),
        direction: match take("LookDirection") {
            0 => Direction::North,
            1 => Direction::East,
            3 => Direction::West,
            _ => Direction::South,
        },
        shown: take("PodiumVisible") != 0,
    };
    for spare in ["MonsterVisible", "PastLookType", "PastLookMount"] {
        take(spare);
    }
    // It said there what it shows.
    attributes.remove("name");
    stand.write(attributes);
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn reads_attributes_saved_by_canary() {
        // A main backpack that was open in the first window.
        let blob = [0x24, 1, 0x26, 0, 0, 0, 0x80, 0x2C, 0, 0, 0, 0x80];
        let (count, attributes) = attributes_from(&blob).unwrap();
        assert_eq!(count, None);
        assert_eq!(attributes.number("open_window"), Some(1));
        assert_eq!(attributes.number("loot_categories"), Some(0x8000_0000));
        assert_eq!(attributes.number("obtain_categories"), Some(0x8000_0000));

        // A podium with an outfit on it, hidden and facing east.
        let mut blob = vec![0x29, 4, 0, 0, 0, 0, 0, 0, 0];
        for (name, value) in [
            ("LookType", 128_i64),
            ("LookHead", 9),
            ("LookDirection", 1),
            ("PodiumVisible", 0),
        ] {
            blob.extend([u8::try_from(name.len()).unwrap(), 0]);
            blob.extend(name.bytes());
            blob.push(2);
            blob.extend(value.to_le_bytes());
        }
        let (_, attributes) = attributes_from(&blob).unwrap();
        let stand = Stand::read(&attributes).unwrap();
        assert_eq!(
            (stand.outfit.look, stand.outfit.colors),
            (128, [9, 0, 0, 0])
        );
        assert_eq!((stand.direction, stand.shown), (Direction::East, false));
        assert!(
            attributes
                .iter()
                .all(|(name, _)| !name.starts_with("custom"))
        );

        // 1755 charges, then 100 coins.
        assert_eq!(attributes_from(&[0x16, 0xDB, 0x06]).unwrap().0, Some(1755));
        let (count, attributes) = attributes_from(&[0x0F, 100]).unwrap();
        assert_eq!((count, attributes.is_empty()), (Some(100), true));

        let custom = [
            &[41, 1, 0, 0, 0, 0, 0, 0, 0, 1, 0, b'a', 2][..],
            &7_i64.to_le_bytes(),
            &[0x06, 1, 0, 0xE1],
        ]
        .concat();
        let (_, attributes) = attributes_from(&custom).unwrap();
        assert_eq!(attributes.number("custom.a"), Some(7));
        assert_eq!(attributes.get("text"), Some(&Attribute::Text("á".into())));

        let imbued = [
            &[41, 1, 0, 0, 0, 0, 0, 0, 0, 3, 0, b'5', b'0', b'1', 2][..],
            &(72_000_i64 << 8 | 12).to_le_bytes(),
        ]
        .concat();
        let (_, attributes) = attributes_from(&imbued).unwrap();
        assert_eq!(attributes.imbuement(0), None);
        assert_eq!(attributes.imbuement(1), Some((12, 72_000)));
    }

    #[test]
    fn what_is_not_understood_is_refused() {
        assert_eq!(attributes_from(&[0x0F]), Err(Damage::Malformed));
        assert_eq!(attributes_from(&[200, 1]), Err(Damage::Unknown(200)));
        assert_eq!(attributes_from(&[6, 9, 0, b'x']), Err(Damage::Malformed));
    }

    #[test]
    fn items_in_a_circle_are_found() {
        let item = |id, place| StoredItem {
            id,
            place,
            type_id: 1,
            count: 1,
            attributes: None,
        };
        let worn = item(1, ItemPlace::Body(3));
        let inner = item(2, ItemPlace::Inside(1));
        let fine = [inner, worn];
        assert_eq!(unreachable_item(&fine), None);
        let circle = [item(5, ItemPlace::Inside(6)), item(6, ItemPlace::Inside(5))];
        assert!(unreachable_item(&circle).is_some());
    }

    proptest! {
        #[test]
        fn damaged_data_never_panics(blob in proptest::collection::vec(any::<u8>(), 0..60)) {
            let _ = attributes_from(&blob);
        }
    }
}
