// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Dying: what is lost, what is left behind and who gains from it.

use std::sync::Arc;

use kinetix_core::{Attribute, Attributes, Position};

use crate::{
    Creature, CreatureId, GameEvent, ItemHandle, MessageKind, Player, Realm, Toll, Trigger, World,
    combat::effect,
    growth::{Prized, TIRED},
    inventory::slot,
    item::Place,
    monster::Drop,
    party::PartyId,
    pvp::Skull,
    reward::Draw,
    toll::Verdict,
    vocation::Vocation,
};

/// Blessings that spare part of the loss.
const ALL_BLESSINGS: u8 = 7;
const BACKPACK: u8 = 3;
const NECKLACE: u8 = 2;
const AMULET_OF_LOSS: u16 = 3057;
const MALE_CORPSE: u16 = 4240;
const FEMALE_CORPSE: u16 = 4247;
/// Wounds older than this no longer count for a death.
pub(crate) const MEMORY_MS: u64 = 5 * 60_000;
/// Chance of losing the backpack, in a hundred, by number of blessings.
const BACKPACK_LOSS: [u32; 8] = [100, 70, 45, 25, 10, 0, 0, 0];

/// Where scripts write why there is more than usual in a corpse.
const SUFFIX: &str = "lootmessage_suffix";

/// A corpse whose contents are still to be told.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Harvest {
    monster: CreatureId,
    corpse: ItemHandle,
    player: CreatureId,
    /// Whoever is tired gets nothing.
    earned: bool,
}

impl Player {
    /// The part of everything learned that a death takes from who has this
    /// many blessings, in hundredths of a percent.
    fn loss_with(&self, protections: u8, realm: Realm) -> u32 {
        // Those who have not left the first levels lose nothing.
        if self.level < 8 && self.vocation != 0 {
            return 0;
        }
        let mut spared = f64::from(protections) * f64::from(realm.blessing_spares()) / 10_000.0;
        let percent = if self.level >= 24 {
            let next = crate::level_progress(self.level, self.experience);
            let level = f64::from(self.level) + f64::from(next) / 10_000.0;
            let lost = (level + 50.0) * 50.0 * (level * level - 5.0 * level + 8.0);
            // Precise enough for a percentage.
            #[allow(clippy::cast_precision_loss)]
            let experience = self.experience.max(1) as f64;
            lost / experience
        } else {
            if spared >= 0.40 {
                spared = 0.50;
            }
            10.0
        };
        if Vocation::get(self.vocation).promoted {
            spared += 0.30;
        }
        // At most a hundred percent.
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let hundredths =
            ((percent * realm.harshness()).min(100.0) * (1.0 - spared.min(1.0)) * 100.0).round()
                as u32;
        hundredths
    }
}

impl World {
    /// A creature has no health left. It stays, for scripts to look at, until
    /// [`bury`](Self::bury).
    pub(crate) fn fall(&mut self, id: CreatureId, by: Option<CreatureId>) {
        self.abandon_walk(id);
        let now = self.now;
        let Some(creature) = self.creatures.get_mut(id) else {
            return;
        };
        creature.target = None;
        creature.following = None;
        creature.wounds.retain(|wound| wound.at + MEMORY_MS >= now);
        let worst = creature
            .wounds
            .iter()
            .max_by_key(|wound| wound.amount)
            .map(|wound| wound.by);
        let killer = by.map(|by| self.leader(by));
        let worst = worst.map(|worst| self.leader(worst));
        let is_player = self
            .creature(id)
            .is_some_and(|creature| creature.player().is_some());
        if let Some(by) = by {
            self.burst(by, id);
        }
        let corpse = if is_player {
            self.lose_player(id, killer, worst)
        } else {
            if let Some(by) = by {
                let hunter = self.leader(by);
                self.savor_kill(hunter);
            }
            self.reward(id, worst)
        };
        self.triggers.push_back(Trigger::Death {
            id,
            corpse,
            killer: by,
            worst,
        });
    }

    /// Ends what is left of a creature that died. Whoever takes
    /// [`Trigger::Death`] must call this once done with it.
    pub fn bury(&mut self, id: CreatureId) {
        let Some(creature) = self.creature(id).filter(|it| it.health() == 0) else {
            return;
        };
        if creature.player().is_some() {
            self.emit(GameEvent::Died { id });
            self.fallen.push(id);
        } else {
            self.tell_harvest(id);
            self.leave_echo(id);
            self.remove_creature(id);
        }
    }

    /// Players who died and are ready to leave the world, with their life
    /// given back. Whoever takes them must remove them.
    pub fn take_fallen(&mut self) -> Vec<CreatureId> {
        let fallen = std::mem::take(&mut self.fallen);
        for &id in &fallen {
            self.revive(id);
        }
        fallen
    }

    /// Where a player will be the next time it comes.
    #[must_use]
    pub fn return_place(&self, id: CreatureId) -> Option<Position> {
        let creature = self.creature(id)?;
        let returns_to = creature.player().and_then(|player| player.returns_to);
        Some(returns_to.unwrap_or(creature.position))
    }

    /// What a monster gives: experience to all who hurt it and a corpse.
    fn reward(&mut self, id: CreatureId, worst: Option<CreatureId>) -> Option<ItemHandle> {
        let creature = self.creature(id)?;
        let position = creature.position;
        let monster = creature.monster()?;
        let kind = Arc::clone(&monster.kind);
        let (is_barren, is_uncounted) = (monster.is_barren, monster.is_uncounted);
        let summoned = creature.master.is_some();
        let wounds = creature.wounds.clone();
        if summoned {
            self.show_effect(position, effect::POFF);
            return None;
        }
        let all: u64 = wounds.iter().map(|wound| wound.amount).sum();
        let mut shares: Vec<(CreatureId, u64)> = Vec::new();
        for wound in wounds {
            let who = self.leader(wound.by);
            match shares.iter_mut().find(|(known, _)| *known == who) {
                Some((_, amount)) => *amount += wound.amount,
                None => shares.push((who, wound.amount)),
            }
        }
        // ASSUMED(15.40): a kill counts for everyone who hurt it and for the
        // parties that share experience with them.
        let mut hunters: Vec<CreatureId> = Vec::new();
        for &(who, _) in &shares {
            let party = self.sharing_party(who);
            let friends = party.map(|_| self.companions(who).collect::<Vec<_>>());
            for hunter in friends.into_iter().flatten().chain([who]) {
                if !hunters.contains(&hunter) {
                    hunters.push(hunter);
                }
            }
        }
        for &hunter in &hunters {
            let twice = kind.boss.is_none() && self.learns_twice(hunter);
            let times = self.rates.bestiary * if twice { 2 } else { 1 };
            let times = times * self.betterment(hunter);
            let is_double = match kind.boss {
                Some(_) => self.festivity.double_bosstiary,
                None => self.festivity.double_bestiary,
            };
            let times = times * if is_double { 2 } else { 1 };
            if !is_uncounted {
                self.count_kills(hunter, &kind, times);
            }
            self.study_kill(hunter, id, &kind);
        }
        let race = kind.beast.as_deref().map_or(0, |beast| beast.race);
        let prey = Prized {
            race,
            is_hazardous: self.is_hazardous(id),
        };
        let experience = kind.experience * self.forge_experience(id) / 100;
        let experience = experience * self.echo_experience(id);
        self.praise_for_warden(id, &kind);
        if let Some(worst) = worst {
            self.share_dust(id, worst);
        }
        // By the manual of the game (tibia.com, 4.1.9), what is left belongs to
        // the character that did the most damage.
        // ASSUMED(15.40): what it called fights for it, and of two who did the
        // same it is the first who attacked.
        let owner = shares
            .iter()
            .filter_map(|&(who, amount)| Some((who, amount, self.creature(who)?.player()?)))
            .reduce(|best, other| if other.1 > best.1 { other } else { best })
            .map(|(who, _, player)| (who, player.character, player.stamina_minutes));
        // What members of a party that shares earn is put together.
        let mut parties: Vec<(PartyId, u64)> = Vec::new();
        for (who, amount) in shares {
            let part = u128::from(experience) * u128::from(amount) / u128::from(all.max(1));
            let part = u64::try_from(part).unwrap_or(u64::MAX);
            if part == 0 {
                continue;
            }
            match self.sharing_party(who) {
                Some(party) => match parties.iter_mut().find(|(known, _)| *known == party) {
                    Some((_, amount)) => *amount += part,
                    None => parties.push((party, part)),
                },
                None => self.learn(who, part, prey),
            }
        }
        for (party, amount) in parties {
            self.split_experience(party, amount, experience, prey);
        }
        let corpse = self.create_item(kind.corpse, 1)?;
        let earned = owner.is_none_or(|(_, _, stamina)| stamina > TIRED);
        // Those who fought it get their share once scripts had their say.
        if kind.reward_boss {
            hunters.retain(|&it| self.creature(it).is_some_and(|it| it.player().is_some()));
            self.emit_slain(id, hunters, Vec::new());
            let corpse = self.lay_body(position, corpse)?;
            if let Some(inside) = self.item_of(corpse).and_then(crate::Item::contents) {
                self.remains.insert(id, (corpse.number, inside));
            }
            return Some(corpse);
        }
        if earned
            && !is_barren
            && let Some(container) = self.item_of(corpse).and_then(crate::Item::contents)
        {
            // Before the rest, so that there is room for it.
            self.fill_from_warden(id, container);
            let gut = owner.map_or(0, |(owner, _, _)| {
                self.charms_between(owner, id).strength(crate::Charm::Gut)
            });
            self.fill(
                container,
                &kind.loot,
                0,
                Draw {
                    gut,
                    factor: self.festivity.loot(),
                    ..Draw::usual()
                },
            );
            if let Some((type_id, count)) = self.slivers_of(id)
                && let Some(slivers) = self.create_item(type_id, count)
            {
                let _ = self.put_inside(container, slivers);
            }
        }
        let corpse = self.lay_body(position, corpse)?;
        if let Some((player, character, _)) = owner {
            self.claim(corpse, character);
            self.harvests.push(Harvest {
                monster: id,
                corpse,
                player,
                earned,
            });
        }
        Some(corpse)
    }

    /// Puts a body on the ground. What is returned finds it there even after
    /// other scripts ran, which are what forgets where things moved to.
    fn lay_body(&mut self, position: Position, corpse: ItemHandle) -> Option<ItemHandle> {
        self.lay_down(position, corpse).ok()?;
        let place = Place::Ground(position);
        Some(ItemHandle { place, ..corpse })
    }

    /// Tells what a monster left, once scripts added what they had to.
    fn tell_harvest(&mut self, id: CreatureId) {
        let Some(index) = self.harvests.iter().position(|it| it.monster == id) else {
            return;
        };
        let harvest = self.harvests.swap_remove(index);
        let name = self.creature(id).and_then(Creature::monster);
        let name = name.map(|monster| Arc::clone(&monster.kind.description));
        let (Some(name), Some(corpse)) = (name, self.item_of(harvest.corpse)) else {
            return;
        };
        let suffix = corpse.attributes().and_then(|own| own.text(SUFFIX));
        let suffix = suffix.filter(|text| !text.is_empty());
        let suffix = suffix.map(|text| format!(" ({text})")).unwrap_or_default();
        let names = corpse.contents().map(|id| self.list_contents(id));
        let names = names.unwrap_or_default();
        let contents = match (harvest.earned, names.is_empty()) {
            (false, _) => "nothing (due to low stamina)".to_owned(),
            (_, true) => "nothing".to_owned(),
            _ => names.join(", "),
        };
        let loot = corpse.contents().filter(|_| harvest.earned);
        let loot = loot.map_or_else(Vec::new, |id| self.units_inside(id));
        self.tell_slain(id, harvest.player, loot);
        let text = format!("Loot of {name}: {contents}{suffix}.");
        for companion in self.companions(harvest.player).collect::<Vec<_>>() {
            self.tell(companion, MessageKind::Loot, &text);
        }
        self.tell(harvest.player, MessageKind::Loot, &text);
    }

    /// Tells who hunted a monster that it died and what it left.
    /// ASSUMED(15.40): a party gets to know when it shares experience.
    fn tell_slain(&mut self, id: CreatureId, player: CreatureId, loot: Vec<(u16, u16)>) {
        let mut hunters = vec![player];
        if self.sharing_party(player).is_some() {
            hunters.extend(self.companions(player));
        }
        self.emit_slain(id, hunters, loot);
    }

    fn emit_slain(&mut self, id: CreatureId, hunters: Vec<CreatureId>, loot: Vec<(u16, u16)>) {
        if let Some(monster) = self.creature(id) {
            let slain = Box::new(crate::Slain {
                name: Arc::clone(&monster.name),
                outfit: monster.outfit,
                loot,
            });
            self.emit(GameEvent::Slain { hunters, slain });
        }
    }

    pub(crate) fn units_inside(&self, container: crate::ContainerId) -> Vec<(u16, u16)> {
        let inside = self.items.tree(container).into_iter();
        let inside = inside.filter_map(|id| self.container(id));
        let inside = inside.flat_map(|it| &it.items);
        inside
            .map(|item| (item.type_id, self.units_of(item)))
            .collect()
    }

    /// Everything in a container, by name.
    pub(crate) fn list_contents(&self, container: crate::ContainerId) -> Vec<String> {
        // Piles of the same type are told as one.
        let mut found: Vec<(u16, u32)> = Vec::new();
        for container in self.items.tree(container) {
            let container = self.items.containers.get(container);
            for item in container.into_iter().flat_map(|it| &it.items) {
                let kind = self.types.get(item.type_id);
                let stackable = kind.is_some_and(|kind| kind.stackable());
                let count = if stackable { item.count.max(1) } else { 1 };
                match found.iter_mut().find(|(known, _)| *known == item.type_id) {
                    Some((_, all)) => *all += u32::from(count),
                    None => found.push((item.type_id, count.into())),
                }
            }
        }
        found
            .into_iter()
            .map(|(type_id, count)| self.describe_units(type_id, count))
            .collect()
    }

    /// Whether a player still gets what monsters leave.
    #[must_use]
    pub fn earns_loot(&self, id: CreatureId) -> bool {
        let player = self.creature(id).and_then(Creature::player);
        player.is_some_and(|player| player.stamina_minutes > TIRED)
    }

    /// Draws each possible item.
    pub(crate) fn fill(
        &mut self,
        container: crate::ContainerId,
        loot: &[Drop],
        depth: u8,
        draw: Draw<'_>,
    ) {
        const DEEPEST: u8 = 4;
        for drop in loot {
            let kind = self.types.get(drop.type_id);
            let stackable = kind.is_some_and(|kind| kind.stackable());
            let is_gear = !stackable && self.types.gear(drop.type_id).is_some();
            if !draw.allows(drop, is_gear) {
                continue;
            }
            let is_product = self.types.notes(drop.type_id).is_some_and(|it| it.product);
            let gut = if is_product { draw.gut } else { 0 };
            let more = draw.odds_of(drop.type_id) * f64::from(10_000 + gut) / 10_000.0;
            let chance = f64::from(drop.chance) * self.rates.loot * more;
            // Never negative, and the conversion stops at the limits.
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let chance = chance as u32;
            if !self.chance.one_in(chance, Drop::ALWAYS) {
                continue;
            }
            let mut left = if stackable {
                self.chance
                    .between(drop.count.0.max(1).into(), drop.count.1.max(1).into())
            } else {
                1
            };
            while left > 0 {
                let units = left.min(crate::item::FULL_STACK.into());
                left -= units;
                let units = u16::try_from(units).unwrap_or(1);
                let units = if stackable {
                    units
                } else {
                    self.types.charges(drop.type_id).max(1)
                };
                let Some(item) = self.create_item(drop.type_id, units) else {
                    break;
                };
                if drop.action_id != 0 {
                    let action = Attribute::Number(drop.action_id.into());
                    let _ = self.set_attribute(item, Attributes::ACTION_ID, Some(action));
                }
                if let Some(text) = &drop.text {
                    let text = Attribute::Text(text.clone());
                    let _ = self.set_attribute(item, Attributes::TEXT, Some(text));
                }
                let inside = self.item_of(item).and_then(crate::Item::contents);
                if self.put_inside(container, item).is_err() {
                    break;
                }
                if let Some(inside) = inside
                    && depth < DEEPEST
                {
                    self.fill(inside, &drop.inside, depth + 1, draw);
                }
            }
        }
    }

    /// "a sword" or "3 gold coins".
    fn describe_units(&self, type_id: u16, count: u32) -> String {
        if count > 1 {
            return format!("{count} {}", self.types.plural(type_id));
        }
        match self.types.article(type_id) {
            "" => self.types.name(type_id).to_owned(),
            article => format!("{article} {}", self.types.name(type_id)),
        }
    }

    /// Chance of losing the backpack, in a hundred, or nothing if a player
    /// loses all it wears.
    #[must_use]
    pub fn backpack_loss(&self, id: CreatureId) -> Option<u8> {
        let player = self.creature(id)?.player()?;
        if player.skull >= Skull::Red {
            return None;
        }
        if self.wears_amulet_of_loss(id) {
            return Some(0);
        }
        let loss = BACKPACK_LOSS.get(usize::from(player.protections()));
        u8::try_from(loss.copied().unwrap_or(0)).ok()
    }

    #[must_use]
    pub fn wears_amulet_of_loss(&self, id: CreatureId) -> bool {
        let worn = self.worn(id, NECKLACE);
        worn.is_some_and(|look| look.type_id == AMULET_OF_LOSS)
    }

    /// Hundredths of a percent of everything learned that a death takes.
    #[must_use]
    pub fn death_loss(&self, id: CreatureId) -> u32 {
        let player = self.creature(id).and_then(Creature::player);
        player.map_or(0, |player| {
            player.loss_with(player.protections(), self.realm)
        })
    }

    fn lose_player(
        &mut self,
        id: CreatureId,
        killer: Option<CreatureId>,
        worst: Option<CreatureId>,
    ) -> Option<ItemHandle> {
        let position = self.creature(id)?.position;
        let Verdict { toll, by_players } = self.verdict(id, killer);
        self.creature_mut(id)?.player_mut()?.toll = toll;
        self.tell(id, MessageKind::Event, "You are dead.");
        let part = match toll {
            Toll::Free => return None,
            Toll::Blessed => 0,
            Toll::Part(part) => u32::from(part),
        };
        self.picture_death(id, killer, worst);
        self.judge_death(id, killer, worst);
        self.note_fall(id, killer, worst);
        if let Some(killer) = killer {
            self.count_war_kill(self.leader(killer), id);
        }
        let player = self.creature(id)?.player()?;
        let (before, blessings, skull) = (player.experience, player.protections(), player.skull);
        let is_male = player.is_male;
        let corpse = if is_male { MALE_CORPSE } else { FEMALE_CORPSE };
        // On the ground first: what does not fit there must not take the
        // belongings with it.
        let corpse = self
            .create_item(corpse, 1)
            .and_then(|corpse| self.lay_body(position, corpse));
        if part > 0 {
            self.drop_belongings(id, corpse, blessings, skull);
            self.lose_knowledge(id, killer, part);
            self.spend_blessings(
                id,
                by_players && skull < Skull::Red && self.realm.has_twist(),
            );
        }
        let after = self.creature(id)?.player()?.experience;
        if after < before {
            let text = format!("You lost {} experience.", before - after);
            self.tell(id, MessageKind::Event, &text);
            self.reward_murder(id, before - after);
        }
        let corpse = corpse?;
        let name = self.named(id)?.name;
        let mut text = format!("You recognize {name}.");
        if let Some(killer) = killer.or(worst).and_then(|who| self.named(who)) {
            text = format!(
                "{text} {} was killed by {}.",
                if is_male { "He" } else { "She" },
                killer.described
            );
        }
        let _ = self.set_attribute(corpse, "description", Some(Attribute::Text(text.into())));
        Some(corpse)
    }

    /// Takes from a dead player this part of what the death costs, in
    /// hundredths.
    fn lose_knowledge(&mut self, id: CreatureId, killer: Option<CreatureId>, part: u32) {
        let loss = self.death_loss(id);
        let bless = killer.map(|killer| self.charms_between(id, killer));
        let bless = bless.map_or(0, |charms| charms.strength(crate::Charm::Bless));
        let kept = 100 - (bless / 100).min(100);
        let realm = self.realm;
        let paid = |loss| crate::combat::share(crate::combat::share(loss, kept), part);
        let Some(player) = self.creature(id).and_then(Creature::player) else {
            return;
        };
        let (loss, least) = (paid(loss), paid(player.loss_with(ALL_BLESSINGS, realm)));
        let learned = player.learned();
        self.unlearn(id, loss);
        self.note_loss(id, &learned, loss, least);
    }

    /// Uses up what protected a dead player. The twist of fate spares the
    /// others.
    fn spend_blessings(&mut self, id: CreatureId, twists: bool) {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        let [twist, common @ ..] = &mut player.blessings;
        if twists && *twist > 0 {
            *twist -= 1;
        } else {
            for amount in common {
                *amount = amount.saturating_sub(1);
            }
        }
        self.emit(GameEvent::BlessingsChanged { id });
    }

    /// Leaves in the corpse what a player does not manage to keep.
    fn drop_belongings(
        &mut self,
        id: CreatureId,
        corpse: Option<ItemHandle>,
        blessings: u8,
        skull: Skull,
    ) {
        let Some(container) = corpse
            .and_then(|corpse| self.item_of(corpse))
            .and_then(crate::Item::contents)
        else {
            return;
        };
        let marked = skull >= Skull::Red;
        let amulet = self.worn_handle(id, NECKLACE).filter(|&item| {
            self.item_of(item)
                .is_some_and(|item| item.type_id == AMULET_OF_LOSS)
        });
        if let Some(amulet) = amulet
            && !marked
        {
            let _ = self.remove_item(amulet, None);
            return;
        }
        let risk = if marked {
            100
        } else {
            BACKPACK_LOSS
                .get(usize::from(blessings))
                .copied()
                .unwrap_or(0)
        };
        for worn in 1..slot::STORE_INBOX {
            let Some(item) = self.worn_handle(id, worn) else {
                continue;
            };
            let risk = if worn == BACKPACK || marked {
                risk
            } else {
                risk / 10
            };
            if self.chance.percent(risk) {
                // A corpse has room for all the slots, whatever its size.
                self.transfer(
                    Place::Body(id, worn),
                    item.number,
                    u16::MAX,
                    Place::Inside(container),
                );
                self.traders.insert(id);
            }
        }
        // Things of a player are nobody's loot in the analysers.
        let own = self.units_inside(container);
        self.note_carried(id, (None, Some(container)), false, &own);
        self.tell_once(GameEvent::LoadChanged { id });
    }

    /// Gives a dead player its life back, for the next time it comes.
    fn revive(&mut self, id: CreatureId) {
        let Some(creature) = self.creatures.get_mut(id).filter(|it| it.health() == 0) else {
            return;
        };
        creature.conditions.clear();
        creature.wounds.clear();
        let black = creature
            .player()
            .is_some_and(|player| player.skull == Skull::Black);
        let (health, mana) = if black { (40, 0) } else { (u32::MAX, u32::MAX) };
        creature.gain_health(health);
        if let Some(player) = creature.player_mut() {
            player.mana = mana.min(player.max_mana);
            player.locked = false;
            player.meddled.clear();
        }
        let temple = self
            .creature(id)
            .and_then(Creature::player)
            .and_then(|player| self.temple(player.town));
        if let Some(player) = self.creatures.get_mut(id).and_then(Creature::player_mut) {
            player.returns_to = temple;
        }
    }
}
