// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Item types: what the client file says about each item, plus the rules the
//! community `items.xml` adds.

use std::{borrow::Cow, collections::HashSet, str::FromStr};

use hashbrown::HashMap;
use kinetix_core::Direction;
use quick_xml::{Reader, events::BytesStart, events::Event};
use rustc_hash::FxBuildHasher;
use thiserror::Error;

use crate::{
    gear::Gear,
    notes::Notes,
    protobuf::{Fields, Malformed},
};

#[derive(Debug, Error)]
pub enum ItemsError {
    #[error("the appearances file is damaged")]
    Appearances(#[from] Malformed),
    #[error("item id {0} is out of range")]
    IdOutOfRange(u64),
    #[error("item {id}: value {value} is out of range")]
    ValueOutOfRange { id: u16, value: u64 },
    #[error("invalid items file at byte {position}: {reason}")]
    Xml { position: u64, reason: String },
}

/// What the client expects right after the item id.
///
/// The client picks one from its own item data and never more than one, in the
/// order used here. Sending anything else shifts the rest of the message.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Extra {
    #[default]
    Nothing,
    Count,
    Fluid,
    Container,
    Podium,
    Tier,
    Charges,
    Duration,
    DecorationKit,
}

/// Where an item sits in the stack of a tile, from the bottom up.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum Layer {
    Ground,
    Border,
    Bottom,
    Top,
    /// Above creatures; the latest one placed comes first.
    #[default]
    Loose,
}

/// Where a tile takes whoever steps on it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum FloorChange {
    Down,
    North,
    South,
    East,
    West,
    /// Two tiles south.
    SouthAlt,
    /// Two tiles east.
    EastAlt,
}

impl FloorChange {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "down" => Self::Down,
            "north" => Self::North,
            "south" => Self::South,
            "east" => Self::East,
            "west" => Self::West,
            "southalt" => Self::SouthAlt,
            "eastalt" => Self::EastAlt,
            _ => return None,
        })
    }
}

/// How an item is worn.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Wear {
    /// In this body slot.
    Slot(u8),
    /// In the weapon hand, leaving nothing for the other one.
    BothHands,
}

/// What matters about weapons when putting them on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Weapon {
    #[default]
    None,
    Ammunition,
    /// Bows and crossbows, the only ones that go with a quiver.
    Distance,
    Other,
}

/// What an item is for, when something treats it apart from the others.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Role {
    #[default]
    None,
    Bed,
    Carpet,
    Corpse,
    Depot,
    Door,
    Dummy,
    Field,
    Key,
    Ladder,
    Mailbox,
    RewardChest,
    Rune,
    Teleport,
    Trash,
}

impl Role {
    fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "bed" => Self::Bed,
            "carpet" => Self::Carpet,
            "depot" => Self::Depot,
            "door" => Self::Door,
            "dummy" => Self::Dummy,
            "magicfield" => Self::Field,
            "key" => Self::Key,
            "ladder" => Self::Ladder,
            "mailbox" => Self::Mailbox,
            "rewardchest" => Self::RewardChest,
            "rune" => Self::Rune,
            "teleport" => Self::Teleport,
            "trashholder" => Self::Trash,
            _ => return None,
        })
    }
}

/// What an item turns into by itself.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Decay {
    pub seconds: u32,
    /// Nothing, when it vanishes.
    pub into: Option<u16>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ItemType {
    /// Only for grounds: how slow it is to walk on.
    pub ground_speed: u16,
    pub extra: Extra,
    pub layer: Layer,
    pub floor_change: Option<FloorChange>,
    /// Nobody can walk through it.
    pub blocks: bool,
    /// Players cannot move it.
    pub fixed: bool,
    /// Path finding goes around it.
    pub avoided: bool,
    pub blocks_sight: bool,
    /// High enough to help climbing when piled up.
    pub raised: bool,
    /// Who looks at it sees what is below.
    pub overlooked: bool,
    /// Players can carry it.
    pub takeable: bool,
    pub wear: Option<Wear>,
    pub weapon: Weapon,
    /// Holds ammunition only.
    pub quiver: bool,
    /// Can be packed into a decoration kit, to be moved to another place.
    pub packs: bool,
    pub role: Role,
    /// Used by pointing it at something else.
    pub aimed: bool,
    /// Places inside, when it is a container.
    pub capacity: u8,
    /// Of a single one, in hundredths of an ounce.
    pub weight: u32,
    /// The type it is traded as in the market; zero if it is not.
    pub ware: u16,
    /// Of the market and of loot, as the client numbers it; zero for none.
    pub category: u8,
    /// How far the forge can take it; zero for what it does not take.
    pub classification: u8,
}

impl ItemType {
    #[must_use]
    pub fn stackable(&self) -> bool {
        self.extra == Extra::Count
    }

    /// Destroys what is thrown on it.
    #[must_use]
    pub fn swallows(&self) -> bool {
        self.role == Role::Trash
    }

    /// A container whose contents belong to a system of their own, such as the
    /// depot. It must not be used as a common one.
    #[must_use]
    pub fn reserved(&self) -> bool {
        matches!(self.role, Role::Depot | Role::Mailbox | Role::RewardChest)
    }

    #[must_use]
    pub fn is_container(&self) -> bool {
        self.extra == Extra::Container
    }
}

/// One of the two halves of a bed.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Bed {
    /// The half where the head goes.
    pub is_pillow: bool,
    /// The type of the other half, and where it is.
    pub partner: u16,
    pub toward: Direction,
    /// What it looks like with a woman and with a man in it.
    pub taken: [u16; 2],
    /// What it was before someone lay down; nothing for a bed that is free.
    pub free: Option<u16>,
}

/// Something that can be read.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Paper {
    pub writable: bool,
    /// Most characters it takes.
    pub limit: u16,
    /// What it turns into once written.
    pub becomes: Option<u16>,
}

/// Every item type, by id.
#[derive(Clone, Debug, Default)]
pub struct ItemTypes {
    types: Vec<Option<ItemType>>,
    names: HashMap<u16, Box<str>, FxBuildHasher>,
    /// Those named with something other than "a".
    articles: HashMap<u16, Box<str>, FxBuildHasher>,
    /// Names for several that do not follow the common rules.
    plurals: HashMap<u16, Box<str>, FxBuildHasher>,
    /// How many times a new one can be used, for those that wear out.
    charges: HashMap<u16, u16, FxBuildHasher>,
    /// Few types change by themselves, so this is kept apart.
    decays: HashMap<u16, Decay, FxBuildHasher>,
    /// Types whose time stands still and is not lost.
    pauses: HashSet<u16, FxBuildHasher>,
    /// What few types turn into when put on.
    worn_forms: HashMap<u16, u16, FxBuildHasher>,
    /// And those back into what they were, when taken off.
    kept_forms: HashMap<u16, u16, FxBuildHasher>,
    /// What few types do in a fight.
    gear: HashMap<u16, Box<Gear>, FxBuildHasher>,
    notes: HashMap<u16, Box<Notes>, FxBuildHasher>,
    papers: HashMap<u16, Paper, FxBuildHasher>,
    /// What mastering a weapon teaches, by its number in the list of those.
    proficiencies: HashMap<u16, u16, FxBuildHasher>,
    beds: HashMap<u16, Bed, FxBuildHasher>,
    /// How well one trains with each dummy, in percent.
    dummies: HashMap<u16, u16, FxBuildHasher>,
}

impl ItemTypes {
    /// Reads the appearances file of the client.
    ///
    /// # Errors
    /// Fails if the file is damaged.
    pub fn from_appearances(file: &[u8]) -> Result<Self, ItemsError> {
        const OBJECT: u64 = 1;
        let mut items = Self::default();
        for field in Fields::new(file) {
            let (OBJECT, object) = field? else { continue };
            let mut id = 0;
            let mut flags = None;
            let mut name = Cow::default();
            for field in object.message()? {
                match field? {
                    (1, value) => id = value.number()?,
                    (3, value) => flags = Some(value.message()?),
                    (4, value) => name = String::from_utf8_lossy(value.bytes()?),
                    _ => {}
                }
            }
            let id = u16::try_from(id).map_err(|_| ItemsError::IdOutOfRange(id))?;
            if let Some(flags) = flags {
                if flags.clone().any(|flag| matches!(flag, Ok((10 | 11, _)))) {
                    items.papers.insert(id, Paper::default());
                }
                if let Some(number) = read_proficiency(id, flags.clone())? {
                    items.proficiencies.insert(id, number);
                }
                items.insert(id, read_flags(id, flags)?);
                if !name.is_empty() {
                    items.names.insert(id, name.into());
                }
            }
        }
        items.types.shrink_to_fit();
        items.names.shrink_to_fit();
        Ok(items)
    }

    pub fn insert(&mut self, id: u16, item: ItemType) {
        let index = usize::from(id);
        if self.types.len() <= index {
            self.types.resize(index + 1, None);
        }
        if let Some(slot) = self.types.get_mut(index) {
            *slot = Some(item);
        }
    }

    #[must_use]
    pub fn get(&self, id: u16) -> Option<&ItemType> {
        self.types.get(usize::from(id))?.as_ref()
    }

    /// Name without an article; empty if nobody named it.
    #[must_use]
    pub fn name(&self, id: u16) -> &str {
        self.names.get(&id).map_or("", |name| name)
    }

    /// The word before the name: "a", "an", "the" or nothing.
    #[must_use]
    pub fn article(&self, id: u16) -> &str {
        self.articles.get(&id).map_or("a", |article| article)
    }

    /// The name for several of them.
    #[must_use]
    pub fn plural(&self, id: u16) -> Cow<'_, str> {
        match self.plurals.get(&id) {
            Some(plural) => Cow::Borrowed(plural),
            None => plural_of(self.name(id)),
        }
    }

    /// How many times a new one can be used; zero if it does not wear out.
    #[must_use]
    pub fn charges(&self, id: u16) -> u16 {
        self.charges.get(&id).copied().unwrap_or(0)
    }

    /// The first type with a name, in any case.
    #[must_use]
    pub fn find_by_name(&self, name: &str) -> Option<u16> {
        self.names
            .iter()
            .filter(|(_, known)| known.eq_ignore_ascii_case(name))
            .map(|(&id, _)| id)
            .min()
    }

    #[must_use]
    pub fn decay(&self, id: u16) -> Option<Decay> {
        // Without a time it only turns into the other when something says so.
        self.decays
            .get(&id)
            .copied()
            .filter(|decay| decay.seconds > 0)
    }

    /// What a type is while someone wears it. Most stay the same.
    #[must_use]
    pub fn worn_form(&self, id: u16) -> u16 {
        self.known_form(&self.worn_forms, id)
    }

    /// What a type is while nobody wears it.
    #[must_use]
    pub fn kept_form(&self, id: u16) -> u16 {
        self.known_form(&self.kept_forms, id)
    }

    fn known_form(&self, forms: &HashMap<u16, u16, FxBuildHasher>, id: u16) -> u16 {
        let form = forms.get(&id).copied();
        form.filter(|&form| self.get(form).is_some()).unwrap_or(id)
    }

    /// Whether its time stands still, to go on later.
    #[must_use]
    pub fn pauses(&self, id: u16) -> bool {
        self.pauses.contains(&id)
    }

    /// Seconds a new one lasts in use, for what does not last forever.
    #[must_use]
    pub fn lifetime(&self, id: u16) -> Option<u32> {
        self.decay(self.worn_form(id)).map(|decay| decay.seconds)
    }

    /// What it does in a fight, if anything.
    #[must_use]
    pub fn gear(&self, id: u16) -> Option<&Gear> {
        self.gear.get(&id).map(|gear| &**gear)
    }

    /// Sets what a type does in a fight.
    pub fn set_gear(&mut self, id: u16, gear: Gear) {
        self.gear.insert(id, Box::new(gear));
    }

    /// What is told to who looks at it, if it is more than the name.
    #[must_use]
    pub fn notes(&self, id: u16) -> Option<&Notes> {
        self.notes.get(&id).map(|notes| &**notes)
    }

    /// Sets what is told about a type.
    pub fn set_notes(&mut self, id: u16, notes: Notes) {
        self.notes.insert(id, Box::new(notes));
    }

    /// Whether it can be read, and written on.
    #[must_use]
    pub fn paper(&self, id: u16) -> Option<Paper> {
        self.papers.get(&id).copied()
    }

    pub fn set_paper(&mut self, id: u16, paper: Paper) {
        self.papers.insert(id, paper);
    }

    /// The number of what mastering a weapon teaches.
    #[must_use]
    pub fn proficiency(&self, id: u16) -> Option<u16> {
        self.proficiencies.get(&id).copied()
    }

    pub fn set_proficiency(&mut self, id: u16, number: u16) {
        self.proficiencies.insert(id, number);
    }

    /// What one can train with, and how well, in percent.
    pub fn dummies(&self) -> impl Iterator<Item = (u16, u16)> {
        self.dummies.iter().map(|(&id, &rate)| (id, rate))
    }

    /// What is known about half of a bed.
    #[must_use]
    pub fn bed(&self, id: u16) -> Option<Bed> {
        self.beds.get(&id).copied()
    }

    /// Takes one line of `items.xml` about beds.
    fn read_bed(&mut self, id: u16, key: &str, value: &str) -> Result<(), String> {
        const WOMAN: usize = 0;
        const MAN: usize = 1;
        let one_look = |bed: &mut Bed, own: usize| -> Result<(), String> {
            let look = parse(value)?;
            // Many look the same with anyone, and say it only once.
            for (index, taken) in bed.taken.iter_mut().enumerate() {
                if index == own || *taken == 0 {
                    *taken = look;
                }
            }
            Ok(())
        };
        match key {
            "bedpart" => {
                self.beds.entry(id).or_default().is_pillow =
                    value.trim().eq_ignore_ascii_case("pillow");
            }
            "bedpartof" => self.beds.entry(id).or_default().partner = parse(value)?,
            "partnerdirection" => {
                self.beds.entry(id).or_default().toward =
                    match value.trim().to_ascii_lowercase().as_str() {
                        "north" => Direction::North,
                        "east" => Direction::East,
                        "south" => Direction::South,
                        "west" => Direction::West,
                        other => return Err(format!("no bed goes to '{other}'")),
                    };
            }
            "femaletransformto" => one_look(self.beds.entry(id).or_default(), WOMAN)?,
            "maletransformto" => one_look(self.beds.entry(id).or_default(), MAN)?,
            _ => {}
        }
        Ok(())
    }

    /// Tells each bed with someone in it what it is without. The file only
    /// says the way in; the client says which ones nobody can move, and those
    /// are the ones in use.
    fn pair_beds(&mut self) {
        let is_free = |id: u16| self.get(id).is_some_and(|kind| !kind.fixed);
        let free = self.beds.iter().filter(|&(&id, _)| is_free(id));
        let pairs: Vec<_> = free
            .flat_map(|(&id, bed)| bed.taken.map(|taken| (taken, id)))
            .filter(|&(taken, _)| !is_free(taken))
            .collect();
        for (taken, id) in pairs {
            if let Some(bed) = self.beds.get_mut(&taken) {
                bed.free = Some(id);
            }
        }
    }

    /// Takes one line of `items.xml` about writing.
    fn read_paper(&mut self, id: u16, key: &str, value: &str) -> Result<(), String> {
        let is_set = !matches!(value.trim(), "" | "0" | "false");
        match key {
            "readable" if is_set => {
                self.papers.entry(id).or_default();
            }
            "writeable" if is_set => self.papers.entry(id).or_default().writable = true,
            "maxtextlen" => self.papers.entry(id).or_default().limit = parse(value)?,
            "writeonceitemid" => {
                let into = parse(value)?;
                self.papers.entry(id).or_default().becomes = Some(into).filter(|&it| it > 0);
            }
            _ => {}
        }
        Ok(())
    }

    #[must_use]
    pub fn count(&self) -> usize {
        self.types.iter().flatten().count()
    }

    /// Adds the rules of the community `items.xml`. Items the client does not
    /// know are ignored: they could never be shown.
    ///
    /// # Errors
    /// Fails on malformed XML or on a value that makes no sense.
    pub fn apply_xml(&mut self, file: &[u8]) -> Result<(), ItemsError> {
        // The editors write Latin-1, though nothing the server needs uses it.
        let text = match std::str::from_utf8(file) {
            Ok(text) => Cow::Borrowed(text),
            Err(_) => file.iter().copied().map(char::from).collect(),
        };
        let mut reader = Reader::from_str(&text);
        let mut ids = 0..=0;
        loop {
            let event = reader.read_event().map_err(|error| ItemsError::Xml {
                position: reader.error_position(),
                reason: error.to_string(),
            })?;
            let result = match &event {
                Event::Eof => {
                    self.pair_beds();
                    return Ok(());
                }
                Event::Start(tag) | Event::Empty(tag) => self.apply_tag(tag, &mut ids),
                _ => Ok(()),
            };
            result.map_err(|reason| ItemsError::Xml {
                position: reader.buffer_position(),
                reason,
            })?;
        }
    }

    fn apply_tag(
        &mut self,
        tag: &BytesStart<'_>,
        ids: &mut std::ops::RangeInclusive<u16>,
    ) -> Result<(), String> {
        match tag.name().as_ref() {
            "item" => {
                *ids = match attribute(tag, "id")? {
                    Some(id) => {
                        let id = parse_id(&id)?;
                        id..=id
                    }
                    None => {
                        let from = attribute(tag, "fromid")?.ok_or("item without id")?;
                        let to = attribute(tag, "toid")?.ok_or("fromid without toid")?;
                        parse_id(&from)?..=parse_id(&to)?
                    }
                };
                // The client names most items; this fills the gaps.
                // What is named without one has none, as "steel boots".
                let named = attribute(tag, "name")?.is_some_and(|name| !name.is_empty());
                let article = attribute(tag, "article")?.or_else(|| named.then(String::new));
                if let Some(article) = article.filter(|it| it != "a") {
                    for id in ids.clone() {
                        self.articles.insert(id, article.as_str().into());
                    }
                }
                if let Some(plural) = attribute(tag, "plural")?.filter(|it| !it.is_empty()) {
                    for id in ids.clone() {
                        self.plurals.insert(id, plural.as_str().into());
                    }
                }
                if let Some(name) = attribute(tag, "name")?.filter(|name| !name.is_empty()) {
                    for id in ids.clone() {
                        if self.get(id).is_some() {
                            let entry = self.names.entry(id);
                            entry.or_insert_with(|| name.as_str().into());
                        }
                    }
                }
            }
            "attribute" => {
                let key = attribute(tag, "key")?.unwrap_or_default();
                let value = attribute(tag, "value")?.unwrap_or_default();
                if key.eq_ignore_ascii_case("charges") {
                    let charges = parse(&value)?;
                    self.charges.extend(ids.clone().map(|id| (id, charges)));
                }
                if key.eq_ignore_ascii_case("proficiency") {
                    let number = parse(&value)?;
                    let ids = ids.clone().map(|id| (id, number));
                    self.proficiencies.extend(ids);
                }
                match key.to_ascii_lowercase().as_str() {
                    // It comes inside the line that says it is a dummy.
                    "rate" => {
                        let rate = parse(&value)?;
                        for id in ids.clone() {
                            if self.get(id).is_some_and(|kind| kind.role == Role::Dummy) {
                                self.dummies.insert(id, rate);
                            }
                        }
                    }
                    "stopduration" if value.trim() == "1" => self.pauses.extend(ids.clone()),
                    "transformequipto" => {
                        let worn = parse(&value)?;
                        for id in ids.clone() {
                            self.worn_forms.insert(id, worn);
                            // Some forget to say the way back.
                            self.kept_forms.entry(worn).or_insert(id);
                        }
                    }
                    "transformdeequipto" => {
                        let kept = parse(&value)?;
                        self.kept_forms.extend(ids.clone().map(|id| (id, kept)));
                    }
                    _ => {}
                }
                if let Some(change) = DecayRule::parse(&key, &value)? {
                    for id in ids.clone() {
                        let decay = self.decays.entry(id).or_insert(Decay {
                            seconds: 0,
                            into: None,
                        });
                        match change {
                            DecayRule::After(seconds) => decay.seconds = seconds,
                            DecayRule::Into(id) => decay.into = id,
                        }
                    }
                }
                let mut gear = self.gear.remove(ids.start()).unwrap_or_default();
                gear.read(&key.to_ascii_lowercase(), &value)?;
                if *gear != Gear::default() {
                    for id in ids.clone() {
                        self.gear.insert(id, gear.clone());
                    }
                }
                let mut notes = self.notes.remove(ids.start()).unwrap_or_default();
                notes.read(&key.to_ascii_lowercase(), &value)?;
                if *notes != Notes::default() {
                    for id in ids.clone() {
                        self.notes.insert(id, notes.clone());
                    }
                }
                for id in ids.clone() {
                    self.read_paper(id, &key.to_ascii_lowercase(), &value)?;
                    self.read_bed(id, &key.to_ascii_lowercase(), &value)?;
                }
                if let Some(rule) = Rule::parse(&key, &value)? {
                    for id in ids.clone() {
                        if let Some(Some(item)) = self.types.get_mut(usize::from(id)) {
                            rule.apply(item);
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}

/// Name of several things from the name of one: "vials of blood".
fn plural_of(name: &str) -> Cow<'_, str> {
    const SAME: [&str; 8] = [
        "grass", "moss", "rubbish", "trash", "pottery", "energy", "beef", "floss",
    ];
    const IRREGULAR: [(&str, &str); 6] = [
        ("leaf", "leaves"),
        ("hoof", "hooves"),
        ("knife", "knives"),
        ("tooth", "teeth"),
        ("foot", "feet"),
        ("man", "men"),
    ];
    // What comes after these only tells more about the thing.
    const AFTER: [&str; 6] = [" (", " of ", " with ", " for ", " in ", " to "];
    let end = AFTER.iter().filter_map(|word| name.find(word)).min();
    let (thing, rest) = name.split_at(end.unwrap_or(name.len()));
    let word = thing.rsplit(' ').next().unwrap_or_default();
    let is_plural = thing.starts_with("some ") || word.ends_with('s') && !word.ends_with("ss");
    if word.is_empty() || is_plural || word.ends_with("fish") || SAME.contains(&word) {
        return Cow::Borrowed(name);
    }
    let irregular = IRREGULAR
        .iter()
        .find_map(|(one, many)| Some((thing.strip_suffix(one)?, many)));
    Cow::Owned(if let Some((start, many)) = irregular {
        format!("{start}{many}{rest}")
    } else if let Some(start) = thing
        .strip_suffix('y')
        .filter(|start| !start.ends_with(['a', 'e', 'i', 'o', 'u']))
    {
        format!("{start}ies{rest}")
    } else if ["s", "x", "z", "ch", "sh"]
        .iter()
        .any(|it| thing.ends_with(it))
    {
        format!("{thing}es{rest}")
    } else {
        format!("{thing}s{rest}")
    })
}

/// The two halves of a [`Decay`], which come in separate lines.
#[derive(Clone, Copy)]
enum DecayRule {
    After(u32),
    Into(Option<u16>),
}

impl DecayRule {
    fn parse(key: &str, value: &str) -> Result<Option<Self>, String> {
        Ok(Some(match key.to_ascii_lowercase().as_str() {
            "duration" => Self::After(parse(value)?),
            // Zero and -1 both mean that nothing is left.
            "decayto" => Self::Into(
                u16::try_from(parse::<i32>(value)?)
                    .ok()
                    .filter(|&id| id > 0),
            ),
            _ => return Ok(None),
        }))
    }
}

/// One line of `items.xml` that matters to the server.
#[derive(Clone, Copy)]
enum Rule {
    FloorChange(FloorChange),
    Weight(u32),
    Capacity(u8),
    Weapon(Weapon),
    Wear(Wear),
    Quiver,
    Role(Role),
    Fixed(bool),
    BlocksSight(bool),
}

impl Rule {
    fn parse(key: &str, value: &str) -> Result<Option<Self>, String> {
        /// Shields go in the right hand.
        const RIGHT_HAND: u8 = 5;
        let flag = || match value {
            "0" => Ok(false),
            "1" => Ok(true),
            _ => Err(format!("{key} is neither 0 nor 1")),
        };
        let value = value.to_ascii_lowercase();
        Ok(Some(match key.to_ascii_lowercase().as_str() {
            "floorchange" => {
                Self::FloorChange(FloorChange::parse(&value).ok_or("unknown floorchange")?)
            }
            // One item in the file weighs less than nothing, by mistake.
            "weight" => Self::Weight(parse::<i64>(&value)?.try_into().unwrap_or(0)),
            "containersize" => Self::Capacity(parse(&value)?),
            "weapontype" => Self::Weapon(match value.as_str() {
                "ammunition" | "ammo" => Weapon::Ammunition,
                "distance" => Weapon::Distance,
                _ => Weapon::Other,
            }),
            "slottype" => Self::Wear(match value.as_str() {
                "two-handed" => Wear::BothHands,
                "right-hand" => Wear::Slot(RIGHT_HAND),
                _ => return Ok(None),
            }),
            "primarytype" if value == "quivers" => Self::Quiver,
            "type" => match Role::parse(&value) {
                Some(role) => Self::Role(role),
                None => return Ok(None),
            },
            "movable" | "moveable" => Self::Fixed(!flag()?),
            "blockprojectile" => Self::BlocksSight(flag()?),
            _ => return Ok(None),
        }))
    }

    fn apply(self, item: &mut ItemType) {
        match self {
            Self::FloorChange(change) => item.floor_change = Some(change),
            Self::Weight(weight) => item.weight = weight,
            Self::Capacity(capacity) => item.capacity = capacity,
            Self::Weapon(weapon) => item.weapon = weapon,
            Self::Wear(wear) => item.wear = Some(wear),
            Self::Quiver => item.quiver = true,
            Self::Role(role) => item.role = role,
            Self::Fixed(fixed) => item.fixed = fixed,
            Self::BlocksSight(blocks) => item.blocks_sight = blocks,
        }
    }
}

fn attribute(tag: &BytesStart<'_>, name: &str) -> Result<Option<String>, String> {
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        if attribute.key.as_ref() == name {
            return Ok(Some(attribute.value.into_owned()));
        }
    }
    Ok(None)
}

fn parse_id(text: &str) -> Result<u16, String> {
    parse(text)
}

pub(crate) fn parse<T: FromStr>(text: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("invalid number {text:?}"))
}

fn read_proficiency(id: u16, flags: Fields<'_>) -> Result<Option<u16>, ItemsError> {
    const PROFICIENCY: u64 = 61;
    for field in flags {
        let (PROFICIENCY, value) = field? else {
            continue;
        };
        for field in value.message()? {
            if let (1, number) = field? {
                let number = number.number()?;
                let number = u16::try_from(number)
                    .map_err(|_| ItemsError::ValueOutOfRange { id, value: number })?;
                return Ok(Some(number).filter(|&number| number > 0));
            }
        }
    }
    Ok(None)
}

/// Flags as numbered by `AppearanceFlags` of the 15.40 client.
fn read_flags(id: u16, flags: Fields<'_>) -> Result<ItemType, ItemsError> {
    let mut item = ItemType::default();
    // Position in the client's own order of checks; the first one wins.
    let mut extra = (u8::MAX, Extra::Nothing);
    let mut found = |order, kind| {
        if order < extra.0 {
            extra = (order, kind);
        }
    };
    for field in flags {
        let (number, value) = field?;
        match number {
            1 => {
                item.layer = Layer::Ground;
                for field in value.message()? {
                    if let (1, speed) = field? {
                        let speed = speed.number()?;
                        item.ground_speed = u16::try_from(speed)
                            .map_err(|_| ItemsError::ValueOutOfRange { id, value: speed })?;
                    }
                }
                continue;
            }
            48 => {
                for field in value.message()? {
                    if let (1, class) = field? {
                        let class = class.number()?;
                        item.classification = u8::try_from(class)
                            .map_err(|_| ItemsError::ValueOutOfRange { id, value: class })?;
                        if class > 0 {
                            found(4, Extra::Tier);
                        }
                    }
                }
                continue;
            }
            27 => {
                item.raised = true;
                continue;
            }
            36 => {
                for field in value.message()? {
                    match field? {
                        (1, category) => {
                            let category = category.number()?;
                            item.category = u8::try_from(category).map_err(|_| {
                                ItemsError::ValueOutOfRange {
                                    id,
                                    value: category,
                                }
                            })?;
                        }
                        (2, ware) => {
                            let ware = ware.number()?;
                            item.ware = u16::try_from(ware)
                                .map_err(|_| ItemsError::ValueOutOfRange { id, value: ware })?;
                        }
                        _ => {}
                    }
                }
                continue;
            }
            34 => {
                // Slot zero is the default, which the file leaves out.
                let mut slot = 0;
                for field in value.message()? {
                    if let (1, number) = field? {
                        slot = number.number()?;
                    }
                }
                let slot = u8::try_from(slot)
                    .map_err(|_| ItemsError::ValueOutOfRange { id, value: slot })?;
                item.wear = Some(match slot {
                    0 => Wear::BothHands,
                    slot => Wear::Slot(slot),
                });
                continue;
            }
            2..=6 | 9 | 12..=16 | 18 | 19 | 33 | 37 | 38 | 42 | 43 | 46 | 53..=57 => {}
            _ => continue,
        }
        if value.number()? == 0 {
            continue;
        }
        match number {
            2 => item.layer = Layer::Border,
            3 => item.layer = Layer::Bottom,
            4 => item.layer = Layer::Top,
            9 => item.aimed = true,
            13 => item.blocks = true,
            14 => item.fixed = true,
            15 => item.blocks_sight = true,
            16 => item.avoided = true,
            18 => item.takeable = true,
            33 => item.overlooked = true,
            37 | 38 => item.packs = true,
            42 | 43 => item.role = Role::Corpse,
            6 => found(0, Extra::Count),
            12 | 19 => found(1, Extra::Fluid),
            5 => found(2, Extra::Container),
            46 => found(3, Extra::Podium),
            53 => found(5, Extra::Charges),
            54..=56 => found(6, Extra::Duration),
            _ => found(7, Extra::DecorationKit),
        }
    }
    item.extra = extra.1;
    if item.is_container() {
        /// For the containers `items.xml` says nothing about.
        const USUAL_CAPACITY: u8 = 8;
        item.capacity = USUAL_CAPACITY;
    }
    Ok(item)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn object(id: u8, flags: &[u8]) -> Vec<u8> {
        let mut body = vec![0x08, id, 0x1A, u8::try_from(flags.len()).unwrap()];
        body.extend(flags);
        let mut file = vec![0x0A, u8::try_from(body.len()).unwrap()];
        file.extend(body);
        file
    }

    #[test]
    fn names_of_several_things() {
        for (one, many) in [
            ("gold coin", "gold coins"),
            ("vial of blood", "vials of blood"),
            ("ruby", "rubies"),
            ("key", "keys"),
            ("throwing knife", "throwing knives"),
            ("torch", "torches"),
            ("fish", "fish"),
            ("demon claws", "demon claws"),
            ("compass", "compasses"),
            ("", ""),
        ] {
            assert_eq!(plural_of(one), many);
        }
    }

    #[test]
    fn reads_the_flags_the_server_needs() {
        let mut file = object(100, &[0x0A, 0x02, 0x08, 0x96, 0x68, 0x01]);
        assert!(ItemTypes::from_appearances(&file).is_err(), "cut short");

        file = object(100, &[0x0A, 0x03, 0x08, 0x96, 0x01, 0x68, 0x01]);
        file.extend(object(101, &[0x30, 0x01]));
        file.extend(object(102, &[0x30, 0x00, 0x18, 0x01]));
        file.extend(object(104, &[0x18, 0x01, 0x88, 0x02, 0x01]));
        let items = ItemTypes::from_appearances(&file).unwrap();

        let ground = items.get(100).unwrap();
        assert_eq!((ground.layer, ground.ground_speed), (Layer::Ground, 150));
        assert!(ground.blocks);
        assert_eq!(items.get(101).unwrap().extra, Extra::Count);
        let bottom = items.get(102).unwrap();
        assert_eq!(
            (bottom.extra, bottom.layer),
            (Extra::Nothing, Layer::Bottom)
        );
        assert!(!bottom.overlooked);
        assert!(items.get(104).unwrap().overlooked);
        assert!(items.get(103).is_none());
    }

    #[test]
    fn dummies_tell_how_well_one_trains() {
        let mut items = ItemTypes::default();
        for id in [10, 11, 12] {
            items.insert(id, ItemType::default());
        }
        let file = br#"<items>
            <item id="10"><attribute key="type" value="dummy"><attribute key="rate" value="110"/></attribute></item>
            <item id="11"><attribute key="rate" value="50"/></item>
            <item id="12"><attribute key="type" value="dummy"/></item>
        </items>"#;
        items.apply_xml(file).unwrap();
        assert_eq!(items.dummies().collect::<Vec<_>>(), [(10, 110)]);
    }

    #[test]
    fn xml_rules_apply_to_ranges_and_skip_unknown_items() {
        let mut items = ItemTypes::default();
        items.insert(10, ItemType::default());
        items.insert(11, ItemType::default());
        let mut file =
            br#"<?xml version="1.0" encoding="ISO-8859-1"?><items><item name=""#.to_vec();
        file.push(0xE9);
        file.extend(
            br#"" fromid="10" toid="12"><attribute key="floorchange" value="down"/></item>
            <item id="11"><attribute key="floorChange" value="southalt"/></item></items>"#,
        );
        items.apply_xml(&file).unwrap();
        assert_eq!(items.get(10).unwrap().floor_change, Some(FloorChange::Down));
        assert_eq!(
            items.get(11).unwrap().floor_change,
            Some(FloorChange::SouthAlt)
        );
        assert!(items.get(12).is_none());
    }

    #[test]
    fn xml_says_how_items_are_carried() {
        let mut items = ItemTypes::default();
        items.insert(1, ItemType::default());
        let file = br#"<items><item id="1" name="bow"><attribute key="weight" value="3100"/>
            <attribute key="weaponType" value="distance"/><attribute key="slotType" value="two-handed"/>
            <attribute key="containersize" value="6"/></item><item id="2" name="ghost"/></items>"#;
        items.apply_xml(file).unwrap();
        let bow = items.get(1).unwrap();
        assert_eq!((bow.weight, bow.capacity), (3100, 6));
        assert_eq!(
            (bow.weapon, bow.wear),
            (Weapon::Distance, Some(Wear::BothHands))
        );
        assert_eq!((items.name(1), items.name(2)), ("bow", ""));
    }

    #[test]
    fn only_what_says_so_has_an_article() {
        let mut items = ItemTypes::default();
        let file =
            br#"<items><item id="1" article="a" name="bow"/><item id="2" name="steel boots"/>
            <item id="3" article="an" name="axe"/><item id="4"/></items>"#;
        items.apply_xml(file).unwrap();
        assert_eq!(
            [1, 2, 3, 4].map(|id| items.article(id)),
            ["a", "", "an", "a"]
        );
    }

    #[test]
    fn a_wrong_rule_is_an_error_not_a_guess() {
        let mut items = ItemTypes::default();
        for file in [
            &br#"<items><item id="x"/></items>"#[..],
            br#"<items><item fromid="1"/></items>"#,
            br#"<items><item id="1"><attribute key="floorchange" value="up"/></item></items>"#,
        ] {
            assert!(items.apply_xml(file).is_err());
        }
    }

    #[test]
    fn stays_small() {
        assert!(size_of::<Option<ItemType>>() <= 28);
    }
}
