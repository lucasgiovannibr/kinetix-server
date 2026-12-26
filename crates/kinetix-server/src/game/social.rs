// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Friends of the account. The database knows who they are; here it is seen
//! who of them is in the world and who may look at whose pages.

use std::collections::{HashMap, VecDeque};

use kinetix_core::Outfit;
use kinetix_db::{Circle, Deed, LoadError, Member, News, Notice, Openness, Portrait, Social};
use kinetix_game::{BADGES, Creature, CreatureId, Standing, Vocation, World, level_for_experience};
use kinetix_protocol::{
    self as protocol, AccountView, FoundAccount, InvitationView, MemberView, SocialProblem,
    SocialRequest,
};
use tokio::task::JoinSet;
use tracing::{error, warn};

use super::{Game, mail::present, profile::title_case, session::Session};

/// Things one player may be waiting for. Its window asks for a few at once.
const MOST_WAITING: usize = 12;
/// Characters of others whose pages a client may have open.
const MOST_KNOWN: usize = 2_000;

#[derive(Default)]
pub struct Socials {
    /// What each player still wants, while something of it is being done.
    waiting: HashMap<CreatureId, VecDeque<Deed>>,
    pub done: JoinSet<(CreatureId, Result<Social, LoadError>)>,
}

impl Socials {
    pub fn forget(&mut self, id: CreatureId) {
        self.waiting.remove(&id);
    }
}

/// A character shown to a client, which may then ask for its pages.
#[derive(Debug)]
pub struct Shown {
    pub account: u32,
    pub member: Member,
    pub openness: Openness,
}

impl Game {
    pub(super) fn act_on_social(&mut self, id: CreatureId, asked: SocialRequest) {
        let deed = match asked {
            SocialRequest::Friends => Deed::Friends,
            SocialRequest::Invitations => Deed::Invitations,
            SocialRequest::Blocked => Deed::Blocked,
            SocialRequest::Badges => Deed::Badges,
            SocialRequest::Rules => Deed::Rules,
            // ASSUMED(15.40): the wiki of the official game says so; the words
            // are ours.
            SocialRequest::Invite(_) if !self.world.borrow().is_premium(id) => {
                const FREE: &str = "Only premium accounts can invite friends.";
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    session.write(|out| protocol::social_problem(out, SocialProblem::Other(FREE)));
                }
                return;
            }
            SocialRequest::Invite(other) => Deed::Invite(other),
            SocialRequest::Accept(other, group) => Deed::Accept(other, group),
            SocialRequest::Decline(other) => Deed::Decline(other),
            SocialRequest::Cancel(other) => Deed::Cancel(other),
            SocialRequest::Block(other) => Deed::Block(other),
            SocialRequest::Unblock(other) => Deed::Unblock(other),
            SocialRequest::Unfriend(other) => Deed::Unfriend(other),
            SocialRequest::Regroup(other, group) => Deed::Regroup(other, group),
            SocialRequest::Search(name) => Deed::Search(name),
            SocialRequest::ShowBadge(badge, shown) => {
                let badge = BADGES.iter().find(|known| known.id == badge);
                let Some(badge) = badge.and_then(|known| u8::try_from(known.id).ok()) else {
                    return;
                };
                Deed::ShowBadge(badge, shown)
            }
            SocialRequest::ShowTitle(number) => return self.choose_title(id, number),
            SocialRequest::SetRule(group, [characters, account, inspection]) => {
                let rule = Openness {
                    characters,
                    account,
                    inspection,
                };
                Deed::SetRule(group, rule)
            }
        };
        // One after the other, so that the last answer is the true one.
        if let Some(waiting) = self.socials.waiting.get_mut(&id) {
            if waiting.len() < MOST_WAITING {
                waiting.push_back(deed);
            }
            return;
        }
        self.socials.waiting.insert(id, VecDeque::new());
        self.begin_deed(id, deed);
    }

    fn begin_deed(&mut self, id: CreatureId, deed: Deed) {
        let asker = {
            let world = self.world.borrow();
            world.creature(id).and_then(|creature| {
                let account = creature.player()?.account;
                Some((account, creature.name.to_string()))
            })
        };
        if let Some(asker) = asker {
            let answer = self.storage.befriend(asker, deed);
            self.socials.done.spawn(async move { (id, answer.await) });
        }
    }

    pub(super) fn finish_deed(
        &mut self,
        done: Result<(CreatureId, Result<Social, LoadError>), tokio::task::JoinError>,
    ) {
        let (id, result) = match done {
            Ok(done) => done,
            Err(problem) => return error!("something about friends crashed: {problem}"),
        };
        match result {
            Ok(social) => {
                // Others have to know even if who did it has left.
                for circle in &social.circles {
                    self.redraw_circle(circle);
                }
                if let Some(notice) = social.notice {
                    self.give_notice(notice);
                }
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    let world = self.world.borrow();
                    for news in social.news {
                        show(session, &world, id, news);
                    }
                }
            }
            Err(problem) => {
                warn!("could not do something about friends: {problem}");
                if let Some(session) = self.clients.get().by_player.get_mut(&id) {
                    const LATER: &str = "This is not possible right now. Please try again later.";
                    session.write(|writer| {
                        protocol::social_problem(writer, SocialProblem::Other(LATER));
                    });
                }
            }
        }
        let next = self.socials.waiting.get_mut(&id).map(VecDeque::pop_front);
        match next {
            Some(Some(deed)) => self.begin_deed(id, deed),
            Some(None) => self.socials.forget(id),
            None => {}
        }
    }

    /// An account changed who may see it: that holds at once.
    pub(super) fn redraw_circle(&self, circle: &Circle) {
        let mut world = self.world.borrow_mut();
        let own = characters_of(&world, circle.account);
        for id in own {
            world.set_circle(
                id,
                circle.rule(0).inspection,
                circle.inspectors(),
                circle.hidden_badges.clone(),
            );
        }
        for (&id, session) in &mut self.clients.get().by_player {
            let viewer = world.creature(id).and_then(Creature::player);
            let Some(viewer) = viewer.map(|player| player.account) else {
                continue;
            };
            let shown = session.shown.values_mut();
            for shown in shown.filter(|shown| shown.account == circle.account) {
                shown.openness = circle.seen_by(viewer, shown.member.hides_account);
            }
        }
    }

    fn give_notice(&self, notice: Notice) {
        let (account, is_accepted) = match notice {
            Notice::Invited(account) => (account, false),
            Notice::Befriended(account) => (account, true),
        };
        let own = characters_of(&self.world.borrow(), account);
        let mut clients = self.clients.get();
        for id in own {
            if let Some(session) = clients.by_player.get_mut(&id) {
                session.write(|writer| protocol::social_notice(writer, is_accepted));
            }
        }
    }
}

fn characters_of(world: &World, account: u32) -> Vec<CreatureId> {
    let players = world.players();
    let own = players.filter(|(_, it)| it.player().is_some_and(|it| it.account == account));
    own.map(|(id, _)| id).collect()
}

/// A character that others may know to be in the world.
pub fn seen(world: &World, viewer: CreatureId, character: u32) -> Option<CreatureId> {
    present(world, character).filter(|&id| id == viewer || !world.is_hidden(id))
}

/// How a character looks, as it is now if it is in the world.
fn view<'a>(world: &'a World, viewer: CreatureId, member: &'a Member) -> MemberView<'a> {
    let small = |level| u16::try_from(level).unwrap_or(u16::MAX);
    let here = seen(world, viewer, member.character);
    let live = here.and_then(|id| Some((id, world.creature(id)?)));
    let live = live.and_then(|(id, creature)| Some((id, creature, creature.player()?)));
    let base = MemberView {
        character: member.character,
        name: &member.name,
        // ASSUMED(15.40): only who is in the world shows its title.
        title: "",
        vocation: title_case(Vocation::name_of(member.vocation)),
        world: &world.name,
        level: small(level_for_experience(member.experience)),
        outfit: outfit(member),
        is_main: member.is_main,
        is_here: false,
    };
    let Some((id, creature, player)) = live else {
        return base;
    };
    let title = world.title_of(id);
    MemberView {
        name: &creature.name,
        title: title.map_or("", |title| title.name_for(player.is_male)),
        vocation: title_case(Vocation::name_of(player.vocation)),
        level: small(player.level),
        outfit: creature.outfit,
        is_here: true,
        ..base
    }
}

pub fn outfit(member: &Member) -> Outfit {
    Outfit {
        look: member.look,
        colors: member.colors,
        addons: member.addons,
        ..Outfit::default()
    }
}

fn standing(world: &World, portrait: &Portrait) -> Standing {
    let facts = &portrait.facts;
    let premium = (facts.premium_bought, portrait.premium_until.into());
    let characters = facts.characters.iter().copied();
    Standing::new(world.unix_time(), facts.created_at, premium, characters)
}

/// Remembers that a client was shown a character.
fn note(session: &mut Session, account: u32, member: Member, openness: Openness) {
    if session.shown.len() >= MOST_KNOWN {
        session.shown.clear();
    }
    let shown = Shown {
        account,
        member,
        openness,
    };
    session.shown.insert(shown.member.character, shown);
}

fn show(session: &mut Session, world: &World, id: CreatureId, news: News) {
    match news {
        News::Friends(friends) => {
            let views: Vec<_> = friends
                .iter()
                .map(|it| (it.account, view(world, id, &it.main), it.group, it.since))
                .collect();
            session.write(|writer| protocol::social_friends(writer, &views));
            for friend in friends {
                note(session, friend.account, friend.main, friend.openness);
            }
        }
        News::Invitations(invitations) => {
            let views = invitations.iter().map(|it| InvitationView {
                is_received: it.is_received,
                account: it.account,
                name: &it.name,
                by: &it.by,
                at: it.at,
            });
            let views: Vec<_> = views.collect();
            session.write(|writer| protocol::social_invitations(writer, &views));
        }
        News::Blocked(blocked) => {
            session.write(|writer| protocol::social_blocked(writer, &blocked));
        }
        News::Badges(portrait) => {
            let standing = standing(world, &portrait);
            let views = BADGES.iter().map(|badge| {
                let owned = badge.is_owned(&standing, &portrait.given);
                let shown = owned && !badge.is_among(&portrait.hidden);
                (badge.id, badge.name, badge.description(), owned, shown)
            });
            let views: Vec<_> = views.collect();
            session.write(|writer| protocol::social_badges(writer, &views));
        }
        News::Rules(rules) => {
            let rules = rules.map(|rule| [rule.characters, rule.account, rule.inspection]);
            session.write(|writer| protocol::social_rules(writer, rules));
        }
        News::Found(found) => {
            let standing = standing(world, &found.portrait);
            let members: Vec<_> = found
                .members
                .iter()
                .map(|member| view(world, id, member))
                .collect();
            let about = found.openness.account.then(|| {
                let shown = BADGES.iter().filter(|badge| {
                    badge.is_owned(&standing, &found.portrait.given)
                        && !badge.is_among(&found.portrait.hidden)
                });
                AccountView {
                    is_here: characters_of(world, found.account)
                        .into_iter()
                        .any(|other| other == id || !world.is_hidden(other)),
                    last_login: u32::try_from(found.last_login).unwrap_or(u32::MAX),
                    is_premium: u64::from(found.portrait.premium_until) > world.unix_time(),
                    loyalty: standing.title(),
                    badges: shown.map(|badge| (badge.id, badge.name)).collect(),
                }
            });
            let shown = FoundAccount {
                account: found.account,
                is_known: found.is_known,
                is_blocked: found.is_blocked,
                about,
                members,
            };
            session.write(|writer| protocol::social_found(writer, &shown));
            for member in found.members {
                note(session, found.account, member, found.openness);
            }
        }
        News::NobodyFound => {
            session.write(|writer| protocol::social_problem(writer, SocialProblem::NobodyFound));
        }
        News::NoMainCharacter => {
            session
                .write(|writer| protocol::social_problem(writer, SocialProblem::NoMainCharacter));
        }
        News::Refused(text) => {
            session.write(|writer| protocol::social_problem(writer, SocialProblem::Other(text)));
        }
    }
}
