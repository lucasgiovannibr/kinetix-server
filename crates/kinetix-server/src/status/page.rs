// Kinetix Server - Copyright (C) 2026 Lucas Giovanni
// SPDX-License-Identifier: GPL-2.0-only

//! The page about how the server is doing, for its own computer only. It
//! answers three fixed addresses and never does anything to the game.

use std::{fmt::Write as _, sync::Arc, time::Duration};

use serde::Serialize;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, TcpStream},
    sync::Semaphore,
    time::timeout,
};
use tracing::debug;

use super::{Board, Problem, Sample};

/// A whole visit has to fit in this.
const DEADLINE: Duration = Duration::from_secs(5);
const MOST_VISITS: usize = 16;
/// Far more than what a browser sends.
const LONGEST_REQUEST: usize = 16 * 1024;

const PAGE: &str = include_str!("page.html");

#[derive(Serialize)]
struct Told<'a> {
    world: &'a str,
    up_seconds: u64,
    problems: Vec<Problem>,
    /// The last hour, from the oldest.
    samples: &'a [Sample],
}

/// Answers until the server ends.
pub async fn serve(listener: TcpListener, board: Arc<Board>) {
    let visits = Arc::new(Semaphore::new(MOST_VISITS));
    loop {
        let Ok(visit) = Arc::clone(&visits).acquire_owned().await else {
            return;
        };
        let stream = match listener.accept().await {
            Ok((stream, _)) => stream,
            Err(problem) => {
                debug!("could not accept a visit to the status page: {problem}");
                tokio::time::sleep(Duration::from_millis(100)).await;
                continue;
            }
        };
        let board = Arc::clone(&board);
        tokio::spawn(async move {
            // Whoever is slow or leaves only loses the answer.
            let _ = timeout(DEADLINE, answer(stream, &board)).await;
            drop(visit);
        });
    }
}

async fn answer(mut stream: TcpStream, board: &Board) -> std::io::Result<()> {
    let mut request = Vec::new();
    while !request.windows(4).any(|end| end == b"\r\n\r\n") {
        if request.len() > LONGEST_REQUEST || stream.read_buf(&mut request).await? == 0 {
            return Ok(());
        }
    }
    let line = request.split(|&byte| byte == b'\r').next();
    let line = line.and_then(|line| str::from_utf8(line).ok());
    let mut words = line.unwrap_or_default().split(' ');
    let asked = (words.next(), words.next());
    let (state, kind, body) = match asked {
        (Some("GET"), Some("/")) => ("200 OK", "text/html; charset=utf-8", PAGE.to_owned()),
        (Some("GET"), Some("/status.json")) => ("200 OK", "application/json", as_json(board)),
        (Some("GET"), Some("/metrics")) => {
            let kind = "text/plain; version=0.0.4; charset=utf-8";
            ("200 OK", kind, as_metrics(board))
        }
        (Some("GET"), _) => ("404 Not Found", "text/plain", String::new()),
        _ => ("405 Method Not Allowed", "text/plain", String::new()),
    };
    let head = format!(
        "HTTP/1.1 {state}\r\n\
         Content-Type: {kind}\r\n\
         Content-Length: {}\r\n\
         Connection: close\r\n\
         Cache-Control: no-store\r\n\
         X-Content-Type-Options: nosniff\r\n\
         Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; \
         script-src 'unsafe-inline'; connect-src 'self'; frame-ancestors 'none'\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(body.as_bytes()).await?;
    stream.shutdown().await
}

fn as_json(board: &Board) -> String {
    let samples = board.samples();
    let told = Told {
        world: &board.world,
        up_seconds: board.started.elapsed().as_secs(),
        problems: samples.last().map(Sample::problems).unwrap_or_default(),
        samples: &samples,
    };
    serde_json::to_string(&told).unwrap_or_default()
}

/// The last sample as Prometheus and what works like it read.
fn as_metrics(board: &Board) -> String {
    let Some(last) = board.samples().pop() else {
        return String::new();
    };
    let beat = &last.beat;
    let seconds = |microseconds: u32| f64::from(microseconds) / 1e6;
    #[expect(clippy::cast_precision_loss, reason = "they are far too small for it")]
    let all = [
        (
            "up_seconds",
            "counter",
            board.started.elapsed().as_secs() as f64,
        ),
        ("players", "gauge", beat.players as f64),
        ("connections", "gauge", last.connections as f64),
        (
            "game_busy_ratio",
            "gauge",
            f64::from(beat.busy_percent) / 100.0,
        ),
        ("game_turn_median_seconds", "gauge", seconds(beat.p50_us)),
        ("game_turn_p99_seconds", "gauge", seconds(beat.p99_us)),
        ("game_turn_longest_seconds", "gauge", seconds(beat.max_us)),
        ("game_silent_seconds", "gauge", last.silent_for as f64),
        (
            "game_commands_waiting",
            "gauge",
            last.commands_waiting as f64,
        ),
        (
            "memory_bytes",
            "gauge",
            (last.memory_mb * 1024 * 1024) as f64,
        ),
        (
            "scripts_memory_bytes",
            "gauge",
            (beat.scripts_mb * 1024 * 1024) as f64,
        ),
        ("storage_waiting", "gauge", last.storage_waiting as f64),
        ("storage_saves_refused", "gauge", last.refused_saves as f64),
        (
            "storage_out_of_reach",
            "gauge",
            f64::from(u8::from(last.database_away)),
        ),
        ("storage_loads_total", "counter", last.loads as f64),
        (
            "storage_load_longest_seconds",
            "gauge",
            last.longest_load_ms as f64 / 1000.0,
        ),
        ("storage_saves_total", "counter", last.saves as f64),
        (
            "storage_save_longest_seconds",
            "gauge",
            last.longest_save_ms as f64 / 1000.0,
        ),
    ];
    #[expect(clippy::cast_precision_loss, reason = "they are far too small for it")]
    let copies = [
        (
            "copy_failed",
            "gauge",
            f64::from(u8::from(last.copy_failed)),
        ),
        (
            "copy_last_timestamp_seconds",
            "gauge",
            last.copied_at.unwrap_or_default() as f64,
        ),
    ];
    let copies = copies.into_iter().filter(|_| last.copies);
    let mut text = String::new();
    for (name, kind, value) in all.into_iter().chain(copies) {
        // Writing to a text never fails.
        let _ = writeln!(text, "# TYPE kinetix_{name} {kind}\nkinetix_{name} {value}");
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn visit(request: &str) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let address = listener.local_addr().unwrap();
        let board = Board::new("A \"World\"".into());
        let mut sample = Sample::default();
        sample.beat.players = 12;
        board.add(sample);
        tokio::spawn(serve(listener, board));
        let mut stream = TcpStream::connect(address).await.unwrap();
        stream.write_all(request.as_bytes()).await.unwrap();
        let mut answer = String::new();
        stream.read_to_string(&mut answer).await.unwrap();
        answer
    }

    #[tokio::test]
    async fn answers_only_what_there_is() {
        let page = visit("GET / HTTP/1.1\r\nHost: x\r\n\r\n").await;
        assert!(page.starts_with("HTTP/1.1 200") && page.contains("<!doctype html>"));
        let gone = visit("GET /../config.toml HTTP/1.1\r\n\r\n").await;
        assert!(gone.starts_with("HTTP/1.1 404"));
        let posted = visit("POST / HTTP/1.1\r\n\r\n").await;
        assert!(posted.starts_with("HTTP/1.1 405"));
        assert_eq!(visit(&"x".repeat(LONGEST_REQUEST + 1)).await, "");
    }

    #[tokio::test]
    async fn tells_the_numbers() {
        let answer = visit("GET /status.json HTTP/1.1\r\n\r\n").await;
        let (_, body) = answer.split_once("\r\n\r\n").unwrap();
        let told: serde_json::Value = serde_json::from_str(body).unwrap();
        assert_eq!(told["world"], "A \"World\"");
        assert_eq!(told["samples"][0]["players"], 12);
        let metrics = visit("GET /metrics HTTP/1.1\r\n\r\n").await;
        assert!(metrics.contains("\nkinetix_players 12\n"));
    }
}
