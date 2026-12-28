//! The binary starts, reports not ready while it has no broker connection, and stops cleanly on SIGTERM.
//! It runs the real executable. The broker address is a closed local port, so no test touches the network.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

fn start(envs: &[(&str, String)]) -> (Child, mpsc::Receiver<String>) {
    let mut cmd = Command::new(env!("CARGO_BIN_EXE_jetstream-reader"));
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
        ("FLUSS_BOOTSTRAP", "127.0.0.1:1".into()),
        (
            "FINGERPRINT_KEY",
            "test-secret-that-is-long-enough-000".into(),
        ),
        ("HEALTH_ADDR", "127.0.0.1:0".into()),
        ("JETSTREAM_URLS", "ws://127.0.0.1:1/subscribe".into()), // nothing listens there
        ("CURSOR_STORE", "none".into()),
        ("BACKOFF_MIN_SECONDS", "1".into()),
    ]
}

#[test]
fn starts_is_not_ready_without_a_server_and_stops_cleanly_on_sigterm() {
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
    wait_for_line(&rx, "cannot connect to Jetstream", 10);

    // Not ready: it has never been connected. The process itself keeps retrying.
    assert!(get(&addr, "/healthz").starts_with("HTTP/1.1 503"));
    let metrics = get(&addr, "/metrics");
    assert!(
        metrics.contains("collector_events_read_total{service=\"jetstream-reader\"} 0"),
        "{metrics}"
    );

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
fn bad_configuration_exits_with_code_2() {
    let mut env = good_env();
    env.push(("CURSOR_STORE", "somewhere".into()));
    env.push(("JETSTREAM_URLS", "https://example.org/".into()));
    let (mut child, rx) = start(&env);
    let exit = wait_exit(&mut child, 10);
    assert_eq!(exit.code(), Some(2));
    let text: Vec<String> = rx.try_iter().collect();
    let text = text.join("\n");
    assert!(text.contains("must start with wss:// or ws://"), "{text}");
    assert!(text.contains("CURSOR_STORE"), "{text}");
}

#[test]
fn a_missing_or_short_fingerprint_key_exits_with_code_2() {
    for key in [None, Some("short")] {
        let mut env = good_env();
        env.retain(|(k, _)| *k != "FINGERPRINT_KEY");
        if let Some(key) = key {
            env.push(("FINGERPRINT_KEY", key.into()));
        }
        let (mut child, rx) = start(&env);
        assert_eq!(wait_exit(&mut child, 10).code(), Some(2));
        let text: Vec<String> = rx.try_iter().collect();
        assert!(text.join("\n").contains("FINGERPRINT_KEY"));
    }
}
