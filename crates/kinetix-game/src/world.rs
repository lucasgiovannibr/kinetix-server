// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, HashSet, VecDeque},
    ops::RangeInclusive,
    sync::Arc,
};

use kinetix_core::{Direction, Position};
use kinetix_data::{items::ItemTypes, map::BaseMap, wardrobe::Wardrobe};
use rustc_hash::FxHashMap;
use slotmap::SlotMap;

use crate::{
    Item, Place, Rates, Region, Store, Trigger, Voice,
    agenda::Due,
    chance::Chance,
    creature::{Creature, CreatureId},
    decay::Claim,
    event::GameEvent,
    grid::Grid,
    heed::Heeds,
    item::{Items, Piles},
    monster::MonsterKind,
    npc::NpcKind,
    party::{Party, PartyId},
    spawn::Cradle,
};

/// Numbers of players start here, and those of everyone else after them.
/// ASSUMED(15.40): the ranges are those of Canary.
const FIRST_PLAYER: u32 = 0x1000_0000;
const FIRST_OTHER: u32 = 0x4000_0000;
const OTHERS: u32 = 0x4000_0000;

fn number_of(character: u32) -> u32 {
    FIRST_PLAYER + (character & 0x0FFF_FFFF)
}

/// Everything that changes while the game runs. Owned by the game thread.
#[derive(Debug, Default)]
pub struct World {
    /// In the order of their numbers, from 1.
    pub imbuements: Vec<kinetix_data::imbuements::Imbuement>,
    /// Whether the strongest are only for who did the quests about them.
    pub imbuements_need_quests: bool,
    /// What can be learned about each kind of weapon.
    pub proficiencies: kinetix_data::proficiency::Proficiencies,
    /// How players know it.
    pub name: Box<str>,
    /// Whether players may only fight each other in a war of guilds.
    pub realm: crate::Realm,
    pub(crate) map: BaseMap,
    pub(crate) types: ItemTypes,
    /// Tiles that changed since the map was loaded.
    pub(crate) piles: Piles,
    pub(crate) items: Items,
    /// Kept in order, so that everything runs the same way every time.
    pub(crate) parties: BTreeMap<PartyId, Party>,
    pub(crate) last_party: u32,
    pub(crate) guilds: crate::guild::Guilds,
    pub(crate) houses: crate::house::Houses,
    pub(crate) market: crate::market::Market,
    pub(crate) runes: std::collections::HashMap<u16, crate::describe::RuneNeeds>,
    pub(crate) raids: crate::raid::Raids,
    pub(crate) achievements: BTreeMap<u16, crate::Achievement>,
    /// The first of each ranking, by character.
    pub(crate) champions: Vec<(crate::Ranking, u32)>,
    pub(crate) own_channels: crate::own_channel::OwnChannels,
    voices: crate::chat::Voices,
    pub(crate) teams: crate::team::Teams,
    /// Who looks into each tile.
    pub(crate) browsers: std::collections::HashMap<Position, Vec<CreatureId>>,
    /// Players whose items crossed the ground since the last save.
    pub(crate) traders: HashSet<CreatureId>,
    pub(crate) creatures: SlotMap<CreatureId, Creature>,
    grid: Grid,
    /// Every creature by its number.
    numbers: FxHashMap<u32, CreatureId>,
    last_number: u32,
    pub(crate) events: Vec<GameEvent>,
    pub(crate) triggers: VecDeque<Trigger>,
    /// The part of the day scripts were last told of.
    pub(crate) last_period: Option<crate::Period>,
    /// Items a script created and did not put anywhere yet.
    pub(crate) nowhere: HashMap<u64, Item>,
    /// Letters and parcels nobody took to their receivers yet.
    pub(crate) mail: Vec<crate::Posted>,
    /// Where items went while scripts run, for those that still refer to them.
    pub(crate) moved: HashMap<u64, Place>,
    /// What scripts keep about the world itself.
    pub data: Store,
    /// What is to be done and when, soonest first.
    pub(crate) agenda: BinaryHeap<Reverse<(u64, Due)>>,
    pub(crate) now: u64,
    pub(crate) epoch: u64,
    pub(crate) chance: Chance,
    pub rates: Rates,
    /// What everyone learns during an event, in hundredths of the usual.
    pub(crate) event_experience: Option<u16>,
    pub(crate) festivity: crate::Festivity,
    /// Percent more experience every party shares, for what the world did.
    pub party_favor: u16,
    /// Every outfit, mount and familiar there is.
    pub wardrobe: Wardrobe,
    /// By name in lowercase.
    pub(crate) kinds: FxHashMap<Arc<str>, Arc<MonsterKind>>,
    /// The key of the kind of each race in the bestiary.
    pub(crate) beasts: std::collections::BTreeMap<u16, Arc<str>>,
    pub(crate) bosses: std::collections::BTreeMap<u16, Arc<str>>,
    pub(crate) boosted: crate::Boosted,
    pub(crate) npc_kinds: FxHashMap<Arc<str>, Arc<NpcKind>>,
    pub(crate) npc_prices: FxHashMap<u16, crate::hunt::NpcPrice>,
    pub(crate) put_back: crate::hunt::PutBack,
    pub(crate) cradles: Vec<Cradle>,
    /// When each item on the ground that changes with time does so.
    pub(crate) fading: FxHashMap<u64, u64>,
    pub(crate) claims: FxHashMap<u64, Claim>,
    /// What was done against each boss that rewards all who took part.
    pub(crate) frays: FxHashMap<CreatureId, Vec<crate::fray::Effort>>,
    /// The corpse of each of them that fell and has yet to give its rewards.
    pub(crate) remains: FxHashMap<CreatureId, (u64, crate::item::ContainerId)>,
    /// Corpses with something for each of those who fought.
    pub(crate) bodies: FxHashMap<u64, crate::spoils::Body>,
    /// Who answers for each magic field.
    pub(crate) field_makers: FxHashMap<u64, crate::stance::Maker>,
    /// How often a character killed another since the start, where that gives
    /// experience.
    pub(crate) murders: FxHashMap<(u32, u32), u8>,
    pub(crate) fallen: Vec<CreatureId>,
    pub(crate) harvests: Vec<crate::death::Harvest>,
    pub(crate) rests: crate::rest::Known,
    /// Monsters the forge made stronger.
    pub(crate) touched: crate::influence::Touched,
    pub(crate) echoes: crate::echo::Echoes,
    /// Players to be sent away, and to be saved soon.
    pub(crate) leavers: Vec<CreatureId>,
    pub(crate) to_save: Vec<CreatureId>,
    /// What players do with coins, to be answered from outside.
    pub(crate) orders: Vec<(CreatureId, crate::Order)>,
    /// Names a script wants to know about, and for which player.
    pub(crate) sought: Vec<(CreatureId, String)>,
    pub(crate) gate: crate::Gate,
    /// What only the server can do for the staff.
    pub(crate) demands: Vec<crate::Demand>,
    /// How many times each product of the store was bought.
    pub(crate) sales: FxHashMap<Box<str>, u32>,
    /// Those that serve each master.
    pub(crate) summons: FxHashMap<CreatureId, Vec<CreatureId>>,
    pub(crate) regions: Vec<Region>,
    /// What there is to know of each spell, by its number.
    pub(crate) spells: std::collections::BTreeMap<u16, crate::SpellFacts>,
    /// The value scripts keep about the shrines of monks, and how much of it
    /// means that all were seen.
    pub(crate) shrines: Option<(Box<str>, i64)>,
    /// Weapons and ammunition whose effect is up to a script.
    pub scripted_weapons: HashSet<u16>,
}

impl World {
    #[must_use]
    pub fn new(map: BaseMap, types: ItemTypes) -> Self {
        Self {
            map,
            types,
            ..Self::default()
        }
    }

    #[must_use]
    pub fn item_types(&self) -> &ItemTypes {
        &self.types
    }

    /// The player with a name, in any case.
    #[must_use]
    pub fn player_named(&self, name: &str) -> Option<CreatureId> {
        let mut players = self.players();
        let found = players.find(|(_, creature)| creature.name.eq_ignore_ascii_case(name));
        found.map(|(id, _)| id)
    }

    /// How much a player has been talking.
    pub fn voice_mut(&mut self, id: CreatureId) -> Option<&mut Voice> {
        Some(&mut self.creature_mut(id)?.player_mut()?.voice)
    }

    /// Items and creatures on a tile.
    #[must_use]
    pub fn things_at(&self, position: Position) -> usize {
        self.stack(position).map_or(0, Iterator::count) + self.creatures_at(position).count()
    }

    /// Sets the number of the next item created. It must be above any ever
    /// used, or two items could be taken for the same one.
    pub fn number_items_from(&mut self, first: u64) {
        self.items.number_from(first);
    }

    /// The temple of a town, by town id.
    #[must_use]
    pub fn temple(&self, town: u32) -> Option<Position> {
        let town = self.map.towns.iter().find(|known| known.id == town)?;
        Some(town.temple)
    }

    /// Number, name and temple of each town.
    pub fn towns(&self) -> impl Iterator<Item = (u32, &str, Position)> {
        let towns = self.map.towns.iter();
        towns.map(|town| (town.id, town.name.as_ref(), town.temple))
    }

    /// Adds a creature exactly where it says it is.
    pub fn add_creature(&mut self, creature: Creature) -> CreatureId {
        let position = creature.position;
        let is_player = creature.player().is_some();
        let id = self.place(creature);
        if is_player {
            self.refresh_wheel(id);
            self.refresh_perks(id);
            self.refresh_speed(id);
            self.wake(id);
            self.stir(id);
        }
        self.events.push(GameEvent::Appeared { id, position });
        self.triggers.push_back(Trigger::Step {
            id,
            from: position,
            to: position,
        });
        id
    }

    /// Puts a creature in the world without telling anyone.
    pub(crate) fn place(&mut self, mut creature: Creature) -> CreatureId {
        creature.pace = creature.speed;
        if let Some(player) = creature.player_mut()
            && let Some(voice) = self.voices.take(player.character)
        {
            player.voice = voice;
        }
        let position = creature.position;
        creature.number = match creature.player() {
            Some(player) => number_of(player.character),
            None => self.next_number(),
        };
        let number = creature.number;
        let heeds = creature.heeds;
        let id = self.creatures.insert(creature);
        self.numbers.insert(number, id);
        if heeds.has(Heeds::BORN) {
            self.triggers.push_back(Trigger::Born { id });
        }
        self.settle_on_tile(id);
        self.cross_regions(id, None, position);
        id
    }

    fn next_number(&mut self) -> u32 {
        loop {
            self.last_number = (self.last_number + 1) % OTHERS;
            let number = FIRST_OTHER + self.last_number;
            if !self.numbers.contains_key(&number) {
                return number;
            }
        }
    }

    /// The creature with a number, if it is still in the world.
    #[must_use]
    pub fn numbered(&self, number: u32) -> Option<CreatureId> {
        self.numbers.get(&number).copied()
    }

    /// Adds a creature at the first of `places` with room on it or right
    /// beside it, on the same side of the walls of a house. Monsters are not
    /// pushed into a protection zone. Who slept in a bed is still there. `None` if all of them are taken.
    pub fn enter(
        &mut self,
        mut creature: Creature,
        places: impl IntoIterator<Item = Position>,
    ) -> Option<CreatureId> {
        let bed = creature.player().and_then(|it| self.bed_of(it.character));
        let house = |position| self.house_at(position).map(|house| house.plan.id);
        let is_monster = creature.monster().is_some();
        let places: Vec<_> = places.into_iter().collect();
        let near = places.iter().copied().find_map(|place| {
            if bed == Some(place) && self.creatures_at(place).next().is_none() {
                return Some(place);
            }
            let mut candidates = (0..=1).flat_map(|distance: i8| {
                (-distance..=distance)
                    .flat_map(move |dy| (-distance..=distance).map(move |dx| (dx, dy)))
            });
            candidates.find_map(|(dx, dy)| {
                place
                    .offset(dx, dy, 0)
                    .filter(|&position| house(position) == house(place))
                    .filter(|&position| self.is_resting_place(position))
                    .filter(|&position| {
                        !is_monster || self.is_safe_zone(place) || !self.is_safe_zone(position)
                    })
            })
        });
        creature.position = near.or_else(|| {
            places
                .into_iter()
                .find_map(|place| self.place_in_crowd(place))
        })?;
        let id = self.add_creature(creature);
        self.tell_friends(id, true);
        Some(id)
    }

    /// The nearest free place someone could have walked to from here, for when
    /// everything around is taken, such as in a crowded temple.
    fn place_in_crowd(&self, start: Position) -> Option<Position> {
        /// Steps enough for the largest temples, without going around town.
        const PLACES: usize = 600;
        let house = |position| self.house_at(position).map(|house| house.plan.id);
        let here = (house(start), self.is_safe_zone(start));
        let mut reached = vec![start];
        let mut next = 0;
        while let Some(&from) = reached.get(next) {
            next += 1;
            for (dx, dy) in [(0, -1), (1, 0), (0, 1), (-1, 0)] {
                let Some(to) = from.offset(dx, dy, 0) else {
                    continue;
                };
                if reached.contains(&to)
                    || !self.is_stand(to)
                    || (house(to), self.is_safe_zone(to)) != here
                {
                    continue;
                }
                if self.is_free(to) {
                    return Some(to);
                }
                if reached.len() < PLACES {
                    reached.push(to);
                }
            }
        }
        None
    }

    /// The player of a character, if it is in the world.
    #[must_use]
    pub fn player_of(&self, character: u32) -> Option<CreatureId> {
        self.numbered(number_of(character))
    }

    pub fn remove_creature(&mut self, id: CreatureId) -> Option<Creature> {
        let index = self.stack_index(id)?;
        self.share_spoils(id, 1.0, &[]);
        self.close_all(id);
        self.cancel_trade(id);
        self.part_from_party(id);
        self.close_own_channel(id);
        self.forget_guest(id);
        self.unlist_team(id);
        // Not if another player already came for the same character.
        let number = self.creature(id).map(Creature::number);
        if number.and_then(|number| self.numbered(number)) == Some(id) {
            self.tell_friends(id, false);
        }
        if let Some(master) = self.creature(id).and_then(Creature::master) {
            self.list_summon(master, id, false);
        }
        let mut creature = self.creatures.remove(id)?;
        self.discard_belongings(&mut creature);
        self.forget_talks(id, &creature);
        self.traders.remove(&id);
        self.summons.remove(&id);
        self.frays.remove(&id);
        self.remains.remove(&id);
        if let Some(spawn) = creature.monster().and_then(|monster| monster.spawn) {
            self.await_birth(spawn);
        }
        // Another player may already have come for the same character.
        if self.numbers.get(&creature.number) == Some(&id) {
            self.numbers.remove(&creature.number);
            if let Some(player) = creature.player() {
                let voice = player.voice.clone();
                self.voices.keep(player.character, voice, self.now);
            }
        }
        self.grid.remove(creature.position, id);
        self.events.push(GameEvent::Disappeared {
            id,
            position: creature.position,
            index,
            hidden: creature.is_hidden(),
        });
        Some(creature)
    }

    #[must_use]
    pub fn creature(&self, id: CreatureId) -> Option<&Creature> {
        self.creatures.get(id)
    }

    pub fn creature_mut(&mut self, id: CreatureId) -> Option<&mut Creature> {
        self.creatures.get_mut(id)
    }

    /// Creatures on a tile, from the earliest to the latest arrival.
    pub fn creatures_at(&self, position: Position) -> impl Iterator<Item = CreatureId> + '_ {
        self.grid.at(position)
    }

    /// Creatures up to `reach` tiles away in x and y, on the given floors.
    pub fn creatures_around(
        &self,
        center: Position,
        reach: u16,
        floors: RangeInclusive<u8>,
    ) -> impl Iterator<Item = CreatureId> + '_ {
        self.grid.around(center, reach, floors)
    }

    /// Place of a creature in the stack of its tile, counting what is below.
    #[must_use]
    pub fn stack_index(&self, id: CreatureId) -> Option<usize> {
        let position = self.creatures.get(id)?.position;
        let below = self.items_below(position);
        Some(below + self.grid.at(position).position(|other| other == id)?)
    }

    /// Puts a creature on its tile after all others, but before those who are
    /// hidden: who does not see them counts the same as who does.
    pub(crate) fn settle_on_tile(&mut self, id: CreatureId) {
        let Some(creature) = self.creatures.get(id) else {
            return;
        };
        let position = creature.position;
        let before = match creature.is_hidden() {
            true => None,
            false => {
                let mut there = self.grid.at(position);
                there.find(|&other| other != id && self.is_hidden(other))
            }
        };
        self.grid.remove(position, id);
        self.grid.insert(position, id, before);
    }

    pub fn turn(&mut self, id: CreatureId, direction: Direction) {
        let facing = direction.facing();
        if let Some(creature) = self.creatures.get_mut(id)
            && creature.direction != facing
            && !creature.has_fixed_direction()
        {
            creature.direction = facing;
            self.events.push(GameEvent::Turned { id });
        }
    }

    /// Moves a creature without asking whether it may go there.
    pub(crate) fn relocate(&mut self, id: CreatureId, to: Position) {
        let Some(index) = self.stack_index(id) else {
            return;
        };
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        let from = std::mem::replace(&mut creature.position, to);
        self.grid.remove(from, id);
        self.set_training(id, false);
        self.settle_on_tile(id);
        self.events.push(GameEvent::Moved {
            id,
            from,
            index,
            to,
        });
        self.triggers.push_back(Trigger::Step { id, from, to });
        self.cross_regions(id, Some(from), to);
        let shelter = crate::combat::zone::PROTECTION | crate::combat::zone::NO_PVP;
        if (self.tile_flags(from) ^ self.tile_flags(to)) & shelter != 0 {
            self.note_attitude(id);
        }
        self.close_far_windows(id);
        self.mind_depot(id);
        self.enter_field(id);
        self.mind_mount(id);
        self.mind_talks(id);
        self.stir(id);
        self.tread(id, to);
    }

    /// Tells something that only matters once however many times it happens.
    pub fn tell_once(&mut self, event: GameEvent) {
        if !self.events.contains(&event) {
            self.events.push(event);
        }
    }

    pub(crate) fn emit(&mut self, event: GameEvent) {
        self.events.push(event);
    }

    /// Takes everything that happened since the last call, in order. Call it
    /// after every change: events point to the world as it is right then.
    pub fn take_events(&mut self) -> Vec<GameEvent> {
        std::mem::take(&mut self.events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_old_id_never_finds_a_new_creature() {
        let mut world = World::default();
        let rat = world.add_creature(Creature::new("Rat", Position::default(), 20));
        world.remove_creature(rat);
        let dragon = world.add_creature(Creature::new("Dragon", Position::default(), 1000));

        assert!(world.creature(rat).is_none());
        assert_eq!(world.creature(dragon).unwrap().name.as_ref(), "Dragon");
    }

    #[test]
    fn creatures_are_found_by_tile_and_by_distance() {
        let mut world = World::default();
        let at = |x, z| Creature::new("Rat", Position::new(x, 100, z), 20);
        let first = world.add_creature(at(100, 7));
        let second = world.add_creature(at(100, 7));
        let far = world.add_creature(at(130, 7));
        let below = world.add_creature(at(100, 9));

        let here = Position::new(100, 100, 7);
        assert_eq!(
            world.creatures_at(here).collect::<Vec<_>>(),
            [first, second]
        );
        assert_eq!(world.stack_index(second), Some(1));
        let around = |reach, floors| world.creatures_around(here, reach, floors).count();
        assert_eq!((around(29, 7..=7), around(30, 7..=7)), (2, 3));
        assert_eq!(around(30, 0..=15), 4);
        assert_ne!(far, below);
    }
}
