// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Wire format of the 15.40 client protocol: bytes in, typed messages out.
//! No sockets and no game rules here.

mod banner;
mod bestiary;
mod bosstiary;
mod chat;
mod client;
mod combat;
mod dialog;
mod effects;
mod exiva;
mod forge;
mod frame;
mod friends;
mod handling;
mod house;
mod hunt;
mod imbuing;
mod inspect;
mod items;
mod login;
mod map;
mod market;
mod podium;
mod prey;
mod proficiency;
mod profile;
mod report;
mod rsa;
mod server;
mod social;
mod team;
mod thing;
mod trade;
mod wardrobe;
mod wheel;
mod wire;
mod xtea;

pub use banner::{Banner, banner};
pub use bestiary::{
    BeastView, BestiaryAction, CharmTarget, CharmView, LootView, RaceView, TrackedView,
    beast_learned, bestiary_classes, bestiary_page, bestiary_races, charm_funds, charms,
    tracked_beasts,
};
pub use bosstiary::{
    BossPoints, BossView, BosstiaryAction, ChosenBoss, PlaceView, boss_learned, boss_places,
    bosstiary, bosstiary_rules,
};
pub use chat::{
    Heard, Message, channel_closed, channel_news, channel_opened, channels, message, motto_editor,
    private_opened, talk,
};
pub use client::{ClientMessage, Speech, Stowed};
pub use combat::{
    Companion, Counted, DeathWindow, Monk, companion, counted, creature_again, creature_blocks,
    creature_echo, creature_frame, creature_health, creature_icons, creature_outfit,
    creature_shield, creature_skull, creature_speed, dead, group_waits, monk, open_fights, resting,
    spell_waits, target_lost, unjustified,
};
pub use dialog::{Dialog, DialogAnswer, dialog};
pub use effects::{effect, missile, sound};
pub use exiva::{ExivaView, exiva_options, exiva_suppressed};
pub use forge::{
    ForgeEntry, ForgeGroup, ForgeItem, ForgeRequest, ForgeResult, ForgeView, TierPrice, forge,
    forge_closed, forge_history, forge_prices, forge_result,
};
pub use frame::{
    Cipher, FrameError, HEADER_LENGTH, MAX_PAYLOAD, Opener, Sealer, body_length, open_plain,
    seal_plain,
};
pub use friends::{FriendRequest, FriendStatus, FriendView, friend, friend_groups, friend_moved};
pub use handling::{
    Assigned, FoundView, Handling, assigned_containers, depot_list, depot_search_closed,
    found_in_depot, looted,
};
pub use house::{
    BestBid, HouseAction, HouseLimits, HouseResult, HouseStatus, HouseView, Plans, house_limits,
    house_result, houses, list_editor,
};
pub use hunt::{
    HuntRequest, HunterLine, damage_done, damage_taken, healing_done, monster_slain, party_hunt,
    supply_used,
};
pub use imbuing::{
    ImbuementView, ImbuingRequest, ImbuingView, Outcome, WornImbuement, imbuing, imbuing_closed,
    outcome, worn_imbuements,
};
pub use inspect::{
    BlessingsView, Closeness, Inspected, blessings, blessings_dialog, inspection, inspection_state,
    type_names,
};
pub use items::{
    ContainerView, PageView, added_to_container, belongings, changed_in_container, container,
    container_closed, empty_slot, item_added, item_changed, page, places_at_hand, raw,
    removed_from_container, stash, whole_tile, worn_item,
};
pub use login::{Challenge, GameLogin, LoginError, SessionToken, login_refused};
pub use map::{Area, MAX_THINGS, VIEW, sees, visible_floors};
pub use market::{
    MARKET_DETAILS, MarketAction, MarketDayView, MarketPage, OfferId, OfferState, OfferView, Ware,
    market, market_details, market_left, market_offers, market_prices,
};
pub use podium::{CreaturePodium, CreaturePodiumView, Races, creature_podium};
pub use prey::{
    BonusView, PreyAction, PreyRequest, PreyState, Quarry, prey, prey_cards, prey_prices, prey_time,
};
pub use proficiency::{
    PerkAct, ProficiencyRequest, ShapeView, perk_offers, weapon_experience, weapon_level_opened,
    weapon_proficiency,
};
pub use profile::{
    AchievementView, AmountView, CLIENT_MAGIC, CLIENT_SKILLS, CloseView, DefencePage, GeneralPage,
    LookView, MasteryPage, MiscPage, NoProfile, OffencePage, ProfilePage, ProfileRequest,
    RankedView, RankingRequest, RankingView, StorePage, TitleView, WornView, no_profile,
    no_profile_badges, no_ranking, player_inspection, profile_achievements, profile_badges,
    profile_base, profile_belongings, profile_deaths, profile_defence, profile_general,
    profile_inspection, profile_looks, profile_misc, profile_offence, profile_store,
    profile_titles, profile_victims, ranking,
};
pub use report::{Flaw, Offence, ReportRequest, text_to_report};
pub use rsa::{RsaError, RsaKey};
pub use server::{
    Basics, BoostView, Skill, Skills, Stats, basic_data, creature_light, creature_moved,
    creature_turned, enter_world, full_map, map_after_step, ping, ping_back, player_states,
    session_ended, skills, snap_back, stats, tactics, thing_added, thing_removed, tibia_time,
    training_choice, world_light,
};
pub use social::{
    AccountView, FoundAccount, InvitationView, MemberView, SocialProblem, SocialRequest,
    social_badges, social_blocked, social_found, social_friends, social_invitations, social_notice,
    social_problem, social_rules,
};
pub use team::{
    Goal, LeaderRequest, MemberRequest, TeamMemberView, TeamTerms, TeamView, own_team, teams,
};
pub use thing::{
    CreatureKind, CreatureView, EchoView, IconView, ItemExtra, ItemView, Knowledge, PodiumView,
};
pub use trade::{
    Button, Offer, Resource, conversation, map_mark, resource, sellable, shop, shop_closed,
    trade_closed, trade_offer,
};
pub use wardrobe::{Choice, Chosen, WardrobeUse, WardrobeView, wardrobe};
pub use wheel::{
    GemRequest, GemView, WHEEL_SLICES, WHEEL_VESSELS, WheelAccess, WheelSetup, WheelView,
    altered_spells, gem_offered, gem_revealed, gift_of_life, known_spells, wheel,
};
pub use wire::{Reader, WireError, Writer};
pub use xtea::XteaKey;
