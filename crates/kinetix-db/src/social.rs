// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Friendships between accounts and what each one lets the others see.
//!
//! What a player asks is done here from beginning to end, as nothing of it
//! belongs to the world: the answer tells what to show.

use sqlx::{AssertSqlSafe, MySql, MySqlConnection, Row, Transaction, mysql::MySqlRow};

use crate::{AccountFacts, Database, account, character::number, website};

/// Groups an account may put a friend in.
const GROUPS: std::ops::RangeInclusive<u8> = 1..=3;
const FRIENDS: u8 = 2;
/// ASSUMED(15.40): nothing tells how many friends, invitations or blocked
/// accounts there may be; this only keeps the lists from growing for ever.
const MOST: usize = 500;

/// What someone may see of an account.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Openness {
    pub characters: bool,
    pub account: bool,
    /// Whether it may look at what they wear.
    pub inspection: bool,
}

impl Openness {
    pub const FULL: Self = Self::of(true, true, true);

    const fn of(characters: bool, account: bool, inspection: bool) -> Self {
        Self {
            characters,
            account,
            inspection,
        }
    }

    const fn or(self, other: Self) -> Self {
        Self::of(
            self.characters || other.characters,
            self.account || other.account,
            self.inspection || other.inspection,
        )
    }
}

/// Until the account changes them: everyone else, contacts, friends and close
/// friends.
/// ASSUMED(15.40): those of Canary, as the client only shows them.
const RULES: [Openness; 4] = [
    Openness::of(false, false, false),
    Openness::of(true, false, true),
    Openness::FULL,
    Openness::FULL,
];

/// Who an account lets see what.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Circle {
    pub account: u32,
    /// For everyone else and for each group.
    pub rules: [Openness; 4],
    /// Friends with their group.
    pub friends: Vec<(u32, u8)>,
    /// Numbers of those it keeps to itself.
    pub hidden_badges: Vec<u8>,
}

impl Default for Circle {
    fn default() -> Self {
        Self {
            account: 0,
            rules: RULES,
            friends: Vec::new(),
            hidden_badges: Vec::new(),
        }
    }
}

impl Circle {
    /// What another account may see. Nobody sees less than everyone does.
    #[must_use]
    pub fn toward(&self, other: u32) -> Openness {
        if other == self.account {
            return Openness::FULL;
        }
        let friend = self.friends.iter().find(|friend| friend.0 == other);
        self.rule(friend.map_or(0, |friend| friend.1))
    }

    /// The same, about a character that may keep secret whose it is.
    #[must_use]
    pub fn seen_by(&self, other: u32, hides_account: bool) -> Openness {
        let whole = self.toward(other);
        let told = !hides_account || other == self.account;
        Openness::of(
            whole.characters && told,
            whole.account && told,
            whole.inspection,
        )
    }

    #[must_use]
    pub fn rule(&self, group: u8) -> Openness {
        let own = self.rules.get(usize::from(group)).copied();
        own.unwrap_or_default().or(self.rules[0])
    }

    /// Friends who may look at what the characters wear.
    #[must_use]
    pub fn inspectors(&self) -> Vec<u32> {
        let friends = self.friends.iter();
        let allowed = friends.filter(|friend| self.rule(friend.1).inspection);
        allowed.map(|friend| friend.0).collect()
    }
}

/// A character of an account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Member {
    pub character: u32,
    pub name: String,
    pub vocation: u8,
    pub experience: u64,
    pub last_login: u64,
    pub look: u16,
    pub colors: [u8; 4],
    pub addons: u8,
    pub is_main: bool,
    /// The website does not show it.
    pub is_hidden: bool,
    /// The website shows it, but not whose it is.
    pub hides_account: bool,
}

/// What a player does in the window.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    Friends,
    Invitations,
    Blocked,
    Badges,
    Rules,
    Invite(u32),
    Accept(u32, u8),
    Decline(u32),
    Cancel(u32),
    Block(u32),
    Unblock(u32),
    Unfriend(u32),
    Regroup(u32, u8),
    Search(String),
    ShowBadge(u8, bool),
    SetRule(u8, Openness),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Friendship {
    pub account: u32,
    pub group: u8,
    pub since: u32,
    pub main: Member,
    pub openness: Openness,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invitation {
    /// Whether it came from the other account.
    pub is_received: bool,
    pub account: u32,
    /// Main character of the other account.
    pub name: String,
    /// The character that sent it.
    pub by: String,
    pub at: u32,
}

/// What is known about an account.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Portrait {
    pub facts: AccountFacts,
    pub premium_until: u32,
    /// Names of the badges it was given, as they are kept.
    pub given: Vec<String>,
    /// Numbers of those it does not show.
    pub hidden: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Found {
    pub account: u32,
    /// A friend already, or invited by one of them.
    pub is_known: bool,
    pub is_blocked: bool,
    pub openness: Openness,
    /// Those that may be told of.
    pub members: Vec<Member>,
    pub last_login: u64,
    pub portrait: Portrait,
}

/// What to show who asked.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum News {
    Friends(Vec<Friendship>),
    Invitations(Vec<Invitation>),
    /// Account, main character and since when.
    Blocked(Vec<(u32, String, u32)>),
    Badges(Portrait),
    Rules([Openness; 4]),
    Found(Box<Found>),
    NobodyFound,
    NoMainCharacter,
    Refused(&'static str),
}

/// What another account has to know.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Notice {
    Invited(u32),
    Befriended(u32),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Social {
    pub news: Vec<News>,
    pub notice: Option<Notice>,
    /// Accounts that changed who may see them.
    pub circles: Vec<Circle>,
}

impl Social {
    fn refuse(text: &'static str) -> Self {
        News::Refused(text).into()
    }
}

impl From<News> for Social {
    fn from(news: News) -> Self {
        Self {
            news: vec![news],
            ..Self::default()
        }
    }
}

/// Who asks: the account, and the name of its character.
pub type Asker = (u32, String);

pub(crate) async fn act(
    database: &Database,
    (own, name): &Asker,
    deed: Deed,
) -> Result<Social, sqlx::Error> {
    let own = *own;
    let mut transaction = database.game.begin().await?;
    let connection = &mut transaction;
    let social = match deed {
        Deed::Friends => friends(database, connection, own).await?.into(),
        Deed::Invitations => invitations(database, connection, own).await?.into(),
        Deed::Blocked => blocked(database, connection, own).await?.into(),
        Deed::Badges => News::Badges(portrait(database, connection, own).await?).into(),
        Deed::Rules => rules(connection, own).await?,
        Deed::Search(name) => search(database, connection, own, &name).await?,
        Deed::Invite(other) => invite(database, connection, (own, name), other).await?,
        Deed::Accept(other, group) => accept(database, connection, own, other, group).await?,
        Deed::Decline(other) | Deed::Cancel(other) => {
            let (from, to) = match deed {
                Deed::Decline(_) => (other, own),
                _ => (own, other),
            };
            forget_invitation(connection, from, to).await?;
            invitations(database, connection, own).await?.into()
        }
        Deed::Block(other) => block(database, connection, own, other).await?,
        Deed::Unblock(other) => {
            run(
                connection,
                "DELETE FROM blocked_accounts WHERE account_id = ? AND blocked_id = ?",
                &[own, other],
            )
            .await?;
            blocked(database, connection, own).await?.into()
        }
        Deed::Unfriend(other) => {
            for (one, other) in [(own, other), (other, own)] {
                run(
                    connection,
                    "DELETE FROM friendships WHERE account_id = ? AND friend_id = ?",
                    &[one, other],
                )
                .await?;
            }
            Social {
                circles: vec![
                    circle(connection, own).await?,
                    circle(connection, other).await?,
                ],
                ..friends(database, connection, own).await?.into()
            }
        }
        Deed::Regroup(_, group) if !GROUPS.contains(&group) => {
            Social::refuse("Invalid friend group.")
        }
        Deed::Regroup(other, group) => {
            run(
                connection,
                "UPDATE friendships SET in_group = ? WHERE account_id = ? AND friend_id = ?",
                &[group.into(), own, other],
            )
            .await?;
            Social {
                circles: vec![circle(connection, own).await?],
                ..friends(database, connection, own).await?.into()
            }
        }
        Deed::ShowBadge(badge, shown) => {
            let change = if shown {
                "DELETE FROM hidden_badges WHERE account_id = ? AND badge = ?"
            } else {
                "INSERT IGNORE INTO hidden_badges (account_id, badge) VALUES (?, ?)"
            };
            run(connection, change, &[own, badge.into()]).await?;
            let portrait = portrait(database, connection, own).await?;
            Social {
                circles: vec![circle(connection, own).await?],
                ..News::Badges(portrait).into()
            }
        }
        Deed::SetRule(group, rule) => {
            if usize::from(group) >= RULES.len() {
                return Ok(Social::default());
            }
            run(
                connection,
                "REPLACE INTO friendship_rules (account_id, of_group, shows_characters, \
                 shows_account, allows_inspection) VALUES (?, ?, ?, ?, ?)",
                &[
                    own,
                    group.into(),
                    rule.characters.into(),
                    rule.account.into(),
                    rule.inspection.into(),
                ],
            )
            .await?;
            let circle = circle(connection, own).await?;
            Social {
                circles: vec![circle],
                ..rules(connection, own).await?
            }
        }
    };
    transaction.commit().await?;
    Ok(social)
}

type Work = Transaction<'static, MySql>;

async fn run(connection: &mut Work, text: &'static str, values: &[u32]) -> Result<(), sqlx::Error> {
    let mut query = sqlx::query(text);
    for value in values {
        query = query.bind(value);
    }
    query.execute(&mut **connection).await?;
    Ok(())
}

async fn exists(
    connection: &mut Work,
    text: &'static str,
    one: u32,
    other: u32,
) -> Result<bool, sqlx::Error> {
    let found = sqlx::query(text).bind(one).bind(other);
    Ok(found.fetch_optional(&mut **connection).await?.is_some())
}

async fn are_friends(connection: &mut Work, one: u32, other: u32) -> Result<bool, sqlx::Error> {
    let text = "SELECT 1 FROM friendships WHERE account_id = ? AND friend_id = ?";
    exists(connection, text, one, other).await
}

async fn is_invited(connection: &mut Work, from: u32, to: u32) -> Result<bool, sqlx::Error> {
    let text = "SELECT 1 FROM friendship_invitations WHERE from_account_id = ? \
                AND to_account_id = ?";
    exists(connection, text, from, to).await
}

async fn is_blocked(connection: &mut Work, by: u32, other: u32) -> Result<bool, sqlx::Error> {
    let text = "SELECT 1 FROM blocked_accounts WHERE account_id = ? AND blocked_id = ?";
    exists(connection, text, by, other).await
}

async fn forget_invitation(connection: &mut Work, from: u32, to: u32) -> Result<(), sqlx::Error> {
    run(
        connection,
        "DELETE FROM friendship_invitations WHERE from_account_id = ? AND to_account_id = ?",
        &[from, to],
    )
    .await
}

pub(crate) async fn circle(
    connection: &mut MySqlConnection,
    account: u32,
) -> Result<Circle, sqlx::Error> {
    let mut circle = Circle {
        account,
        ..Circle::default()
    };
    type Row = (u8, bool, bool, bool);
    let own: Vec<Row> = sqlx::query_as(
        "SELECT of_group, shows_characters, shows_account, allows_inspection \
         FROM friendship_rules WHERE account_id = ?",
    )
    .bind(account)
    .fetch_all(&mut *connection)
    .await?;
    for (group, characters, shown, inspection) in own {
        if let Some(rule) = circle.rules.get_mut(usize::from(group)) {
            *rule = Openness::of(characters, shown, inspection);
        }
    }
    circle.friends =
        sqlx::query_as("SELECT friend_id, in_group FROM friendships WHERE account_id = ?")
            .bind(account)
            .fetch_all(&mut *connection)
            .await?;
    circle.hidden_badges =
        sqlx::query_scalar("SELECT badge FROM hidden_badges WHERE account_id = ?")
            .bind(account)
            .fetch_all(connection)
            .await?;
    Ok(circle)
}

async fn rules(connection: &mut Work, own: u32) -> Result<Social, sqlx::Error> {
    let circle = circle(connection, own).await?;
    let rules = [0, 1, 2, 3].map(|group| circle.rule(group));
    Ok(News::Rules(rules).into())
}

/// The characters of an account, the main one first. Those that already
/// played here are told as they are now, not as the old database had them.
async fn members(database: &Database, account: u32) -> Result<Vec<Member>, sqlx::Error> {
    let game = &*database.game_name;
    let options = website::options(&database.website).await?;
    let query = format!(
        "SELECT p.id, COALESCE(c.name, p.name) AS name, \
         COALESCE(c.vocation, p.vocation) AS vocation, \
         COALESCE(c.experience, p.experience) AS experience, \
         GREATEST(COALESCE(TIMESTAMPDIFF(SECOND, '1970-01-01', c.last_login_at), 0), \
         p.lastlogin) AS last_login, \
         COALESCE(c.look, p.looktype) AS look, COALESCE(c.look_head, p.lookhead) AS head, \
         COALESCE(c.look_body, p.lookbody) AS body, COALESCE(c.look_legs, p.looklegs) AS legs, \
         COALESCE(c.look_feet, p.lookfeet) AS feet, \
         COALESCE(c.look_addons, p.lookaddons) AS addons, \
         COALESCE(o.main, 0) AS main, COALESCE(o.hidden, 0) AS hidden, \
         COALESCE(o.hide_account, 0) AS hide_account FROM players p \
         LEFT JOIN {game}.characters c ON c.id = p.id \
         LEFT JOIN {options} o ON o.player_id = p.id \
         WHERE p.account_id = ? AND p.deletion = 0 ORDER BY main DESC, experience DESC, p.id"
    );
    let rows = sqlx::query(AssertSqlSafe(query))
        .bind(account)
        .fetch_all(&database.website)
        .await?;
    let member = |row: &MySqlRow| {
        let is = |name| Ok::<_, sqlx::Error>(number::<i64>(row, name)? != 0);
        Ok(Member {
            character: number(row, "id")?,
            name: row.try_get("name")?,
            vocation: number(row, "vocation")?,
            experience: number(row, "experience")?,
            last_login: number(row, "last_login")?,
            look: number(row, "look")?,
            colors: [
                number(row, "head")?,
                number(row, "body")?,
                number(row, "legs")?,
                number(row, "feet")?,
            ],
            addons: number(row, "addons")?,
            is_main: false,
            is_hidden: is("hidden")?,
            hides_account: is("hide_account")?,
        })
    };
    let members = rows.iter().map(member);
    let mut members = members.collect::<Result<Vec<_>, sqlx::Error>>()?;
    // The one chosen, or else the best. Who is hidden never stands for them.
    if let Some(main) = members.iter_mut().find(|member| !member.is_hidden) {
        main.is_main = true;
    }
    Ok(members)
}

async fn main_of(database: &Database, account: u32) -> Result<Option<Member>, sqlx::Error> {
    let members = members(database, account).await?;
    Ok(members.into_iter().find(|member| member.is_main))
}

async fn friends(
    database: &Database,
    connection: &mut Work,
    own: u32,
) -> Result<News, sqlx::Error> {
    let rows: Vec<(u32, u8, u32)> = sqlx::query_as(
        "SELECT friend_id, in_group, since FROM friendships WHERE account_id = ? \
         ORDER BY friend_id",
    )
    .bind(own)
    .fetch_all(&mut **connection)
    .await?;
    let mut friends = Vec::with_capacity(rows.len());
    for (account, group, since) in rows {
        // An account without characters has nothing to show.
        if let Some(main) = main_of(database, account).await? {
            let circle = circle(connection, account).await?;
            friends.push(Friendship {
                account,
                group,
                since,
                openness: circle.seen_by(own, main.hides_account),
                main,
            });
        }
    }
    Ok(News::Friends(friends))
}

async fn invitations(
    database: &Database,
    connection: &mut Work,
    own: u32,
) -> Result<News, sqlx::Error> {
    let rows: Vec<(u32, u32, String, u32)> = sqlx::query_as(
        "SELECT from_account_id, to_account_id, character_name, at FROM friendship_invitations \
         WHERE from_account_id = ? OR to_account_id = ? ORDER BY at",
    )
    .bind(own)
    .bind(own)
    .fetch_all(&mut **connection)
    .await?;
    let mut invitations = Vec::with_capacity(rows.len());
    for (from, to, by, at) in rows {
        let is_received = to == own;
        let account = if is_received { from } else { to };
        if let Some(main) = main_of(database, account).await? {
            invitations.push(Invitation {
                is_received,
                account,
                name: main.name,
                by,
                at,
            });
        }
    }
    Ok(News::Invitations(invitations))
}

async fn blocked(
    database: &Database,
    connection: &mut Work,
    own: u32,
) -> Result<News, sqlx::Error> {
    let rows: Vec<(u32, u32)> =
        sqlx::query_as("SELECT blocked_id, at FROM blocked_accounts WHERE account_id = ?")
            .bind(own)
            .fetch_all(&mut **connection)
            .await?;
    let mut blocked = Vec::with_capacity(rows.len());
    for (account, at) in rows {
        let main = main_of(database, account).await?;
        blocked.push((account, main.map_or_else(String::new, |main| main.name), at));
    }
    Ok(News::Blocked(blocked))
}

async fn invite(
    database: &Database,
    connection: &mut Work,
    (own, name): (u32, &str),
    other: u32,
) -> Result<Social, sqlx::Error> {
    if other == own {
        return Ok(Social::refuse("You cannot invite your own account."));
    }
    if main_of(database, own).await?.is_none() {
        return Ok(News::NoMainCharacter.into());
    }
    if main_of(database, other).await?.is_none() {
        let text = "Only accounts with a main character can be invited as friends.";
        return Ok(Social::refuse(text));
    }
    let refusal = if are_friends(connection, own, other).await? {
        "This account is already on your friend list."
    } else if is_invited(connection, own, other).await? {
        "You have already invited this account."
    } else if is_invited(connection, other, own).await? {
        "This account has already invited you. Accept the invitation instead."
    } else if is_blocked(connection, own, other).await? {
        "Remove this account from your blacklist first."
    } else if is_full(
        connection,
        "SELECT COUNT(*) FROM friendship_invitations WHERE from_account_id = ?",
        own,
    )
    .await?
    {
        "You have too many open invitations."
    } else {
        ""
    };
    if !refusal.is_empty() {
        return Ok(Social::refuse(refusal));
    }
    // Who blocked the account is not told of the invitation, nor is the
    // account told of being blocked.
    let mut notice = None;
    if !is_blocked(connection, other, own).await? {
        sqlx::query(
            "INSERT IGNORE INTO friendship_invitations (from_account_id, to_account_id, \
             character_name, at) VALUES (?, ?, ?, UNIX_TIMESTAMP())",
        )
        .bind(own)
        .bind(other)
        .bind(name)
        .execute(&mut **connection)
        .await?;
        notice = Some(Notice::Invited(other));
    }
    Ok(Social {
        notice,
        ..invitations(database, connection, own).await?.into()
    })
}

async fn is_full(
    connection: &mut Work,
    count: &'static str,
    own: u32,
) -> Result<bool, sqlx::Error> {
    let count: i64 = sqlx::query_scalar(count)
        .bind(own)
        .fetch_one(&mut **connection)
        .await?;
    Ok(usize::try_from(count).unwrap_or(0) >= MOST)
}

async fn accept(
    database: &Database,
    connection: &mut Work,
    own: u32,
    other: u32,
    group: u8,
) -> Result<Social, sqlx::Error> {
    if !GROUPS.contains(&group) {
        return Ok(Social::refuse("Invalid friend group."));
    }
    // It may have been taken back meanwhile.
    if !is_invited(connection, other, own).await? {
        return Ok(invitations(database, connection, own).await?.into());
    }
    let count = "SELECT COUNT(*) FROM friendships WHERE account_id = ?";
    if is_full(connection, count, own).await? || is_full(connection, count, other).await? {
        return Ok(Social::refuse("There are too many friends on a list."));
    }
    // ASSUMED(15.40): the other side begins as a friend.
    for (one, two, group) in [(own, other, group), (other, own, FRIENDS)] {
        run(
            connection,
            "INSERT IGNORE INTO friendships (account_id, friend_id, in_group, since) \
             VALUES (?, ?, ?, UNIX_TIMESTAMP())",
            &[one, two, group.into()],
        )
        .await?;
        forget_invitation(connection, one, two).await?;
    }
    Ok(Social {
        news: vec![
            friends(database, connection, own).await?,
            invitations(database, connection, own).await?,
        ],
        notice: Some(Notice::Befriended(other)),
        circles: vec![
            circle(connection, own).await?,
            circle(connection, other).await?,
        ],
    })
}

async fn block(
    database: &Database,
    connection: &mut Work,
    own: u32,
    other: u32,
) -> Result<Social, sqlx::Error> {
    if other == own {
        let text = "You cannot add your own account to the blacklist.";
        return Ok(Social::refuse(text));
    }
    if main_of(database, other).await?.is_none() {
        return Ok(News::NobodyFound.into());
    }
    let count = "SELECT COUNT(*) FROM blocked_accounts WHERE account_id = ?";
    if is_full(connection, count, own).await? {
        return Ok(Social::refuse("Your blacklist is full."));
    }
    run(
        connection,
        "INSERT IGNORE INTO blocked_accounts (account_id, blocked_id, at) \
         VALUES (?, ?, UNIX_TIMESTAMP())",
        &[own, other],
    )
    .await?;
    forget_invitation(connection, other, own).await?;
    Ok(Social {
        news: vec![
            invitations(database, connection, own).await?,
            blocked(database, connection, own).await?,
        ],
        ..Social::default()
    })
}

async fn portrait(
    database: &Database,
    connection: &mut Work,
    account: u32,
) -> Result<Portrait, sqlx::Error> {
    let premium = sqlx::query("SELECT lastday FROM accounts WHERE id = ?")
        .bind(account)
        .fetch_optional(&database.website)
        .await?;
    let premium_until = premium.map_or(Ok(0), |row| number(&row, "lastday"))?;
    let given = sqlx::query_scalar(
        "SELECT DISTINCT kept.name FROM character_data AS kept \
         JOIN characters AS own ON own.id = kept.character_id \
         WHERE own.account_id = ? AND kept.name LIKE 'badges.unlocked.%'",
    )
    .bind(account)
    .fetch_all(&mut **connection)
    .await?;
    let hidden = sqlx::query_scalar("SELECT badge FROM hidden_badges WHERE account_id = ?")
        .bind(account)
        .fetch_all(&mut **connection)
        .await?;
    Ok(Portrait {
        facts: account::facts(database, account).await?,
        premium_until,
        given,
        hidden,
    })
}

async fn search(
    database: &Database,
    connection: &mut Work,
    own: u32,
    name: &str,
) -> Result<Social, sqlx::Error> {
    let row = sqlx::query("SELECT id, account_id FROM players WHERE name = ? AND deletion = 0")
        .bind(name.trim())
        .fetch_optional(&database.website)
        .await?;
    let Some(row) = row else {
        return Ok(News::NobodyFound.into());
    };
    let (searched, account): (u32, u32) = (number(&row, "id")?, number(&row, "account_id")?);
    let mut members = members(database, account).await?;
    members.retain(|member| !member.is_hidden);
    let found = members.iter().find(|member| member.character == searched);
    // The website keeps some to itself, and so does this.
    let Some(hides_account) = found.map(|member| member.hides_account) else {
        return Ok(News::NobodyFound.into());
    };
    let openness = circle(connection, account).await?;
    let openness = openness.seen_by(own, hides_account);
    let last_login = members.iter().map(|member| member.last_login).max();
    // ASSUMED(15.40): the main one can still be seen, as it is who gets the
    // invitation. Not when it is the account that is to be kept secret.
    members.retain(|member| {
        openness.characters || member.character == searched || member.is_main && !hides_account
    });
    let found = Found {
        account,
        is_known: are_friends(connection, own, account).await?
            || is_invited(connection, own, account).await?
            || is_invited(connection, account, own).await?,
        is_blocked: is_blocked(connection, own, account).await?,
        openness,
        members,
        last_login: last_login.unwrap_or(0),
        portrait: portrait(database, connection, account).await?,
    };
    Ok(News::Found(Box::new(found)).into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nobody_sees_less_than_everyone() {
        let mut circle = Circle {
            account: 1,
            friends: vec![(2, 1), (3, 3)],
            ..Circle::default()
        };
        assert_eq!(circle.toward(1), Openness::FULL);
        assert_eq!(circle.toward(2), Openness::of(true, false, true));
        assert_eq!(circle.toward(9), Openness::default());
        assert_eq!(circle.inspectors(), [2, 3]);
        circle.rules[1] = Openness::default();
        circle.rules[0].account = true;
        assert_eq!(circle.toward(2), Openness::of(false, true, false));
        assert_eq!(circle.inspectors(), [3]);
    }
}
