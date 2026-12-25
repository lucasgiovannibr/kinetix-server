// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Reads the events of the year: when each one lasts and what it changes.

use serde::Deserialize;

/// A moment as clocks where the server is show it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment {
    pub year: u16,
    pub month: u8,
    pub day: u8,
    pub hour: u8,
    pub minute: u8,
    pub second: u8,
}

impl Moment {
    fn read(date: &str, time: &str) -> Option<Self> {
        let mut date = date.split('/').map(str::trim);
        let (month, day) = (date.next()?.parse().ok()?, date.next()?.parse().ok()?);
        let year = date.next()?.parse().ok()?;
        let mut time = time.split(':').map(str::trim);
        let (hour, minute) = (time.next()?.parse().ok()?, time.next()?.parse().ok()?);
        let second = time.next().map_or(Ok(0), str::parse).ok()?;
        let is_real = (1970..=2200).contains(&year)
            && (1..=12).contains(&month)
            && (1..=31).contains(&day)
            && hour < 24
            && minute < 60
            && second < 60;
        is_real.then_some(Self {
            year,
            month,
            day,
            hour,
            minute,
            second,
        })
    }
}

/// What an event changes, in hundredths of the usual.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Deserialize)]
#[serde(default)]
pub struct Changes {
    #[serde(rename = "exprate")]
    pub experience: u16,
    #[serde(rename = "skillrate")]
    pub skill: u16,
    #[serde(rename = "lootrate")]
    pub loot: u16,
    #[serde(rename = "bosslootrate")]
    pub boss_loot: u16,
    #[serde(rename = "spawnrate")]
    pub births: u16,
    /// 120 adds 20 points to the chance of a fusion.
    #[serde(rename = "forgechance", alias = "forge-chance")]
    pub forge: u16,
    #[serde(rename = "bosscooldown")]
    pub boss_wait: u16,
    #[serde(rename = "doublebestiary")]
    pub double_bestiary: bool,
    #[serde(rename = "doublebosstiary")]
    pub double_bosstiary: bool,
    #[serde(rename = "fastexercise", alias = "doubleexercise")]
    pub fast_exercise: bool,
}

impl Default for Changes {
    fn default() -> Self {
        Self {
            experience: 100,
            skill: 100,
            loot: 100,
            boss_loot: 100,
            births: 100,
            forge: 100,
            boss_wait: 100,
            double_bestiary: false,
            double_bosstiary: false,
            fast_exercise: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Festival {
    pub name: String,
    pub from: Moment,
    pub until: Moment,
    /// A script that runs only while it lasts.
    pub script: Option<String>,
    pub changes: Changes,
}

#[derive(Deserialize)]
struct RawYear {
    events: Vec<serde_json::Value>,
}

#[derive(Deserialize)]
struct RawFestival {
    #[serde(default)]
    name: String,
    startdate: String,
    enddate: String,
    hour: Option<String>,
    starthour: Option<String>,
    endhour: Option<String>,
    script: Option<String>,
    ingame: Option<Changes>,
}

impl RawFestival {
    fn check(self) -> Result<Festival, String> {
        let hour = self.hour.as_deref();
        let from = self.starthour.as_deref().or(hour).unwrap_or("00:00");
        let until = self.endhour.as_deref().or(hour).unwrap_or("23:59:59");
        let dates = Moment::read(&self.startdate, from).zip(Moment::read(&self.enddate, until));
        let (from, until) = dates
            .filter(|(from, until)| from <= until)
            .ok_or_else(|| format!("{:?} has dates that make no sense", self.name))?;
        let script = self.script.filter(|script| !script.is_empty());
        // It names a file of one folder, not one anywhere else.
        if let Some(script) = &script
            && script.contains(['/', '\\', ':'])
        {
            return Err(format!("{:?} has a script out of its folder", self.name));
        }
        Ok(Festival {
            name: self.name,
            from,
            until,
            script,
            changes: self.ingame.unwrap_or_default(),
        })
    }
}

/// Reads the events of a file, and says what is wrong with those it leaves
/// out.
///
/// # Errors
/// Fails if the file is not a list of events at all.
pub fn read(file: &str) -> Result<(Vec<Festival>, Vec<String>), serde_json::Error> {
    let year: RawYear = serde_json::from_str(file)?;
    let (mut festivals, mut refused) = (Vec::new(), Vec::new());
    for (place, raw) in year.events.into_iter().enumerate() {
        let read = serde_json::from_value::<RawFestival>(raw);
        match read
            .map_err(|error| error.to_string())
            .and_then(RawFestival::check)
        {
            Ok(festival) => festivals.push(festival),
            Err(reason) => refused.push(format!("event {}: {reason}", place + 1)),
        }
    }
    Ok((festivals, refused))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn events_of_a_year_are_read_and_bad_ones_told() {
        let file = r#"{ "events": [
            { "name": "Double Loot", "startdate": "12/18/2026", "enddate": "12/21/2026",
              "hour": "06:00", "ingame": { "lootrate": 200 }, "colors": {} },
            { "name": "Day", "startdate": "1/2/2027", "enddate": "1/2/2027", "script": "day.lua" },
            { "name": "Back", "startdate": "1/2/2027", "enddate": "1/1/2027" },
            { "name": "Out", "startdate": "1/2/2027", "enddate": "1/3/2027", "script": "../x.lua" },
            { "name": "Odd", "startdate": "1/2/2027", "enddate": "1/3/2027",
              "ingame": { "exprate": -5 } }
        ] }"#;
        let (festivals, refused) = read(file).unwrap();
        assert_eq!((festivals.len(), refused.len()), (2, 3));
        let [loot, day] = &festivals[..] else {
            panic!("two are right")
        };
        assert_eq!(
            (loot.from.day, loot.until.day, loot.until.hour),
            (18, 21, 6)
        );
        assert_eq!((loot.changes.loot, loot.changes.experience), (200, 100));
        assert_eq!(
            (day.from.hour, day.until.hour, day.until.second),
            (0, 23, 59)
        );
        assert_eq!(day.script.as_deref(), Some("day.lua"));
        assert!(read("[]").is_err());
    }
}
