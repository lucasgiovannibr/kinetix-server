// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What the Cyclopedia tells about a character, one page at a time, and the
//! rankings of the world.

use kinetix_core::Outfit;

use crate::wire::{Reader, WireError, Writer};

/// Decimals of every fraction here: 10 000 is a hundred percent.
const PLACES: u8 = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfilePage {
    Base,
    General,
    Deaths,
    Victims,
    Achievements,
    Belongings,
    Looks,
    Store,
    Inspection,
    Badges,
    Titles,
    Wheel,
    Offence,
    Defence,
    Misc,
}

impl ProfilePage {
    const ALL: [(u8, Self); 15] = [
        (0, Self::Base),
        (1, Self::General),
        (3, Self::Deaths),
        (4, Self::Victims),
        (5, Self::Achievements),
        (6, Self::Belongings),
        (7, Self::Looks),
        (8, Self::Store),
        (9, Self::Inspection),
        (10, Self::Badges),
        (11, Self::Titles),
        (12, Self::Wheel),
        (13, Self::Offence),
        (14, Self::Defence),
        (15, Self::Misc),
    ];

    fn number(self) -> u8 {
        let found = Self::ALL.iter().find(|(_, page)| *page == self);
        found.map_or(0, |&(number, _)| number)
    }
}

/// A page about a character someone asks for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ProfileRequest {
    /// Zero for itself.
    pub character: u32,
    pub page: ProfilePage,
    /// Entries and page of a list, from 1.
    pub part: (u16, u16),
}

impl ProfileRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        let character = reader.u32()?;
        let number = reader.u8()?;
        let page = ProfilePage::ALL.iter().find(|(known, _)| *known == number);
        let &(_, page) = page.ok_or(WireError::InvalidValue)?;
        let part = match page {
            ProfilePage::Deaths | ProfilePage::Victims => (reader.u16()?, reader.u16()?),
            _ => (0, 0),
        };
        Ok(Self {
            character,
            page,
            part,
        })
    }
}

/// Why a page is not shown.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u8)]
pub enum NoProfile {
    NoData = 1,
    NotAllowed = 2,
    /// Of what it wears.
    MayNotInspect = 3,
}

pub fn no_profile(writer: &mut Writer, page: ProfilePage, reason: NoProfile) {
    writer.u8(0xDA).u8(page.number()).u8(reason as u8);
}

fn begin(writer: &mut Writer, page: ProfilePage) {
    writer.u8(0xDA).u8(page.number()).u8(0);
}

/// Writes a list with its length in one byte.
fn list<T>(writer: &mut Writer, items: &[T], write: impl Fn(&mut Writer, &T)) {
    let count = u8::try_from(items.len()).unwrap_or(u8::MAX);
    writer.u8(count);
    for item in items.iter().take(count.into()) {
        write(writer, item);
    }
}

/// The same in two bytes.
fn long_list<T>(writer: &mut Writer, items: &[T], write: impl Fn(&mut Writer, &T)) {
    let count = u16::try_from(items.len()).unwrap_or(u16::MAX);
    writer.u16(count);
    for item in items.iter().take(count.into()) {
        write(writer, item);
    }
}

fn fractions(writer: &mut Writer, values: &[i32]) {
    for &value in values {
        writer.decimal(value, PLACES);
    }
}

/// Without the mount.
fn dress(writer: &mut Writer, outfit: Outfit) {
    writer.u16(outfit.look);
    if outfit.look == 0 {
        writer.u16(0);
        return;
    }
    for color in outfit.colors {
        writer.u8(color);
    }
    writer.u8(outfit.addons);
}

pub fn profile_base(
    writer: &mut Writer,
    (name, vocation, title): (&str, &str, &str),
    level: u16,
    outfit: Outfit,
    is_own: bool,
) {
    begin(writer, ProfilePage::Base);
    writer.text(name).text(vocation).u16(level);
    dress(writer, outfit);
    // Its own character also has the pages of the store and of titles.
    writer.bool(is_own).text(title);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GeneralPage {
    pub experience: u64,
    pub level: u16,
    pub level_progress: u16,
    pub experience_rate: u16,
    pub stamina_rate: u16,
    pub boosts: crate::BoostView,
    pub health: (u32, u32),
    pub mana: (u32, u32),
    pub soul: u8,
    pub stamina_minutes: u16,
    pub food_seconds: u16,
    pub training_minutes: u16,
    /// Current and base.
    pub speed: (u16, u16),
    /// Whole, base and free, in hundredths of an ounce.
    pub capacity: (u32, u32, u32),
    pub magic: crate::Skill,
    pub skills: [crate::Skill; 7],
    /// Magic levels for one element only, by its number.
    pub element_magic: Vec<(u8, i16)>,
}

/// The numbers the client gives to skills, in the order they are kept here.
pub const CLIENT_SKILLS: [u8; 7] = [11, 9, 8, 10, 7, 6, 13];
pub const CLIENT_MAGIC: u8 = 1;

pub fn profile_general(writer: &mut Writer, page: &GeneralPage) {
    begin(writer, ProfilePage::General);
    writer.u64(page.experience).u16(page.level);
    writer.u16(page.level_progress).u16(page.experience_rate);
    // Bonus of low levels and boost of the store.
    let boosts = &page.boosts;
    writer.u16(boosts.low_level).u16(boosts.store.0);
    writer.u16(page.stamina_rate);
    // Seconds left of the boost and whether it can be bought.
    writer.u16(boosts.store.1).bool(false);
    writer.u32(page.health.0).u32(page.health.1);
    writer.u32(page.mana.0).u32(page.mana.1).u8(page.soul);
    writer.u16(page.stamina_minutes).u16(page.food_seconds);
    writer.u16(page.training_minutes);
    writer.u16(page.speed.0).u16(page.speed.1);
    let (whole, base, free) = page.capacity;
    writer.u32(whole).u32(base).u32(free);
    let skills = CLIENT_SKILLS.into_iter().zip(page.skills);
    let skills: Vec<_> = [(CLIENT_MAGIC, page.magic)]
        .into_iter()
        .chain(skills)
        .collect();
    list(writer, &skills, |writer, &(number, skill)| {
        writer.u8(number).u16(skill.level).u16(skill.base);
        writer.u16(skill.loyal).u16(skill.progress);
    });
    list(writer, &page.element_magic, |writer, &(element, more)| {
        writer.u8(element).i16(more);
    });
    // Daily reward boost, its time, and the calendar bonus.
    writer.u16(boosts.daily.0).u16(boosts.daily.1);
    writer.u16(boosts.calendar);
}

/// Deaths, with their unix time.
pub fn profile_deaths(writer: &mut Writer, (page, pages): (u16, u16), deaths: &[(u32, String)]) {
    begin(writer, ProfilePage::Deaths);
    writer.u16(page).u16(pages);
    long_list(writer, deaths, |writer, (at, text)| {
        writer.u32(*at).text(text);
    });
}

/// Players it killed, with the unix time and whether it was justified.
pub fn profile_victims(
    writer: &mut Writer,
    (page, pages): (u16, u16),
    victims: &[(u32, String, bool)],
) {
    begin(writer, ProfilePage::Victims);
    writer.u16(page).u16(pages);
    long_list(writer, victims, |writer, (at, text, fair)| {
        writer.u32(*at).text(text).u8(u8::from(!fair));
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AchievementView<'a> {
    pub id: u16,
    pub at: u32,
    /// Name, description and grade, when the client does not know it.
    pub secret: Option<(&'a str, &'a str, u8)>,
}

/// `secrets` is how many secret ones exist.
/// ASSUMED(15.40): Canary sends the ones the player has here.
pub fn profile_achievements(
    writer: &mut Writer,
    points: u16,
    secrets: u16,
    own: &[AchievementView<'_>],
) {
    begin(writer, ProfilePage::Achievements);
    writer.u16(points).u16(secrets);
    long_list(writer, own, |writer, one| {
        writer.u16(one.id).u32(one.at).bool(one.secret.is_some());
        if let Some((name, description, grade)) = one.secret {
            writer.text(name).text(description).u8(grade);
        }
    });
}

/// A type, its tier if it can have one, and how many there are.
pub type AmountView = (u16, Option<u8>, u32);

/// What it carries, the store inbox, the stash, the depot and the inbox.
pub fn profile_belongings(writer: &mut Writer, lists: [&[AmountView]; 5]) {
    begin(writer, ProfilePage::Belongings);
    for amounts in lists {
        long_list(writer, amounts, |writer, &(type_id, tier, amount)| {
            writer.u16(type_id);
            if let Some(tier) = tier {
                writer.u8(tier);
            }
            writer.u32(amount);
        });
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LookView<'a> {
    pub number: u16,
    pub name: &'a str,
    /// Only for outfits.
    pub addons: u8,
    pub from_store: bool,
    pub is_worn: bool,
}

pub fn profile_looks(
    writer: &mut Writer,
    outfits: &[LookView<'_>],
    colors: [u8; 4],
    mounts: &[LookView<'_>],
    mount_colors: [u8; 4],
    familiars: &[LookView<'_>],
) {
    const STORE: u8 = 2;
    const WORN: u32 = 1000;
    begin(writer, ProfilePage::Looks);
    let origin = |look: &LookView<'_>| if look.from_store { STORE } else { 0 };
    let worn = |look: &LookView<'_>| if look.is_worn { WORN } else { 0 };
    long_list(writer, outfits, |writer, look| {
        writer.u16(look.number).text(look.name).u8(look.addons);
        writer.u8(origin(look)).u32(worn(look));
    });
    if !outfits.is_empty() {
        for color in colors {
            writer.u8(color);
        }
    }
    long_list(writer, mounts, |writer, look| {
        writer.u16(look.number).text(look.name).u8(origin(look));
        writer.u32(worn(look));
    });
    if !mounts.is_empty() {
        for color in mount_colors {
            writer.u8(color);
        }
    }
    long_list(writer, familiars, |writer, look| {
        writer.u16(look.number).text(look.name).u8(origin(look));
        writer.u32(worn(look));
    });
}

/// What it has from the store.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StorePage<'a> {
    pub blessings: Vec<(&'a str, u8)>,
    /// Places for preys opened beyond the usual ones.
    pub prey_places: u8,
    pub charm_expansion: bool,
    pub hirelings: u8,
    /// What they know, in the numbers of the client.
    pub jobs: Vec<u8>,
    /// Their clothes, and how many of each.
    pub dresses: Vec<(&'a str, u8)>,
}

pub fn profile_store(writer: &mut Writer, page: &StorePage<'_>) {
    begin(writer, ProfilePage::Store);
    // Seconds left of the experience boosts of the store and of the day.
    writer.u32(0).u32(0);
    list(writer, &page.blessings, |writer, &(name, amount)| {
        writer.text(name).u8(amount);
    });
    // Prey cards bought are not told apart from the others.
    writer.u8(page.prey_places).u8(0);
    // The expansion of weekly tasks and rewards collected at once.
    writer.bool(false).u8(0).bool(page.charm_expansion);
    writer.u8(page.hirelings);
    list(writer, &page.jobs, |writer, &job| {
        writer.u8(job);
    });
    list(writer, &page.dresses, |writer, &(name, amount)| {
        writer.text(name).u8(amount);
    });
    // Things for the house are not counted.
    writer.u16(0);
}

/// Something worn: slot, name, item, icons of its imbuements and its
/// properties.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WornView<'a> {
    pub slot: u8,
    pub name: &'a str,
    pub item: crate::ItemView,
    pub imbuements: Vec<u16>,
    pub about: Vec<(&'a str, String)>,
}

/// What is seen of a player who is looked at closely.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CloseView<'a> {
    pub name: &'a str,
    pub outfit: Outfit,
    pub worn: Vec<WornView<'a>>,
    pub about: Vec<(&'a str, String)>,
}

pub fn profile_inspection(writer: &mut Writer, view: &CloseView<'_>) {
    begin(writer, ProfilePage::Inspection);
    close_view(writer, view);
}

/// The same in a window of its own, for the player with this number.
pub fn player_inspection(writer: &mut Writer, player: u32, view: &CloseView<'_>) {
    const FROM_CYCLOPEDIA: u8 = 3;
    writer.u8(0x76).bool(true).u8(FROM_CYCLOPEDIA).u32(player);
    close_view(writer, view);
}

fn close_view(writer: &mut Writer, view: &CloseView<'_>) {
    let about_of = |writer: &mut Writer, about: &[(&str, String)]| {
        list(writer, about, |writer, (name, value)| {
            writer.text(name).text(value);
        });
    };
    list(writer, &view.worn, |writer, one| {
        writer.u8(one.slot).text(one.name).item(one.item);
        list(writer, &one.imbuements, |writer, &icon| {
            writer.u16(icon);
        });
        about_of(writer, &one.about);
    });
    writer.text(view.name);
    dress(writer, view.outfit);
    about_of(writer, &view.about);
}

/// What the account of a player has to show.
/// The page of an account that does not let itself be seen.
pub fn no_profile_badges(writer: &mut Writer) {
    begin(writer, ProfilePage::Badges);
    writer.bool(false);
}

pub fn profile_badges(
    writer: &mut Writer,
    is_premium: bool,
    loyalty: &str,
    badges: &[(u32, &str)],
) {
    begin(writer, ProfilePage::Badges);
    writer.bool(true).bool(true).bool(is_premium).text(loyalty);
    list(writer, badges, |writer, &(id, name)| {
        writer.u32(id).text(name);
    });
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TitleView<'a> {
    pub id: u8,
    pub name: &'a str,
    pub description: &'a str,
    pub permanent: bool,
    pub owned: bool,
}

pub fn profile_titles(writer: &mut Writer, shown: u8, titles: &[TitleView<'_>]) {
    begin(writer, ProfilePage::Titles);
    writer.u8(shown);
    list(writer, titles, |writer, title| {
        writer.u8(title.id).text(title.name).text(title.description);
        writer.bool(title.permanent).bool(title.owned);
    });
}

/// All fractions in ten thousandths.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct OffencePage {
    /// Total, base, equipment, imbuements, wheel, concoctions and events.
    pub critical_chance: [i32; 7],
    /// The same without events.
    pub critical_damage: [i32; 6],
    /// Total, equipment, imbuements, wheel and events.
    pub life_leech: [i32; 5],
    pub mana_leech: [i32; 5],
    /// Total, equipment, amplification, events and calendar.
    pub onslaught: [i32; 5],
    pub cleave: i32,
    /// Perfect shot at each distance.
    pub perfect_shot: [u16; 7],
    pub flat_bonus: u16,
    /// The most an attack does and the attack of the weapon.
    pub damage: u16,
    pub attack: u16,
    /// The skill it uses, as the client numbers it, with its level.
    pub skill: (u8, i16),
    pub element: u8,
    pub converted: (i32, u8),
    /// The chance to hit at each distance.
    pub accuracy: Vec<(u8, i32)>,
    pub mastery: MasteryPage,
}

/// What mastering a weapon adds.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MasteryPage {
    /// More damage to bosses and to creatures made stronger.
    pub powerful_foes: i32,
    pub beasts: Vec<(String, i32)>,
    pub element_critical_chance: Vec<(u8, i32)>,
    /// For runes and for common attacks.
    pub critical_chance: (i32, i32),
    pub element_critical_damage: Vec<(u8, i32)>,
    pub critical_damage: (i32, i32),
    /// Life and mana for each hit, then for each kill.
    pub gains: [u16; 4],
    /// A part of a skill added to common attacks, to spells and to healing:
    /// the skill, the part and how much it is.
    pub skill_parts: [Vec<(u8, i32, i32)>; 3],
    /// More damage to who is almost unhurt or almost dead, and the armor it
    /// goes through.
    pub strikes: [i32; 3],
    /// Resistances to elements that it ignores.
    pub pierced: Vec<(u8, i32)>,
}

pub fn profile_offence(writer: &mut Writer, page: &OffencePage) {
    begin(writer, ProfilePage::Offence);
    fractions(writer, &page.critical_chance);
    fractions(writer, &page.critical_damage);
    fractions(writer, &page.life_leech);
    fractions(writer, &page.mana_leech);
    fractions(writer, &page.onslaught);
    fractions(writer, &[page.cleave]);
    for damage in page.perfect_shot {
        writer.u16(damage);
    }
    // Total, from the level, and from elsewhere.
    writer.u16(page.flat_bonus).u16(page.flat_bonus).u16(0);
    writer
        .u16(page.damage)
        .u16(page.flat_bonus)
        .u16(page.attack);
    writer.u8(page.skill.0).i16(page.skill.1).i16(0);
    writer.u8(page.element);
    writer
        .decimal(page.converted.0, PLACES)
        .u8(page.converted.1);
    let part = |writer: &mut Writer, &(number, value): &(u8, i32)| {
        writer.u8(number).decimal(value, PLACES);
    };
    list(writer, &page.accuracy, part);
    let mastery = &page.mastery;
    fractions(writer, &[mastery.powerful_foes]);
    long_list(writer, &mastery.beasts, |writer, (name, more)| {
        writer.text(name).decimal(*more, PLACES);
    });
    list(writer, &mastery.element_critical_chance, part);
    fractions(
        writer,
        &[mastery.critical_chance.0, mastery.critical_chance.1],
    );
    list(writer, &mastery.element_critical_damage, part);
    fractions(
        writer,
        &[mastery.critical_damage.0, mastery.critical_damage.1],
    );
    for gain in mastery.gains {
        writer.u16(gain);
    }
    for one in &mastery.skill_parts {
        list(writer, one, |writer, &(skill, part, more)| {
            writer.u8(skill).decimal(part, PLACES).decimal(more, PLACES);
        });
    }
    fractions(writer, &mastery.strikes);
    list(writer, &mastery.pierced, part);
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DefencePage {
    /// Total, equipment, amplification, events, wheel and calendar.
    pub dodge: [i32; 6],
    /// More magic shield: total, flat and a part.
    pub magic_shield: (u32, u16, i32),
    pub reflection: u16,
    pub armor: u16,
    pub mantra: u16,
    /// Of the character and of what it holds.
    pub defense: (u16, u16),
    /// The skill it uses, with its level and what the wheel adds.
    pub skill: (u8, i16, u16),
    /// Total, equipment, defence, skill and wheel. The second and the last
    /// ones multiply.
    pub mitigation: [i32; 5],
    /// By element.
    pub resistances: Vec<(u8, i32)>,
}

pub fn profile_defence(writer: &mut Writer, page: &DefencePage) {
    begin(writer, ProfilePage::Defence);
    fractions(writer, &page.dodge);
    let (total, flat, part) = page.magic_shield;
    writer.u32(total).u16(flat).decimal(part, PLACES);
    writer.u16(page.reflection).u16(page.armor).u16(page.mantra);
    writer.u16(page.defense.0).u16(page.defense.1);
    writer.u8(page.skill.0).i16(page.skill.1).u16(page.skill.2);
    fractions(writer, &page.mitigation);
    list(writer, &page.resistances, |writer, &(element, value)| {
        const SHIELD: u8 = 4;
        writer.u8(SHIELD).u8(element).decimal(value, PLACES);
    });
}

/// A spell made better: its number, what about it and how much.
pub type Augment = (u16, u8, i32);

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MiscPage {
    /// Total, equipment, amplification, wheel, events and calendar.
    pub momentum: [i32; 6],
    /// Total, equipment, amplification, events and calendar.
    pub transcendence: [i32; 5],
    /// Total, equipment, events and calendar.
    pub amplification: [i32; 4],
    /// How many it has and how many there are.
    pub blessings: (u8, u8),
    /// Concoctions at work and the seconds each one has left.
    pub concoctions: Vec<(u16, u32)>,
    /// From the mastery of weapons, the wheel and equipment.
    pub augments: [Vec<Augment>; 3],
}

pub fn profile_misc(writer: &mut Writer, page: &MiscPage) {
    begin(writer, ProfilePage::Misc);
    fractions(writer, &page.momentum);
    fractions(writer, &page.transcendence);
    fractions(writer, &page.amplification);
    writer.u8(page.blessings.0).u8(page.blessings.1);
    list(writer, &page.concoctions, |writer, &(item, seconds)| {
        writer.u16(item).u8(0).u8(0).u32(seconds);
    });
    // Special food at work.
    writer.u8(0);
    for augments in &page.augments {
        list(writer, augments, |writer, &(spell, kind, value)| {
            writer.u16(spell).u8(kind).decimal(value, PLACES);
        });
    }
}

/// What someone wants to see of the rankings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankingRequest {
    /// The page where it is, instead of the one it asks for.
    pub own: bool,
    pub category: u8,
    /// A base vocation as the client numbers it, or everyone.
    pub vocation: Option<u8>,
    /// Empty for every world, and "OWN" for the one the player is in.
    pub world: String,
    pub world_types: Vec<u8>,
    pub battleye: u8,
    pub page: u16,
    pub entries: u8,
}

const EVERY_VOCATION: u32 = u32::MAX;

impl RankingRequest {
    pub(crate) fn read(reader: &mut Reader<'_>) -> Result<Self, WireError> {
        let kind = reader.u8()?;
        let category = reader.u8()?;
        let vocation = match reader.u32()? {
            EVERY_VOCATION => None,
            number => Some(u8::try_from(number).map_err(|_| WireError::InvalidValue)?),
        };
        let world = reader.text()?;
        let count = reader.u8()?;
        let world_types = (0..count).map(|_| reader.u8());
        let world_types = world_types.collect::<Result<_, _>>()?;
        let battleye = reader.u8()?;
        let page = if kind == 0 { reader.u16()? } else { 1 };
        Ok(Self {
            own: kind != 0,
            category,
            vocation,
            world,
            world_types,
            battleye,
            page,
            entries: reader.u8()?,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankedView<'a> {
    pub rank: u32,
    pub name: &'a str,
    pub vocation: u8,
    pub level: u16,
    pub is_own: bool,
    pub points: u64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RankingView<'a> {
    pub world: &'a str,
    pub vocations: &'a [(u8, &'a str)],
    pub categories: &'a [(u8, &'a str)],
    pub pages: u16,
    pub list: Vec<RankedView<'a>>,
    /// Its own row, when it asked for it.
    pub own_row: Option<u8>,
    /// How the client calls the points: 0 for a skill level, 1 for points.
    pub points_kind: u8,
    /// Unix time when the ranking was made.
    pub made_at: u32,
}

pub fn no_ranking(writer: &mut Writer) {
    writer.u8(0xB1).u8(1);
}

pub fn ranking(writer: &mut Writer, asked: &RankingRequest, view: &RankingView<'_>) {
    writer.u8(0xB1).u8(0);
    writer.u8(1).text(view.world);
    writer.text(if asked.world.is_empty() {
        ""
    } else {
        view.world
    });
    list(writer, &asked.world_types, |writer, &kind| {
        writer.u8(kind);
    });
    writer.u8(asked.battleye);
    let everyone = (EVERY_VOCATION, "(all)");
    let vocations = view.vocations.iter();
    let vocations = vocations.map(|&(number, name)| (u32::from(number), name));
    let vocations: Vec<_> = [everyone].into_iter().chain(vocations).collect();
    list(writer, &vocations, |writer, &(number, name)| {
        writer.u32(number).text(name);
    });
    writer.u32(asked.vocation.map_or(EVERY_VOCATION, u32::from));
    list(writer, view.categories, |writer, &(number, name)| {
        writer.u8(number).text(name);
    });
    writer.u8(asked.category).u16(asked.page).u16(view.pages);
    list(writer, &view.list, |writer, one| {
        // Titles of loyalty belong to accounts, which are not kept here.
        writer.u32(one.rank).text(one.name).text("");
        writer.u8(one.vocation).text(view.world).u16(one.level);
        writer.bool(one.is_own).u64(one.points);
    });
    writer.u8(view.own_row.unwrap_or(u8::MAX));
    // No column for titles of loyalty.
    writer.bool(false).u8(view.points_kind).u32(view.made_at);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn length(write: impl FnOnce(&mut Writer)) -> usize {
        let mut writer = Writer::default();
        write(&mut writer);
        writer.into_bytes().len()
    }

    /// Sizes from the layouts of the 15.40 client (`CYCLOPEDIACHARACTERINFO`),
    /// where a fraction takes 5 bytes. The first 3 bytes are always the same.
    #[test]
    fn pages_have_the_size_the_client_reads() {
        let general = 8 + 7 * 2 + 1 + 4 * 4 + 1 + 5 * 2 + 3 * 4 + 1 + 8 * 9 + 1 + 3 * 2;
        let page = GeneralPage::default();
        assert_eq!(length(|w| profile_general(w, &page)), 3 + general);
        let attack = 13 * 2 + 1 + 2 * 2 + 1 + 5 + 1;
        // 29 fractions, the attack, the accuracy and what mastery adds.
        let mastery = 5 + 2 + 1 + 2 * 5 + 1 + 2 * 5 + 4 * 2 + 3 + 3 * 5 + 1;
        let offence = 29 * 5 + attack + 1 + mastery;
        let page = OffencePage::default();
        assert_eq!(length(|w| profile_offence(w, &page)), 3 + offence);
        let mastery = MasteryPage {
            beasts: vec![("Bird".into(), 100)],
            element_critical_chance: vec![(1, 100)],
            skill_parts: [vec![(9, 500, 5)], vec![], vec![(9, 500, 5); 2]],
            pierced: vec![(1, 100)],
            ..MasteryPage::default()
        };
        let page = OffencePage { mastery, ..page };
        let more = (2 + 4 + 5) + 6 + 3 * 11 + 6;
        assert_eq!(length(|w| profile_offence(w, &page)), 3 + offence + more);
        let defence = 6 * 5 + 4 + 2 + 5 + 5 * 2 + 1 + 2 + 2 + 5 * 5 + 1;
        let page = DefencePage::default();
        assert_eq!(length(|w| profile_defence(w, &page)), 3 + defence);
        let misc = 15 * 5 + 2 + 2 + 3;
        let page = MiscPage::default();
        assert_eq!(length(|w| profile_misc(w, &page)), 3 + misc);
        let store = 2 * 4 + 1 + 5 + 3 + 2;
        let page = StorePage::default();
        assert_eq!(length(|w| profile_store(w, &page)), 3 + store);
        let page = StorePage {
            hirelings: 2,
            jobs: vec![0, 3],
            dresses: vec![("Hydra Dress", 1)],
            ..page
        };
        let mut writer = Writer::default();
        profile_store(&mut writer, &page);
        let end = [&[2, 2, 0, 3, 1, 11, 0][..], b"Hydra Dress", &[1, 0, 0]].concat();
        assert!(writer.as_bytes().ends_with(&end));
        assert_eq!(length(|w| profile_badges(w, true, "", &[])), 3 + 3 + 2 + 1);
        let badges = [(9, "Hero")];
        assert_eq!(
            length(|w| profile_badges(w, true, "Sage", &badges)),
            3 + 3 + 6 + 1 + 4 + 6
        );
        assert_eq!(
            length(|w| profile_belongings(w, [&[], &[(1, None, 1)], &[(1, Some(1), 1)], &[], &[]])),
            3 + 5 * 2 + 6 + 7
        );
        let look = LookView {
            number: 1,
            name: "",
            addons: 0,
            from_store: false,
            is_worn: true,
        };
        let looks = (2 + 2 + 2 + 1 + 1 + 4 + 4) + (2 + 2 + 2 + 1 + 4 + 4) + (2 + 2 + 2 + 1 + 4);
        assert_eq!(
            length(|w| profile_looks(w, &[look], [0; 4], &[look], [0; 4], &[look])),
            3 + looks
        );
    }

    #[test]
    fn a_ranking_has_the_exact_bytes() {
        let mut reader = Reader::new(&[0, 14, 255, 255, 255, 255, 0, 0, 1, 2, 255, 1, 0, 20]);
        let asked = RankingRequest::read(&mut reader).unwrap();
        assert_eq!((asked.category, asked.page, asked.entries), (14, 1, 20));
        let view = RankingView {
            world: "K",
            vocations: &[(1, "k")],
            categories: &[(14, "B")],
            pages: 1,
            list: vec![RankedView {
                rank: 1,
                name: "A",
                vocation: 11,
                level: 8,
                is_own: true,
                points: 5,
            }],
            own_row: None,
            points_kind: 1,
            made_at: 9,
        };
        let mut writer = Writer::default();
        ranking(&mut writer, &asked, &view);
        let expected = [
            &[0xB1, 0, 1, 1, 0, b'K', 0, 0, 1, 2, 255, 2][..],
            &[255, 255, 255, 255, 5, 0, b'(', b'a', b'l', b'l', b')'],
            &[1, 0, 0, 0, 1, 0, b'k', 255, 255, 255, 255],
            &[1, 14, 1, 0, b'B', 14, 1, 0, 1, 0, 1],
            &[1, 0, 0, 0, 1, 0, b'A', 0, 0, 11, 1, 0, b'K', 8, 0, 1],
            &[5, 0, 0, 0, 0, 0, 0, 0, 255, 0, 1, 9, 0, 0, 0],
        ]
        .concat();
        assert_eq!(writer.into_bytes(), expected);
    }

    #[test]
    fn requests_of_pages_are_read() {
        let mut reader = Reader::new(&[0, 0, 0, 0, 3, 10, 0, 2, 0]);
        let asked = ProfileRequest::read(&mut reader).unwrap();
        assert_eq!(asked.page, ProfilePage::Deaths);
        assert_eq!(asked.part, (10, 2));
        let mut reader = Reader::new(&[0, 0, 0, 0, 2]);
        assert!(ProfileRequest::read(&mut reader).is_err());
    }
}
