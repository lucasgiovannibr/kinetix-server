// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Copies of the databases, made by the programs of MySQL.
//!
//! The database of the game and that of the website are copied as they were at
//! the same moment: what was bought with coins of one is in the other. A copy
//! only gets its name once it was read again to the end, and is only put back
//! into empty databases, so that nothing is ever written over.

use std::{
    borrow::Cow,
    fs::{self, File},
    io::{BufRead, BufReader, BufWriter, Write},
    path::{Path, PathBuf},
    process::{ExitStatus, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Duration,
};

use anyhow::{Context, Result, bail, ensure};
use flate2::{Compression, read::GzDecoder, write::GzEncoder};
use kinetix_core::date_of;
use serde::{Deserialize, Serialize};
use tokio::{
    io::{AsyncRead, AsyncReadExt, AsyncWriteExt},
    process::Command,
    sync::mpsc,
    task::spawn_blocking,
    time::{sleep, timeout},
};
use tracing::{error, info, warn};

use crate::{config::Backup, game::unix_time};

/// How a copy begins, before what it says about itself.
const MARK: &str = "-- Kinetix Server copy 1: ";
/// How MySQL ends one that has everything.
const END: &[u8] = b"-- Dump completed";
const ENDING: &str = ".sql.gz";
const UNFINISHED: &str = ".part";
/// A program that says nothing for this long is stuck.
const PATIENCE: Duration = Duration::from_secs(600);
/// Until the next try when a copy fails.
const RETRY: Duration = Duration::from_secs(600);

/// Where the databases are, to be given to the programs of MySQL.
#[derive(Clone)]
pub struct Place {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    pub game: String,
    pub website: String,
    pub world: u32,
}

/// What a copy says about itself, on its first line.
#[derive(Debug, PartialEq, Deserialize, Serialize)]
struct Label {
    world: u32,
    game: String,
    website: String,
    at: u64,
}

/// How the copies are going, for whoever watches the server.
#[derive(Debug, Default)]
pub struct Copies {
    /// Unix time of the last one; zero without any.
    last: AtomicU64,
    failed: AtomicBool,
}

impl Copies {
    pub fn last(&self) -> Option<u64> {
        Some(self.last.load(Relaxed)).filter(|&at| at > 0)
    }

    pub fn failed(&self) -> bool {
        self.failed.load(Relaxed)
    }
}

#[derive(Clone)]
pub struct Keeper {
    place: Place,
    settings: Backup,
    pub copies: Arc<Copies>,
}

impl Keeper {
    pub fn new(place: Place, settings: Backup) -> Self {
        Self {
            place,
            settings,
            copies: Arc::default(),
        }
    }

    /// Copies now and then until the server ends. What is being copied then is
    /// given up.
    pub async fn keep(self) {
        let every = Duration::from_secs(u64::from(self.settings.every_hours.max(1)) * 3600);
        // From the last one, so that starting again and again makes no more.
        if let Some(age) = self.age_of_newest() {
            let at = unix_time().saturating_sub(age.as_secs());
            self.copies.last.store(at, Relaxed);
            sleep(every.saturating_sub(age)).await;
        }
        loop {
            let rest = match self.copy().await {
                Ok(_) => every,
                Err(problem) => {
                    error!("the databases were NOT copied, trying again later: {problem:#}");
                    RETRY
                }
            };
            sleep(rest).await;
        }
    }

    /// Copies both databases to a new file.
    pub async fn copy(&self) -> Result<PathBuf> {
        let made = self.make().await;
        self.copies.failed.store(made.is_err(), Relaxed);
        if made.is_ok() {
            self.copies.last.store(unix_time(), Relaxed);
        }
        made
    }

    async fn make(&self) -> Result<PathBuf> {
        let folder = &self.settings.folder;
        fs::create_dir_all(folder)
            .with_context(|| format!("could not create {}", folder.display()))?;
        self.drop_unfinished()?;
        let at = unix_time();
        let name = format!("{}{}{ENDING}", self.prefix(), file_date(at));
        let path = folder.join(&name);
        ensure!(!path.exists(), "{} is there already", path.display());
        let unfinished = folder.join(name + UNFINISHED);
        let label = Label {
            world: self.place.world,
            game: self.place.game.clone(),
            website: self.place.website.clone(),
            at,
        };
        let written = self.write(&unfinished, &label).await;
        let checked = match written {
            Ok(()) => check(&unfinished).await.map(drop),
            Err(problem) => Err(problem),
        };
        if let Err(problem) = checked {
            // It is of no use, and may have filled the disk.
            let _ = fs::remove_file(&unfinished);
            return Err(problem);
        }
        fs::rename(&unfinished, &path)?;
        let size = fs::metadata(&path)?.len() / 1024;
        info!("the databases were copied to {}, {size} KB", path.display());
        self.drop_old();
        Ok(path)
    }

    async fn write(&self, path: &Path, label: &Label) -> Result<()> {
        let file =
            File::create(path).with_context(|| format!("could not create {}", path.display()))?;
        let mut file = GzEncoder::new(BufWriter::new(file), Compression::default());
        writeln!(file, "{MARK}{}", serde_json::to_string(label)?)?;
        let mut program = self.program("mysqldump");
        program
            .args(["--single-transaction", "--quick", "--hex-blob"])
            .args(["--no-tablespaces", "--max-allowed-packet=1G"])
            .args(["--databases", &label.game, &label.website])
            .stdin(Stdio::null())
            .stdout(Stdio::piped());
        let mut running = program.spawn().with_context(|| missing("mysqldump"))?;
        let mut output = running.stdout.take().context("no output")?;
        let complaints = tokio::spawn(first_words(running.stderr.take()));
        let mut part = Vec::with_capacity(256 * 1024);
        loop {
            part.clear();
            let read = timeout(PATIENCE, output.read_buf(&mut part));
            if read.await.context("mysqldump is stuck")?? == 0 {
                break;
            }
            file.write_all(&part).context("could not write the copy")?;
        }
        succeeded("mysqldump", running.wait().await?, complaints.await?)?;
        let file = file.finish()?.into_inner()?;
        file.sync_all().context("could not write the copy")
    }

    /// Puts a copy into the databases of the configuration, which have to be
    /// empty or missing.
    pub async fn restore(&self, path: &Path) -> Result<()> {
        info!("reading {} to the end first", path.display());
        let label = check(path).await?;
        info!(
            "it is of world {}, from {} UTC",
            label.world,
            date_of(label.at)
        );
        ensure!(
            label.world == self.place.world,
            "the copy is of world {}, but the configuration of world {}",
            label.world,
            self.place.world
        );
        let Place { game, website, .. } = &self.place;
        ensure!(game != website, "both databases have the same name");
        let mut names = Vec::new();
        for (old, new) in [(label.game, game), (label.website, website)] {
            let tables = self.tables(new).await?;
            ensure!(
                tables.is_none_or(|count| count == 0),
                "the database {new:?} is not empty: nothing was changed. Choose the names of \
                 new databases in the configuration"
            );
            let is_there = tables.is_some();
            names.push(Renamed {
                old: quoted(&old),
                new: quoted(new),
                is_there,
            });
        }
        let mut program = self.program("mysql");
        program
            .args(["--binary-mode", "--max-allowed-packet=1G"])
            .stdin(Stdio::piped())
            .stdout(Stdio::null());
        let mut running = program.spawn().with_context(|| missing("mysql"))?;
        let mut input = running.stdin.take().context("no input")?;
        let complaints = tokio::spawn(first_words(running.stderr.take()));
        let (lines, mut read) = mpsc::channel(8);
        let mut copy = open(path)?;
        let reading = spawn_blocking(move || -> std::io::Result<()> {
            let mut line = Vec::new();
            while copy.read_until(b'\n', &mut line)? > 0 {
                if let Some(line) = translated(&line, &names)
                    && lines.blocking_send(line.into_owned()).is_err()
                {
                    break;
                }
                line.clear();
            }
            Ok(())
        });
        while let Some(line) = read.recv().await {
            // It ended by itself, which it explains below.
            if input.write_all(&line).await.is_err() {
                break;
            }
        }
        drop((input, read));
        let read = reading.await?.context("could not read the copy");
        let state = running.wait().await?;
        let fed = succeeded("mysql", state, complaints.await?);
        fed.and(read).with_context(|| {
            format!("only a part was put into {game:?} and {website:?}: drop them and try again")
        })?;
        info!("the copy is in {game:?} and {website:?}");
        Ok(())
    }

    /// How many tables a database has. None if it does not exist.
    async fn tables(&self, name: &str) -> Result<Option<u64>> {
        let name = name.replace('\\', "\\\\").replace('\'', "\\'");
        let question = format!(
            "SELECT COUNT(t.TABLE_NAME) FROM information_schema.SCHEMATA s \
             LEFT JOIN information_schema.TABLES t ON t.TABLE_SCHEMA = s.SCHEMA_NAME \
             WHERE s.SCHEMA_NAME = '{name}' GROUP BY s.SCHEMA_NAME"
        );
        let mut program = self.program("mysql");
        program
            .args(["--skip-column-names", "--batch", "--execute", &question])
            .stdin(Stdio::null());
        let answer = timeout(PATIENCE, program.output()).await?;
        let answer = answer.with_context(|| missing("mysql"))?;
        let words = String::from_utf8_lossy(&answer.stderr).into_owned();
        succeeded("mysql", answer.status, words)?;
        let count = String::from_utf8_lossy(&answer.stdout);
        let count = count.trim();
        Ok((!count.is_empty()).then(|| count.parse()).transpose()?)
    }

    /// One of the programs of MySQL, already told where the databases are.
    fn program(&self, name: &str) -> Command {
        let Place {
            host,
            port,
            user,
            password,
            ..
        } = &self.place;
        let mut program;
        if let Some(container) = &self.settings.container {
            program = Command::new("docker");
            program.args(["exec", "-i", "-e", "MYSQL_PWD", container, name]);
            // Seen from inside, whatever it is outside.
            program.arg("--host=127.0.0.1");
        } else {
            let folder = self.settings.programs.as_deref();
            program = Command::new(folder.unwrap_or(Path::new("")).join(name));
            program.arg(format!("--host={host}"));
            program.arg(format!("--port={port}"));
        }
        program
            .arg(format!("--user={user}"))
            .arg("--default-character-set=utf8mb4")
            // Not among the arguments, which other users of the computer see.
            .env("MYSQL_PWD", password)
            .stderr(Stdio::piped())
            .kill_on_drop(true);
        program
    }

    fn prefix(&self) -> String {
        format!("world-{}_", self.place.world)
    }

    /// The names of the copies of this world, from the oldest.
    fn made(&self, ending: &str) -> std::io::Result<Vec<String>> {
        let prefix = self.prefix();
        let mut names = Vec::new();
        for entry in fs::read_dir(&self.settings.folder)? {
            if let Ok(name) = entry?.file_name().into_string()
                && let Some(date) = name.strip_prefix(&prefix)
                && let Some(date) = date.strip_suffix(ending)
                && date.len() == file_date(0).len()
            {
                names.push(name);
            }
        }
        names.sort_unstable();
        Ok(names)
    }

    /// Without any there is nothing to wait for.
    fn age_of_newest(&self) -> Option<Duration> {
        let newest = self.made(ENDING).ok()?.pop()?;
        let file = fs::metadata(self.settings.folder.join(newest)).ok()?;
        file.modified().ok()?.elapsed().ok()
    }

    /// Those of a server that ended in the middle.
    fn drop_unfinished(&self) -> std::io::Result<()> {
        for name in self.made(&format!("{ENDING}{UNFINISHED}"))? {
            fs::remove_file(self.settings.folder.join(name))?;
        }
        Ok(())
    }

    fn drop_old(&self) {
        let Ok(names) = self.made(ENDING) else { return };
        for name in old(&names, self.settings.keep_recent, self.settings.keep_days) {
            match fs::remove_file(self.settings.folder.join(name)) {
                Ok(()) => info!("the old copy {name} is gone"),
                Err(problem) => warn!("could not remove the old copy {name}: {problem}"),
            }
        }
    }
}

/// Which copies are not kept, of those from the oldest: neither among the most
/// recent, nor the last one of one of the last days that have any. Days are
/// not counted by the calendar, or a server that was off for long would lose
/// all it had.
fn old(names: &[String], recent: usize, days: usize) -> Vec<&str> {
    let day = |name: &str| {
        let date = name.split('_').nth(1);
        date.unwrap_or_default().to_owned()
    };
    let mut seen: Vec<String> = Vec::new();
    let mut gone = Vec::new();
    for (index, name) in names.iter().rev().enumerate() {
        let day = day(name);
        let is_last_of_day = seen.last() != Some(&day);
        if is_last_of_day {
            seen.push(day);
        }
        // The newest stays whatever the configuration says.
        if index >= recent.max(1) && !(is_last_of_day && seen.len() <= days) {
            gone.push(name.as_str());
        }
    }
    gone
}

/// "2026-12-25_18-00-00", which sorts by time.
fn file_date(unix: u64) -> String {
    date_of(unix).replace(' ', "_").replace(':', "-")
}

fn open(path: &Path) -> Result<BufReader<GzDecoder<BufReader<File>>>> {
    let file = File::open(path).with_context(|| format!("could not open {}", path.display()))?;
    Ok(BufReader::new(GzDecoder::new(BufReader::new(file))))
}

/// Reads a copy to its end, which shows any damage, and gives what it says
/// about itself.
async fn check(path: &Path) -> Result<Label> {
    let path = path.to_owned();
    let checked = spawn_blocking(move || {
        let mut copy = open(&path)?;
        let mut line = Vec::new();
        copy.read_until(b'\n', &mut line)?;
        let label = str::from_utf8(&line).ok();
        let label = label.and_then(|line| line.strip_prefix(MARK));
        let label = serde_json::from_str(label.context("it is not a copy of this server")?)?;
        let mut is_whole = false;
        loop {
            line.clear();
            if copy.read_until(b'\n', &mut line)? == 0 {
                break;
            }
            is_whole = line.starts_with(END) || is_whole && line.trim_ascii().is_empty();
        }
        ensure!(is_whole, "its end is missing");
        Ok(label)
    });
    checked.await?.context("the copy is not good")
}

/// A database that goes back with another name, or the same.
struct Renamed {
    old: String,
    new: String,
    is_there: bool,
}

fn quoted(name: &str) -> String {
    format!("`{}`", name.replace('`', "``"))
}

/// A line of a copy for the new names, or nothing if it is not needed. What
/// players wrote never begins a line: MySQL writes line breaks as "\n".
fn translated<'a>(line: &'a [u8], names: &[Renamed]) -> Option<Cow<'a, [u8]>> {
    /// Who made a trigger, who may not exist here.
    const TRIGGER: &str = "/*!50003 CREATE*/ /*!50017 DEFINER=";
    let creates = line.starts_with(b"CREATE DATABASE ");
    if creates || line.starts_with(b"USE `") {
        let text = str::from_utf8(line).ok()?;
        for Renamed { old, new, is_there } in names {
            if text.contains(old.as_str()) {
                let renamed = text.replacen(old.as_str(), new, 1);
                return (!(creates && *is_there)).then(|| Cow::Owned(renamed.into_bytes()));
            }
        }
        // Nothing goes to a database that was not chosen.
        return None;
    }
    if line.starts_with(TRIGGER.as_bytes())
        && let Ok(text) = str::from_utf8(line)
        && let Some((_, rest)) = text.get(TRIGGER.len()..).and_then(|it| it.split_once("*/"))
    {
        return Some(Cow::Owned(format!("/*!50003 CREATE*/{rest}").into_bytes()));
    }
    Some(Cow::Borrowed(line))
}

fn missing(program: &str) -> String {
    format!(
        "could not run {program}: set where it is in [backup], with \"programs\" or \"container\""
    )
}

/// What a program complains about, or its beginning.
async fn first_words(output: Option<impl AsyncRead + Unpin>) -> String {
    let mut words = Vec::new();
    if let Some(mut output) = output {
        let _ = (&mut output).take(2_000).read_to_end(&mut words).await;
        // The rest must be read too, or it would wait for us.
        let _ = tokio::io::copy(&mut output, &mut tokio::io::sink()).await;
    }
    String::from_utf8_lossy(&words).into_owned()
}

fn succeeded(program: &str, state: ExitStatus, words: String) -> Result<()> {
    if !state.success() {
        bail!("{program} failed ({state}): {}", words.trim());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn names(dates: &[&str]) -> Vec<String> {
        let names = dates.iter().map(|date| format!("world-1_{date}.sql.gz"));
        names.collect()
    }

    #[test]
    fn keeps_the_recent_ones_and_one_for_each_day() {
        let made = names(&[
            "2026-01-01_00-00-00",
            "2026-01-01_12-00-00",
            "2026-05-09_00-00-00",
            "2026-05-09_12-00-00",
            "2026-05-10_00-00-00",
            "2026-05-10_12-00-00",
        ]);
        let gone = names(&["2026-05-09_00-00-00", "2026-01-01_00-00-00"]);
        assert_eq!(old(&made, 2, 3), gone);
        assert_eq!(old(&made, 6, 0), names(&[]));
        assert_eq!(old(&made, 0, 0).len(), 5);
    }

    #[test]
    fn only_goes_to_the_databases_chosen() {
        let names = [
            Renamed {
                old: quoted("game"),
                new: quoted("new"),
                is_there: true,
            },
            Renamed {
                old: quoted("site"),
                new: quoted("a`b"),
                is_there: false,
            },
        ];
        let line = |text: &str| {
            let line = translated(text.as_bytes(), &names)?;
            Some(String::from_utf8(line.into_owned()).unwrap())
        };
        assert_eq!(line("USE `game`;\n").unwrap(), "USE `new`;\n");
        assert_eq!(line("USE `site`;\n").unwrap(), "USE `a``b`;\n");
        assert_eq!(line("USE `other`;\n"), None);
        let create = "CREATE DATABASE /*!32312 IF NOT EXISTS*/ `game` /*!40100 X */;\n";
        assert_eq!(line(create), None);
        let create = line(&create.replace("game", "site")).unwrap();
        assert!(create.contains("`a``b` /*!40100 X */"));
        let said = "INSERT INTO `game` VALUES ('USE `game`;');\n";
        assert_eq!(line(said).unwrap(), said);
        let trigger = "/*!50003 CREATE*/ /*!50017 DEFINER=`x`@`%`*/ /*!50003 TRIGGER `t` */;;\n";
        assert_eq!(
            line(trigger).unwrap(),
            "/*!50003 CREATE*/ /*!50003 TRIGGER `t` */;;\n"
        );
    }

    #[tokio::test]
    async fn a_copy_that_fails_is_told_and_leaves_the_others() {
        let folder = std::env::temp_dir().join(format!("kinetix-copies-{}", std::process::id()));
        fs::create_dir_all(&folder).unwrap();
        let kept = folder.join("world-1_2026-01-01_00-00-00.sql.gz");
        fs::write(&kept, "old").unwrap();
        let place = Place {
            host: "127.0.0.1".into(),
            port: 1,
            user: "nobody".into(),
            password: String::new(),
            game: "game".into(),
            website: "site".into(),
            world: 1,
        };
        let settings = Backup {
            folder: folder.clone(),
            every_hours: 1,
            keep_recent: 1,
            keep_days: 0,
            programs: Some(folder.join("nothing")),
            container: None,
        };
        let keeper = Keeper::new(place, settings);
        assert!(keeper.copy().await.is_err());
        assert!(keeper.copies.failed());
        assert_eq!(keeper.copies.last(), None);
        assert!(kept.exists());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[tokio::test]
    async fn a_damaged_copy_is_noticed() {
        let path = std::env::temp_dir().join(format!("kinetix-copy-{}", std::process::id()));
        let label = Label {
            world: 1,
            game: "game".into(),
            website: "site".into(),
            at: 5,
        };
        let first = format!("{MARK}{}\n", serde_json::to_string(&label).unwrap());
        let write = |text: String, lost: usize| {
            let mut file = GzEncoder::new(Vec::new(), Compression::fast());
            file.write_all(text.as_bytes()).unwrap();
            let mut bytes = file.finish().unwrap();
            bytes.truncate(bytes.len() - lost);
            fs::write(&path, bytes).unwrap();
        };
        write(format!("{first}data\n-- Dump completed on x\n"), 0);
        assert_eq!(check(&path).await.unwrap(), label);
        write(format!("{first}data\n-- Dump completed on x\n"), 4);
        assert!(check(&path).await.is_err());
        write(format!("{first}data\n"), 0);
        assert!(check(&path).await.is_err());
        write("-- MySQL dump\n-- Dump completed on x\n".into(), 0);
        assert!(check(&path).await.is_err());
        fs::remove_file(&path).unwrap();
    }
}
