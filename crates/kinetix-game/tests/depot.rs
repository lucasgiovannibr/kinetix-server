// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The depot, the supply stash and the mail: whatever goes in comes out.
#![allow(
    clippy::unwrap_used,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing,
    clippy::panic
)]

use kinetix_core::{
    Attribute, Attributes, Coins, DealEnd, ItemPlace, OfferKey, Position, Spot, StoredItem,
};
use kinetix_data::{
    items::{Extra, ItemType, ItemTypes, Layer, Role, Wear},
    map::BaseMap,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    CoinSale, Creature, CreatureId, CreatureKind, GameEvent, MarketOrder, MoveOrder, Order, Place,
    Player, Refusal, Step, Stow, Trigger, UseOn, UseOrder, World, locker, slot,
};

const GRASS: u16 = 1;
const ROCK: u16 = 2;
const BLADE: u16 = 3;
const BACKPACK: u16 = 10;
const TIBIA_COIN: u16 = 22118;
const COIN: u16 = 3031;
const MAILBOX: u16 = 3501;
const PARCEL: u16 = 3503;
const LETTER: u16 = 3505;
const LABEL: u16 = 3507;
const STORE_INBOX: u16 = 23396;
const BACK: u8 = 3;
/// In the window of the locker.
const CHEST: u8 = 0;
const INBOX: u8 = 1;
const STASH: u8 = 2;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

const LOCKER_AT: (u16, u16) = (5, 4);
const MAILBOX_AT: (u16, u16) = (6, 4);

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
    let furniture = |role| ItemType {
        role,
        blocks: true,
        fixed: true,
        ..ItemType::default()
    };
    let mut types = ItemTypes::default();
    for (id, item) in [
        (
            GRASS,
            ItemType {
                layer: Layer::Ground,
                ground_speed: 150,
                ..ItemType::default()
            },
        ),
        (ROCK, plain),
        (
            BACKPACK,
            ItemType {
                wear: Some(Wear::Slot(BACK)),
                ..holder
            },
        ),
        (
            COIN,
            ItemType {
                extra: Extra::Count,
                ware: COIN,
                ..plain
            },
        ),
        (
            BLADE,
            ItemType {
                extra: Extra::Tier,
                ware: BLADE,
                ..plain
            },
        ),
        (
            TIBIA_COIN,
            ItemType {
                extra: Extra::Count,
                ware: TIBIA_COIN,
                ..plain
            },
        ),
        (locker::LOCKER, furniture(Role::Depot)),
        (locker::STASH, plain),
        (locker::MARKET, plain),
        (locker::CHEST, holder),
        (locker::INBOX, holder),
        (MAILBOX, furniture(Role::Mailbox)),
        (PARCEL, holder),
        (PARCEL + 1, holder),
        (LETTER, plain),
        (LETTER + 1, plain),
        (LABEL, plain),
        (STORE_INBOX, holder),
    ] {
        types.insert(id, item);
    }
    for id in (22797..=22813).chain([31915, 39723, 39724]) {
        types.insert(id, holder);
    }
    let raw = |type_id| RawItem {
        type_id,
        details: None,
    };
    let tiles: Vec<_> = (0..20 * 20)
        .map(|n| {
            let place = (n % 20, n / 20);
            let mut items = vec![raw(GRASS)];
            items.extend((place == LOCKER_AT).then(|| raw(locker::LOCKER)));
            items.extend((place == MAILBOX_AT).then(|| raw(MAILBOX)));
            RawTile {
                position: at(place.0, place.1),
                items,
                // A protection zone.
                flags: u32::from(place.1 < 10),
                ..RawTile::default()
            }
        })
        .collect();
    let map = BaseMap::from_tiles(&tiles, &types).unwrap();
    let mut world = World::new(map, types);
    world.number_items_from(1);
    world.set_time(10_000);
    world
}

fn person(world: &mut World, name: &str, position: Position) -> CreatureId {
    let id = arrive(world, name, position, Vec::new());
    world.give(id, BACKPACK, 1).unwrap();
    id
}

fn arrive(world: &mut World, name: &str, position: Position, items: Vec<StoredItem>) -> CreatureId {
    let mut player = Player::default();
    player.character = u32::try_from(world.players().count()).unwrap() + 1;
    player.account = player.character;
    player.level = 20;
    player.capacity = 1_000_000;
    player.premium_until = u32::MAX;
    let mut creature = Creature::new(name, position, 100);
    creature.kind = CreatureKind::Player(Box::new(player));
    let id = world.add_creature(creature);
    world.equip(id, items);
    id
}

/// Uses something as a server without scripts does.
fn use_it(world: &mut World, id: CreatureId, spot: Spot, type_id: u16, window: u8) {
    world.take_events();
    let later = world.now() + 1000;
    world.set_time(later);
    let order = UseOrder {
        spot,
        stack: 1,
        type_id,
        on: UseOn::Itself { window },
    };
    world.use_item(id, order, later);
    while let Some(trigger) = world.take_trigger() {
        if let Trigger::Use { id, order, .. } = trigger {
            world.use_by_default(id, order);
        }
    }
}

fn refusal(world: &mut World) -> Option<Refusal> {
    world
        .take_events()
        .into_iter()
        .find_map(|event| match event {
            GameEvent::Refused { reason, .. } => Some(reason),
            _ => None,
        })
}

fn place(window: u8, index: u8) -> Spot {
    Spot::Window { window, index }
}

/// Opens the locker in window 0, the chest in 1 and a box in 2.
fn open_box(world: &mut World, id: CreatureId, number: u8) {
    let (x, y) = LOCKER_AT;
    use_it(world, id, Spot::Tile(at(x, y)), locker::LOCKER, 0);
    use_it(world, id, place(0, CHEST), locker::CHEST, 1);
    let shown = world.container(world.window(id, 1).unwrap()).unwrap();
    let kind = shown
        .items()
        .nth(usize::from(number) - 1)
        .unwrap()
        .type_id();
    use_it(world, id, place(1, number - 1), kind, 2);
    assert_eq!(world.window(id, 2), world.depot_box(id, number));
}

fn shift(world: &mut World, id: CreatureId, from: Spot, type_id: u16, count: u8, to: Spot) {
    world.take_events();
    let now = world.now();
    let order = MoveOrder {
        from,
        stack: 1,
        type_id,
        to,
        count,
    };
    world.move_item(id, order, now);
}

#[test]
fn a_box_keeps_things_wherever_it_is_opened() {
    let mut world = world();
    let me = person(&mut world, "Ana", at(5, 5));
    world.give(me, COIN, 30).unwrap();
    use_it(&mut world, me, Spot::Body(BACK), BACKPACK, 5);
    open_box(&mut world, me, 4);
    let weight = world.carried_weight(me);
    shift(&mut world, me, place(5, 0), COIN, 30, place(2, 0));
    assert_eq!(world.count_carried(me, COIN, None), 0);
    assert!(world.carried_weight(me) < weight);
    assert!(world.has_traded(me) || world.depot_count(me) == 1);

    // It is saved in its box, and comes back there.
    let saved = world.belongings(me);
    let coins = saved.iter().find(|item| item.type_id == COIN).unwrap();
    assert_eq!((coins.place, coins.count), (ItemPlace::Kept(4), 30));
    world.remove_creature(me);
    let again = arrive(&mut world, "Ana", at(5, 5), saved.clone());
    assert_eq!(world.belongings(again), saved);

    // Away from the locker nothing can be taken.
    open_box(&mut world, again, 4);
    world.teleport(again, at(5, 12)).unwrap();
    assert_eq!(world.window(again, 2), None);
}

#[test]
fn the_furniture_stays_and_the_inbox_only_gives() {
    let mut world = world();
    let me = person(&mut world, "Ana", at(5, 5));
    world.give(me, ROCK, 1).unwrap();
    use_it(&mut world, me, Spot::Body(BACK), BACKPACK, 5);
    open_box(&mut world, me, 1);
    use_it(&mut world, me, place(0, INBOX), locker::INBOX, 3);
    for (to, reason) in [
        (place(0, 9), Refusal::NoRoom),
        (place(1, 25), Refusal::NoRoom),
        (place(3, 0), Refusal::ContainerFull),
    ] {
        shift(&mut world, me, place(5, 0), ROCK, 1, to);
        assert_eq!(refusal(&mut world), Some(reason));
    }
    for (from, type_id) in [
        (place(0, CHEST), locker::CHEST),
        (place(0, STASH), locker::STASH),
        (place(1, 0), 22797),
    ] {
        shift(&mut world, me, from, type_id, 1, place(5, 0));
        assert!(refusal(&mut world).is_some());
    }
    // A script may put things there, and the player takes them.
    let gift = world.create_item(ROCK, 1).unwrap();
    world.put_in_inbox(me, gift).unwrap();
    shift(&mut world, me, place(3, 0), ROCK, 1, place(5, 0));
    assert_eq!(world.count_carried(me, ROCK, None), 2);
}

#[test]
fn a_box_has_pages_and_the_depot_a_limit() {
    let mut world = world();
    let stored = (0..1_999).map(|n| StoredItem {
        id: 1_000_000 + n,
        place: ItemPlace::Kept(1),
        type_id: ROCK,
        count: 1,
        attributes: None,
    });
    let backpack = StoredItem {
        id: 1,
        place: ItemPlace::Body(BACK),
        type_id: BACKPACK,
        count: 1,
        attributes: None,
    };
    let items = stored.chain([backpack]).collect();
    let me = arrive(&mut world, "Ana", at(5, 5), items);
    let player = world.creature_mut(me).unwrap().player_mut().unwrap();
    player.premium_until = 0;
    world.give(me, ROCK, 2).unwrap();
    use_it(&mut world, me, Spot::Body(BACK), BACKPACK, 5);
    open_box(&mut world, me, 1);

    world.turn_page(me, 2, 33);
    assert_eq!(world.first_shown(me, 2), 0);
    world.turn_page(me, 2, 1_984);
    assert_eq!(world.first_shown(me, 2), 1_984);
    let last = |world: &World| world.belongings(me).iter().any(|it| it.id == 1_001_998);
    // The last one is the fifteenth of its page.
    shift(&mut world, me, place(2, 14), ROCK, 1, Spot::Tile(at(5, 6)));
    assert!(!last(&world));

    shift(&mut world, me, place(5, 0), ROCK, 1, place(2, 0));
    assert_eq!(refusal(&mut world), None);
    shift(&mut world, me, place(5, 0), ROCK, 1, place(2, 0));
    assert_eq!(refusal(&mut world), None);
    assert_eq!(world.depot_count(me), 2_000);
    let more = world.create_item(ROCK, 1).unwrap();
    world.hand_over(me, more).unwrap();
    shift(&mut world, me, place(5, 0), ROCK, 1, place(2, 0));
    assert_eq!(refusal(&mut world), Some(Refusal::DepotFull));
    // Putting things in order is always possible.
    shift(&mut world, me, place(2, 3), ROCK, 1, place(1, 1));
    assert_eq!(refusal(&mut world), None);
    assert_eq!(world.depot_count(me), 2_000);
}

#[test]
fn the_stash_counts_common_things_only() {
    let mut world = world();
    let me = person(&mut world, "Ana", at(5, 5));
    world.give(me, COIN, 250).unwrap();
    world.give(me, ROCK, 1).unwrap();
    use_it(&mut world, me, Spot::Body(BACK), BACKPACK, 5);
    let coins = |world: &World| world.count_carried(me, COIN, None) + world.stashed(me, COIN);

    // Only next to a locker.
    world.teleport(me, at(5, 8)).unwrap();
    let coin = (place(5, 1), 0, COIN);
    assert_eq!(
        world.stow(me, coin, Stow::Units(10)),
        Err(Refusal::NotPossible)
    );
    world.teleport(me, at(5, 5)).unwrap();
    world.stow(me, coin, Stow::Units(10)).unwrap();
    assert_eq!((world.stashed(me, COIN), coins(&world)), (10, 250));
    assert!(world.stow(me, coin, Stow::Units(101)).is_err());
    assert_eq!(
        world.stow(me, (place(5, 0), 0, ROCK), Stow::Units(1)),
        Err(Refusal::CannotStow)
    );
    // One that is not like the others would lose what is special about it.
    let special = world.worn_handle(me, BACK).unwrap();
    let inside = world.item_of(special).unwrap().contents().unwrap();
    let pile = world.inside(inside).nth(1).unwrap();
    world.set_attribute(pile, Attributes::TEXT, Some(Attribute::Text("mine".into())));
    let marked = world.item_of(pile).unwrap().count();
    world
        .stow(me, (Spot::Body(BACK), 0, BACKPACK), Stow::Contents)
        .unwrap();
    assert_eq!(world.count_carried(me, COIN, None), u32::from(marked));
    assert_eq!(coins(&world), 250);

    let kept = world.stashed(me, COIN);
    assert!(world.unstow(me, COIN, kept + 1).is_err());
    world.unstow(me, COIN, kept).unwrap();
    assert_eq!((world.stashed(me, COIN), coins(&world)), (0, 250));
    assert_eq!(world.unstow(me, COIN, 1), Err(Refusal::NotPossible));
}

#[test]
fn what_the_search_gives_back_is_not_put_on() {
    let mut world = world();
    let ana = person(&mut world, "Ana", at(5, 5));
    world.give(ana, BACKPACK, 1).unwrap();
    let inbox = world.inbox(ana).unwrap();
    let blade = world.create_item(BLADE, 1).unwrap();
    world.put_in_inbox(ana, blade).unwrap();
    assert_eq!(world.container(inbox).unwrap().items().len(), 1);
    world.open_search(ana);
    world.search_for(ana, BLADE, 0);
    assert_eq!(world.findings(ana).unwrap().inbox.0, 1);
    world.retrieve(ana, (BLADE, 0), true).unwrap();
    assert_eq!(world.findings(ana).unwrap().inbox.0, 0);
    let worn = |slot| world.worn(ana, slot).is_some_and(|it| it.type_id == BLADE);
    assert!(!(1..=slot::EXTRA).any(worn));
    assert_eq!(world.count_carried(ana, BLADE, None), 1);
}

fn written(world: &mut World, type_id: u16, text: &str) -> kinetix_game::ItemHandle {
    let item = world.create_item(type_id, 1).unwrap();
    world.set_attribute(item, Attributes::TEXT, Some(Attribute::Text(text.into())));
    item
}

#[test]
fn mail_waits_with_the_sender_until_it_is_delivered() {
    let mut world = world();
    let ana = person(&mut world, "Ana", at(6, 5));
    let beto = person(&mut world, "Beto", at(10, 10));
    let mailbox = Spot::Tile(at(MAILBOX_AT.0, MAILBOX_AT.1));
    use_it(&mut world, ana, Spot::Body(BACK), BACKPACK, 5);

    let parcel = world.create_item(PARCEL, 1).unwrap();
    let parcel = world.hand_over(ana, parcel).unwrap();
    // Without a label it is only a box on top of the mailbox.
    let inside = world.item_of(parcel).unwrap().contents().unwrap();
    let label = written(&mut world, LABEL, "  Beto \nThais");
    world.put_inside(inside, label).unwrap();
    world.give(ana, COIN, 5).unwrap();
    shift(&mut world, ana, place(5, 1), PARCEL, 1, mailbox);
    let posted = world.take_mail();
    assert_eq!(posted.len(), 1);
    assert_eq!(&*posted[0].to, "Beto");
    let where_is = |world: &World, id| {
        let saved = world.belongings(id);
        let parcel = saved.into_iter().find(|it| it.type_id == PARCEL + 1);
        parcel.map(|parcel| parcel.place)
    };
    let inbox = Some(ItemPlace::Kept(ItemPlace::INBOX));
    assert_eq!(where_is(&world, ana), inbox);
    world.hand_mail(&posted[0], beto);
    assert_eq!(
        (where_is(&world, ana), where_is(&world, beto)),
        (None, inbox)
    );
    // Twice is the same as once.
    world.hand_mail(&posted[0], beto);
    assert!(world.ship(&posted[0]).is_empty());
    assert!(world.has_traded(ana) && world.has_traded(beto));

    let letter = written(&mut world, LETTER, "Caio");
    world.hand_over(ana, letter).unwrap();
    shift(&mut world, ana, place(5, 0), LETTER, 1, mailbox);
    let posted = world.take_mail();
    world.return_mail(&posted[0]);
    let shipped = world.ship(&posted[0]);
    assert_eq!((shipped.len(), shipped[0].type_id), (1, LETTER + 1));
    assert!(
        world
            .belongings(ana)
            .iter()
            .all(|it| it.type_id != LETTER + 1)
    );

    let blank = world.create_item(LETTER, 1).unwrap();
    world.hand_over(ana, blank).unwrap();
    shift(&mut world, ana, place(5, 0), LETTER, 1, mailbox);
    assert!(world.take_mail().is_empty());
    assert_eq!(world.count_carried(ana, LETTER, None), 1);
    assert!(matches!(world.place_of(parcel), Some(Place::Inside(_))));
}

#[test]
fn what_the_store_gave_stays_with_the_player() {
    let mut world = world();
    let me = person(&mut world, "Ana", at(5, 5));
    let store = world.worn_handle(me, slot::STORE_INBOX).unwrap();
    let inside = world.item_of(store).unwrap().contents().unwrap();
    for number in 0..25 {
        let item = world.create_item(ROCK, 1).unwrap();
        if number > 0 {
            let when = Some(Attribute::Number(number));
            world.set_attribute(item, Attributes::STORE_TIME, when);
        }
        world.put_inside(inside, item).unwrap();
    }
    use_it(&mut world, me, Spot::Body(BACK), BACKPACK, 5);
    let from = Spot::Body(slot::STORE_INBOX);
    use_it(&mut world, me, from, STORE_INBOX, 4);
    open_box(&mut world, me, 1);

    for to in [Spot::Tile(at(5, 6)), Spot::Body(BACK), place(5, 0)] {
        shift(&mut world, me, place(4, 0), ROCK, 1, to);
        assert_eq!(refusal(&mut world), Some(Refusal::CannotMove));
    }
    // To the depot and back.
    shift(&mut world, me, place(4, 0), ROCK, 1, place(2, 0));
    assert_eq!(world.depot_count(me), 1);
    shift(&mut world, me, place(2, 0), ROCK, 1, place(4, 0));
    assert_eq!((refusal(&mut world), world.depot_count(me)), (None, 0));

    // The first one put, the last of all, is not bound.
    world.turn_page(me, 4, 20);
    shift(&mut world, me, place(4, 4), ROCK, 1, place(5, 0));
    assert_eq!(refusal(&mut world), None);
    assert_eq!(world.count_carried(me, ROCK, None), 1);
    shift(&mut world, me, place(5, 0), ROCK, 1, place(4, 0));
    assert_eq!(refusal(&mut world), Some(Refusal::NotPossible));
}

/// Lets a player, at the depot and with gold, deal in the market.
fn dealer(world: &mut World, name: &str, x: u16) -> CreatureId {
    let id = person(world, name, at(x, 5));
    world.set_bank(id, 1000);
    // Whoever arrives next to it has to be noticed.
    world.teleport(id, at(x, 9)).unwrap();
    world.teleport(id, at(x, 5)).unwrap();
    world.enter_market(id).unwrap();
    id
}

fn pass(world: &mut World, time: u64) {
    let until = world.now() + time;
    while let Some(when) = world.next_due_at().filter(|&when| when <= until) {
        world.take_due(when);
    }
    world.set_time(until);
}

/// Units of a type in the inbox.
fn mailed(world: &World, id: CreatureId, type_id: u16) -> u32 {
    let inbox = world.container(world.inbox(id).unwrap()).unwrap();
    let items = inbox.items().filter(|item| item.type_id() == type_id);
    items.map(|item| u32::from(item.look().count)).sum()
}

fn sale(type_id: u16, amount: u16, price: u64) -> MarketOrder {
    MarketOrder {
        sells: true,
        type_id,
        tier: 0,
        amount,
        price,
        anonymous: false,
    }
}

fn first_offer(world: &World, type_id: u16) -> OfferKey {
    world.offers_for(type_id, 0).next().unwrap().key
}

#[test]
fn what_is_sold_leaves_the_depot_and_what_is_paid_arrives() {
    let mut world = world();
    world.set_epoch(2_000_000_000);
    world.open_the_market(Vec::new(), Vec::new());
    let ana = dealer(&mut world, "Ana", 4);
    let bia = dealer(&mut world, "Bia", 6);
    assert!(world.add_stashed(ana, COIN, 150));
    let more = world.create_item(COIN, 100).unwrap();
    world.put_in_inbox(ana, more).unwrap();
    assert_eq!(world.market_goods(ana)[&(COIN, 0)], 250);

    // More than there is: nothing leaves, not even the fee.
    let result = world.make_offer(ana, sale(COIN, 251, 10));
    assert_eq!(result, Err(Refusal::NothingToSell));
    assert_eq!((world.bank(ana), world.stashed(ana, COIN)), (1000, 150));
    // Twice in a moment.
    assert_eq!(
        world.make_offer(ana, sale(COIN, 1, 10)),
        Err(Refusal::Exhausted)
    );
    pass(&mut world, 1000);
    world.make_offer(ana, sale(COIN, 200, 5)).unwrap();
    // 2.5% of a thousand.
    assert_eq!(world.bank(ana), 975);
    assert_eq!(world.market_goods(ana)[&(COIN, 0)], 50);

    let key = first_offer(&world, COIN);
    pass(&mut world, 1000);
    assert_eq!(world.accept_offer(ana, key, 1), Err(Refusal::OwnOffer));
    assert_eq!(world.accept_offer(bia, key, 201), Err(Refusal::OfferGone));
    pass(&mut world, 1000);
    let Step::Done(left) = world.accept_offer(bia, key, 120).unwrap() else {
        panic!("nothing has to be paid outside");
    };
    assert_eq!(left.amount, 80);
    assert_eq!((world.bank(ana), world.bank(bia)), (1575, 400));
    assert_eq!(mailed(&world, bia, COIN), 120);
    pass(&mut world, 1000);
    assert_eq!(
        world.accept_offer(bia, key, 81),
        Err(Refusal::OfferGone),
        "only what is left"
    );
    pass(&mut world, 1000);
    let ended = world.cancel_offer(ana, key).unwrap();
    assert_eq!(ended.amount, 80);
    assert_eq!(world.market_goods(ana)[&(COIN, 0)], 130);
    assert_eq!(world.cancel_offer(bia, key), Err(Refusal::OfferGone));

    let ends = |world: &World, who| {
        let deals = world.deals_of(who).iter();
        deals
            .map(|deal| (deal.end, deal.amount))
            .collect::<Vec<_>>()
    };
    let sold = [(DealEnd::Accepted, 120), (DealEnd::Cancelled, 80)];
    assert_eq!(ends(&world, 1), sold);
    assert_eq!(ends(&world, 2), [(DealEnd::Taken, 120)]);
    let changes = world.take_market_changes();
    assert_eq!(changes.offers, [(key, None)]);
    assert_eq!(changes.deals.len(), 3);
    assert!(!world.has_market_changes());

    // The statistics are made once a day.
    assert!(world.market_days(COIN, 0).is_empty());
    pass(&mut world, 24 * 60 * 60 * 1000);
    let [_, sells] = world.market_days(COIN, 0)[0].sides;
    assert_eq!((sells.deals, sells.highest), (1, 5));
    assert_eq!(world.market_prices().next(), Some(((COIN, 0), 5)));
}

#[test]
fn a_new_offer_meets_those_that_are_there() {
    let mut world = world();
    world.set_epoch(2_000_000_000);
    world.open_the_market(Vec::new(), Vec::new());
    let ana = dealer(&mut world, "Ana", 4);
    let bia = dealer(&mut world, "Bia", 6);
    let wants = |amount, price| MarketOrder {
        sells: false,
        ..sale(COIN, amount, price)
    };
    // Coins that are carried pay for nothing here.
    world.give(ana, COIN, 100).unwrap();
    let result = world.make_offer(ana, wants(1, 990));
    assert_eq!(result, Err(Refusal::NotEnoughMoney));
    for price in [1, 3, 2] {
        pass(&mut world, 1000);
        world.make_offer(ana, wants(10, price)).unwrap();
    }
    assert_eq!(world.bank(ana), 1000 - 60 - 60);

    // The best goes first, for what it pays; the one below stays.
    assert!(world.add_stashed(bia, COIN, 50));
    world.take_events();
    let made = world.make_offer(bia, sale(COIN, 15, 2)).unwrap();
    assert!(matches!(made, Step::Done(offer) if offer.amount == 0));
    assert_eq!(world.bank(bia), 1000 - 20 + 30 + 10);
    assert_eq!(mailed(&world, ana, COIN), 15);
    assert_eq!(world.offers_of(2).count(), 0);
    let told = |event: &GameEvent| matches!(event, GameEvent::Told { text, .. } if text.contains("automatically matched"));
    assert!(world.take_events().iter().any(told));
    let left = |world: &World, who| {
        let offers = world.offers_of(who);
        let mut offers: Vec<_> = offers.map(|it| (it.price, it.amount)).collect();
        offers.sort_unstable();
        offers
    };
    assert_eq!(left(&world, 1), [(1, 10), (2, 5)]);

    // What is left of a new one stands for its own price.
    pass(&mut world, 1000);
    world.make_offer(bia, sale(COIN, 20, 2)).unwrap();
    assert_eq!(left(&world, 1), [(1, 10)]);
    assert_eq!(left(&world, 2), [(2, 15)]);
    assert_eq!(world.bank(bia), 1020 - 20 + 10);

    // Who buys gets back what it did not cost. Own offers are left alone.
    pass(&mut world, 1000);
    world.make_offer(ana, wants(5, 4)).unwrap();
    assert_eq!(world.bank(ana), 880 - 20 - 10);
    assert_eq!(world.bank(bia), 1010 + 10);
    assert_eq!(mailed(&world, ana, COIN), 25);
    pass(&mut world, 1000);
    world.make_offer(ana, sale(COIN, 5, 1)).unwrap();
    assert_eq!(left(&world, 1), [(1, 5), (1, 10)]);

    // All of it is in the history, up to a limit.
    assert_eq!(world.deals_of(2).len(), 4);
    let deal = world.deals_of(2)[0].clone();
    world.open_the_market(Vec::new(), vec![deal; 700]);
    assert_eq!(world.deals_of(2).len(), 600);
}

#[test]
fn coins_meet_who_wants_them() {
    let mut world = world();
    world.set_epoch(2_000_000_000);
    world.open_the_market(Vec::new(), Vec::new());
    let ana = coin_dealer(&mut world, "Ana", 4, 0);
    let bia = coin_dealer(&mut world, "Bia", 6, 100);
    let wanted = MarketOrder {
        sells: false,
        ..sale(TIBIA_COIN, 25, 10)
    };
    world.make_offer(ana, wanted).unwrap();
    world.answer_payment(bia, Some(7));
    let offer = CoinSale::Offer(sale(TIBIA_COIN, 50, 9));
    let left = world.sell_coins(bia, offer).unwrap();
    assert_eq!((left.amount, world.bank(bia)), (25, 1000 - 20 + 250));
    let coins = world.take_market_changes().coins;
    let credits: Vec<_> = coins.iter().map(|it| (it.account, it.credit)).collect();
    assert_eq!(credits, [(2, 0), (1, 25)]);

    // The other way around, the coins wait for the account to be saved.
    pass(&mut world, 1000);
    world.take_asked_saves();
    world.make_offer(ana, wanted).unwrap();
    assert_eq!(world.bank(ana), 1000 - 270 - 20 - 225);
    assert_eq!(world.take_asked_saves(), [ana]);
    let coins = world.take_market_changes().coins;
    let credits: Vec<_> = coins.iter().map(|it| (it.account, it.credit)).collect();
    assert_eq!(credits, [(2, 0), (1, 25)]);
    assert_eq!(world.offers_of(1).count() + world.offers_of(2).count(), 0);
}

#[test]
fn who_is_away_still_buys_and_sells() {
    let mut world = world();
    world.set_epoch(2_000_000_000);
    world.open_the_market(Vec::new(), Vec::new());
    let ana = dealer(&mut world, "Ana", 4);
    let bia = dealer(&mut world, "Bia", 6);
    let blade = world.create_item(BLADE, 1).unwrap();
    world.set_attribute(blade, Attributes::TIER, Some(Attribute::Number(2)));
    world.put_in_inbox(bia, blade).unwrap();
    // One with something written on it is not like the others.
    let signed = world.create_item(BLADE, 1).unwrap();
    let text = Some(Attribute::Text("Bia".into()));
    world.set_attribute(signed, Attributes::TEXT, text);
    world.put_in_inbox(bia, signed).unwrap();
    let goods: Vec<_> = world.market_goods(bia).into_iter().collect();
    assert_eq!(goods, [((BLADE, 2), 1)]);

    let wanted = MarketOrder {
        sells: false,
        tier: 2,
        ..sale(BLADE, 2, 300)
    };
    world.make_offer(ana, wanted).unwrap();
    assert_eq!(world.bank(ana), 380);
    let key = world.offers_for(BLADE, 2).next().unwrap().key;
    world.remove_creature(ana);
    pass(&mut world, 1000);
    assert_eq!(world.accept_offer(bia, key, 2), Err(Refusal::NothingToSell));
    pass(&mut world, 1000);
    world.accept_offer(bia, key, 1).unwrap();
    assert_eq!(world.bank(bia), 1300);
    let payments = world.take_payments();
    let sent = &payments[0].items[0];
    assert_eq!((payments[0].character, sent.type_id), (1, BLADE));
    assert_eq!(sent.place, ItemPlace::Kept(ItemPlace::INBOX));
    let tier = sent.attributes.as_ref().unwrap().number(Attributes::TIER);
    assert_eq!(tier, Some(2));

    // A month later the rest of the gold comes back.
    let month = 30 * 24 * 60 * 60 * 1000;
    pass(&mut world, month - 60_000);
    assert_eq!(world.offers_of(1).count(), 1);
    pass(&mut world, 120_000);
    assert_eq!(world.offers_of(1).count(), 0);
    let payments = world.take_payments();
    assert_eq!((payments[0].character, payments[0].gold), (1, 300));
    assert_eq!(world.deals_of(1).last().unwrap().end, DealEnd::Expired);
}

#[test]
fn the_market_is_only_at_the_depot() {
    let mut world = world();
    world.open_the_market(Vec::new(), Vec::new());
    let me = dealer(&mut world, "Ana", 4);
    assert!(world.is_in_market(me));
    world.take_events();
    world.teleport(me, at(4, 9)).unwrap();
    let left = |event: &GameEvent| matches!(event, GameEvent::MarketLeft { .. });
    assert!(world.take_events().iter().any(left));
    assert!(!world.is_in_market(me));
    assert_eq!(world.enter_market(me), Err(Refusal::NotPossible));
    assert!(world.add_stashed(me, COIN, 5));
    let result = world.make_offer(me, sale(COIN, 5, 1));
    assert_eq!(result, Err(Refusal::NotPossible));
}

/// A player of an account of its own, with 1000 gold, no premium and as many
/// transferable coins.
fn coin_dealer(world: &mut World, name: &str, x: u16, coins: u32) -> CreatureId {
    let id = dealer(world, name, x);
    world
        .creature_mut(id)
        .unwrap()
        .player_mut()
        .unwrap()
        .premium_until = 0;
    world.set_coins(
        id,
        Coins {
            transferable: coins,
            ..Coins::default()
        },
    );
    id
}

/// What the account is asked to pay for in the market.
fn charged(world: &mut World) -> (CreatureId, u16, CoinSale) {
    let mut orders = world.take_orders();
    orders.retain(|(_, order)| *order != Order::Look);
    match &*orders {
        [(id, Order::Sell { coins, sale })] => (*id, *coins, *sale),
        other => panic!("{other:?}"),
    }
}

#[test]
fn coins_are_sold_from_an_offer_little_by_little() {
    let mut world = world();
    world.set_epoch(2_000_000_000);
    world.open_the_market(Vec::new(), Vec::new());
    let ana = coin_dealer(&mut world, "Ana", 4, 200);
    let bia = coin_dealer(&mut world, "Bia", 6, 0);
    assert!(world.take_orders().contains(&(ana, Order::Look)));
    let shown = GameEvent::MarketShown { id: ana };
    let events = world.take_events();
    let times = events.iter().filter(|event| **event == shown).count();
    assert_eq!(times, 2, "again once the coins are known");
    assert_eq!(world.market_goods(ana)[&(TIBIA_COIN, 0)], 200);
    // Only in packs.
    let result = world.make_offer(ana, sale(TIBIA_COIN, 30, 10));
    assert_eq!(result, Err(Refusal::NotPossible));
    pass(&mut world, 1000);

    // Nothing happens until the account paid, not even the fee.
    let asked = world.make_offer(ana, sale(TIBIA_COIN, 100, 4));
    assert_eq!(asked, Ok(Step::Paying));
    assert_eq!((world.bank(ana), world.offers_of(1).count()), (1000, 0));
    let (id, coins, order) = charged(&mut world);
    assert_eq!((id, coins), (ana, 100));
    pass(&mut world, 1000);
    let again = world.make_offer(ana, sale(TIBIA_COIN, 100, 4));
    assert_eq!(again, Err(Refusal::Exhausted), "one at a time");
    world.answer_payment(ana, Some(7));
    let offer = world.sell_coins(ana, order).unwrap();
    assert_eq!((offer.amount, world.bank(ana)), (100, 980));
    assert_eq!(world.take_unkept(ana), None, "they are in the offer now");
    let player = world.creature_mut(ana).unwrap().player_mut().unwrap();
    assert_eq!(player.take_delivered(), [7]);
    assert!(world.take_market_changes().coins.is_empty());

    pass(&mut world, 1000);
    let split = world.accept_offer(bia, offer.key, 30);
    assert_eq!(split, Err(Refusal::NotPossible));
    pass(&mut world, 1000);
    world.take_asked_saves();
    world.accept_offer(bia, offer.key, 25).unwrap();
    assert_eq!((world.bank(ana), world.bank(bia)), (1080, 900));
    assert_eq!(world.take_asked_saves(), [bia]);
    assert_eq!(mailed(&world, bia, TIBIA_COIN), 0, "they are no items");
    let coins = world.take_market_changes().coins;
    let [sold, bought] = &*coins else {
        panic!("{coins:?}");
    };
    // They left the account of who sold them before.
    assert_eq!((sold.account, sold.credit), (1, 0));
    let trade = sold.trade.as_ref().unwrap();
    assert_eq!((trade.coins, trade.price), (-25, 4));
    assert_eq!(trade.offer, Some((offer.key, 75)));
    assert_eq!((bought.account, bought.credit), (2, 25));
    let trade = bought.trade.as_ref().unwrap();
    assert_eq!((trade.coins, trade.offer), (25, None));

    // The rest comes back, once, without a word in the history.
    world.cancel_offer(ana, offer.key).unwrap();
    assert_eq!(mailed(&world, ana, TIBIA_COIN), 0);
    let coins = world.take_market_changes().coins;
    assert_eq!(coins.len(), 1);
    assert_eq!((coins[0].account, coins[0].credit), (1, 75));
    assert_eq!(coins[0].trade, None);
    assert!(!world.has_market_changes());
}

#[test]
fn coins_go_to_who_wants_them_even_away() {
    let mut world = world();
    world.set_epoch(2_000_000_000);
    world.open_the_market(Vec::new(), Vec::new());
    let ana = coin_dealer(&mut world, "Ana", 4, 0);
    let bia = coin_dealer(&mut world, "Bia", 6, 100);
    let wanted = MarketOrder {
        sells: false,
        ..sale(TIBIA_COIN, 50, 10)
    };
    // Gold is of the world: nothing has to be asked.
    let made = world.make_offer(ana, wanted).unwrap();
    let Step::Done(offer) = made else {
        panic!("{made:?}");
    };
    assert_eq!(world.bank(ana), 480);
    world.remove_creature(ana);

    let asked = world.accept_offer(bia, offer.key, 50);
    assert_eq!(asked, Ok(Step::Paying));
    assert_eq!(world.bank(bia), 1000);
    let (_, coins, order) = charged(&mut world);
    assert_eq!(coins, 50);
    world.answer_payment(bia, Some(8));
    let left = world.sell_coins(bia, order).unwrap();
    assert_eq!((left.amount, world.bank(bia)), (0, 1500));
    let coins = world.take_market_changes().coins;
    let credits: Vec<_> = coins.iter().map(|it| (it.account, it.credit)).collect();
    assert_eq!(credits, [(2, 0), (1, 50)]);
    let of = |index: usize| coins[index].trade.as_ref().unwrap();
    assert_eq!((of(0).coins, of(0).offer), (-50, None));
    assert_eq!(of(1).coins, 50);
    assert!(world.take_payments().is_empty(), "no items on the way");

    // It ended while the account paid: nothing changes, and they go back.
    world.answer_payment(bia, Some(9));
    let late = world.sell_coins(bia, order);
    assert_eq!(late, Err(Refusal::OfferGone));
    assert_eq!((world.bank(bia), world.take_unkept(bia)), (1500, Some(9)));
    assert!(world.take_market_changes().is_empty());

    // Time is over for coins on sale: they are of the account again.
    let mut order = sale(TIBIA_COIN, 25, 1);
    order.anonymous = true;
    world.answer_payment(bia, Some(10));
    world.sell_coins(bia, CoinSale::Offer(order)).unwrap();
    world.take_market_changes();
    pass(&mut world, 31 * 24 * 60 * 60 * 1000);
    let coins = world.take_market_changes().coins;
    assert_eq!((coins.len(), coins[0].credit), (1, 25));
    assert_eq!(coins[0].trade, None);
}
