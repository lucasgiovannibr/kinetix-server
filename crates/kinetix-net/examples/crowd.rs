// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! A crowd of simulated clients that enter, play and leave, to see how a
//! server holds.
//!
//! `crowd <address> <key.pem> <players.txt> <entries per second> <seconds>`
//!
//! Each line of the list is a session, a character, what it does ("hunt",
//! "town" or "idle") and the spell it casts, between tabs.
#![allow(
    clippy::panic,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::indexing_slicing,
    clippy::print_stdout
)]

use std::{
    env, fs,
    sync::{
        Arc, Mutex,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

use kinetix_protocol::{Cipher, Reader, Writer, XteaKey, body_length, open_plain, seal_plain};
use rsa::{BoxedUint, PrivateKey, PublicKey, hazmat, pkcs1::DecodeRsaPrivateKey};
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::TcpStream,
    time::{sleep, sleep_until, timeout},
};

const COME_BACK: u8 = 0x0F;
const SESSION_ENDED: u8 = 0x18;
const PING: u8 = 0x1D;
const PING_BACK: u8 = 0x1E;
const LOGIN_REFUSED: u8 = 0x14;
/// The first message with the map is larger than any other before it.
const ENTRANCE: usize = 1000;

#[derive(Default)]
struct Seen {
    inside: AtomicUsize,
    deaths: AtomicUsize,
    received: AtomicU64,
    /// Milliseconds from connecting until the world is seen.
    entries: Mutex<Vec<u32>>,
    /// Milliseconds until a ping comes back alone.
    pings: Mutex<Vec<u32>>,
    lost: Mutex<Vec<String>>,
}

struct Bot {
    session: String,
    name: String,
    does: String,
    spell: String,
}

#[tokio::main]
async fn main() {
    let args: Vec<String> = env::args().skip(1).collect();
    let [address, key, list, rate, seconds] = &args[..] else {
        panic!("usage: crowd <address> <key.pem> <players.txt> <entries per second> <seconds>");
    };
    let key = PrivateKey::from_pkcs1_pem(&fs::read_to_string(key).unwrap()).unwrap();
    let key = Arc::new(key.to_public_key());
    let gap = Duration::from_secs_f64(1.0 / rate.parse::<f64>().unwrap());
    let playing = Duration::from_secs(seconds.parse().unwrap());
    let seen = Arc::new(Seen::default());
    let list = fs::read_to_string(list).unwrap();
    let bots = list.lines().map(|line| {
        let parts: Vec<&str> = line.split('\t').collect();
        Bot {
            session: parts[0].into(),
            name: parts[1].into(),
            does: parts[2].into(),
            spell: parts[3].into(),
        }
    });
    let bots: Vec<_> = bots.collect();
    let start = Instant::now();
    let last_entry = gap * u32::try_from(bots.len()).unwrap();
    let end = start + last_entry + playing;
    let mut tasks = Vec::new();
    for (bot, number) in bots.into_iter().zip(0u32..) {
        let (address, key, seen) = (address.clone(), Arc::clone(&key), Arc::clone(&seen));
        tasks.push(tokio::spawn(async move {
            sleep_until((start + gap * number).into()).await;
            let name = bot.name.clone();
            let mut result = play(&address, &key, &bot, &seen, end).await;
            // Who died is sent out, and comes back.
            while result == Ok(true) && Instant::now() < end {
                seen.deaths.fetch_add(1, Relaxed);
                seen.inside.fetch_sub(1, Relaxed);
                result = play(&address, &key, &bot, &seen, end).await;
            }
            if let Err(reason) = result {
                let when = start.elapsed().as_secs();
                seen.lost
                    .lock()
                    .unwrap()
                    .push(format!("{when}s {name}: {reason}"));
            }
        }));
    }
    while Instant::now() < end {
        sleep(Duration::from_secs(5)).await;
        tell(&seen, start, 5);
    }
    for task in tasks {
        // A bot that broke counts as lost, not as the end of the others.
        if let Err(problem) = task.await {
            seen.lost.lock().unwrap().push(problem.to_string());
        }
    }
    let lost = seen.lost.lock().unwrap();
    println!("{} deaths, lost {}", seen.deaths.load(Relaxed), lost.len());
    for line in lost.iter().take(12) {
        println!("  {line}");
    }
}

fn tell(seen: &Seen, start: Instant, seconds: u64) {
    let entries = summary(&mut seen.entries.lock().unwrap());
    let pings = summary(&mut seen.pings.lock().unwrap());
    println!(
        "{:>4}s inside {:>5} | entry ms {entries} | ping ms {pings} | {} KB/s",
        start.elapsed().as_secs(),
        seen.inside.load(Relaxed),
        seen.received.swap(0, Relaxed) / 1024 / seconds,
    );
}

/// How many there were, the middle one, the one 99% do not pass and the worst.
fn summary(all: &mut Vec<u32>) -> String {
    all.sort_unstable();
    let text = match all.len() {
        0 => "-".into(),
        n => format!(
            "n={n} p50={} p99={} max={}",
            all[n / 2],
            all[n * 99 / 100],
            all[n - 1]
        ),
    };
    all.clear();
    text
}

fn millis(since: Instant) -> u32 {
    u32::try_from(since.elapsed().as_millis()).unwrap()
}

/// True if the server sent it out, as it does with who died.
async fn play(
    address: &str,
    key: &PublicKey,
    bot: &Bot,
    seen: &Seen,
    end: Instant,
) -> Result<bool, String> {
    let began = Instant::now();
    let failed = |error: std::io::Error| error.to_string();
    let mut stream = TcpStream::connect(address).await.map_err(failed)?;
    stream.set_nodelay(true).map_err(failed)?;
    let mut body = Vec::new();
    read_body(&mut stream, &mut body).await.map_err(failed)?;
    let session_key = XteaKey(rand::random());
    let login = login_message(&body, bot, &session_key, key);
    stream.write_all(&login).await.map_err(failed)?;

    let Cipher {
        mut sealer,
        mut opener,
        ..
    } = Cipher::new(session_key);
    let (mut reader, mut writer) = stream.into_split();
    let asked = Mutex::new(None::<Instant>);
    let (entered, enters) = tokio::sync::oneshot::channel();
    let listen = async {
        let mut entered = Some(entered);
        let mut body = Vec::new();
        loop {
            read_body(&mut reader, &mut body).await.map_err(failed)?;
            seen.received.fetch_add(body.len() as u64 + 2, Relaxed);
            let payload = opener.open(&mut body).map_err(|error| error.to_string())?;
            if payload.first() == Some(&LOGIN_REFUSED) && entered.is_some() {
                let reason = Reader::new(&payload[1..]).text().unwrap_or_default();
                return Err(format!("refused: {reason}"));
            }
            // The last message of a session comes alone or at the end.
            if entered.is_none() && payload.iter().rev().nth(1) == Some(&SESSION_ENDED) {
                return Ok(true);
            }
            if payload == [PING_BACK]
                && let Some(asked) = asked.lock().unwrap().take()
            {
                seen.pings.lock().unwrap().push(millis(asked));
            }
            if payload.len() >= ENTRANCE
                && let Some(entered) = entered.take()
            {
                seen.entries.lock().unwrap().push(millis(began));
                seen.inside.fetch_add(1, Relaxed);
                let _ = entered.send(());
            }
        }
    };
    let act = async {
        if enters.await.is_err() {
            return Ok(false);
        }
        let mut turn = 0u32;
        while Instant::now() < end {
            sleep(Duration::from_millis(rand::random_range(400..800))).await;
            turn += 1;
            let mut message = Writer::default();
            if turn.is_multiple_of(4) {
                *asked.lock().unwrap() = Some(Instant::now());
                message.u8(PING);
            } else if turn % 20 == 3 {
                // Nothing happens unless it is dead.
                message.u8(COME_BACK);
            } else if bot.does == "hunt" && turn % 4 == 2 {
                say(&mut message, &bot.spell);
            } else if bot.does == "town" && turn % 40 == 2 {
                say(&mut message, "does anyone sell a rope?");
            } else if bot.does != "idle" {
                message.u8(rand::random_range(0x65..=0x68));
            } else {
                continue;
            }
            let message = sealer.seal(message.as_bytes()).unwrap();
            writer.write_all(&message).await.map_err(failed)?;
        }
        // Leaves as a player does, and by pulling the plug if it may not.
        let quit = sealer.seal(&[0x14]).unwrap();
        writer.write_all(&quit).await.map_err(failed)?;
        sleep(Duration::from_secs(2)).await;
        Ok(false)
    };
    let result = tokio::select! {
        result = listen => result,
        result = act => result,
    };
    if Instant::now() >= end {
        Ok(false)
    } else {
        result
    }
}

fn say(message: &mut Writer, text: &str) {
    message.u8(0x96).u8(1).text(text);
}

async fn read_body(
    stream: &mut (impl AsyncReadExt + Unpin),
    body: &mut Vec<u8>,
) -> std::io::Result<()> {
    let mut header = [0; 2];
    timeout(Duration::from_secs(90), stream.read_exact(&mut header)).await??;
    body.resize(body_length(header), 0);
    stream.read_exact(body).await?;
    Ok(())
}

/// Answers the challenge as the 15.40 client does.
fn login_message(challenge: &[u8], bot: &Bot, secret: &XteaKey, key: &PublicKey) -> Vec<u8> {
    let mut challenge = Reader::new(open_plain(challenge).unwrap());
    challenge.u8().unwrap();
    let (time, random) = (challenge.u32().unwrap(), challenge.u8().unwrap());
    let mut block = Writer::new(0);
    for part in secret.0 {
        block.u32(part);
    }
    block.u8(0).text(&bot.session).text(&bot.name);
    block.u32(time).u8(random);
    let mut block = block.into_bytes();
    block.resize(128, 0);
    let number = BoxedUint::from_be_slice(&block, 1024).unwrap();
    let block = hazmat::rsa_encrypt(key, &number).unwrap().to_be_bytes();
    let mut login = Writer::new(0x0A);
    login.u16(2).u16(1540).u32(1540);
    login.text("1540").text("assets").u8(0);
    let mut login = login.into_bytes();
    login.extend_from_slice(&block);
    seal_plain(&login).unwrap()
}
