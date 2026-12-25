// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Money, shops and conversations: nothing may be lost or made.
#![allow(clippy::unwrap_used, clippy::field_reassign_with_default)]

use kinetix_core::{Position, Spot};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, Deal, GameEvent, Good, MessageKind, NpcKind, Player,
    Refusal, Trigger, UseOn, UseOrder, World,
};

const GRASS: u16 = 1;
const ROPE: u16 = 3;
const BACKPACK: u16 = 10;
const ARROW: u16 = 12;
const TOKEN: u16 = 13;
const VIAL: u16 = 14;
const AMULET: u16 = 15;
const GOLD: u16 = 3031;
const PLATINUM: u16 = 3035;
const CRYSTAL: u16 = 3043;
const BAG: u16 = 21411;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn world() -> World {
    let plain = ItemType {
        takeable: true,
        weight: 100,
        ..ItemType::default()
    };
    let holder = ItemType {
        extra: Extra::Container,
        capacity: 20,
        ..plain
    };
    let pile = ItemType {
        extra: Extra::Count,
        weight: 10,
        ..plain
    };
    let mut types = ItemTypes::default();
    let ground = ItemType {
        layer: Layer::Ground,
        ground_speed: 150,
        ..ItemType::default()
    };
    for (id, item) in [
        (GRASS, ground),
        (ROPE, plain),
        (
            BACKPACK,
            ItemType {
                wear: Some(Wear::Slot(3)),
                ..holder
            },
        ),
        (BAG, holder),
        (ARROW, pile),
        (TOKEN, pile),
        (GOLD, pile),
        (PLATINUM, pile),
        (CRYSTAL, pile),
    ] {
        types.insert(id, item);
    }
    let vial = ItemType {
        extra: Extra::Fluid,
        ..plain
    };
    types.insert(VIAL, vial);
    let amulet = ItemType {
        extra: Extra::Charges,
        ..plain
    };
    types.insert(AMULET, amulet);
    let charges = r#"<items><item id="15" name="amulet">
        <attribute key="charges" value="200"/></item></items>"#;
    types.apply_xml(charges.as_bytes()).unwrap();
    let tiles: Vec<_> = (0..20 * 20)
        .map(|n| RawTile {
            position: at(n % 20, n / 20),
            items: vec![RawItem {
                type_id: GRASS,
                details: None,
            }],
            ..RawTile::default()
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1);
    world.set_time(10_000);
    world
}

fn good(type_id: u16, price: u32, offer: u32) -> Good {
    Good {
        type_id,
        amount: 0,
        name: "".into(),
        price,
        offer,
        needs: None,
    }
}

fn customer(world: &mut World, name: &str, position: Position) -> CreatureId {
    let mut player = Player::default();
    player.level = 20;
    player.capacity = 1_000_000;
    let mut creature = Creature::new(name, position, 100);
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

/// An NPC with an open shop, and who buys from it.
fn shop(currency: u16) -> (World, CreatureId, CreatureId) {
    let mut world = world();
    world.define_npc(NpcKind {
        name: "Al".into(),
        currency,
        goods: [good(ROPE, 50, 8), good(ARROW, 3, 0), good(BACKPACK, 20, 5)].into(),
        ..NpcKind::default()
    });
    let npc = world.create_npc("Al", at(5, 5)).unwrap();
    let me = customer(&mut world, "Ana", at(5, 7));
    world.give(me, BACKPACK, 1).unwrap();
    assert!(world.open_shop(npc, me, None));
    (world, npc, me)
}

fn deal(type_id: u16, count: u16) -> Deal {
    Deal {
        type_id,
        amount: 0,
        count,
        option: false,
        in_bags: false,
    }
}

/// Buys as a server without scripts does.
fn buy(world: &mut World, me: CreatureId, deal: Deal) -> Result<(), Refusal> {
    let later = world.now() + 1000;
    world.set_time(later);
    world.buy(me, deal)?;
    while let Some(trigger) = world.take_trigger() {
        if let Trigger::Buying { id, deal, .. } = trigger {
            world.deliver(id, deal)?;
        }
    }
    Ok(())
}

fn sell(world: &mut World, me: CreatureId, deal: Deal) -> Result<(), Refusal> {
    let later = world.now() + 1000;
    world.set_time(later);
    world.sell(me, deal)
}

#[test]
fn paying_gives_the_right_change_and_reaches_the_bank() {
    let mut world = world();
    let me = customer(&mut world, "Ana", at(1, 1));
    world.give(me, BACKPACK, 1).unwrap();
    world.give(me, CRYSTAL, 1).unwrap();
    world.pay(me, 1, false).unwrap();
    assert_eq!(world.wealth(me), 9_999);
    assert_eq!(world.count_carried(me, CRYSTAL, None), 0);
    world.set_bank(me, 500);
    assert_eq!(world.pay(me, 10_500, true), Err(Refusal::NotEnoughMoney));
    assert_eq!(world.wealth(me), 10_499);
    world.pay(me, 10_400, true).unwrap();
    assert_eq!((world.purse(me), world.bank(me)), (0, 99));
}

#[test]
fn the_bank_neither_makes_nor_loses_money() {
    let mut world = world();
    let me = customer(&mut world, "Ana", at(1, 1));
    let other = customer(&mut world, "Bia", at(2, 1));
    world.give(me, BACKPACK, 1).unwrap();
    world.give(me, CRYSTAL, 2).unwrap();
    assert!(world.deposit(me, 20_001).is_err());
    world.deposit(me, 12_345).unwrap();
    assert_eq!((world.purse(me), world.bank(me)), (7_655, 12_345));
    assert!(world.withdraw(me, 12_346).is_err());
    world.withdraw(me, 345).unwrap();
    assert_eq!((world.purse(me), world.bank(me)), (8_000, 12_000));
    assert!(
        world.transfer_money(me, other, 1).is_err(),
        "only who has a vocation gets gold"
    );
    let bia = world.creature_mut(other).unwrap().player_mut().unwrap();
    bia.vocation = 4;
    assert!(world.transfer_money(me, other, 12_001).is_err());
    assert!(world.transfer_money(me, me, 10).is_err());
    world.transfer_money(me, other, 12_000).unwrap();
    assert_eq!((world.bank(me), world.bank(other)), (0, 12_000));
    world.set_bank(other, u64::MAX);
    world.set_bank(me, 5);
    assert!(world.transfer_money(me, other, 5).is_err());
    assert_eq!(world.bank(me), 5);
}

#[test]
fn a_purchase_is_whole_or_nothing() {
    let (mut world, _, me) = shop(GOLD);
    world.give(me, PLATINUM, 2).unwrap();
    assert_eq!(
        buy(&mut world, me, deal(ROPE, 5)),
        Err(Refusal::NotEnoughMoney)
    );
    assert_eq!(world.purse(me), 200);
    buy(&mut world, me, deal(ROPE, 3)).unwrap();
    assert_eq!(world.count_carried(me, ROPE, None), 3);
    assert_eq!(world.wealth(me), 50);
    // More than fits: nobody pays for what is not delivered.
    world.set_bank(me, 100_000);
    assert!(buy(&mut world, me, deal(ROPE, 60)).is_err());
    assert_eq!(world.wealth(me), 100_050);
    assert_eq!(world.count_carried(me, ROPE, None), 3);
    // Not on sale, none at all, and out of reach.
    assert!(buy(&mut world, me, deal(GRASS, 1)).is_err());
    assert!(buy(&mut world, me, deal(ROPE, 0)).is_err());
    world.teleport(me, at(15, 15)).unwrap();
    assert!(buy(&mut world, me, deal(ROPE, 1)).is_err());
    assert_eq!(world.wealth(me), 100_050);
}

#[test]
fn goods_come_in_bags_that_are_paid_for() {
    let (mut world, _, me) = shop(GOLD);
    world.set_bank(me, 10_000);
    let in_bags = Deal {
        in_bags: true,
        ..deal(ROPE, 25)
    };
    buy(&mut world, me, in_bags).unwrap();
    assert_eq!(world.count_carried(me, ROPE, None), 25);
    // Two of the twenty places of the backpack hold a bag.
    assert_eq!(world.free_places(me), 18 + 15);
    assert_eq!(world.wealth(me), 10_000 - 25 * 50 - 2 * 20);
}

#[test]
fn selling_pays_only_for_what_was_taken() {
    let (mut world, _, me) = shop(GOLD);
    world.give_all(me, &[(ROPE, 1), (ROPE, 1)]).unwrap();
    sell(&mut world, me, deal(ROPE, 90)).unwrap();
    assert_eq!(world.wealth(me), 16);
    assert_eq!(
        sell(&mut world, me, deal(ROPE, 1)),
        Err(Refusal::NothingToSell)
    );
    // The backpack holds the gold: it is not for sale.
    assert_eq!(
        sell(&mut world, me, deal(BACKPACK, 1)),
        Err(Refusal::NothingToSell)
    );
    assert_eq!(world.wealth(me), 16);
}

#[test]
fn only_what_is_for_sale_can_be_looked_at_in_a_shop() {
    let (mut world, _, me) = shop(0);
    let mut look = |type_id| {
        world.take_events();
        world.look_at_type(me, type_id);
        let told = world.take_events().into_iter();
        let mut told = told.filter_map(|event| match event {
            GameEvent::Told {
                kind: MessageKind::Look,
                text,
                ..
            } => Some(text),
            _ => None,
        });
        told.next()
    };
    assert!(look(ROPE).unwrap().starts_with("You see "));
    assert_eq!(look(TOKEN), None);
}

#[test]
fn other_currencies_are_paid_with_themselves() {
    let (mut world, _, me) = shop(TOKEN);
    world.set_bank(me, 1_000_000);
    assert!(buy(&mut world, me, deal(ROPE, 1)).is_err());
    world.give(me, TOKEN, 60).unwrap();
    buy(&mut world, me, deal(ROPE, 1)).unwrap();
    assert_eq!(world.count_carried(me, TOKEN, None), 10);
    assert_eq!(world.wealth(me), 1_000_000);
    sell(&mut world, me, deal(ROPE, 1)).unwrap();
    assert_eq!(world.count_carried(me, TOKEN, None), 18);
}

#[test]
fn no_shop_pays_more_than_it_asks() {
    let (mut world, npc, me) = shop(GOLD);
    assert!(world.open_shop(npc, me, Some(vec![good(ROPE, 10, 500)])));
    world.set_bank(me, 10);
    buy(&mut world, me, deal(ROPE, 1)).unwrap();
    sell(&mut world, me, deal(ROPE, 1)).unwrap();
    assert_eq!(world.wealth(me), 10);
}

#[test]
fn a_conversation_ends_with_the_distance() {
    let (mut world, npc, me) = shop(GOLD);
    assert!(world.begin_talk(npc, me, 3));
    assert_eq!(world.topic(npc, me), Some(3));
    world.take_events();
    world.teleport(me, at(15, 15)).unwrap();
    let mut parted = false;
    while let Some(trigger) = world.take_trigger() {
        if let Trigger::Parted { id, by } = trigger {
            assert_eq!((id, by), (npc, me));
            world.end_talk(id, by);
            parted = true;
        }
    }
    assert!(parted);
    assert_eq!(world.topic(npc, me), None);
    assert!(world.shop_of(me).is_none());
    assert!(!world.open_shop(npc, me, None));
}

/// What each has of ropes and tokens.
fn has(world: &World, id: CreatureId) -> (u32, u32) {
    (
        world.count_carried(id, ROPE, None),
        world.count_carried(id, TOKEN, None),
    )
}

/// Two players who show each other a rope and 50 tokens.
fn traders() -> (World, CreatureId, CreatureId) {
    let mut world = world();
    let one = customer(&mut world, "Ana", at(5, 5));
    let two = customer(&mut world, "Bia", at(6, 5));
    for id in [one, two] {
        world.give(id, BACKPACK, 1).unwrap();
        // The backpack opens, so that what is in it can be pointed at.
        let order = UseOrder {
            spot: Spot::Body(3),
            stack: 0,
            type_id: BACKPACK,
            on: UseOn::Itself { window: 0 },
        };
        world.use_by_default(id, order);
    }
    world.give(one, ROPE, 1).unwrap();
    world.give(two, TOKEN, 50).unwrap();
    (world, one, two)
}

fn first(type_id: u16) -> (Spot, u8, u16) {
    let spot = Spot::Window {
        window: 0,
        index: 0,
    };
    (spot, 0, type_id)
}

#[test]
fn both_get_what_they_saw_or_nothing_happens() {
    let (mut world, one, two) = traders();
    let now = world.now();
    world.offer_trade(one, first(ROPE), two, now);
    // Nobody agrees to something it did not see.
    world.accept_trade(one);
    world.accept_trade(two);
    world.offer_trade(two, first(TOKEN), one, now);
    assert_eq!(world.bartered(one).len(), 1);
    world.accept_trade(one);
    world.accept_trade(one);
    assert_eq!((has(&world, one), has(&world, two)), ((1, 0), (0, 50)));
    world.accept_trade(two);
    assert_eq!((has(&world, one), has(&world, two)), ((0, 50), (1, 0)));
    assert!(world.barters_with(one).is_none());
    world.accept_trade(one);
    world.accept_trade(two);
    assert_eq!((has(&world, one), has(&world, two)), ((0, 50), (1, 0)));
}

#[test]
fn a_changed_offer_ends_the_trade() {
    let (mut world, one, two) = traders();
    let now = world.now();
    world.offer_trade(one, first(ROPE), two, now);
    world.offer_trade(two, first(TOKEN), one, now);
    world.accept_trade(one);
    // Some of the tokens are spent before the last answer.
    world.take_carried(two, TOKEN, 1, None).unwrap();
    world.accept_trade(two);
    assert!(world.barters_with(one).is_none());
    assert_eq!((has(&world, one), has(&world, two)), ((1, 0), (0, 49)));

    // Nor can what is inside a bag change.
    world.offer_trade(one, (Spot::Body(3), 0, BACKPACK), two, now);
    world.offer_trade(two, first(TOKEN), one, now);
    world.accept_trade(two);
    world.take_carried(one, ROPE, 1, None).unwrap();
    world.accept_trade(one);
    assert_eq!((has(&world, one), has(&world, two)), ((0, 0), (0, 49)));
}

#[test]
fn nothing_is_offered_twice_and_leaving_ends_it() {
    let (mut world, one, two) = traders();
    let third = customer(&mut world, "Eva", at(5, 6));
    let now = world.now();
    world.offer_trade(one, first(ROPE), two, now);
    world.offer_trade(one, first(ROPE), third, now);
    world.offer_trade(third, first(ROPE), one, now);
    assert!(world.barters_with(third).is_none());
    assert_eq!(world.barters_with(one), Some(two));
    world.offer_trade(one, first(ROPE), one, now);
    world.remove_creature(two);
    assert!(world.barters_with(one).is_none());
    assert_eq!(has(&world, one), (1, 0));
}

#[test]
fn who_cannot_carry_it_leaves_both_as_they_were() {
    let (mut world, one, two) = traders();
    let now = world.now();
    // The first gives its only bag away and has nowhere to put tokens and
    // ropes that come loose; the second is at its limit.
    world.give(one, ROPE, 5).unwrap();
    let weight = u32::try_from(world.carried_weight(two)).unwrap();
    world.set_capacity(two, weight);
    world.offer_trade(one, (Spot::Body(3), 0, BACKPACK), two, now);
    world.offer_trade(two, first(TOKEN), one, now);
    let before = (world.belongings(one), world.belongings(two));
    world.accept_trade(one);
    world.accept_trade(two);
    assert!(world.barters_with(one).is_none());
    assert_eq!((world.belongings(one), world.belongings(two)), before);
}

/// Counts of the items of a type that a player has.
fn counts(world: &World, id: CreatureId, type_id: u16) -> Vec<u16> {
    let all = world.belongings(id).into_iter();
    let all = all.filter(|item| item.type_id == type_id);
    all.map(|item| item.count).collect()
}

#[test]
fn an_empty_vial_and_every_charge_change_hands() {
    let (mut world, one, two) = traders();
    let now = world.now();
    let vial = world.create_item(VIAL, 0).unwrap();
    world.hand_over(one, vial).unwrap();
    world.offer_trade(one, first(VIAL), two, now);
    world.offer_trade(two, first(TOKEN), one, now);
    world.accept_trade(one);
    world.accept_trade(two);
    assert_eq!(counts(&world, one, VIAL), [0_u16; 0]);
    assert_eq!(counts(&world, two, VIAL), [0]);

    world.give(two, AMULET, 1).unwrap();
    assert_eq!(counts(&world, two, AMULET), [200]);
    let now = now + 5_000;
    world.set_time(now);
    world.offer_trade(two, first(AMULET), one, now);
    world.offer_trade(one, first(TOKEN), two, now);
    world.accept_trade(one);
    world.accept_trade(two);
    assert_eq!(counts(&world, two, AMULET), [0_u16; 0]);
    assert_eq!(counts(&world, one, AMULET), [200]);
}

#[test]
fn the_change_of_a_purchase_does_not_push_it_to_the_floor() {
    let (mut world, _, me) = shop(GOLD);
    world.give(me, PLATINUM, 2).unwrap();
    for _ in 0..18 {
        world.give(me, ROPE, 1).unwrap();
    }
    world.equip(me, Vec::new());
    buy(&mut world, me, deal(ROPE, 1)).unwrap();
    assert_eq!(counts(&world, me, ROPE).len(), 19);
    assert_eq!(world.stack(at(5, 7)).unwrap().count(), 1);
}
