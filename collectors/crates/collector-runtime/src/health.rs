//! A very small HTTP server for container health checks and metrics: `GET /healthz`, `GET /readyz` and `GET /metrics`.
//! No dependency on an HTTP framework; it answers one request per connection and closes.

use crate::stats::Stats;
use std::net::SocketAddr;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};
use tokio::task::JoinHandle;

/// Starts the server. Returns the address it listens on (useful with port 0) and the task handle.
pub async fn serve(
    addr: SocketAddr,
    stats: Arc<Stats>,
) -> std::io::Result<(SocketAddr, JoinHandle<()>)> {
    let listener = TcpListener::bind(addr).await?;
    let local = listener.local_addr()?;
    let handle = tokio::spawn(async move {
        loop {
            let Ok((stream, _)) = listener.accept().await else {
                continue;
            };
            let stats = stats.clone();
            tokio::spawn(async move {
                // A client that never finishes its request must not hold the connection.
                let _ = tokio::time::timeout(Duration::from_secs(5), handle(stream, stats)).await;
            });
        }
    });
    Ok((local, handle))
}

async fn handle(mut stream: TcpStream, stats: Arc<Stats>) {
    // Read until the end of the headers (a client may send the request in several pieces), at most 8 KiB.
    let mut buf = Vec::with_capacity(1024);
    let mut chunk = [0u8; 1024];
    while buf.len() < 8192 && !buf.windows(4).any(|w| w == b"\r\n\r\n") {
        match stream.read(&mut chunk).await {
            Ok(0) | Err(_) => break,
            Ok(n) => buf.extend_from_slice(&chunk[..n]),
        }
    }
    let request = String::from_utf8_lossy(&buf);
    let mut parts = request.lines().next().unwrap_or("").split_whitespace();
    let (method, path) = (parts.next().unwrap_or(""), parts.next().unwrap_or(""));
    let (status, body) = respond(method, path.split('?').next().unwrap_or(""), &stats);
    let response = format!(
        "HTTP/1.1 {status}\r\nContent-Type: text/plain; charset=utf-8\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
        body.len()
    );
    let _ = stream.write_all(response.as_bytes()).await;
    let _ = stream.shutdown().await;
}

fn respond(method: &str, path: &str, stats: &Stats) -> (&'static str, String) {
    if method != "GET" {
        return ("405 Method Not Allowed", "only GET\n".into());
    }
    match path {
        "/healthz" | "/readyz" => {
            let h = stats.health();
            (
                if h.healthy {
                    "200 OK"
                } else {
                    "503 Service Unavailable"
                },
                format!("{}\n", h.detail),
            )
        }
        "/metrics" => ("200 OK", stats.render_metrics()),
        _ => ("404 Not Found", "try /healthz or /metrics\n".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    async fn get(addr: SocketAddr, request_line: &str) -> String {
        let mut s = TcpStream::connect(addr).await.unwrap();
        s.write_all(format!("{request_line}\r\nHost: x\r\n\r\n").as_bytes())
            .await
            .unwrap();
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        out
    }

    #[tokio::test]
    async fn a_request_sent_in_pieces_is_answered_without_a_reset() {
        let stats = Stats::new("test", None);
        stats.set_ready();
        let (addr, handle) = serve("127.0.0.1:0".parse().unwrap(), stats).await.unwrap();
        let mut s = TcpStream::connect(addr).await.unwrap();
        for piece in ["GET ", "/healthz", " HTTP/1.1\r\n", "Host: x\r\n", "\r\n"] {
            s.write_all(piece.as_bytes()).await.unwrap();
            s.flush().await.unwrap();
            tokio::time::sleep(std::time::Duration::from_millis(20)).await;
        }
        let mut out = String::new();
        s.read_to_string(&mut out).await.unwrap();
        assert!(out.starts_with("HTTP/1.1 200"), "{out}");
        handle.abort();
    }

    #[tokio::test]
    async fn serves_health_and_metrics_and_rejects_the_rest() {
        let stats = Stats::new("test", None);
        let (addr, handle) = serve("127.0.0.1:0".parse().unwrap(), stats.clone())
            .await
            .unwrap();

        let starting = get(addr, "GET /healthz HTTP/1.1").await;
        assert!(starting.starts_with("HTTP/1.1 503"), "{starting}");
        assert!(starting.ends_with("starting\n"));

        stats.set_ready();
        let ok = get(addr, "GET /healthz HTTP/1.1").await;
        assert!(ok.starts_with("HTTP/1.1 200 OK"), "{ok}");
        assert!(ok.contains("Content-Length: 3"));
        assert!(
            get(addr, "GET /readyz?x=1 HTTP/1.1")
                .await
                .starts_with("HTTP/1.1 200")
        );

        stats.read(5);
        let metrics = get(addr, "GET /metrics HTTP/1.1").await;
        assert!(
            metrics.contains("collector_events_read_total{service=\"test\"} 5"),
            "{metrics}"
        );

        assert!(
            get(addr, "GET /nope HTTP/1.1")
                .await
                .starts_with("HTTP/1.1 404")
        );
        assert!(
            get(addr, "POST /healthz HTTP/1.1")
                .await
                .starts_with("HTTP/1.1 405")
        );
        assert!(get(addr, "garbage").await.starts_with("HTTP/1.1 405"));
        handle.abort();
    }

    #[tokio::test]
    async fn a_client_that_sends_nothing_does_not_block_others() {
        let stats = Stats::new("test", None);
        stats.set_ready();
        let (addr, handle) = serve("127.0.0.1:0".parse().unwrap(), stats).await.unwrap();
        let _idle = TcpStream::connect(addr).await.unwrap(); // connects, never sends
        let ok = tokio::time::timeout(Duration::from_secs(2), get(addr, "GET /healthz HTTP/1.1"))
            .await
            .unwrap();
        assert!(ok.starts_with("HTTP/1.1 200"));
        handle.abort();
    }
}
