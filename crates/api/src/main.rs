//! Ahbar API — LOCAL DEVELOPMENT SERVER ONLY.
//!
//! Production deployments use the Cloudflare Worker in `worker/index.js`.
//! This binary exists only for local development and offline integration testing:
//! - Refuses non-loopback bind addresses unless `AHBAR_API_ALLOW_NON_LOOPBACK=1`
//! - Refuses missing/default `AHBAR_HMAC_SECRET` unless `AHBAR_ALLOW_DEV_SECRET=1`
//! - Implements a bounded, Content-Length-aware HTTP/1.1 request reader with timeouts

use ahbar_shared::{
    is_valid_email, verify_subscriber_token, SignalVote, SubscriptionPreferences,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::env;
use std::fs;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;

const MAX_SUBSCRIBERS: usize = 50_000;
const MAX_VOTE_ITEMS: usize = 50_000;
const MAX_HEADER_BYTES: usize = 8 * 1024;
const MAX_BODY_BYTES: usize = 64 * 1024;
const READ_TIMEOUT: Duration = Duration::from_secs(5);
const MIN_SECRET_LEN: usize = 16;

const FORBIDDEN_DEFAULT_SECRETS: &[&str] = &[
    "ahbar-default-dev-hmac-secret-key",
    "changeme",
    "change-me",
    "secret",
    "default",
    "dev",
    "test",
    "password",
    "example",
];

#[derive(Debug, Default, Serialize, Deserialize)]
struct StoreData {
    subscribers: HashMap<String, SubscriptionPreferences>,
    votes: HashMap<String, ItemVoteTally>,
}

#[derive(Debug, Default, Clone, Serialize, Deserialize)]
struct ItemVoteTally {
    signal: u32,
    noise: u32,
}

#[derive(Deserialize)]
struct SubscribeRequest {
    #[serde(flatten)]
    prefs: SubscriptionPreferences,
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    website: Option<String>,
    #[serde(default)]
    company: Option<String>,
    #[serde(default)]
    hp: Option<String>,
    #[serde(default)]
    _gotcha: Option<String>,
}

#[derive(Deserialize)]
struct VoteRequest {
    item_id: String,
    vote: SignalVote,
}

#[derive(Debug, PartialEq, Eq)]
struct RawHttpRequest {
    method: String,
    path: String,
    content_type: String,
    body: String,
}

#[derive(Debug, PartialEq, Eq)]
enum HttpReadError {
    Empty,
    Malformed(&'static str),
    HeadersTooLarge,
    BodyTooLarge,
    IncompleteBody,
    UnsupportedTransferEncoding,
    Timeout,
    Io,
}

impl HttpReadError {
    fn to_http_response(&self) -> (&'static str, &'static str) {
        match self {
            HttpReadError::Empty | HttpReadError::Io => {
                ("400 Bad Request", r#"{"error":"Empty or unreadable request"}"#)
            }
            HttpReadError::Malformed(_) | HttpReadError::IncompleteBody => {
                ("400 Bad Request", r#"{"error":"Malformed HTTP request"}"#)
            }
            HttpReadError::HeadersTooLarge => (
                "431 Request Header Fields Too Large",
                r#"{"error":"Headers too large"}"#,
            ),
            HttpReadError::BodyTooLarge => (
                "413 Payload Too Large",
                r#"{"error":"Request body too large"}"#,
            ),
            HttpReadError::UnsupportedTransferEncoding => (
                "501 Not Implemented",
                r#"{"error":"Transfer-Encoding is not supported on local dev server"}"#,
            ),
            HttpReadError::Timeout => ("408 Request Timeout", r#"{"error":"Request timed out"}"#),
        }
    }
}

#[derive(Debug, PartialEq, Eq)]
struct HttpResponse {
    status: &'static str,
    content_type: &'static str,
    extra_headers: &'static str,
    body: String,
}

impl HttpResponse {
    fn json(status: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "application/json",
            extra_headers: "",
            body: body.into(),
        }
    }

    fn html(status: &'static str, body: impl Into<String>) -> Self {
        Self {
            status,
            content_type: "text/html; charset=utf-8",
            extra_headers: "Content-Security-Policy: default-src 'none'; style-src 'unsafe-inline'; form-action 'self'; base-uri 'none'; frame-ancestors 'none'\r\n",
            body: body.into(),
        }
    }
}

fn validate_bind_addr(bind_addr: &str, allow_non_loopback: bool) -> Result<SocketAddr, String> {
    let addr: SocketAddr = bind_addr
        .parse()
        .map_err(|_| format!("Invalid AHBAR_API_ADDR: {bind_addr}"))?;
    if !addr.ip().is_loopback() && !allow_non_loopback {
        return Err(format!(
            "Refusing to bind local-dev ahbar-api to non-loopback address {addr}. \
             Use worker/ for production or set AHBAR_API_ALLOW_NON_LOOPBACK=1 explicitly."
        ));
    }
    Ok(addr)
}

fn resolve_hmac_secret(raw: Option<&str>, allow_dev_secret: bool) -> Result<String, String> {
    let value = raw.unwrap_or("").trim();
    if value.chars().any(|c| c.is_control()) {
        return Err("AHBAR_HMAC_SECRET must not contain control characters".to_string());
    }
    let is_forbidden = value.len() < MIN_SECRET_LEN
        || FORBIDDEN_DEFAULT_SECRETS
            .iter()
            .any(|s| value.eq_ignore_ascii_case(s));
    if is_forbidden {
        if allow_dev_secret {
            return Ok("ahbar-local-dev-only-insecure-secret".to_string());
        }
        return Err(
            "AHBAR_HMAC_SECRET must be set to a strong (>=16 char) non-default secret \
             (or set AHBAR_ALLOW_DEV_SECRET=1 for local testing)."
                .to_string(),
        );
    }
    Ok(value.to_string())
}

fn has_control_chars(raw: &str) -> bool {
    raw.chars()
        .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
}

fn is_safe_email(raw: &str) -> bool {
    if has_control_chars(raw) {
        return false;
    }
    let normalized = raw.trim().to_ascii_lowercase();
    is_valid_email(&normalized)
}

fn is_honeypot_triggered(req: &SubscribeRequest) -> bool {
    [&req.website, &req.company, &req.hp, &req._gotcha]
        .iter()
        .any(|opt| opt.as_deref().map(|s| !s.trim().is_empty()).unwrap_or(false))
}

fn find_header_end(buf: &[u8]) -> Option<usize> {
    buf.windows(4).position(|w| w == b"\r\n\r\n")
}

async fn read_http_request<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<RawHttpRequest, HttpReadError> {
    read_http_request_with_timeout(reader, READ_TIMEOUT).await
}

async fn read_http_request_with_timeout<R: AsyncRead + Unpin>(
    reader: &mut R,
    timeout: Duration,
) -> Result<RawHttpRequest, HttpReadError> {
    tokio::time::timeout(timeout, read_http_request_inner(reader))
        .await
        .map_err(|_| HttpReadError::Timeout)?
}

async fn read_http_request_inner<R: AsyncRead + Unpin>(
    reader: &mut R,
) -> Result<RawHttpRequest, HttpReadError> {
    let mut header_buf: Vec<u8> = Vec::with_capacity(1024);
    let mut chunk = [0u8; 2048];
    let header_end = loop {
        if let Some(pos) = find_header_end(&header_buf) {
            break pos;
        }
        if header_buf.len() > MAX_HEADER_BYTES {
            return Err(HttpReadError::HeadersTooLarge);
        }
        let n = reader
            .read(&mut chunk)
            .await
            .map_err(|_| HttpReadError::Io)?;
        if n == 0 {
            if header_buf.is_empty() {
                return Err(HttpReadError::Empty);
            }
            return Err(HttpReadError::Malformed("EOF before end of HTTP headers"));
        }
        header_buf.extend_from_slice(&chunk[..n]);
        if find_header_end(&header_buf).is_none() && header_buf.len() > MAX_HEADER_BYTES {
            return Err(HttpReadError::HeadersTooLarge);
        }
    };

    if header_end > MAX_HEADER_BYTES {
        return Err(HttpReadError::HeadersTooLarge);
    }

    let header_str = std::str::from_utf8(&header_buf[..header_end])
        .map_err(|_| HttpReadError::Malformed("Non-UTF8 HTTP headers"))?;
    let mut lines = header_str.split("\r\n");
    let request_line = lines
        .next()
        .ok_or(HttpReadError::Malformed("Missing request line"))?;
    let parts: Vec<&str> = request_line.split_whitespace().collect();
    if parts.len() < 2 {
        return Err(HttpReadError::Malformed("Malformed request line"));
    }
    let method = parts[0].to_string();
    let path = parts[1].to_string();

    let mut content_length: Option<usize> = None;
    let mut content_type = String::new();

    for line in lines {
        if line.is_empty() {
            continue;
        }
        let Some((name, val)) = line.split_once(':') else {
            return Err(HttpReadError::Malformed("Malformed header line"));
        };
        let name_trim = name.trim();
        let val_trim = val.trim();

        if name_trim.eq_ignore_ascii_case("transfer-encoding") {
            return Err(HttpReadError::UnsupportedTransferEncoding);
        }
        if name_trim.eq_ignore_ascii_case("content-length") {
            if content_length.is_some() {
                return Err(HttpReadError::Malformed("Duplicate Content-Length header"));
            }
            let parsed = val_trim
                .parse::<usize>()
                .map_err(|_| HttpReadError::Malformed("Invalid Content-Length"))?;
            if parsed > MAX_BODY_BYTES {
                return Err(HttpReadError::BodyTooLarge);
            }
            content_length = Some(parsed);
        } else if name_trim.eq_ignore_ascii_case("content-type") {
            content_type = val_trim.to_string();
        }
    }

    let expected_len = content_length.unwrap_or(0);
    let body_start = header_end + 4;
    let mut body_bytes = Vec::with_capacity(expected_len);

    if body_start < header_buf.len() {
        let already = &header_buf[body_start..];
        let take = already.len().min(expected_len);
        body_bytes.extend_from_slice(&already[..take]);
    }

    while body_bytes.len() < expected_len {
        let remaining = expected_len - body_bytes.len();
        let to_read = remaining.min(chunk.len());
        let n = reader
            .read(&mut chunk[..to_read])
            .await
            .map_err(|_| HttpReadError::Io)?;
        if n == 0 {
            return Err(HttpReadError::IncompleteBody);
        }
        body_bytes.extend_from_slice(&chunk[..n]);
    }

    let body = String::from_utf8(body_bytes)
        .map_err(|_| HttpReadError::Malformed("Non-UTF8 request body"))?;

    Ok(RawHttpRequest {
        method,
        path,
        content_type,
        body,
    })
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let bind_addr_raw =
        env::var("AHBAR_API_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".to_string());
    let allow_non_loopback = env::var("AHBAR_API_ALLOW_NON_LOOPBACK")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let bind_addr = validate_bind_addr(&bind_addr_raw, allow_non_loopback)?;

    let allow_dev_secret = env::var("AHBAR_ALLOW_DEV_SECRET")
        .map(|v| v == "1" || v.eq_ignore_ascii_case("true"))
        .unwrap_or(false);
    let secret = resolve_hmac_secret(
        env::var("AHBAR_HMAC_SECRET").ok().as_deref(),
        allow_dev_secret,
    )?;

    let store_path = PathBuf::from("data/subscribers_store.json");

    let initial_store = if store_path.exists() {
        let raw = fs::read_to_string(&store_path).unwrap_or_default();
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        StoreData::default()
    };

    let state = Arc::new(Mutex::new(initial_store));
    let listener = TcpListener::bind(bind_addr).await?;
    println!(
        "[Ahbar API — LOCAL DEV ONLY] Listening on http://{} (production uses worker/)",
        bind_addr
    );

    loop {
        let (mut socket, _) = listener.accept().await?;
        let state_clone = Arc::clone(&state);
        let secret_clone = secret.clone();
        let store_path_clone = store_path.clone();

        tokio::spawn(async move {
            let resp = match read_http_request(&mut socket).await {
                Ok(req) => handle_parsed_request(&req, &state_clone, &secret_clone, &store_path_clone),
                Err(HttpReadError::Empty) => return,
                Err(err) => {
                    let (status, body) = err.to_http_response();
                    HttpResponse::json(status, body)
                }
            };

            let wire = format!(
                "HTTP/1.1 {}\r\nContent-Type: {}\r\n{}X-Content-Type-Options: nosniff\r\nReferrer-Policy: no-referrer\r\nCache-Control: no-store\r\nAccess-Control-Allow-Origin: *\r\nAccess-Control-Allow-Methods: GET, POST, OPTIONS\r\nAccess-Control-Allow-Headers: Content-Type\r\nConnection: close\r\nContent-Length: {}\r\n\r\n{}",
                resp.status,
                resp.content_type,
                resp.extra_headers,
                resp.body.len(),
                resp.body
            );
            let _ = socket.write_all(wire.as_bytes()).await;
        });
    }
}

fn escape_html(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn handle_parsed_request(
    req: &RawHttpRequest,
    state: &Arc<Mutex<StoreData>>,
    secret: &str,
    store_path: &Path,
) -> HttpResponse {
    let method = req.method.as_str();
    let path = req.path.as_str();
    let body = req.body.as_str();

    if method == "OPTIONS" {
        return HttpResponse::json("200 OK", r#"{"ok":true}"#);
    }

    if method == "POST" && path.starts_with("/api/subscribe") {
        match serde_json::from_str::<SubscribeRequest>(body) {
            Ok(sub_req) => {
                if is_honeypot_triggered(&sub_req) {
                    return HttpResponse::json(
                        "202 Accepted",
                        r#"{"ok":true,"pending_confirmation":true}"#,
                    );
                }

                let mut prefs = sub_req.prefs;
                if !is_safe_email(&prefs.email) {
                    return HttpResponse::json("400 Bad Request", r#"{"error":"Invalid email"}"#);
                }
                let email = prefs.email.trim().to_ascii_lowercase();
                prefs.email = email.clone();
                prefs.areas.truncate(10);
                prefs.tags.truncate(30);
                prefs.tags.retain(|t| {
                    !t.is_empty()
                        && t.len() <= 40
                        && t.chars()
                            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
                });
                prefs.lang = if prefs.lang.eq_ignore_ascii_case("en") {
                    "en".to_string()
                } else {
                    "tr".to_string()
                };

                let has_valid_token = sub_req
                    .token
                    .as_deref()
                    .filter(|t| !has_control_chars(t))
                    .map(|t| verify_subscriber_token(&email, t, secret))
                    .unwrap_or(false);

                if let Ok(mut guard) = state.lock() {
                    if guard.subscribers.contains_key(&email) && !has_valid_token {
                        return HttpResponse::json(
                            "200 OK",
                            serde_json::json!({
                                "ok": true,
                                "email": email,
                                "requires_magic_link": true,
                                "message": "This address is already subscribed. Use the magic link in your email to modify preferences."
                            })
                            .to_string(),
                        );
                    }
                    if !guard.subscribers.contains_key(&email)
                        && guard.subscribers.len() >= MAX_SUBSCRIBERS
                    {
                        return HttpResponse::json(
                            "429 Too Many Requests",
                            r#"{"error":"Subscriber capacity reached"}"#,
                        );
                    }
                    prefs.verified = has_valid_token;
                    guard.subscribers.insert(email.clone(), prefs.clone());
                    let _ = persist_store(&guard, store_path);
                }
                let resp = serde_json::json!({
                    "ok": true,
                    "email": email,
                    "preferences": prefs
                });
                return HttpResponse::json("200 OK", resp.to_string());
            }
            Err(_) => {
                return HttpResponse::json(
                    "400 Bad Request",
                    r#"{"error":"Invalid subscription payload"}"#,
                );
            }
        }
    }

    if path.starts_with("/api/unsubscribe") && (method == "POST" || method == "GET") {
        #[derive(Deserialize)]
        struct UnsubReq {
            email: String,
            token: String,
        }

        let parsed_unsub = if method == "GET" {
            parse_query_unsub(path).map(|(email, token)| UnsubReq { email, token })
        } else {
            // POST: support RFC 8058 query params, form-urlencoded body, or JSON body
            parse_query_unsub(path)
                .map(|(email, token)| UnsubReq { email, token })
                .or_else(|| {
                    if req
                        .content_type
                        .to_ascii_lowercase()
                        .contains("application/x-www-form-urlencoded")
                    {
                        parse_form_unsub(body).map(|(email, token)| UnsubReq { email, token })
                    } else if !body.trim().is_empty() {
                        serde_json::from_str::<UnsubReq>(body).ok()
                    } else {
                        None
                    }
                })
        };

        if let Some(unsub) = parsed_unsub {
            if !is_safe_email(&unsub.email) || has_control_chars(&unsub.token) {
                return HttpResponse::json(
                    "403 Forbidden",
                    r#"{"error":"Invalid magic link token"}"#,
                );
            }
            let email = unsub.email.trim().to_ascii_lowercase();
            let token = unsub.token.trim().to_ascii_lowercase();
            if verify_subscriber_token(&email, &token, secret) {
                if method == "GET" {
                    // Never mutate state on GET — render HTML confirmation form that submits POST
                    let html = format!(
                        "<!doctype html><html lang=\"en\"><head><meta charset=\"utf-8\"><title>Ahbar — Unsubscribe</title></head><body><h1>Unsubscribe from Ahbar</h1><p>Confirm unsubscribe for {}.</p><form method=\"POST\" action=\"/api/unsubscribe\"><input type=\"hidden\" name=\"email\" value=\"{}\"><input type=\"hidden\" name=\"token\" value=\"{}\"><button type=\"submit\">Confirm Unsubscribe</button></form></body></html>",
                        escape_html(&email),
                        escape_html(&email),
                        escape_html(&token)
                    );
                    return HttpResponse::html("200 OK", html);
                }

                if let Ok(mut guard) = state.lock() {
                    guard.subscribers.remove(&email);
                    let _ = persist_store(&guard, store_path);
                }
                return HttpResponse::json("200 OK", r#"{"ok":true,"unsubscribed":true}"#);
            }
            return HttpResponse::json("403 Forbidden", r#"{"error":"Invalid magic link token"}"#);
        }
        return HttpResponse::json("400 Bad Request", r#"{"error":"Missing email or token"}"#);
    }

    if method == "POST" && path.starts_with("/api/vote") {
        if let Ok(v) = serde_json::from_str::<VoteRequest>(body) {
            let item_id = v.item_id.trim();
            if has_control_chars(&v.item_id)
                || item_id.is_empty()
                || item_id.len() > 120
                || !item_id
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                return HttpResponse::json("400 Bad Request", r#"{"error":"Invalid item_id"}"#);
            }
            if let Ok(mut guard) = state.lock() {
                if !guard.votes.contains_key(item_id) && guard.votes.len() >= MAX_VOTE_ITEMS {
                    return HttpResponse::json(
                        "429 Too Many Requests",
                        r#"{"error":"Vote store capacity reached"}"#,
                    );
                }
                let entry = guard.votes.entry(item_id.to_string()).or_default();
                match v.vote {
                    SignalVote::Signal => entry.signal = entry.signal.saturating_add(1),
                    SignalVote::Noise => entry.noise = entry.noise.saturating_add(1),
                }
                let snapshot = entry.clone();
                let _ = persist_store(&guard, store_path);
                return HttpResponse::json(
                    "200 OK",
                    serde_json::json!({
                        "ok": true,
                        "item_id": item_id,
                        "signal": snapshot.signal,
                        "noise": snapshot.noise
                    })
                    .to_string(),
                );
            }
        }
        return HttpResponse::json("400 Bad Request", r#"{"error":"Invalid vote payload"}"#);
    }

    HttpResponse::json("404 Not Found", r#"{"error":"Not found"}"#)
}

fn parse_query_unsub(path: &str) -> Option<(String, String)> {
    let query = path.split_once('?')?.1;
    parse_form_unsub(query)
}

fn parse_form_unsub(encoded: &str) -> Option<(String, String)> {
    let mut email = None;
    let mut token = None;
    for pair in encoded.split('&') {
        if let Some((k, v)) = pair.split_once('=') {
            match k {
                "email" => email = Some(percent_decode(v)),
                "token" => token = Some(percent_decode(v)),
                _ => {}
            }
        }
    }
    Some((email?, token?))
}

fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            if let (Some(h), Some(l)) = (
                (bytes[i + 1] as char).to_digit(16),
                (bytes[i + 2] as char).to_digit(16),
            ) {
                out.push(((h << 4) | l) as u8);
                i += 3;
                continue;
            }
        } else if bytes[i] == b'+' {
            out.push(b' ');
            i += 1;
            continue;
        }
        out.push(bytes[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).to_string()
}

fn persist_store(store: &StoreData, path: &Path) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let json = serde_json::to_string_pretty(store).map_err(|e| e.to_string())?;
    fs::write(path, json).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ahbar_shared::sign_subscriber_token;

    fn make_req(method: &str, path: &str, content_type: &str, body: &str) -> RawHttpRequest {
        RawHttpRequest {
            method: method.to_string(),
            path: path.to_string(),
            content_type: content_type.to_string(),
            body: body.to_string(),
        }
    }

    #[test]
    fn test_subscribe_does_not_leak_token_or_allow_unauthenticated_overwrite() {
        let state = Arc::new(Mutex::new(StoreData::default()));
        let secret = "unit-test-strong-secret-2026";
        let dummy_path = PathBuf::from("target/test_subscribers_store.json");

        let req1 = make_req(
            "POST",
            "/api/subscribe",
            "application/json",
            r#"{"email":"alice@example.org","mode":"standard","density":"three_per_area","frequency":"daily","content_filter":"all","areas":["cs"],"tags":["rust"],"lang":"tr","verified":false}"#,
        );
        let resp1 = handle_parsed_request(&req1, &state, secret, &dummy_path);
        assert_eq!(resp1.status, "200 OK");
        assert!(!resp1.body.contains("\"token\""));

        // Attempt unauthenticated overwrite with different areas/tags
        let req2 = make_req(
            "POST",
            "/api/subscribe",
            "application/json",
            r#"{"email":"alice@example.org","mode":"personalized","density":"compact","frequency":"weekend_only","content_filter":"papers_only","areas":["econ"],"tags":[],"lang":"en","verified":false}"#,
        );
        let resp2 = handle_parsed_request(&req2, &state, secret, &dummy_path);
        assert_eq!(resp2.status, "200 OK");
        assert!(resp2.body.contains("\"requires_magic_link\":true"));

        // Verify original preferences were preserved
        {
            let guard = state.lock().unwrap();
            let saved = guard.subscribers.get("alice@example.org").unwrap();
            assert_eq!(saved.lang, "tr");
            assert_eq!(saved.tags, vec!["rust".to_string()]);
            assert!(!saved.verified);
        }

        // Authenticated update using valid magic link token succeeds
        let valid_token = sign_subscriber_token("alice@example.org", secret);
        let body3 = format!(
            r#"{{"email":"alice@example.org","token":"{}","mode":"personalized","density":"compact","frequency":"daily","content_filter":"papers_only","areas":["math"],"tags":["logic"],"lang":"en","verified":true}}"#,
            valid_token
        );
        let req3 = make_req("POST", "/api/subscribe", "application/json", &body3);
        let resp3 = handle_parsed_request(&req3, &state, secret, &dummy_path);
        assert_eq!(resp3.status, "200 OK");
        {
            let guard = state.lock().unwrap();
            let saved = guard.subscribers.get("alice@example.org").unwrap();
            assert_eq!(saved.lang, "en");
            assert_eq!(saved.tags, vec!["logic".to_string()]);
            assert!(saved.verified);
        }

        let _ = fs::remove_file(&dummy_path);
    }

    #[tokio::test]
    async fn test_read_http_request_loops_until_content_length_on_fragmented_tcp() {
        let body = r#"{"email":"fragmented@example.org","payload":"0123456789abcdef"}"#;
        let full = format!(
            "POST /api/subscribe HTTP/1.1\r\nHost: localhost\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}EXTRA_PIPELINED",
            body.len(),
            body
        );

        let (mut client, mut server) = tokio::io::duplex(64);
        let writer = tokio::spawn(async move {
            // Drip 3 bytes at a time to simulate fragmented TCP segments
            for chunk in full.as_bytes().chunks(3) {
                client.write_all(chunk).await.unwrap();
                client.flush().await.unwrap();
                tokio::task::yield_now().await;
            }
        });

        let parsed = read_http_request(&mut server).await.unwrap();
        writer.await.unwrap();

        assert_eq!(parsed.method, "POST");
        assert_eq!(parsed.path, "/api/subscribe");
        assert_eq!(parsed.content_type, "application/json");
        assert_eq!(parsed.body, body);
    }

    #[tokio::test]
    async fn test_read_http_request_rejects_smuggling_oversize_incomplete_and_timeout() {
        // 1. Incomplete body (EOF before Content-Length)
        {
            let (mut client, mut server) = tokio::io::duplex(128);
            client
                .write_all(b"POST /api/subscribe HTTP/1.1\r\nContent-Length: 50\r\n\r\nshort")
                .await
                .unwrap();
            drop(client);
            assert_eq!(
                read_http_request(&mut server).await,
                Err(HttpReadError::IncompleteBody)
            );
        }

        // 2. Duplicate Content-Length (request smuggling)
        {
            let (mut client, mut server) = tokio::io::duplex(256);
            client
                .write_all(
                    b"POST /api/subscribe HTTP/1.1\r\nContent-Length: 2\r\nContent-Length: 5\r\n\r\n{}",
                )
                .await
                .unwrap();
            drop(client);
            assert!(matches!(
                read_http_request(&mut server).await,
                Err(HttpReadError::Malformed(_))
            ));
        }

        // 3. Transfer-Encoding rejected (CL/TE smuggling prevention)
        {
            let (mut client, mut server) = tokio::io::duplex(256);
            client
                .write_all(b"POST /api/subscribe HTTP/1.1\r\nTransfer-Encoding: chunked\r\n\r\n0\r\n\r\n")
                .await
                .unwrap();
            drop(client);
            assert_eq!(
                read_http_request(&mut server).await,
                Err(HttpReadError::UnsupportedTransferEncoding)
            );
        }

        // 4. Oversized Content-Length (> MAX_BODY_BYTES)
        {
            let (mut client, mut server) = tokio::io::duplex(256);
            let req = format!(
                "POST /api/subscribe HTTP/1.1\r\nContent-Length: {}\r\n\r\n",
                MAX_BODY_BYTES + 1
            );
            client.write_all(req.as_bytes()).await.unwrap();
            drop(client);
            assert_eq!(
                read_http_request(&mut server).await,
                Err(HttpReadError::BodyTooLarge)
            );
        }

        // 5. Slowloris timeout
        {
            let (mut client, mut server) = tokio::io::duplex(128);
            client
                .write_all(b"POST /api/subscribe HTTP/1.1\r\nContent-Length: 10\r\n\r\nhi")
                .await
                .unwrap();
            let res = read_http_request_with_timeout(&mut server, Duration::from_millis(40)).await;
            assert_eq!(res, Err(HttpReadError::Timeout));
            drop(client);
        }
    }

    #[test]
    fn test_email_control_chars_honeypot_and_rfc8058_unsubscribe() {
        let state = Arc::new(Mutex::new(StoreData::default()));
        let secret = "unit-test-strong-secret-2026";
        let dummy_path = PathBuf::from("target/test_security_store.json");

        // Control char injection rejected before trim()
        let crlf_req = make_req(
            "POST",
            "/api/subscribe",
            "application/json",
            r#"{"email":"alice@example.org\r\n","mode":"standard","density":"three_per_area","frequency":"daily","content_filter":"all","areas":["cs"],"tags":[],"lang":"tr","verified":false}"#,
        );
        assert_eq!(
            handle_parsed_request(&crlf_req, &state, secret, &dummy_path).status,
            "400 Bad Request"
        );

        // Honeypot silently dropped without saving
        let hp_req = make_req(
            "POST",
            "/api/subscribe",
            "application/json",
            r#"{"email":"bot@example.org","website":"https://spam.invalid","mode":"standard","density":"three_per_area","frequency":"daily","content_filter":"all","areas":["cs"],"tags":[],"lang":"tr","verified":false}"#,
        );
        assert_eq!(
            handle_parsed_request(&hp_req, &state, secret, &dummy_path).status,
            "202 Accepted"
        );
        assert!(state.lock().unwrap().subscribers.is_empty());

        // Seed subscriber
        let sub_req = make_req(
            "POST",
            "/api/subscribe",
            "application/json",
            r#"{"email":"reader@example.org","mode":"standard","density":"three_per_area","frequency":"daily","content_filter":"all","areas":["cs"],"tags":[],"lang":"tr","verified":false}"#,
        );
        assert_eq!(
            handle_parsed_request(&sub_req, &state, secret, &dummy_path).status,
            "200 OK"
        );

        // GET /api/unsubscribe MUST NOT delete subscriber
        let token = sign_subscriber_token("reader@example.org", secret);
        let unsub_path = format!("/api/unsubscribe?email=reader%40example.org&token={token}");
        let get_unsub = make_req("GET", &unsub_path, "", "");
        let get_resp = handle_parsed_request(&get_unsub, &state, secret, &dummy_path);
        assert_eq!(get_resp.status, "200 OK");
        assert!(get_resp.body.contains("method=\"POST\""));
        assert!(state.lock().unwrap().subscribers.contains_key("reader@example.org"));

        // POST /api/unsubscribe RFC 8058 One-Click deletes subscriber
        let post_unsub = make_req(
            "POST",
            &unsub_path,
            "application/x-www-form-urlencoded",
            "List-Unsubscribe=One-Click",
        );
        let post_resp = handle_parsed_request(&post_unsub, &state, secret, &dummy_path);
        assert_eq!(post_resp.status, "200 OK");
        assert!(!state.lock().unwrap().subscribers.contains_key("reader@example.org"));

        let _ = fs::remove_file(&dummy_path);
    }

    #[test]
    fn test_local_dev_guards_reject_default_secret_and_non_loopback() {
        assert!(validate_bind_addr("127.0.0.1:8787", false).is_ok());
        assert!(validate_bind_addr("0.0.0.0:8787", false).is_err());
        assert!(validate_bind_addr("0.0.0.0:8787", true).is_ok());

        assert!(resolve_hmac_secret(None, false).is_err());
        assert!(resolve_hmac_secret(Some("ahbar-default-dev-hmac-secret-key"), false).is_err());
        assert!(resolve_hmac_secret(Some("short"), false).is_err());
        assert!(resolve_hmac_secret(Some("strong-non-default-secret-2026"), false).is_ok());
        assert!(resolve_hmac_secret(None, true).is_ok());
    }
}
