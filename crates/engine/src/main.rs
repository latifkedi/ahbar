mod emit;
mod freshness;
mod ingest;
mod llm;
mod mailer;
mod seed;
mod subscribers;
#[cfg(test)]
mod test_http;
mod translate;
mod triage;

use ahbar_shared::{
    env_nonempty, Area, ContentFilter, DailyIssue, DigestDensity, DigestFrequency, DigestMode,
    EditionType, IssueStats, NewsItem, SourceHealthRecord, SubscriptionPreferences, SummaryQuality, SOURCES,
};
use chrono::{DateTime, Datelike, NaiveDate, Utc, Weekday};
use chrono_tz::Europe::Istanbul;
use hmac::{Hmac, KeyInit, Mac};
use sha2::Sha256;
use std::collections::{BTreeMap, BTreeSet, HashMap};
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

    // Offline records are invented: written over a real publication they could be committed and
    // served as real news.
    if offline_mode && holds_live_data(&root_dir) {
        println!("::error::--offline uydurma örnek kayıt üretir; canlı veri içeren bir kökte çalışmaz.");
        return Err("offline run refused: the root holds live data".into());
    }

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

    // Used by the workflow when somebody pushed while the issue was being built.
    if args.iter().any(|a| a == "--refresh-pages") {
        let issue = load_existing_issue(&root_dir, &date_str)
            .ok_or_else(|| format!("{date_str} sayısı yok; sayfalar yenilenemedi"))?;
        emit::emit_pages(&root_dir, &issue)?;
        return Ok(());
    }

    // Used by the workflow once a day, after the free quota of the model has been renewed.
    if args.iter().any(|a| a == "--complete-summaries") {
        complete_summaries(&root_dir, &date_str, &site_base_url).await?;
        return Ok(());
    }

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
                llm_count: llm_count(&items),
                tr_count: tr_count(&items),
            },
            items,
        };

        emit::emit_all(&root_dir, &issue, &health_records, &site_base_url)?;
        if !offline_mode {
            // Not flagged yet: the completion pass later in the day usually mends it.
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
            apis: &mailer::Apis::default(),
            lookup: &env_nonempty,
            issue: &issue,
            site_base_url: &site_base_url,
            ledger_path: &ledger_path,
            ledger: &mut ledger,
        };
        let mut complete = true;
        if send_telegram {
            if let Some((token, chat_id)) = resolve_telegram_credentials_with(env_nonempty) {
                complete &= delivery.telegram(&token, &chat_id).await?;
            }
        }
        // A setting that makes mailing impossible ends in a red run, or nobody would find out.
        let mut blocked = None;
        if send_mail {
            match mailer::mail_provider(&env_nonempty) {
                Ok(None) if subscribers::is_configured(&env_nonempty) => {
                    blocked = Some("Alıcı tanımlı ama e-posta sağlayıcısı tanımlı değil (RESEND_API_KEY, BREVO_API_KEY ya da SMTP_USER + SMTP_PASS)".to_string());
                }
                Ok(None) => println!("[Ahbar Engine] Mailing is not set up."),
                Ok(Some(_)) if should_skip_send(in_ci, secret_weak) => {
                    blocked = Some("AHBAR_HMAC_SECRET tanımsız; e-posta gönderimi atlandı (abonelikten çıkma bağlantıları sahtelenebilirdi)".to_string());
                }
                Ok(Some(provider)) => {
                    let force = args.iter().any(|a| a == "--force-send-emails" || a == "--force-resend");
                    complete &= delivery.mail(provider, &root_dir, &hmac_secret, force).await?;
                }
                Err(e) => blocked = Some(e),
            }
            if let Some(why) = &blocked {
                println!("::error::{why}");
            }
            // Without the mails (a manual run can leave them out) the day is not dealt with.
            if send_telegram {
                delivery.finish(complete && blocked.is_none())?;
            }
        }
        if let Some(why) = blocked {
            return Err(why.into());
        }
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
/// Ledger entry of a day, followed by the date: everybody who should get the issue has got it. The
/// workflow gate looks for it; without it runs after 12:00 keep trying to deliver.
const DELIVERED: &str = "done:";
/// Ledger entry of a day, followed by a number: passes that ended with something undelivered.
const TRIED: &str = "try:";
/// Ledger entry of a day, followed by the date: the completion pass has had its turn. The workflow
/// gate looks for it.
const COMPLETED: &str = "fill:";
/// After this many such passes the day counts as delivered. An address that is always refused must
/// not keep the workflow busy until midnight every day.
const MAX_PASSES: usize = 12;

/// One delivery pass over an issue that is already published.
struct Delivery<'a> {
    client: &'a reqwest::Client,
    apis: &'a mailer::Apis,
    lookup: mailer::Lookup<'a>,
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

    /// Closes a pass over all channels: notes that the day is delivered, or counts the attempt and
    /// fails, so that the run turns red. The ledger is pushed and the next run tries again anyway.
    fn finish(&mut self, complete: bool) -> Result<(), String> {
        let done = format!("{DELIVERED}{}", self.issue.date);
        if self.has(&done) {
            return Ok(());
        }
        if complete {
            return self.record([done]);
        }
        let day = self.ledger.entry(self.issue.date.clone()).or_default();
        let tried = day.iter().find_map(|e| e.strip_prefix(TRIED)?.parse().ok()).unwrap_or(0) + 1;
        day.retain(|e| !e.starts_with(TRIED));
        if tried < MAX_PASSES {
            self.record([format!("{TRIED}{tried}")])?;
            println!("::error::Gönderim eksik kaldı ({tried}. deneme); sonraki koşu yeniden deneyecek.");
        } else {
            self.record([format!("{TRIED}{tried}"), done])?;
            println!("::error::Gönderim {tried} denemede tamamlanamadı; bu gün için artık denenmeyecek.");
        }
        Err("delivery incomplete".into())
    }

    /// Sends the digest once a day; a failed attempt is repeated by the next pass. True once sent.
    async fn telegram(&mut self, token: &str, chat_id: &str) -> Result<bool, String> {
        if self.has(TELEGRAM_SENT) {
            println!("[Ahbar Engine] Telegram digest for {} was already sent.", self.issue.date);
            return Ok(true);
        }
        let sent = mailer::dispatch_telegram_digest(
            self.client,
            &self.apis.telegram,
            self.issue,
            token,
            chat_id,
            self.site_base_url,
        )
        .await;
        match sent {
            Ok(_) => {
                println!("[Ahbar Engine] Telegram digest sent.");
                self.record([TELEGRAM_SENT.to_string()])?;
                Ok(true)
            }
            Err(e) => {
                println!("::warning::Telegram gönderimi başarısız: {}", e.replace(char::is_control, " "));
                Ok(false)
            }
        }
    }

    /// Mails every subscriber the ledger does not list for this day yet. False when somebody may
    /// still be without the issue: a subscriber list could not be read, or a mail did not go out.
    async fn mail(
        &mut self,
        provider: mailer::MailProvider,
        root_dir: &Path,
        hmac_secret: &str,
        force_resend: bool,
    ) -> Result<bool, String> {
        let lookup = self.lookup;
        let default_lang = lookup("AHBAR_EMAIL_LANG").unwrap_or_else(|| "tr".to_string());
        let subscribers::SubscriberList { subscribers, failed, has_list, .. } = subscribers::collect(
            self.client,
            root_dir,
            &default_lang,
            lookup,
            &self.apis.resend,
            &self.apis.brevo,
        )
        .await;
        let mut complete = failed.is_empty();
        if subscribers.is_empty() {
            // A subscriber list may be empty. An address that is missing or misspelt is a mistake.
            if !has_list || lookup("AHBAR_TO_EMAIL").is_some() {
                println!("::error::Hiç alıcı yok: AHBAR_TO_EMAIL ya da bir abone kaynağı tanımlı ve geçerli olmalı.");
                complete = false;
            }
            println!("[Ahbar Engine] No active subscribers.");
            return Ok(complete);
        }
        let issue = self.issue;
        let fp = ledger_fingerprint(hmac_secret);
        if !force_resend && fingerprint_conflict(self.ledger, &issue.date, &fp) {
            println!("::warning::Defter anahtarı değişmiş (parmak izi uyuşmuyor); {} günü için kimlere gönderildiği bilinmiyor, çift gönderimi önlemek için bugünkü gönderim atlandı.", issue.date);
            return Ok(false);
        }
        let api_base = lookup("AHBAR_API_URL");
        let sender_mailbox = mailer::sender_mailbox_with(lookup);
        if api_base.is_none() && sender_mailbox.is_none() {
            println!("::warning::E-postalara abonelikten çıkma yolu konamıyor: AHBAR_API_URL ya da AHBAR_FROM_EMAIL tanımlayın.");
        }

        println!(
            "[Ahbar Engine] Starting automated daily dispatch to {} unique subscriber(s)...",
            subscribers.len()
        );
        let route =
            mailer::MailRoute { client: self.client, apis: self.apis, lookup, provider };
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

            // A forced repeat is meant to arrive again, so it must not look like the first mail.
            let idempotency_key = (!force_resend).then(|| format!("{}/{key}", issue.date));
            let sent = route
                .send(&norm_email, &subject, &bundle, &links.unsubscribe, idempotency_key.as_deref())
                .await;
            match sent {
                Ok(()) => {
                    println!(
                        "[Ahbar Engine] Successfully delivered issue to subscriber {tag} via {provider:?}"
                    );
                    self.record([key, fp.clone()])?;
                    dispatched_count += 1;
                }
                Err(e) => {
                    complete = false;
                    println!(
                        "::warning::Delivery failed for subscriber {}: {}",
                        tag,
                        e.replace(&norm_email, "<redacted>").replace(char::is_control, " ")
                    );
                }
            }
        }
        println!("[Ahbar Engine] Dispatch complete: {} new delivery(ies).", dispatched_count);
        Ok(complete)
    }
}

/// Second chance for an issue that went out while the model was overloaded or its daily quota used
/// up: asks again for the summaries it lacks and publishes it anew under the same number. Nothing is
/// collected and nothing is sent. An issue that is still poor afterwards is flagged for the workflow.
async fn complete_summaries(root_dir: &Path, date: &str, site_base_url: &str) -> Result<(), String> {
    let mut issue = load_existing_issue(root_dir, date)
        .ok_or_else(|| format!("{date} sayısı yok; özetler tamamlanamadı"))?;
    let data_dir = root_dir.join("data");
    let health: Vec<SourceHealthRecord> = fs::read_to_string(data_dir.join("health.json"))
        .map_err(|e| e.to_string())
        .and_then(|raw| serde_json::from_str(&raw).map_err(|e| e.to_string()))
        .map_err(|e| format!("Kaynak durumu okunamadı: {e}"))?;

    // Whatever the model answers, the day gets one such pass: the next morning needs the rest of
    // the quota.
    let ledger_path = data_dir.join("dispatch-log.json");
    let mut ledger = load_dispatch_ledger(&ledger_path)?;
    ledger.entry(date.to_string()).or_default().insert(format!("{COMPLETED}{date}"));
    save_dispatch_ledger(&ledger_path, &ledger)?;

    let router = llm::FreeLlmRouter::from_env().for_completion();
    let llm_expected = router.has_providers();
    let improved = match llm::llm_client() {
        Some(client) if llm_expected => {
            triage::complete_records(&mut issue.items, &client, &router).await
        }
        _ => 0,
    };
    if improved > 0 {
        issue.stats.llm_count = llm_count(&issue.items);
        issue.stats.tr_count = tr_count(&issue.items);
        emit::emit_all(root_dir, &issue, &health, site_base_url)?;
    }
    println!(
        "[Ahbar Engine] Completion pass: {improved} record(s) improved; {}/{} with a model summary, {} in Turkish.",
        issue.stats.llm_count, issue.stats.qualified_items, issue.stats.tr_count
    );
    if let Some(problem) = report_quality(&issue.stats, llm_expected) {
        flag_degraded(&problem);
    }
    Ok(())
}

/// Reports an issue that is far below its usual quality, and returns what is wrong with it.
fn report_quality(stats: &IssueStats, llm_expected: bool) -> Option<String> {
    let extractive = stats.qualified_items - stats.llm_count.min(stats.qualified_items);
    if llm_expected && extractive > 0 {
        println!("::warning::LLM özeti eksik: {}/{} madde çıkarımsal (extractive) kaldı.", extractive, stats.qualified_items);
    }
    let problem = quality_problem(stats, llm_expected)?;
    println!("::warning::{problem}");
    Some(problem)
}

/// Hands the problem to the workflow, which marks the run as failed at its very end.
fn flag_degraded(problem: &str) {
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

fn llm_count(items: &[NewsItem]) -> usize {
    items.iter().filter(|i| i.summary_quality == SummaryQuality::Llm).count()
}

fn tr_count(items: &[NewsItem]) -> usize {
    items.iter().filter(|i| i.has_turkish()).count()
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

/// Whether `data/health.json` under `root` was written by a live run.
fn holds_live_data(root: &std::path::Path) -> bool {
    fs::read_to_string(root.join("data").join("health.json"))
        .ok()
        .and_then(|t| serde_json::from_str::<Vec<SourceHealthRecord>>(&t).ok())
        .is_some_and(|records| records.iter().any(|r| r.status != "offline_seed"))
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
    llm::FreeLlmRouter::from_env().has_providers()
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

/// Number of the issue of `date_str`: its old number when it is rebuilt, else the next one.
fn issue_number_in(archive: &[ahbar_shared::ArchiveEntry], date_str: &str) -> u32 {
    match archive.iter().find(|e| e.date == date_str) {
        Some(existing) => existing.issue_number,
        None => archive.iter().map(|e| e.issue_number).max().unwrap_or(0) + 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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

    /// One run of the workflow against `server`: Telegram if asked for, then mail to two readers.
    async fn pass(dir: &Path, server: &test_http::MockServer, telegram: bool, vars: &[(&str, &str)]) -> bool {
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut issue = load_existing_issue(&repo, "2026-12-17").unwrap();
        issue.date = "2026-12-22".into();
        issue.items.truncate(3);
        let path = dir.join("dispatch-log.json");
        let lookup = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        let url = || server.url.clone();
        // Every pass reads the ledger from disk, as a new run does.
        let mut ledger = open_ledger(&path, "k").unwrap();
        let mut delivery = Delivery {
            client: &reqwest::Client::new(),
            apis: &mailer::Apis { telegram: url(), resend: url(), brevo: url() },
            lookup: &lookup,
            issue: &issue,
            site_base_url: "https://example.org",
            ledger_path: &path,
            ledger: &mut ledger,
        };
        let mut complete = true;
        if telegram {
            complete &= delivery.telegram("1:t", "42").await.unwrap();
        }
        if let Some(provider) = mailer::mail_provider(&lookup).unwrap() {
            complete &= delivery.mail(provider, dir, "k", false).await.unwrap();
        }
        assert_eq!(delivery.finish(complete).is_ok(), complete, "an incomplete pass is a red run");
        complete
    }

    fn day_entries(dir: &Path) -> Vec<String> {
        let ledger = load_dispatch_ledger(&dir.join("dispatch-log.json")).unwrap();
        ledger["2026-12-22"].iter().cloned().collect()
    }

    /// Telegram used to be tried only by the run that built the issue: a failure was final.
    #[tokio::test]
    async fn telegram_goes_out_once_and_is_repeated_after_a_failure() {
        let dir = tmp_dir("telegram");
        let _ = fs::remove_file(dir.join("dispatch-log.json"));
        let server = test_http::MockServer::start(vec![
            ("500 Internal Server Error", "{\"ok\":false}".to_string()),
            ("200 OK", "{\"ok\":true}".to_string()),
        ])
        .await;
        for (hits, sent, entries) in [
            (1, false, vec!["try:1"]),
            (2, true, vec!["done:2026-12-22", TELEGRAM_SENT, "try:1"]),
            (2, true, vec!["done:2026-12-22", TELEGRAM_SENT, "try:1"]),
        ] {
            assert_eq!(pass(&dir, &server, true, &[]).await, sent);
            assert_eq!((server.hits(), day_entries(&dir)), (hits, entries.iter().map(|e| e.to_string()).collect()));
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// The day was marked as delivered after any pass, so a failed mail was never repeated after 12:00.
    #[tokio::test]
    async fn the_day_is_done_only_when_every_reader_has_the_mail() {
        let dir = tmp_dir("mail");
        let _ = fs::remove_file(dir.join("dispatch-log.json"));
        let ok = || ("200 OK", "{}".to_string());
        let down = || ("503 Service Unavailable", String::new());
        let server = test_http::MockServer::start(vec![
            down(),                     // pass 1: the subscriber list cannot be read
            ok(),                       //         the known reader still gets the mail
            ("200 OK", "b@example.org,tr".to_string()), // pass 2: the list is back
            down(),                     //         but the mail to its reader fails
            ("200 OK", "b@example.org,tr".to_string()), // pass 3
            ok(),
        ])
        .await;
        let list_url = server.url.clone();
        let vars = [
            ("RESEND_API_KEY", "re"),
            ("AHBAR_TO_EMAIL", "a@example.org"),
            ("AHBAR_SHEET_CSV_URL", list_url.as_str()),
        ];
        let done = "done:2026-12-22".to_string();
        assert!(!pass(&dir, &server, false, &vars).await);
        assert!(!day_entries(&dir).contains(&done));
        assert!(!pass(&dir, &server, false, &vars).await);
        assert!(!day_entries(&dir).contains(&done));
        assert!(pass(&dir, &server, false, &vars).await);
        assert!(day_entries(&dir).contains(&done));
        assert_eq!(server.hits(), 6, "the first reader got one mail only");

        // The repeated mail carries the key of the failed one, so Resend cannot send it twice.
        let key = |i: usize| {
            let head = server.request_head(i);
            head.lines().find(|l| l.to_lowercase().starts_with("idempotency-key: 2026-12-22/h1:")).unwrap().to_string()
        };
        assert_eq!(key(3), key(5));
        assert_ne!(key(1), key(3));
        assert!(!key(3).contains("example"));
        let _ = fs::remove_dir_all(&dir);
    }

    /// One channel that fails neither stops the other nor lets the day pass for delivered.
    #[tokio::test]
    async fn both_channels_must_succeed_and_none_is_repeated_for_the_other() {
        let dir = tmp_dir("both");
        let _ = fs::remove_file(dir.join("dispatch-log.json"));
        let server = test_http::MockServer::start(vec![
            ("500 Internal Server Error", "{\"ok\":false}".to_string()), // pass 1: Telegram
            ("200 OK", "{}".to_string()),                               //         mail
            ("200 OK", "{\"ok\":true}".to_string()),                    // pass 2: Telegram only
        ])
        .await;
        let vars = [("RESEND_API_KEY", "re"), ("AHBAR_TO_EMAIL", "a@example.org")];
        assert!(!pass(&dir, &server, true, &vars).await);
        assert_eq!(server.hits(), 2);
        assert!(pass(&dir, &server, true, &vars).await);
        assert_eq!(server.hits(), 3);
        let _ = fs::remove_dir_all(&dir);
    }

    /// With another key nobody can tell who has the mail already: none is sent, and that is no
    /// delivered day.
    #[tokio::test]
    async fn a_ledger_of_another_key_leaves_the_day_open() {
        let dir = tmp_dir("rekeyed");
        fs::write(dir.join("dispatch-log.json"), r#"{"2026-12-22":["fp:00000000"]}"#).unwrap();
        let server = test_http::MockServer::start(Vec::new()).await;
        let vars = [("RESEND_API_KEY", "re"), ("AHBAR_TO_EMAIL", "a@example.org")];
        assert!(!pass(&dir, &server, false, &vars).await);
        assert_eq!((server.hits(), day_entries(&dir)), (0, vec!["fp:00000000".into(), "try:1".into()]));
        let _ = fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn an_address_that_is_always_refused_ends_the_day_after_enough_passes() {
        let dir = tmp_dir("refused");
        let _ = fs::remove_file(dir.join("dispatch-log.json"));
        let refusals = vec![("422 Unprocessable Entity", String::new()); MAX_PASSES];
        let server = test_http::MockServer::start(refusals).await;
        let vars = [("RESEND_API_KEY", "re"), ("AHBAR_TO_EMAIL", "a@example.org")];
        for n in 1..=MAX_PASSES {
            assert!(!pass(&dir, &server, false, &vars).await);
            let given_up = day_entries(&dir).contains(&"done:2026-12-22".to_string());
            assert_eq!(given_up, n == MAX_PASSES, "pass {n}");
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

        // Half a Telegram configuration is none
        let partial_tg = |k: &str| match k {
            "TELEGRAM_CHAT_ID" => Some("12345".to_string()),
            _ => None,
        };
        assert_eq!(resolve_telegram_credentials_with(partial_tg), None);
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
