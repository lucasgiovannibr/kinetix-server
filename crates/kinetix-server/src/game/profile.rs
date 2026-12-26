// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Pages about a character in the Cyclopedia.

use kinetix_core::Element;
use kinetix_data::proficiency::{Augment, Gain, Use};
use kinetix_game::{
    Amounts, Badge, Belongings, ClosenessRequest, Creature, CreatureId, DRESSES, Job, Offer,
    TITLES, TierPower, Vocation, World, flat_bonus, level_for_experience, level_progress, slot,
};
use kinetix_protocol::{
    self as protocol, AchievementView, CLIENT_MAGIC, CLIENT_SKILLS, CloseView, Closeness,
    DefencePage, GeneralPage, LookView, MasteryPage, MiscPage, NoProfile, OffencePage, ProfilePage,
    ProfileRequest, StorePage, TitleView, WornView,
};

use super::{Game, inspect, session::Session, social, status, view};

/// How many blessings there are besides the first one, which is not counted.
const BLESSINGS: u8 = 7;
/// Entries a page of a list has.
const ENTRIES: std::ops::RangeInclusive<u16> = 5..=30;

impl Game {
    pub(super) fn choose_title(&mut self, id: CreatureId, number: u8) {
        self.trade(id, |world| world.show_title(id, number));
        let titles = ProfileRequest {
            character: 0,
            page: ProfilePage::Titles,
            part: (0, 0),
        };
        self.show_profile(id, titles);
    }

    pub(super) fn show_profile(&mut self, id: CreatureId, request: ProfileRequest) {
        let mut world = self.world.borrow_mut();
        let Some((number, character)) = world
            .creature(id)
            .and_then(|own| Some((own.number(), own.player()?.character)))
        else {
            return;
        };
        let mut clients = self.clients.get();
        let Some(session) = clients.by_player.get_mut(&id) else {
            return;
        };
        let page = request.page;
        if ![0, number, character].contains(&request.character) {
            return write_other(session, &world, id, request);
        }
        match page {
            ProfilePage::Base => write_base(session, &world, id, true),
            ProfilePage::General => write_general(session, &world, id),
            ProfilePage::Deaths => write_deaths(session, &world, id, request.part),
            ProfilePage::Victims => write_victims(session, &world, id, request.part),
            ProfilePage::Achievements => write_achievements(session, &world, id),
            ProfilePage::Belongings => write_belongings(session, &world, id),
            ProfilePage::Looks => write_looks(session, &world, id),
            ProfilePage::Store => write_store(session, &world, id),
            ProfilePage::Inspection => write_inspection(session, &world, id),
            ProfilePage::Badges => {
                let own = world.creature(id).and_then(Creature::player);
                let badges = own.map(kinetix_game::Player::badges).unwrap_or_default();
                write_badges(session, &world, id, &badges);
            }
            ProfilePage::Titles => write_titles(session, &mut world, id),
            ProfilePage::Offence => write_offence(session, &world, id),
            ProfilePage::Defence => write_defence(session, &world, id),
            ProfilePage::Misc => write_misc(session, &world, id),
            // The window of the wheel shows itself inside this page.
            ProfilePage::Wheel => {
                drop(clients);
                drop(world);
                self.open_wheel(id, number);
            }
        }
    }
}

fn small(value: impl TryInto<u16>) -> u16 {
    value.try_into().unwrap_or(u16::MAX)
}

/// "Master Sorcerer", from "master sorcerer".
pub fn title_case(text: &str) -> String {
    let words = text.split(' ').map(|word| match word {
        "of" => word.to_owned(),
        _ => {
            let mut letters = word.chars();
            let first = letters.next().map(|first| first.to_ascii_uppercase());
            first.into_iter().chain(letters).collect()
        }
    });
    words.collect::<Vec<_>>().join(" ")
}

/// A page about a character of somebody else, if it may be seen.
fn write_other(session: &mut Session, world: &World, viewer: CreatureId, request: ProfileRequest) {
    let page = request.page;
    let shown = session.shown.get(&request.character);
    let openness = shown.map(|shown| shown.openness).unwrap_or_default();
    let refusal = match page {
        // Only its owner has these.
        ProfilePage::Store | ProfilePage::Titles | ProfilePage::Wheel => {
            Some(NoProfile::NotAllowed)
        }
        _ if !openness.characters => Some(NoProfile::NotAllowed),
        ProfilePage::Inspection if !openness.inspection => Some(NoProfile::MayNotInspect),
        _ => None,
    };
    if let Some(reason) = refusal {
        return session.write(|writer| protocol::no_profile(writer, page, reason));
    }
    if page == ProfilePage::Badges && !openness.account {
        return session.write(protocol::no_profile_badges);
    }
    let Some(id) = social::seen(world, viewer, request.character) else {
        // Of who is not in the world only the first page is known.
        let member = shown.filter(|_| page == ProfilePage::Base);
        let member = member.map(|shown| {
            let member = &shown.member;
            let vocation = title_case(Vocation::name_of(member.vocation));
            let level = small(level_for_experience(member.experience));
            (member.name.clone(), vocation, level, social::outfit(member))
        });
        return session.write(|writer| match &member {
            Some((name, vocation, level, outfit)) => {
                protocol::profile_base(writer, (name, vocation, ""), *level, *outfit, false);
            }
            None => protocol::no_profile(writer, page, NoProfile::NoData),
        });
    };
    match page {
        ProfilePage::Base => write_base(session, world, id, false),
        ProfilePage::General => write_general(session, world, id),
        ProfilePage::Deaths => write_deaths(session, world, id, request.part),
        ProfilePage::Victims => write_victims(session, world, id, request.part),
        ProfilePage::Achievements => write_achievements(session, world, id),
        ProfilePage::Belongings => write_belongings(session, world, id),
        ProfilePage::Looks => write_looks(session, world, id),
        ProfilePage::Inspection => write_inspection(session, world, id),
        ProfilePage::Badges => write_badges(session, world, id, &world.shown_badges(id)),
        ProfilePage::Offence => write_offence(session, world, id),
        ProfilePage::Defence => write_defence(session, world, id),
        ProfilePage::Misc => write_misc(session, world, id),
        ProfilePage::Store | ProfilePage::Titles | ProfilePage::Wheel => {}
    }
}

fn write_badges(session: &mut Session, world: &World, id: CreatureId, badges: &[&Badge]) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let badges: Vec<_> = badges.iter().map(|it| (it.id, it.name)).collect();
    let (premium, title) = (world.is_premium(id), player.standing.title());
    session.write(|writer| protocol::profile_badges(writer, premium, title, &badges));
}

pub fn write_base(session: &mut Session, world: &World, id: CreatureId, is_own: bool) {
    let Some(creature) = world.creature(id) else {
        return;
    };
    let Some(player) = creature.player() else {
        return;
    };
    let vocation = title_case(Vocation::name_of(player.vocation));
    let title = world.title_of(id);
    let title = title.map_or("", |title| title.name_for(player.is_male));
    let names = (&*creature.name, vocation.as_str(), title);
    session.write(|writer| {
        protocol::profile_base(writer, names, small(player.level), creature.outfit, is_own);
    });
}

fn write_general(session: &mut Session, world: &World, id: CreatureId) {
    let Some(creature) = world.creature(id) else {
        return;
    };
    let Some(player) = creature.player() else {
        return;
    };
    let food = world.food_left(id);
    let (experience_rate, stamina_rate) = world.experience_rates(id);
    let (magic, skills) = status::levels_of(world, id, player);
    let element_magic = Element::ALL.into_iter().filter_map(|element| {
        let more = world.magic_level_of(id, element);
        let more = i32::from(more) - i32::from(world.magic_level(id));
        let more = i16::try_from(more).ok().filter(|&more| more > 0)?;
        Some((status::client_element(element), more))
    });
    let page = GeneralPage {
        experience: player.experience,
        level: small(player.level),
        level_progress: level_progress(player.level, player.experience),
        experience_rate,
        stamina_rate,
        boosts: status::boosts_of(player, experience_rate, world.head_start(id)),
        health: (creature.health(), creature.max_health()),
        mana: (player.mana, player.max_mana),
        soul: player.soul,
        stamina_minutes: player.stamina_minutes,
        food_seconds: small(food),
        training_minutes: player.offline_training_minutes,
        speed: (creature.pace(), creature.speed),
        capacity: (
            world.whole_capacity(id),
            player.capacity,
            world.free_capacity(id),
        ),
        magic,
        skills,
        element_magic: element_magic.collect(),
    };
    session.write(|writer| protocol::profile_general(writer, &page));
}

/// The part of a list, the latest first, that a page shows, and the number
/// of the page and of all of them.
fn paged<T>(list: &[T], (entries, page): (u16, u16)) -> (impl Iterator<Item = &T>, (u16, u16)) {
    let entries = usize::from(entries.clamp(*ENTRIES.start(), *ENTRIES.end()));
    let pages = small(list.len().div_ceil(entries));
    let page = page.clamp(1, pages.max(1));
    let skipped = usize::from(page - 1) * entries;
    let shown = list.iter().rev().skip(skipped).take(entries);
    (shown, (page, pages))
}

fn unix32(at: u64) -> u32 {
    u32::try_from(at).unwrap_or(u32::MAX)
}

fn write_deaths(session: &mut Session, world: &World, id: CreatureId, part: (u16, u16)) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let (shown, pages) = paged(&player.chronicle.falls, part);
    let deaths = shown.map(|fall| {
        let by = match &*fall.by {
            "" => String::new(),
            by => format!(" by {by}"),
        };
        (
            unix32(fall.at),
            format!("Died at level {}{by}.", fall.level),
        )
    });
    let deaths: Vec<_> = deaths.collect();
    session.write(|writer| protocol::profile_deaths(writer, pages, &deaths));
}

fn write_victims(session: &mut Session, world: &World, id: CreatureId, part: (u16, u16)) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let (shown, pages) = paged(&player.chronicle.victims, part);
    let victims = shown.map(|it| (unix32(it.at), format!("Killed {}.", it.name), it.fair));
    let victims: Vec<_> = victims.collect();
    session.write(|writer| protocol::profile_victims(writer, pages, &victims));
}

fn write_achievements(session: &mut Session, world: &World, id: CreatureId) {
    let own = world.achievements_of(id);
    let views = own.iter().map(|&(achievement, at)| AchievementView {
        id: achievement.id,
        at,
        secret: achievement.secret.then_some((
            &*achievement.name,
            &*achievement.description,
            achievement.grade,
        )),
    });
    let views: Vec<_> = views.collect();
    let secrets = small(views.iter().filter(|view| view.secret.is_some()).count());
    let points = world.achievement_points(id);
    session.write(|writer| protocol::profile_achievements(writer, points, secrets, &views));
}

fn write_belongings(session: &mut Session, world: &World, id: CreatureId) {
    let types = world.item_types();
    let views = |amounts: Amounts| {
        let amounts = amounts.into_iter();
        let views = amounts.map(|(type_id, tier, amount)| {
            let tiered = types
                .get(type_id)
                .is_some_and(|kind| kind.classification > 0);
            (type_id, tiered.then_some(tier), amount)
        });
        views.collect::<Vec<_>>()
    };
    let Belongings {
        carried,
        store,
        stash,
        depot,
        inbox,
    } = world.riches(id);
    let lists = [carried, store, stash, depot, inbox].map(views);
    let [carried, store, stash, depot, inbox] = &lists;
    session.write(|writer| {
        protocol::profile_belongings(writer, [carried, store, stash, depot, inbox]);
    });
}

fn write_looks(session: &mut Session, world: &World, id: CreatureId) {
    let Some(creature) = world.creature(id) else {
        return;
    };
    let Some(player) = creature.player() else {
        return;
    };
    let outfits = world.outfits_of(id).into_iter();
    let outfits =
        outfits
            .filter(|(_, _, offer)| *offer == Offer::Owned)
            .map(|(outfit, addons, _)| LookView {
                number: outfit.look,
                name: &outfit.name,
                addons,
                from_store: outfit.in_store,
                is_worn: outfit.look == creature.outfit.look,
            });
    let mounts = world.mounts_of(id).into_iter();
    let mounts = mounts
        .filter(|(_, offer)| *offer == Offer::Owned)
        .map(|(mount, _)| LookView {
            number: mount.look,
            name: &mount.name,
            addons: 0,
            from_store: mount.in_store,
            is_worn: mount.number == player.closet.mount,
        });
    let familiars = world.familiars_of(id).into_iter();
    let familiars = familiars.map(|familiar| LookView {
        number: familiar.look,
        name: &familiar.name,
        addons: 0,
        from_store: false,
        is_worn: familiar.look == player.closet.familiar,
    });
    let (outfits, mounts): (Vec<_>, Vec<_>) = (outfits.collect(), mounts.collect());
    let familiars: Vec<_> = familiars.collect();
    let (colors, mount_colors) = (creature.outfit.colors, player.closet.mount_colors);
    session.write(|writer| {
        protocol::profile_looks(writer, &outfits, colors, &mounts, mount_colors, &familiars);
    });
}

fn write_store(session: &mut Session, world: &World, id: CreatureId) {
    const NAMES: [&str; 8] = [
        "Twist Of Fate",
        "Wisdom Of Solitude",
        "Spark Of The Phoenix",
        "Fire Of The Suns",
        "Spiritual Shielding",
        "Embrace Of Tibia",
        "Blood Of The Mountain",
        "Heart Of The Mountain",
    ];
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    let small = |amount| u8::try_from(amount).unwrap_or(u8::MAX);
    let page = StorePage {
        blessings: NAMES.into_iter().zip(player.blessings).collect(),
        prey_places: player.preys.bought.into_iter().map(u8::from).sum(),
        charm_expansion: player.hunts.expansion,
        hirelings: small(world.hirelings(id).len()),
        jobs: (0..)
            .zip(Job::ALL)
            .filter_map(|(number, job)| player.has_job(job).then_some(number))
            .collect(),
        dresses: DRESSES
            .iter()
            .map(|dress| (dress.name, small(player.dresses(dress) as usize)))
            .filter(|(_, amount)| *amount > 0)
            .collect(),
    };
    session.write(|writer| protocol::profile_store(writer, &page));
}

/// What is seen of a player by who looks at it closely, itself included.
fn close_view(world: &World, id: CreatureId) -> Option<CloseView<'_>> {
    let creature = world.creature(id)?;
    let player = creature.player()?;
    let types = world.item_types();
    let worn = (1..=slot::EXTRA).filter_map(|place| {
        let look = world.worn(id, place)?;
        Some(WornView {
            slot: place,
            name: types.name(look.type_id),
            item: view::item_view(look, types),
            imbuements: world.worn_icons(id, place),
            about: inspect::about(world, look),
        })
    });
    let worn: Vec<_> = worn.collect();
    let mut about = Vec::new();
    if let Some(title) = world.title_of(id) {
        let name = title.name_for(player.is_male).to_owned();
        about.push(("Character Title", name));
    }
    about.push(("Level", player.level.to_string()));
    let vocation = title_case(Vocation::name_of(player.vocation));
    about.push(("Vocation", vocation));
    for (name, prey) in ["Active Prey 1", "Active Prey 2", "Active Prey 3"]
        .into_iter()
        .zip(&player.preys.slots)
    {
        let kind = world.beast(prey.race).filter(|_| prey.is_active());
        if let (Some(kind), Some((bonus, stars))) = (kind, prey.bonus) {
            let (hours, minutes) = (prey.seconds / 3600, prey.seconds / 60 % 60);
            let text = format!(
                "{} (Improved {bonus:?} +{}%, remaining {hours}:{minutes:02}h)",
                kind.name,
                bonus.percent(stars),
            );
            about.push((name, text));
        }
    }
    let outfits = world.outfits_of(id);
    let outfit = outfits
        .iter()
        .find(|(outfit, _, _)| outfit.look == creature.outfit.look);
    let outfit = outfit.map_or("unknown", |(outfit, _, _)| &*outfit.name);
    about.push(("Outfit", outfit.to_owned()));
    Some(CloseView {
        name: &creature.name,
        outfit: creature.outfit,
        worn,
        about,
    })
}

fn write_inspection(session: &mut Session, world: &World, id: CreatureId) {
    if let Some(view) = close_view(world, id) {
        session.write(|writer| protocol::profile_inspection(writer, &view));
    }
}

impl Game {
    pub(super) fn act_on_closeness(&mut self, id: CreatureId, asked: Closeness) {
        let (number, request) = match asked {
            Closeness::Everyone(open) => return self.world.borrow_mut().open_to_all(id, open),
            Closeness::Allow(number) => (number, Some(ClosenessRequest::Allow)),
            Closeness::Ask(number) => (number, Some(ClosenessRequest::Ask)),
            Closeness::Revoke(number) => (number, Some(ClosenessRequest::Revoke)),
            Closeness::Look(number) => (number, None),
        };
        let mut world = self.world.borrow_mut();
        let Some(other) = world.numbered(number) else {
            return;
        };
        if let Some(request) = request {
            return world.draw_near(id, other, request);
        }
        let allowed = world.inspect(id, other);
        if let Err(reason) = allowed {
            world.refuse(id, reason);
        }
        if let Some(session) = self.clients.get().by_player.get_mut(&id) {
            match close_view(&world, other).filter(|_| allowed.is_ok()) {
                Some(view) => {
                    session.write(|writer| protocol::player_inspection(writer, number, &view));
                }
                None => super::podium::write_closeness(session, &world, id, other),
            }
        }
    }
}

pub fn write_titles(session: &mut Session, world: &mut World, id: CreatureId) {
    let is_male = world.creature(id).and_then(Creature::player);
    let is_male = is_male.is_some_and(|player| player.is_male);
    let owned = world.titles_of(id);
    let shown = world.title_of(id).map_or(0, |title| title.id);
    let views = owned.iter().map(|&(title, owned)| TitleView {
        id: title.id,
        name: title.name_for(is_male),
        description: title.description,
        permanent: title.permanent,
        owned,
    });
    let views: Vec<_> = views.collect();
    debug_assert_eq!(views.len(), TITLES.len());
    session.write(|writer| protocol::profile_titles(writer, shown, &views));
}

/// What a tier gives by itself and what amplification adds to it.
/// What the calendar adds to it.
fn tier_favor(world: &World, id: CreatureId, power: TierPower) -> i32 {
    i32::try_from(world.tier_favor(id, power)).unwrap_or(0)
}

fn tier_parts(world: &World, id: CreatureId, power: TierPower) -> (i32, i32) {
    let (own, whole) = world.tier_chance(id, power);
    let part = |chance| i32::try_from(chance).unwrap_or(0);
    (part(own), part(whole - own))
}

fn write_offence(session: &mut Session, world: &World, id: CreatureId) {
    let Some(player) = world.creature(id).and_then(Creature::player) else {
        return;
    };
    // The client has no place of its own for what weapons teach.
    let [base, gear, imbued, wheel, _] = world.edge_sources(id);
    let whole = world.edge(id);
    let facts = world.weapon_facts(id);
    let (element, part) = facts.element.unwrap_or_default();
    let converted = i32::from(part) * 10_000 / i32::from(facts.attack.max(1));
    let parts = |of: fn(kinetix_data::gear::Edge) -> u16| {
        let part = |edge| i32::from(of(edge));
        (
            part(whole),
            part(base),
            part(gear),
            part(imbued),
            part(wheel),
        )
    };
    let chance = parts(|edge| edge.critical_chance);
    let damage = parts(|edge| edge.critical_damage);
    let life = parts(|edge| edge.life_leech);
    let mana = parts(|edge| edge.mana_leech);
    let skill = facts.kind as usize;
    let onslaught = tier_parts(world, id, TierPower::Onslaught);
    let calendar = tier_favor(world, id, TierPower::Onslaught);
    let page = OffencePage {
        critical_chance: [chance.0, chance.1, chance.2, chance.3, chance.4, 0, 0],
        critical_damage: [damage.0, damage.1, damage.2, damage.3, damage.4, 0],
        life_leech: [life.0, life.2, life.3, life.4, 0],
        mana_leech: [mana.0, mana.2, mana.3, mana.4, 0],
        flat_bonus: small(flat_bonus(player.level)),
        damage: small(world.weapon_damage(id)),
        attack: facts.attack,
        skill: (
            CLIENT_SKILLS.get(skill).copied().unwrap_or(CLIENT_MAGIC),
            i16::try_from(facts.skill).unwrap_or(i16::MAX),
        ),
        element: status::client_element(Element::Physical),
        converted: (converted, status::client_element(element)),
        onslaught: [
            onslaught.0 + onslaught.1 + calendar,
            onslaught.0,
            onslaught.1,
            0,
            calendar,
        ],
        perfect_shot: std::array::from_fn(|far| {
            small(world.perfect_shot_at(id, u8::try_from(far + 1).unwrap_or(0)))
        }),
        mastery: mastery_page(world, id),
        ..OffencePage::default()
    };
    session.write(|writer| protocol::profile_offence(writer, &page));
}

/// What the perks of the weapon held give.
fn mastery_page(world: &World, id: CreatureId) -> MasteryPage {
    let signed = |amount: u32| i32::try_from(amount).unwrap_or(i32::MAX);
    let of = |gain| signed(world.perk(id, gain));
    let mut page = MasteryPage {
        powerful_foes: of(Gain::PowerfulFoes),
        critical_chance: (of(Gain::RuneCriticalChance), of(Gain::AttackCriticalChance)),
        critical_damage: (of(Gain::RuneCriticalDamage), of(Gain::AttackCriticalDamage)),
        gains: [
            Gain::LifeOnHit,
            Gain::ManaOnHit,
            Gain::LifeOnKill,
            Gain::ManaOnKill,
        ]
        .map(|gain| small(world.perk(id, gain))),
        skill_parts: [Use::Attack, Use::Spell, Use::Healing].map(|of| {
            let parts = world.skill_parts(id, of).map(|(skill, part, more)| {
                let skill = skill.and_then(|skill| CLIENT_SKILLS.get(skill));
                // How much it is has no fraction.
                let more = signed(more).saturating_mul(10_000);
                (*skill.unwrap_or(&CLIENT_MAGIC), signed(part), more)
            });
            parts.collect()
        }),
        strikes: [Gain::AlphaStrike, Gain::OmegaStrike, Gain::ArmorPenetration].map(of),
        ..MasteryPage::default()
    };
    // The same thing may come from more than one perk.
    let mut told = Vec::new();
    for perk in world.perks(id) {
        if told.contains(&perk.gain) {
            continue;
        }
        told.push(perk.gain);
        let of_element = |element| (status::client_element(element), of(perk.gain));
        match perk.gain {
            Gain::Beasts(group) => {
                let mut beasts = world.beasts();
                if let Some((beast, _)) = beasts.find(|(beast, _)| beast.group == group) {
                    page.beasts.push((beast.class.to_string(), of(perk.gain)));
                }
            }
            Gain::ElementCriticalChance(element) => {
                page.element_critical_chance.push(of_element(element));
            }
            Gain::ElementCriticalDamage(element) => {
                page.element_critical_damage.push(of_element(element));
            }
            Gain::Pierce(element) => page.pierced.push(of_element(element)),
            _ => {}
        }
    }
    page
}

/// Spells that the perks of the weapon held make better.
fn mastery_augments(world: &World, id: CreatureId) -> Vec<(u16, u8, i32)> {
    let mut all = Vec::new();
    for perk in world.perks(id) {
        let Gain::Spell(spell, augment) = perk.gain else {
            continue;
        };
        let number = augment.number();
        if all
            .iter()
            .any(|&(known, kind, _)| (known, kind) == (spell, number))
        {
            continue;
        }
        let amount = i32::try_from(world.perk(id, perk.gain)).unwrap_or(i32::MAX);
        // Those are seconds, and less of them.
        let amount = match augment {
            Augment::Cooldown => amount.saturating_mul(-10),
            _ => amount,
        };
        all.push((spell, number, amount));
    }
    all
}

fn write_defence(session: &mut Session, world: &World, id: CreatureId) {
    const SHIELDING: usize = 5;
    let resistances = Element::ALL.into_iter().filter_map(|element| {
        let wheel = world
            .wheel(id)
            .map(|wheel| wheel.powers().resistance(element));
        let value = world.resistance(id, element) * 100 + i32::from(wheel.unwrap_or(0));
        (value != 0).then(|| (status::client_element(element), value))
    });
    let defense = small(world.defense(id));
    let skill = world.skill_level(id, SHIELDING);
    // Small by far.
    #[allow(clippy::cast_possible_truncation)]
    let mitigation = (world.mitigation(id) * 100.0).round() as i32;
    const NEUTRAL: i32 = 10_000;
    let powers = world.wheel(id).map(kinetix_game::Wheel::powers);
    let more = powers.map_or(0, |powers| i32::try_from(powers.mitigation).unwrap_or(0));
    let dodge = powers.map_or(0, |powers| i32::from(powers.dodge));
    let ruse = tier_parts(world, id, TierPower::Ruse);
    let calendar = tier_favor(world, id, TierPower::Ruse);
    let page = DefencePage {
        armor: small(world.armor(id)),
        mantra: small(world.shared_mantra(id)),
        defense: (defense, defense),
        skill: (6, i16::try_from(skill).unwrap_or(i16::MAX), 0),
        mitigation: [mitigation, NEUTRAL, 0, 0, NEUTRAL + more],
        dodge: [
            ruse.0 + ruse.1 + dodge + calendar,
            ruse.0,
            ruse.1,
            0,
            dodge,
            calendar,
        ],
        resistances: resistances.collect(),
        ..DefencePage::default()
    };
    session.write(|writer| protocol::profile_defence(writer, &page));
}

fn write_misc(session: &mut Session, world: &World, id: CreatureId) {
    let player = world.creature(id).and_then(Creature::player);
    let wheel = world.wheel(id).map(kinetix_game::Wheel::powers);
    let wheel = wheel.map_or(0, |powers| i32::from(powers.momentum));
    let momentum = tier_parts(world, id, TierPower::Momentum);
    let forged = tier_parts(world, id, TierPower::Transcendence);
    let boots = tier_parts(world, id, TierPower::Amplification).0;
    let calendar = [
        TierPower::Momentum,
        TierPower::Transcendence,
        TierPower::Amplification,
    ]
    .map(|power| tier_favor(world, id, power));
    let page = MiscPage {
        momentum: [
            momentum.0 + momentum.1 + wheel + calendar[0],
            momentum.0,
            momentum.1,
            wheel,
            0,
            calendar[0],
        ],
        transcendence: [
            forged.0 + forged.1 + calendar[1],
            forged.0,
            forged.1,
            0,
            calendar[1],
        ],
        amplification: [boots + calendar[2], boots, 0, calendar[2]],
        concoctions: player.map_or_else(Vec::new, |player| player.concoctions().to_vec()),
        augments: [mastery_augments(world, id), Vec::new(), Vec::new()],
        blessings: (player.map_or(0, |player| player.protections()), BLESSINGS),
    };
    session.write(|writer| protocol::profile_misc(writer, &page));
}

/// Whether someone does not compete with players.
pub fn is_staff(rank: u8) -> bool {
    const FIRST: u8 = 4;
    rank >= FIRST
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_latest_come_first() {
        let list: Vec<u8> = (0..12).collect();
        let (shown, pages) = paged(&list, (5, 3));
        assert_eq!(shown.copied().collect::<Vec<_>>(), [1, 0]);
        assert_eq!(pages, (3, 3));
        let (shown, pages) = paged::<u8>(&[], (0, 0));
        assert_eq!((shown.count(), pages), (0, (1, 0)));
        assert_eq!(title_case("master sorcerer"), "Master Sorcerer");
    }
}
