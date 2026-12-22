mod emit;
mod freshness;
mod ingest;
mod llm;
mod mailer;
mod seed;
#[cfg(test)]
mod test_http;
mod translate;
mod triage;
#[cfg(test)]
mod workflow_tests;

use ahbar_shared::{
    env_nonempty, Area, ContentFilter, DailyIssue, DigestDensity, DigestFrequency, DigestMode,
    EditionType, IssueStats, SourceHealthRecord, SubscriptionPreferences, SummaryQuality, SOURCES,
};
use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use chrono_tz::Europe::Istanbul;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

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

    let site_base_url = resolve_site_base_url_with(env_nonempty);
    let in_ci = env_nonempty("GITHUB_ACTIONS").is_some() || env_nonempty("CI").is_some();
    let (hmac_secret, secret_weak) = resolve_hmac_secret(env_nonempty("AHBAR_HMAC_SECRET"));
    // Delivery is a run of its own in the workflow: the issue is committed and pushed first, so
    // no mail points at a page that is not there yet. This mode never builds anything.
    let deliver_only = args.iter().any(|a| a == "--deliver-only");
    if in_ci && !offline_mode && !deliver_only && !has_llm_key() {
        println!("::warning::Hiç LLM API anahtarı tanımlı değil; özetler çıkarımsal moda düşecek.");
    }

    println!(
        "[Ahbar Engine] {:?} issue for {} (offline={}, deliver_only={})",
        edition_type, date_str, offline_mode, deliver_only
    );

    let force_regen = !deliver_only && args.iter().any(|a| a == "--force-regenerate");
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
        None if deliver_only => {
            println!("::warning::{date_str} sayısı yok; gönderilecek bir şey bulunamadı.");
            return Ok(());
        }
        None => {
        // First of all, so that a damaged archive stops the run before anything is written.
        let archive = emit::load_archive(&root_dir.join("data")).map_err(|e| {
            println!("::error::{e}; sayı yayımlanmadı.");
            e
        })?;
        let next_issue_number = issue_number_in(&archive, &date_str);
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

        let fetched_count = raw_candidates.len();
        // Drop stale items and anything a recent issue already ran, so the same story
        // cannot sit on the front page day after day.
        if !offline_mode {
            let published = freshness::PublishedMemory::load(
                &root_dir,
                &date_str,
                freshness::REPEAT_LOOKBACK_DAYS,
            );
            let (kept, fstats) = freshness::filter_candidates(raw_candidates, now, &published);
            println!(
                "[Ahbar Engine] Freshness: kept {}, dropped {} stale, {} already published in the last {} days",
                fstats.kept,
                fstats.dropped_stale,
                fstats.dropped_repeat,
                freshness::REPEAT_LOOKBACK_DAYS
            );
            raw_candidates = kept;
        }

        let raw_candidates = issue_candidates(offline_mode, raw_candidates, &now_iso);

        let raw_items_scanned = fetched_count.max(raw_candidates.len());
        let clusters = triage::stage1_cluster_and_rank(raw_candidates);
        let clusters_formed = clusters.len();

        let services = if offline_mode {
            triage::Services::offline()
        } else {
            triage::Services::live()
        };
        let items =
            triage::stage2_evaluate_and_summarize(clusters, &date_str, next_issue_number, &services)
                .await;
        if items.is_empty() {
            // An empty issue file would mark the day as published and block every later run.
            println!("::error::Hiç kayıt toplanamadı; {} sayısı yayımlanmadı, sonraki koşu yeniden deneyecek.", date_str);
            return Err("no items collected".into());
        }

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
                llm_count: items
                    .iter()
                    .filter(|i| i.summary_quality == SummaryQuality::Llm)
                    .count(),
                tr_count: items.iter().filter(|i| i.has_turkish()).count(),
            },
            items,
        };

        emit::emit_all(&root_dir, &issue, &health_records, &site_base_url)?;
        if !offline_mode {
            report_quality(&issue.stats, has_llm_key());
        }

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
        for lang in ["en", "tr"] {
            let preview = mailer::render_digest_email_bundle(
                &issue,
                &selected_for_preview,
                &sample_mail_links(&site_base_url, &default_prefs.email, lang),
                &site_base_url,
                lang,
            );
            let file = format!("sample-email-{lang}.html");
            fs::write(root_dir.join("data").join(file), &preview.html)?;
        }
            let n = selected_for_preview.len();
            (issue, Some(n))
        }
    };

    if offline_mode {
        // An offline issue is made of invented sample records: it is never delivered to anyone.
        println!("[Ahbar Engine] Offline run: e-mail and Telegram delivery are disabled.");
        return Ok(());
    }

    let send_mail = args.iter().any(|a| a == "--send-emails");
    let send_telegram = args.iter().any(|a| a == "--send-telegram");
    if send_mail || send_telegram {
        let client = reqwest::Client::builder()
            .connect_timeout(Duration::from_secs(10))
            .timeout(DELIVERY_TIMEOUT)
            .build()?;
        let ledger_path = root_dir.join("data").join("dispatch-log.json");
        // Without the ledger nobody knows who already got today's issue: send nothing.
        let mut ledger = open_ledger(&ledger_path, &hmac_secret).map_err(|e| {
            println!("::error::{e}; çift gönderim olmasın diye hiçbir şey gönderilmedi.");
            e
        })?;
        let mut delivery = Delivery {
            client: &client,
            issue: &issue,
            site_base_url: &site_base_url,
            ledger_path: &ledger_path,
            ledger: &mut ledger,
        };
        if send_telegram {
            if let Some((token, chat_id)) = resolve_telegram_credentials_with(env_nonempty) {
                delivery.telegram(mailer::TELEGRAM_API, &token, &chat_id).await?;
            }
        }
        if send_mail {
            if should_skip_send(in_ci, secret_weak) {
                println!("::error::AHBAR_HMAC_SECRET tanımsız; e-posta gönderimi atlandı (abonelikten çıkma bağlantıları sahtelenebilirdi)");
            } else {
                let force = args.iter().any(|a| a == "--force-send-emails" || a == "--force-resend");
                delivery.mail(&root_dir, &hmac_secret, force).await?;
            }
        }
        delivery.record([PASS_DONE.to_string()])?;
    }

    println!(
        "[Ahbar Engine] Issue #{} ({}) -> {} qualified items ({} Top Picks, {} in 10x3 email)",
        issue.issue_number,
        issue.date,
        issue.stats.qualified_items,
        issue.stats.top_picks_count,
        preview_count.unwrap_or(0)
    );

    Ok(())
}

/// Longest wait for one delivery request. Without a limit a hanging connection held the job, and
/// with it the queue of later runs, for hours.
const DELIVERY_TIMEOUT: Duration = Duration::from_secs(30);

/// Ledger entry of a day: the Telegram digest went out.
const TELEGRAM_SENT: &str = "tg:sent";
/// Ledger entry of a day: one delivery pass ran to its end. The workflow gate looks for the day in
/// the ledger, so that an issue whose delivery never ran is still delivered after 12:00.
const PASS_DONE: &str = "run:done";

/// One delivery pass over an issue that is already published.
struct Delivery<'a> {
    client: &'a reqwest::Client,
    issue: &'a DailyIssue,
    site_base_url: &'a str,
    ledger_path: &'a Path,
    ledger: &'a mut Ledger,
}

impl Delivery<'_> {
    fn has(&self, entry: &str) -> bool {
        self.ledger.get(&self.issue.date).is_some_and(|day| day.contains(entry))
    }

    /// Writes entries of the day to disk at once, so a crash later in the pass never causes a
    /// second delivery. If that fails the pass must stop.
    fn record(&mut self, entries: impl IntoIterator<Item = String>) -> Result<(), String> {
        self.ledger.entry(self.issue.date.clone()).or_default().extend(entries);
        save_dispatch_ledger(self.ledger_path, self.ledger).map_err(|e| {
            println!("::error::Gönderim defteri yazılamadı ({e}); gönderim durduruldu.");
            e
        })
    }

    /// Sends the digest once a day; a failed attempt is repeated by the next pass.
    async fn telegram(&mut self, api: &str, token: &str, chat_id: &str) -> Result<(), String> {
        if self.has(TELEGRAM_SENT) {
            println!("[Ahbar Engine] Telegram digest for {} was already sent.", self.issue.date);
            return Ok(());
        }
        let sent = mailer::dispatch_telegram_digest(
            self.client,
            api,
            self.issue,
            token,
            chat_id,
            self.site_base_url,
        )
        .await;
        match sent {
            Ok(_) => {
                println!("[Ahbar Engine] Telegram digest sent.");
                self.record([TELEGRAM_SENT.to_string()])
            }
            Err(e) => {
                println!("::warning::Telegram gönderimi başarısız: {}", e.replace(char::is_control, " "));
                Ok(())
            }
        }
    }

    /// Mails every subscriber the ledger does not list for this day yet.
    async fn mail(&mut self, root_dir: &Path, hmac_secret: &str, force_resend: bool) -> Result<(), String> {
        let default_lang = env_nonempty("AHBAR_EMAIL_LANG").unwrap_or_else(|| "tr".to_string());
        let subscribers = collect_active_subscribers(self.client, root_dir, &default_lang).await;
        if subscribers.is_empty() {
            if env_nonempty("AHBAR_TO_EMAIL").is_none() {
                println!("::warning::Abone kaynağı yok — AHBAR_TO_EMAIL secret'ı tanımlayın");
            }
            println!("[Ahbar Engine] Notice: --send-emails specified but no active subscribers found (check AHBAR_SUBSCRIBERS_URL, RESEND_AUDIENCE_ID, AHBAR_SHEET_CSV_URL, or AHBAR_TO_EMAIL)");
            return Ok(());
        }
        let issue = self.issue;
        let fp = ledger_fingerprint(hmac_secret);
        if !force_resend && fingerprint_conflict(self.ledger, &issue.date, &fp) {
            println!("::warning::Defter anahtarı değişmiş (parmak izi uyuşmuyor); {} günü için kimlere gönderildiği bilinmiyor, çift gönderimi önlemek için bugünkü gönderim atlandı.", issue.date);
            return Ok(());
        }
        let api_base = env_nonempty("AHBAR_API_URL");
        let sender_mailbox = mailer::sender_mailbox_with(env_nonempty);
        if api_base.is_none() && sender_mailbox.is_none() {
            println!("::warning::E-postalara abonelikten çıkma yolu konamıyor: AHBAR_API_URL ya da AHBAR_FROM_EMAIL tanımlayın.");
        }

        println!(
            "[Ahbar Engine] Starting automated daily dispatch to {} unique subscriber(s)...",
            subscribers.len()
        );
        let mut dispatched_count = 0;
        for sub in &subscribers {
            let norm_email = normalize_email(&sub.email);
            let key = ledger_key(hmac_secret, &norm_email);
            let tag = key[LEDGER_PREFIX.len()..LEDGER_PREFIX.len() + 8].to_string();
            if !force_resend && self.has(&key) {
                println!(
                    "[Ahbar Engine] Skipping subscriber {}: already received today's issue ({}). Use --force-resend to override.",
                    tag, issue.date
                );
                continue;
            }

            let selected = mailer::select_items_for_subscriber(issue, sub);
            if selected.is_empty() {
                continue;
            }
            let unsubscribe = mailer::Unsubscribe::new(
                api_base.as_deref(),
                sender_mailbox.as_deref(),
                &norm_email,
                hmac_secret,
                &sub.lang,
            );
            let links =
                mailer::MailLinks::new(self.site_base_url, &norm_email, hmac_secret, unsubscribe);
            let bundle = mailer::render_digest_email_bundle(
                issue,
                &selected,
                &links,
                self.site_base_url,
                &sub.lang,
            );
            let subject = if sub.lang == "tr" {
                format!("Ahbar Sayı #{} — {}", issue.issue_number, issue.date)
            } else {
                format!("Ahbar Issue #{} — {}", issue.issue_number, issue.date)
            };

            match mailer::dispatch_email_multipart(
                self.client,
                &norm_email,
                &subject,
                &bundle.text,
                &bundle.html,
                &links.unsubscribe,
            )
            .await
            {
                Ok(provider) => {
                    println!(
                        "[Ahbar Engine] Successfully delivered issue to subscriber {} via {}",
                        tag, provider
                    );
                    self.record([key, fp.clone()])?;
                    dispatched_count += 1;
                }
                Err(e) => println!(
                    "::warning::Delivery failed for subscriber {}: {}",
                    tag,
                    e.replace(&norm_email, "<redacted>").replace(char::is_control, " ")
                ),
            }
        }
        println!("[Ahbar Engine] Dispatch complete: {} new delivery(ies).", dispatched_count);
        Ok(())
    }
}

/// Reports an issue that went out far below its usual quality. The issue is still published; the
/// workflow marks the run as failed at its very end when `degraded` is set.
fn report_quality(stats: &IssueStats, llm_expected: bool) {
    let extractive = stats.qualified_items - stats.llm_count.min(stats.qualified_items);
    if llm_expected && extractive > 0 {
        println!("::warning::LLM özeti eksik: {}/{} madde çıkarımsal (extractive) kaldı.", extractive, stats.qualified_items);
    }
    let Some(problem) = quality_problem(stats, llm_expected) else {
        return;
    };
    println!("::warning::{problem}");
    if let Some(path) = env_nonempty("GITHUB_OUTPUT") {
        let line = format!("degraded={problem}\n");
        let written = fs::OpenOptions::new()
            .append(true)
            .open(path)
            .and_then(|mut f| std::io::Write::write_all(&mut f, line.as_bytes()));
        if let Err(e) = written {
            println!("::warning::Kalite durumu iş akışına yazılamadı: {e}");
        }
    }
}

/// One line saying what is wrong when fewer than half of the records have what they should.
fn quality_problem(stats: &IssueStats, llm_expected: bool) -> Option<String> {
    let total = stats.qualified_items;
    let mut lacking = Vec::new();
    if llm_expected && stats.llm_count * 2 < total {
        lacking.push(format!("{}/{total} kayıtta yapay zekâ özeti", stats.llm_count));
    }
    if stats.tr_count * 2 < total {
        lacking.push(format!("{}/{total} kayıtta Türkçe metin", stats.tr_count));
    }
    (!lacking.is_empty())
        .then(|| format!("Sayı düşük kaliteyle çıktı: yalnız {} var.", lacking.join(", ")))
}

/// Footer links of the published sample mails. Those files are public, so they carry neither the
/// real sender address nor a token made with the real secret.
fn sample_mail_links(site_base_url: &str, email: &str, lang: &str) -> mailer::MailLinks {
    let unsubscribe =
        mailer::Unsubscribe::new(None, Some("sender@example.org"), email, "sample", lang);
    mailer::MailLinks::new(site_base_url, email, "sample", unsubscribe)
}

/// The records an issue is built from: the invented samples offline, only collected ones live.
/// A live area with little news is reported and stays short; it is never padded.
fn issue_candidates(
    offline: bool,
    collected: Vec<ingest::RawCandidate>,
    now_iso: &str,
) -> Vec<ingest::RawCandidate> {
    if offline {
        return seed::baseline_candidates(now_iso);
    }
    for area in thin_areas(&collected) {
        println!("::warning::{} alanında bugün taze kayıt az; bu alan eksik kayıtla çıkıyor.", area.slug());
    }
    collected
}

/// Fewest fresh records an area should have before its thinness is worth a warning.
const MIN_FRESH_PER_AREA: usize = 3;

/// Areas with fewer than `MIN_FRESH_PER_AREA` collected records, in page order.
fn thin_areas(candidates: &[ingest::RawCandidate]) -> Vec<Area> {
    let mut counts: HashMap<Area, usize> = HashMap::new();
    for c in candidates {
        *counts.entry(c.area).or_insert(0) += 1;
    }
    Area::ALL
        .into_iter()
        .filter(|a| counts.get(a).copied().unwrap_or(0) < MIN_FRESH_PER_AREA)
        .collect()
}

#[inline]
fn normalize_email(raw: &str) -> String {
    raw.trim().to_lowercase()
}

fn istanbul_date(now: DateTime<Utc>) -> NaiveDate {
    now.with_timezone(&Istanbul).date_naive()
}

/// Resolves the canonical site URL, preferring `AHBAR_SITE_URL` over legacy `AHBAR_BASE_URL`.
fn resolve_site_base_url_with<F>(lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    lookup("AHBAR_SITE_URL")
        .or_else(|| lookup("AHBAR_BASE_URL"))
        .unwrap_or_else(|| "https://latifkedi.github.io/ahbar".to_string())
}

fn resolve_telegram_credentials_with<F>(lookup: F) -> Option<(String, String)>
where
    F: Fn(&str) -> Option<String>,
{
    lookup("TELEGRAM_BOT_TOKEN").zip(lookup("TELEGRAM_CHAT_ID"))
}

fn resolve_resend_audience_with<F>(lookup: F) -> Option<(String, String)>
where
    F: Fn(&str) -> Option<String>,
{
    lookup("RESEND_API_KEY").zip(lookup("RESEND_AUDIENCE_ID"))
}

/// Returns (secret, is_weak). A missing/blank/dev-default secret is weak: callers warn, never abort.
fn resolve_hmac_secret(raw: Option<String>) -> (String, bool) {
    let secret = raw.map(|s| s.trim().to_string()).unwrap_or_default();
    let weak = secret.is_empty() || secret == DEV_HMAC_SECRET;
    (if secret.is_empty() { DEV_HMAC_SECRET.to_string() } else { secret }, weak)
}

/// In CI a weak/default HMAC secret would make unsubscribe links forgeable: never send mail then.
fn should_skip_send(in_ci: bool, secret_weak: bool) -> bool {
    in_ci && secret_weak
}

fn has_llm_key() -> bool {
    [
        "FREELLMAPI_KEY", "OPENAI_API_KEY", "GEMINI_API_KEY", "GROQ_API_KEY", "CEREBRAS_API_KEY",
        "OPENROUTER_API_KEY", "MISTRAL_API_KEY",
    ]
    .iter()
    .any(|k| env_nonempty(k).is_some())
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

/// Reads the ledger; only a file that does not exist yet counts as empty.
fn load_dispatch_ledger(path: &Path) -> Result<Ledger, String> {
    let raw = match fs::read_to_string(path) {
        Ok(raw) => raw,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(Ledger::new()),
        Err(e) => return Err(format!("Gönderim defteri okunamadı: {e}")),
    };
    serde_json::from_str(&raw).map_err(|e| format!("Gönderim defteri bozuk: {e}"))
}

/// Atomic write: temp file in the same directory, then rename over the ledger.
fn save_dispatch_ledger(path: &Path, ledger: &Ledger) -> Result<(), String> {
    let json = serde_json::to_string_pretty(ledger).map_err(|e| e.to_string())?;
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, json).and_then(|()| fs::rename(&tmp, path)).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        e.to_string()
    })
}

/// Loads the ledger and rewrites any legacy plain address in it before anything else happens,
/// whether or not there is anyone to deliver to.
fn open_ledger(path: &Path, hmac_secret: &str) -> Result<Ledger, String> {
    let mut ledger = load_dispatch_ledger(path)?;
    if migrate_ledger(&mut ledger, hmac_secret) {
        save_dispatch_ledger(path, &ledger)?;
    }
    Ok(ledger)
}

fn is_valid_email(e: &str) -> bool {
    if e.chars().any(|c| "<>(),;:\\\"[]".contains(c)) {
        return false;
    }
    ahbar_shared::is_valid_email(e)
}

fn parse_subscribers_from_worker_json(
    json: &serde_json::Value,
    default_lang: &str,
    seen_emails: &mut HashSet<String>,
    subscribers: &mut Vec<SubscriptionPreferences>,
) {
    if let Some(list) = json.get("subscribers").and_then(|v| v.as_array()) {
        for item in list {
            if let Some(email) = item.get("email").and_then(|v| v.as_str()) {
                let norm = normalize_email(email);
                if !norm.is_empty() && seen_emails.insert(norm.clone()) {
                    let lang = item
                        .get("lang")
                        .and_then(|v| v.as_str())
                        .map(|s| s.trim().to_ascii_lowercase())
                        .filter(|s| s == "tr" || s == "en")
                        .unwrap_or_else(|| default_lang.to_string());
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
    if let Some(sheet_url) = env_nonempty("AHBAR_SHEET_CSV_URL") {
        if let Ok(resp) = client.get(&sheet_url).send().await {
            if resp.status().is_success() {
                if let Ok(csv_text) = resp.text().await {
                    parse_subscribers_from_csv(&csv_text, default_lang, &mut seen_emails, &mut subscribers);
                }
            }
        }
    }

    // 3. From Cloudflare Worker API (AHBAR_SUBSCRIBERS_URL)
    if let Some(worker_url) = env_nonempty("AHBAR_SUBSCRIBERS_URL") {
        let secret = env_nonempty("AHBAR_HMAC_SECRET").unwrap_or_else(|| DEV_HMAC_SECRET.to_string());
        if let Ok(resp) = client.get(&worker_url).bearer_auth(&secret).send().await {
            if resp.status().is_success() {
                if let Ok(json) = resp.json::<serde_json::Value>().await {
                    parse_subscribers_from_worker_json(&json, default_lang, &mut seen_emails, &mut subscribers);
                }
            }
        }
    }

    // 4. From Resend Audience API (if RESEND_AUDIENCE_ID and RESEND_API_KEY are configured)
    if let Some((resend_key, aud_id)) = resolve_resend_audience_with(env_nonempty) {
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

    // 5. From Brevo Contacts API (if BREVO_API_KEY is configured)
    if let Some(brevo_key) = env_nonempty("BREVO_API_KEY") {
        let url = if let Some(list_id) = env_nonempty("BREVO_LIST_ID") {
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

    // 6. From AHBAR_TO_EMAIL environment fallback
    if let Some(direct_emails) = env_nonempty("AHBAR_TO_EMAIL") {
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

/// Number of the issue of `date_str`: its old number when it is rebuilt, else the next one.
fn issue_number_in(archive: &[ahbar_shared::ArchiveEntry], date_str: &str) -> u32 {
    match archive.iter().find(|e| e.date == date_str) {
        Some(existing) => existing.issue_number,
        None => archive.iter().map(|e| e.issue_number).max().unwrap_or(0) + 1,
    }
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

    /// 19.10 and 20.10.2026: each live issue carried 26 invented sample papers as if they were real.
    #[test]
    fn live_issue_is_never_padded_with_sample_records() {
        let now = "2026-12-22T05:00:00Z";
        assert!(issue_candidates(false, Vec::new(), now).is_empty());

        let mut real = seed::baseline_candidates(now).remove(0);
        real.title = "A collected record".into();
        let live = issue_candidates(false, vec![real], now);
        assert_eq!(live.len(), 1, "one real record stays one record");
        assert_eq!(live[0].title, "A collected record");
        assert_eq!(thin_areas(&live), Area::ALL.to_vec());

        assert_eq!(issue_candidates(true, Vec::new(), now).len(), 30);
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
        let mut ledger = load_dispatch_ledger(&path).unwrap();
        let key = ledger_key("s3cret", "Reader@Example.org ");
        assert_eq!(key, ledger_key("s3cret", "reader@example.org"));
        assert_ne!(key, ledger_key("other", "reader@example.org"));
        ledger.entry("2026-10-20".into()).or_default().insert(key.clone());
        save_dispatch_ledger(&path, &ledger).unwrap();
        assert!(!path.with_extension("json.tmp").exists());
        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains('@'));
        assert!(load_dispatch_ledger(&path).unwrap()["2026-10-20"].contains(&key));
        fs::write(&path, "{\"2026-10-20\": [").unwrap();
        assert!(load_dispatch_ledger(&path).is_err(), "a damaged ledger is not an empty one");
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

    /// Values computed with Python's hmac module. If a library upgrade ever changed them, nobody
    /// would be found in the ledger any more and everybody would get the issue twice.
    #[test]
    fn ledger_digests_never_change() {
        assert_eq!(
            ledger_key("fixed-test-secret", " Reader@Example.org"),
            "h1:03e15645411333e73e19a7377da849146e7196cc6048e9855ac6fdd18b923b63"
        );
        assert_eq!(ledger_fingerprint("fixed-test-secret"), "fp:a9869e2d");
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
    fn quality_is_reported_when_most_records_lack_a_summary_or_turkish() {
        let stats = |llm_count, tr_count| IssueStats {
            qualified_items: 90,
            llm_count,
            tr_count,
            ..Default::default()
        };
        assert_eq!(quality_problem(&stats(45, 45), true), None);
        let both = quality_problem(&stats(0, 0), true).unwrap();
        assert!(both.contains("0/90 kayıtta yapay zekâ özeti, 0/90 kayıtta Türkçe"), "{both}");
        assert!(!both.contains('\n'), "it becomes one line of GITHUB_OUTPUT");
        assert!(quality_problem(&stats(44, 90), true).is_some());
        assert_eq!(quality_problem(&stats(0, 90), false), None, "no key, no expectation");
        assert_eq!(quality_problem(&IssueStats::default(), true), None);
    }

    /// Telegram used to be tried only by the run that built the issue: a failure was final.
    #[tokio::test]
    async fn telegram_goes_out_once_and_is_repeated_after_a_failure() {
        let dir = tmp_dir("telegram");
        let path = dir.join("dispatch-log.json");
        let _ = fs::remove_file(&path);
        let server = test_http::MockServer::start(vec![
            ("500 Internal Server Error", "{\"ok\":false}".to_string()),
            ("200 OK", "{\"ok\":true}".to_string()),
        ])
        .await;
        let issue: DailyIssue = serde_json::from_value(serde_json::json!({
            "issue_number": 7, "date": "2026-12-22", "edition_type": "daily",
            "generated_at": "2026-12-22T05:00:00Z", "stats": IssueStats::default(), "items": []
        }))
        .unwrap();
        let client = reqwest::Client::new();
        for (pass, hits, sent) in [(1, 1, false), (2, 2, true), (3, 2, true)] {
            // Every pass reads the ledger from disk, as a new run does.
            let mut ledger = open_ledger(&path, "k").unwrap();
            let mut delivery = Delivery {
                client: &client,
                issue: &issue,
                site_base_url: "https://example.org",
                ledger_path: &path,
                ledger: &mut ledger,
            };
            delivery.telegram(&server.url, "1:t", "42").await.unwrap();
            assert_eq!(server.hits(), hits, "pass {pass}");
            assert_eq!(delivery.has(TELEGRAM_SENT), sent, "pass {pass}");
        }
        let _ = fs::remove_dir_all(&dir);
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
    fn test_skip_send_only_in_ci_with_weak_secret() {
        assert!(should_skip_send(true, true));
        assert!(!should_skip_send(true, false));
        assert!(!should_skip_send(false, true));
        assert!(!should_skip_send(false, false));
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

    #[test]
    fn test_prepare_dispatch_migrates_plaintext_ledger_even_with_zero_subscribers() {
        let dir = tmp_dir("migrate-zero-subs");
        let path = dir.join("dispatch-log.json");
        fs::write(&path, r#"{"2026-10-20":["legacy@example.org"]}"#).unwrap();

        open_ledger(&path, "test-secret-1234").unwrap();

        let raw = fs::read_to_string(&path).unwrap();
        assert!(!raw.contains('@'), "plaintext address must not remain on disk");
        let parsed: Ledger = serde_json::from_str(&raw).unwrap();
        assert!(
            parsed["2026-10-20"].contains(&ledger_key("test-secret-1234", "legacy@example.org"))
        );
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn test_committed_dispatch_log_has_no_plaintext_emails() {
        let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../..")
            .join("data")
            .join("dispatch-log.json");
        let raw = fs::read_to_string(&path).expect("read data/dispatch-log.json");
        assert!(
            !raw.contains('@'),
            "committed data/dispatch-log.json must never contain plaintext emails"
        );
        let _parsed: Ledger = serde_json::from_str(&raw).expect("valid ledger JSON");
    }

    #[test]
    fn test_site_url_unification_and_blank_env_guards() {
        let both = |k: &str| match k {
            "AHBAR_SITE_URL" => Some("https://site.example".to_string()),
            "AHBAR_BASE_URL" => Some("https://base.example".to_string()),
            _ => None,
        };
        assert_eq!(resolve_site_base_url_with(both), "https://site.example");

        let base_only = |k: &str| match k {
            "AHBAR_BASE_URL" => Some("https://base.example".to_string()),
            _ => None,
        };
        assert_eq!(resolve_site_base_url_with(base_only), "https://base.example");

        let none = |_: &str| None;
        assert_eq!(
            resolve_site_base_url_with(none),
            "https://latifkedi.github.io/ahbar"
        );

        // Blank/missing Telegram or Resend audience values yield None
        let partial_tg = |k: &str| match k {
            "TELEGRAM_CHAT_ID" => Some("12345".to_string()),
            _ => None,
        };
        assert_eq!(resolve_telegram_credentials_with(partial_tg), None);

        let partial_resend = |k: &str| match k {
            "RESEND_API_KEY" => Some("re_test".to_string()),
            _ => None,
        };
        assert_eq!(resolve_resend_audience_with(partial_resend), None);
    }

    #[test]
    fn test_parse_subscribers_from_worker_json_reads_lang() {
        let payload = serde_json::json!({
            "ok": true,
            "subscribers": [
                { "email": "Alice@Example.org", "lang": "en", "verified": 1 },
                { "email": "bob@example.org", "lang": "TR", "verified": 1 },
                { "email": "carol@example.org", "verified": 1 },
                { "email": "dave@example.org", "lang": "de", "verified": 1 }
            ]
        });
        let mut seen = HashSet::new();
        let mut subs = Vec::new();
        parse_subscribers_from_worker_json(&payload, "tr", &mut seen, &mut subs);

        let got: Vec<_> = subs
            .iter()
            .map(|s| (s.email.as_str(), s.lang.as_str()))
            .collect();
        assert_eq!(
            got,
            vec![
                ("alice@example.org", "en"),
                ("bob@example.org", "tr"),
                ("carol@example.org", "tr"),
                ("dave@example.org", "tr"),
            ]
        );
    }

    #[test]
    fn test_workflow_push_strategy_and_rebase_conflict_prefers_generated_artifacts() {
        let repo_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let wf = fs::read_to_string(repo_root.join(".github/workflows/daily-issue.yml"))
            .expect("read daily-issue.yml");
        assert!(wf.contains("for ATTEMPT in 1 2 3;"));
        assert!(wf.contains("git rebase -X theirs"));
        assert!(wf.contains("data/*|feed.xml|feed/*|k/*|index.html|sw.js"));
        assert!(wf.contains("exit 1"));

        // Exercise the real `git rebase -X theirs` strategy against a conflicting upstream commit.
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!(
            "ahbar-rebase-test-{}-{nanos}",
            std::process::id()
        ));
        let origin = base.join("origin.git");
        let upstream = base.join("upstream");
        let bot = base.join("bot");
        fs::create_dir_all(&base).unwrap();

        let git = |cwd: &Path, args: &[&str]| {
            let out = std::process::Command::new("git")
                .current_dir(cwd)
                .args(args)
                .output()
                .expect("spawn git");
            assert!(
                out.status.success(),
                "git {:?} failed: {}",
                args,
                String::from_utf8_lossy(&out.stderr)
            );
        };

        git(&base, &["init", "--bare", origin.to_str().unwrap()]);
        git(&base, &["clone", origin.to_str().unwrap(), upstream.to_str().unwrap()]);
        git(&upstream, &["checkout", "-B", "main"]);
        git(&upstream, &["config", "user.name", "test"]);
        git(&upstream, &["config", "user.email", "test@example.org"]);
        fs::create_dir_all(upstream.join("data")).unwrap();
        fs::write(upstream.join("data/dispatch-log.json"), "{}\n").unwrap();
        fs::write(upstream.join("index.html"), "v0\n").unwrap();
        fs::write(upstream.join("app.js"), "code-v0\n").unwrap();
        git(&upstream, &["add", "."]);
        git(&upstream, &["commit", "-m", "init"]);
        git(&upstream, &["push", "-u", "origin", "main"]);

        // Bot checks out main before upstream advances
        git(&base, &["clone", "-b", "main", origin.to_str().unwrap(), bot.to_str().unwrap()]);
        git(&bot, &["config", "user.name", "ahbar-bot"]);
        git(&bot, &["config", "user.email", "actions@github.com"]);

        // Upstream pushes a concurrent commit touching app.js AND colliding index.html + dispatch-log.json
        fs::write(upstream.join("app.js"), "code-v1-from-upstream\n").unwrap();
        fs::write(upstream.join("index.html"), "v-upstream\n").unwrap();
        fs::write(upstream.join("data/dispatch-log.json"), "{\"old\":[]}\n").unwrap();
        git(&upstream, &["add", "."]);
        git(&upstream, &["commit", "-m", "upstream change"]);
        git(&upstream, &["push", "origin", "main"]);

        // Bot commits freshly generated dispatch artifacts
        fs::write(bot.join("index.html"), "v-bot-generated\n").unwrap();
        fs::write(bot.join("data/dispatch-log.json"), "{\"2026-11-29\":[\"h1:abc\"]}\n").unwrap();
        git(&bot, &["add", "index.html", "data/dispatch-log.json"]);
        git(&bot, &["commit", "-m", "chore(issue): publish daily dispatch"]);

        // Bot runs the workflow's fetch + rebase -X theirs + push
        git(&bot, &["fetch", "origin", "main"]);
        git(&bot, &["rebase", "-X", "theirs", "origin/main"]);
        git(&bot, &["push", "origin", "HEAD:main"]);

        assert_eq!(
            fs::read_to_string(bot.join("app.js")).unwrap().trim(),
            "code-v1-from-upstream",
            "upstream code changes must be preserved"
        );
        assert_eq!(
            fs::read_to_string(bot.join("index.html")).unwrap().trim(),
            "v-bot-generated",
            "bot generated index.html must win over colliding upstream hunk"
        );
        assert_eq!(
            fs::read_to_string(bot.join("data/dispatch-log.json"))
                .unwrap()
                .trim(),
            "{\"2026-11-29\":[\"h1:abc\"]}",
            "bot dispatch-log.json must win over colliding upstream hunk"
        );

        let _ = fs::remove_dir_all(&base);
    }
}
