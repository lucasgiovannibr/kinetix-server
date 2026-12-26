// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Steps, paths, speed and changes of floor.

use std::collections::VecDeque;

use kinetix_core::{Attributes, Direction, GROUND_FLOOR, MAX_FLOOR, Position};
use kinetix_data::{items::FloorChange, map::TileTraits};

use crate::{
    Ailment, Creature, CreatureId, GameEvent, Refusal, World, agenda::Due, combat::zone,
    item::ItemRef, moving::Intent,
};

/// Longest path a client can ask for: its length travels in one byte.
pub const MAX_PATH: usize = 255;

/// Milliseconds between chances to step.
const BEAT: u64 = 50;
/// Ground speed used where the ground does not tell.
const DEFAULT_GROUND: u16 = 150;
/// ASSUMED(15.40): the manual only says that a diagonal takes longer; players
/// counted three steps, and less when the floor changes.
const DIAGONAL_COST: u64 = 3;
const FLOOR_CHANGE_COST: u64 = 2;

/// Steps a creature still has to take.
#[derive(Clone, Debug, Default)]
pub(crate) struct Walk {
    path: VecDeque<Direction>,
    /// Earliest time of the next step.
    ready_at: u64,
    /// Whether a timer is already waiting for that time.
    scheduled: bool,
    /// What to do once the path ends.
    intent: Option<Intent>,
    /// Ways it had to look for since its last step.
    detours: u8,
}

/// Other ways looked for at once when someone stands in the way.
const MOST_DETOURS: u8 = 2;

impl Walk {
    /// Whether the last step is still going on.
    pub(crate) fn is_stepping(&self, now: u64) -> bool {
        self.ready_at > now
    }
}

/// Milliseconds a straight step takes on a ground.
///
/// The client applies the same formula, with the constants sent at login, to
/// animate the step; both must agree or walking stutters.
#[must_use]
pub fn step_duration(speed: u16, ground_speed: u16) -> u64 {
    let pace = (857.36 * (f64::from(speed) + 261.29).ln() - 4795.01 + 0.5).floor();
    let ground = match ground_speed {
        0 => DEFAULT_GROUND,
        known => known,
    };
    let duration = (1000.0 * f64::from(ground) / pace.max(1.0)).floor();
    // Between 0 and 65,535,000 by construction.
    #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
    let duration = duration as u64;
    // Never free, or a whole path would be walked at once.
    duration.max(1).div_ceil(BEAT) * BEAT
}

impl World {
    /// Follows a path from the first step on, replacing any other. Times are
    /// in milliseconds on any clock that never goes back.
    pub fn follow_path(
        &mut self,
        id: CreatureId,
        path: impl IntoIterator<Item = Direction>,
        now: u64,
    ) {
        self.follow_path_to(id, path, None, now);
    }

    pub(crate) fn follow_path_to(
        &mut self,
        id: CreatureId,
        path: impl IntoIterator<Item = Direction>,
        intent: Option<Intent>,
        now: u64,
    ) {
        if let Some(creature) = self.creature_mut(id) {
            creature.walk.path = path.into_iter().take(MAX_PATH).collect();
            creature.walk.intent = intent;
            self.continue_walk(id, now);
        }
    }

    /// Gives up the steps not taken yet.
    pub fn stop_walking(&mut self, id: CreatureId) {
        let Some(creature) = self.creature_mut(id) else {
            return;
        };
        creature.walk.intent = None;
        if !std::mem::take(&mut creature.walk.path).is_empty() {
            self.emit(GameEvent::Stopped { id, refused: false });
        }
    }

    /// Forgets the steps left without telling: whoever calls this moves the
    /// creature.
    pub(crate) fn abandon_walk(&mut self, id: CreatureId) {
        if let Some(creature) = self.creature_mut(id) {
            creature.walk.path.clear();
            creature.walk.intent = None;
        }
    }

    /// Takes a step that was due at `when`.
    pub(crate) fn take_step(&mut self, id: CreatureId, when: u64, now: u64) {
        if let Some(creature) = self.creature_mut(id) {
            creature.walk.scheduled = false;
            // Counting from when the step was due keeps small delays of the
            // timer from adding up; a long one is not made up for in a rush.
            self.continue_walk(id, when.max(now.saturating_sub(BEAT)));
        }
    }

    fn continue_walk(&mut self, id: CreatureId, now: u64) {
        let Some(creature) = self.creature_mut(id) else {
            return;
        };
        if creature.walk.ready_at <= now {
            if let Some(direction) = creature.walk.path.pop_front() {
                self.step(id, direction, now);
            } else if let Some(intent) = creature.walk.intent.take() {
                self.act(id, intent, now, false);
            }
        }
        let Some(creature) = self.creature_mut(id) else {
            return;
        };
        let pending = !creature.walk.path.is_empty() || creature.walk.intent.is_some();
        if pending && !creature.walk.scheduled {
            creature.walk.scheduled = true;
            let when = creature.walk.ready_at;
            self.schedule(when, Due::Step(id));
        }
    }

    /// Takes who watches over the game where it pointed to on its map.
    ///
    /// # Errors
    /// Fails for anyone else, and where there is no ground.
    pub fn jump(&mut self, id: CreatureId, to: Position) -> Result<(), crate::Refusal> {
        if !self.has_access(id) {
            return Err(crate::Refusal::NotPossible);
        }
        self.teleport(id, to)
    }

    /// Someone stepped in the way of who goes to do something: does it from
    /// here or along another way. False if there was nothing to do.
    fn go_around(&mut self, id: CreatureId, now: u64) -> bool {
        let Some(creature) = self.creature_mut(id) else {
            return false;
        };
        let walk = &mut creature.walk;
        if walk.detours >= MOST_DETOURS {
            return false;
        }
        let Some(intent) = walk.intent.take() else {
            return false;
        };
        walk.detours += 1;
        walk.path.clear();
        self.act(id, intent, now, true);
        true
    }

    fn step(&mut self, id: CreatureId, direction: Direction, now: u64) {
        let direction = self.stagger(id, direction);
        let Some(creature) = self.creature_mut(id) else {
            return;
        };
        let from = creature.position;
        let speed = creature.pace;
        let is_monster = creature.monster().is_some();
        let faced = creature.direction;
        if !creature.has_fixed_direction() {
            creature.direction = direction.facing();
        }
        let held = creature.is_held();
        let rooted = held || self.has_condition(id, Ailment::Rooted);
        let target = if speed == 0 || rooted {
            None
        } else if is_monster {
            // Monsters never leave their floor on their own.
            let target = from.step(direction);
            let target = target.filter(|&target| self.may_enter(id, target));
            if let Some(target) = target {
                self.make_way(id, target);
            }
            target.filter(|&target| self.has_room_for(id, target))
        } else {
            self.step_target(id, from, direction)
                .or_else(|| self.hidden_target(id, from.step(direction)))
        };
        let mut barred = rooted;
        let target = target.filter(|&target| match self.check_zone(id, target) {
            Ok(()) => true,
            Err(reason) => {
                barred = true;
                self.refuse(id, reason);
                false
            }
        });
        let Some(target) = target else {
            if let Some(to) = from.step(direction).filter(|_| !rooted) {
                self.blame_blockers(id, to);
            }
            if !barred && self.go_around(id, now) {
                return;
            }
            let mut turned = false;
            if let Some(creature) = self.creature_mut(id) {
                creature.walk.path.clear();
                creature.walk.intent = None;
                // Who cannot leave its place does not turn either.
                let turns = |player: &crate::Player| player.turns_when_blocked && !rooted;
                match creature.player().map(turns) {
                    Some(true) => turned = creature.direction != faced,
                    Some(false) => creature.direction = faced,
                    None => {}
                }
            }
            if turned {
                self.emit(GameEvent::Turned { id });
            }
            self.emit(GameEvent::Stopped { id, refused: true });
            return;
        };

        let (before, to) = self.carried_from(target);
        if before.z != to.z
            && let Some(facing) = straight_direction(before, to)
            && let Some(creature) = self.creature_mut(id)
        {
            creature.direction = facing;
        }
        self.relocate(id, to);

        let ground = self
            .stack(to)
            .and_then(|mut stack| stack.next())
            .and_then(|ground| self.item_types().get(ground.type_id()))
            .map_or(0, |ground| ground.ground_speed);
        let cost = if from.z != to.z {
            FLOOR_CHANGE_COST
        } else if direction.is_diagonal() {
            DIAGONAL_COST
        } else {
            1
        };
        let cost = cost * self.reluctance(id);
        if let Some(creature) = self.creature_mut(id) {
            creature.walk.ready_at = now + step_duration(speed, ground) * cost;
            creature.walk.detours = 0;
            if target != to {
                // The rest of the path was drawn for the place left behind.
                creature.walk.path.clear();
            }
        }
    }

    /// Who is drunk does not always go where it wants.
    fn stagger(&mut self, id: CreatureId, direction: Direction) -> Direction {
        /// ASSUMED(15.40): one step in this many.
        const ONE_IN: u32 = 5;
        const WAYS: [Direction; 4] = [
            Direction::North,
            Direction::East,
            Direction::South,
            Direction::West,
        ];
        if !self.has_condition(id, Ailment::Drunk) || !self.chance.one_in(1, ONE_IN) {
            return direction;
        }
        if let Some(position) = self.creature(id).map(Creature::position) {
            self.emit(GameEvent::Growled {
                id,
                position,
                text: "Hicks!".into(),
                yells: false,
            });
        }
        self.chance.pick(&WAYS).copied().unwrap_or(direction)
    }

    /// Who fought another player waits before entering a protection zone, and
    /// only who is invited enters a house.
    fn check_zone(&self, id: CreatureId, target: Position) -> Result<(), Refusal> {
        let locked = self
            .creature(id)
            .and_then(Creature::player)
            .is_some_and(|player| player.locked);
        let landing = self.carried_from(target).1;
        if locked && self.tile_flags(landing) & zone::PROTECTION != 0 {
            return Err(Refusal::LockedOut);
        }
        if !self.may_come_in(id, landing) {
            return Err(Refusal::NotInvited);
        }
        Ok(())
    }

    /// Monsters move slower beside their target.
    fn reluctance(&self, id: CreatureId) -> u64 {
        let beside = self
            .creature(id)
            .filter(|creature| creature.monster().is_some() && creature.master.is_none())
            .and_then(|creature| Some((creature, self.creature(creature.target?)?)))
            .is_some_and(|(creature, target)| {
                crate::moving::is_beside(creature.position, target.position)
            });
        if beside { 2 } else { 1 }
    }

    /// Whether whoever steps on a tile ends up on another.
    pub(crate) fn leads_away(&self, position: Position) -> bool {
        self.carried_to(position).is_some()
    }

    /// Where one step leads before the tile itself moves the creature on.
    fn step_target(
        &self,
        id: CreatureId,
        from: Position,
        direction: Direction,
    ) -> Option<Position> {
        let to = from.step(direction)?;
        if !direction.is_diagonal() {
            if let Some(up) = self.climb_target(id, from, to) {
                return Some(up);
            }
            if let Some(down) = self.descent_target(id, from, to) {
                return Some(down);
            }
        }
        self.has_room_for(id, to).then_some(to)
    }

    /// Climbing from a pile of raised items to the floor above.
    fn climb_target(&self, id: CreatureId, from: Position, to: Position) -> Option<Position> {
        // The surface and the underground are never joined by a pile.
        if from.z == GROUND_FLOOR + 1 || !self.traits(from).climbable() {
            return None;
        }
        let overhead = from.offset(0, 0, -1)?;
        let up = to.offset(0, 0, -1)?;
        let traits = self.traits(up);
        (is_open(self.traits(overhead))
            && traits.has_ground()
            && !traits.blocks()
            && traits.floor_change.is_none()
            && self.is_free_for(id, up))
        .then_some(up)
    }

    /// Stepping off an edge onto a pile of raised items on the floor below.
    fn descent_target(&self, id: CreatureId, from: Position, to: Position) -> Option<Position> {
        if from.z == GROUND_FLOOR || !is_open(self.traits(to)) {
            return None;
        }
        let down = to.offset(0, 0, 1)?;
        let traits = self.traits(down);
        (traits.climbable()
            && traits.has_ground()
            && !traits.walled()
            && self.is_free_for(id, down))
        .then_some(down)
    }

    /// Follows stairs, holes and teleports from a tile until one where the
    /// creature stays. Returns the last two tiles.
    pub(crate) fn carried_from(&self, start: Position) -> (Position, Position) {
        let (mut before, mut here) = (start, start);
        // A chain of teleports can form a loop; nothing real is this long.
        for _ in 0..MAX_FLOOR {
            match self.carried_to(here) {
                Some(next) if next != here => (before, here) = (here, next),
                _ => break,
            }
        }
        (before, here)
    }

    fn carried_to(&self, position: Position) -> Option<Position> {
        let destination = match self.traits(position).floor_change {
            Some(FloorChange::Down) => self.landing(position)?,
            Some(FloorChange::North) => position.offset(0, -1, -1)?,
            Some(FloorChange::South) => position.offset(0, 1, -1)?,
            Some(FloorChange::East) => position.offset(1, 0, -1)?,
            Some(FloorChange::West) => position.offset(-1, 0, -1)?,
            Some(FloorChange::SouthAlt) => position.offset(0, 2, -1)?,
            Some(FloorChange::EastAlt) => position.offset(2, 0, -1)?,
            None => self.teleport_target(position)?,
        };
        // A hole or teleport to nowhere must not swallow anyone.
        self.traits(destination).has_ground().then_some(destination)
    }

    /// Where someone falling at `position` lands: beside the stairs, if any,
    /// so as not to go straight back up.
    fn landing(&self, position: Position) -> Option<Position> {
        let change_at = |dx, dy| {
            position
                .offset(dx, dy, 1)
                .and_then(|below| self.traits(below).floor_change)
        };
        // The wide stairs begin one tile before the hole.
        if change_at(0, -1) == Some(FloorChange::SouthAlt) {
            return position.offset(0, -2, 1);
        }
        if change_at(-1, 0) == Some(FloorChange::EastAlt) {
            return position.offset(-2, 0, 1);
        }
        let (dx, dy) = match change_at(0, 0) {
            Some(FloorChange::North) => (0, 1),
            Some(FloorChange::South) => (0, -1),
            Some(FloorChange::SouthAlt) => (0, -2),
            Some(FloorChange::East) => (-1, 0),
            Some(FloorChange::EastAlt) => (-2, 0),
            Some(FloorChange::West) => (1, 0),
            Some(FloorChange::Down) | None => (0, 0),
        };
        position.offset(dx, dy, 1)
    }

    fn teleport_target(&self, position: Position) -> Option<Position> {
        self.stack(position)?.find_map(|item| match item {
            ItemRef::Map(item) => item.details?.destination,
            ItemRef::Own(item) => item.attributes()?.position(Attributes::DESTINATION),
        })
    }

    /// Whether nobody is there. Who is hidden is in nobody's way.
    pub(crate) fn is_free(&self, position: Position) -> bool {
        self.creatures_at(position).all(|id| self.is_hidden(id))
    }

    /// Who is hidden goes through others, but not through walls.
    fn hidden_target(&self, id: CreatureId, to: Option<Position>) -> Option<Position> {
        let traits = to.map(|to| self.traits(to))?;
        to.filter(|_| self.is_hidden(id) && traits.has_ground() && !traits.blocks())
    }

    /// Whether everyone there lets this one through.
    fn is_free_for(&self, id: CreatureId, position: Position) -> bool {
        self.creatures_at(position)
            .all(|other| self.lets_pass(other, id))
    }

    pub(crate) fn has_room_for(&self, id: CreatureId, position: Position) -> bool {
        let traits = self.traits(position);
        traits.has_ground()
            && self.is_free_for(id, position)
            && (!traits.blocks() || self.walls_yield(position, id))
    }

    /// Whether someone could stay there, be the tile taken now or not.
    pub(crate) fn is_stand(&self, position: Position) -> bool {
        let traits = self.traits(position);
        traits.has_ground() && !traits.blocks() && self.carried_to(position).is_none()
    }

    /// Whether someone can be placed there and stay.
    pub(crate) fn is_resting_place(&self, position: Position) -> bool {
        self.is_free(position) && self.is_stand(position)
    }
}

/// No floor to stand on and nothing in the way.
fn is_open(traits: TileTraits) -> bool {
    !traits.has_ground() && !traits.blocks()
}

/// The way from one column to another, ignoring floors, when it is straight.
fn straight_direction(from: Position, to: Position) -> Option<Direction> {
    use std::cmp::Ordering::{Equal, Greater, Less};
    match (to.x.cmp(&from.x), to.y.cmp(&from.y)) {
        (Equal, Less) => Some(Direction::North),
        (Equal, Greater) => Some(Direction::South),
        (Less, Equal) => Some(Direction::West),
        (Greater, Equal) => Some(Direction::East),
        _ => None,
    }
}
