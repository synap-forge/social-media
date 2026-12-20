//! End-to-end replay: the real `jetstream-reader`, `alerts-reader` and `weather-poller` binaries run against mock
//! sources that serve the saved fixtures, and write into a real Fluss database. A second step (`tools/e2e/run.sh`)
//! reads the rows back through Flink SQL and compares them with `expected.json`, which this tool writes.
//!
//! The mock posts carry canary strings (a DID, a record key, a content id, a handle in a mention, and the text of
//! every post). `canaries.txt` lists them: none may appear in any Fluss table or in any log of the three binaries.
//! This tool checks the logs itself; the script checks the tables.
//!
//! Environment: `BIN_DIR` (the three binaries), `DATA_DIR`, `FIXTURES`, `OUT_DIR`, `FLUSS_BOOTSTRAP`, `FLUSS_DATABASE`.

use futures_util::SinkExt;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::{ExitCode, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};
use tokio::io::{AsyncBufReadExt, AsyncReadExt, AsyncWriteExt, BufReader};
use tokio::net::{TcpListener, TcpStream};
use tokio::process::{Child, Command};
use tokio_tungstenite::accept_async;
use tokio_tungstenite::tungstenite::Message as Frame;

const DID: &str = "did:plc:e2ecanarydid7f3a";
const RKEY: &str = "e2ecanaryrkey7f3a";
const CID: &str = "bafye2ecanarycid7f3a";
const HANDLE: &str = "e2ecanaryhandle7f3a.bsky.example";

fn env(name: &str) -> Result<String, String> {
    std::env::var(name).map_err(|_| format!("{name} is required"))
}

struct Config {
    bin_dir: PathBuf,
    data_dir: PathBuf,
    fixtures: PathBuf,
    out_dir: PathBuf,
    bootstrap: String,
    database: String,
}

impl Config {
    fn read() -> Result<Self, String> {
        Ok(Self {
            bin_dir: env("BIN_DIR")?.into(),
            data_dir: env("DATA_DIR")?.into(),
            fixtures: env("FIXTURES")?.into(),
            out_dir: env("OUT_DIR")?.into(),
            bootstrap: env("FLUSS_BOOTSTRAP")?,
            database: env("FLUSS_DATABASE")?,
        })
    }
}

struct Post {
    text: String,
    langs: Vec<String>,
    events: Vec<(String, String)>,
}

fn read_posts(fixtures: &Path) -> Result<Vec<Post>, String> {
    let raw =
        std::fs::read_to_string(fixtures.join("posts/posts.json")).map_err(|e| e.to_string())?;
    let v: Value = serde_json::from_str(&raw).map_err(|e| e.to_string())?;
    let mut posts = Vec::new();
    for p in v["posts"].as_array().ok_or("no posts")? {
        posts.push(Post {
            text: p["text"].as_str().ok_or("text")?.to_string(),
            langs: p["langs"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .filter_map(|l| l.as_str().map(String::from))
                        .collect()
                })
                .unwrap_or_default(),
            events: p["expect"]["events"]
                .as_array()
                .map(|a| {
                    a.iter()
                        .map(|e| {
                            (
                                e[0].as_str().unwrap_or("").to_string(),
                                e[1].as_str().unwrap_or("").to_string(),
                            )
                        })
                        .collect()
                })
                .unwrap_or_default(),
        });
    }
    Ok(posts)
}

fn now_us() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_micros() as i64
}

/// The Jetstream messages: every fixture post as a new post, with the identifiers a real message carries, plus a like,
/// a delete and an identity event that must be ignored.
fn jetstream_frames(posts: &[Post]) -> Vec<String> {
    let base = now_us() - 10_000_000;
    let mut frames = Vec::new();
    for (i, p) in posts.iter().enumerate() {
        let t = base + i as i64 * 1_000;
        frames.push(
            json!({
                "did": DID, "time_us": t, "kind": "commit",
                "commit": {"rev": "3e2e", "operation": "create", "collection": "app.bsky.feed.post",
                           "rkey": RKEY, "cid": CID,
                           "record": {"$type": "app.bsky.feed.post", "createdAt": "2026-12-20T00:00:00.000Z",
                                      "langs": p.langs, "text": p.text,
                                      "facets": [{"features": [{"$type": "app.bsky.richtext.facet#mention", "did": DID}],
                                                  "index": {"byteStart": 0, "byteEnd": 1}, "handle": HANDLE}]}}
            })
            .to_string(),
        );
        if i % 10 == 0 {
            frames.push(
                json!({"did": DID, "time_us": t + 1, "kind": "commit",
                       "commit": {"operation": "create", "collection": "app.bsky.feed.like", "rkey": RKEY,
                                  "record": {"subject": {"uri": format!("at://{DID}/app.bsky.feed.post/{RKEY}"), "cid": CID}}}})
                .to_string(),
            );
        }
    }
    let t = base + posts.len() as i64 * 1_000 + 10;
    frames.push(
        json!({"did": DID, "time_us": t, "kind": "commit",
               "commit": {"operation": "delete", "collection": "app.bsky.feed.post", "rkey": RKEY}})
        .to_string(),
    );
    frames.push(json!({"did": DID, "time_us": t + 1, "kind": "identity", "identity": {"did": DID, "handle": HANDLE}}).to_string());
    frames
}

async fn serve_jetstream(frames: Vec<String>, sent: Arc<Mutex<usize>>) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let frames = frames.clone();
            let sent = sent.clone();
            tokio::spawn(async move {
                let Ok(mut ws) = accept_async(stream).await else {
                    return;
                };
                for f in frames {
                    if ws.send(Frame::Text(f.into())).await.is_err() {
                        return;
                    }
                    *sent.lock().unwrap() += 1;
                }
                tokio::time::sleep(Duration::from_secs(600)).await;
            });
        }
    });
    Ok(format!("ws://{addr}/subscribe"))
}

struct CapFile {
    date: String,
    office: String,
    hour: String,
    name: String,
    body: Vec<u8>,
}

fn read_cap(fixtures: &Path) -> Result<Vec<CapFile>, String> {
    let mut out = Vec::new();
    // `cap` has older messages from other regions; `cap-halifax` has messages that cover a tracked place.
    let mut entries = Vec::new();
    for dir in ["cap", "cap-halifax"] {
        for entry in std::fs::read_dir(fixtures.join(dir)).map_err(|e| e.to_string())? {
            entries.push(entry);
        }
    }
    for entry in entries {
        let path = entry.map_err(|e| e.to_string())?.path();
        if path.extension().and_then(|e| e.to_str()) != Some("cap") {
            continue;
        }
        let name = path.file_name().unwrap().to_string_lossy().to_string();
        // T_WWCN16_C_CWHX_202612190318_1286816364.cap: the office is the fourth part, the minute the fifth.
        let parts: Vec<&str> = name.split('_').collect();
        let (office, minute) = (parts.get(3).ok_or("office")?, parts.get(4).ok_or("minute")?);
        out.push(CapFile {
            date: minute[..8].to_string(),
            hour: minute[8..10].to_string(),
            office: office.to_string(),
            name: name.clone(),
            body: std::fs::read(&path).map_err(|e| e.to_string())?,
        });
    }
    out.sort_by(|a, b| a.name.cmp(&b.name));
    Ok(out)
}

fn listing(links: &[String]) -> String {
    let mut s = String::from("<html><body><a href=\"../\">Parent Directory</a>\n");
    for l in links {
        s.push_str(&format!("<a href=\"{l}\">{l}</a>\n"));
    }
    s.push_str("</body></html>");
    s
}

fn uniq(mut v: Vec<String>) -> Vec<String> {
    v.sort();
    v.dedup();
    v
}

/// A small HTTP server for the CAP directory tree and the Open-Meteo forecast.
async fn serve_http(cap: Vec<CapFile>, forecast: Vec<u8>) -> std::io::Result<String> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let addr = listener.local_addr()?;
    let cap = Arc::new(cap);
    let forecast = Arc::new(forecast);
    tokio::spawn(async move {
        while let Ok((stream, _)) = listener.accept().await {
            let (cap, forecast) = (cap.clone(), forecast.clone());
            tokio::spawn(async move {
                let _ = handle_http(stream, &cap, &forecast).await;
            });
        }
    });
    Ok(format!("http://{addr}"))
}

async fn handle_http(
    mut stream: TcpStream,
    cap: &[CapFile],
    forecast: &[u8],
) -> std::io::Result<()> {
    let mut buf = Vec::new();
    let mut chunk = [0u8; 2048];
    while !buf.windows(4).any(|w| w == b"\r\n\r\n") && buf.len() < 16_384 {
        let n = stream.read(&mut chunk).await?;
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&chunk[..n]);
    }
    let text = String::from_utf8_lossy(&buf).to_string();
    let path = text.split_whitespace().nth(1).unwrap_or("/").to_string();
    let path_only = path.split('?').next().unwrap_or("/");
    let (status, ctype, body): (&str, &str, Vec<u8>) = if path_only == "/v1/forecast" {
        ("200 OK", "application/json", forecast.to_vec())
    } else if let Some(rest) = path_only.strip_prefix("/today/alerts/cap/") {
        let parts: Vec<&str> = rest.split('/').filter(|p| !p.is_empty()).collect();
        match parts.as_slice() {
            [date] => {
                let offices = uniq(
                    cap.iter()
                        .filter(|f| f.date == *date)
                        .map(|f| format!("{}/", f.office))
                        .collect(),
                );
                if offices.is_empty() {
                    ("404 Not Found", "text/plain", b"no".to_vec())
                } else {
                    ("200 OK", "text/html", listing(&offices).into_bytes())
                }
            }
            [date, office] => {
                let hours = uniq(
                    cap.iter()
                        .filter(|f| f.date == *date && f.office == *office)
                        .map(|f| format!("{}/", f.hour))
                        .collect(),
                );
                ("200 OK", "text/html", listing(&hours).into_bytes())
            }
            [date, office, hour] => {
                let files: Vec<String> = cap
                    .iter()
                    .filter(|f| f.date == *date && f.office == *office && f.hour == *hour)
                    .map(|f| f.name.clone())
                    .collect();
                ("200 OK", "text/html", listing(&files).into_bytes())
            }
            [date, office, hour, name] => match cap.iter().find(|f| {
                f.date == *date && f.office == *office && f.hour == *hour && f.name == *name
            }) {
                Some(f) => ("200 OK", "application/xml", f.body.clone()),
                None => ("404 Not Found", "text/plain", b"no".to_vec()),
            },
            _ => ("404 Not Found", "text/plain", b"no".to_vec()),
        }
    } else {
        ("404 Not Found", "text/plain", b"no".to_vec())
    };
    let head = format!(
        "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    );
    stream.write_all(head.as_bytes()).await?;
    stream.write_all(&body).await?;
    stream.shutdown().await
}

struct Service {
    name: &'static str,
    child: Child,
    lines: Arc<Mutex<Vec<String>>>,
}

fn spawn(cfg: &Config, name: &'static str, extra: &[(&str, String)]) -> Result<Service, String> {
    let mut cmd = Command::new(cfg.bin_dir.join(name));
    cmd.env_clear()
        .env("FLUSS_BOOTSTRAP", &cfg.bootstrap)
        .env("FLUSS_DATABASE", &cfg.database)
        .env("DATA_DIR", &cfg.data_dir)
        .env("HEALTH_ADDR", "127.0.0.1:0")
        .stdout(Stdio::null())
        .stderr(Stdio::piped());
    for (k, v) in extra {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().map_err(|e| format!("{name}: {e}"))?;
    let stderr = child.stderr.take().unwrap();
    let lines = Arc::new(Mutex::new(Vec::new()));
    let sink = lines.clone();
    tokio::spawn(async move {
        let mut reader = BufReader::new(stderr).lines();
        while let Ok(Some(line)) = reader.next_line().await {
            sink.lock().unwrap().push(line);
        }
    });
    Ok(Service { name, child, lines })
}

async fn wait_until(what: &str, secs: u64, mut done: impl FnMut() -> bool) -> Result<(), String> {
    let end = tokio::time::Instant::now() + Duration::from_secs(secs);
    while tokio::time::Instant::now() < end {
        if done() {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(200)).await;
    }
    Err(format!("timed out waiting for {what}"))
}

async fn run() -> Result<(), String> {
    let cfg = Config::read()?;
    std::fs::create_dir_all(&cfg.out_dir).map_err(|e| e.to_string())?;
    let posts = read_posts(&cfg.fixtures)?;
    let cap = read_cap(&cfg.fixtures)?;
    let cap_count = cap.len();
    let oldest = cap
        .iter()
        .map(|f| f.date.clone())
        .min()
        .ok_or("no CAP fixtures")?;
    let forecast = std::fs::read(cfg.fixtures.join("open-meteo/forecast-11-places.json"))
        .map_err(|e| e.to_string())?;

    let frames = jetstream_frames(&posts);
    let sent = Arc::new(Mutex::new(0usize));
    let frame_count = frames.len();
    let ws_url = serve_jetstream(frames, sent.clone())
        .await
        .map_err(|e| e.to_string())?;
    let http = serve_http(cap, forecast).await.map_err(|e| e.to_string())?;

    // Hours back to the oldest fixture file, plus a margin, so the catch-up window covers every fixture.
    let days_back = {
        let y: i64 = oldest[..4].parse().unwrap_or(2026);
        let m: i64 = oldest[4..6].parse().unwrap_or(1);
        let d: i64 = oldest[6..8].parse().unwrap_or(1);
        let days = |y: i64, m: i64, d: i64| {
            let (y, m) = if m <= 2 { (y - 1, m + 9) } else { (y, m - 3) };
            365 * y + y / 4 - y / 100 + y / 400 + (153 * m + 2) / 5 + d
        };
        let now_days = now_us() / 1_000_000 / 86_400;
        let unix_days_of_oldest = days(y, m, d) - days(1970, 1, 1);
        (now_days - unix_days_of_oldest).max(0) + 2
    };

    let mut services = vec![
        spawn(
            &cfg,
            "jetstream-reader",
            &[
                ("JETSTREAM_URLS", ws_url),
                ("CURSOR_STORE", "none".into()),
                ("SUMMARY_SECONDS", "1".into()),
            ],
        )?,
        spawn(
            &cfg,
            "alerts-reader",
            &[
                ("AMQP_URI", "amqp://127.0.0.1:1/%2f".into()),
                ("CAP_LISTING_BASE", format!("{http}/today/alerts/cap/")),
                ("CAP_FALLBACK_BASE", format!("{http}/")),
                ("CATCHUP_HOURS", (days_back * 24).to_string()),
            ],
        )?,
        spawn(
            &cfg,
            "weather-poller",
            &[
                ("OPEN_METEO_URL", format!("{http}/v1/forecast")),
                ("POLL_INTERVAL_SECONDS", "3600".into()),
            ],
        )?,
    ];

    let alerts_lines = services[1].lines.clone();
    let poller_lines = services[2].lines.clone();
    wait_until("the Jetstream frames to be sent", 60, || {
        *sent.lock().unwrap() >= frame_count
    })
    .await?;
    wait_until("the CAP files to be processed", 90, || {
        alerts_lines
            .lock()
            .unwrap()
            .iter()
            .filter(|l| l.contains("CAP message processed"))
            .count()
            >= cap_count
    })
    .await?;
    wait_until("the weather poll", 60, || {
        poller_lines
            .lock()
            .unwrap()
            .iter()
            .any(|l| l.contains("cycle") || l.contains("observations"))
    })
    .await
    .ok();
    // Let the writers flush (they flush every second), then stop everything the way an operator would.
    tokio::time::sleep(Duration::from_secs(5)).await;
    for s in &services {
        if let Some(pid) = s.child.id() {
            // The slim image has no `kill` program, so send the signal directly.
            // SAFETY: `kill` only sends a signal to a process this program started.
            unsafe {
                libc::kill(pid as libc::pid_t, libc::SIGTERM);
            }
        }
    }
    let mut exits = BTreeMap::new();
    for s in &mut services {
        let status = tokio::time::timeout(Duration::from_secs(20), s.child.wait())
            .await
            .map_err(|_| format!("{} did not stop", s.name))?
            .map_err(|e| e.to_string())?;
        exits.insert(s.name, status.code());
    }

    // What the rows must be.
    let mut expected_posts: BTreeMap<String, u64> = BTreeMap::new();
    for p in &posts {
        for (place, topic) in &p.events {
            *expected_posts
                .entry(format!("{place}|{topic}"))
                .or_default() += 1;
        }
    }
    let alert_events: u64 = alerts_lines
        .lock()
        .unwrap()
        .iter()
        .filter(|l| l.contains("CAP message processed"))
        .filter_map(|l| {
            l.split("events=")
                .nth(1)?
                .split_whitespace()
                .next()?
                .parse::<u64>()
                .ok()
        })
        .sum();
    let expected = json!({
        "posts": expected_posts,
        "alert_rows": alert_events,
        "observation_rows": 11,
        "exit_codes": exits,
    });
    std::fs::write(
        cfg.out_dir.join("expected.json"),
        serde_json::to_string_pretty(&expected).unwrap(),
    )
    .map_err(|e| e.to_string())?;

    // The canaries, and the check of the logs.
    let mut canaries: Vec<String> = vec![DID.into(), RKEY.into(), CID.into(), HANDLE.into()];
    // An empty or very short text would match everything; the longer ones are what a leak would look like.
    canaries.extend(
        posts
            .iter()
            .filter(|p| p.text.chars().count() >= 12)
            .map(|p| p.text.clone()),
    );
    std::fs::write(cfg.out_dir.join("canaries.txt"), canaries.join("\n") + "\n")
        .map_err(|e| e.to_string())?;
    let mut leaks = Vec::new();
    for s in &services {
        let lines = s.lines.lock().unwrap();
        std::fs::write(
            cfg.out_dir.join(format!("{}.log", s.name)),
            lines.join("\n") + "\n",
        )
        .map_err(|e| e.to_string())?;
        for (n, line) in lines.iter().enumerate() {
            for c in &canaries {
                if line.contains(c.as_str()) {
                    leaks.push(format!(
                        "{} line {}: contains a canary ({} characters)",
                        s.name,
                        n + 1,
                        c.len()
                    ));
                }
            }
        }
    }
    println!("{}", serde_json::to_string_pretty(&expected).unwrap());
    if exits.values().any(|c| *c != Some(0)) {
        return Err(format!("a binary did not exit 0: {exits:?}"));
    }
    if !leaks.is_empty() {
        return Err(format!(
            "the logs leak ({} places), first: {}",
            leaks.len(),
            leaks[..leaks.len().min(5)].join("; ")
        ));
    }
    println!(
        "logs: no canary found in {} lines",
        services
            .iter()
            .map(|s| s.lines.lock().unwrap().len())
            .sum::<usize>()
    );
    Ok(())
}

#[tokio::main]
async fn main() -> ExitCode {
    match run().await {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("e2e-replay failed: {e}");
            ExitCode::FAILURE
        }
    }
}
