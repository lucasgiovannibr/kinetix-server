// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use kinetix_core::{Direction, Position, Spot};

use crate::{
    wardrobe::Chosen,
    wire::{Reader, WireError},
};

/// How a player speaks.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Speech {
    Say,
    Whisper,
    Yell,
    /// To the player with this name.
    Private(String),
    /// In the channel with this number.
    Channel(u16),
    /// To the NPCs it talks to.
    Npc,
}

/// What goes to the supply stash.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stowed {
    /// So many units of a pile.
    Units(u8),
    /// What is inside a container.
    Contents,
    /// Every pile of the same type.
    Alike,
}

/// What a client asks for once inside the world.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ClientMessage {
    Quit,
    Ping,
    PingBack,
    Walk(Direction),
    /// A path to follow, first step first.
    FollowPath(Vec<Direction>),
    StopWalking,
    Turn(Direction),
    /// `stack` is the place in the stack, when the item is on a tile.
    MoveItem {
        from: Spot,
        type_id: u16,
        stack: u8,
        to: Spot,
        count: u8,
    },
    /// Uses an item. If it opens, it does so in `window`.
    UseItem {
        spot: Spot,
        type_id: u16,
        stack: u8,
        window: u8,
    },
    /// Uses an item on another, or on whatever is there.
    UseItemOn {
        spot: Spot,
        type_id: u16,
        stack: u8,
        target: Spot,
        target_type: u16,
        target_stack: u8,
    },
    UseItemOnCreature {
        spot: Spot,
        type_id: u16,
        stack: u8,
        creature: u32,
    },
    /// Fights this creature, or none with a zero.
    Attack(u32),
    /// Walks after this creature, or none with a zero.
    Follow(u32),
    /// Stops attacking, following and walking.
    Cancel,
    Tactics {
        chases: bool,
        secure: bool,
        pvp: u8,
    },
    OpenWardrobe,
    /// Changes clothes.
    Dress(Chosen),
    /// Gets on or off the mount.
    Ride(bool),
    InviteToParty(u32),
    JoinParty(u32),
    RevokeInvitation(u32),
    PassLeadership(u32),
    LeaveParty,
    /// Wants to change the message of the guild.
    AskMotto,
    WriteMotto(String),
    /// Changes the list of a house that was shown.
    /// Writes on the page shown with this number.
    WritePage {
        number: u32,
        text: String,
    },
    WriteHouseList {
        house: u32,
        text: String,
    },
    House(crate::HouseAction),
    /// Packs furniture, or puts up what was packed.
    TogglePack {
        spot: Spot,
        type_id: u16,
        stack: u8,
    },
    ShareExperience(bool),
    /// The player read that it died and wants to go on.
    ComeBack,
    CloseWindow(u8),
    /// Goes from a container to the one it is inside of.
    WindowUp(u8),
    /// Shows the things of a container from this one on.
    TurnPage {
        window: u8,
        first: u16,
    },
    /// Puts something in the supply stash.
    Stow {
        spot: Spot,
        type_id: u16,
        stack: u8,
        what: Stowed,
    },
    Look {
        spot: Spot,
        type_id: u16,
        stack: u8,
    },
    LookAtCreature(u32),
    Market(crate::MarketAction),
    Bestiary(crate::BestiaryAction),
    Bosstiary(crate::BosstiaryAction),
    Prey(crate::PreyAction),
    Imbuing(crate::ImbuingRequest),
    Forge(crate::ForgeRequest),
    /// Shows the wheel of destiny of a player.
    OpenWheel(u32),
    ApplyWheel(Box<crate::WheelSetup>),
    Gems(crate::GemRequest),
    Proficiency(crate::ProficiencyRequest),
    Hunt(crate::HuntRequest),
    OwnTeam(crate::LeaderRequest),
    Teams(crate::MemberRequest),
    /// A page of what was done at the forge, the first being zero.
    AskForgeHistory(u16),
    /// Offers something to another player.
    OfferTrade {
        spot: Spot,
        type_id: u16,
        stack: u8,
        to: u32,
    },
    /// Looks at one of the items of a trade, counted from the bag on.
    LookInTrade {
        theirs: bool,
        index: u8,
    },
    AcceptTrade,
    RejectTrade,
    /// Takes something out of it.
    Unstow {
        type_id: u16,
        amount: u32,
    },
    Talk {
        speech: Speech,
        text: String,
    },
    ListChannels,
    OpenChannel(u16),
    CloseChannel(u16),
    /// Starts a conversation with the player with this name.
    OpenPrivate(String),
    /// Buys from the open shop.
    Buy {
        type_id: u16,
        amount: u8,
        count: u16,
        /// Even what cannot be carried.
        ignores_weight: bool,
        in_bags: bool,
    },
    /// Sells to the open shop.
    Sell {
        type_id: u16,
        amount: u8,
        count: u16,
        keeps_worn: bool,
    },
    /// Looks at something offered in the open shop.
    LookInShop(u16),
    Handle(crate::Handling),
    Friend(crate::FriendRequest),
    Inspect(crate::Inspected),
    AskBlessings,
    /// Starts talking to an NPC by a click.
    Greet(u32),
    /// Wants to know how much it has of something, by its number.
    AskResource(u8),
    ShowTitle(u8),
    AskProfile(crate::ProfileRequest),
    AskRanking(crate::RankingRequest),
    /// Wants the names of types, with an amount that comes back.
    AskNames(Vec<(u16, u8)>),
    DisbandParty,
    /// Opens the channel of the player itself.
    OpenOwnChannel,
    /// Lets someone into a channel, or sends it away.
    InviteToChannel {
        number: u16,
        name: String,
        comes: bool,
    },
    CloseShop,
    /// Ends the conversations with NPCs.
    LeaveNpcs,
    Report(crate::ReportRequest),
    /// Lets others look closely at it, or looks at them.
    Inspection(crate::Closeness),
    /// Whom it lets find it with a spell.
    ExivaOptions(crate::ExivaView),
    /// Opens the window of what a podium shows.
    OpenPodium {
        spot: Spot,
        type_id: u16,
        stack: u8,
    },
    /// Puts a creature on a podium.
    ShowCreature(crate::CreaturePodium),
    /// What the items of the market are worth.
    AskPrices,
    /// Whether to face where it could not go.
    TurnWhenBlocked(bool),
    /// Goes at once to where the staff clicked on the map.
    Jump(Position),
    /// The skill to train while away, in the order the client lists them.
    TrainAway(u8),
    /// Fights whoever attacked this ally.
    JoinFight(u32),
    /// The answer to a window that asked something.
    Dialog(crate::DialogAnswer),
    /// What the client tells about itself, which nothing here depends on.
    About,
    /// Something the server does not handle yet.
    Other {
        opcode: u8,
        rest: Vec<u8>,
    },
}

impl ClientMessage {
    /// # Errors
    /// Fails if the message is shorter than its opcode requires or carries an
    /// impossible value.
    pub fn parse(payload: &[u8]) -> Result<Self, WireError> {
        let mut reader = Reader::new(payload);
        Ok(match reader.u8()? {
            0x0F => Self::ComeBack,
            0x14 => Self::Quit,
            0x1D => Self::Ping,
            // The client answers either way, depending on who measures the delay.
            0x1C | 0x1E => Self::PingBack,
            0x28 => {
                let action = reader.u8()?;
                if action == 3 {
                    Self::Unstow {
                        type_id: reader.u16()?,
                        amount: reader.u32()?,
                    }
                } else {
                    let spot = spot(&mut reader)?;
                    let type_id = reader.u16()?;
                    let stack = reader.u8()?;
                    let what = match action {
                        0 => Stowed::Units(reader.u8()?),
                        1 => Stowed::Contents,
                        2 => Stowed::Alike,
                        _ => return Err(WireError::InvalidValue),
                    };
                    Self::Stow {
                        spot,
                        type_id,
                        stack,
                        what,
                    }
                }
            }
            0x61 => Self::OpenWheel(reader.u32()?),
            0x62 => Self::ApplyWheel(Box::new(crate::WheelSetup::read(&mut reader)?)),
            0x64 => {
                let steps = reader.u8()?;
                let path = (0..steps)
                    .map(|_| path_step(reader.u8()?))
                    .collect::<Result<_, _>>()?;
                Self::FollowPath(path)
            }
            0x65 => Self::Walk(Direction::North),
            0x66 => Self::Walk(Direction::East),
            0x67 => Self::Walk(Direction::South),
            0x68 => Self::Walk(Direction::West),
            0x69 => Self::StopWalking,
            0x6A => Self::Walk(Direction::NorthEast),
            0x6B => Self::Walk(Direction::SouthEast),
            0x6C => Self::Walk(Direction::SouthWest),
            0x6D => Self::Walk(Direction::NorthWest),
            0x6F => Self::Turn(Direction::North),
            0x70 => Self::Turn(Direction::East),
            0x71 => Self::Turn(Direction::South),
            0x72 => Self::Turn(Direction::West),
            0x78 => Self::MoveItem {
                from: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
                to: spot(&mut reader)?,
                count: reader.u8()?,
            },
            0x7A => Self::Buy {
                type_id: reader.u16()?,
                amount: reader.u8()?,
                count: reader.u16()?,
                ignores_weight: reader.u8()? != 0,
                in_bags: reader.u8()? != 0,
            },
            0x7B => Self::Sell {
                type_id: reader.u16()?,
                amount: reader.u8()?,
                count: reader.u16()?,
                keeps_worn: reader.u8()? != 0,
            },
            0x7C => Self::CloseShop,
            0x82 => Self::UseItem {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
                window: reader.u8()?,
            },
            0x83 => Self::UseItemOn {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
                target: spot(&mut reader)?,
                target_type: reader.u16()?,
                target_stack: reader.u8()?,
            },
            0x84 => Self::UseItemOnCreature {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
                creature: reader.u32()?,
            },
            0x87 => Self::CloseWindow(reader.u8()?),
            0x88 => Self::WindowUp(reader.u8()?),
            // ASSUMED(15.40): the layout from OTClient; the one taken from the
            // official client has only the opcode.
            0x96 => Self::Talk {
                speech: match reader.u8()? {
                    1 => Speech::Say,
                    2 => Speech::Whisper,
                    3 => Speech::Yell,
                    5 => Speech::Private(reader.text()?),
                    7 => Speech::Channel(reader.u16()?),
                    12 => Speech::Npc,
                    // For the staff.
                    _ => return Err(WireError::InvalidValue),
                },
                text: reader.text()?,
            },
            0x97 => Self::ListChannels,
            0x98 => Self::OpenChannel(reader.u16()?),
            0x99 => Self::CloseChannel(reader.u16()?),
            0x89 => Self::WritePage {
                number: reader.u32()?,
                text: reader.text()?,
            },
            0x8A => {
                // Which list it is: the server knows the one it has shown.
                let _ = reader.u8()?;
                Self::WriteHouseList {
                    house: reader.u32()?,
                    text: reader.text()?,
                }
            }
            0x8B => Self::TogglePack {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
            },
            0x9A => Self::OpenPrivate(reader.text()?),
            0x9B => Self::AskMotto,
            0x9C => Self::WriteMotto(reader.text()?),
            0x9E => Self::LeaveNpcs,
            // ASSUMED(15.40): the layout from Canary; the one taken from the
            // official client has only the opcode.
            0xA0 => Self::Tactics {
                chases: reader.u8()? != 0,
                secure: reader.u8()? != 0,
                pvp: reader.u8()?,
            },
            // A number that counts the attacks follows.
            0xA1 => Self::Attack(reader.u32()?),
            0xA2 => Self::Follow(reader.u32()?),
            0xA3 => Self::InviteToParty(reader.u32()?),
            0xA4 => Self::JoinParty(reader.u32()?),
            0xA5 => Self::RevokeInvitation(reader.u32()?),
            0xA6 => Self::PassLeadership(reader.u32()?),
            0xA7 => Self::LeaveParty,
            0xA8 => Self::ShareExperience(reader.u8()? != 0),
            0x8C => Self::Look {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
            },
            0x8D => Self::LookAtCreature(reader.u32()?),
            opcode @ 0xF4..=0xF8 => Self::Market(crate::MarketAction::read(opcode, &mut reader)?),
            opcode @ (0x2A | 0xE1..=0xE4) => {
                Self::Bestiary(crate::BestiaryAction::read(opcode, &mut reader)?)
            }
            opcode @ 0xAE..=0xB0 => {
                Self::Bosstiary(crate::BosstiaryAction::read(opcode, &mut reader)?)
            }
            0x7D => Self::OfferTrade {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
                to: reader.u32()?,
            },
            0x7E => Self::LookInTrade {
                theirs: reader.u8()? != 0,
                index: reader.u8()?,
            },
            0x7F => Self::AcceptTrade,
            0x80 => Self::RejectTrade,
            opcode if crate::Handling::knows(opcode) => {
                Self::Handle(crate::Handling::read(opcode, &mut reader)?)
            }
            opcode @ 0xDC..=0xDF => Self::Friend(crate::FriendRequest::read(opcode, &mut reader)?),
            0x79 => Self::LookInShop(reader.u16()?),
            0xA9 => Self::DisbandParty,
            0xAA => Self::OpenOwnChannel,
            opcode @ (0xAB | 0xAC) => Self::InviteToChannel {
                name: reader.text()?,
                number: reader.u16()?,
                comes: opcode == 0xAB,
            },
            0xCD => Self::Inspect(crate::Inspected::read(&mut reader)?),
            0xCF => Self::AskBlessings,
            0xEE => Self::Greet(reader.u32()?),
            0xED => Self::AskResource(reader.u8()?),
            0x2E if reader.rest().first() == Some(&0) => {
                reader.u8()?;
                Self::TurnWhenBlocked(reader.u8()? != 0)
            }
            // Its own checks, its vocation in a tutorial and its computer.
            0x63 | 0x6E | 0xC1 => Self::About,
            0x73 => Self::Jump(Position::new(reader.u16()?, reader.u16()?, reader.u8()?)),
            0x74 => Self::TrainAway(reader.u8()?),
            0x86 => Self::OpenPodium {
                spot: spot(&mut reader)?,
                type_id: reader.u16()?,
                stack: reader.u8()?,
            },
            0x8E => Self::JoinFight(reader.u32()?),
            0x9F => Self::ShowCreature(crate::CreaturePodium::read(&mut reader)?),
            opcode @ (0x9D | 0xE6 | 0xF2) => {
                Self::Report(crate::ReportRequest::read(opcode, &mut reader)?)
            }
            0xCA => Self::ExivaOptions(crate::ExivaView::read(&mut reader)?),
            0xCE => Self::Inspection(crate::Closeness::read(&mut reader)?),
            0xD1 => Self::AskPrices,
            // The other actions are about friends of the account.
            0x81 if reader.rest().first() == Some(&14) => {
                reader.u8()?;
                Self::ShowTitle(reader.u8()?)
            }
            0x2B => Self::Hunt(crate::HuntRequest::read(&mut reader)?),
            0x2C => Self::OwnTeam(crate::LeaderRequest::read(&mut reader)?),
            0x2D => Self::Teams(crate::MemberRequest::read(&mut reader)?),
            0xB3 => Self::Proficiency(crate::ProficiencyRequest::read(&mut reader)?),
            0xE7 => Self::Gems(crate::GemRequest::read(&mut reader)?),
            0xE5 => Self::AskProfile(crate::ProfileRequest::read(&mut reader)?),
            0xB1 => Self::AskRanking(crate::RankingRequest::read(&mut reader)?),
            0xF3 => {
                let count = reader.u8()?;
                let asked = (0..count).map(|_| Ok((reader.u16()?, reader.u8()?)));
                Self::AskNames(asked.collect::<Result<_, WireError>>()?)
            }
            opcode @ (0x60 | 0xB2 | 0xD5..=0xD7) => {
                Self::Imbuing(crate::ImbuingRequest::read(opcode, &mut reader)?)
            }
            0xEB => Self::Prey(crate::PreyAction::read(&mut reader)?),
            0xAD => Self::House(crate::HouseAction::read(&mut reader)?),
            0xBE => Self::Cancel,
            0xBF => Self::Forge(crate::ForgeRequest::read(&mut reader)?),
            // How many lines a page has follows; the client always says nine.
            0xC0 => Self::AskForgeHistory(reader.u16()?),
            0xCC => Self::TurnPage {
                window: reader.u8()?,
                first: reader.u16()?,
            },
            // What to try on follows, when it is not to change clothes.
            0xD2 => Self::OpenWardrobe,
            0xD3 => Self::Dress(Chosen::read(&mut reader)?),
            0xD4 => Self::Ride(reader.u8()? != 0),
            0xF9 => Self::Dialog(crate::DialogAnswer::read(&mut reader)?),
            opcode => Self::Other {
                opcode,
                rest: reader.rest().into(),
            },
        })
    }
}

/// A position whose x is out of the map points to the body or to a window.
pub(crate) fn spot(reader: &mut Reader<'_>) -> Result<Spot, WireError> {
    const NOT_ON_THE_MAP: u16 = 0xFFFF;
    const WINDOW: u16 = 0x40;
    let (x, y, z) = (reader.u16()?, reader.u16()?, reader.u8()?);
    let low = u8::try_from(y & 0x0F).map_err(|_| WireError::InvalidValue)?;
    Ok(match (x, y) {
        (NOT_ON_THE_MAP, 0x40..=0x4F) => Spot::Window {
            window: low,
            index: z,
        },
        // The place among what the depot search found comes as a floor.
        (NOT_ON_THE_MAP, 0x20 | 0x21) => Spot::Found {
            in_inbox: y == 0x21,
            index: z,
        },
        (NOT_ON_THE_MAP, 0..WINDOW) => {
            Spot::Body(u8::try_from(y).map_err(|_| WireError::InvalidValue)?)
        }
        (NOT_ON_THE_MAP, _) => return Err(WireError::InvalidValue),
        _ => Spot::Tile(Position::new(x, y, z)),
    })
}

/// Paths number the directions counterclockwise from the east.
fn path_step(code: u8) -> Result<Direction, WireError> {
    Ok(match code {
        1 => Direction::East,
        2 => Direction::NorthEast,
        3 => Direction::North,
        4 => Direction::NorthWest,
        5 => Direction::West,
        6 => Direction::SouthWest,
        7 => Direction::South,
        8 => Direction::SouthEast,
        _ => return Err(WireError::InvalidValue),
    })
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn reads_walking_messages() {
        let parse = |bytes: &[u8]| ClientMessage::parse(bytes);
        assert_eq!(
            parse(&[0x6D]),
            Ok(ClientMessage::Walk(Direction::NorthWest))
        );
        assert_eq!(parse(&[0x72]), Ok(ClientMessage::Turn(Direction::West)));
        assert_eq!(
            parse(&[0x64, 2, 1, 7]),
            Ok(ClientMessage::FollowPath(vec![
                Direction::East,
                Direction::South
            ]))
        );
        assert_eq!(parse(&[0x64, 3, 1, 7]), Err(WireError::Truncated));
        assert_eq!(parse(&[0x64, 1, 9]), Err(WireError::InvalidValue));
        assert_eq!(parse(&[]), Err(WireError::Truncated));
    }

    #[test]
    fn reads_items_and_talk() {
        let moved = [
            0x78, 0xFF, 0xFF, 0x42, 0, 3, 0x2A, 1, 3, 0xE8, 3, 0xE9, 3, 7, 50, 0,
        ];
        assert_eq!(
            ClientMessage::parse(&moved),
            Ok(ClientMessage::MoveItem {
                from: Spot::Window {
                    window: 2,
                    index: 3
                },
                type_id: 0x012A,
                stack: 3,
                to: Spot::Tile(Position::new(1000, 1001, 7)),
                count: 50,
            })
        );
        let used = [0x82, 0xFF, 0xFF, 3, 0, 0, 0x2A, 1, 0, 1];
        assert_eq!(
            ClientMessage::parse(&used),
            Ok(ClientMessage::UseItem {
                spot: Spot::Body(3),
                type_id: 0x012A,
                stack: 0,
                window: 1,
            })
        );
        let key_on_door = [
            0x83, 0xFF, 0xFF, 6, 0, 0, 0x9A, 0x0B, 0, 0xE8, 3, 0xE9, 3, 7, 0x5C, 6, 2,
        ];
        assert_eq!(
            ClientMessage::parse(&key_on_door),
            Ok(ClientMessage::UseItemOn {
                spot: Spot::Body(6),
                type_id: 2970,
                stack: 0,
                target: Spot::Tile(Position::new(1000, 1001, 7)),
                target_type: 1628,
                target_stack: 2,
            })
        );
        let on_someone = [0x84, 0xFF, 0xFF, 6, 0, 0, 0x9A, 0x0B, 0, 7, 0, 0, 0x10];
        assert_eq!(
            ClientMessage::parse(&on_someone),
            Ok(ClientMessage::UseItemOnCreature {
                spot: Spot::Body(6),
                type_id: 2970,
                stack: 0,
                creature: 0x1000_0007,
            })
        );
        let bought = [0x7A, 0x2A, 1, 0, 5, 0, 1, 0];
        assert_eq!(
            ClientMessage::parse(&bought),
            Ok(ClientMessage::Buy {
                type_id: 0x012A,
                amount: 0,
                count: 5,
                ignores_weight: true,
                in_bags: false,
            })
        );
        let nowhere = [0x82, 0xFF, 0xFF, 0x50, 0, 0, 0x2A, 1, 0, 1];
        assert_eq!(ClientMessage::parse(&nowhere), Err(WireError::InvalidValue));
        let told = [0x96, 5, 3, 0, b'A', b'n', b'a', 2, 0, b'h', b'i', 0];
        assert_eq!(
            ClientMessage::parse(&told),
            Ok(ClientMessage::Talk {
                speech: Speech::Private("Ana".into()),
                text: "hi".into(),
            })
        );
    }

    #[test]
    fn reads_what_is_done_with_depots_guilds_and_houses() {
        let parse = |bytes: &[u8]| ClientMessage::parse(bytes).unwrap();
        let stowed = [0x28, 0, 0xFF, 0xFF, 3, 0, 0, 0x2A, 1, 0, 9];
        let expected = ClientMessage::Stow {
            spot: Spot::Body(3),
            type_id: 0x012A,
            stack: 0,
            what: Stowed::Units(9),
        };
        assert_eq!(parse(&stowed), expected);
        let expected = ClientMessage::Unstow {
            type_id: 0x012A,
            amount: 70_000,
        };
        assert_eq!(parse(&[0x28, 3, 0x2A, 1, 0x70, 0x11, 1, 0]), expected);
        let expected = ClientMessage::TurnPage {
            window: 2,
            first: 36,
        };
        assert_eq!(parse(&[0xCC, 2, 36, 0]), expected);
        assert_eq!(parse(&[0x9B]), ClientMessage::AskMotto);
        let expected = ClientMessage::WriteMotto("hi".into());
        assert_eq!(parse(&[0x9C, 2, 0, b'h', b'i']), expected);

        let expected = ClientMessage::WriteHouseList {
            house: 7,
            text: "A".into(),
        };
        assert_eq!(parse(&[0x8A, 0, 7, 0, 0, 0, 1, 0, b'A']), expected);
        let expected = ClientMessage::TogglePack {
            spot: Spot::Tile(Position::new(1000, 1001, 7)),
            type_id: 0x012A,
            stack: 1,
        };
        let packed = [0x8B, 0xE8, 3, 0xE9, 3, 7, 0x2A, 1, 1];
        assert_eq!(parse(&packed), expected);
        let bid = [0xAD, 1, 5, 0, 0, 0, 9, 0, 0, 0, 0, 0, 0, 0];
        let expected = crate::HouseAction::Bid { house: 5, limit: 9 };
        assert_eq!(parse(&bid), ClientMessage::House(expected));
        let given = [
            &[0xAD, 3, 5, 0, 0, 0, 6, 0, 0, 0, 1, 0, b'A'][..],
            &[8, 0, 0, 0, 0, 0, 0, 0],
        ];
        let expected = crate::HouseAction::Transfer {
            house: 5,
            date: 6,
            to: "A".into(),
            price: 8,
        };
        assert_eq!(parse(&given.concat()), ClientMessage::House(expected));
        assert!(ClientMessage::parse(&[0xAD, 8, 0, 0, 0, 0]).is_err());
    }

    proptest! {
        #[test]
        fn random_messages_never_panic(bytes in proptest::collection::vec(any::<u8>(), 0..40)) {
            let _ = ClientMessage::parse(&bytes);
        }
    }
}
