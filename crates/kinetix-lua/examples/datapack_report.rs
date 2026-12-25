// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! Loads the scripts on a real map and tells what they still need.
//!
//! `cargo run --release -p kinetix-lua --example datapack_report -- \
//!     <appearances.dat> <items.xml> <map.otbm> <scripts folder> [Canary folder]`

use std::{cell::RefCell, env, error::Error, fs, fs::File, path::PathBuf, rc::Rc, time::Instant};

use kinetix_data::{items::ItemTypes, map::BaseMap};
use kinetix_game::{GameEvent, World};
use kinetix_lua::{Audience, Engine, Folders};

struct Nobody;

impl Audience for Nobody {
    fn tell(&self, _: &World, _: Vec<GameEvent>) {}
}

fn main() -> Result<(), Box<dyn Error>> {
    tracing_subscriber::fmt()
        .with_writer(std::io::stderr)
        .init();
    let mut paths = env::args().skip(1).map(PathBuf::from);
    let mut next = || paths.next().ok_or("a path is missing");
    let mut types = ItemTypes::from_appearances(&fs::read(next()?)?)?;
    types.apply_xml(&fs::read(next()?)?)?;
    let map = BaseMap::load(File::open(next()?)?, &types)?;
    let world = Rc::new(RefCell::new(World::new(map, types)));
    let kinetix = next()?;
    let folders = Folders {
        kinetix,
        canary: paths.next(),
        festivals: false,
    };

    let resident = || memory_stats::memory_stats().map_or(0, |stats| stats.physical_mem);
    let before = resident();
    let start = Instant::now();
    let engine = Engine::new(world, Rc::new(Nobody))?;
    let report = engine.load(&folders)?;
    println!(
        "{} files in {:.2?}: {} functions ready, {} waiting, {} files with errors",
        report.files,
        start.elapsed(),
        report.ready,
        report.waiting.len(),
        report.broken.len()
    );
    println!(
        "Lua {} MB, process grew {} MB",
        engine.memory() / (1024 * 1024),
        resident().saturating_sub(before) / (1024 * 1024)
    );
    println!("\nfiles with errors:");
    for error in &report.broken {
        println!("  {error}");
    }
    println!("\nwaiting:");
    for reason in &report.waiting {
        println!("  {reason}");
    }
    println!("\nnothing tells yet:");
    for (name, count) in &report.unheard {
        println!("{count:6} {name}");
    }
    println!("\nmissing, by functions that need it:");
    for (name, count) in &report.missing {
        println!("  {count:5} {name}");
    }
    let start = Instant::now();
    engine.startup(0);
    println!("\nstartup in {:.2?}", start.elapsed());
    Ok(())
}
