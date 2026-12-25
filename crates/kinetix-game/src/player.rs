// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::collections::BTreeMap;

use kinetix_core::{Element, GuildSeat, Position, StoredItem};

use crate::{
    Closet, CreatureId, PartyId, Shop, Skull, Store, Tactics, Virtue, Voice,
    depot::Locker,
    inventory::Body,
    spell::Wait,
    windows::{MAX_WINDOWS, Windows},
};

/// Ranks from which nobody can attack a player.
pub const STAFF: u8 = 4;

/// A skill level and the effort already spent towards the next one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Skill {
    pub level: u16,
    pub tries: u64,
}

/// What a player has beyond any other creature.
#[derive(Debug, Default)]
pub struct Player {
    /// Id of the character in the database.
    pub character: u32,
    pub account: u32,
    /// What its account earned by staying.
    pub standing: crate::Standing,
    /// Rank of the account: 1 is any player, 6 has every command.
    pub rank: u8,
    /// Whether only the staff sees it.
    pub(crate) hidden: bool,
    /// Where its client is, which only the staff may ask.
    pub address: Option<std::net::IpAddr>,
    pub vocation: u8,
    pub level: u32,
    pub experience: u64,
    /// Gold in the bank.
    pub(crate) bank: u64,
    pub mana: u32,
    pub max_mana: u32,
    pub soul: u8,
    /// In hundredths of an ounce.
    pub capacity: u32,
    pub stamina_minutes: u16,
    pub offline_training_minutes: u16,
    /// Unix time when premium ends; zero without premium.
    pub premium_until: u32,
    pub magic: Skill,
    /// Fist, club, sword, axe, distance, shielding and fishing.
    pub skills: [Skill; 7],
    /// Town whose temple it returns to.
    pub town: u32,
    pub is_male: bool,
    /// How many times it has each blessing. The first one only spares the
    /// others when a player is to blame for the death.
    pub blessings: [u8; 8],
    /// Unix times of its last login and logout before this one.
    pub last_login: u64,
    pub last_logout: u64,
    pub skull: Skull,
    /// Unix time when a red or black skull ends.
    pub skull_until: u64,
    /// The unjustified kills that still count.
    pub kills: Vec<crate::Murder>,
    /// The element whose spells its stance makes better.
    pub(crate) stance: Option<Element>,
    pub harmony: u8,
    pub virtue: Virtue,
    pub tactics: Tactics,
    pub closet: Closet,
    pub voice: Voice,
    pub hunts: crate::Hunts,
    pub boss_places: crate::BossPlaces,
    pub preys: crate::Preys,
    pub friends: crate::Friends,
    pub chronicle: crate::Chronicle,
    pub forge: crate::Forge,
    pub wheel: crate::Wheel,
    pub masteries: crate::Masteries,
    pub(crate) tiers: crate::tier::Moment,
    /// What the calendar adds to its experience, in a hundred.
    pub(crate) calendar_percent: u16,
    /// Concoctions at work and the seconds each one has left.
    pub(crate) concoctions: Vec<(u16, u32)>,
    pub(crate) risk: crate::hazard::Risk,
    pub(crate) wallet: crate::coins::Wallet,
    /// The gift for coming back that it has and is not saved with yet.
    pub(crate) homecoming: Option<u64>,
    /// Monsters it hunts for the task board.
    pub(crate) quarries: Vec<crate::Quarry>,
    /// Tiles it looks into.
    pub(crate) fields: crate::browse::Fields,
    /// What it looks for in the depot.
    pub(crate) search: crate::search::Search,
    /// How it takes what monsters leave.
    pub gathering: crate::Gathering,
    /// The trade it is in.
    pub(crate) barter: Option<crate::barter::Barter>,
    /// Whether it was in a fight a second ago.
    pub(crate) fights: bool,
    /// What it does in the window of imbuements, and where it opened it.
    pub(crate) imbuing: Option<(crate::Imbuing, kinetix_core::Position)>,
    /// What scripts keep about the player.
    pub data: Store,
    pub(crate) may_use_at: u64,
    pub(crate) may_deal_at: u64,
    pub(crate) curiosity: crate::team::Curiosity,
    /// NPCs it talks to, the latest last.
    pub(crate) talks: Vec<CreatureId>,
    /// Whether it faces what it could not walk to.
    pub turns_when_blocked: bool,
    /// Who may look at what it wears.
    pub(crate) closeness: crate::closeness::Closeness,
    /// What asked it for a skill to train while away.
    pub(crate) trainer: Option<crate::house::beds::Trainer>,
    /// Who may find it with a spell.
    pub exiva: crate::ExivaRules,
    pub(crate) shop: Option<Shop>,
    /// Advice it was given since it entered, one bit for each.
    pub(crate) advised: u16,
    /// Players it attacked first in the current fight.
    pub(crate) attacked: Vec<CreatureId>,
    /// Players who attacked it first.
    pub(crate) assailants: Vec<CreatureId>,
    /// Who weakened or healed it lately.
    pub(crate) meddled: Vec<crate::blame::Meddling>,
    /// Whether a fight with a player keeps it out of protection zones.
    pub(crate) locked: bool,
    pub(crate) party: Option<PartyId>,
    /// When it last fought or healed.
    pub(crate) busy_at: Option<u64>,
    /// When it last attacked; zero for never.
    pub(crate) swung_at: u64,
    pub(crate) swing_expected: bool,
    /// Hits given and blocked that still count for the skills.
    pub(crate) lively_hits: u8,
    pub(crate) lively_blocks: u8,
    pub(crate) hit_counts: bool,
    /// When a hunt last took stamina.
    pub(crate) hunted_at: u64,
    /// Soul comes back until then, the next point at `soul_at`.
    pub(crate) soul_until: u64,
    pub(crate) soul_at: u64,
    pub(crate) waits: Vec<(Wait, u64)>,
    /// What its last death cost.
    pub(crate) toll: crate::Toll,
    /// Where it comes back after dying.
    pub(crate) returns_to: Option<Position>,
    pub(crate) body: Body,
    pub(crate) windows: Windows,
    /// The first place shown by each window.
    pub(crate) pages: [u16; MAX_WINDOWS],
    pub(crate) locker: Option<Box<Locker>>,
    pub(crate) near_depot: bool,
    pub(crate) in_market: bool,
    /// When the next offer can be made, ended or accepted.
    pub(crate) may_offer_at: u64,
    /// Where someone brought it the supply stash, away from the depot.
    pub(crate) stash_at: Option<Position>,
    /// Units of each type in the supply stash.
    pub(crate) stash: BTreeMap<u16, u32>,
    pub(crate) guild: Option<GuildSeat>,
    /// The list of a house shown to be changed.
    pub(crate) edits: Option<(u32, crate::HouseList)>,
    /// What was shown to be written on, and how many pages were shown.
    pub(crate) draft: Option<crate::paper::Draft>,
    pub(crate) pages_shown: u32,
    /// When it last did something, and whether it was told that this was long
    /// ago.
    pub(crate) active_at: u64,
    pub(crate) warned: bool,
    pub(crate) trains: bool,
    /// Saved items that cannot exist in this world, kept as they were.
    pub(crate) withheld: Vec<StoredItem>,
}

impl Player {
    /// Gives the balance saved for a player about to enter the world; see
    /// [`World::set_bank`](crate::World::set_bank) for later.
    #[must_use]
    pub fn with_bank(mut self, balance: u64) -> Self {
        self.bank = balance;
        self
    }

    /// Gives what was saved in the supply stash.
    #[must_use]
    pub fn with_stash(mut self, items: impl IntoIterator<Item = (u16, u32)>) -> Self {
        self.stash = items
            .into_iter()
            .filter(|&(_, amount)| amount > 0)
            .collect();
        self
    }

    /// NPCs it talks to, the latest last.
    #[must_use]
    pub fn talks(&self) -> &[CreatureId] {
        &self.talks
    }

    /// Whether a fight with a player keeps it out of protection zones.
    #[must_use]
    pub fn is_locked(&self) -> bool {
        self.locked
    }

    /// Concoctions at work and the seconds each one has left.
    #[must_use]
    pub fn concoctions(&self) -> &[(u16, u32)] {
        &self.concoctions
    }

    /// Different blessings that make a death cost less.
    #[must_use]
    pub fn protections(&self) -> u8 {
        let (_, common) = self.blessings.split_at(1);
        let owned = common.iter().filter(|&&amount| amount > 0).count();
        u8::try_from(owned).unwrap_or(u8::MAX)
    }
}

/// Total experience needed to reach `level`.
#[must_use]
pub fn experience_for_level(level: u32) -> u64 {
    let level = u128::from(level.max(1));
    let cubic = level.pow(3) + 17 * level - 6 * level.pow(2);
    let total = (cubic - 12) * 50 / 3;
    u64::try_from(total).unwrap_or(u64::MAX)
}

/// The level someone with this experience has.
#[must_use]
pub fn level_for_experience(experience: u64) -> u32 {
    let (mut reached, mut beyond) = (1, u32::MAX);
    while beyond - reached > 1 {
        let middle = reached + (beyond - reached) / 2;
        if experience_for_level(middle) <= experience {
            reached = middle;
        } else {
            beyond = middle;
        }
    }
    reached
}

/// Progress from `level` to the next one, in hundredths of a percent.
#[must_use]
pub fn level_progress(level: u32, experience: u64) -> u16 {
    const WHOLE: u128 = 10_000;
    let start = experience_for_level(level);
    let needed = experience_for_level(level.saturating_add(1)).saturating_sub(start);
    if needed == 0 {
        return 0;
    }
    let done = u128::from(experience.saturating_sub(start).min(needed));
    u16::try_from(done * WHOLE / u128::from(needed)).unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn experience_follows_the_published_table() {
        let table = [(1, 0), (2, 100), (3, 200), (8, 4_200), (100, 15_694_800)];
        for (level, experience) in table {
            assert_eq!(experience_for_level(level), experience, "level {level}");
            assert_eq!(level_for_experience(experience), level);
            assert_eq!(level_for_experience(experience + 1), level);
        }
        assert_eq!(experience_for_level(u32::MAX), u64::MAX);
        assert_eq!(level_for_experience(99_714_729_460), 1817);
        assert!(level_for_experience(u64::MAX) > 1_000_000);
    }

    #[test]
    fn progress_stays_between_nothing_and_a_level() {
        assert_eq!(level_progress(1, 50), 5_000);
        assert_eq!(level_progress(8, 0), 0);
        assert_eq!(level_progress(1, u64::MAX), 10_000);
    }
}
