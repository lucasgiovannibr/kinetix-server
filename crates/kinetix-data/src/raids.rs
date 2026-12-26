// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Raids: what comes to a place, when, and with which warnings. One file
//! lists them and each has a file of its own.

use std::{collections::HashMap, str::FromStr};

use kinetix_core::{MAX_FLOOR, Position};
use quick_xml::{
    Reader,
    events::{BytesStart, Event},
};
use thiserror::Error;

#[derive(Debug, Error)]
#[error("invalid raid file at byte {position}: {reason}")]
pub struct RaidsError {
    position: u64,
    reason: String,
}

/// A raid as the list knows it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Listed {
    pub name: Box<str>,
    /// Relative to the list.
    pub file: String,
    /// How many minutes pass, on average, until it is its turn.
    pub every: u32,
    /// Fewest minutes after any other raid.
    pub rest: u32,
    /// Whether it may come more than once while the server runs.
    pub repeats: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Raid {
    pub name: Box<str>,
    pub every: u32,
    pub rest: u32,
    pub repeats: bool,
    /// The first ones first.
    pub steps: Vec<Step>,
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
    /// Milliseconds after the raid starts.
    pub after: u32,
    pub what: Happening,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Happening {
    /// Every player is told this, in the middle of the screen if it is
    /// urgent.
    Warning { text: Box<str>, urgent: bool },
    /// Monsters come to this area, from corner to corner.
    Arrival {
        area: (Position, Position),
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

/// Most monsters of one kind in a step, against a slip in a file.
const MOST: u32 = 1000;

/// Reads the list of raids.
///
/// # Errors
/// Fails on malformed XML or on a raid without a name, a file or a frequency.
pub fn read_list(text: &str) -> Result<Vec<Listed>, RaidsError> {
    let mut raids = Vec::new();
    visit(text, |tag| {
        let Tag::Open(tag) = tag else { return Ok(()) };
        if tag.name().as_ref() != "raid" {
            return Ok(());
        }
        let values = values(tag)?;
        raids.push(Listed {
            name: needed(&values, "name")?.as_str().into(),
            file: needed(&values, "file")?.clone(),
            every: number::<u32>(&values, "interval2")?.max(1),
            rest: optional(&values, "margin")?.unwrap_or(0),
            repeats: values
                .get("repeat")
                .is_some_and(|text| matches!(text.as_str(), "true" | "yes" | "1")),
        });
        Ok(())
    })?;
    Ok(raids)
}

/// Reads what happens in a raid.
///
/// # Errors
/// Fails on malformed XML, on a step the server does not know and on a
/// missing or impossible value.
pub fn read_steps(text: &str) -> Result<Vec<Step>, RaidsError> {
    let mut steps: Vec<Step> = Vec::new();
    // Whether the tags read now are inside of an arrival.
    let mut arriving = false;
    visit(text, |tag| {
        let tag = match tag {
            Tag::Open(tag) => tag,
            Tag::Close(name) => {
                arriving &= name != "areaspawn";
                return Ok(());
            }
        };
        let values = values(tag)?;
        let what = match tag.name().as_ref() {
            "announce" => Happening::Warning {
                text: needed(&values, "message")?.as_str().into(),
                urgent: values
                    .get("type")
                    .is_some_and(|kind| kind.eq_ignore_ascii_case("warning")),
            },
            "singlespawn" => {
                let place = place(&values, "")?;
                Happening::Arrival {
                    area: (place, place),
                    monsters: vec![Band {
                        name: needed(&values, "name")?.as_str().into(),
                        least: 1,
                        most: 1,
                    }],
                }
            }
            "areaspawn" => {
                arriving = true;
                Happening::Arrival {
                    area: area(&values)?,
                    monsters: Vec::new(),
                }
            }
            "monster" if arriving => {
                if let Some(Step {
                    what: Happening::Arrival { monsters, .. },
                    ..
                }) = steps.last_mut()
                {
                    monsters.push(band(&values)?);
                }
                return Ok(());
            }
            "raid" => return Ok(()),
            other => return Err(format!("unknown step {other:?}")),
        };
        steps.push(Step {
            after: number(&values, "delay")?,
            what,
        });
        Ok(())
    })?;
    // Those at the same time stay as they were written.
    steps.sort_by_key(|step| step.after);
    Ok(steps)
}

fn band(values: &HashMap<String, String>) -> Result<Band, String> {
    let exactly = optional(values, "amount")?;
    let least: Option<u32> = optional(values, "minamount")?;
    let most: Option<u32> = optional(values, "maxamount")?;
    let most = most.or(exactly).ok_or("amount is missing")?;
    let least = least.or(exactly).unwrap_or(most);
    if least > most || most > MOST {
        return Err(format!("impossible amount: from {least} to {most}"));
    }
    Ok(Band {
        name: needed(values, "name")?.as_str().into(),
        least,
        most,
    })
}

fn area(values: &HashMap<String, String>) -> Result<(Position, Position), String> {
    let Some(radius) = optional::<u16>(values, "radius")? else {
        let (from, to) = (place(values, "from")?, place(values, "to")?);
        return Ok((
            Position::new(from.x.min(to.x), from.y.min(to.y), from.z.min(to.z)),
            Position::new(from.x.max(to.x), from.y.max(to.y), from.z.max(to.z)),
        ));
    };
    let center = place(values, "center")?;
    let near = |side: u16| side.saturating_sub(radius);
    let far = |side: u16| side.saturating_add(radius);
    Ok((
        Position::new(near(center.x), near(center.y), center.z),
        Position::new(far(center.x), far(center.y), center.z),
    ))
}

fn place(values: &HashMap<String, String>, of: &str) -> Result<Position, String> {
    let z: u8 = number(values, &format!("{of}z"))?;
    if z > MAX_FLOOR {
        return Err("a place outside of the world".into());
    }
    Ok(Position::new(
        number(values, &format!("{of}x"))?,
        number(values, &format!("{of}y"))?,
        z,
    ))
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

fn number<T: FromStr>(values: &HashMap<String, String>, key: &str) -> Result<T, String> {
    let text = needed(values, key)?;
    text.trim()
        .parse()
        .map_err(|_| format!("invalid {key}: {text:?}"))
}

fn optional<T: FromStr>(values: &HashMap<String, String>, key: &str) -> Result<Option<T>, String> {
    match values.contains_key(key) {
        true => number(values, key).map(Some),
        false => Ok(None),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_the_list_and_the_steps() {
        let list = r#"<raids><!-- North --><raid name="Rats" file="a/rats.xml"
            interval2="500" margin="60" repeat="yes" /></raids>"#;
        let expected = Listed {
            name: "Rats".into(),
            file: "a/rats.xml".into(),
            every: 500,
            rest: 60,
            repeats: true,
        };
        assert_eq!(read_list(list).unwrap(), [expected]);

        let steps = r#"<raid>
            <singlespawn delay="3000" name="Rat King" x="100" y="200" z="7" />
            <announce delay="1000" type="Event" message="Rats aren&apos;t nice." />
            <areaspawn delay="2000" centerx="5" centery="50" centerz="7" radius="10">
                <monster name="Rat" amount="5" />
                <monster name="Cave Rat" minamount="1" maxamount="3" />
            </areaspawn>
        </raid>"#;
        let band = |name: &str, least, most| Band {
            name: name.into(),
            least,
            most,
        };
        let steps = read_steps(steps).unwrap();
        let when: Vec<_> = steps.iter().map(|step| step.after).collect();
        assert_eq!(when, [1000, 2000, 3000]);
        let what: Vec<_> = steps.into_iter().map(|step| step.what).collect();
        let king = Position::new(100, 200, 7);
        assert_eq!(
            what,
            [
                Happening::Warning {
                    text: "Rats aren't nice.".into(),
                    urgent: false
                },
                Happening::Arrival {
                    area: (Position::new(0, 40, 7), Position::new(15, 60, 7)),
                    monsters: vec![band("Rat", 5, 5), band("Cave Rat", 1, 3)],
                },
                Happening::Arrival {
                    area: (king, king),
                    monsters: vec![band("Rat King", 1, 1)],
                },
            ]
        );
    }

    #[test]
    fn refuses_what_it_does_not_understand() {
        for step in [
            r#"<dance delay="1" />"#,
            r#"<announce delay="1" />"#,
            r#"<announce message="hi" />"#,
            r#"<singlespawn delay="1" name="Rat" x="1" y="2" z="70" />"#,
            r#"<areaspawn delay="1" centerx="1" centery="1" centerz="7" radius="1"><monster name="Rat" /></areaspawn>"#,
            r#"<areaspawn delay="1" centerx="1" centery="1" centerz="7" radius="1"><monster name="Rat" amount="1000000" /></areaspawn>"#,
        ] {
            assert!(
                read_steps(&format!("<raid>{step}</raid>")).is_err(),
                "{step}"
            );
        }
        assert!(read_list(r#"<raids><raid name="Rats" file="a" /></raids>"#).is_err());
    }
}
