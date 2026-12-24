// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What is written on things: letters, books, signs and blackboards.

use kinetix_core::{Attribute, Attributes, Spot};

use crate::{
    Creature, CreatureId, GameEvent, ItemHandle, Look, Refusal, World,
    item::{ItemRef, Place},
};

/// What a player is shown to read, and perhaps to write.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Page {
    /// Tells it from others shown before.
    pub number: u32,
    pub look: Look,
    /// Most characters it takes, or what it has when nobody can write on it.
    pub limit: u16,
    pub text: Box<str>,
    pub writer: Box<str>,
    /// When it was written, as the client shows it.
    pub date: Box<str>,
}

/// What a player may write on.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Draft {
    number: u32,
    item: ItemHandle,
    limit: u16,
}

impl World {
    /// What a player wrote on an item another one sees, and who did.
    #[must_use]
    pub fn written_by_player(
        &self,
        id: CreatureId,
        spot: Spot,
        stack: u8,
        type_id: u16,
    ) -> Option<(Box<str>, Box<str>)> {
        if let Spot::Tile(position) = spot
            && !self.has_in_view(id, position)
        {
            return None;
        }
        // What came with the map was written by nobody.
        let ItemRef::Own(item) = self.pointed_item(&self.point(id, spot, stack, type_id)?)? else {
            return None;
        };
        let own = item.attributes()?;
        let [text, writer] =
            [Attributes::TEXT, Attributes::WRITTEN_BY].map(|name| own.text(name).unwrap_or(""));
        (!text.is_empty() && !writer.is_empty()).then(|| (text.into(), writer.into()))
    }

    /// Shows a player what is written on something it uses.
    pub(crate) fn read_item(
        &mut self,
        id: CreatureId,
        spot: Spot,
        stack: u8,
        type_id: u16,
    ) -> Result<(), Refusal> {
        let pointed = self.point(id, spot, stack, type_id);
        let pointed = pointed.ok_or(Refusal::NotPossible)?;
        let paper = self.types.paper(type_id).ok_or(Refusal::CannotUse)?;
        let item = self.pointed_item(&pointed).ok_or(Refusal::NotPossible)?;
        let look = item.look();
        let [text, writer] = [Attributes::TEXT, Attributes::WRITTEN_BY].map(|name| match item {
            ItemRef::Map(item) if name == Attributes::TEXT => item
                .details
                .and_then(|details| details.text.as_deref())
                .unwrap_or_default()
                .into(),
            ItemRef::Map(_) => Box::default(),
            ItemRef::Own(item) => item
                .attributes()
                .and_then(|own| own.text(name))
                .unwrap_or_default()
                .into(),
        });
        let written_at = match item {
            ItemRef::Own(item) => item
                .attributes()
                .and_then(|own| own.number(Attributes::WRITTEN_AT)),
            ItemRef::Map(_) => None,
        };
        let date = written_at.and_then(|at| u64::try_from(at).ok());
        let date = date.filter(|&at| at > 0).map(date_of).unwrap_or_default();
        // Only what may be written on needs a life of its own.
        let draft = if paper.writable {
            let item = self.hold(&pointed).ok_or(Refusal::NotPossible)?;
            Some((item, paper.limit))
        } else {
            None
        };
        let page = Page {
            number: 0,
            look,
            limit: 0,
            text,
            writer,
            date: date.into(),
        };
        self.show_page(id, page, draft);
        Ok(())
    }

    /// Shows a text as if it was written on an item of a type.
    pub fn show_text(&mut self, id: CreatureId, type_id: u16, text: &str) {
        let look = Look {
            type_id,
            count: 1,
            ..Look::default()
        };
        let page = Page {
            number: 0,
            look,
            limit: 0,
            text: text.into(),
            writer: Box::default(),
            date: Box::default(),
        };
        self.show_page(id, page, None);
    }

    fn show_page(&mut self, id: CreatureId, mut page: Page, draft: Option<(ItemHandle, u16)>) {
        let Some(player) = self.creature_mut(id).and_then(Creature::player_mut) else {
            return;
        };
        player.pages_shown = player.pages_shown.wrapping_add(1);
        page.number = player.pages_shown;
        let length = u16::try_from(page.text.chars().count()).unwrap_or(u16::MAX);
        page.limit = draft.map_or(length, |(_, limit)| limit);
        player.draft = draft.map(|(item, limit)| Draft {
            number: page.number,
            item,
            limit,
        });
        self.emit(GameEvent::PageShown {
            id,
            page: Box::new(page),
        });
    }

    /// Writes on the page a player was shown last.
    ///
    /// # Errors
    /// Fails if that is another one, if it is out of reach by now or if the
    /// text does not fit.
    pub fn write_page(&mut self, id: CreatureId, number: u32, text: &str) -> Result<(), Refusal> {
        let player = self.creature_mut(id).and_then(Creature::player_mut);
        let player = player.ok_or(Refusal::NotPossible)?;
        let draft = player.draft.filter(|draft| draft.number == number);
        let draft = draft.ok_or(Refusal::NotPossible)?;
        player.draft = None;
        let name: Box<str> = self
            .creature(id)
            .ok_or(Refusal::NotPossible)?
            .name
            .as_ref()
            .into();
        if text.chars().count() > draft.limit.into() {
            return Err(Refusal::NotPossible);
        }
        let place = self.whereabouts(draft.item).ok_or(Refusal::NotPossible)?;
        match self.items.root(place) {
            Place::Ground(position) => {
                self.reach(id, Spot::Tile(position))?;
                if !self.may_come_in(id, position) {
                    return Err(Refusal::NotInvited);
                }
            }
            _ if self.keeper(place) == Some(id) => {}
            _ => return Err(Refusal::NotPossible),
        }
        let item = self.item_of(draft.item).ok_or(Refusal::NotPossible)?;
        let type_id = item.type_id();
        // It may have become something else while the player was writing.
        let paper = self.types.paper(type_id).filter(|paper| paper.writable);
        let becomes = paper.ok_or(Refusal::NotPossible)?.becomes;
        let before = item
            .attributes()
            .and_then(|own| own.text(Attributes::TEXT))
            .unwrap_or_default();
        if before == text {
            return Ok(());
        }
        let now = i64::try_from(self.unix_time()).unwrap_or(i64::MAX);
        let is_empty = text.is_empty();
        for (attribute, value) in [
            (Attributes::TEXT, Attribute::Text(text.into())),
            (Attributes::WRITTEN_BY, Attribute::Text(name)),
            (Attributes::WRITTEN_AT, Attribute::Number(now)),
        ] {
            self.set_attribute(draft.item, attribute, (!is_empty).then_some(value));
        }
        if let Some(into) = becomes {
            self.become_type(draft.item, into, None)?;
        }
        Ok(())
    }
}

/// Unix time as "2026-12-24 08:05:09", in universal time.
fn date_of(unix: u64) -> String {
    const DAY: u64 = 86_400;
    let (days, seconds) = (unix / DAY, unix % DAY);
    // Years that begin in March end with the leap day, which makes every
    // month start at a regular distance.
    let days = days + 719_468;
    let (era, of_era) = (days / 146_097, days % 146_097);
    let year = (of_era - of_era / 1_460 + of_era / 36_524 - of_era / 146_096) / 365;
    let of_year = of_era - (365 * year + year / 4 - year / 100);
    let month = (5 * of_year + 2) / 153;
    let day = of_year - (153 * month + 2) / 5 + 1;
    let (month, next) = if month < 10 {
        (month + 3, 0)
    } else {
        (month - 9, 1)
    };
    let year = year + era * 400 + next;
    let (hour, minute, second) = (seconds / 3_600, seconds / 60 % 60, seconds % 60);
    format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_follow_the_calendar() {
        for (unix, date) in [
            (0, "1970-01-01 00:00:00"),
            (951_782_400, "2000-02-29 00:00:00"),
            (1_798_113_909, "2026-12-24 12:05:09"),
            (4_107_542_399, "2100-02-28 23:59:59"),
        ] {
            assert_eq!(date_of(unix), date);
        }
    }
}
