// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use thiserror::Error;

/// Why a player cannot do something, in the words the player reads.
/// ASSUMED(15.40): texts as Canary has them; most were not seen in the official
/// client, which only shows what the server sends.
#[derive(Clone, Copy, Debug, Error, PartialEq, Eq)]
pub enum Refusal {
    #[error("Sorry, not possible.")]
    NotPossible,
    #[error("You cannot move this object.")]
    CannotMove,
    #[error("You cannot take this object.")]
    CannotTake,
    #[error("You are already trading. Finish this trade first.")]
    AlreadyTrading,
    #[error("This player is already trading.")]
    OtherIsTrading,
    #[error("This item is untradeable.")]
    CannotTrade,
    #[error(
        "The chest is currently empty. You did not take part in any battles in the last seven \
         days or already claimed your reward."
    )]
    NoRewards,
    /// ASSUMED(15.40): the text is from Canary.
    #[error("You already claimed your reward.")]
    RewardClaimed,
    #[error("You cannot use this object.")]
    CannotUse,
    #[error("Too far away.")]
    TooFarAway,
    #[error("First go downstairs.")]
    GoDownstairs,
    #[error("To unlock this prey slot first you must buy it on store.")]
    PreyLocked,
    #[error("Characters who have not reached the main continent cannot select a prey.")]
    NoPreyYet,
    #[error("You do not have enough prey wildcards.")]
    NotEnoughPreyCards,
    #[error("This creature is already selected on another slot.")]
    PreyTaken,
    #[error("Charm at max level.")]
    CharmComplete,
    #[error("You don't have enough charm points to unlock this rune.")]
    NotEnoughCharmPoints,
    #[error("You don't have enough minor charm echoes to unlock this rune.")]
    NotEnoughCharmEchoes,
    #[error("You don't have any charm slots available.")]
    NoCharmPlaces,
    #[error("You already have this monster set on another charm!")]
    CharmTaken,
    #[error("First go upstairs.")]
    GoUpstairs,
    #[error("You are exhausted.")]
    Exhausted,
    #[error("There is no way.")]
    NoWay,
    #[error("Destination is out of reach.")]
    OutOfReach,
    #[error("You cannot throw there.")]
    CannotThrow,
    #[error("There is not enough room.")]
    NoRoom,
    #[error("You cannot put more objects in this container.")]
    ContainerFull,
    #[error("You cannot put more items in this container.")]
    TooManyItems,
    #[error("You cannot put more items in this depot.")]
    DepotFull,
    #[error("This item cannot be stowed here.")]
    CannotStow,
    #[error("There are no stowable items in this container.")]
    NothingToStow,
    #[error("This is impossible.")]
    Impossible,
    #[error("This object is too heavy for you to carry.")]
    TooHeavy,
    #[error("This quiver only holds arrows and bolts.\nYou cannot put any other items in it.")]
    OnlyAmmunition,
    #[error("You cannot dress this object there.")]
    CannotWearThere,
    #[error("Put this object in both hands.")]
    PutInBothHands,
    #[error("Both hands need to be free.")]
    BothHandsNeeded,
    #[error("You may not attack this creature.")]
    CannotAttackCreature,
    #[error("You may not attack this person.")]
    CannotAttackPlayer,
    #[error("You may not attack a person in a protection zone.")]
    TargetInProtectionZone,
    #[error("You may not attack a person while you are in a protection zone.")]
    AttackFromProtectionZone,
    #[error("This action is not permitted in a protection zone.")]
    ProtectionZone,
    #[error("You can only do this in a protection zone.")]
    OnlyInProtectionZone,
    #[error("You can only adjust your perks while in a protection zone.")]
    PerksOnlyInProtectionZone,
    #[error("Level 3 has not been unlocked yet.")]
    ThirdLevelLocked,
    #[error("Mastery has not been achieved.")]
    WeaponNotMastered,
    #[error("Maximum rank has been reached.")]
    BestRank,
    #[error("Not enough dust available.")]
    NotEnoughDust,
    #[error("This action is not permitted in a non pvp zone.")]
    NoPvpZone,
    #[error("Turn secure mode off if you really want to attack unmarked players.")]
    SecureMode,
    #[error("Target lost.")]
    TargetLost,
    #[error("Characters who attacked other players may not enter a protection zone.")]
    LockedOut,
    #[error("You can not logout here.")]
    CannotLogoutHere,
    #[error("You may not logout during or immediately after a fight!")]
    CannotLogoutFighting,
    #[error("You may not leave the party during a fight.")]
    CannotLeaveParty,
    #[error("You are feared.")]
    Feared,
    #[error("You do not have enough level.")]
    NotEnoughLevel,
    #[error("You do not have enough magic level.")]
    NotEnoughMagicLevel,
    #[error("You do not have enough mana.")]
    NotEnoughMana,
    #[error("You do not have enough soul.")]
    NotEnoughSoul,
    #[error("You need to equip a weapon to use this spell.")]
    NeedsWeapon,
    #[error("You do not have enough money.")]
    NotEnoughMoney,
    #[error("You have no items to sell.")]
    NothingToSell,
    #[error("You need a premium account.")]
    NeedsPremium,
    #[error("Only premium accounts may create offers for that object.")]
    MarketNeedsPremium,
    #[error("You have too many offers in the market.")]
    TooManyOffers,
    #[error("You cannot accept your own offer.")]
    OwnOffer,
    #[error("You don't have enough transferable Tibia Coins.")]
    NotEnoughCoins,
    #[error("This offer is not available any more.")]
    OfferGone,
    #[error("You are not invited.")]
    NotInvited,
    #[error("You cannot move this item out of this house.")]
    StaysInHouse,
    #[error("You may construct this only inside a house.")]
    OnlyInHouse,
    #[error("You may use this only inside a house.")]
    HirelingOnlyInHouse,
    #[error("You cannot spawn a hireling in another person's house.")]
    HirelingInOtherHouse,
    #[error("You cannot spawn a hireling on the door.")]
    HirelingOnDoor,
    #[error("You cannot spawn another hireling here.")]
    HirelingThere,
    #[error("You cannot have more than 10 hirelings.")]
    TooManyHirelings,
    #[error("You are not the master of this hireling.")]
    NotMaster,
    #[error("You are not allowed to construct this here.")]
    CannotBuildHere,
    #[error("You can only wrap/unwrap on the floor.")]
    OnlyOnFloor,
    #[error("This item is not yours.")]
    NotYours,
    #[error("You reached the maximum beds in this house.")]
    TooManyBeds,
    #[error("You are not allowed to inspect this character.")]
    MayNotInspect,
    #[error("You can only use this rune on creatures.")]
    OnlyOnCreatures,
}
