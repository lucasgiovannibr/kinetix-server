// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players read when they look at something.

use std::fmt::{Display, Write as _};

use kinetix_core::{Attribute, Attributes, Element, Position, Spot};
use kinetix_data::{
    gear::{Ammunition, Arm, FightSkill, Gear},
    items::{Extra, ItemTypes, Layer, Role},
    notes::Notes,
};

use crate::{
    Creature, CreatureId, CreatureKind, MessageKind, Player, Pointed, Profession, Refusal, World,
    item::ItemRef,
};

/// Casks for houses and kegs to carry, all refilled from inside.
const CASKS: std::ops::RangeInclusive<u16> = 25_879..=25_914;

/// The type the client says it looks at when it is a creature.
const CREATURE: u16 = 99;
/// From here on, players see what is not told to the others.
const ACCESS: u8 = 4;
/// Farthest text that can be read.
const LEGIBLE: u16 = 4;
/// Doors for a level keep it above this number.
const LEVEL_DOOR: u16 = 1000;

/// What a rune asks of who uses it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RuneNeeds {
    pub level: u32,
    pub magic_level: u16,
    /// As "druids and sorcerers"; empty for everyone.
    pub who: Box<str>,
}

/// Details of a type, as the market lists them. What it does not have is
/// left empty.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Sheet {
    pub armor: String,
    pub attack: String,
    pub capacity: String,
    pub defense: String,
    pub description: String,
    pub duration: String,
    pub protection: String,
    pub level: String,
    pub magic_level: String,
    pub wielders: String,
    pub spell: String,
    pub skills: String,
    pub charges: String,
    pub arm: String,
    pub weight: String,
    pub augments: String,
    pub imbuements: String,
    pub magic_shield: String,
    pub cleave: String,
    pub reflect: String,
    pub perfect_shot: String,
    pub classification: String,
    pub bond: String,
    pub mantra: String,
    /// What the imbuement of a scroll does.
    pub imbuement: String,
    pub tier: String,
}

/// Several properties in brackets: " (Atk:50, Def:30)".
#[derive(Default)]
struct List(String);

impl List {
    fn add(&mut self, what: impl Display) {
        let start = if self.0.is_empty() { " (" } else { ", " };
        // Writing to a text never fails.
        let _ = write!(self.0, "{start}{what}");
    }

    fn close(mut self) -> String {
        if !self.0.is_empty() {
            self.0.push(')');
        }
        self.0
    }

    /// Without the brackets.
    fn bare(self) -> String {
        self.0.trim_start_matches(" (").to_owned()
    }
}

impl World {
    /// Tells a player what it looks at.
    pub fn look(&mut self, id: CreatureId, spot: Spot, stack: u8, type_id: u16) {
        if let (CREATURE, Spot::Tile(position)) = (type_id, spot) {
            let below = self.items_below(position);
            let index = usize::from(stack).saturating_sub(below);
            let there: Vec<_> = self.seen_at(position, id).collect();
            let creature = there.get(index).or_else(|| there.first()).copied();
            return match creature {
                Some(other) => self.look_at_creature(id, other),
                None => self.refuse(id, Refusal::NotPossible),
            };
        }
        let sees = match spot {
            Spot::Tile(position) => self.has_in_view(id, position),
            _ => true,
        };
        let pointed = self.aimed_item(id, spot, stack, type_id).filter(|_| sees);
        let pointed = pointed.map(|pointed| match self.layer(pointed.marks.type_id) {
            Layer::Ground | Layer::Border => self.standing_over(&pointed).unwrap_or(pointed),
            _ => pointed,
        });
        match pointed.and_then(|pointed| self.describe_pointed(id, &pointed)) {
            Some(text) => self.tell(id, MessageKind::Look, &format!("You see {text}")),
            None => self.refuse(id, Refusal::NotPossible),
        }
    }

    /// Tells about a type that is not anywhere, such as one in a shop.
    pub fn look_at_type(&mut self, id: CreatureId, type_id: u16) {
        let goods = self.shop_of(id).map_or(&[][..], |shop| &shop.goods);
        let good = goods.iter().find(|good| good.type_id == type_id);
        let text = good.map(|good| {
            let item = crate::Item {
                id: 0,
                type_id,
                count: good.amount.max(1),
                attributes: None,
                contents: None,
            };
            self.describe_item(&ItemRef::Own(&item), 1)
        });
        match text {
            Some(text) => self.tell(id, MessageKind::Look, &format!("You see {text}")),
            None => self.refuse(id, Refusal::NotPossible),
        }
    }

    /// How something a player points at looks, if it is close enough to be
    /// examined.
    #[must_use]
    pub fn examined(&self, id: CreatureId, spot: Spot) -> Option<crate::Look> {
        let Spot::Tile(position) = spot else {
            let (_, item) = self.at_spot(id, spot)?;
            return Some(ItemRef::Own(item).look());
        };
        // No type has this number, so that whatever is on top is taken.
        let pointed = self.aimed_item(id, spot, 0, 0);
        let pointed = pointed.filter(|_| self.has_in_view(id, position))?;
        Some(self.pointed_item(&pointed)?.look())
    }

    pub fn look_at_creature(&mut self, id: CreatureId, other: CreatureId) {
        let shows = |it: &Creature| {
            let hidden = it.is_invisible() && id != other && !self.has_access(id);
            !hidden && self.has_in_view(id, it.position())
        };
        let shows = self.creature(other).is_some_and(shows);
        match self.describe_creature(id, other).filter(|_| shows) {
            Some(text) => self.tell(id, MessageKind::Look, &format!("You see {text}")),
            None => self.refuse(id, Refusal::NotPossible),
        }
    }

    /// Notes what a rune asks, to tell who looks at it.
    pub fn note_rune(&mut self, type_id: u16, needs: RuneNeeds) {
        self.runes.insert(type_id, needs);
    }

    pub(crate) fn has_access(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.rank >= ACCESS)
    }

    /// Whether the client of a player shows a place.
    pub(crate) fn has_in_view(&self, id: CreatureId, place: Position) -> bool {
        const SURFACE: u8 = 7;
        let Some(here) = self.creature(id).map(Creature::position) else {
            return false;
        };
        let floors = if here.z <= SURFACE {
            0..=SURFACE
        } else {
            here.z.saturating_sub(2)..=here.z + 2
        };
        // Each floor up is drawn one tile further.
        let shift = i32::from(here.z) - i32::from(place.z);
        let across = i32::from(place.x) - i32::from(here.x) - shift;
        let down = i32::from(place.y) - i32::from(here.y) - shift;
        floors.contains(&place.z) && (-8..=9).contains(&across) && (-6..=7).contains(&down)
    }

    /// Steps between a player and a place, with the floors counted as many.
    fn steps_to(&self, id: CreatureId, place: Position) -> u16 {
        const FLOOR: u16 = 15;
        self.creature(id).map_or(u16::MAX, |viewer| {
            let here = viewer.position();
            let steps = here.x.abs_diff(place.x).max(here.y.abs_diff(place.y));
            steps.saturating_add(if here.z == place.z { 0 } else { FLOOR })
        })
    }

    fn describe_pointed(&self, id: CreatureId, pointed: &Pointed) -> Option<String> {
        let place = pointed.marks.position;
        let distance = place.map_or(0, |place| self.steps_to(id, place));
        let item = self.pointed_item(pointed)?;
        let mut text = self.describe_item(&item, distance);
        let house = place.and_then(|place| {
            let house = self.house_at(place)?;
            house.door_at(place).map(|_| house)
        });
        let is_door = self
            .types
            .get(item.type_id())
            .is_some_and(|kind| kind.role == Role::Door);
        if let Some(house) = house.filter(|_| is_door) {
            let owner = house.owner().map_or("Nobody", |owner| &owner.name);
            let _ = write!(
                text,
                "\nIt belongs to house '{}'. {owner} owns this house.",
                house.plan.name
            );
        }
        if self.has_access(id) {
            let _ = write!(text, "\nClient ID: {}", item.type_id());
            let marks = pointed.marks;
            for (name, value) in [("Action", marks.action_id), ("Unique", marks.unique_id)] {
                if value != 0 {
                    let _ = write!(text, ", {name} ID: {value}");
                }
            }
            if let Some(decay) = self.types.decay(item.type_id()) {
                let _ = write!(text, "\nDecays to: {}", decay.into.unwrap_or(0));
            }
            match place {
                Some(at) => {
                    let _ = write!(text, "\nPosition: ({}, {}, {})", at.x, at.y, at.z);
                }
                None => text.push_str("\nPosition: In your inventory."),
            }
        }
        Some(text)
    }

    /// An item as someone at a distance sees it: "a sword (Atk:14, Def:12)."
    #[must_use]
    pub fn describe_item(&self, item: &ItemRef<'_>, distance: u16) -> String {
        let type_id = item.type_id();
        let types = &self.types;
        let look = item.look();
        let own = match item {
            ItemRef::Own(item) => item.attributes.as_deref(),
            ItemRef::Map(_) => None,
        };
        let number = |name| own.and_then(|own| own.number(name));
        let written = |name| match (item, own.and_then(|own| own.get(name))) {
            (_, Some(Attribute::Text(text))) if !text.is_empty() => Some(&**text),
            (ItemRef::Map(item), _) if name == Attributes::TEXT => item.details?.text.as_deref(),
            _ => None,
        };
        let empty = Notes::default();
        let notes = types.notes(type_id).unwrap_or(&empty);
        let kind = types.get(type_id).copied().unwrap_or_default();
        let is_pile = kind.stackable() && look.count > 1;

        let mut text = match (written("name"), is_pile) {
            (Some(name), _) => {
                let article = written("article").unwrap_or_else(|| types.article(type_id));
                format!("{article} {name}")
            }
            (None, true) => format!("{} {}", look.count, types.plural(type_id)),
            (None, false) => name_of(types, type_id),
        };
        self.describe_podium(&mut text, &look);
        if kind.role == Role::Rune && !notes.spell.is_empty() {
            self.describe_rune(&mut text, type_id, &notes.spell, is_pile);
        }
        // What it does shows even while it is not worn.
        let worn = types.worn_form(type_id);
        let gear = types.gear(worn).map(|gear| {
            let changed = |name, usual| {
                let own = number(name).and_then(|value| u16::try_from(value).ok());
                own.unwrap_or(usual)
            };
            Gear {
                attack: changed("attack", gear.attack),
                defense: changed("defense", gear.defense),
                armor: changed("armor", gear.armor),
                ..gear.clone()
            }
        });
        let volume = match item {
            ItemRef::Own(item) => item
                .contents()
                .and_then(|inside| self.container(inside))
                .map(crate::Container::capacity),
            ItemRef::Map(_) => kind.is_container().then_some(kind.capacity),
        };
        let gear = gear.unwrap_or_default();
        if kind.role != Role::Rune {
            text.push_str(&properties(&gear, notes, volume));
        }
        match kind.role {
            Role::Key => {
                let _ = write!(text, " (Key:{:04})", item.marks().action_id);
            }
            Role::Door => {
                let level = item.marks().action_id.checked_sub(LEVEL_DOOR);
                if let Some(level) = level.filter(|&level| (1..LEVEL_DOOR).contains(&level)) {
                    let _ = write!(text, " for level {level}");
                }
            }
            _ => {}
        }
        if kind.extra == Extra::Fluid {
            match usize::from(look.count).checked_sub(1) {
                None => text.push_str(". It is empty"),
                Some(fluid) => {
                    let name = FLUIDS.get(fluid).unwrap_or(&"unknown");
                    let _ = write!(text, " of {name}");
                }
            }
        }
        if notes.shows_charges {
            let left = match look.count {
                0 => types.charges(type_id),
                left => left,
            };
            let _ = write!(text, " that has {}", some(left.into(), "charge"));
            text.push_str(" left");
        }
        let lasts = kind.extra == Extra::Duration && types.lifetime(type_id).is_some();
        if notes.shows_duration || lasts {
            let running = match item {
                ItemRef::Own(item) => self.fading_left(item.id),
                ItemRef::Map(_) => None,
            };
            let saved = || u64::try_from(number(Attributes::DURATION)?).ok();
            match running.or_else(saved).map(|left| left / 1000) {
                Some(left) if left > 0 => {
                    let _ = write!(text, " that will expire in {}", lasting(left));
                }
                _ => text.push_str(" that is brand-new"),
            }
        }
        text.push('.');
        if notes.readable {
            match written(Attributes::TEXT) {
                None => text.push_str("\nNothing is written on it."),
                Some(_) if distance > LEGIBLE => {
                    text.push_str("\nYou are too far away to read it.");
                }
                Some(what) => match written("written_by") {
                    Some(who) => {
                        let _ = write!(text, "\n{who} wrote: {what}");
                    }
                    None => {
                        let _ = write!(text, "\nYou read: {what}");
                    }
                },
            }
        }
        // ASSUMED(15.40): these words, which Canary has for casks and kegs.
        if CASKS.contains(&type_id) {
            let left = match look.count {
                0 => types.charges(type_id),
                left => left,
            };
            let _ = write!(text, "\nIt has {left} refillings left.");
        }
        if kind.role != Role::Rune {
            describe_wielders(&mut text, &gear, notes);
        }
        if !notes.augments.is_empty() {
            let _ = write!(text, "\nAugments: ({}).", augments(notes));
        }
        if notes.imbuements > 0 {
            let empty = || "Empty Slot".to_owned();
            let slots: Vec<_> = match item {
                ItemRef::Own(item) => self
                    .imbued(item)
                    .map(|there| {
                        there.map_or_else(empty, |(imbuement, seconds)| {
                            let (hours, minutes) = (seconds / 3600, seconds / 60 % 60);
                            format!("{} {hours:02}:{minutes:02}h", imbuement.name)
                        })
                    })
                    .collect(),
                ItemRef::Map(_) => vec![empty(); notes.imbuements.into()],
            };
            let slots = slots.join(", ");
            let _ = write!(text, "\nImbuements: ({slots}).");
        }
        if kind.classification > 0 {
            let tier = tier_effect(types, type_id, look.tier);
            let _ = write!(
                text,
                "\nClassification: {} Tier: {tier}.",
                kind.classification
            );
        }
        if distance <= 1 && kind.takeable && kind.weight > 0 {
            let weight = match item {
                ItemRef::Own(item) => self.items.weight(item, item.count, types),
                ItemRef::Map(_) if is_pile => u64::from(kind.weight) * u64::from(look.count),
                ItemRef::Map(_) => kind.weight.into(),
            };
            let them = if is_pile { "They weigh" } else { "It weighs" };
            let _ = write!(text, "\n{them} {} oz.", ounces(weight));
        }
        let free_bed = (kind.role == Role::Bed).then_some("Nobody is sleeping there.");
        let story = written("description").or(free_bed).or_else(|| {
            (distance <= 1 && !notes.description.is_empty()).then_some(&notes.description)
        });
        if let Some(story) = story {
            let _ = write!(text, "\n{story}");
        }
        if let Some(bond) = gear.bond {
            let _ = write!(text, "\nElemental Bond: {}.", capitalized(bond.name()));
        }
        text
    }

    fn describe_rune(&self, text: &mut String, type_id: u16, spell: &str, is_pile: bool) {
        let Some(needs) = self.runes.get(&type_id) else {
            return;
        };
        if needs.level == 0 && needs.magic_level == 0 {
            return;
        }
        let them = if is_pile { "They" } else { "It" };
        let who = if needs.who.is_empty() {
            "players"
        } else {
            &needs.who
        };
        let _ = write!(
            text,
            " (\"{spell}\"). {them} can only be used by {who} with"
        );
        if needs.level > 0 {
            let _ = write!(text, " level {}", needs.level);
        }
        if needs.level > 0 && needs.magic_level > 0 {
            text.push_str(" and");
        }
        if needs.magic_level > 0 {
            let _ = write!(text, " magic level {}", needs.magic_level);
        }
        text.push_str(" or higher");
    }

    /// A creature as a player sees it. What it says of who looks at itself
    /// is different.
    #[must_use]
    pub fn describe_creature(&self, viewer: CreatureId, id: CreatureId) -> Option<String> {
        let creature = self.creature(id)?;
        let mut text = match &creature.kind {
            CreatureKind::Player(player) => self.describe_player(viewer, id, player),
            CreatureKind::Monster(monster) => self.describe_monster(id, monster),
            CreatureKind::Other => format!("{}.", creature.name),
            CreatureKind::Npc(npc) if npc.kind.profession == Profession::Hireling => {
                format!("{}.", creature.name)
            }
            CreatureKind::Npc(npc) => format!("{}.", npc.kind.description),
        };
        if self.has_access(viewer) {
            let at = creature.position();
            let _ = write!(
                text,
                "\nID: {}\nHealth: {} / {}",
                creature.number(),
                creature.health(),
                creature.max_health()
            );
            if let Some(player) = creature.player() {
                let _ = write!(text, ", Mana: {} / {}", player.mana, player.max_mana);
            }
            let _ = write!(
                text,
                "\nPosition: ({}, {}, {})\nSpeed: {}",
                at.x, at.y, at.z, creature.speed
            );
        }
        Some(text)
    }

    fn describe_monster(&self, id: CreatureId, monster: &crate::Monster) -> String {
        let text = format!("{}.", monster.kind.description);
        let master = self.creature(id).and_then(Creature::master);
        let master = master.and_then(|master| self.creature(master));
        let Some(master) = master.filter(|_| monster.kind.familiar) else {
            return text;
        };
        let until = master.player().and_then(|player| {
            let until = player.data.get("familiar-summon-time")?;
            match &until {
                kinetix_core::Data::Whole(until) => u64::try_from(*until).ok(),
                _ => None,
            }
        });
        let left = until.unwrap_or(0).saturating_sub(self.unix_time());
        format!(
            "{} (Master: {}). It will disappear in {}.",
            monster.kind.description,
            master.name,
            lasting_or_none(left)
        )
    }

    fn describe_player(&self, viewer: CreatureId, id: CreatureId, player: &Player) -> String {
        let is_self = viewer == id;
        // The game says "He" or "She" by the outfit chosen for the character.
        let (they, are) = match (is_self, player.is_male) {
            (true, _) => ("You", "are"),
            (false, true) => ("He", "is"),
            (false, false) => ("She", "is"),
        };
        let mut text = String::new();
        let has_access = player.rank >= ACCESS;
        if is_self {
            text.push_str("yourself.");
        } else {
            let name = self.creature(id).map_or("", |creature| &creature.name);
            text.push_str(name);
            if !has_access {
                let _ = write!(text, " (Level {})", player.level);
            }
            text.push('.');
        }
        let vocation = crate::Vocation::name_of(player.vocation);
        if has_access {
            let _ = write!(text, " {they} {are} a gamemaster.");
        } else if player.vocation == 0 {
            let have = if is_self { "have" } else { "has" };
            let _ = write!(text, " {they} {have} no vocation.");
        } else {
            let article = if vocation.starts_with('e') { "an" } else { "a" };
            let _ = write!(text, " {they} {are} {article} {vocation}.");
        }
        let title = player.standing.title();
        if !title.is_empty() {
            let article = if title.starts_with('E') { "an" } else { "a" };
            let _ = write!(text, " {they} {are} {article} {title}.");
        }
        if let Some(party) = self.party_of(id).and_then(|party| self.party(party)) {
            let start = if is_self {
                "Your party has".to_owned()
            } else {
                format!("{they} {are} in a party with")
            };
            let _ = write!(
                text,
                " {start} {} and {}.",
                some(party.people().len() as u64, "member"),
                some(party.invited().len() as u64, "pending invitation")
            );
        }
        let guild = self.guild_of(id).zip(self.guild_rank(id));
        if let Some((guild, rank)) = guild
            .zip(self.guild_seat(id))
            .map(|((a, b), c)| (a, (b, c)))
        {
            let (rank, seat) = rank;
            let _ = write!(text, " {they} {are} {} of the {}", rank.name, guild.name);
            if !seat.nick.is_empty() {
                let _ = write!(text, " ({})", seat.nick);
            }
            let _ = write!(
                text,
                ", which has {}, {} of them online.",
                some(guild.members.into(), "member"),
                self.guild_members(guild.id).count()
            );
        }
        text
    }

    /// Everything the market tells about a type and tier.
    #[must_use]
    pub fn sheet(&self, type_id: u16, tier: u8) -> Sheet {
        let types = &self.types;
        let kind = types.get(type_id).copied().unwrap_or_default();
        let worn = types.worn_form(type_id);
        let gear = types.gear(worn).cloned().unwrap_or_default();
        let notes = types.notes(worn).cloned().unwrap_or_default();
        fn unless_zero<T: Display + Default + PartialEq>(value: T) -> String {
            match value == T::default() {
                true => String::new(),
                false => value.to_string(),
            }
        }
        let rune = self.runes.get(&type_id).cloned().unwrap_or_default();
        let (flat, percent) = notes.magic_shield;
        let (damage, range) = notes.perfect_shot;
        let mut protection = List::default();
        list_protection(&mut protection, &gear, "");
        let mut skills = List::default();
        list_skills(&mut skills, &gear);
        if gear.speed != 0 {
            skills.add(format_args!("speed {:+}", gear.speed));
        }
        Sheet {
            armor: unless_zero(gear.armor),
            attack: attack_of(&gear),
            capacity: match kind.is_container() {
                true => kind.capacity.to_string(),
                false => String::new(),
            },
            defense: match gear.extra_defense {
                0 => unless_zero(gear.defense),
                extra => format!("{} {extra:+}", gear.defense),
            },
            description: notes.description.trim_end_matches('.').to_owned(),
            duration: types
                .lifetime(type_id)
                .map(|seconds| lasting(seconds.into()))
                .unwrap_or_default(),
            protection: protection.bare(),
            level: unless_zero(u32::from(gear.level).max(rune.level)),
            magic_level: unless_zero(gear.magic_level.max(rune.magic_level)),
            wielders: match rune.who.is_empty() {
                true => notes.wielders.to_string(),
                false => rune.who.to_string(),
            },
            spell: notes.spell.to_string(),
            skills: skills.bare(),
            charges: unless_zero(types.charges(type_id)),
            arm: self.arm_name(type_id, gear.arm),
            weight: match kind.weight {
                0 => String::new(),
                weight => format!("{} oz", ounces(weight.into())),
            },
            augments: augments(&notes),
            imbuements: unless_zero(notes.imbuements),
            magic_shield: match flat {
                0 => String::new(),
                flat => format!("+{flat} and {percent}%"),
            },
            cleave: match notes.cleave {
                0 => String::new(),
                cleave => format!("{cleave:+}%"),
            },
            reflect: unless_zero(notes.reflect),
            perfect_shot: match damage {
                0 => String::new(),
                damage => format!("+{damage} at range {range}"),
            },
            classification: unless_zero(kind.classification),
            bond: gear
                .bond
                .map(|it| capitalized(it.name()))
                .unwrap_or_default(),
            mantra: unless_zero(notes.mantra),
            imbuement: self
                .imbuements
                .iter()
                .find(|it| it.scroll == type_id && type_id != 0)
                .map(|it| it.description.to_string())
                .unwrap_or_default(),
            tier: match kind.classification {
                0 => String::new(),
                _ => tier_effect(types, type_id, tier),
            },
        }
    }

    fn arm_name(&self, type_id: u16, arm: Arm) -> String {
        use kinetix_data::items::Wear;
        let name = match arm {
            Arm::None => "",
            Arm::Melee(FightSkill::Sword) => "sword",
            Arm::Melee(FightSkill::Club) => "club",
            Arm::Melee(FightSkill::Axe) => "axe",
            Arm::Melee(_) => "fist",
            Arm::Launcher(_) | Arm::Thrown => "distance",
            Arm::Ammunition(_) => "ammunition",
            Arm::Wand => "wand",
            Arm::Shield => "shield",
            Arm::Spellbook => "spellbook",
        };
        let both = self.types.get(type_id).and_then(|kind| kind.wear) == Some(Wear::BothHands);
        match (name, both) {
            ("", true) => "two-handed".to_owned(),
            (name, true) => format!("{name}, two-handed"),
            (name, false) => name.to_owned(),
        }
    }
}

/// "a sword", or what the client calls it when nobody named it.
fn name_of(types: &ItemTypes, type_id: u16) -> String {
    match (types.article(type_id), types.name(type_id)) {
        (_, "") => format!("an item of type {type_id}"),
        ("", name) => name.to_owned(),
        // Few types say it, so the usual word follows the sound.
        ("a", name) if name.starts_with(['a', 'e', 'i', 'o']) => format!("an {name}"),
        (article, name) => format!("{article} {name}"),
    }
}

/// "1 charge", "2 charges".
fn some(count: u64, thing: &str) -> String {
    let s = if count == 1 { "" } else { "s" };
    format!("{count} {thing}{s}")
}

/// The two largest parts of a time: "1 hour and 2 minutes".
fn lasting_or_none(seconds: u64) -> String {
    match seconds {
        0 => "0 seconds".to_owned(),
        _ => lasting(seconds),
    }
}

fn lasting(seconds: u64) -> String {
    const PARTS: [(u64, &str); 4] = [
        (24 * 60 * 60, "day"),
        (60 * 60, "hour"),
        (60, "minute"),
        (1, "second"),
    ];
    let first = PARTS.iter().position(|(part, _)| seconds >= *part);
    let mut left = seconds;
    let parts = PARTS.iter().skip(first.unwrap_or(3)).take(2);
    let parts = parts.filter_map(|&(part, name)| {
        let count = left / part;
        left %= part;
        (count > 0).then(|| some(count, name))
    });
    parts.collect::<Vec<_>>().join(" and ")
}

fn ounces(weight: u64) -> String {
    format!("{}.{:02}", weight / 100, weight % 100)
}

/// A text as it begins a sentence.
pub(crate) fn sentence(text: &str) -> String {
    match text.split_at_checked(1) {
        Some((first, rest)) => first.to_ascii_uppercase() + rest,
        None => text.to_owned(),
    }
}

fn capitalized(text: &str) -> String {
    let words = text.split(' ').map(|word| match word.split_at_checked(1) {
        Some((first, rest)) if word != "of" => first.to_ascii_uppercase() + rest,
        _ => word.to_owned(),
    });
    words.collect::<Vec<_>>().join(" ")
}

/// Fluids by the number a container has for them, from 1.
const FLUIDS: [&str; 20] = [
    "water",
    "wine",
    "beer",
    "mud",
    "blood",
    "slime",
    "oil",
    "urine",
    "milk",
    "manafluid",
    "lifefluid",
    "lemonade",
    "rum",
    "fruit juice",
    "coconut milk",
    "mead",
    "tea",
    "ink",
    "candyfluid",
    "chocolate",
];

fn augments(notes: &Notes) -> String {
    let parts = notes.augments.iter().map(|augment| {
        let spell = capitalized(&augment.spell);
        match augment.amount {
            Some(time) if &*augment.what == "cooldown" => {
                format!("{spell} -> {:+}s cooldown", -time / 1000)
            }
            Some(amount) => format!("{spell} -> {amount:+}% {}", augment.what),
            None => format!("{spell} -> {}", capitalized(&augment.what)),
        }
    });
    parts.collect::<Vec<_>>().join(", ")
}

fn attack_of(gear: &Gear) -> String {
    if matches!(gear.arm, Arm::Launcher(_) | Arm::Thrown) {
        let mut parts = List::default();
        if gear.attack != 0 {
            parts.add(format_args!("attack +{}", gear.attack));
        }
        if gear.hit_chance != 0 {
            parts.add(format_args!("chance to hit {:+}%", gear.hit_chance));
        }
        if gear.range != 0 {
            parts.add(format_args!("{} fields", gear.range));
        }
        return parts.bare();
    }
    match (gear.attack, gear.element) {
        (0, None | Some((_, 0))) => String::new(),
        (attack, None | Some((_, 0))) => attack.to_string(),
        (0, Some((element, more))) => format!("{more} {}", element.name()),
        (attack, Some((element, more))) => {
            format!("{attack} physical + {more} {}", element.name())
        }
    }
}

/// Skills, magic levels and what makes blows better.
fn list_skills(list: &mut List, gear: &Gear) {
    const NAMES: [&str; 7] = [
        "fist fighting",
        "club fighting",
        "sword fighting",
        "axe fighting",
        "distance fighting",
        "shielding",
        "fishing",
    ];
    for (name, more) in NAMES.iter().zip(gear.skills) {
        if more != 0 {
            list.add(format_args!("{name} {more:+}"));
        }
    }
    if gear.magic != 0 {
        list.add(format_args!("magic level {:+}", gear.magic));
    }
    for element in Element::ALL {
        let more = gear.element_magic.get(element);
        if more != 0 {
            list.add(format_args!("{} magic level {more:+}", element.name()));
        }
    }
    let edge = gear.edge;
    for (name, more) in [
        ("critical hit chance", edge.critical_chance),
        ("critical extra damage", edge.critical_damage),
        ("life leech", edge.life_leech),
        ("mana leech", edge.mana_leech),
    ] {
        if more != 0 {
            list.add(format_args!("{name} +{}%", f64::from(more) / 100.0));
        }
    }
}

fn list_protection(list: &mut List, gear: &Gear, start: &str) {
    let mut start = start;
    for element in Element::ALL {
        let percent = gear.resistances.get(element);
        if percent != 0 {
            list.add(format_args!("{start}{} {percent:+}%", element.name()));
            start = "";
        }
    }
}

/// What it does, in brackets.
fn properties(gear: &Gear, notes: &Notes, volume: Option<u8>) -> String {
    let mut list = List::default();
    if let Some(volume) = volume {
        list.add(format_args!("Vol:{volume}"));
    }
    let shows = match gear.arm {
        Arm::Launcher(_) | Arm::Thrown => {
            if gear.range != 0 {
                list.add(format_args!("Range: {}", gear.range));
            }
            if gear.attack != 0 {
                list.add(format_args!("Atk +{}", gear.attack));
            }
            if gear.hit_chance != 0 {
                list.add(format_args!("Hit% {:+}", gear.hit_chance));
            }
            true
        }
        Arm::None | Arm::Ammunition(Ammunition::Arrow | Ammunition::Bolt) => {
            if gear.armor != 0 {
                list.add(format_args!("Arm:{}", gear.armor));
            }
            gear.armor != 0 || notes.shows_all
        }
        _ => {
            let attack = attack_of(gear);
            if !attack.is_empty() && gear.arm != Arm::Wand {
                list.add(format_args!("Atk:{attack}"));
            }
            match gear.extra_defense {
                0 if gear.defense == 0 => {}
                0 => list.add(format_args!("Def:{}", gear.defense)),
                extra => list.add(format_args!("Def:{} {extra:+}", gear.defense)),
            }
            true
        }
    };
    if shows {
        if notes.mantra != 0 {
            list.add(format_args!("Mantra:{}", notes.mantra));
        }
        list_skills(&mut list, gear);
        let (flat, percent) = notes.magic_shield;
        if flat != 0 || percent != 0 {
            list.add(format_args!("magic shield capacity +{flat} and {percent}%"));
        }
        let (damage, range) = notes.perfect_shot;
        if range != 0 {
            list.add(format_args!("perfect shot +{damage} at range {range}"));
        }
        if notes.reflect != 0 {
            list.add(format_args!("damage reflection +{}", notes.reflect));
        }
        list_protection(&mut list, gear, "protection ");
        if notes.cleave != 0 {
            list.add(format_args!("cleave {:+}%", notes.cleave));
        }
    }
    if gear.speed != 0 && (shows || notes.shows_duration) {
        list.add(format_args!("speed {:+}", gear.speed));
    }
    if !notes.power.is_empty() {
        list.add(notes.power);
    }
    list.close()
}

fn describe_wielders(text: &mut String, gear: &Gear, notes: &Notes) {
    if gear.level == 0 && gear.magic_level == 0 && notes.wielders.is_empty() {
        return;
    }
    let who = if notes.wielders.is_empty() {
        "players"
    } else {
        &notes.wielders
    };
    let _ = write!(text, "\nIt can only be wielded properly by {who}");
    if gear.level > 0 {
        let _ = write!(text, " of level {} or higher", gear.level);
    }
    if gear.magic_level > 0 {
        let and = if gear.level > 0 { "and" } else { "of" };
        let _ = write!(text, " {and} magic level {} or higher", gear.magic_level);
    }
    text.push('.');
}

/// "2 (1.05% Onslaught)".
fn tier_effect(types: &ItemTypes, type_id: u16, tier: u8) -> String {
    match crate::TierPower::of(types, type_id).filter(|_| tier > 0) {
        Some(power) => format!("{tier} ({:.2}% {})", power.percent(tier), power.name()),
        None => tier.to_string(),
    }
}
