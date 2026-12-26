// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::sync::Arc;

use kinetix_core::Position;

use crate::{ContainerId, CreatureId, Look, Refusal};

/// How a list of items changed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Change {
    Added(usize, Look),
    Changed(usize, Look),
    Removed(usize),
}

/// How the client shows a message of the server.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MessageKind {
    Login,
    Administrator,
    /// Something the player achieved or found.
    Event,
    Highlight,
    Failure,
    Look,
    Status,
    Loot,
    Trade,
    Guild,
    Party,
    /// About the party itself: who joins, leaves or leads.
    PartyNews,
    Report,
    Hotkey,
    /// In a window of its own.
    Market,
    Attention,
    Achievement,
    /// What is different today.
    News,
    /// What was learned while away.
    Training,
}

/// A creature as it was when something happened, as it may be gone when that
/// is told.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Named {
    pub id: CreatureId,
    pub name: Arc<str>,
    /// As it is called in a sentence: "a rat".
    pub described: Arc<str>,
    pub is_player: bool,
}

/// Health or mana that someone lost or got back.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Dealt {
    pub position: Position,
    pub victim: Named,
    pub by: Option<Named>,
    /// Each amount with the color it is shown in; zero for none.
    pub amounts: [(u32, u8); 2],
    /// Mana instead of health.
    pub mana: bool,
    pub mark: Mark,
}

/// What was special in a hit.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Mark {
    pub critical: bool,
    pub onslaught: bool,
    /// The charm that dealt it or made it stronger.
    pub charm: Option<crate::Charm>,
}

/// Something that happened and that players nearby may need to know.
///
/// `index` is the place of the creature in the stack of its tile, counting
/// what is below it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameEvent {
    Appeared {
        id: CreatureId,
        position: Position,
    },
    Disappeared {
        id: CreatureId,
        position: Position,
        index: usize,
        /// Whether only the staff saw it.
        hidden: bool,
    },
    /// Someone of the staff hid from the players, or shows itself again.
    /// `index` is where it was in its tile.
    Hidden {
        id: CreatureId,
        position: Position,
        index: usize,
        hidden: bool,
    },
    Moved {
        id: CreatureId,
        from: Position,
        /// Place in the old tile.
        index: usize,
        to: Position,
    },
    Turned {
        id: CreatureId,
    },
    /// A step was refused or a walk was interrupted; only the walker cares.
    Stopped {
        id: CreatureId,
        /// False when the player asked to stop.
        refused: bool,
    },
    /// An item on a tile changed. Places count the creatures there.
    GroundChanged {
        position: Position,
        change: Change,
        /// Most things on the tile, before or after.
        things: usize,
    },
    /// Something worth a banner happened to a player.
    Feat {
        id: CreatureId,
        feat: crate::Feat,
    },
    /// A player learned more about a race of the bestiary.
    BeastLearned {
        id: CreatureId,
        race: u16,
    },
    /// The races a player tracks, or how many it killed of them.
    TrackedChanged {
        id: CreatureId,
    },
    /// A player got to know a boss better.
    BossLearned {
        id: CreatureId,
        race: u16,
    },
    /// The preys of a player or what they are paid with.
    PreysChanged {
        id: CreatureId,
    },
    /// What a player offers in a trade, for itself or for the other.
    TradeShown {
        to: CreatureId,
        of: CreatureId,
    },
    TradeClosed {
        id: CreatureId,
    },
    /// The window of the forge opens, or has something else in it.
    ForgeShown {
        id: CreatureId,
    },
    /// Dust, slivers or its limit changed without the window of the forge.
    ForgeConverted {
        id: CreatureId,
    },
    ForgeClosed {
        id: CreatureId,
    },
    Forged {
        id: CreatureId,
        done: crate::Forging,
    },
    DustChanged {
        id: CreatureId,
    },
    /// The wheel of a player opens, or has something else in it.
    WheelShown {
        id: CreatureId,
    },
    GemRevealed {
        id: CreatureId,
        gem: u16,
    },
    /// A gem as it would be with the mod that was paid for.
    GemOffered {
        id: CreatureId,
        gem: crate::Gem,
    },
    /// How long until the gift of life works again.
    GiftChanged {
        id: CreatureId,
    },
    /// What a player knows about a weapon, or the weapon it holds, changed.
    /// Zero for no weapon.
    ProficiencyChanged {
        id: CreatureId,
        weapon: u16,
    },
    /// A level of a weapon opened.
    ProficiencyRisen {
        id: CreatureId,
        weapon: u16,
    },
    ProficiencyShown {
        id: CreatureId,
        weapon: u16,
    },
    /// A perk may be changed for others.
    PerksOffered {
        id: CreatureId,
    },
    /// What spells cost a player is not as before.
    SpellsAltered {
        id: CreatureId,
    },
    /// The window of imbuements opens, or has something else in it.
    ImbuingShown {
        id: CreatureId,
    },
    ImbuingClosed {
        id: CreatureId,
    },
    /// What came of something asked in that window.
    ImbuingAnswered {
        id: CreatureId,
        done: bool,
        text: Box<str>,
    },
    /// The imbuements of what a player wears are others.
    ImbuementsWorn {
        id: CreatureId,
    },
    /// Everything in the depot, for who opened the search.
    DepotListed {
        id: CreatureId,
    },
    /// What the search in the depot finds, or finds now.
    DepotSearched {
        id: CreatureId,
    },
    DepotSearchEnded {
        id: CreatureId,
    },
    /// The containers a player chose for what it takes.
    GatheringChanged {
        id: CreatureId,
    },
    /// A player used up one unit of something.
    Wasted {
        id: CreatureId,
        type_id: u16,
    },
    Impact {
        id: CreatureId,
        impact: crate::Impact,
    },
    /// A monster died, for those who hunted it together.
    Slain {
        hunters: Vec<CreatureId>,
        slain: Box<crate::Slain>,
    },
    /// The team a player lists, or that it lists none.
    TeamShown {
        id: CreatureId,
    },
    /// Every team that is listed, unless the player asked too often.
    TeamsShown {
        id: CreatureId,
        exceeded: bool,
    },
    /// The hunt of a party is not as it was shown last.
    HuntChanged {
        party: crate::PartyId,
    },
    /// Something a player took out of what a monster left.
    Gathered {
        id: CreatureId,
        type_id: u16,
        count: u16,
    },
    /// How long the bonus of a prey still lasts.
    PreyTime {
        id: CreatureId,
        slot: u8,
        seconds: u16,
    },
    /// The charms of a player, or what it may buy more with.
    CharmsChanged {
        id: CreatureId,
    },
    /// A tile has other things now.
    GroundReplaced {
        position: Position,
    },
    /// An item inside a container that someone has open changed.
    ContainerChanged {
        container: ContainerId,
        change: Change,
        /// It holds, or held, more than it has places for.
        overfull: bool,
    },
    WindowShown {
        id: CreatureId,
        window: u8,
    },
    WindowClosed {
        id: CreatureId,
        window: u8,
    },
    WornChanged {
        id: CreatureId,
        slot: u8,
    },
    /// The weight a player carries may be another.
    LoadChanged {
        id: CreatureId,
    },
    /// `only` is the one player who notices, or everyone who sees the tile.
    Effect {
        position: Position,
        effect: u16,
        only: Option<CreatureId>,
    },
    /// Something flies from one tile to another.
    Missile {
        from: Position,
        to: Position,
        missile: u16,
    },
    Sound {
        position: Position,
        sound: u16,
        only: Option<CreatureId>,
    },
    Told {
        id: CreatureId,
        kind: MessageKind,
        text: Box<str>,
    },
    /// A creature says something, as if it came from `position`.
    Said {
        id: CreatureId,
        position: Position,
        text: Box<str>,
        only: Option<CreatureId>,
    },
    /// What someone says as it drinks a potion.
    Drank {
        id: CreatureId,
        position: Position,
        text: Box<str>,
    },
    /// An NPC says something for everyone around.
    Spoke {
        id: CreatureId,
        position: Position,
        text: Box<str>,
        yells: bool,
    },
    /// An NPC says something in its conversation with a player.
    Answered {
        id: CreatureId,
        to: CreatureId,
        text: Box<str>,
    },
    /// Who a player talks to is another.
    TalksChanged {
        id: CreatureId,
    },
    ShopShown {
        id: CreatureId,
    },
    /// A place is written on the map of a player.
    Marked {
        id: CreatureId,
        place: Position,
        icon: u8,
        text: Box<str>,
    },
    ShopClosed {
        id: CreatureId,
    },
    /// The clock and the light of the world moved on.
    TimePassed,
    BankChanged {
        id: CreatureId,
    },
    GuildBankChanged {
        guild: u32,
    },
    /// A channel opens for a player who did not ask for it.
    ChannelOffered {
        id: CreatureId,
        channel: crate::Channel,
    },
    /// A channel closes for one player, or for all who are in it.
    ChannelTaken {
        id: Option<CreatureId>,
        number: u16,
    },
    /// Something happened in a channel, for all who hear `by` there.
    ChannelNews {
        by: CreatureId,
        channel: crate::Channel,
        who: Box<str>,
        news: crate::ChannelNews,
    },
    /// A player has a new friend in its list.
    FriendShown {
        id: CreatureId,
        character: u32,
    },
    FriendGroupsChanged {
        id: CreatureId,
    },
    /// A friend came into the world, left it, or began or ended training.
    FriendMoved {
        id: CreatureId,
        character: u32,
        presence: crate::Presence,
    },
    /// The message of a guild is another.
    MottoChanged {
        guild: u32,
    },
    /// Others see another emblem beside the names of the members of a guild.
    EmblemsChanged {
        guild: u32,
    },
    /// A player is shown a list of a house, to change it.
    HouseListShown {
        id: CreatureId,
        house: u32,
        list: crate::HouseList,
    },
    /// A player is asked for a skill to train while away.
    TrainingOffered {
        id: CreatureId,
    },
    /// A player is shown what it can put on a podium.
    PodiumOpened {
        id: CreatureId,
        kind: crate::PodiumKind,
        position: Position,
        stack: u8,
        type_id: u16,
        stand: kinetix_core::Stand,
    },
    /// A player is shown what its hireling can wear.
    HirelingLooksShown {
        id: CreatureId,
        npc: CreatureId,
    },
    /// What a player lets others see of it is not as before: for one of them,
    /// or for everyone.
    ClosenessChanged {
        id: CreatureId,
        with: Option<CreatureId>,
    },
    /// Someone tried to find a player that does not let it.
    SearchPrevented {
        id: CreatureId,
    },
    /// A player is asked to choose how it looks.
    WardrobeOpened {
        id: CreatureId,
    },
    /// Houses have other owners.
    HousesChanged,
    /// Whether a player is where the depot and the market can be used.
    DepotReached {
        id: CreatureId,
        near: bool,
    },
    /// The player opened the market or what it has changed.
    MarketShown {
        id: CreatureId,
    },
    /// The player walked away from the market.
    MarketLeft {
        id: CreatureId,
    },
    /// Something is shown to be read.
    PageShown {
        id: CreatureId,
        page: Box<crate::Page>,
    },
    /// A message only a script and the client understand.
    Sent {
        id: CreatureId,
        message: Box<[u8]>,
    },
    /// The supply stash is shown, or changed.
    StashShown {
        id: CreatureId,
    },
    /// A player says the words of a spell.
    Chanted {
        id: CreatureId,
        position: Position,
        text: Box<str>,
    },
    /// A monster says something.
    Growled {
        id: CreatureId,
        position: Position,
        text: Box<str>,
        yells: bool,
    },
    Struck(Box<Dealt>),
    Healed(Box<Dealt>),
    Learned {
        who: Named,
        position: Position,
        experience: u64,
        /// What animus mastery added, in thousandths.
        mastery: u16,
        color: u8,
    },
    HealthChanged {
        id: CreatureId,
    },
    TitleChanged {
        id: CreatureId,
    },
    BlessingsChanged {
        id: CreatureId,
    },
    /// Level, experience, mana, soul, stamina or capacity.
    StatsChanged {
        id: CreatureId,
    },
    SkillsChanged {
        id: CreatureId,
    },
    SpeedChanged {
        id: CreatureId,
    },
    /// The account has premium for another time.
    PremiumChanged {
        id: CreatureId,
    },
    OutfitChanged {
        id: CreatureId,
    },
    LightChanged {
        id: CreatureId,
    },
    ConditionsChanged {
        id: CreatureId,
    },
    SkullChanged {
        id: CreatureId,
    },
    /// Whom it lets pass, or with whom it fights: others see it in another
    /// way and it sees them so.
    AttitudeChanged {
        id: CreatureId,
    },
    /// The mark of its party changed, for all who see it.
    ShieldChanged {
        id: CreatureId,
    },
    /// Whether `of` now follows how `id` is doing, as one of its party or as
    /// what serves one of them. It may be gone from the world already.
    Companion {
        id: CreatureId,
        number: u32,
        of: CreatureId,
        is: bool,
    },
    /// It is something else now, with another name and look.
    Renewed {
        id: CreatureId,
    },
    /// Harmony, virtue or serenity.
    MonkChanged {
        id: CreatureId,
    },
    /// The icons beside its name.
    /// What an echo made of a monster.
    EchoChanged {
        id: CreatureId,
    },
    IconsChanged {
        id: CreatureId,
    },
    /// What a player hunts is marked in another way.
    MarksChanged {
        id: CreatureId,
    },
    /// A player no longer attacks or follows anyone.
    TargetLost {
        id: CreatureId,
    },
    /// A spell, or a group of them, cannot be cast for some milliseconds.
    SpellWaits {
        id: CreatureId,
        spell: u16,
        time: u32,
    },
    GroupWaits {
        id: CreatureId,
        group: u8,
        time: u32,
    },
    Died {
        id: CreatureId,
    },
    Refused {
        id: CreatureId,
        reason: Refusal,
    },
}
