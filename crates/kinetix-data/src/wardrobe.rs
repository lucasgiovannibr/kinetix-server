// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! What players can wear, ride and be accompanied by.

use std::{collections::HashMap, str::FromStr};

use quick_xml::{Reader, events::Event};
use thiserror::Error;

#[derive(Debug, Error)]
#[error("invalid list of looks at byte {position}: {reason}")]
pub struct WardrobeError {
    position: u64,
    reason: String,
}

/// An outfit, a mount or a familiar.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Garment {
    /// Mounts have a number apart from their look; for the others it is the
    /// look itself.
    pub number: u16,
    pub look: u16,
    pub name: Box<str>,
    pub premium: bool,
    /// Whether everyone has it.
    pub free: bool,
    /// Whether the store sells it.
    pub in_store: bool,
    /// Sex for an outfit, 1 for male; vocation for a familiar.
    pub fits: u8,
    /// What a mount adds to the speed.
    pub speed: u16,
}

/// Everything there is, each list in the order the client shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Wardrobe {
    pub outfits: Vec<Garment>,
    pub mounts: Vec<Garment>,
    pub familiars: Vec<Garment>,
}

impl Wardrobe {
    /// Adds what a file lists. The same file may list several kinds.
    ///
    /// # Errors
    /// Fails on malformed XML or on something without a valid look.
    pub fn read(&mut self, text: &str) -> Result<(), WardrobeError> {
        let mut reader = Reader::from_str(text);
        loop {
            let event = reader.read_event().map_err(|error| WardrobeError {
                position: reader.error_position(),
                reason: error.to_string(),
            })?;
            let (Event::Start(tag) | Event::Empty(tag)) = &event else {
                if matches!(event, Event::Eof) {
                    return Ok(());
                }
                continue;
            };
            let name = tag.name();
            let list = match name.as_ref() {
                "outfit" => &mut self.outfits,
                "mount" => &mut self.mounts,
                "familiar" => &mut self.familiars,
                _ => continue,
            };
            let values: Result<HashMap<_, _>, _> = tag
                .attributes()
                .map(|attribute| {
                    // Files disagree about capitals.
                    attribute.map(|it| (it.key.as_ref().to_lowercase(), it.value.into_owned()))
                })
                .collect();
            let garment = values
                .map_err(|error| error.to_string())
                .and_then(|values| garment(&values));
            let garment = garment.map_err(|reason| WardrobeError {
                position: reader.buffer_position(),
                reason,
            })?;
            list.extend(garment);
        }
    }
}

/// `None` for what is turned off.
fn garment(values: &HashMap<String, String>) -> Result<Option<Garment>, String> {
    let is = |key: &str, usual: bool| {
        values.get(key).map_or(usual, |value| {
            matches!(value.as_str(), "yes" | "true" | "1")
        })
    };
    if !is("enabled", true) {
        return Ok(None);
    }
    let look = match values.get("looktype") {
        Some(_) => number(values, "looktype")?,
        None => number(values, "clientid")?,
    };
    let from = values.get("from").or_else(|| values.get("type"));
    let fits = match values.get("vocation") {
        Some(_) => number(values, "vocation")?,
        // For mounts it tells where they come from.
        None => values
            .get("type")
            .and_then(|it| it.parse().ok())
            .unwrap_or(0),
    };
    Ok(Some(Garment {
        number: match values.get("id") {
            Some(_) => number(values, "id")?,
            None => look,
        },
        look,
        name: values
            .get("name")
            .ok_or("a look without a name")?
            .as_str()
            .into(),
        premium: is("premium", false),
        free: is("unlocked", false),
        in_store: from.is_some_and(|from| from == "store"),
        fits,
        speed: match values.get("speed") {
            Some(_) => number(values, "speed")?,
            None => 0,
        },
    }))
}

fn number<T: FromStr>(values: &HashMap<String, String>, key: &str) -> Result<T, String> {
    let text = values.get(key).ok_or_else(|| format!("{key} is missing"))?;
    text.trim()
        .parse()
        .map_err(|_| format!("invalid {key}: {text:?}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_each_kind_of_look() {
        let mut wardrobe = Wardrobe::default();
        let files = [
            r#"<outfits><outfit type="1" looktype="128" name="Citizen" premium="no" unlocked="yes" enabled="yes"/>
               <outfit type="0" looktype="1" name="Gone" enabled="no"/></outfits>"#,
            r#"<mounts><mount id="9" clientid="376" name="Blazebringer" speed="10" premium="yes" type="store"/></mounts>"#,
            r#"<familiars><familiar vocation="4" lookType="991" name="Skullfrost" premium="yes"/></familiars>"#,
        ];
        for file in files {
            wardrobe.read(file).unwrap();
        }
        let [citizen] = &wardrobe.outfits[..] else {
            panic!("what is turned off stays out")
        };
        assert_eq!((citizen.look, citizen.fits, citizen.free), (128, 1, true));
        let mount = &wardrobe.mounts[0];
        assert_eq!((mount.number, mount.look, mount.speed), (9, 376, 10));
        assert!(mount.in_store && mount.premium);
        assert_eq!(
            (wardrobe.familiars[0].look, wardrobe.familiars[0].fits),
            (991, 4)
        );
        assert!(wardrobe.read(r#"<outfit name="Nothing"/>"#).is_err());
    }
}
