// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The bosstiary, as its windows show it.

use kinetix_game::{
    BOOSTED_BOSS_BONUS, BOOSTED_BOSS_KILLS, BossRank, Creature, CreatureId, SECOND_PLACE, World,
    boss_bonus, points_for_bonus,
};
use kinetix_protocol::{
    self as protocol, BossPoints, BossView, BosstiaryAction, ChosenBoss, PlaceView,
};

use super::{Game, session::Session};

impl Game {
    pub fn act_on_bosstiary(&mut self, id: CreatureId, action: BosstiaryAction) {
        let mut world = self.world.borrow_mut();
        if let BosstiaryAction::Choose { place, race } = action {
            // The client counts places from one.
            let race = u16::try_from(race).unwrap_or(u16::MAX);
            let place = place.checked_sub(1).unwrap_or(u8::MAX);
            if let Err(reason) = world.place_boss(id, place, race) {
                world.refuse(id, reason);
            }
        }
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            const RANKS: [BossRank; 3] = [BossRank::Bane, BossRank::Archfoe, BossRank::Nemesis];
            let (kills, points) = (RANKS.map(BossRank::steps), RANKS.map(BossRank::points));
            session.write(|writer| protocol::bosstiary_rules(writer, kills, points));
            match action {
                BosstiaryAction::Open => write_bosses(session, &world, id),
                _ => write_places(session, &world, id),
            }
        }
    }
}

fn write_bosses(session: &mut Session, world: &World, id: CreatureId) {
    let Some(hunts) = world.hunts(id) else { return };
    let views = world.bosses().map(|boss| {
        let tally = hunts.tallies.get(&boss.race).copied().unwrap_or_default();
        BossView {
            race: boss.race,
            rank: boss.rank as u8,
            kills: tally.kills,
            tracked: tally.tracked,
        }
    });
    let views: Vec<_> = views.collect();
    session.write(|writer| protocol::bosstiary(writer, &views));
}

fn write_places(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let today = world.boosted().boss;
    let price = world.boss_removal_price(id);
    let boss = |race: u16| {
        let rank = world.boss(race)?.boss?.rank;
        Some(ChosenBoss {
            race,
            rank: rank as u8,
            kills: player.hunts.kills(race),
            loot_bonus: world.boss_place_bonus(id, race),
            kill_bonus: 0,
            removal_price: if race == today { 0 } else { price },
            inactive: race == today,
        })
    };
    let chosen = player.boss_places.chosen;
    let known = world.bosses().filter(|boss| {
        boss.race != today && !chosen.contains(&boss.race) && world.boss_stage(id, boss.race) > 0
    });
    let known: Vec<_> = known.map(|boss| (boss.race, boss.rank as u8)).collect();
    let points = world.boss_points(id);
    let [one, two] = chosen.map(boss);
    let of_the_day = boss(today).map(|view| ChosenBoss {
        loot_bonus: BOOSTED_BOSS_BONUS,
        kill_bonus: u8::try_from(BOOSTED_BOSS_KILLS).unwrap_or(1),
        removal_price: 0,
        inactive: false,
        ..view
    });
    let places = [
        match one.is_some() || !known.is_empty() {
            true => PlaceView::Open(one),
            false => PlaceView::Closed(0),
        },
        match points >= SECOND_PLACE {
            true => PlaceView::Open(two),
            false => PlaceView::Closed(SECOND_PLACE),
        },
        PlaceView::Open(of_the_day),
    ];
    let bonus = boss_bonus(points);
    let points = BossPoints {
        points,
        needed: points_for_bonus(bonus.saturating_add(1)),
        bonus,
    };
    session.write(|writer| protocol::boss_places(writer, points, places, &known));
    super::trade::write_money(session, world, id);
}
