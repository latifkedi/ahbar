use ahbar_shared::{
    extract_arxiv_links, sanitize_http_url, Area, SourceDescriptor,
    SourceHealthRecord, SourceKind, SOURCES,
};
use chrono::Utc;
use regex::Regex;
use reqwest::dns::{Addrs, Name, Resolve, Resolving};
use reqwest::header::{HeaderMap, HeaderValue, ACCEPT, ACCEPT_LANGUAGE, CACHE_CONTROL, USER_AGENT};
use reqwest::{redirect, Client};
use serde::Deserialize;
use std::future::Future;
use std::io;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};
use std::sync::{Arc, OnceLock};
use std::time::{Duration, Instant};
use tokio::sync::Mutex;
use url::{Host, Url};

const MAX_FEED_BYTES: usize = 5 * 1024 * 1024;
/// Wait before the second and last try of a source that failed for a passing reason.
const RETRY_PAUSE: Duration = Duration::from_secs(10);
/// No second try starts later than this after the scan began: when a host is down for all of its
/// queries, the issue must not wait for each of them twice.
const RETRY_WINDOW: Duration = Duration::from_secs(120);
/// The arXiv API allows one connection at a time and one request every three seconds. Fourteen
/// queries at once were answered with 429 or not at all (14 and 15.12.2026).
const ARXIV_PAUSE: Duration = Duration::from_secs(3);
const BOT_USER_AGENT: &str = "Ahbar/1.0 (+https://github.com/latifkedi/ahbar)";
const BROWSER_USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/131.0.0.0 Safari/537.36";
const FEED_ACCEPT_HEADER: &str = "application/rss+xml, application/atom+xml, application/xml;q=0.9, text/xml;q=0.8, application/json;q=0.8, text/html;q=0.7, */*;q=0.5";

#[derive(Debug, thiserror::Error)]
pub enum IngestError {
    #[error("failed to initialize HTTP client: {0}")]
    ClientInit(#[from] reqwest::Error),
}

#[derive(Debug, Clone)]
pub struct RawCandidate {
    #[allow(dead_code)]
    pub source_id: String,
    pub source_name: String,
    pub area: Area,
    pub is_paper: bool,
    pub authority_weight: f64,
    pub title: String,
    pub summary: String,
    pub url: String,
    pub authors: Vec<String>,
    pub pdf_url: Option<String>,
    pub html_ar5iv_url: Option<String>,
    pub code_url: Option<String>,
    pub discussion_url: Option<String>,
    pub discussion_label: Option<String>,
    pub community_points: u32,
    pub raw_tags: Vec<String>,
    pub published_at: String,
}

pub struct IngestResult {
    pub candidates: Vec<RawCandidate>,
    pub health: Vec<SourceHealthRecord>,
}

/// Returns `true` if `ip` belongs to a non-public / SSRF-dangerous address range:
/// loopback, private (RFC 1918), link-local (including cloud metadata 169.254/16),
/// unspecified (`0.0.0.0/8`, `::`), CGNAT (`100.64/10`), multicast, broadcast,
/// documentation, reserved, IPv6 ULA (`fc00::/7`), IPv6 link-local (`fe80::/10`),
/// IPv4-mapped/compatible IPv6, and NAT64 (`64:ff9b::/96`) wrapping a forbidden IPv4.
pub fn is_forbidden_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v4) => is_forbidden_ipv4(v4),
        IpAddr::V6(v6) => is_forbidden_ipv6(v6),
    }
}

fn is_forbidden_ipv4(v4: Ipv4Addr) -> bool {
    let octets = v4.octets();
    v4.is_loopback()
        || v4.is_private()
        || v4.is_link_local()
        || v4.is_unspecified()
        || v4.is_broadcast()
        || v4.is_multicast()
        || v4.is_documentation()
        || octets[0] == 0 // 0.0.0.0/8 ("this network")
        || (octets[0] == 100 && (octets[1] & 0b1100_0000) == 64) // 100.64.0.0/10 CGNAT
        || (octets[0] == 192 && octets[1] == 0 && octets[2] == 0) // 192.0.0.0/24 IETF protocol
        || (octets[0] == 198 && (octets[1] == 18 || octets[1] == 19)) // 198.18.0.0/15 benchmarking
        || octets[0] >= 240 // 240.0.0.0/4 reserved
}

fn is_forbidden_ipv6(v6: Ipv6Addr) -> bool {
    if v6.is_loopback() || v6.is_unspecified() || v6.is_multicast() {
        return true;
    }
    if let Some(mapped) = v6.to_ipv4_mapped() {
        return is_forbidden_ipv4(mapped);
    }
    if let Some(compat) = v6.to_ipv4() {
        return is_forbidden_ipv4(compat);
    }

    let seg = v6.segments();
    // Unique Local Address (ULA): fc00::/7
    if (seg[0] & 0xfe00) == 0xfc00 {
        return true;
    }
    // Link-local unicast: fe80::/10
    if (seg[0] & 0xffc0) == 0xfe80 {
        return true;
    }
    // Deprecated site-local: fec0::/10
    if (seg[0] & 0xffc0) == 0xfec0 {
        return true;
    }
    // Documentation range: 2001:db8::/32
    if seg[0] == 0x2001 && seg[1] == 0x0db8 {
        return true;
    }
    // NAT64 well-known prefix: 64:ff9b::/96 (embedded IPv4 in last 32 bits)
    if seg[0] == 0x0064 && seg[1] == 0xff9b && seg[2] == 0 && seg[3] == 0 && seg[4] == 0 && seg[5] == 0 {
        let embedded = Ipv4Addr::new(
            (seg[6] >> 8) as u8,
            (seg[6] & 0xff) as u8,
            (seg[7] >> 8) as u8,
            (seg[7] & 0xff) as u8,
        );
        return is_forbidden_ipv4(embedded);
    }

    false
}

/// Validates a target URL at parse time (scheme, literal IP ranges, and local-only hostnames).
/// Domain names are additionally checked after DNS resolution by `SafeDnsResolver`.
pub fn validate_request_url(url: &Url) -> Result<(), &'static str> {
    let scheme = url.scheme();
    if scheme != "https" && scheme != "http" {
        return Err("disallowed URL scheme");
    }
    match url.host() {
        Some(Host::Ipv4(v4)) => {
            if is_forbidden_ipv4(v4) {
                return Err("disallowed IPv4 target");
            }
        }
        Some(Host::Ipv6(v6)) => {
            if is_forbidden_ipv6(v6) {
                return Err("disallowed IPv6 target");
            }
        }
        Some(Host::Domain(dom)) => {
            let h = dom.trim_end_matches('.').to_ascii_lowercase();
            if h.is_empty()
                || h == "localhost"
                || h.ends_with(".localhost")
                || h.ends_with(".local")
                || h.ends_with(".internal")
            {
                return Err("disallowed local hostname");
            }
        }
        None => return Err("missing host"),
    }
    Ok(())
}

/// Validates every resolved socket address from DNS; rejects if empty or if any IP is forbidden.
pub fn validate_resolved_addrs(addrs: &[SocketAddr]) -> Result<(), io::Error> {
    if addrs.is_empty() {
        return Err(io::Error::new(
            io::ErrorKind::AddrNotAvailable,
            "DNS resolution returned no addresses",
        ));
    }
    for addr in addrs {
        if is_forbidden_ip(addr.ip()) {
            return Err(io::Error::new(
                io::ErrorKind::PermissionDenied,
                format!("blocked SSRF resolved IP: {}", addr.ip()),
            ));
        }
    }
    Ok(())
}

/// Custom `reqwest` DNS resolver that enforces SSRF protection on all resolved IPs
/// before a TCP connection is established (blocks DNS rebinding and internal redirects).
#[derive(Debug, Default)]
struct SafeDnsResolver;

impl Resolve for SafeDnsResolver {
    fn resolve(&self, name: Name) -> Resolving {
        Box::pin(async move {
            let host = name.as_str().to_string();
            let resolved: Vec<SocketAddr> = tokio::net::lookup_host((host.as_str(), 0))
                .await?
                .collect();
            validate_resolved_addrs(&resolved)?;
            let iter: Addrs = Box::new(resolved.into_iter());
            Ok(iter)
        })
    }
}

/// The other User-Agent to try once after a 403 (some hosts block bots, others block browsers).
fn alternate_user_agent(current: &str) -> &'static str {
    if current == BOT_USER_AGENT {
        BROWSER_USER_AGENT
    } else {
        BOT_USER_AGENT
    }
}

pub fn build_default_headers() -> HeaderMap {
    let mut headers = HeaderMap::new();
    headers.insert(USER_AGENT, HeaderValue::from_static(BROWSER_USER_AGENT));
    headers.insert(ACCEPT, HeaderValue::from_static(FEED_ACCEPT_HEADER));
    headers.insert(
        ACCEPT_LANGUAGE,
        HeaderValue::from_static("en-US,en;q=0.9,tr;q=0.8"),
    );
    headers.insert(CACHE_CONTROL, HeaderValue::from_static("no-cache"));
    headers
}

pub fn build_http_client() -> Result<Client, IngestError> {
    let redirect_policy = redirect::Policy::custom(|attempt| {
        if attempt.previous().len() >= 5 {
            return attempt.error("too many redirects");
        }
        if let Err(reason) = validate_request_url(attempt.url()) {
            return attempt.error(reason);
        }
        attempt.follow()
    });

    Client::builder()
        .default_headers(build_default_headers())
        .dns_resolver(Arc::new(SafeDnsResolver))
        .redirect(redirect_policy)
        .timeout(Duration::from_secs(18))
        .build()
        .map_err(IngestError::from)
}

/// Fallible entry point for fetching all configured primary sources in parallel using Tokio.
pub async fn try_fetch_all_sources() -> Result<IngestResult, IngestError> {
    let client = build_http_client()?;

    let retry_until = Instant::now() + RETRY_WINDOW;
    let arxiv_turn = Arc::new(Mutex::new(()));

    let mut handles = Vec::new();
    for src in SOURCES {
        let client_clone = client.clone();
        let arxiv_turn = Arc::clone(&arxiv_turn);
        handles.push(tokio::spawn(async move {
            let fetch = || fetch_single_source(&client_clone, src);
            if src.kind == SourceKind::ArxivApi {
                let _turn = arxiv_turn.lock().await;
                let fetched = with_second_try(fetch, RETRY_PAUSE, retry_until).await;
                tokio::time::sleep(ARXIV_PAUSE).await;
                fetched
            } else {
                with_second_try(fetch, RETRY_PAUSE, retry_until).await
            }
        }));
    }

    let mut all_candidates = Vec::new();
    let mut health_records = Vec::new();

    for handle in handles {
        if let Ok((mut items, health)) = handle.await {
            all_candidates.append(&mut items);
            health_records.push(health);
        }
    }

    Ok(IngestResult {
        candidates: all_candidates,
        health: health_records,
    })
}

/// Fetches all configured primary sources in parallel using Tokio without panicking.
/// If HTTP client initialization fails, logs the error and records unhealthy status per source.
pub async fn fetch_all_sources() -> IngestResult {
    match try_fetch_all_sources().await {
        Ok(res) => res,
        Err(err) => {
            let err_msg = err.to_string();
            eprintln!("[Ahbar Ingest] {}", err_msg);
            let now_iso = Utc::now().to_rfc3339();
            let health = SOURCES
                .iter()
                .map(|src| SourceHealthRecord {
                    id: src.id.to_string(),
                    name: src.name.to_string(),
                    area: src.area,
                    url: src.url.to_string(),
                    status: "client_init_error".to_string(),
                    items_fetched: 0,
                    latency_ms: 0,
                    last_checked: now_iso.clone(),
                    error: Some(err_msg.clone()),
                })
                .collect();
            IngestResult {
                candidates: Vec::new(),
                health,
            }
        }
    }
}

type SourceFetch = (Vec<RawCandidate>, SourceHealthRecord);

/// Whether a failed fetch may well succeed a moment later: rate limits, server errors, timeouts,
/// cut connections, and the empty or HTML page some hosts send in place of the feed for a while.
/// A missing or forbidden page stays that way.
fn is_passing_failure(status: &str) -> bool {
    matches!(status, "error" | "read_error" | "parse_error" | "http_408" | "http_429")
        || status.starts_with("http_5")
}

/// Runs `fetch`, and once more after `pause` when it failed for a passing reason. One bad answer
/// used to cost a source its whole day.
async fn with_second_try<F, Fut>(mut fetch: F, pause: Duration, retry_until: Instant) -> SourceFetch
where
    F: FnMut() -> Fut,
    Fut: Future<Output = SourceFetch>,
{
    let first = fetch().await;
    if !is_passing_failure(&first.1.status) || Instant::now() >= retry_until {
        return first;
    }
    tokio::time::sleep(pause).await;
    fetch().await
}

async fn fetch_single_source(
    client: &Client,
    src: &SourceDescriptor,
) -> SourceFetch {
    let start = Instant::now();
    let now_iso = Utc::now().to_rfc3339();

    let parsed_url = match Url::parse(src.url) {
        Ok(u) => u,
        Err(e) => {
            return (
                Vec::new(),
                SourceHealthRecord {
                    id: src.id.to_string(),
                    name: src.name.to_string(),
                    area: src.area,
                    url: src.url.to_string(),
                    status: "invalid_url".to_string(),
                    items_fetched: 0,
                    latency_ms: start.elapsed().as_millis() as u64,
                    last_checked: now_iso,
                    error: Some(e.to_string()),
                },
            );
        }
    };

    if let Err(reason) = validate_request_url(&parsed_url) {
        return (
            Vec::new(),
            SourceHealthRecord {
                id: src.id.to_string(),
                name: src.name.to_string(),
                area: src.area,
                url: src.url.to_string(),
                status: "ssrf_blocked".to_string(),
                items_fetched: 0,
                latency_ms: start.elapsed().as_millis() as u64,
                last_checked: now_iso,
                error: Some(reason.to_string()),
            },
        );
    }

    let build_req = |user_agent: Option<&'static str>| {
        let mut req = client.get(parsed_url.clone());
        if matches!(
            src.kind,
            SourceKind::HackerNewsApi | SourceKind::HuggingFacePapersApi
        ) {
            req = req.header(ACCEPT, HeaderValue::from_static("application/json, */*;q=0.5"));
        }
        if let Some(ua) = user_agent {
            req = req.header(USER_AGENT, HeaderValue::from_static(ua));
        }
        req
    };

    let first = build_req(None).send().await;
    // One retry with the alternate User-Agent when the host answers 403.
    let result = match first {
        Ok(r) if r.status() == reqwest::StatusCode::FORBIDDEN => {
            match build_req(Some(alternate_user_agent(BROWSER_USER_AGENT))).send().await {
                Ok(r2) => Ok(r2),
                Err(_) => Ok(r),
            }
        }
        other => other,
    };

    let mut resp = match result {
        Ok(r) => r,
        Err(e) => {
            return (
                Vec::new(),
                SourceHealthRecord {
                    id: src.id.to_string(),
                    name: src.name.to_string(),
                    area: src.area,
                    url: src.url.to_string(),
                    status: "error".to_string(),
                    items_fetched: 0,
                    latency_ms: start.elapsed().as_millis() as u64,
                    last_checked: now_iso,
                    error: Some(e.to_string()),
                },
            );
        }
    };

    if !resp.status().is_success() {
        let status_code = resp.status();
        return (
            Vec::new(),
            SourceHealthRecord {
                id: src.id.to_string(),
                name: src.name.to_string(),
                area: src.area,
                url: src.url.to_string(),
                status: format!("http_{}", status_code.as_u16()),
                items_fetched: 0,
                latency_ms: start.elapsed().as_millis() as u64,
                last_checked: now_iso,
                error: Some(format!("HTTP {}", status_code)),
            },
        );
    }

    let mut bytes = Vec::new();
    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if bytes.len() + chunk.len() > MAX_FEED_BYTES {
                    return (
                        Vec::new(),
                        SourceHealthRecord {
                            id: src.id.to_string(),
                            name: src.name.to_string(),
                            area: src.area,
                            url: src.url.to_string(),
                            status: "payload_too_large".to_string(),
                            items_fetched: 0,
                            latency_ms: start.elapsed().as_millis() as u64,
                            last_checked: now_iso,
                            error: Some("Feed exceeded 5 MB limit".to_string()),
                        },
                    );
                }
                bytes.extend_from_slice(&chunk);
            }
            Ok(None) => break,
            Err(e) => {
                return (
                    Vec::new(),
                    SourceHealthRecord {
                        id: src.id.to_string(),
                        name: src.name.to_string(),
                        area: src.area,
                        url: src.url.to_string(),
                        status: "read_error".to_string(),
                        items_fetched: 0,
                        latency_ms: start.elapsed().as_millis() as u64,
                        last_checked: now_iso,
                        error: Some(e.to_string()),
                    },
                );
            }
        }
    }

    let parsed = match src.kind {
        SourceKind::ArxivApi | SourceKind::RssAtom => parse_rss_or_atom(&bytes, src),
        SourceKind::HackerNewsApi => parse_hn_algolia(&bytes, src),
        SourceKind::HuggingFacePapersApi => parse_hf_daily_papers(&bytes, src),
    };

    match parsed {
        Ok(items) => {
            let count = items.len();
            (
                items,
                SourceHealthRecord {
                    id: src.id.to_string(),
                    name: src.name.to_string(),
                    area: src.area,
                    url: src.url.to_string(),
                    status: "ok".to_string(),
                    items_fetched: count,
                    latency_ms: start.elapsed().as_millis() as u64,
                    last_checked: now_iso,
                    error: None,
                },
            )
        }
        Err(err_msg) => (
            Vec::new(),
            SourceHealthRecord {
                id: src.id.to_string(),
                name: src.name.to_string(),
                area: src.area,
                url: src.url.to_string(),
                status: "parse_error".to_string(),
                items_fetched: 0,
                latency_ms: start.elapsed().as_millis() as u64,
                last_checked: now_iso,
                error: Some(err_msg),
            },
        ),
    }
}

fn parse_rss_or_atom(bytes: &[u8], src: &SourceDescriptor) -> Result<Vec<RawCandidate>, String> {
    // Some publishers write "R&D." unescaped, which a strict XML parser rejects for the whole
    // feed (ECB, every day). Only then are the lone ampersands escaped and the feed read again.
    let feed = match feed_rs::parser::parse(bytes) {
        Ok(feed) => feed,
        Err(e) => escape_lone_ampersands(bytes)
            .and_then(|fixed| feed_rs::parser::parse(fixed.as_slice()).ok())
            .ok_or_else(|| e.to_string())?,
    };
    let mut out = Vec::new();

    for entry in feed.entries.into_iter().take(35) {
        let raw_title = entry
            .title
            .map(|t| clean_html_text(&t.content))
            .unwrap_or_default();
        // LWN marks subscriber articles with "[$]"; it is not part of the headline.
        let raw_title = raw_title.strip_prefix("[$] ").map(str::to_string).unwrap_or(raw_title);
        if raw_title.is_empty() {
            continue;
        }

        let raw_summary = entry
            .summary
            .map(|s| clean_html_text(&s.content))
            .or_else(|| {
                entry
                    .content
                    .and_then(|c| c.body)
                    .map(|b| clean_html_text(&b))
            })
            .unwrap_or_default();

        let raw_link = entry
            .links
            .iter()
            .find(|l| l.rel.as_deref() != Some("related"))
            .or_else(|| entry.links.first())
            .map(|l| l.href.clone())
            .unwrap_or_default();

        let Some(primary_link) = sanitize_http_url(&raw_link) else {
            continue;
        };

        let mut pdf_url = entry
            .links
            .iter()
            .find(|l| {
                l.media_type.as_deref() == Some("application/pdf")
                    || l.href.ends_with(".pdf")
                    || l.href.contains("/pdf/")
            })
            .and_then(|l| sanitize_http_url(&l.href));

        let mut html_ar5iv_url = None;
        let mut final_url = primary_link.clone();

        if let Some((abs, pdf, ar5iv)) = extract_arxiv_links(&primary_link) {
            final_url = abs;
            pdf_url = Some(pdf);
            html_ar5iv_url = Some(ar5iv);
        } else if primary_link.contains("eprint.iacr.org/") {
            let trimmed = primary_link.trim_end_matches('/');
            pdf_url = sanitize_http_url(&format!("{}.pdf", trimmed));
        }

        let code_url = extract_github_repo_url(&raw_summary);

        let mut discussion_url = None;
        let mut discussion_label = None;
        if src.id == "lobsters" {
            // Lobste.rs puts the comments URL in entry.id or alternate link
            if entry.id.starts_with("https://lobste.rs/s/") {
                discussion_url = sanitize_http_url(&entry.id);
                discussion_label = Some("Lobsters".to_string());
            }
        }

        let authors: Vec<String> = entry
            .authors
            .into_iter()
            .map(|a| a.name.trim().to_string())
            .filter(|n| !n.is_empty())
            .take(6)
            .collect();

        let mut raw_tags: Vec<String> = src.default_tags.iter().map(|s| s.to_string()).collect();
        for cat in entry.categories {
            raw_tags.push(cat.term);
        }
        infer_tags_from_text(&raw_title, &raw_summary, &mut raw_tags);

        let published_at = entry
            .published
            .or(entry.updated)
            .map(|dt| dt.to_rfc3339())
            // An undated record stays undated: today's date would be made up.
            .unwrap_or_default();

        let area = infer_area_override(src.area, &raw_title, &raw_summary, &final_url);

        out.push(RawCandidate {
            source_id: src.id.to_string(),
            source_name: src.name.to_string(),
            area,
            is_paper: src.is_academic_paper
                || final_url.contains("arxiv.org")
                || final_url.contains("eprint.iacr.org"),
            authority_weight: src.authority_weight,
            title: normalize_whitespace(&raw_title),
            summary: normalize_whitespace(&raw_summary),
            url: final_url,
            authors,
            pdf_url,
            html_ar5iv_url,
            code_url,
            discussion_url,
            discussion_label,
            community_points: if src.id == "lobsters" { 25 } else { 0 },
            raw_tags,
            published_at,
        });
    }

    Ok(out)
}

#[derive(Deserialize)]
struct HnAlgoliaResponse {
    hits: Vec<HnHit>,
}

#[derive(Deserialize)]
struct HnHit {
    #[serde(rename = "objectID")]
    object_id: String,
    title: Option<String>,
    url: Option<String>,
    points: Option<u32>,
    author: Option<String>,
    created_at: Option<String>,
}

fn parse_hn_algolia(bytes: &[u8], src: &SourceDescriptor) -> Result<Vec<RawCandidate>, String> {
    let parsed: HnAlgoliaResponse = serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut out = Vec::new();

    for hit in parsed.hits {
        let title = match hit.title {
            Some(t) if !t.trim().is_empty() => t.trim().to_string(),
            _ => continue,
        };
        let Some(url) = hit.url.as_deref().and_then(sanitize_http_url) else {
            continue;
        };
        let points = hit.points.unwrap_or(10);
        if points < 15 {
            continue;
        }

        if !hit.object_id.chars().all(|c| c.is_ascii_alphanumeric()) {
            continue;
        }
        let hn_url = format!("https://news.ycombinator.com/item?id={}", hit.object_id);
        let mut pdf_url = None;
        let mut html_ar5iv_url = None;
        let mut final_url = url.clone();
        if let Some((abs, pdf, ar5iv)) = extract_arxiv_links(&url) {
            final_url = abs;
            pdf_url = Some(pdf);
            html_ar5iv_url = Some(ar5iv);
        }

        let code_url = if final_url.starts_with("https://github.com/") {
            Some(final_url.clone())
        } else {
            None
        };

        let mut raw_tags: Vec<String> = src.default_tags.iter().map(|s| s.to_string()).collect();
        infer_tags_from_text(&title, "", &mut raw_tags);
        let area = infer_area_override(src.area, &title, "", &final_url);

        out.push(RawCandidate {
            source_id: src.id.to_string(),
            source_name: src.name.to_string(),
            area,
            is_paper: final_url.contains("arxiv.org") || final_url.contains("eprint.iacr.org"),
            authority_weight: src.authority_weight,
            title: normalize_whitespace(&title),
            summary: String::new(),
            url: final_url,
            authors: hit.author.into_iter().collect(),
            pdf_url,
            html_ar5iv_url,
            code_url,
            discussion_url: Some(hn_url),
            discussion_label: Some(format!("HN ({} pts)", points)),
            community_points: points,
            raw_tags,
            published_at: hit.created_at.unwrap_or_default(),
        });
    }

    Ok(out)
}

#[derive(Deserialize)]
struct HfDailyPaperEntry {
    paper: HfPaperInner,
    #[serde(rename = "publishedAt")]
    published_at: Option<String>,
}

#[derive(Deserialize)]
struct HfPaperInner {
    id: String,
    title: Option<String>,
    summary: Option<String>,
    upvotes: Option<u32>,
    #[serde(default)]
    authors: Vec<HfAuthor>,
    #[serde(rename = "githubRepo")]
    github_repo: Option<String>,
}

#[derive(Deserialize)]
struct HfAuthor {
    name: Option<String>,
}

fn parse_hf_daily_papers(
    bytes: &[u8],
    src: &SourceDescriptor,
) -> Result<Vec<RawCandidate>, String> {
    let entries: Vec<HfDailyPaperEntry> =
        serde_json::from_slice(bytes).map_err(|e| e.to_string())?;
    let mut out = Vec::new();

    for entry in entries.into_iter().take(25) {
        let p = entry.paper;
        let title = match p.title {
            Some(t) if !t.trim().is_empty() => normalize_whitespace(&t),
            _ => continue,
        };
        let summary = p
            .summary
            .map(|s| normalize_whitespace(&s))
            .unwrap_or_default();
        let paper_id = p.id.trim().to_string();
        if paper_id.is_empty()
            || !paper_id
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_'))
        {
            continue;
        }
        let abs_url = format!("https://arxiv.org/abs/{}", paper_id);
        let pdf_url = Some(format!("https://arxiv.org/pdf/{}.pdf", paper_id));
        let html_ar5iv_url = Some(format!("https://ar5iv.labs.arxiv.org/html/{}", paper_id));
        let hf_discussion = format!("https://huggingface.co/papers/{}", paper_id);

        let upvotes = p.upvotes.unwrap_or(15);
        let code_url = p
            .github_repo
            .as_deref()
            .and_then(sanitize_http_url)
            .or_else(|| extract_github_repo_url(&summary));

        let authors: Vec<String> = p
            .authors
            .into_iter()
            .filter_map(|a| a.name)
            .take(6)
            .collect();

        let mut raw_tags: Vec<String> = src.default_tags.iter().map(|s| s.to_string()).collect();
        infer_tags_from_text(&title, &summary, &mut raw_tags);

        out.push(RawCandidate {
            source_id: src.id.to_string(),
            source_name: src.name.to_string(),
            area: Area::Ai,
            is_paper: true,
            authority_weight: src.authority_weight,
            title,
            summary,
            url: abs_url,
            authors,
            pdf_url,
            html_ar5iv_url,
            code_url,
            discussion_url: Some(hf_discussion),
            discussion_label: Some(format!("HF Papers ({}▲)", upvotes)),
            community_points: upvotes * 3,
            raw_tags,
            published_at: entry.published_at.unwrap_or_default(),
        });
    }

    Ok(out)
}

pub fn clean_html_text(raw: &str) -> String {
    static SCRIPT_STYLE_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let stripped = match SCRIPT_STYLE_RE
        .get_or_init(|| Regex::new(r"(?is)<(script|style|noscript)\b[^>]*>.*?</(script|style|noscript)>").ok())
    {
        Some(re) => re.replace_all(raw, " "),
        None => std::borrow::Cow::Borrowed(raw),
    };
    let fragment = scraper::Html::parse_fragment(&stripped);
    let mut text = String::new();
    for node in fragment.root_element().text() {
        text.push_str(node);
        text.push(' ');
    }
    let text = normalize_whitespace(&text);
    // Aeon ends each feed excerpt with a link label.
    text.strip_suffix("Read on Aeon").map(|t| t.trim_end().to_string()).unwrap_or(text)
}

/// `None` when there is nothing to escape or the bytes are not UTF-8. CDATA sections are left alone.
fn escape_lone_ampersands(bytes: &[u8]) -> Option<Vec<u8>> {
    static RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = RE
        .get_or_init(|| {
            Regex::new(r"(?s)<!\[CDATA\[.*?\]\]>|&(?:#[0-9]+|#x[0-9a-fA-F]+|[A-Za-z][A-Za-z0-9]*);|&").ok()
        })
        .as_ref()?;
    let text = std::str::from_utf8(bytes).ok()?;
    let fixed = re.replace_all(text, |c: &regex::Captures| {
        if &c[0] == "&" { "&amp;".to_string() } else { c[0].to_string() }
    });
    (fixed != text).then(|| fixed.into_owned().into_bytes())
}

pub fn normalize_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

pub fn extract_github_repo_url(text: &str) -> Option<String> {
    static GH_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = GH_RE
        .get_or_init(|| Regex::new(r"https?://github\.com/[A-Za-z0-9_.-]+/[A-Za-z0-9_.-]+").ok())
        .as_ref()?;
    re.find(text).map(|m| {
        m.as_str()
            .trim_end_matches(['.', ',', ')', ']', ';'])
            .to_string()
    })
}

/// True when `text` (lower case) contains `term` as a word of its own, plural included.
/// "trust" does not mention "rust". A term ending in `*` matches any word starting with it.
fn mentions(text: &str, term: &str) -> bool {
    let (stem, open_end) = match term.strip_suffix('*') {
        Some(stem) => (stem, true),
        None => (term, false),
    };
    text.match_indices(stem).any(|(at, _)| {
        let starts_word = !text[..at].chars().next_back().is_some_and(char::is_alphanumeric);
        let rest = &text[at + stem.len()..];
        let ends_word = |r: &str| !r.chars().next().is_some_and(char::is_alphanumeric);
        // "c++" is complete by itself: "c++26" is still C++.
        let own_end = !stem.ends_with(char::is_alphanumeric);
        starts_word
            && (open_end
                || own_end
                || ends_word(rest)
                || rest.strip_prefix('s').is_some_and(ends_word))
    })
}

/// Adds the canonical tags a record's own words name. Words with a second everyday meaning
/// (graph, fusion, prime, agent, neural, exploit...) count only in an unambiguous phrase.
pub fn infer_tags_from_text(title: &str, summary: &str, tags: &mut Vec<String>) {
    const TERMS: &[(&str, &[&str])] = &[
        ("rust", &["rust", "rustc"]),
        ("c-cpp", &["c++"]),
        ("go", &["golang"]),
        ("python", &["python", "cpython"]),
        ("typescript", &["typescript", "javascript", "node.js", "wasm", "webassembly"]),
        ("compilers", &["compiler", "llvm"]),
        ("databases", &["postgres", "postgresql", "sqlite", "database"]),
        ("distributed-systems", &["distributed system", "distributed database", "kubernetes", "k8s"]),
        (
            "consensus",
            &["consensus protocol", "consensus algorithm", "byzantine", "ethereum", "blockchain"],
        ),
        ("zkp", &["zero-knowledge", "zk-snark", "snark"]),
        ("post-quantum", &["post-quantum", "lattice-based"]),
        ("smart-contracts", &["smart contract"]),
        ("formal-proofs", &["lean 4", "lean4", "coq", "rocq", "isabelle", "formal verification"]),
        ("logic", &["mathematical logic", "model theory", "set theory"]),
        ("number-theory", &["number theory", "prime number"]),
        ("combinatorics", &["graph theory", "combinatori*"]),
        ("topology", &["homotopy", "cobordism", "knot theory", "topology"]),
        ("analysis-pde", &["pde", "partial differential equation"]),
        ("quantum-computing", &["qubit", "quantum comput*", "quantum error"]),
        ("condensed-matter", &["superconduct*"]),
        ("astrophysics", &["black hole", "cosmolog*", "astrophys*"]),
        ("optics-photonics", &["photon", "photonic*"]),
        ("kernel-os", &["linux kernel", "ebpf"]),
        ("semiconductors", &["risc-v", "semiconductor"]),
        (
            "infosec",
            &["vulnerabilit*", "zero-day", "malware", "ransomware", "remote code execution"],
        ),
        ("genomics-proteins", &["protein", "genome", "genomic*", "crispr"]),
        ("neuroscience", &["neuroscience", "neuron", "cortex", "cortical"]),
        ("clean-tech", &["nuclear fusion", "fusion reactor", "tokamak"]),
        ("materials-science", &["battery", "batteries"]),
        ("inference", &["vllm", "gguf", "llm inference", "quantized model"]),
        ("agents", &["ai agent", "llm agent", "coding agent", "multi-agent", "agentic"]),
        ("rag", &["retrieval-augmented"]),
        ("computer-vision", &["diffusion model", "image generation", "computer vision"]),
        ("robotics", &["robot", "robotic*"]),
        ("reinforcement-learning", &["reinforcement learning"]),
        ("llm", &["llm", "large language model"]),
    ];
    let text = normalize_whitespace(&format!("{title} {summary}")).to_lowercase();
    for (canon, terms) in TERMS {
        if terms.iter().any(|term| mentions(&text, term)) {
            tags.push(canon.to_string());
        }
    }
}

/// General software feeds (all filed under CS) also carry stories of other fields; moves such a
/// story to the field its own words name.
fn infer_area_override(default_area: Area, title: &str, summary: &str, url: &str) -> Area {
    const TERMS: &[(Area, &[&str])] = &[
        (Area::Crypto, &["zero-knowledge", "zk-snark", "ethereum", "cryptograph*"]),
        (Area::Physics, &["qubit", "quantum", "superconduct*", "astrophys*"]),
        (Area::Math, &["lean 4", "theorem", "conjecture", "number theory"]),
        (Area::Ai, &["llm", "transformer model", "language model"]),
        (Area::Systems, &["linux kernel", "cve", "zero-day", "risc-v", "semiconductor"]),
        (Area::Bio, &["crispr", "protein folding", "genomic*", "bioinformatics"]),
    ];
    if default_area != Area::Cs {
        return default_area;
    }
    let host = Url::parse(url).ok().and_then(|u| u.host_str().map(str::to_lowercase));
    match host.as_deref() {
        Some("eprint.iacr.org") => return Area::Crypto,
        Some("huggingface.co") => return Area::Ai,
        _ => {}
    }
    let text = normalize_whitespace(&format!("{title} {summary}")).to_lowercase();
    TERMS
        .iter()
        .find(|(_, terms)| terms.iter().any(|term| mentions(&text, term)))
        .map_or(default_area, |(area, _)| *area)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ahbar_shared::resolve_canonical_tag;
    use std::str::FromStr;

    fn tags_of(title: &str) -> Vec<String> {
        let mut tags = Vec::new();
        infer_tags_from_text(title, "", &mut tags);
        tags
    }

    #[test]
    fn a_lone_ampersand_does_not_cost_the_whole_feed() {
        let xml = br#"<?xml version="1.0"?><rss version="2.0"><channel><title>t</title>
<item><title>[$] R&D. &amp; growth</title><link>https://example.org/a</link>
<description><![CDATA[Fiscal R&D. Read on Aeon]]></description></item></channel></rss>"#;
        let fixed = escape_lone_ampersands(xml).unwrap();
        let fixed = String::from_utf8(fixed).unwrap();
        assert!(fixed.contains("R&amp;D. &amp; growth"));
        assert!(fixed.contains("<![CDATA[Fiscal R&D. Read on Aeon]]>"));
        assert!(feed_rs::parser::parse(fixed.as_bytes()).is_ok());
        assert_eq!(clean_html_text("A summary. Read on Aeon"), "A summary.");
    }

    #[test]
    fn words_inside_other_words_give_no_tag() {
        for title in [
            "Building trust in robust industrial systems",      // rust
            "A paradigm for graphics and paragraph layout",      // graph
            "Confusion about the new primer",                    // fusion, prime
            "Neural network pruning finds a travel agent",       // neural, agent
            "We exploit symmetry in heat diffusion",             // exploit, diffusion
            "Second quantization on a crystal lattice",
            "Scoqed intercoqs",
        ] {
            assert_eq!(tags_of(title), Vec::<String>::new(), "{title}");
        }
    }

    #[test]
    fn words_of_their_own_give_their_tag() {
        for (title, tag) in [
            ("Rust 1.95: what is new", "rust"),
            ("(Rust) async traits", "rust"),
            ("C++26 reflection in practice", "c-cpp"),
            ("Why we left C++", "c-cpp"),
            ("Running k8s on a laptop", "distributed-systems"),
            ("Two compilers walk into a bar", "compilers"),
            ("Unpatched critical vulnerabilities in orjson", "infosec"),
            ("Superconductivity near room temperature", "condensed-matter"),
            ("Node.js streams explained", "typescript"),
            ("LLMs for everyone", "llm"),
        ] {
            assert!(tags_of(title).contains(&tag.to_string()), "{title}: {:?}", tags_of(title));
        }
        // No canonical tag exists for these; they must not be filed under C or C++.
        assert!(tags_of("C# 15 and .NET 11 released").is_empty());
        for inferred in tags_of("Rust compiler, C++, robots, qubits, LLM agents, tokamak") {
            assert_eq!(resolve_canonical_tag(&inferred), Some(inferred.as_str()));
        }
    }

    #[test]
    fn a_story_changes_field_only_for_its_own_words() {
        let area = |title: &str, url: &str| infer_area_override(Area::Cs, title, "", url);
        let plain = "https://example.org/x";
        assert_eq!(area("Hallmarks of good software", plain), Area::Cs);
        assert_eq!(area("Power transformers in the city grid", plain), Area::Cs);
        assert_eq!(area("My blog moved", "https://example.org/llm-quantum-theorem"), Area::Cs);
        assert_eq!(area("My blog moved", "https://evil.example/huggingface.co"), Area::Cs);
        assert_eq!(area("A small model", "https://huggingface.co/a/b"), Area::Ai);
        assert_eq!(area("Patch for CVE-2026-1234", plain), Area::Systems);
        assert_eq!(area("Fine-tuning LLMs at home", plain), Area::Ai);
        assert_eq!(infer_area_override(Area::Bio, "Quantum LLM", "", plain), Area::Bio);
    }

    #[test]
    fn test_alternate_user_agent_swaps_browser_and_bot() {
        assert_eq!(alternate_user_agent(BROWSER_USER_AGENT), BOT_USER_AGENT);
        assert_eq!(alternate_user_agent(BOT_USER_AGENT), BROWSER_USER_AGENT);
        assert!(BOT_USER_AGENT.starts_with("Ahbar/1.0"));
    }

    #[test]
    fn test_http_client_init_and_browser_headers() {
        let client = build_http_client();
        assert!(client.is_ok(), "HTTP client must initialize without panic");

        let headers = build_default_headers();
        let ua = headers.get(USER_AGENT).and_then(|v| v.to_str().ok()).unwrap_or("");
        assert!(ua.contains("Mozilla/5.0"));
        assert!(!ua.contains("AhbarBot"));

        let accept = headers.get(ACCEPT).and_then(|v| v.to_str().ok()).unwrap_or("");
        assert!(accept.contains("application/rss+xml"));
        assert!(accept.contains("application/atom+xml"));
        assert!(accept.contains("text/html"));
    }

    #[test]
    fn test_ssrf_forbidden_ips_comprehensive() {
        let blocked = [
            "127.0.0.1",
            "127.255.255.254",
            "0.0.0.0",
            "0.10.20.30",
            "10.0.0.1",
            "172.16.0.1",
            "172.31.255.255",
            "192.168.1.1",
            "169.254.169.254",
            "100.64.0.1",
            "100.127.255.254",
            "224.0.0.1",
            "255.255.255.255",
            "192.0.2.1",
            "198.18.0.1",
            "240.0.0.1",
            "::1",
            "::",
            "fc00::1",
            "fd12:3456:789a::1",
            "fe80::1",
            "fec0::1",
            "ff02::1",
            "2001:db8::1",
            "::ffff:127.0.0.1",
            "::ffff:10.0.0.1",
            "::ffff:169.254.169.254",
            "::ffff:172.16.0.5",
            "64:ff9b::127.0.0.1",
            "64:ff9b::169.254.169.254",
        ];
        for ip_str in blocked {
            let ip = IpAddr::from_str(ip_str).expect("valid ip literal");
            assert!(is_forbidden_ip(ip), "expected {} to be blocked", ip_str);
        }

        let allowed = [
            "1.1.1.1",
            "8.8.8.8",
            "172.15.255.255",
            "172.32.0.1",
            "100.63.255.255",
            "100.128.0.1",
            "192.169.0.1",
            "2606:4700:4700::1111",
            "2001:4860:4860::8888",
            "::ffff:1.1.1.1",
            "64:ff9b::8.8.8.8",
        ];
        for ip_str in allowed {
            let ip = IpAddr::from_str(ip_str).expect("valid ip literal");
            assert!(!is_forbidden_ip(ip), "expected {} to be allowed", ip_str);
        }
    }

    #[test]
    fn test_ssrf_url_obfuscation_and_schemes() {
        let blocked_urls = [
            "http://127.0.0.1/admin",
            "http://2130706433/",
            "http://0x7f000001/",
            "http://127.1/",
            "http://0.0.0.0/",
            "http://169.254.169.254/latest/meta-data/",
            "http://[::1]/",
            "http://[fd00::1]/secret",
            "http://[fe80::1]/",
            "http://[::ffff:127.0.0.1]/",
            "http://[::FFFF:7f00:1]/",
            "http://[::ffff:169.254.169.254]/",
            "http://arxiv.org@127.0.0.1/abs/2610.12345",
            "http://localhost/feed.xml",
            "http://LOCALHOST./feed.xml",
            "http://api.localhost/feed.xml",
            "http://service.internal/feed.xml",
            "file:///etc/passwd",
            "ftp://example.com/feed.xml",
        ];
        for raw in blocked_urls {
            let parsed = Url::parse(raw).expect("parseable test url");
            assert!(
                validate_request_url(&parsed).is_err(),
                "expected URL to be blocked: {}",
                raw
            );
        }

        let allowed = Url::parse("https://export.arxiv.org/rss/cs.AI").unwrap();
        assert!(validate_request_url(&allowed).is_ok());
    }

    #[test]
    fn test_validate_resolved_addrs_rejects_mixed_and_empty() {
        assert!(validate_resolved_addrs(&[]).is_err());

        let mixed = vec![
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(10, 0, 0, 5)), 443),
        ];
        assert!(validate_resolved_addrs(&mixed).is_err());

        let public_only = vec![
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(1, 1, 1, 1)), 443),
            SocketAddr::new(IpAddr::V4(Ipv4Addr::new(8, 8, 8, 8)), 443),
        ];
        assert!(validate_resolved_addrs(&public_only).is_ok());
    }

    #[tokio::test]
    async fn test_fetch_single_source_blocks_loopback_target() {
        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let url_literal: &'static str =
            Box::leak(format!("http://127.0.0.1:{}/feed.xml", addr.port()).into_boxed_str());
        let src = SourceDescriptor {
            id: "ssrf-test",
            name: "SSRF Test",
            area: Area::Systems,
            kind: SourceKind::RssAtom,
            url: url_literal,
            authority_weight: 1.0,
            is_academic_paper: false,
            default_tags: &[],
        };
        let client = build_http_client().unwrap();
        let (items, health) = fetch_single_source(&client, &src).await;
        assert!(items.is_empty());
        assert_eq!(health.status, "ssrf_blocked");
    }

    /// Runs `with_second_try` over scripted statuses; returns the number of tries and the status.
    async fn tries_for(statuses: &[&str], retry_until: Instant) -> (usize, String) {
        let mut tries = 0;
        let fetch = || {
            let status = statuses[tries].to_string();
            tries += 1;
            async move {
                let health = SourceHealthRecord {
                    id: "t".to_string(),
                    name: "T".to_string(),
                    area: Area::Bio,
                    url: "https://example.org/feed".to_string(),
                    status,
                    items_fetched: 0,
                    latency_ms: 0,
                    last_checked: String::new(),
                    error: None,
                };
                (Vec::new(), health)
            }
        };
        let (_, health) = with_second_try(fetch, Duration::ZERO, retry_until).await;
        (tries, health.status)
    }

    /// 24.12.2026: one HTTP 500 cost bioRxiv the day. 14.12.2026: 429 cost arXiv nine queries.
    #[tokio::test]
    async fn a_passing_failure_gets_one_second_try() {
        let later = Instant::now() + Duration::from_secs(600);
        for status in ["http_500", "http_504", "http_429", "error", "read_error", "parse_error"] {
            assert_eq!(tries_for(&[status, "ok"], later).await, (2, "ok".to_string()), "{status}");
        }
        assert_eq!(tries_for(&["error", "http_503"], later).await, (2, "http_503".to_string()));
        for status in ["ok", "http_403", "http_404", "http_410", "ssrf_blocked", "payload_too_large"] {
            assert_eq!(tries_for(&[status], later).await, (1, status.to_string()));
        }
        // Past the window a failure stands.
        assert_eq!(tries_for(&["error"], Instant::now()).await, (1, "error".to_string()));
    }

    #[tokio::test]
    async fn test_safe_dns_resolver_rejects_localhost() {
        let resolver = SafeDnsResolver;
        let name = Name::from_str("localhost").unwrap();
        let res = resolver.resolve(name).await;
        assert!(
            res.is_err(),
            "SafeDnsResolver must block localhost DNS resolution"
        );
    }

    #[test]
    fn test_clean_html_text_strips_script_and_style() {
        let raw = "<style>.a{color:red}</style><script>alert(1)</script><p>Hello <b>Rust</b> &amp; Math!</p>";
        assert_eq!(clean_html_text(raw), "Hello Rust & Math!");
    }
}
