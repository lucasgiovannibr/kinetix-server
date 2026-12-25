// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Kinds of monster, as data, and what each living one keeps.

use std::sync::Arc;

use kinetix_core::{Outfit, Position, Resistances};

use crate::{CreatureId, combat::Strike, condition::Ailment, heed::Heeds};

/// What a creature is made of: the color of its blood, if any.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Race {
    #[default]
    None,
    Venom,
    Blood,
    Undead,
    Fire,
    Energy,
    Ink,
    Chocolate,
    Candy,
}

impl Race {
    #[must_use]
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "" => Self::None,
            "venom" => Self::Venom,
            "blood" => Self::Blood,
            "undead" => Self::Undead,
            "fire" => Self::Fire,
            "energy" => Self::Energy,
            "ink" => Self::Ink,
            "chocolate" => Self::Chocolate,
            "candy" => Self::Candy,
            _ => return None,
        })
    }
}

/// Something a monster does now and then.
#[derive(Clone, Debug, PartialEq)]
pub struct Attack {
    pub every_ms: u32,
    /// In a hundred, each time.
    pub chance: u8,
    /// Farthest target; zero for any in sight.
    pub range: u8,
    pub act: Act,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Act {
    /// Hits the target when beside it.
    Melee(Strike),
    /// Hits the target, wherever it is in range.
    AtTarget(Strike),
    /// Hits around the monster itself.
    AtSelf(Strike),
    /// Hits ahead, towards the target.
    Ahead(Strike),
    /// A spell that a script knows, with the least and most damage.
    Script { name: Arc<str>, amount: (u32, u32) },
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Voices {
    pub every_ms: u32,
    pub chance: u8,
    pub lines: Vec<(Box<str>, bool)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Drop {
    pub type_id: u16,
    /// Out of [`Drop::ALWAYS`].
    pub chance: u32,
    pub count: (u16, u16),
    pub inside: Vec<Self>,
    pub action_id: u16,
    pub text: Option<Box<str>>,
    /// Of a boss, only for its best fighter.
    pub unique: bool,
}

impl Drop {
    pub const ALWAYS: u32 = 100_000;
}

/// Which target a monster prefers when it looks for another; each is a weight.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Preference {
    pub nearest: u8,
    pub weakest: u8,
    pub most_harmful: u8,
    pub random: u8,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Calling {
    pub name: Arc<str>,
    pub every_ms: u32,
    pub chance: u8,
    pub most: u8,
}

/// Everything the monsters of one kind have in common.
#[derive(Clone, Debug, PartialEq)]
pub struct MonsterKind {
    /// How places and scripts call it; its name when empty.
    pub key: Arc<str>,
    pub name: Arc<str>,
    /// With its article.
    pub description: Arc<str>,
    pub outfit: Outfit,
    pub race: Race,
    pub max_health: u32,
    pub experience: u64,
    pub speed: u16,
    /// Item it becomes; zero for none.
    pub corpse: u16,
    /// Mana to summon or convince one, when that is possible.
    pub mana: u32,
    pub light: (u8, u8),
    pub armor: u32,
    pub defense: u32,
    pub mitigation: f64,
    pub resistances: Resistances,
    /// Part of the damage it takes that who hits it suffers too.
    pub reflects: Resistances,
    /// Part of the damage of an element that heals it.
    pub heals: Resistances,
    pub immunities: Vec<Ailment>,
    pub attacks: Vec<Attack>,
    pub defenses: Vec<Attack>,
    pub voices: Option<Voices>,
    pub loot: Vec<Drop>,
    pub callings: Vec<Calling>,
    pub most_summons: u8,
    pub retarget_ms: u32,
    pub retarget_chance: u8,
    pub preference: Preference,
    /// Runs away below this health.
    pub flees_below: u32,
    /// Keeps this far from its target.
    pub distance: u8,
    /// In hundredths of a percent.
    pub critical_chance: u16,
    /// In a hundred, for staying in place while attacking.
    pub steady: u8,
    pub attackable: bool,
    pub hostile: bool,
    /// Its side in the fights between monsters.
    pub allegiance: crate::Allegiance,
    pub summonable: bool,
    pub convinceable: bool,
    pub illusionable: bool,
    pub pushable: bool,
    pub pushes_items: bool,
    pub pushes_creatures: bool,
    pub hides_health: bool,
    /// Never comes back while someone watches the place.
    pub shy: bool,
    /// Elements whose fields do not stop it.
    pub crosses: Resistances,
    /// What it leaves goes to the reward chests of who fought it.
    pub reward_boss: bool,
    /// Its page in the bestiary.
    pub beast: Option<Box<crate::Beast>>,
    /// Its place in the bosstiary.
    pub boss: Option<crate::Boss>,
    /// Whether it can be chosen as a prey.
    pub preyable: bool,
    /// Whether it is the familiar of a vocation, which nobody stumbles over.
    pub familiar: bool,
    /// Whether the forge may touch it.
    pub forgeable: bool,
    /// What scripts want to hear about each one.
    pub heeds: Heeds,
}

impl Default for MonsterKind {
    fn default() -> Self {
        Self {
            key: "".into(),
            name: "".into(),
            description: "".into(),
            outfit: Outfit::default(),
            race: Race::Blood,
            max_health: 100,
            experience: 0,
            speed: 110,
            corpse: 0,
            mana: 0,
            light: (0, 0),
            armor: 0,
            defense: 0,
            mitigation: 0.0,
            resistances: Resistances::default(),
            reflects: Resistances::default(),
            heals: Resistances::default(),
            immunities: Vec::new(),
            attacks: Vec::new(),
            defenses: Vec::new(),
            voices: None,
            loot: Vec::new(),
            callings: Vec::new(),
            most_summons: 0,
            retarget_ms: 0,
            retarget_chance: 0,
            preference: Preference::default(),
            flees_below: 0,
            distance: 1,
            critical_chance: 0,
            steady: 95,
            attackable: true,
            hostile: true,
            allegiance: crate::Allegiance::default(),
            summonable: false,
            convinceable: false,
            illusionable: false,
            pushable: true,
            pushes_items: false,
            pushes_creatures: false,
            hides_health: false,
            shy: true,
            crosses: Resistances::default(),
            reward_boss: false,
            beast: None,
            boss: None,
            preyable: true,
            familiar: false,
            forgeable: true,
            heeds: Heeds::default(),
        }
    }
}

/// One living monster.
#[derive(Debug)]
pub struct Monster {
    pub kind: Arc<MonsterKind>,
    /// Where it was born and returns to.
    pub home: Position,
    /// The place it fills, if it came from one.
    pub(crate) spawn: Option<u32>,
    /// How many times the forge made it stronger.
    pub(crate) stacks: u8,
    /// Leaves nothing behind.
    pub(crate) is_barren: bool,
    /// Does not count as a boss defeated.
    pub(crate) is_uncounted: bool,
    /// Those who fought it have what it left.
    pub(crate) is_shared: bool,
    /// Only while someone is around.
    pub(crate) mind: Option<Box<Mind>>,
}

/// What an awake monster has in mind.
#[derive(Debug, Default)]
pub(crate) struct Mind {
    /// Time gathered towards each attack, defense and calling.
    pub attacks: Vec<u32>,
    pub defenses: Vec<u32>,
    pub callings: Vec<u32>,
    /// Those it called.
    pub helpers: Vec<CreatureId>,
    pub retarget: u32,
    pub voice: u32,
    /// When it last saw someone.
    pub seen_at: u64,
    /// Hurt while it had no way: fields no longer stop it.
    pub reckless: bool,
    /// Until then it does not run away.
    pub held_until: u64,
    /// Until then it goes for who challenged it and no one else.
    pub challenged_until: u64,
}

impl Monster {
    #[must_use]
    pub fn new(kind: Arc<MonsterKind>, home: Position) -> Self {
        Self {
            kind,
            home,
            spawn: None,
            stacks: 0,
            is_barren: false,
            is_uncounted: false,
            is_shared: false,
            mind: None,
        }
    }
}
