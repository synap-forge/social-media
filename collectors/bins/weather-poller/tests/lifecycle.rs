//! The binary starts, reports healthy, and stops cleanly on SIGTERM. It runs the real executable.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn data_dir() -> PathBuf {
    [env!("CARGO_MANIFEST_DIR"), "..", "..", "fixtures", "data"]
        .iter()
        .collect()
}

fn start(envs: &[(&str, String)]) -> (Child, mpsc::Receiver<String>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_weather-poller"));
    cmd.env_clear().stderr(Stdio::piped()).stdout(Stdio::null());
    for (k, v) in envs {
        cmd.env(k, v);
    }
    let mut child = cmd.spawn().expect("the binary starts");
    let (tx, rx) = mpsc::channel();
    let stderr = child.stderr.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stderr).lines().map_while(Result::ok) {
            let _ = tx.send(line);
        }
    });
    (child, rx)
}

fn wait_for_line(rx: &mpsc::Receiver<String>, needle: &str, secs: u64) -> String {
    let end = Instant::now() + Duration::from_secs(secs);
    let mut seen = Vec::new();
    while Instant::now() < end {
        if let Ok(line) = rx.recv_timeout(Duration::from_millis(100)) {
            if line.contains(needle) {
                return line;
            }
            seen.push(line);
        }
    }
    panic!("never saw {needle:?}; output so far:\n{}", seen.join("\n"));
}

fn get(addr: &str, path: &str) -> String {
    let mut s = TcpStream::connect(addr).expect("health endpoint accepts connections");
    s.set_read_timeout(Some(Duration::from_secs(3))).unwrap();
    write!(s, "GET {path} HTTP/1.1\r\nHost: x\r\n\r\n").unwrap();
    let mut out = String::new();
    s.read_to_string(&mut out).unwrap();
    out
}

fn wait_exit(child: &mut Child, secs: u64) -> std::process::ExitStatus {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    let _ = child.kill();
    panic!("the process did not exit within {secs} s");
}

fn good_env() -> Vec<(&'static str, String)> {
    vec![
        ("FLUSS_BOOTSTRAP", "127.0.0.1:1".into()), // nothing listens there; the writer connects only when it has rows
        ("DATA_DIR", data_dir().display().to_string()),
        ("HEALTH_ADDR", "127.0.0.1:0".into()),
        ("OPEN_METEO_URL", "http://127.0.0.1:1/v1/forecast".into()), // tests never call the real API
    ]
}

#[test]
fn starts_reports_healthy_and_stops_cleanly_on_sigterm() {
    let (mut child, rx) = start(&good_env());
    let line = wait_for_line(&rx, "health endpoint listening", 10);
    let addr = line
        .split("health_addr=")
        .nth(1)
        .expect("the address is in the log line")
        .split_whitespace()
        .next()
        .unwrap()
        .to_string();
    wait_for_line(&rx, "polling plan", 10);

    // Healthy once the data is loaded (it may take a moment after the line above).
    let end = Instant::now() + Duration::from_secs(5);
    let health = loop {
        let r = get(&addr, "/healthz");
        if r.starts_with("HTTP/1.1 200") || Instant::now() > end {
            break r;
        }
        std::thread::sleep(Duration::from_millis(50));
    };
    assert!(health.starts_with("HTTP/1.1 200"), "{health}");

    let metrics = get(&addr, "/metrics");
    assert!(
        metrics.contains("collector_events_written_total{service=\"weather-poller\"} 0"),
        "{metrics}"
    );
    assert!(
        metrics.contains("collector_buffer_capacity{service=\"weather-poller\"} 50000"),
        "{metrics}"
    );

    // SIGTERM, as a container platform sends it.
    let status = Command::new("kill")
        .args(["-TERM", &child.id().to_string()])
        .status()
        .unwrap();
    assert!(status.success());
    wait_for_line(&rx, "shutdown requested", 5);
    let exit = wait_exit(&mut child, 5);
    assert!(exit.success(), "exit status {exit:?}");
}

#[test]
fn bad_configuration_exits_with_code_2_and_lists_every_problem() {
    let (mut child, rx) = start(&[
        ("HEALTH_ADDR", "nonsense".into()),
        ("WRITER_BUFFER", "0".into()),
    ]);
    let exit = wait_exit(&mut child, 10);
    assert_eq!(exit.code(), Some(2));
    let all: Vec<String> = rx.try_iter().collect();
    let text = all.join("\n");
    assert!(text.contains("FLUSS_BOOTSTRAP is required"), "{text}");
    assert!(text.contains("HEALTH_ADDR"), "{text}");
    assert!(
        text.contains("WRITER_BUFFER=0 must be at least 1"),
        "{text}"
    );
}

#[test]
fn a_missing_data_folder_exits_with_code_2() {
    let mut env = good_env();
    env.retain(|(k, _)| *k != "DATA_DIR");
    env.push(("DATA_DIR", "/nonexistent/data".into()));
    let (mut child, rx) = start(&env);
    let exit = wait_exit(&mut child, 10);
    assert_eq!(exit.code(), Some(2));
    let text: Vec<String> = rx.try_iter().collect();
    assert!(
        text.join("\n").contains("/nonexistent/data/keywords"),
        "{}",
        text.join("\n")
    );
}
