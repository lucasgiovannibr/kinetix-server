// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

use std::{fmt, fs, net::SocketAddr, path::Path, path::PathBuf};

use anyhow::{Context, Result};
use kinetix_game::Realm;
use serde::{Deserialize, Deserializer};
use tokio::net::TcpListener;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Config {
    pub world: World,
    pub network: Network,
    pub database: Database,
    pub data: Data,
    #[serde(default)]
    pub rates: Rates,
    pub status: Option<Status>,
    pub backup: Option<Backup>,
}

/// How clients tell this world from the others. The website must show the
/// same values.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct World {
    pub id: u32,
    pub name: String,
    #[serde(default)]
    pub pvp: Pvp,
    /// Days away after which an account gets something for coming back; zero
    /// gives nothing.
    #[serde(default)]
    pub welcome_back_after: u16,
    /// Whether the events of the year take place.
    #[serde(default = "yes")]
    pub festivals: bool,
}

/// The kind of world, by the names of the official game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Pvp {
    #[default]
    Open,
    Optional,
    RetroOpen,
    Hardcore,
    RetroHardcore,
}

impl From<Pvp> for Realm {
    fn from(pvp: Pvp) -> Self {
        match pvp {
            Pvp::Open => Self::Open,
            Pvp::Optional => Self::Optional,
            Pvp::RetroOpen => Self::RetroOpen,
            Pvp::Hardcore => Self::Hardcore,
            Pvp::RetroHardcore => Self::RetroHardcore,
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Network {
    pub listen: SocketAddr,
    pub rsa_key: PathBuf,
    pub max_connections: usize,
    /// Of the same address.
    #[serde(default = "most_per_address")]
    pub max_per_address: usize,
}

/// Enough for a house full of players.
const fn most_per_address() -> usize {
    20
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Database {
    pub host: String,
    pub port: u16,
    pub user: String,
    pub password: String,
    /// Belongs to this world only; the server creates the tables.
    pub name: String,
    /// The database of the website, where little is written.
    pub website: String,
}

/// Leaves the password out, so that printing the configuration is safe.
impl fmt::Debug for Database {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}@{}:{}/{}", self.user, self.host, self.port, self.name)
    }
}

/// What the game is made of. Everything is in one folder.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Data {
    pub folder: PathBuf,
    /// The map, in the folder `world` of that one. With several files, the
    /// later ones lie over the earlier.
    #[serde(deserialize_with = "one_or_more")]
    pub map: Vec<PathBuf>,
}

impl Data {
    pub fn item(&self, name: &str) -> PathBuf {
        self.folder.join("items").join(name)
    }

    /// The files of the map.
    pub fn maps(&self) -> impl Iterator<Item = PathBuf> {
        let world = self.folder.join("world");
        self.map.iter().map(move |map| world.join(map))
    }

    /// What goes along with each file of the map and has its name, as map
    /// editors write it: `world.otbm` may have `world-house.xml`.
    pub fn along(&self, what: &str) -> impl Iterator<Item = PathBuf> {
        self.maps().filter_map(move |map| {
            let mut name = map.file_stem()?.to_owned();
            name.push(format!("-{what}.xml"));
            Some(map.with_file_name(name)).filter(|path| path.exists())
        })
    }
}

/// Reads a path or a list of paths.
fn one_or_more<'de, D: Deserializer<'de>>(source: D) -> Result<Vec<PathBuf>, D::Error> {
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Paths {
        One(PathBuf),
        More(Vec<PathBuf>),
    }
    Ok(match Paths::deserialize(source)? {
        Paths::One(path) => vec![path],
        Paths::More(paths) => paths,
    })
}

/// How much faster than usual players grow here.
#[derive(Debug, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Rates {
    /// From each level on.
    pub experience: Vec<Stage>,
    pub skill: f64,
    pub magic: f64,
    pub loot: f64,
    /// What each monster killed counts for in the bestiary.
    pub bestiary: u32,
    /// Experience with weapons.
    pub proficiency: f64,
    /// Whether levels under 50 learn faster, as in the official game.
    pub helps_beginners: bool,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stage {
    pub level: u32,
    pub rate: f64,
}

impl Default for Rates {
    fn default() -> Self {
        Self {
            experience: Vec::new(),
            skill: 1.0,
            magic: 1.0,
            loot: 1.0,
            bestiary: 1,
            proficiency: 1.0,
            helps_beginners: true,
        }
    }
}

impl Rates {
    /// The rates as the game uses them.
    pub fn check(&self) -> Result<kinetix_game::Rates> {
        let stages = self.experience.iter();
        let mut experience: Vec<_> = stages.map(|stage| (stage.level, stage.rate)).collect();
        experience.sort_by_key(|&(level, _)| level);
        let all = experience.iter().map(|&(_, rate)| rate);
        for rate in all.chain([self.skill, self.magic, self.loot, self.proficiency]) {
            anyhow::ensure!(
                rate.is_finite() && rate >= 0.0,
                "a rate cannot be {rate} in the configuration"
            );
        }
        Ok(kinetix_game::Rates {
            experience,
            skill: self.skill,
            magic: self.magic,
            loot: self.loot,
            bestiary: self.bestiary,
            proficiency: self.proficiency,
            helps_beginners: self.helps_beginners,
        })
    }
}

fn yes() -> bool {
    true
}

/// Where the page about how the server is doing can be seen.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Status {
    pub listen: SocketAddr,
}

impl Status {
    /// Only for the same computer: it has no passwords.
    fn check(&self) -> Result<()> {
        anyhow::ensure!(
            self.listen.ip().is_loopback(),
            "the status page has no password, so it can only listen on 127.0.0.1, not on {}",
            self.listen.ip()
        );
        Ok(())
    }

    pub async fn listener(&self) -> Result<TcpListener> {
        self.check()?;
        TcpListener::bind(self.listen)
            .await
            .with_context(|| format!("could not show the status on {}", self.listen))
    }
}

/// Copies of both databases. Without it there are none.
#[derive(Clone, Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Backup {
    pub folder: PathBuf,
    #[serde(default = "six")]
    pub every_hours: u32,
    /// How many of the last ones are kept.
    #[serde(default = "eight")]
    pub keep_recent: usize,
    /// The last one of each of this many days is kept too.
    #[serde(default = "a_month")]
    pub keep_days: usize,
    /// The folder with the programs of MySQL, if the system does not find them.
    pub programs: Option<PathBuf>,
    /// The Docker container MySQL is in, which has the programs.
    pub container: Option<String>,
}

fn six() -> u32 {
    6
}

fn eight() -> usize {
    8
}

fn a_month() -> usize {
    30
}

impl Config {
    pub fn load(path: &Path) -> Result<Self> {
        let text = fs::read_to_string(path)
            .with_context(|| format!("could not read {}", path.display()))?;
        let mut config: Self = toml::from_str(&text)
            .with_context(|| format!("invalid configuration in {}", path.display()))?;
        config.start_paths_at(path.parent().unwrap_or(Path::new("")));
        Ok(config)
    }

    /// Paths are relative to the configuration file, wherever the server is
    /// started from.
    fn start_paths_at(&mut self, folder: &Path) {
        let paths = [&mut self.network.rsa_key, &mut self.data.folder];
        let backup = self.backup.iter_mut();
        let backup = backup.flat_map(|it| [&mut it.folder].into_iter().chain(&mut it.programs));
        for path in paths.into_iter().chain(backup) {
            *path = folder.join(&*path);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_example_is_valid() {
        let mut config: Config =
            toml::from_str(include_str!("../../../config.example.toml")).unwrap();
        assert_eq!(config.world.name, "Kinetix");
        let rates = config.rates.check().unwrap();
        assert_eq!(rates.experience, [(1, 1.0)]);
        config.rates.loot = f64::NAN;
        assert!(config.rates.check().is_err());
        assert!(!format!("{config:?}").contains(&config.database.password));
        assert_eq!(config.data.map.len(), 1);
        config.start_paths_at(Path::new("/server"));
        assert_eq!(config.data.folder, Path::new("/server/data"));
        assert_eq!(
            config.data.maps().collect::<Vec<_>>(),
            [Path::new("/server/data/world/otservbr.otbm")]
        );
    }

    #[test]
    fn what_goes_along_with_a_map_has_its_name() {
        let folder = std::env::temp_dir().join(format!("kinetix-maps-{}", std::process::id()));
        fs::create_dir_all(folder.join("world/more")).unwrap();
        for name in ["one-npc.xml", "more/two-npc.xml", "three-npc.xml"] {
            fs::write(folder.join("world").join(name), "").unwrap();
        }
        let data = Data {
            folder: folder.clone(),
            map: vec!["one.otbm".into(), "more/two.otbm".into()],
        };
        let world = folder.join("world");
        assert_eq!(
            data.along("npc").collect::<Vec<_>>(),
            [world.join("one-npc.xml"), world.join("more/two-npc.xml")]
        );
        assert_eq!(data.along("house").count(), 0);
        fs::remove_dir_all(&folder).unwrap();
    }

    #[test]
    fn the_status_is_only_for_the_same_computer() {
        let shown = |listen: &str| {
            let listen = listen.parse().unwrap();
            Status { listen }.check().is_ok()
        };
        assert!(shown("127.0.0.1:7180") && shown("[::1]:7180"));
        assert!(!shown("0.0.0.0:7180") && !shown("192.168.0.2:7180"));
    }

    #[test]
    fn copies_go_next_to_the_configuration() {
        let text = include_str!("../../../config.example.toml");
        let text = format!("{text}\n[backup]\nfolder = \"backups\"\n");
        let mut config: Config = toml::from_str(&text).unwrap();
        config.start_paths_at(Path::new("/server"));
        let backup = config.backup.unwrap();
        assert_eq!(backup.folder, Path::new("/server/backups"));
        assert_eq!((backup.every_hours, backup.keep_recent), (6, 8));
    }

    #[test]
    fn a_map_may_have_several_files() {
        let text = include_str!("../../../config.example.toml");
        let several = text.replace(
            "map = \"otservbr.otbm\"",
            "map = [\"one.otbm\", \"two.otbm\"]",
        );
        let config: Config = toml::from_str(&several).unwrap();
        assert_eq!(
            config.data.map,
            [Path::new("one.otbm"), Path::new("two.otbm")]
        );
    }
}
