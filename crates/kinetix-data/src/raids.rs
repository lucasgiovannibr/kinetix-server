// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids: what comes to a place, how often, for how long and with which
//! warnings. A file has those of a region.

use std::{collections::HashMap, str::FromStr};

use kinetix_core::{MAX_FLOOR, Position};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use thiserror::Error;

const HOUR: u32 = 60 * 60;
pub const DAY: u32 = 24 * HOUR;
/// Most monsters of one kind in a wave, against a slip in a file.
const MOST: u32 = 1000;
const LONGEST_WAIT: u32 = 366;

#[derive(Debug, Error)]
#[error("invalid raid file at byte {position}: {reason}")]
pub struct RaidsError {
    position: u64,
    reason: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raid {
    pub name: Box<str>,
    pub rhythm: Rhythm,
    /// Seconds from its start until the monsters still there go away.
    pub lasts: u32,
    /// The first ones first.
    pub steps: Vec<Step>,
}

/// How often a raid comes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rhythm {
    /// Only when someone calls it.
    Called,
    /// From this many to this many days after it last came.
    Days { least: u32, most: u32 },
    /// Every so many hours, counted from the server save.
    Hours(u32),
}

impl Raid {
    /// Whether players are told about it. The others come in secret.
    #[must_use]
    pub fn is_announced(&self) -> bool {
        let mut steps = self.steps.iter();
        steps.any(|step| matches!(step.what, Happening::Warning { .. }))
    }
}

/// Something that happens in a raid.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Step {
    /// Seconds after the raid starts.
    pub after: u32,
    pub what: Happening,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happening {
    /// Every player is told this.
    Warning(Box<str>),
    /// Monsters come together to one of the areas, which go from corner to
    /// corner.
    Wave {
        areas: Vec<(Position, Position)>,
        monsters: Vec<Band>,
    },
}

/// Some monsters of a kind.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Band {
    pub name: Box<str>,
    pub least: u32,
    pub most: u32,
}

/// Reads the raids of a file.
///
/// # Errors
/// Fails on malformed XML, on what the server does not know and on a missing
/// or impossible value.
pub fn read(text: &str) -> Result<Vec<Raid>, RaidsError> {
    let mut raids: Vec<Raid> = Vec::new();
    // Whether the tags read now are inside of a raid, and of a wave.
    let (mut in_raid, mut in_wave) = (false, false);
    visit(text, |tag| {
        let tag = match tag {
            Tag::Open(tag) => tag,
            Tag::Close("raid") => {
                in_raid = false;
                return raids.last_mut().map_or(Ok(()), finish);
            }
            Tag::Close(name) => {
                in_wave &= name != "wave";
                return Ok(());
            }
        };
        let values = values(tag)?;
        let name = tag.name();
        if name.as_ref() == "raids" && !in_raid {
            return Ok(());
        }
        if name.as_ref() == "raid" && !in_raid {
            in_raid = true;
            raids.push(raid(&values)?);
            return Ok(());
        }
        let unknown = || format!("{:?} has no place here", name.as_ref());
        let raid = raids.last_mut().filter(|_| in_raid).ok_or_else(unknown)?;
        match (name.as_ref(), in_wave) {
            ("warning", false) => raid.steps.push(Step {
                after: time(needed(&values, "at")?)?,
                what: Happening::Warning(needed(&values, "text")?.as_str().into()),
            }),
            ("wave", false) => {
                in_wave = true;
                raid.steps.push(Step {
                    after: time(needed(&values, "at")?)?,
                    what: Happening::Wave {
                        areas: Vec::new(),
                        monsters: Vec::new(),
                    },
                });
            }
            (inside @ ("area" | "monster"), true) => {
                if let Some(Happening::Wave { areas, monsters }) =
                    raid.steps.last_mut().map(|step| &mut step.what)
                {
                    match inside {
                        "area" => areas.push(area(&values)?),
                        _ => monsters.push(band(&values)?),
                    }
                }
            }
            _ => return Err(unknown()),
        }
        Ok(())
    })?;
    Ok(raids)
}

fn raid(values: &HashMap<String, String>) -> Result<Raid, String> {
    let rhythm = values.get("every").map_or(Ok(Rhythm::Called), |text| {
        rhythm(text).ok_or_else(|| format!("every is like \"15-30 days\" or \"3 hours\": {text:?}"))
    });
    let name = needed(values, "name")?;
    if name.is_empty() {
        return Err("a raid needs a name".into());
    }
    Ok(Raid {
        name: name.as_str().into(),
        rhythm: rhythm?,
        lasts: time(needed(values, "lasts")?)?,
        steps: Vec::new(),
    })
}

/// Checks a raid that was read to the end.
fn finish(raid: &mut Raid) -> Result<(), String> {
    // Those at the same time stay as they were written.
    raid.steps.sort_by_key(|step| step.after);
    let is_empty = |step: &Step| {
        matches!(&step.what, Happening::Wave { areas, monsters }
            if areas.is_empty() || monsters.is_empty())
    };
    if raid.steps.iter().any(is_empty) {
        return Err(format!("{}: a wave needs an area and monsters", raid.name));
    }
    match raid.steps.last() {
        Some(last) if last.after < raid.lasts => Ok(()),
        Some(_) => Err(format!("{}: it ends before its last step", raid.name)),
        None => Err(format!("{}: nothing happens in it", raid.name)),
    }
}

fn rhythm(text: &str) -> Option<Rhythm> {
    let (amount, unit) = text.trim().split_once(' ')?;
    match unit {
        "days" => {
            let (least, most) = amount.split_once('-').unwrap_or((amount, amount));
            let (least, most) = (least.parse().ok()?, most.parse().ok()?);
            (1 <= least && least <= most && most <= LONGEST_WAIT)
                .then_some(Rhythm::Days { least, most })
        }
        "hours" => {
            let hours = amount.parse().ok()?;
            (1..=24).contains(&hours).then_some(Rhythm::Hours(hours))
        }
        _ => None,
    }
}

/// Reads "minutes:seconds" or "hours:minutes:seconds".
fn time(text: &str) -> Result<u32, String> {
    let parts: Option<Vec<u32>> = text.split(':').map(|part| part.parse().ok()).collect();
    let seconds = match parts.as_deref() {
        Some(&[minutes, seconds @ 0..60]) => minutes.checked_mul(60).map(|it| it + seconds),
        Some(&[hours @ 0..=48, minutes @ 0..60, seconds @ 0..60]) => {
            Some(hours * HOUR + minutes * 60 + seconds)
        }
        _ => None,
    };
    seconds
        .filter(|&seconds| seconds <= 2 * DAY)
        .ok_or_else(|| format!("invalid time {text:?}"))
}

/// An amount is "5" or "2-5".
fn band(values: &HashMap<String, String>) -> Result<Band, String> {
    let amount = needed(values, "amount")?;
    let (least, most) = amount.split_once('-').unwrap_or((amount, amount));
    let (Ok(least), Ok(most)) = (least.parse(), most.parse()) else {
        return Err(format!("invalid amount: {amount:?}"));
    };
    if least > most || most > MOST {
        return Err(format!("impossible amount: {amount:?}"));
    }
    Ok(Band {
        name: needed(values, "name")?.as_str().into(),
        least,
        most,
    })
}

/// Either one place, or all from one corner to another, or all around a place.
fn area(values: &HashMap<String, String>) -> Result<(Position, Position), String> {
    if values.contains_key("from") {
        let (from, to) = (place(values, "from")?, place(values, "to")?);
        return Ok((
            Position::new(from.x.min(to.x), from.y.min(to.y), from.z.min(to.z)),
            Position::new(from.x.max(to.x), from.y.max(to.y), from.z.max(to.z)),
        ));
    }
    let center = place(values, "at")?;
    let radius: u16 = match values.get("radius") {
        Some(text) => number(text)?,
        None => 0,
    };
    let near = |side: u16| side.saturating_sub(radius);
    let far = |side: u16| side.saturating_add(radius);
    Ok((
        Position::new(near(center.x), near(center.y), center.z),
        Position::new(far(center.x), far(center.y), center.z),
    ))
}

fn place(values: &HashMap<String, String>, key: &str) -> Result<Position, String> {
    let text = needed(values, key)?;
    let mut parts = text.split(',');
    let mut next = || {
        parts
            .next()
            .ok_or_else(|| format!("invalid place {text:?}"))
    };
    let (x, y, z) = (number(next()?)?, number(next()?)?, number(next()?)?);
    if z > MAX_FLOOR || parts.next().is_some() {
        return Err(format!("a place outside of the world: {text:?}"));
    }
    Ok(Position::new(x, y, z))
}

fn number<T: FromStr>(text: &str) -> Result<T, String> {
    text.trim()
        .parse()
        .map_err(|_| format!("invalid number: {text:?}"))
}

enum Tag<'a> {
    Open(&'a BytesStart<'a>),
    Close(&'a str),
}

/// Shows every tag of a file.
fn visit(
    text: &str,
    mut show: impl FnMut(Tag<'_>) -> Result<(), String>,
) -> Result<(), RaidsError> {
    let mut reader = Reader::from_str(text);
    loop {
        let event = reader.read_event().map_err(|error| RaidsError {
            position: reader.error_position(),
            reason: error.to_string(),
        })?;
        let result = match &event {
            Event::Eof => return Ok(()),
            Event::Start(tag) => show(Tag::Open(tag)),
            Event::End(tag) => show(Tag::Close(tag.name().as_ref())),
            Event::Empty(tag) => {
                show(Tag::Open(tag)).and_then(|()| show(Tag::Close(tag.name().as_ref())))
            }
            _ => Ok(()),
        };
        result.map_err(|reason| RaidsError {
            position: reader.buffer_position(),
            reason,
        })?;
    }
}

fn values(tag: &BytesStart<'_>) -> Result<HashMap<String, String>, String> {
    let mut values = HashMap::new();
    for attribute in tag.attributes() {
        let attribute = attribute.map_err(|error| error.to_string())?;
        let value = attribute
            .normalized_value(quick_xml::XmlVersion::Implicit1_0)
            .map_err(|error| error.to_string())?;
        values.insert(attribute.key.as_ref().to_owned(), value.into_owned());
    }
    Ok(values)
}

fn needed<'a>(values: &'a HashMap<String, String>, key: &str) -> Result<&'a String, String> {
    values.get(key).ok_or_else(|| format!("{key} is missing"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_raids() {
        let text = r#"<raids><!-- North -->
            <raid name="Rats" every="15-30 days" lasts="2:00:00">
                <wave at="3:00"><area at="100,200,7" /><monster name="Rat King" amount="1" /></wave>
                <warning at="0:00" text="Rats aren&apos;t nice." />
                <wave at="1:30">
                    <area at="5,50,7" radius="10" />
                    <area from="9,9,8" to="3,20,7" />
                    <monster name="Rat" amount="5" />
                    <monster name="Cave Rat" amount="1-3" />
                </wave>
            </raid>
            <raid name="Horses" every="3 hours" lasts="0:10">
                <wave at="0:00"><area at="1,2,3" /><monster name="Horse" amount="1" /></wave>
            </raid>
            <raid name="Old" lasts="1:00"><warning at="0:59" text="Hi" /></raid>
        </raids>"#;
        let band = |name: &str, least, most| Band {
            name: name.into(),
            least,
            most,
        };
        let raids = read(text).unwrap();
        let rhythms: Vec<_> = raids.iter().map(|it| (it.rhythm, it.lasts)).collect();
        assert_eq!(
            rhythms,
            [
                (
                    Rhythm::Days {
                        least: 15,
                        most: 30
                    },
                    2 * HOUR
                ),
                (Rhythm::Hours(3), 10),
                (Rhythm::Called, 60),
            ]
        );
        assert!(raids[0].is_announced() && !raids[1].is_announced());
        let king = Position::new(100, 200, 7);
        let step = |after, what| Step { after, what };
        assert_eq!(
            raids[0].steps,
            [
                step(0, Happening::Warning("Rats aren't nice.".into())),
                step(
                    90,
                    Happening::Wave {
                        areas: vec![
                            (Position::new(0, 40, 7), Position::new(15, 60, 7)),
                            (Position::new(3, 9, 7), Position::new(9, 20, 8)),
                        ],
                        monsters: vec![band("Rat", 5, 5), band("Cave Rat", 1, 3)],
                    }
                ),
                step(
                    180,
                    Happening::Wave {
                        areas: vec![(king, king)],
                        monsters: vec![band("Rat King", 1, 1)],
                    }
                ),
            ]
        );
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        let area = r#"<area at="1,1,7" />"#;
        let rat = r#"<monster name="Rat" amount="1" />"#;
        let raid = |step: &str| format!(r#"<raid name="A" lasts="9:00">{step}</raid>"#);
        let wave = |inside: &str| raid(&format!(r#"<wave at="0:01">{inside}</wave>"#));
        assert!(read(&wave(&format!("{area}{rat}"))).is_ok());
        for text in [
            raid(""),
            raid("<dance />"),
            raid(area),
            raid(r#"<warning at="0:01" />"#),
            raid(r#"<warning text="hi" />"#),
            raid(r#"<warning at="1:60" text="hi" />"#),
            raid(r#"<warning at="9:00" text="too late" />"#),
            raid(r#"<warning at="99999999999" text="hi" />"#),
            wave(area),
            wave(rat),
            wave(&format!(r#"<area at="1,2,70" />{rat}"#)),
            wave(&format!(r#"<area at="1,2" />{rat}"#)),
            wave(&format!(r#"{area}<monster name="Rat" amount="1000000" />"#)),
            wave(&format!(r#"{area}<monster name="Rat" amount="3-2" />"#)),
            r#"<warning at="0:01" text="hi" />"#.into(),
        ] {
            assert!(read(&text).is_err(), "{text}");
        }
        for every in [
            "", "days", "0-3 days", "9-3 days", "999 days", "0 hours", "3 weeks",
        ] {
            let text = format!(
                r#"<raid name="A" every="{every}" lasts="9:00"><warning at="0:00" text="hi" /></raid>"#
            );
            assert!(read(&text).is_err(), "{text}");
        }
    }
}
