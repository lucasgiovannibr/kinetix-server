// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players read when they look at something.

#![allow(
    clippy::unwrap_used,
    clippy::field_reassign_with_default,
    clippy::indexing_slicing
)]

use kinetix_core::{Attribute, Attributes, Element, Position, Spot};
use kinetix_data::{
    gear::{Arm, FightSkill, Gear},
    items::{Extra, ItemType, ItemTypes, Layer, Role},
    map::BaseMap,
    notes::Notes,
    otbm::{RawItem, RawTile},
};
use kinetix_game::{
    Creature, CreatureId, CreatureKind, GameEvent, Page, Player, Refusal, RuneNeeds, UseOn,
    UseOrder, World,
};

const FILE: &str = r#"<items>
<item id="10" article="a" name="fire sword">
  <attribute key="weaponType" value="sword"/><attribute key="attack" value="24"/>
  <attribute key="elementfire" value="11"/><attribute key="defense" value="20"/>
  <attribute key="extradef" value="1"/><attribute key="weight" value="2300"/>
  <attribute key="script" value="moveevent;weapon"><attribute key="level" value="30"/>
  <attribute key="vocation" value="Knight;true, Elite Knight"/></attribute>
</item>
<item id="11" article="a" name="gold coin" plural="gold coins"><attribute key="weight" value="10"/></item>
<item id="12" article="a" name="sudden death rune">
  <attribute key="type" value="rune"/><attribute key="runespellname" value="adori gran mort"/>
</item>
<item id="13" article="a" name="time ring">
  <attribute key="showduration" value="1"/><attribute key="speed" value="30"/>
  <attribute key="weight" value="90"/><attribute key="description" value="It hums."/>
</item>
<item id="14" article="a" name="vial"/>
<item id="15" article="a" name="sign"><attribute key="allowdistread" value="1"/></item>
<item id="17" article="a" name="letter"><attribute key="writeable" value="1"/>
  <attribute key="maxTextLen" value="12"/></item>
<item id="18" article="a" name="label"><attribute key="writeable" value="1"/>
  <attribute key="maxTextLen" value="80"/><attribute key="writeOnceItemId" value="19"/></item>
<item id="19" article="a" name="written label"><attribute key="readable" value="1"/></item>
<item id="16" name="amulet of loss" article="an"><attribute key="showcharges" value="1"/>
  <attribute key="charges" value="5"/><attribute key="absorbpercentdeath" value="-10"/>
  <attribute key="showattributes" value="1"/></item>
<item id="20" article="a" name="carpet"/><item id="21" article="a" name="statue"/>
<item id="22" article="a" name="shadow"/>
</items>"#;

fn at(x: u16, y: u16) -> Position {
    Position::new(100 + x, 100 + y, 7)
}

fn world() -> World {
    let mut types = ItemTypes::default();
    let thing = ItemType {
        takeable: true,
        ..ItemType::default()
    };
    let ground = ItemType {
        layer: Layer::Ground,
        ..ItemType::default()
    };
    types.insert(1, ground);
    for (id, extra) in [
        (10, Extra::Tier),
        (11, Extra::Count),
        (12, Extra::Count),
        (13, Extra::Duration),
        (14, Extra::Fluid),
        (15, Extra::Nothing),
        (16, Extra::Charges),
        (17, Extra::Nothing),
        (18, Extra::Nothing),
        (19, Extra::Nothing),
    ] {
        types.insert(id, ItemType { extra, ..thing });
    }
    types.insert(
        10,
        ItemType {
            extra: Extra::Tier,
            classification: 4,
            ..thing
        },
    );
    for (id, layer) in [
        (20, Layer::Border),
        (21, Layer::Bottom),
        (22, Layer::Bottom),
    ] {
        let kind = ItemType {
            layer,
            overlooked: id == 22,
            ..ItemType::default()
        };
        types.insert(id, kind);
    }
    types.apply_xml(FILE.as_bytes()).unwrap();
    let tiles = (0..20 * 20).map(|n| RawTile {
        position: at(n % 20, n / 20),
        items: if n == 0 { &[1, 20, 21, 22][..] } else { &[1] }
            .iter()
            .map(|&type_id| RawItem {
                type_id,
                details: None,
            })
            .collect(),
        ..RawTile::default()
    });
    let map = BaseMap::from_tiles(&tiles.collect::<Vec<_>>(), &types).unwrap();
    let mut world = World::new(map, types);
    world.set_time(10_000);
    world
}

fn person(world: &mut World, name: &str, x: u16) -> CreatureId {
    let mut player = Player::default();
    player.level = 20;
    player.vocation = 8;
    player.capacity = 1_000_000;
    player.is_male = true;
    let mut creature = Creature::new(name, at(x, 5), 100);
    creature.kind = CreatureKind::Player(Box::new(player));
    world.add_creature(creature)
}

/// What a player reads about something put beside it, or far away.
fn seen(type_id: u16, count: u16, attributes: &[(&'static str, Attribute)], steps: u16) -> String {
    let mut world = world();
    let needs = RuneNeeds {
        level: 45,
        magic_level: 15,
        who: "sorcerers and druids".into(),
    };
    world.note_rune(12, needs);
    let id = person(&mut world, "Ana", 5);
    let item = world.create_item(type_id, count).unwrap();
    for (name, value) in attributes {
        world.set_attribute(item, name, Some(value.clone()));
    }
    let place = at(5 + steps, 5);
    world.lay_down(place, item).unwrap();
    world.take_events();
    world.look(id, Spot::Tile(place), 1, type_id);
    told(&mut world)
}

fn told(world: &mut World) -> String {
    let events = world.take_events().into_iter();
    let mut texts = events.filter_map(|event| match event {
        GameEvent::Told { text, .. } => Some(text.to_string()),
        GameEvent::Refused { reason, .. } => Some(reason.to_string()),
        _ => None,
    });
    texts.next().unwrap()
}

#[test]
fn items_tell_what_they_do() {
    assert_eq!(
        seen(10, 1, &[(Attributes::TIER, Attribute::Number(2))], 1),
        "You see a fire sword (Atk:24 physical + 11 fire, Def:20 +1).\n\
         It can only be wielded properly by knights of level 30 or higher.\n\
         Classification: 4 Tier: 2 (1.05% Onslaught).\n\
         It weighs 23.00 oz."
    );
    assert_eq!(
        seen(11, 30, &[], 1),
        "You see 30 gold coins.\nThey weigh 3.00 oz."
    );
    assert_eq!(seen(11, 1, &[], 5), "You see a gold coin.");
    assert_eq!(
        seen(12, 2, &[], 1),
        "You see 2 sudden death runes (\"adori gran mort\"). They can only be used by \
         sorcerers and druids with level 45 and magic level 15 or higher."
    );
    assert_eq!(
        seen(16, 4, &[], 2),
        "You see an amulet of loss (protection death -10%) that has 4 charges left."
    );
}

#[test]
fn what_is_inside_or_written_is_told() {
    let left = [(Attributes::DURATION, Attribute::Number(3_720_000))];
    assert_eq!(
        seen(13, 1, &left, 1),
        "You see a time ring (speed +30) that will expire in 1 hour and 2 minutes.\n\
         It weighs 0.90 oz.\nIt hums."
    );
    assert_eq!(
        seen(13, 1, &[], 3),
        "You see a time ring (speed +30) that is brand-new."
    );
    assert_eq!(seen(14, 11, &[], 2), "You see a vial of lifefluid.");
    assert_eq!(seen(14, 0, &[], 2), "You see a vial. It is empty.");
    let text = [(Attributes::TEXT, Attribute::Text("Go away".into()))];
    assert_eq!(seen(15, 1, &text, 2), "You see a sign.\nYou read: Go away");
    assert_eq!(
        seen(15, 1, &text, 6),
        "You see a sign.\nYou are too far away to read it."
    );
}

#[test]
fn what_stands_on_a_carpet_is_seen_before_it() {
    let mut world = world();
    let ana = person(&mut world, "Ana", 5);
    // Clients point at the floor, or at its border, below fixed things.
    for (stack, pointed) in [(0, 1), (1, 20), (2, 21)] {
        world.look(ana, Spot::Tile(at(0, 0)), stack, pointed);
        assert_eq!(told(&mut world), "You see a statue.");
    }
    world.look(ana, Spot::Tile(at(0, 0)), 3, 22);
    assert_eq!(told(&mut world), "You see a shadow.");
}

#[test]
fn people_tell_who_they_are() {
    let mut world = world();
    let ana = person(&mut world, "Ana", 5);
    let bia = person(&mut world, "Bia", 6);
    let far = person(&mut world, "Caio", 18);
    world.invite(ana, bia);
    world.join_party(bia, ana);
    world.take_events();
    world.look(ana, Spot::Tile(at(6, 5)), 1, 99);
    assert_eq!(
        told(&mut world),
        "You see Bia (Level 20). He is an elite knight. \
         He is in a party with 2 members and 0 pending invitations."
    );
    world.look_at_creature(ana, ana);
    assert_eq!(
        told(&mut world),
        "You see yourself. You are an elite knight. \
         Your party has 2 members and 0 pending invitations."
    );
    // Nobody looks at what is not on the screen.
    world.look_at_creature(ana, far);
    assert_eq!(told(&mut world), Refusal::NotPossible.to_string());
}

#[test]
fn the_market_lists_the_same_details() {
    let mut types = ItemTypes::default();
    let kind = ItemType {
        takeable: true,
        weight: 5,
        role: Role::None,
        ..ItemType::default()
    };
    types.insert(1, kind);
    let mut gear = Gear {
        arm: Arm::Melee(FightSkill::Axe),
        attack: 10,
        defense: 5,
        ..Gear::default()
    };
    gear.resistances.set(Element::Fire, 3);
    types.set_gear(1, gear);
    let notes = Notes {
        description: "Sharp.".into(),
        cleave: 3,
        ..Notes::default()
    };
    types.set_notes(1, notes);
    let world = World::new(BaseMap::from_tiles(&[], &types).unwrap(), types);
    let sheet = world.sheet(1, 0);
    assert_eq!((&*sheet.attack, &*sheet.defense), ("10", "5"));
    assert_eq!((&*sheet.protection, &*sheet.cleave), ("fire +3%", "+3%"));
    assert_eq!((&*sheet.description, &*sheet.arm), ("Sharp", "axe"));
    assert_eq!((&*sheet.weight, &*sheet.charges), ("0.05 oz", ""));
}

/// What a player is shown when it uses something on the floor.
fn opened(world: &mut World, id: CreatureId, place: Position, type_id: u16) -> Page {
    let order = UseOrder {
        spot: Spot::Tile(place),
        stack: 1,
        type_id,
        on: UseOn::Itself { window: 0 },
    };
    world.take_events();
    world.use_by_default(id, order);
    let mut events = world.take_events().into_iter();
    let page = events.find_map(|event| match event {
        GameEvent::PageShown { page, .. } => Some(*page),
        _ => None,
    });
    page.unwrap()
}

#[test]
fn letters_are_written_and_read() {
    let mut world = world();
    world.set_epoch(1_798_113_909);
    let [ana, bob] = [("Ana", 5), ("Bob", 7)].map(|(name, x)| person(&mut world, name, x));
    let place = at(6, 5);
    let letter = world.create_item(17, 1).unwrap();
    world.lay_down(place, letter).unwrap();

    let page = opened(&mut world, ana, place, 17);
    assert_eq!((page.limit, &*page.text, &*page.date), (12, "", ""));
    let wrong = world.write_page(ana, page.number + 1, "hi");
    assert_eq!(wrong, Err(Refusal::NotPossible));
    world.write_page(ana, page.number, "ol\u{e1}, Bob").unwrap();
    // Each page shown is written once.
    assert!(world.write_page(ana, page.number, "again").is_err());

    let page = opened(&mut world, bob, place, 17);
    assert_eq!((&*page.text, &*page.writer), ("ol\u{e1}, Bob", "Ana"));
    assert!(page.date.starts_with("2026-12-24"), "{}", page.date);
    assert!(world.write_page(bob, page.number, "thirteen long").is_err());

    // Whoever walked away does not write any more.
    let page = opened(&mut world, bob, place, 17);
    world.teleport(bob, at(12, 12)).unwrap();
    let far = world.write_page(bob, page.number, "far");
    assert_eq!(far, Err(Refusal::TooFarAway));

    let page = opened(&mut world, ana, place, 17);
    world.write_page(ana, page.number, "").unwrap();
    let page = opened(&mut world, ana, place, 17);
    assert_eq!((&*page.text, &*page.writer, &*page.date), ("", "", ""));
}

#[test]
fn some_things_are_written_only_once() {
    let mut world = world();
    let ana = person(&mut world, "Ana", 5);
    let place = at(6, 5);
    let label = world.create_item(18, 1).unwrap();
    world.lay_down(place, label).unwrap();
    let page = opened(&mut world, ana, place, 18);
    world.write_page(ana, page.number, "Bob\nThais").unwrap();
    let page = opened(&mut world, ana, place, 19);
    assert_eq!((page.limit, &*page.text), (9, "Bob\nThais"));
    assert!(world.write_page(ana, page.number, "other").is_err());
}

#[test]
fn who_does_nothing_is_warned_and_leaves() {
    let mut world = world();
    let [ana, bob] = [("Ana", 5), ("Bob", 7)].map(|(name, x)| person(&mut world, name, x));
    let mut warned = 0;
    for minute in 1..=17_u64 {
        world.set_time(10_000 + minute * 60_000);
        world.note_activity(bob);
        while world.take_due(10_000 + minute * 60_000) {}
        let events = world.take_events();
        warned += events
            .iter()
            .filter(|event| matches!(event, GameEvent::Told { text, .. } if text.contains("no variation")))
            .count();
    }
    assert_eq!(warned, 1);
    assert_eq!(world.take_leavers(), [ana]);
}

#[test]
fn parts_of_the_map_are_replaced() {
    let mut world = world();
    let ana = person(&mut world, "Ana", 5);
    let (place, other) = (at(5, 5), at(6, 5));
    let sword = world.create_item(10, 1).unwrap();
    world.lay_down(place, sword).unwrap();
    let tile = |position, types: &[u16]| RawTile {
        position,
        items: types
            .iter()
            .map(|&type_id| RawItem {
                type_id,
                details: None,
            })
            .collect(),
        ..RawTile::default()
    };
    let flood = [tile(place, &[1, 15]), tile(other, &[1, 14])];
    let types = world.item_types().clone();
    let patch = BaseMap::from_tiles(&flood, &types).unwrap();
    assert_eq!(patch.tiles().count(), 2);
    assert!(patch.tiles().any(|(position, _)| position == other));
    world.take_events();
    assert_eq!(world.lay_map(&patch), 2);
    let seen = |world: &World, position| {
        let stack = world.stack(position).unwrap();
        stack.map(|item| item.type_id()).collect::<Vec<_>>()
    };
    assert_eq!(seen(&world, place), [1, 15]);
    assert!(world.item_of(sword).is_none(), "what was there is gone");
    assert_eq!(world.creature(ana).unwrap().position(), place);
    let replaced = |event: &GameEvent| matches!(event, GameEvent::GroundReplaced { .. });
    assert_eq!(
        world.take_events().iter().filter(|it| replaced(it)).count(),
        2
    );

    // Going back to what the map has takes no memory.
    let dry = [tile(place, &[1]), tile(other, &[1])];
    let dry = BaseMap::from_tiles(&dry, &types).unwrap();
    world.lay_map(&dry);
    assert_eq!(seen(&world, place), [1]);
}
