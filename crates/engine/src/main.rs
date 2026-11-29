mod emit;
mod ingest;
mod mailer;
mod seed;
mod triage;

use ahbar_shared::{
    Area, ContentFilter, DailyIssue, DigestDensity, DigestFrequency, DigestMode, EditionType,
    IssueStats, SourceHealthRecord, SubscriptionPreferences, SOURCES,
};
use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use chrono_tz::Europe::Istanbul;
use hmac::{Hmac, Mac};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};

const DEV_HMAC_SECRET: &str = "ahbar-default-dev-hmac-secret-key";
const LEDGER_PREFIX: &str = "h1:";

type Ledger = BTreeMap<String, BTreeSet<String>>;

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let args: Vec<String> = env::args().collect();
    let offline_mode = args.iter().any(|a| a == "--offline");
    let root_dir = args
        .windows(2)
        .find(|w| w[0] == "--root")
        .map(|w| PathBuf::from(&w[1]))
        .unwrap_or(env::current_dir()?);

    let now = Utc::now();
    let date_str = args
        .windows(2)
        .find(|w| w[0] == "--date")
        .map(|w| w[1].clone())
        .unwrap_or_else(|| istanbul_date(now).format("%Y-%m-%d").to_string());

    let parsed_date = NaiveDate::parse_from_str(&date_str, "%Y-%m-%d")
        .unwrap_or_else(|_| istanbul_date(now));
    let edition_type = match parsed_date.weekday() {
        Weekday::Sat | Weekday::Sun => EditionType::Weekend,
        _ => EditionType::Daily,
    };

    let site_base_url = env::var("AHBAR_BASE_URL")
        .unwrap_or_else(|_| "https://latifkedi.github.io/ahbar".to_string());
    let in_ci = env::var("GITHUB_ACTIONS").is_ok() || env::var("CI").is_ok();
    let (hmac_secret, secret_weak) = resolve_hmac_secret(env::var("AHBAR_HMAC_SECRET").ok());
    if in_ci && !offline_mode {
        if secret_weak {
            println!("::warning::AHBAR_HMAC_SECRET tanımsız veya varsayılan; geliştirme anahtarı kullanılıyor. Gerçek bir secret tanımlayın (eklenince o günün defteri atlanır, çift gönderim olmaz).");
        }
        if !has_llm_key() {
            println!("::warning::Hiç LLM API anahtarı tanımlı değil; özetler çıkarımsal moda düşecek.");
        }
    }

    println!(
        "[Ahbar Engine] Building {:?} Issue for {} (offline={})",
        edition_type, date_str, offline_mode
    );

    let force_regen = args.iter().any(|a| a == "--force-regenerate");
    let existing_issue = if force_regen {
        None
    } else {
        load_existing_issue(&root_dir, &date_str)
    };

    // Idempotent: a second trigger (cron + backup cron) for an already-published day must not
    // re-ingest or re-summarize; it only resumes delivery to subscribers not yet served.
    let (issue, preview_count) = match existing_issue {
        Some(issue) => {
            println!(
                "[Ahbar Engine] Issue #{} for {} already published; skipping generation (no-op). Use --force-regenerate to rebuild.",
                issue.issue_number, issue.date
            );
            (issue, None)
        }
        None => {
        let now_iso = now.to_rfc3339();
        let mut raw_candidates = Vec::new();
        let mut health_records = Vec::new();

        if !offline_mode {
            let fetched = ingest::fetch_all_sources().await;
            raw_candidates = fetched.candidates;
            health_records = fetched.health;
        } else {
            for src in SOURCES {
                health_records.push(SourceHealthRecord {
                    id: src.id.to_string(),
                    name: src.name.to_string(),
                    area: src.area,
                    url: src.url.to_string(),
                    status: "offline_seed".to_string(),
                    items_fetched: 3,
                    latency_ms: 0,
                    last_checked: now_iso.clone(),
                    error: None,
                });
            }
        }

        // Ensure every one of the 7 areas has at least 3 high-rigor dispatches
        let baseline = seed::baseline_candidates(&now_iso);
        let mut area_counts: HashMap<Area, usize> = HashMap::new();
        for c in &raw_candidates {
            *area_counts.entry(c.area).or_insert(0) += 1;
        }
        for base_cand in baseline {
            if *area_counts.get(&base_cand.area).unwrap_or(&0) < 3 {
                *area_counts.entry(base_cand.area).or_insert(0) += 1;
                raw_candidates.push(base_cand);
            }
        }

        let raw_items_scanned = raw_candidates.len();
        let clusters = triage::stage1_cluster_and_rank(raw_candidates);
        let clusters_formed = clusters.len();

        let next_issue_number = compute_issue_number(&root_dir, &date_str);
        let items =
            triage::stage2_evaluate_and_summarize(clusters, &date_str, next_issue_number).await;

        let top_picks_count = items.iter().filter(|i| i.is_top_pick).count();
        let sources_healthy = health_records
            .iter()
            .filter(|h| h.status == "ok" || h.status == "offline_seed")
            .count();

        let issue = DailyIssue {
            issue_number: next_issue_number,
            date: date_str.clone(),
            edition_type,
            generated_at: now_iso,
            stats: IssueStats {
                sources_checked: SOURCES.len(),
                sources_healthy,
                raw_items_scanned,
                clusters_formed,
                qualified_items: items.len(),
                top_picks_count,
            },
            items,
        };

        emit::emit_all(&root_dir, &issue, &health_records, &site_base_url)?;

        // Render sample email previews (10 areas × 3 items = 30 items) in both English and Turkish
        let default_prefs = SubscriptionPreferences {
            email: "reader@example.org".to_string(),
            mode: DigestMode::Standard,
            density: DigestDensity::ThreePerArea,
            frequency: DigestFrequency::Daily,
            content_filter: ContentFilter::All,
            areas: Area::ALL.to_vec(),
            tags: Vec::new(),
            lang: "en".to_string(),
            verified: true,
        };
        let selected_for_preview = mailer::select_items_for_subscriber(&issue, &default_prefs);
        let preview_en = mailer::render_digest_email_bundle(
            &issue,
            &selected_for_preview,
            &default_prefs.email,
            &site_base_url,
            &hmac_secret,
            "en",
        );
        let preview_tr = mailer::render_digest_email_bundle(
            &issue,
            &selected_for_preview,
            &default_prefs.email,
            &site_base_url,
            &hmac_secret,
            "tr",
        );
        fs::write(root_dir.join("data").join("sample-email-en.html"), &preview_en.html)?;
        fs::write(root_dir.join("data").join("sample-email-tr.html"), &preview_tr.html)?;
            let n = selected_for_preview.len();
            (issue, Some(n))
        }
    };

    if args.iter().any(|a| a == "--send-emails") {
        let client = reqwest::Client::new();
        let default_lang = env::var("AHBAR_EMAIL_LANG").unwrap_or_else(|_| "tr".to_string());
        let subscribers = collect_active_subscribers(&client, &root_dir, &default_lang).await;

        if subscribers.is_empty() {
            if env::var("AHBAR_TO_EMAIL").map_or(true, |v| v.trim().is_empty()) {
                println!("::warning::Abone kaynağı yok — AHBAR_TO_EMAIL secret'ı tanımlayın");
            }
            println!("[Ahbar Engine] Notice: --send-emails specified but no active subscribers found (check AHBAR_SUBSCRIBERS_URL, RESEND_AUDIENCE_ID, AHBAR_SHEET_CSV_URL, or AHBAR_TO_EMAIL)");
        } else {
            let force_resend = args.iter().any(|a| a == "--force-send-emails" || a == "--force-resend");
            let ledger_path = root_dir.join("data").join("dispatch-log.json");
            let mut ledger = load_dispatch_ledger(&ledger_path);
            if migrate_ledger(&mut ledger, &hmac_secret) {
                save_dispatch_ledger(&ledger_path, &ledger);
            }
            let fp = ledger_fingerprint(&hmac_secret);
            let key_mismatch = !force_resend && fingerprint_conflict(&ledger, &issue.date, &fp);
            if key_mismatch {
                println!("::warning::Defter anahtarı değişmiş (parmak izi uyuşmuyor); {} günü için kimlere gönderildiği bilinmiyor, çift gönderimi önlemek için bugünkü gönderim atlandı.", issue.date);
            }
            let mut dispatched_count = 0;

            println!(
                "[Ahbar Engine] Starting automated daily dispatch to {} unique subscriber(s)...",
                subscribers.len()
            );

            for sub in subscribers.iter().filter(|_| !key_mismatch) {
                let norm_email = normalize_email(&sub.email);
                let key = ledger_key(&hmac_secret, &norm_email);
                let tag = &key[LEDGER_PREFIX.len()..LEDGER_PREFIX.len() + 8];
                if !force_resend
                    && ledger
                        .get(&issue.date)
                        .is_some_and(|sent| sent.contains(&key))
                {
                    println!(
                        "[Ahbar Engine] Skipping subscriber {}: already received today's issue ({}). Use --force-resend to override.",
                        tag, issue.date
                    );
                    continue;
                }

                let selected = mailer::select_items_for_subscriber(&issue, sub);
                if selected.is_empty() {
                    continue;
                }
                let bundle = mailer::render_digest_email_bundle(
                    &issue,
                    &selected,
                    &norm_email,
                    &site_base_url,
                    &hmac_secret,
                    &sub.lang,
                );
                let subject = if sub.lang == "tr" {
                    format!("Ahbar Sayı #{} — {}", issue.issue_number, issue.date)
                } else {
                    format!("Ahbar Issue #{} — {}", issue.issue_number, issue.date)
                };

                match mailer::dispatch_email_multipart(
                    &client,
                    &norm_email,
                    &subject,
                    &bundle.text,
                    &bundle.html,
                    Some(&bundle.unsubscribe_url),
                )
                .await
                {
                    Ok(provider) => {
                        println!(
                            "[Ahbar Engine] Successfully delivered issue to subscriber {} via {}",
                            tag, provider
                        );
                        // Persist after EVERY success so a crash mid-run never causes a re-send.
                        let day = ledger.entry(issue.date.clone()).or_default();
                        day.insert(key);
                        day.insert(fp.clone());
                        save_dispatch_ledger(&ledger_path, &ledger);
                        dispatched_count += 1;
                    }
                    Err(e) => eprintln!(
                        "[Ahbar Engine] Delivery failed for subscriber {}: {}",
                        tag,
                        e.replace(&norm_email, "<redacted>")
                    ),
                }
            }
            println!("[Ahbar Engine] Dispatch complete: {} new delivery(ies).", dispatched_count);
        }
    }

    if preview_count.is_some()
        && (args.iter().any(|a| a == "--send-telegram") || env::var("TELEGRAM_BOT_TOKEN").is_ok())
    {
        if let (Ok(token), Ok(chat_id)) =
            (env::var("TELEGRAM_BOT_TOKEN"), env::var("TELEGRAM_CHAT_ID"))
        {
            let client = reqwest::Client::new();
            match mailer::dispatch_telegram_digest(
                &client,
                &issue,
                &token,
                &chat_id,
                &site_base_url,
            )
            .await
            {
                Ok(_) => println!(
                    "[Ahbar Engine] Dispatched Telegram daily digest to {}",
                    chat_id
                ),
                Err(e) => eprintln!("[Ahbar Engine] Telegram dispatch error: {}", e),
            }
        }
    }

    println!(
        "[Ahbar Engine] Emitted Issue #{} ({}) -> {} qualified items ({} Top Picks, {} in 10x3 email)",
        issue.issue_number,
        issue.date,
        issue.stats.qualified_items,
        issue.stats.top_picks_count,
        preview_count.unwrap_or(0)
    );

    Ok(())
}


#[inline]
fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

fn istanbul_date(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&Istanbul).date_naive()
}

/// Returns (secret, is_weak). A missing/blank/dev-default secret is weak: callers warn, never abort.
fn resolve_hmac_secret(raw: Option<String>) -> (String, bool) {
    let secret = raw.map(|s| s.trim().to_string()).unwrap_or_default();
    let weak = secret.is_empty() || secret == DEV_HMAC_SECRET;
    (if secret.is_empty() { DEV_HMAC_SECRET.to_string() } else { secret }, weak)
}

fn has_llm_key() -> bool {
    [
        "FREELLMAPI_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GROQ_API_KEY", "CEREBRAS_API_KEY",
        "OPENROUTER_API_KEY", "MISTRAL_API_KEY", "GITHUB_MODELS_TOKEN",
    ]
    .iter()
    .any(|k| env::var(k).is_ok_and(|v| !v.trim().is_empty()))
}

/// Short key fingerprint (first 8 hex of an HMAC), stored in each day's ledger set as `fp:<hex>`.
fn ledger_fingerprint(secret: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(b"ahbar-ledger-fingerprint-v1");
    format!("fp:{}", &hex::encode(mac.finalize().into_bytes())[..8])
}

/// True when the day's ledger was written with a different key (its hashes are unreadable now).
fn fingerprint_conflict(ledger: &Ledger, date: &str, fp: &str) -> bool {
    ledger
        .get(date)
        .is_some_and(|d| d.iter().any(|e| e.starts_with("fp:") && e != fp))
}

/// Salted (keyed) HMAC-SHA256 of the normalized address; the ledger never stores plain e-mail.
fn ledger_key(secret: &str, email: &str) -> String {
    let mut mac = Hmac::<Sha256>::new_from_slice(secret.as_bytes()).expect("HMAC accepts any key length");
    mac.update(b"ahbar-dispatch-ledger-v1:");
    mac.update(normalize_email(email).as_bytes());
    format!("{}{}", LEDGER_PREFIX, hex::encode(mac.finalize().into_bytes()))
}

/// Rewrites legacy plain-address entries as hashes. Returns true if anything changed.
fn migrate_ledger(ledger: &mut Ledger, secret: &str) -> bool {
    let mut changed = false;
    for sent in ledger.values_mut() {
        if sent.iter().any(|e| e.contains('@')) {
            let migrated: BTreeSet<String> = sent
                .iter()
                .map(|e| if e.contains('@') { ledger_key(secret, e) } else { e.clone() })
                .collect();
            *sent = migrated;
            sent.insert(ledger_fingerprint(secret));
            changed = true;
        }
    }
    changed
}

fn load_existing_issue(root_dir: &Path, date: &str) -> Option<DailyIssue> {
    let raw = fs::read_to_string(root_dir.join("data").join("issues").join(format!("{}.json", date))).ok()?;
    serde_json::from_str::<DailyIssue>(&raw).ok().filter(|i| i.date == date)
}

fn load_dispatch_ledger(path: &Path) -> Ledger {
    if path.exists() {
        if let Ok(raw) = fs::read_to_string(path) {
            if let Ok(map) = serde_json::from_str::<Ledger>(&raw) {
                return map;
            }
        }
    }
    Ledger::new()
}

/// Atomic write: temp file in the same directory, then rename over the ledger.
fn save_dispatch_ledger(path: &Path, ledger: &Ledger) {
    if let Ok(json) = serde_json::to_string_pretty(ledger) {
        let tmp = path.with_extension("json.tmp");
        if fs::write(&tmp, json).is_ok() && fs::rename(&tmp, path).is_err() {
            let _ = fs::remove_file(&tmp);
            eprintln!("[Ahbar Engine] Warning: could not persist dispatch ledger");
        }
    }
}

fn is_valid_email(e: &str) -> bool {
    if e.is_empty()
        || e.len() > 254
        || e.chars().any(|c| c.is_control() || c.is_whitespace() || "<>(),;:\\\"[]".contains(c))
    {
        return false;
    }
    let Some((local, domain)) = e.split_once('@') else { return false };
    if local.is_empty() || local.len() > 64 || domain.contains('@') || !domain.contains('.') {
        return false;
    }
    domain
        .split('.')
        .all(|l| !l.is_empty() && !l.starts_with('-') && !l.ends_with('-'))
}

async fn collect_active_subscribers(
    client: &reqwest::Client,
    root_dir: &Path,
    default_lang: &str,
) -> Vec<SubscriptionPreferences> {
    let mut subscribers: Vec<SubscriptionPreferences> = Vec::new();
    let mut seen_emails = HashSet::new();

    // 1. From local data/subscribers.json (if present)
    let subs_file = root_dir.join("data").join("subscribers.json");
    if subs_file.exists() {
        if let Ok(raw) = fs::read_to_string(&subs_file) {
            if let Ok(list) = serde_json::from_str::<Vec<SubscriptionPreferences>>(&raw) {
                for mut s in list {
                    let norm = normalize_email(&s.email);
                    if !norm.is_empty() && s.verified && seen_emails.insert(norm.clone()) {
                        s.email = norm;
                        subscribers.push(s);
                    }
                }
            }
        }
    }

    // 2. From Google Sheets published CSV (AHBAR_SHEET_CSV_URL)
    if let Ok(sheet_url) = env::var("AHBAR_SHEET_CSV_URL") {
        let trimmed = sheet_url.trim();
        if !trimmed.is_empty() {
            if let Ok(resp) = client.get(trimmed).send().await {
                if resp.status().is_success() {
                    if let Ok(csv_text) = resp.text().await {
                        parse_subscribers_from_csv(&csv_text, default_lang, &mut seen_emails, &mut subscribers);
                    }
                }
            }
        }
    }

    // 3. From Cloudflare Worker API (AHBAR_SUBSCRIBERS_URL)
    if let Ok(worker_url) = env::var("AHBAR_SUBSCRIBERS_URL") {
        let secret = env::var("AHBAR_HMAC_SECRET").unwrap_or_else(|_| DEV_HMAC_SECRET.to_string());
        if let Ok(resp) = client.get(&worker_url).bearer_auth(&secret).send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(list) = json.get("subscribers").and_then(|v| v.as_array()) {
                        for item in list {
                            if let Some(email) = item.get("email").and_then(|v| v.as_str()) {
                                let norm = normalize_email(email);
                                if !norm.is_empty() && seen_emails.insert(norm.clone()) {
                                    let lang = item.get("lang").and_then(|v| v.as_str()).unwrap_or(default_lang).to_string();
                                    subscribers.push(SubscriptionPreferences {
                                        email: norm,
                                        mode: DigestMode::Standard,
                                        density: DigestDensity::ThreePerArea,
                                        frequency: DigestFrequency::Daily,
                                        content_filter: ContentFilter::All,
                                        areas: Area::ALL.to_vec(),
                                        tags: Vec::new(),
                                        lang,
                                        verified: true,
                                    });
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 3. From Resend Audience API (if RESEND_AUDIENCE_ID and RESEND_API_KEY are configured)
    if let (Ok(resend_key), Ok(aud_id)) = (env::var("RESEND_API_KEY"), env::var("RESEND_AUDIENCE_ID")) {
        let url = format!("https://api.resend.com/audiences/{}/contacts", aud_id);
        if let Ok(resp) = client.get(&url).bearer_auth(&resend_key).send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    if let Some(contacts) = json.get("data").and_then(|v| v.as_array()) {
                        for c in contacts {
                            let unsub = c.get("unsubscribed").and_then(|v| v.as_bool()).unwrap_or(false);
                            if !unsub {
                                if let Some(em) = c.get("email").and_then(|v| v.as_str()) {
                                    let norm = normalize_email(em);
                                    if !norm.is_empty() && seen_emails.insert(norm.clone()) {
                                        subscribers.push(SubscriptionPreferences {
                                            email: norm,
                                            mode: DigestMode::Standard,
                                            density: DigestDensity::ThreePerArea,
                                            frequency: DigestFrequency::Daily,
                                            content_filter: ContentFilter::All,
                                            areas: Area::ALL.to_vec(),
                                            tags: Vec::new(),
                                            lang: default_lang.to_string(),
                                            verified: true,
                                        });
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 4. From Brevo Contacts API (if BREVO_API_KEY is configured)
    if let Ok(brevo_key) = env::var("BREVO_API_KEY") {
        if !brevo_key.is_empty() {
            let url = if let Ok(list_id) = env::var("BREVO_LIST_ID") {
                format!("https://api.brevo.com/v3/contacts/lists/{}/contacts?limit=500", list_id)
            } else {
                "https://api.brevo.com/v3/contacts?limit=500".to_string()
            };
            if let Ok(resp) = client.get(&url).header("api-key", &brevo_key).send().await {
                if resp.status().is_success() {
                    if let Ok(json) = resp.json::<serde_json::Value>().await {
                        if let Some(contacts) = json.get("contacts").and_then(|v| v.as_array()) {
                            for c in contacts {
                                let blacklisted = c.get("emailBlacklisted").and_then(|v| v.as_bool()).unwrap_or(false);
                                if !blacklisted {
                                    if let Some(em) = c.get("email").and_then(|v| v.as_str()) {
                                        let norm = normalize_email(em);
                                        if !norm.is_empty() && seen_emails.insert(norm.clone()) {
                                            subscribers.push(SubscriptionPreferences {
                                                email: norm,
                                                mode: DigestMode::Standard,
                                                density: DigestDensity::ThreePerArea,
                                                frequency: DigestFrequency::Daily,
                                                content_filter: ContentFilter::All,
                                                areas: Area::ALL.to_vec(),
                                                tags: Vec::new(),
                                                lang: default_lang.to_string(),
                                                verified: true,
                                            });
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    // 5. From AHBAR_TO_EMAIL environment fallback
    if let Ok(direct_emails) = env::var("AHBAR_TO_EMAIL") {
        for em in direct_emails.split(',').map(normalize_email).filter(|s| !s.is_empty()) {
            if seen_emails.insert(em.clone()) {
                subscribers.push(SubscriptionPreferences {
                    email: em,
                    mode: DigestMode::Standard,
                    density: DigestDensity::ThreePerArea,
                    frequency: DigestFrequency::Daily,
                    content_filter: ContentFilter::All,
                    areas: Area::ALL.to_vec(),
                    tags: Vec::new(),
                    lang: default_lang.to_string(),
                    verified: true,
                });
            }
        }
    }

    subscribers.retain(|s| is_valid_email(&s.email));
    subscribers
}

fn compute_issue_number(root_dir: &Path, date_str: &str) -> u32 {
    let archive_path = root_dir.join("data").join("archive.json");
    if let Ok(raw) = fs::read_to_string(archive_path) {
        if let Ok(entries) = serde_json::from_str::<Vec<ahbar_shared::ArchiveEntry>>(&raw) {
            if let Some(existing) = entries.iter().find(|e| e.date == date_str) {
                return existing.issue_number;
            }
            return entries.iter().map(|e| e.issue_number).max().unwrap_or(0) + 1;
        }
    }
    1
}

fn parse_subscribers_from_csv(
    csv_text: &str,
    default_lang: &str,
    seen_emails: &mut HashSet<String>,
    subscribers: &mut Vec<SubscriptionPreferences>,
) {
    let text = csv_text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    // A header row (or any junk row) simply has no valid e-mail field and is skipped.
    for record in reader.records().flatten() {
        let email_candidate = record
            .iter()
            .map(|f| f.trim().trim_matches('"').trim())
            .find(|f| f.contains('@') && !f.starts_with("http") && is_valid_email(&normalize_email(f)));
        if let Some(em) = email_candidate {
            let norm = normalize_email(em);
            if seen_emails.insert(norm.clone()) {
                let sub_lang = record
                    .iter()
                    .find(|f| f.eq_ignore_ascii_case("tr") || f.eq_ignore_ascii_case("en"))
                    .map(|l| l.to_lowercase())
                    .unwrap_or_else(|| default_lang.to_string());
                subscribers.push(SubscriptionPreferences {
                    email: norm,
                    mode: DigestMode::Standard,
                    density: DigestDensity::ThreePerArea,
                    frequency: DigestFrequency::Daily,
                    content_filter: ContentFilter::All,
                    areas: Area::ALL.to_vec(),
                    tags: Vec::new(),
                    lang: sub_lang,
                    verified: true,
                });
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parse_google_sheets_csv() {
        let sample_csv = "Zaman damgası,E-posta,Bülten Dili\n\
                          \"2026/10/20 18:30:00\",alice@example.com,tr\n\
                          \"2026/10/20 18:35:00\",Bob@Example.Com,EN\n\
                          \"2026/10/20 18:40:00\",ALICE@example.com,tr\n"; // duplicate
        let mut seen = HashSet::new();
        let mut subs = Vec::new();
        parse_subscribers_from_csv(sample_csv, "tr", &mut seen, &mut subs);

        assert_eq!(subs.len(), 2);
        assert_eq!(subs[0].email, "alice@example.com");
        assert_eq!(subs[0].lang, "tr");
        assert_eq!(subs[1].email, "bob@example.com");
        assert_eq!(subs[1].lang, "en");
    }

    #[test]
    fn test_normalize_email_trims_and_lowercases() {
        assert_eq!(normalize_email("  User@Example.COM  "), "user@example.com");
        assert_eq!(normalize_email("test.email+tag@gmail.com"), "test.email+tag@gmail.com");
    }

    fn tmp_dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("ahbar-test-{}-{}", tag, std::process::id()));
        let _ = fs::create_dir_all(&d);
        d
    }

    #[test]
    fn test_ledger_is_hashed_atomic_and_persistent() {
        let dir = tmp_dir("ledger");
        let path = dir.join("dispatch-log.json");
        let mut ledger = load_dispatch_ledger(&path);
        let key = ledger_key("s3cret", "Reader@Example.org ");
        assert_eq!(key, ledger_key("s3cret", "reader@example.org"));
        assert_ne!(key, ledger_key("other", "reader@example.org"));
        ledger.entry("2026-10-20".into()).or_default().insert(key.clone());
        save_dispatch_ledger(&path, &ledger);
        assert!(!path.with_extension("json.tmp").exists());
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains('@'));
        assert!(load_dispatch_ledger(&path)["2026-10-20"].contains(&key));
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_legacy_plain_ledger_migrates_to_sent() {
        let mut ledger = Ledger::new();
        ledger.entry("2026-10-20".into()).or_default().insert("Old@Example.org".into());
        assert!(migrate_ledger(&mut ledger, "k"));
        assert!(ledger["2026-10-20"].contains(&ledger_key("k", "old@example.org")));
        assert!(!migrate_ledger(&mut ledger, "k"));
        assert!(!ledger["2026-10-20"].iter().any(|e| e.contains('@')));
    }

    #[test]
    fn test_partial_ledger_only_unsent_remain() {
        let mut ledger = Ledger::new();
        ledger.entry("d".into()).or_default().insert(ledger_key("k", "a@example.org"));
        let todo: Vec<_> = ["a@example.org", "b@example.org"]
            .into_iter()
            .filter(|e| !ledger["d"].contains(&ledger_key("k", e)))
            .collect();
        assert_eq!(todo, vec!["b@example.org"]);
    }

    #[test]
    fn test_istanbul_midnight_boundary() {
        let t = |s: &str| istanbul_date(DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc));
        assert_eq!(t("2026-11-28T20:59:59Z").to_string(), "2026-11-28");
        assert_eq!(t("2026-11-28T21:00:00Z").to_string(), "2026-11-29");
        assert_eq!(t("2026-11-28T23:59:59Z").to_string(), "2026-11-29");
    }

    #[test]
    fn test_hmac_secret_policy() {
        assert_eq!(resolve_hmac_secret(None), (DEV_HMAC_SECRET.to_string(), true));
        assert!(resolve_hmac_secret(Some("  ".into())).1);
        assert!(resolve_hmac_secret(Some(DEV_HMAC_SECRET.into())).1);
        assert_eq!(resolve_hmac_secret(Some(" real ".into())), ("real".to_string(), false));
    }

    #[test]
    fn test_fingerprint_detects_key_change() {
        let mut ledger = Ledger::new();
        let day = ledger.entry("d".into()).or_default();
        day.insert(ledger_key("old", "a@example.org"));
        day.insert(ledger_fingerprint("old"));
        assert!(!fingerprint_conflict(&ledger, "d", &ledger_fingerprint("old")));
        assert!(fingerprint_conflict(&ledger, "d", &ledger_fingerprint("new")));
        assert!(!fingerprint_conflict(&ledger, "other-day", &ledger_fingerprint("new")));
        assert_eq!(ledger_fingerprint("old").len(), 11);
    }

    #[test]
    fn test_csv_variants_bom_crlf_quotes_blank_header() {
        let csv = "\u{feff}\"Zaman, damgası\",E-posta,Dil\r\n\r\n\"2026/10/20, 18:30\",\"a@example.com\",tr\r\n,,\r\n\"x, y\",not-an-email,en\r\n2026/10/20,B@Example.com,EN\r\n";
        let (mut seen, mut subs) = (HashSet::new(), Vec::new());
        parse_subscribers_from_csv(csv, "tr", &mut seen, &mut subs);
        let got: Vec<_> = subs.iter().map(|s| (s.email.as_str(), s.lang.as_str())).collect();
        assert_eq!(got, vec![("a@example.com", "tr"), ("b@example.com", "en")]);
    }

    #[test]
    fn test_csv_no_header_first_row_kept() {
        let (mut seen, mut subs) = (HashSet::new(), Vec::new());
        parse_subscribers_from_csv("first@example.com,tr\nsecond@example.com,en", "tr", &mut seen, &mut subs);
        assert_eq!(subs.len(), 2);
    }

    #[test]
    fn test_email_validation() {
        assert!(is_valid_email("a.b+c@example.co.uk"));
        for bad in ["", "a@b", "a@@b.com", "@b.com", "a b@c.com", "a@-b.com", "a@b..com", "a\r\nBcc: x@y.com@z.com"] {
            assert!(!is_valid_email(bad), "{bad}");
        }
    }

    #[test]
    fn test_existing_issue_detected_for_noop() {
        let dir = tmp_dir("noop");
        assert!(load_existing_issue(&dir, "2026-10-20").is_none());
        let _ = fs::remove_dir_all(&dir);
    }
}
