// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Monsters that are born in their places again and again.

use std::{collections::BTreeSet, sync::Arc};

use kinetix_core::Position;
use kinetix_data::spawns::Spawn;

use crate::{
    Creature, CreatureId, GameEvent, World, agenda::Due, combat::effect, monster::MonsterKind,
};

/// A place where a monster is born.
#[derive(Debug)]
pub(crate) struct Cradle {
    pub(crate) kind: Arc<MonsterKind>,
    pub(crate) position: Position,
    seconds: u32,
    /// Whether it is somewhere monsters return twice as fast today.
    hastened: bool,
}

/// Part of a floor where monsters may return faster.
#[derive(Clone, Copy, Debug)]
pub struct Ground {
    pub corner: Position,
    pub width: u16,
    pub height: u16,
    pub hastened: bool,
}

impl Ground {
    fn holds(&self, position: Position) -> bool {
        let within = |at: u16, from: u16, size: u16| at >= from && at - from < size;
        position.z == self.corner.z
            && within(position.x, self.corner.x, self.width)
            && within(position.y, self.corner.y, self.height)
    }
}

/// Farthest anyone sees on a floor.
const SIGHT: u16 = 9;
/// Warnings before a monster appears in front of someone, and their pace.
const WARNINGS: u8 = 3;
const WARNING_MS: u64 = 1400;

impl World {
    /// Makes a kind of monster known, replacing any other of the same name.
    pub fn define_monster(&mut self, mut kind: MonsterKind) {
        let named = if kind.key.is_empty() {
            &kind.name
        } else {
            &kind.key
        };
        kind.key = named.to_lowercase().into();
        if let Some(boss) = &kind.boss {
            self.bosses.insert(boss.race, Arc::clone(&kind.key));
        }
        if let Some(beast) = &kind.beast {
            self.beasts.insert(beast.race, Arc::clone(&kind.key));
        }
        self.kinds.insert(Arc::clone(&kind.key), Arc::new(kind));
    }

    /// Adds to what the monsters of a kind may leave.
    pub fn add_loot(&mut self, name: &str, loot: Vec<crate::Drop>) -> bool {
        let kind = self.kinds.get_mut(name.to_lowercase().as_str());
        kind.map(|kind| Arc::make_mut(kind).loot.extend(loot))
            .is_some()
    }

    /// Changes the light around the monsters of a kind.
    pub fn set_kind_light(&mut self, name: &str, light: (u8, u8)) -> bool {
        let kind = self.kinds.get_mut(name.to_lowercase().as_str());
        kind.map(|kind| Arc::make_mut(kind).light = light).is_some()
    }

    /// How many monsters there are in the world.
    #[must_use]
    pub fn monster_count(&self) -> usize {
        let creatures = self.creatures.values();
        creatures.filter(|it| it.monster().is_some()).count()
    }

    /// Tells scripts more about the monsters of a kind born from now on.
    pub fn heed_kind(&mut self, name: &str, what: crate::Heeds) -> bool {
        let kind = self.kinds.get_mut(name.to_lowercase().as_str());
        kind.map(|kind| {
            let kind = Arc::make_mut(kind);
            kind.heeds = kind.heeds.with(what);
        })
        .is_some()
    }

    #[must_use]
    pub fn monster_kind(&self, name: &str) -> Option<&Arc<MonsterKind>> {
        self.kinds.get(name.to_lowercase().as_str())
    }

    /// How many monster kinds are known.
    #[must_use]
    pub fn monster_kinds(&self) -> usize {
        self.kinds.len()
    }

    /// Fills the world with monsters. Returns how many were born and the
    /// names nobody defined.
    pub fn populate(&mut self, spawns: &[Spawn]) -> (usize, BTreeSet<Arc<str>>) {
        let mut unknown = BTreeSet::new();
        let mut born = 0;
        self.cradles.reserve(spawns.len());
        for spawn in spawns {
            let Some(kind) = self.monster_kind(&spawn.name).cloned() else {
                unknown.insert(Arc::clone(&spawn.name));
                continue;
            };
            if !self.traits(spawn.position).has_ground() {
                continue;
            }
            let Ok(number) = u32::try_from(self.cradles.len()) else {
                break;
            };
            let mut creature = Creature::monster_of(Arc::clone(&kind), spawn.position);
            if let Some(monster) = creature.monster_mut() {
                monster.spawn = Some(number);
            }
            self.cradles.push(Cradle {
                kind,
                position: spawn.position,
                seconds: spawn.seconds,
                hastened: false,
            });
            // Nobody is there yet to see it, so nobody has to be told.
            self.place(creature);
            born += 1;
        }
        (born, unknown)
    }

    /// Tells where monsters return faster from now on. Where some of these
    /// overlap, the smallest counts. Gives how many places are in them.
    pub fn hasten_births(&mut self, mut grounds: Vec<Ground>) -> usize {
        grounds.sort_by_key(|it| u32::from(it.width) * u32::from(it.height));
        let any = grounds.iter().any(|it| it.hastened);
        let mut count = 0;
        for cradle in &mut self.cradles {
            // ASSUMED(15.40): not those of bosses.
            cradle.hastened = any
                && cradle.kind.boss.is_none()
                && grounds
                    .iter()
                    .find(|it| it.holds(cradle.position))
                    .is_some_and(|it| it.hastened);
            count += usize::from(cradle.hastened);
        }
        count
    }

    /// Where each monster of the bestiary is born: its number there, the place
    /// and how many seconds it takes to return.
    pub fn birthplaces(&self) -> impl Iterator<Item = (u16, Position, u32)> + '_ {
        self.cradles.iter().filter_map(|cradle| {
            let beast = cradle.kind.beast.as_ref()?;
            Some((beast.race, cradle.position, cradle.seconds))
        })
    }

    /// Creates a monster near a place, with an owner if it is a summon.
    pub fn create_monster(
        &mut self,
        name: &str,
        position: Position,
        master: Option<CreatureId>,
        anywhere: bool,
    ) -> Option<CreatureId> {
        let kind = Arc::clone(self.monster_kind(name)?);
        let mut creature = Creature::monster_of(kind, position);
        creature.master = master.map(|master| self.leader(master));
        let id = if anywhere {
            self.traits(position)
                .has_ground()
                .then(|| self.add_creature(creature))?
        } else {
            self.enter(creature, [position])?
        };
        if let Some(master) = self.creature(id)?.master {
            self.note_summon(master, id);
        }
        let place = self.creature(id)?.position;
        if let Some(monster) = self.creatures.get_mut(id).and_then(Creature::monster_mut) {
            monster.home = place;
        }
        self.wake(id);
        Some(id)
    }

    /// Turns a monster into one of another kind, where it stands.
    pub fn become_kind(&mut self, id: CreatureId, name: &str, heal: bool) -> bool {
        let Some(kind) = self.monster_kind(name).cloned() else {
            return false;
        };
        let Some(creature) = self.creatures.get_mut(id) else {
            return false;
        };
        let (health, most) = (creature.health(), creature.max_health());
        let Some(monster) = creature.monster_mut() else {
            return false;
        };
        monster.kind = Arc::clone(&kind);
        // It has other attacks now; its clock begins again.
        monster.mind = None;
        creature.awake = false;
        creature.name = Arc::clone(&kind.name);
        creature.outfit = kind.outfit;
        creature.speed = kind.speed;
        creature.heeds = creature.heeds.with(kind.heeds);
        if heal {
            creature.set_max_health(kind.max_health);
            creature.gain_health(u32::MAX);
        } else {
            creature.set_max_health(most);
            creature.gain_health(health);
        }
        self.begin_fray(id);
        self.refresh_speed(id);
        self.emit(GameEvent::Renewed { id });
        self.wake(id);
        true
    }

    /// Those that serve a creature.
    pub fn summons(&self, id: CreatureId) -> impl Iterator<Item = CreatureId> + '_ {
        let known = self.summons.get(&id).into_iter().flatten().copied();
        known.filter(move |&summon| {
            self.creature(summon)
                .is_some_and(|summon| summon.master == Some(id))
        })
    }

    /// Makes a monster serve someone, or no one.
    pub fn set_master(&mut self, id: CreatureId, master: Option<CreatureId>) {
        // No one tames what the soulpit called, nor a warden.
        if self.is_soul(id) || self.is_warden(id) {
            return;
        }
        let master = master.map(|master| self.leader(master));
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        if creature.player().is_some() || master == Some(id) {
            return;
        }
        let before = creature.master.filter(|&before| Some(before) != master);
        if let Some(before) = before {
            self.list_summon(before, id, false);
        }
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        creature.master = master;
        creature.target = None;
        creature.following = master;
        if let Some(monster) = creature.monster_mut() {
            // It no longer fills the place it came from.
            let spawn = monster.spawn.take();
            if let Some(spawn) = spawn {
                self.await_birth(spawn);
            }
        }
        if let Some(master) = master {
            self.note_summon(master, id);
        }
        self.wake(id);
    }

    fn note_summon(&mut self, master: CreatureId, summon: CreatureId) {
        let mut known = self.summons.remove(&master).unwrap_or_default();
        known.retain(|&other| other != summon && self.creatures.contains_key(other));
        known.push(summon);
        self.summons.insert(master, known);
        self.list_summon(master, summon, true);
    }

    /// Prepares the return of a monster that is gone.
    pub(crate) fn await_birth(&mut self, spawn: u32) {
        if let Some(cradle) = self.cradles.get(spawn as usize) {
            let whole = u64::from(cradle.seconds) * 1000;
            // Bosses take as long as always.
            let whole = match cradle.kind.boss {
                Some(_) => whole,
                None => self.festivity.wait(whole),
            };
            let when = self.now + if cradle.hastened { whole / 2 } else { whole };
            self.schedule(
                when,
                Due::Birth {
                    spawn,
                    warnings: WARNINGS,
                },
            );
        }
    }

    pub(crate) fn birth(&mut self, spawn: u32, warnings: u8) {
        let Some(cradle) = self.cradles.get(spawn as usize) else {
            return;
        };
        let (kind, position) = (Arc::clone(&cradle.kind), cradle.position);
        let watched = self.is_watched(position);
        if watched && kind.shy {
            return self.await_birth(spawn);
        }
        if watched && warnings > 0 {
            self.show_effect(position, effect::TELEPORT);
            let warnings = warnings - 1;
            return self.schedule(self.now + WARNING_MS, Due::Birth { spawn, warnings });
        }
        let creature = Creature::monster_of(kind, position);
        let Some(id) = self.enter(creature, [position]) else {
            return self.await_birth(spawn);
        };
        if let Some(monster) = self.creatures.get_mut(id).and_then(Creature::monster_mut) {
            monster.home = position;
            monster.spawn = Some(spawn);
        }
        self.touch_newborn(id);
        if watched {
            self.wake(id);
        }
    }

    /// Whether some player sees a tile from its own floor.
    pub(crate) fn is_watched(&self, position: Position) -> bool {
        self.creatures_around(position, SIGHT, position.z..=position.z)
            .any(|id| {
                self.creature(id)
                    .is_some_and(|creature| creature.player().is_some())
            })
    }
}
