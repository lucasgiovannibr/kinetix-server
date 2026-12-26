// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! A character going from the database to the world and back.

use kinetix_core::Data;
use kinetix_db::{
    Character, CharacterSave, Progress, StoredChronicle, StoredFall, StoredForging, StoredFriend,
    StoredFriends, StoredGem, StoredHunt, StoredOffer, StoredPerk, StoredPrey, StoredVictim,
    StoredWeapon, StoredWeapons, StoredWheel,
};
use kinetix_game::{
    Affliction, BossPlaces, Charm, Chronicle, Closet, Creature, CreatureId, CreatureKind, Fall,
    Forge, ForgeWork, Forging, Friend, Friends, Gem, Luck, MOST_SHAPED, Masteries, Mastery, Murder,
    OwnCharm, PerkOffer as Offer, Player, Prey, PreyBonus, PreyRenewal, Purpose, Quality, Ranking,
    Shape, Skill, Skull, Standing, Store, Tally, Victim, Virtue, Vocation, Wheel, World,
    level_for_experience,
};
use tracing::{error, warn};

use super::{exiva, profile};

/// Where scripts keep the hardest victory over Phosphorus.
const PHOSPHORUS_RECORD: &str = "totals.phosphorus_record";

/// Brings a stored character to life, still without a place in the world.
pub fn creature_from(character: &Character, now: u64) -> Creature {
    const BASE_SPEED: u32 = 110;
    let stored = &character.progress;
    let skill = |skill: kinetix_db::Skill| Skill {
        level: skill.level,
        tries: skill.tries,
    };
    let level = level_for_experience(stored.experience);
    let vocation = Vocation::get(stored.vocation);
    // The wheel gives more, but only once the player is in the world; see
    // [`resume`].
    let max_health = vocation.max_health(level).max(stored.health);
    let max_mana = vocation.max_mana(level).max(stored.mana);
    let mut creature = Creature::new(character.name.clone(), stored.position, max_health);
    if stored.health > 0 {
        let missing = max_health.saturating_sub(stored.health);
        creature.change_health(i32::try_from(missing).map_or(i32::MIN, |missing| -missing));
    }
    creature.outfit = stored.outfit;
    let speed = BASE_SPEED + level.saturating_sub(1);
    creature.speed = u16::try_from(speed).unwrap_or(u16::MAX);
    let mut player = Player::default()
        .with_bank(stored.bank)
        .with_stash(stored.stash.iter().copied());
    player.character = character.id;
    player.account = character.account;
    player.rank = character.rank;
    let facts = &character.facts;
    let premium = (facts.premium_bought, character.premium_until.into());
    let characters = facts.characters.iter().copied();
    player.standing = Standing::new(now, facts.created_at, premium, characters);
    player.data = Store::loaded(character.data.clone());
    player.last_login = character.last_login;
    player.last_logout = character.last_logout;
    player.vocation = stored.vocation;
    player.virtue = Virtue::numbered(stored.virtue).unwrap_or_default();
    player.is_male = stored.sex != 0;
    player.town = stored.town;
    player.level = level;
    player.experience = stored.experience;
    player.mana = stored.mana;
    player.max_mana = max_mana;
    player.soul = stored.soul;
    player.capacity = vocation.capacity(level).saturating_mul(100);
    player.stamina_minutes = stored.stamina_minutes;
    player.offline_training_minutes = stored.offline_training_seconds / 60;
    player.premium_until = if u64::from(character.premium_until) > now {
        character.premium_until
    } else {
        0
    };
    player.magic = skill(stored.magic);
    player.skills = stored.skills.map(skill);
    player.blessings = stored.blessings;
    let kills = stored.kills.iter();
    player.kills = kills.map(|&(at, part)| Murder { at, part }).collect();
    let hunts = &mut player.hunts;
    hunts.points = stored.charm_points;
    hunts.echoes = stored.charm_echoes;
    hunts.expansion = stored.charm_expansion;
    hunts.was_reset = stored.charms_reset;
    player.boss_places = BossPlaces {
        chosen: stored.bosses,
        removals: stored.boss_removals,
    };
    player.gathering.uses_main = stored.loot_to_backpack;
    let chosen = stored.containers.iter();
    player.gathering.chosen = chosen
        .map(|&(category, purpose, item)| {
            let purpose = match purpose {
                0 => Purpose::Loot,
                _ => Purpose::Obtain,
            };
            (category, purpose, item)
        })
        .collect();
    player.friends = friends_from(&stored.friends);
    player.exiva = exiva::rules_from(&stored.exiva);
    player.chronicle = chronicle_from(&stored.chronicle);
    player.forge = forge_from(stored);
    player.wheel = wheel_from(&stored.wheel);
    player.masteries = masteries_from(&stored.weapons, &stored.perk_offers);
    player.preys.cards = stored.prey_cards;
    player.preys.bought = stored.bought_preys;
    for (prey, stored) in player.preys.slots.iter_mut().zip(&stored.preys) {
        let (kind, stars) = stored.bonus;
        let kind = PreyBonus::numbered(kind).filter(|_| stars > 0);
        *prey = Prey {
            race: stored.race,
            bonus: kind.map(|kind| (kind, stars)),
            seconds: stored.seconds,
            choices: stored.choices.clone(),
            any: stored.any,
            renewal: PreyRenewal::numbered(stored.renewal).unwrap_or_default(),
            free_at: stored.free_at,
        };
    }
    let hunts = &mut player.hunts;
    let tallies = stored.hunts.iter();
    hunts.tallies = tallies
        .map(|hunt| {
            let tally = Tally {
                kills: hunt.kills,
                tracked: hunt.tracked,
                mastered: hunt.mastered,
                warden: hunt.warden,
            };
            (hunt.race, tally)
        })
        .collect();
    for &(charm, tier, race) in &stored.charms {
        if let Some(own) = hunts.charms.get_mut(usize::from(charm)) {
            *own = OwnCharm {
                tier: tier.min(Charm::MOST_TIER),
                race,
            };
        }
    }
    player.closet = Closet {
        outfits: stored.outfits.clone(),
        mounts: stored.mounts.clone(),
        familiars: stored.familiars.clone(),
        mount: stored.mount,
        mount_colors: stored.mount_colors,
        any_mount: stored.any_mount,
        familiar: stored.familiar,
        ..Closet::default()
    };
    if let Some((skull, ends_at)) = stored.skull
        && ends_at > now
    {
        player.skull = if skull == Skull::Black as u8 {
            Skull::Black
        } else {
            Skull::Red
        };
        player.skull_until = ends_at;
    }
    creature.kind = CreatureKind::Player(Box::new(player));
    creature
}

/// Gives back the guild, conditions and waits a character left with. The world
/// already knows the character.
pub fn resume(world: &mut World, id: CreatureId, character: &Character) {
    let stored = &character.progress;
    world.refresh_limits(id);
    if let Some(membership) = &character.guild {
        world.refresh_guild(membership.guild.clone(), &membership.wars);
        world.set_guild(id, Some(membership.seat.clone()));
    }
    world.resume_waits(id, &stored.spell_waits);
    let Some(conditions) = &stored.conditions else {
        return;
    };
    let conditions = conditions.as_array().map_or(&[][..], Vec::as_slice);
    for condition in conditions {
        match serde_json::from_value::<Affliction>(condition.clone()) {
            Ok(condition) => {
                world.afflict(id, &condition, None);
            }
            // Losing a condition is not worth keeping someone out.
            Err(problem) => warn!("{:?} loses a condition: {problem}", character.name),
        }
    }
}

/// A character as it is now, for the database. What scripts changed is only
/// given once.
pub fn save_of(world: &mut World, id: CreatureId, leaving: bool) -> Option<CharacterSave> {
    let items = world.belongings(id);
    let position = world.return_place(id)?;
    let conditions = world.lasting_conditions(id);
    let conditions = match serde_json::to_value(&conditions) {
        _ if conditions.is_empty() => None,
        Ok(conditions) => Some(conditions),
        Err(problem) => {
            error!("conditions could not be written: {problem}");
            None
        }
    };
    let spell_waits = world.lasting_waits(id);
    let bank = world.bank(id);
    let stash = world.stash(id).collect();
    // Those of containers that are gone are forgotten.
    let containers = world.lasting_containers(id);
    let score = world.boss_score(id);
    let creature = world.creature_mut(id)?;
    let record = match creature.player()?.data.get(PHOSPHORUS_RECORD) {
        Some(&Data::Whole(level)) => u64::try_from(level).unwrap_or(0),
        _ => 0,
    };
    let data = creature.player_mut()?.data.take_changes();
    let purchases = creature.player_mut()?.take_delivered();
    let homecoming = creature.player_mut()?.take_homecoming();
    let player = creature.player()?;
    let skill = |skill: Skill| kinetix_db::Skill {
        level: skill.level,
        tries: skill.tries,
    };
    let tallies = player.hunts.tallies.iter();
    Some(CharacterSave {
        character: player.character,
        progress: Progress {
            sex: player.is_male.into(),
            vocation: player.vocation,
            virtue: player.virtue as u8,
            town: player.town,
            experience: player.experience,
            health: creature.health(),
            mana: player.mana,
            soul: player.soul,
            stamina_minutes: player.stamina_minutes,
            offline_training_seconds: player.offline_training_minutes.saturating_mul(60),
            position,
            outfit: creature.outfit,
            magic: skill(player.magic),
            skills: player.skills.map(skill),
            bank,
            stash,
            blessings: player.blessings,
            skull: (player.skull >= Skull::Red).then_some((player.skull as u8, player.skull_until)),
            kills: player.kills.iter().map(|it| (it.at, it.part)).collect(),
            mount: player.closet.mount,
            mount_colors: player.closet.mount_colors,
            any_mount: player.closet.any_mount,
            familiar: player.closet.familiar,
            outfits: player.closet.outfits.clone(),
            mounts: player.closet.mounts.clone(),
            familiars: player.closet.familiars.clone(),
            prey_cards: player.preys.cards,
            bought_preys: player.preys.bought,
            preys: player.preys.slots.iter().map(stored_prey).collect(),
            bosses: player.boss_places.chosen,
            boss_removals: player.boss_places.removals,
            friends: stored_friends(&player.friends),
            exiva: exiva::stored_rules(&player.exiva),
            chronicle: stored_chronicle(&player.chronicle),
            dust: player.forge.dust,
            dust_limit: player.forge.limit,
            forgings: player.forge.history.iter().map(stored_forging).collect(),
            wheel: stored_wheel(&player.wheel),
            weapons: stored_weapons(&player.masteries),
            perk_offers: stored_offers(&player.masteries),
            is_staff: profile::is_staff(player.rank),
            scores: [
                (Ranking::BossPoints, score.into()),
                (Ranking::PhosphorusRecord, record),
            ]
            .into_iter()
            .filter(|&(_, points)| points > 0)
            .map(|(ranking, points)| (ranking as u8, points))
            .collect(),
            loot_to_backpack: player.gathering.uses_main,
            containers,
            charm_points: player.hunts.points,
            charm_echoes: player.hunts.echoes,
            charm_expansion: player.hunts.expansion,
            charms_reset: player.hunts.was_reset,
            hunts: tallies
                .map(|(&race, tally)| StoredHunt {
                    race,
                    kills: tally.kills,
                    tracked: tally.tracked,
                    mastered: tally.mastered,
                    warden: tally.warden,
                })
                .collect(),
            charms: (0..)
                .zip(player.hunts.charms)
                .filter(|(_, own)| own.tier > 0)
                .map(|(charm, own)| (charm, own.tier, own.race))
                .collect(),
            conditions,
            spell_waits,
        },
        items,
        data,
        purchases,
        homecoming,
        leaving,
    })
}

fn wheel_from(stored: &StoredWheel) -> Wheel {
    let mut wheel = Wheel::default();
    wheel.scrolls = stored.scrolls;
    wheel.began = stored.began;
    wheel.gift_left = stored.gift_left;
    for &(slice, points) in &stored.points {
        let place = usize::from(slice).checked_sub(1);
        if let Some(there) = place.and_then(|place| wheel.points.get_mut(place)) {
            *there = points;
        }
    }
    wheel.gems = stored
        .gems
        .iter()
        .filter_map(|gem| {
            Some(Gem {
                number: gem.number,
                quality: Quality::numbered(gem.quality)?,
                mods: [gem.first_mod, gem.second_mod, gem.supreme_mod],
                locked: gem.is_locked != 0,
                vessel: gem.vessel.checked_sub(1),
            })
        })
        .collect();
    for &(supreme, number, grade) in &stored.grades {
        let grades: &mut [u8] = match supreme {
            0 => &mut wheel.basic_grades,
            _ => &mut wheel.supreme_grades,
        };
        if let Some(there) = grades.get_mut(usize::from(number)) {
            *there = grade;
        }
    }
    wheel.check_loaded();
    wheel
}

fn masteries_from(stored: &StoredWeapons, offers: &[StoredOffer]) -> Masteries {
    let weapons = stored.iter().map(|(&weapon, stored)| {
        let mut mastery = Mastery {
            experience: stored.experience,
            ..Mastery::default()
        };
        for perk in &stored.perks {
            if let Some(pick) = mastery.picks.get_mut(usize::from(perk.level)) {
                *pick = Some(perk.place);
                let shape = Shape {
                    level: perk.level,
                    place: perk.place,
                    option: perk.shape,
                    rank: perk.rank,
                };
                if shape.is_valid() && mastery.shaped.len() < MOST_SHAPED {
                    mastery.shaped.push(shape);
                }
            }
        }
        (weapon, mastery)
    });
    let shapes = offers.iter().map(|it| Shape {
        level: it.level,
        place: it.place,
        option: it.shape,
        rank: it.rank,
    });
    let weapon = offers.first().map(|it| it.weapon);
    let offer = weapon.and_then(|weapon| Offer::loaded(weapon, shapes.collect()));
    Masteries::loaded(weapons.collect(), offer)
}

fn stored_offers(masteries: &Masteries) -> Vec<StoredOffer> {
    let owed = masteries.owed().into_iter();
    let owed = owed.flat_map(|offer| offer.shapes.iter().map(|it| (offer.weapon, it)));
    owed.map(|(weapon, it)| StoredOffer {
        weapon,
        level: it.level,
        place: it.place,
        shape: it.option,
        rank: it.rank,
    })
    .collect()
}

fn stored_weapons(masteries: &Masteries) -> StoredWeapons {
    let weapons = masteries.weapons.iter().map(|(&weapon, mastery)| {
        let perks = mastery.picked().map(|(level, place)| {
            let mut shaped = mastery.shaped.iter();
            let shape = shaped.find(|it| (it.level, it.place) == (level, place));
            StoredPerk {
                level,
                place,
                shape: shape.map_or(0, |it| it.option),
                rank: shape.map_or(0, |it| it.rank),
            }
        });
        let stored = StoredWeapon {
            experience: mastery.experience,
            perks: perks.collect(),
        };
        (weapon, stored)
    });
    weapons.collect()
}

fn stored_wheel(wheel: &Wheel) -> StoredWheel {
    let grades = [&wheel.basic_grades[..], &wheel.supreme_grades];
    let grades = (0..).zip(grades).flat_map(|(supreme, grades)| {
        let grades = (0..).zip(grades);
        grades.map(move |(number, &grade)| (supreme, number, grade))
    });
    let mut gems: Vec<_> = wheel.gems.iter().map(stored_gem).collect();
    gems.sort_unstable_by_key(|gem| gem.number);
    StoredWheel {
        scrolls: wheel.scrolls,
        began: wheel.began,
        gift_left: wheel.gift_left,
        points: (1..)
            .zip(wheel.points)
            .filter(|&(_, points)| points > 0)
            .collect(),
        gems,
        grades: grades.filter(|&(_, _, grade)| grade > 0).collect(),
    }
}

fn stored_gem(gem: &Gem) -> StoredGem {
    let [first_mod, second_mod, supreme_mod] = gem.mods;
    StoredGem {
        number: gem.number,
        quality: gem.quality as u8,
        first_mod,
        second_mod,
        supreme_mod,
        is_locked: gem.locked.into(),
        vessel: gem.vessel.map_or(0, |vessel| vessel + 1),
    }
}

fn forge_from(stored: &Progress) -> Forge {
    let history = stored.forgings.iter().filter_map(|done| {
        Some(Forging {
            at: done.forged_at,
            work: ForgeWork::numbered(done.work)?,
            items: [done.first_type, done.second_type],
            tier: done.tier,
            worked: done.worked != 0,
            luck: Luck::numbered(done.luck),
            cores: done.cores,
            dust: done.dust,
            gold: done.gold,
            made: done.made,
            ..Forging::default()
        })
    });
    let mut forge = Forge::default();
    // A new character has none written yet.
    forge.limit = forge.limit.max(stored.dust_limit);
    forge.dust = stored.dust;
    forge.history = history.collect();
    forge
}

fn stored_forging(done: &Forging) -> StoredForging {
    let [first_type, second_type] = done.items;
    StoredForging {
        forged_at: done.at,
        work: done.work as u8,
        first_type,
        second_type,
        tier: done.tier,
        worked: done.worked.into(),
        luck: done.luck as u8,
        cores: done.cores,
        dust: done.dust,
        gold: done.gold,
        made: done.made,
    }
}

fn chronicle_from(stored: &StoredChronicle) -> Chronicle {
    let falls = stored.falls.iter().map(|fall| Fall {
        at: fall.at,
        level: fall.level,
        by: fall.by.as_str().into(),
    });
    let victims = stored.victims.iter().map(|victim| Victim {
        at: victim.at,
        name: victim.name.as_str().into(),
        fair: victim.fair,
    });
    Chronicle {
        falls: falls.collect(),
        victims: victims.collect(),
    }
}

fn stored_chronicle(own: &Chronicle) -> StoredChronicle {
    let falls = own.falls.iter().map(|fall| StoredFall {
        at: fall.at,
        level: fall.level,
        by: fall.by.to_string(),
    });
    let victims = own.victims.iter().map(|victim| StoredVictim {
        at: victim.at,
        name: victim.name.to_string(),
        fair: victim.fair,
    });
    StoredChronicle {
        falls: falls.collect(),
        victims: victims.collect(),
    }
}

fn friends_from(stored: &StoredFriends) -> Friends {
    let list = stored.list.iter().map(|friend| Friend {
        character: friend.character,
        name: friend.name.as_str().into(),
        description: friend.description.as_str().into(),
        icon: friend.icon,
        notify: friend.notify,
        groups: friend.groups,
    });
    let groups = stored.groups.iter();
    Friends {
        list: list.collect(),
        groups: groups
            .map(|(number, name)| (*number, name.as_str().into()))
            .collect(),
    }
}

fn stored_friends(friends: &Friends) -> StoredFriends {
    let list = friends.list.iter().map(|friend| StoredFriend {
        character: friend.character,
        name: friend.name.to_string(),
        description: friend.description.to_string(),
        icon: friend.icon,
        notify: friend.notify,
        groups: friend.groups,
    });
    let groups = friends.groups.iter();
    StoredFriends {
        list: list.collect(),
        groups: groups
            .map(|(number, name)| (*number, name.to_string()))
            .collect(),
    }
}

fn stored_prey(prey: &Prey) -> StoredPrey {
    StoredPrey {
        race: prey.race,
        bonus: prey
            .bonus
            .map_or((0, 0), |(kind, stars)| (kind as u8, stars)),
        seconds: prey.seconds,
        renewal: prey.renewal as u8,
        any: prey.any,
        free_at: prey.free_at,
        choices: prey.choices.clone(),
    }
}
