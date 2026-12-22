//! Scripted HTTP server for tests: one canned answer per connection, on the loopback only.

use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

/// Status that makes the server read the request and then never answer.
pub const HANG: &str = "HANG";

pub struct MockServer {
    pub url: String,
    /// Head and body of each request.
    requests: Arc<Mutex<Vec<(String, String)>>>,
}

impl MockServer {
    pub async fn start(responses: Vec<(&'static str, String)>) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://127.0.0.1:{}", listener.local_addr().unwrap().port());
        let requests = Arc::new(Mutex::new(Vec::new()));
        let seen = Arc::clone(&requests);
        tokio::spawn(async move {
            let mut hanging = Vec::new();
            for (status, body) in responses {
                let Ok((mut stream, _)) = listener.accept().await else { return };
                let request = read_request(&mut stream).await;
                seen.lock().unwrap().push(request);
                if status == HANG {
                    hanging.push(stream);
                    continue;
                }
                let resp = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{body}",
                    body.len()
                );
                let _ = stream.write_all(resp.as_bytes()).await;
                let _ = stream.shutdown().await;
            }
            // Out of answers: keep hung connections open, refuse new ones.
            drop(listener);
            if !hanging.is_empty() {
                std::future::pending::<()>().await;
            }
        });
        MockServer { url, requests }
    }

    /// Requests received so far.
    pub fn hits(&self) -> usize {
        self.requests.lock().unwrap().len()
    }

    pub fn request_body(&self, index: usize) -> String {
        self.requests.lock().unwrap()[index].1.clone()
    }

    /// Request line and headers.
    pub fn request_head(&self, index: usize) -> String {
        self.requests.lock().unwrap()[index].0.clone()
    }
}

async fn read_request(stream: &mut TcpStream) -> (String, String) {
    let mut data = Vec::new();
    let mut buf = [0u8; 8192];
    loop {
        let n = stream.read(&mut buf).await.unwrap_or(0);
        data.extend_from_slice(&buf[..n]);
        let text = String::from_utf8_lossy(&data);
        if let Some((head, body)) = text.split_once("\r\n\r\n") {
            let expected = head
                .lines()
                .find_map(|l| l.to_ascii_lowercase().strip_prefix("content-length:")?.trim().parse().ok())
                .unwrap_or(0usize);
            if body.len() >= expected || n == 0 {
                return (head.to_string(), body.to_string());
            }
        } else if n == 0 {
            return Default::default();
        }
    }
}
