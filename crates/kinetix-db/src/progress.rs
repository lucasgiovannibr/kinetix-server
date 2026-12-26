// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What changes about a character while it plays, apart from items and data
//! of scripts.

use kinetix_core::{Outfit, Position};
use serde_json::Value;
use sqlx::{MySql, MySqlConnection, QueryBuilder, Row, mysql::MySqlRow};

use crate::character::number;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skill {
    pub level: u16,
    pub tries: u64,
}

/// Every value is in a valid range. What the rules of the game can work out,
/// such as the level, is not here.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Progress {
    /// 0 female, 1 male.
    pub sex: u8,
    pub vocation: u8,
    pub virtue: u8,
    pub town: u32,
    pub experience: u64,
    pub health: u32,
    pub mana: u32,
    pub soul: u8,
    pub stamina_minutes: u16,
    pub offline_training_seconds: u16,
    /// Where the character left the world; all zeros for a new one.
    pub position: Position,
    pub outfit: Outfit,
    pub magic: Skill,
    /// Fist, club, sword, axe, distance, shielding and fishing.
    pub skills: [Skill; 7],
    /// Gold in the bank.
    pub bank: u64,
    /// Units of each type in the supply stash.
    pub stash: Vec<(u16, u32)>,
    /// How many of each blessing.
    pub blessings: [u8; 8],
    /// The number of the skull and the unix time when it ends.
    pub skull: Option<(u8, u64)>,
    /// Unix times of unjustified kills, each with the part it answers for, in
    /// hundredths.
    pub kills: Vec<(u64, u8)>,
    /// The mount ridden last, by number, with its colors.
    pub mount: u16,
    pub mount_colors: [u8; 4],
    pub any_mount: bool,
    /// Look of the familiar.
    pub familiar: u16,
    /// Outfits owned, by look, each with its addons.
    pub outfits: Vec<(u16, u8)>,
    /// Mounts owned, by number.
    pub mounts: Vec<u16>,
    /// Familiars owned, by look.
    pub familiars: Vec<u16>,
    pub charm_points: u32,
    pub charm_echoes: u32,
    pub charm_expansion: bool,
    /// Whether all charms were given back before.
    pub charms_reset: bool,
    pub hunts: Vec<StoredHunt>,
    /// Charms with their tier and the race each works against.
    pub charms: Vec<(u8, u8, u16)>,
    pub prey_cards: u32,
    /// Whether the second and the third prey were bought.
    pub bought_preys: [bool; 2],
    /// In the order of their places.
    pub preys: Vec<StoredPrey>,
    /// Bosses in the places of the bosstiary and how often one was taken out.
    pub bosses: [u16; 2],
    pub boss_removals: u8,
    /// The same for every character of the account.
    pub friends: crate::StoredFriends,
    /// Who may find it with a spell.
    pub exiva: crate::StoredExiva,
    /// Whether loot without a place of its own goes to the backpack.
    pub loot_to_backpack: bool,
    /// Whether it is left out of rankings.
    pub is_staff: bool,
    /// Dust for the forge and the most of it there can be.
    pub dust: u16,
    pub dust_limit: u16,
    /// The latest last.
    pub forgings: Vec<StoredForging>,
    pub wheel: crate::StoredWheel,
    pub weapons: crate::StoredWeapons,
    /// What a perk may be changed for, already paid, in the order shown.
    pub perk_offers: Vec<crate::StoredOffer>,
    pub chronicle: crate::StoredChronicle,
    /// What only the game can work out for rankings, by the number of each.
    pub scores: Vec<(u8, u64)>,
    /// Containers chosen for loot: the category, the purpose and the item.
    pub containers: Vec<(u8, u8, u64)>,
    /// Conditions as the game writes them.
    pub conditions: Option<Value>,
    /// Spells, with the unix time when each can be cast again.
    pub spell_waits: Vec<(u16, u64)>,
}

/// What a character did with one race of monsters.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct StoredHunt {
    pub race: u16,
    pub kills: u32,
    pub tracked: bool,
    /// Its soul was defeated in the soulpit.
    pub mastered: bool,
    /// Helped to defeat an echo warden of it.
    pub warden: bool,
}

/// A monster hunted with a bonus.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StoredPrey {
    pub race: u16,
    /// The kind and its stars; no stars for no bonus.
    pub bonus: (u8, u8),
    pub seconds: u16,
    pub renewal: u8,
    pub any: bool,
    pub free_at: u64,
    pub choices: Vec<u16>,
}

/// Something done at the forge, with the numbers the game gives to each part.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, sqlx::FromRow)]
pub struct StoredForging {
    pub forged_at: u64,
    pub work: u8,
    pub first_type: u16,
    pub second_type: u16,
    pub tier: u8,
    pub worked: u8,
    pub luck: u8,
    pub cores: u8,
    pub dust: u16,
    pub gold: u64,
    pub made: u16,
}

pub const COLUMNS: &str = "sex, vocation, virtue, town_id, experience, health, mana, soul, \
    stamina_minutes, offline_training_seconds, x, y, z, look, look_head, look_body, look_legs, \
    look_feet, look_addons, mount, mount_head, mount_body, mount_legs, mount_feet, any_mount, \
    familiar, charm_points, charm_echoes, charm_expansion, charms_reset, \
    prey_cards, second_prey, third_prey, boss_one, boss_two, boss_removals, \
    loot_to_backpack, is_staff, dust, dust_limit, wheel_scrolls, wheel_began, gift_left";

/// Companions of each kind.
const MOUNT: u8 = 1;
const FAMILIAR: u8 = 2;

impl Progress {
    /// The part in the table of characters.
    pub(crate) fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        Ok(Self {
            sex: number(row, "sex")?,
            vocation: number(row, "vocation")?,
            virtue: number(row, "virtue")?,
            town: number(row, "town_id")?,
            experience: number(row, "experience")?,
            health: number(row, "health")?,
            mana: number(row, "mana")?,
            soul: number(row, "soul")?,
            stamina_minutes: number(row, "stamina_minutes")?,
            offline_training_seconds: number(row, "offline_training_seconds")?,
            position: Position::new(number(row, "x")?, number(row, "y")?, number(row, "z")?),
            outfit: Outfit {
                look: number(row, "look")?,
                colors: [
                    number(row, "look_head")?,
                    number(row, "look_body")?,
                    number(row, "look_legs")?,
                    number(row, "look_feet")?,
                ],
                addons: number(row, "look_addons")?,
                ..Outfit::default()
            },
            mount: number(row, "mount")?,
            mount_colors: [
                number(row, "mount_head")?,
                number(row, "mount_body")?,
                number(row, "mount_legs")?,
                number(row, "mount_feet")?,
            ],
            any_mount: number::<u8>(row, "any_mount")? != 0,
            familiar: number(row, "familiar")?,
            charm_points: number(row, "charm_points")?,
            charm_echoes: number(row, "charm_echoes")?,
            charm_expansion: number::<u8>(row, "charm_expansion")? != 0,
            charms_reset: number::<u8>(row, "charms_reset")? != 0,
            prey_cards: number(row, "prey_cards")?,
            bought_preys: [
                number::<u8>(row, "second_prey")? != 0,
                number::<u8>(row, "third_prey")? != 0,
            ],
            bosses: [number(row, "boss_one")?, number(row, "boss_two")?],
            boss_removals: number(row, "boss_removals")?,
            loot_to_backpack: number::<u8>(row, "loot_to_backpack")? != 0,
            is_staff: number::<u8>(row, "is_staff")? != 0,
            dust: number(row, "dust")?,
            dust_limit: number(row, "dust_limit")?,
            wheel: crate::StoredWheel {
                scrolls: number(row, "wheel_scrolls")?,
                began: number::<u8>(row, "wheel_began")? != 0,
                gift_left: number(row, "gift_left")?,
                ..crate::StoredWheel::default()
            },
            ..Self::default()
        })
    }

    /// The values of [`COLUMNS`], in the same order.
    pub(crate) fn columns(&self) -> [u64; 43] {
        let [head, body, legs, feet] = self.outfit.colors;
        let [boss_one, boss_two] = self.bosses;
        let [second_prey, third_prey] = self.bought_preys;
        let [mount_head, mount_body, mount_legs, mount_feet] = self.mount_colors;
        [
            self.sex.into(),
            self.vocation.into(),
            self.virtue.into(),
            self.town.into(),
            self.experience,
            self.health.into(),
            self.mana.into(),
            self.soul.into(),
            self.stamina_minutes.into(),
            self.offline_training_seconds.into(),
            self.position.x.into(),
            self.position.y.into(),
            self.position.z.into(),
            self.outfit.look.into(),
            head.into(),
            body.into(),
            legs.into(),
            feet.into(),
            self.outfit.addons.into(),
            self.mount.into(),
            mount_head.into(),
            mount_body.into(),
            mount_legs.into(),
            mount_feet.into(),
            self.any_mount.into(),
            self.familiar.into(),
            self.charm_points.into(),
            self.charm_echoes.into(),
            self.charm_expansion.into(),
            self.charms_reset.into(),
            self.prey_cards.into(),
            second_prey.into(),
            third_prey.into(),
            boss_one.into(),
            boss_two.into(),
            self.boss_removals.into(),
            self.loot_to_backpack.into(),
            self.is_staff.into(),
            self.dust.into(),
            self.dust_limit.into(),
            self.wheel.scrolls.into(),
            self.wheel.began.into(),
            self.wheel.gift_left.into(),
        ]
    }

    /// The skills as numbered in the database, from magic to fishing.
    fn numbered_skills(&self) -> impl Iterator<Item = (u8, Skill)> + '_ {
        (0..).zip(std::iter::once(self.magic).chain(self.skills))
    }

    fn skill_mut(&mut self, number: u8) -> Option<&mut Skill> {
        match number.checked_sub(1) {
            None => Some(&mut self.magic),
            Some(index) => self.skills.get_mut(usize::from(index)),
        }
    }

    /// Reads what is in the other tables.
    pub(crate) async fn read_rest(
        &mut self,
        connection: &mut MySqlConnection,
        id: u32,
    ) -> Result<(), sqlx::Error> {
        let skills: Vec<(u8, u16, u64)> = sqlx::query_as(
            "SELECT skill, level, tries FROM character_skills WHERE character_id = ?",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        for (number, level, tries) in skills {
            if let Some(skill) = self.skill_mut(number) {
                *skill = Skill { level, tries };
            }
        }
        let blessings: Vec<(u8, u8)> = sqlx::query_as(
            "SELECT blessing, amount FROM character_blessings WHERE character_id = ?",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        for (blessing, amount) in blessings {
            let index = usize::from(blessing).wrapping_sub(1);
            if let Some(owned) = self.blessings.get_mut(index) {
                *owned = amount;
            }
        }
        let bank = "SELECT balance FROM character_banks WHERE character_id = ?";
        let bank = sqlx::query_scalar(bank).bind(id);
        self.bank = bank.fetch_optional(&mut *connection).await?.unwrap_or(0);
        self.skull =
            sqlx::query_as("SELECT skull, ends_at FROM character_skulls WHERE character_id = ?")
                .bind(id)
                .fetch_optional(&mut *connection)
                .await?;
        self.kills = sqlx::query_as(
            "SELECT killed_at, part FROM character_kills WHERE character_id = ? ORDER BY position",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        self.outfits =
            sqlx::query_as("SELECT look, addons FROM character_outfits WHERE character_id = ?")
                .bind(id)
                .fetch_all(&mut *connection)
                .await?;
        self.stash = sqlx::query_as(
            "SELECT type_id, amount FROM character_stash WHERE character_id = ? ORDER BY type_id",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        let companions: Vec<(u8, u16)> = sqlx::query_as(
            "SELECT kind, companion FROM character_companions WHERE character_id = ?",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        for (kind, companion) in companions {
            match kind {
                MOUNT => self.mounts.push(companion),
                _ => self.familiars.push(companion),
            }
        }
        self.hunts = sqlx::query_as(
            "SELECT race, kills, tracked <> 0 AS tracked, mastered <> 0 AS mastered, \
             warden <> 0 AS warden \
             FROM character_hunts WHERE character_id = ? ORDER BY race",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        let preys = sqlx::query(
            "SELECT race, bonus, stars, seconds, renewal, any_race, free_at, choices \
             FROM character_preys WHERE character_id = ? ORDER BY slot",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        self.preys = preys
            .iter()
            .map(StoredPrey::from_row)
            .collect::<Result<_, _>>()?;
        self.charms = sqlx::query_as(
            "SELECT charm, tier, race FROM character_charms WHERE character_id = ? \
             AND tier > 0 ORDER BY charm",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        self.containers = sqlx::query_as(
            "SELECT category, purpose, item_id FROM character_containers WHERE character_id = ? \
             ORDER BY category, purpose",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        self.friends = crate::friends::read(&mut *connection, id).await?;
        self.exiva = crate::exiva::read(&mut *connection, id).await?;
        crate::wheel::read(&mut self.wheel, &mut *connection, id).await?;
        self.weapons = crate::proficiency::read(&mut *connection, id).await?;
        self.perk_offers = crate::proficiency::read_offers(&mut *connection, id).await?;
        self.chronicle = crate::chronicle::read(&mut *connection, id).await?;
        self.forgings = sqlx::query_as(
            "SELECT forged_at, work, first_type, second_type, tier, worked, luck, cores, dust, \
             gold, made FROM character_forgings WHERE character_id = ? ORDER BY position",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        self.scores = sqlx::query_as(
            "SELECT ranking, points FROM character_scores WHERE character_id = ? ORDER BY ranking",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        let conditions =
            sqlx::query("SELECT conditions FROM character_conditions WHERE character_id = ?")
                .bind(id)
                .fetch_optional(&mut *connection)
                .await?;
        self.conditions = conditions.map(|row| row.try_get(0)).transpose()?;
        self.spell_waits = sqlx::query_as(
            "SELECT spell, ready_at FROM character_spell_waits WHERE character_id = ? \
             ORDER BY spell",
        )
        .bind(id)
        .fetch_all(&mut *connection)
        .await?;
        Ok(())
    }

    /// Writes what is not as in `before`, except the table of characters.
    pub(crate) async fn write_rest(
        &self,
        connection: &mut MySqlConnection,
        id: u32,
        before: Option<&Self>,
    ) -> Result<(), sqlx::Error> {
        let skills: Vec<_> = self.numbered_skills().collect();
        let known: Vec<_> = before.map_or_else(Vec::new, |old| old.numbered_skills().collect());
        let changed = skills.into_iter().filter(|skill| !known.contains(skill));
        let changed: Vec<_> = changed.collect();
        if !changed.is_empty() {
            let mut query = QueryBuilder::<MySql>::new(
                "INSERT INTO character_skills (character_id, skill, level, tries) ",
            );
            query.push_values(changed, |mut row, (number, skill)| {
                row.push_bind(id)
                    .push_bind(number)
                    .push_bind(skill.level)
                    .push_bind(skill.tries);
            });
            query.push(" AS new ON DUPLICATE KEY UPDATE level = new.level, tries = new.tries");
            query.build().execute(&mut *connection).await?;
        }
        let same = |part: fn(&Self) -> Vec<(u64, u64)>| before.map(part) == Some(part(self));
        let blessings = |it: &Self| -> Vec<(u64, u64)> {
            let owned = (1..).zip(it.blessings).filter(|&(_, amount)| amount > 0);
            owned
                .map(|(number, amount)| (number, amount.into()))
                .collect()
        };
        let skull = |it: &Self| -> Vec<(u64, u64)> {
            let skull = it.skull.iter();
            skull
                .map(|&(skull, ends_at)| (skull.into(), ends_at))
                .collect()
        };
        let waits = |it: &Self| -> Vec<(u64, u64)> {
            let waits = it.spell_waits.iter();
            waits
                .map(|&(spell, ready_at)| (spell.into(), ready_at))
                .collect()
        };
        let outfits = |it: &Self| -> Vec<(u64, u64)> {
            let outfits = it.outfits.iter();
            outfits
                .map(|&(look, addons)| (look.into(), addons.into()))
                .collect()
        };
        let stash = |it: &Self| -> Vec<(u64, u64)> {
            let stash = it.stash.iter();
            stash
                .map(|&(type_id, amount)| (type_id.into(), amount.into()))
                .collect()
        };
        let scores = |it: &Self| -> Vec<(u64, u64)> {
            let scores = it.scores.iter();
            scores
                .map(|&(ranking, points)| (ranking.into(), points))
                .collect()
        };
        let companions = |it: &Self| -> Vec<(u64, u64)> {
            let mounts = it.mounts.iter().map(|&mount| (MOUNT.into(), mount.into()));
            let familiars = it.familiars.iter();
            let familiars = familiars.map(|&look| (FAMILIAR.into(), look.into()));
            mounts.chain(familiars).collect()
        };
        for (table, columns, part) in [
            (
                "character_blessings",
                "blessing, amount",
                blessings as fn(&Self) -> _,
            ),
            ("character_skulls", "skull, ends_at", skull),
            ("character_spell_waits", "spell, ready_at", waits),
            ("character_outfits", "look, addons", outfits),
            ("character_companions", "kind, companion", companions),
            ("character_stash", "type_id, amount", stash),
            ("character_scores", "ranking, points", scores),
        ] {
            if !same(part) {
                replace(connection, table, columns, id, &part(self)).await?;
            }
        }
        if before.map_or(&[][..], |old| &old.kills) != self.kills {
            self.write_kills(&mut *connection, id).await?;
        }
        let wheel = before.map(|old| &old.wheel);
        crate::wheel::write(&self.wheel, wheel, &mut *connection, id).await?;
        let weapons = before.map(|old| &old.weapons);
        crate::proficiency::write(&self.weapons, weapons, &mut *connection, id).await?;
        if before.map_or(&[][..], |old| &old.perk_offers) != self.perk_offers {
            crate::proficiency::write_offers(&self.perk_offers, &mut *connection, id).await?;
        }
        let chronicle = before.map(|old| &old.chronicle);
        crate::chronicle::write(&mut *connection, id, &self.chronicle, chronicle).await?;
        if before.map_or(!self.forgings.is_empty(), |old| {
            old.forgings != self.forgings
        }) {
            self.write_forgings(&mut *connection, id).await?;
        }
        // A new character says nothing about the friends of its account.
        let friends = before.map(|old| &old.friends);
        if friends.unwrap_or(&crate::StoredFriends::default()) != &self.friends {
            crate::friends::write(&mut *connection, id, &self.friends).await?;
        }
        let exiva = before.map(|old| &old.exiva);
        if exiva.unwrap_or(&crate::StoredExiva::default()) != &self.exiva {
            crate::exiva::write(&mut *connection, id, &self.exiva).await?;
        }
        if before.map_or(&[][..], |old| &old.containers) != self.containers {
            sqlx::query("DELETE FROM character_containers WHERE character_id = ?")
                .bind(id)
                .execute(&mut *connection)
                .await?;
            if !self.containers.is_empty() {
                let mut query = QueryBuilder::<MySql>::new(
                    "INSERT INTO character_containers (character_id, category, purpose, item_id) ",
                );
                query.push_values(&self.containers, |mut row, &(category, purpose, item)| {
                    row.push_bind(id)
                        .push_bind(category)
                        .push_bind(purpose)
                        .push_bind(item);
                });
                query.build().execute(&mut *connection).await?;
            }
        }
        let known = before.map_or(&[][..], |old| &old.hunts);
        let hunts = altered(&self.hunts, known, |hunt| hunt.race);
        let hunts = hunts
            .map(|hunt| {
                let (tracked, mastered) = (hunt.tracked.into(), hunt.mastered.into());
                let warden = hunt.warden.into();
                [hunt.race.into(), hunt.kills, tracked, mastered, warden]
            })
            .collect();
        write_changed(
            connection,
            "character_hunts",
            ["race", "kills", "tracked", "mastered", "warden"],
            id,
            hunts,
        )
        .await?;
        let known = before.map_or(&[][..], |old| &old.preys);
        for (slot, prey) in (0_u8..).zip(&self.preys) {
            if known.get(usize::from(slot)) != Some(prey) {
                prey.save(connection, id, slot).await?;
            }
        }
        let known = before.map_or(&[][..], |old| &old.charms);
        let charms = altered(&self.charms, known, |charm| charm.0);
        let charms = charms.map(|&(charm, tier, race)| [charm.into(), tier.into(), race.into()]);
        let owns = |charm| self.charms.iter().any(|own| own.0 == charm);
        let given_back = known.iter().filter(|old| !owns(old.0));
        let charms = charms
            .chain(given_back.map(|old| [old.0.into(), 0, 0]))
            .collect();
        write_changed(
            connection,
            "character_charms",
            ["charm", "tier", "race"],
            id,
            charms,
        )
        .await?;
        if before.map_or(0, |old| old.bank) != self.bank {
            sqlx::query(
                "INSERT INTO character_banks (character_id, balance) VALUES (?, ?) \
                 AS new ON DUPLICATE KEY UPDATE balance = new.balance",
            )
            .bind(id)
            .bind(self.bank)
            .execute(&mut *connection)
            .await?;
        }
        if before.map(|old| &old.conditions) != Some(&self.conditions) {
            match &self.conditions {
                Some(conditions) => sqlx::query(
                    "INSERT INTO character_conditions (character_id, conditions) VALUES (?, ?) \
                     AS new ON DUPLICATE KEY UPDATE conditions = new.conditions",
                )
                .bind(id)
                .bind(conditions),
                None => {
                    sqlx::query("DELETE FROM character_conditions WHERE character_id = ?").bind(id)
                }
            }
            .execute(&mut *connection)
            .await?;
        }
        Ok(())
    }
}

impl StoredPrey {
    fn from_row(row: &MySqlRow) -> Result<Self, sqlx::Error> {
        let choices: Vec<u8> = row.try_get("choices")?;
        Ok(Self {
            race: number(row, "race")?,
            bonus: (number(row, "bonus")?, number(row, "stars")?),
            seconds: number(row, "seconds")?,
            renewal: number(row, "renewal")?,
            any: number::<u8>(row, "any_race")? != 0,
            free_at: number(row, "free_at")?,
            choices: races(&choices),
        })
    }

    async fn save(
        &self,
        connection: &mut MySqlConnection,
        id: u32,
        slot: u8,
    ) -> Result<(), sqlx::Error> {
        let choices: Vec<u8> = self
            .choices
            .iter()
            .flat_map(|race| race.to_le_bytes())
            .collect();
        sqlx::query(
            "INSERT INTO character_preys (character_id, slot, race, bonus, stars, seconds, \
             renewal, any_race, free_at, choices) VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?) AS new \
             ON DUPLICATE KEY UPDATE race = new.race, bonus = new.bonus, stars = new.stars, \
             seconds = new.seconds, renewal = new.renewal, any_race = new.any_race, \
             free_at = new.free_at, choices = new.choices",
        )
        .bind(id)
        .bind(slot)
        .bind(self.race)
        .bind(self.bonus.0)
        .bind(self.bonus.1)
        .bind(self.seconds)
        .bind(self.renewal)
        .bind(self.any)
        .bind(self.free_at)
        .bind(choices)
        .execute(connection)
        .await?;
        Ok(())
    }
}

/// Races of two bytes each.
pub(crate) fn races(bytes: &[u8]) -> Vec<u16> {
    let pairs = bytes.as_chunks::<2>().0.iter();
    pairs.map(|pair| u16::from_le_bytes(*pair)).collect()
}

/// Those that are not as before. Both lists are in the order of the key.
fn altered<'a, T: PartialEq, K: Ord>(
    now: &'a [T],
    before: &'a [T],
    key: fn(&T) -> K,
) -> impl Iterator<Item = &'a T> {
    now.iter().filter(move |it| {
        let known = before.binary_search_by_key(&key(it), key);
        known.ok().and_then(|index| before.get(index)) != Some(*it)
    })
}

/// Writes rows of three values, the first one being their key.
async fn write_changed<const N: usize>(
    connection: &mut MySqlConnection,
    table: &str,
    columns: [&str; N],
    id: u32,
    rows: Vec<[u32; N]>,
) -> Result<(), sqlx::Error> {
    if rows.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new(format!(
        "INSERT INTO {table} (character_id, {}) ",
        columns.join(", ")
    ));
    query.push_values(rows, |mut row, values| {
        row.push_bind(id);
        for value in values {
            row.push_bind(value);
        }
    });
    // The first one is what tells the rows apart.
    let values = columns.iter().skip(1);
    let values: Vec<_> = values.map(|it| format!("{it} = new.{it}")).collect();
    query.push(format!(
        " AS new ON DUPLICATE KEY UPDATE {}",
        values.join(", ")
    ));
    query.build().execute(&mut *connection).await?;
    Ok(())
}

/// Puts these rows in the place of all that a character has in a small table.
impl Progress {
    async fn write_forgings(
        &self,
        connection: &mut MySqlConnection,
        id: u32,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM character_forgings WHERE character_id = ?")
            .bind(id)
            .execute(&mut *connection)
            .await?;
        if self.forgings.is_empty() {
            return Ok(());
        }
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO character_forgings (character_id, position, forged_at, work, \
             first_type, second_type, tier, worked, luck, cores, dust, gold, made) ",
        );
        let rows = (0_u16..).zip(&self.forgings);
        query.push_values(rows, |mut row, (position, done)| {
            row.push_bind(id).push_bind(position);
            row.push_bind(done.forged_at).push_bind(done.work);
            row.push_bind(done.first_type).push_bind(done.second_type);
            row.push_bind(done.tier).push_bind(done.worked);
            row.push_bind(done.luck).push_bind(done.cores);
            row.push_bind(done.dust).push_bind(done.gold);
            row.push_bind(done.made);
        });
        query.build().execute(&mut *connection).await?;
        Ok(())
    }
}

impl Progress {
    async fn write_kills(
        &self,
        connection: &mut MySqlConnection,
        id: u32,
    ) -> Result<(), sqlx::Error> {
        sqlx::query("DELETE FROM character_kills WHERE character_id = ?")
            .bind(id)
            .execute(&mut *connection)
            .await?;
        if self.kills.is_empty() {
            return Ok(());
        }
        let mut query = QueryBuilder::<MySql>::new(
            "INSERT INTO character_kills (character_id, position, killed_at, part) ",
        );
        query.push_values((0_u16..).zip(&self.kills), |mut row, (position, kill)| {
            row.push_bind(id)
                .push_bind(position)
                .push_bind(kill.0)
                .push_bind(kill.1);
        });
        query.build().execute(&mut *connection).await?;
        Ok(())
    }
}

async fn replace(
    connection: &mut MySqlConnection,
    table: &str,
    columns: &str,
    id: u32,
    rows: &[(u64, u64)],
) -> Result<(), sqlx::Error> {
    let mut query = QueryBuilder::<MySql>::new("DELETE FROM ");
    query
        .push(table)
        .push(" WHERE character_id = ")
        .push_bind(id);
    query.build().execute(&mut *connection).await?;
    if rows.is_empty() {
        return Ok(());
    }
    let mut query = QueryBuilder::<MySql>::new("INSERT INTO ");
    query
        .push(table)
        .push(" (character_id, ")
        .push(columns)
        .push(") ");
    query.push_values(rows, |mut row, &(first, second)| {
        row.push_bind(id).push_bind(first).push_bind(second);
    });
    query.build().execute(&mut *connection).await?;
    Ok(())
}
