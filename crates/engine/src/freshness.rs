//! Freshness and repeat suppression.
//!
//! Two failure modes kept the same story on the front page for days:
//! 1. Algolia's relevance endpoint returns the *all-time* most popular Show HN posts
//!    (some from 2012-2021), and their huge point totals win the ranking every day.
//! 2. Nothing remembered what earlier issues already ran, so an evergreen item that
//!    kept appearing in a feed was re-published daily.
//!
//! This module drops candidates that are too old for a daily digest and candidates that an
//! earlier issue already ran, recognised by canonical URL or, when the same text comes back
//! under another address, by title.

use crate::ingest::RawCandidate;
use ahbar_shared::canonicalize_url;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use std::collections::{BTreeSet, HashSet};
use std::path::Path;

/// Non-paper items (news, blog posts, Show HN, releases) older than this are not news.
pub const MAX_NEWS_AGE_DAYS: i64 = 10;
/// Papers and long-form research move slower; give them a longer window.
pub const MAX_PAPER_AGE_DAYS: i64 = 30;
/// A story that ran in the previous N days is not repeated. Longer than `MAX_PAPER_AGE_DAYS`:
/// with 7 days a paper came back three times before it was too old.
pub const REPEAT_LOOKBACK_DAYS: i64 = 31;
/// Titles with fewer significant words than this are too generic to compare.
const MIN_TITLE_WORDS: usize = 4;
const TITLE_REPEAT_JACCARD: f64 = 0.8;
/// Words of recurring columns ("... Weekly Update", "Newsletter #435"): the title repeats, the
/// content does not, so only the URL counts for them.
const SERIES_WORDS: [&str; 13] = [
    "weekly", "daily", "monthly", "update", "updates", "newsletter", "podcast", "episode", "bölüm",
    "digest", "roundup", "recap", "links",
];

#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
pub struct FreshnessStats {
    pub kept: usize,
    pub dropped_stale: usize,
    pub dropped_repeat: usize,
}

/// Parses the `published_at` strings feeds give us (RFC 3339 or a bare date).
fn parse_published(raw: &str) -> Option<DateTime<Utc>> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    if let Ok(dt) = DateTime::parse_from_rfc3339(s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(dt) = DateTime::parse_from_rfc2822(s) {
        return Some(dt.with_timezone(&Utc));
    }
    if let Ok(d) = NaiveDate::parse_from_str(s.get(..10).unwrap_or(s), "%Y-%m-%d") {
        return d.and_hms_opt(0, 0, 0).map(|n| n.and_utc());
    }
    None
}

/// True when the candidate is older than the window for its kind.
/// Unparseable dates are kept (many feeds omit them; we would rather show than lose).
pub fn is_stale(cand: &RawCandidate, now: DateTime<Utc>) -> bool {
    let Some(published) = parse_published(&cand.published_at) else {
        return false;
    };
    let max_age = if cand.is_paper {
        MAX_PAPER_AGE_DAYS
    } else {
        MAX_NEWS_AGE_DAYS
    };
    now.signed_duration_since(published) > Duration::days(max_age)
}

/// Significant words and numbers of a title, or `None` when it cannot identify one story.
#[derive(Debug, Clone, PartialEq, Eq)]
struct TitleKey {
    words: HashSet<String>,
    numbers: BTreeSet<String>,
}

impl TitleKey {
    fn new(title: &str) -> Option<Self> {
        const STOPWORDS: [&str; 14] = [
            "the", "and", "for", "with", "from", "that", "this", "into", "using", "via", "how",
            "why", "what", "new",
        ];
        let lower = title.to_lowercase();
        let tokens = || lower.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty());
        if tokens().any(|w| SERIES_WORDS.contains(&w)) {
            return None;
        }
        let words: HashSet<String> = tokens()
            .filter(|w| w.chars().count() > 2 && !STOPWORDS.contains(w))
            .map(str::to_string)
            .collect();
        let numbers =
            tokens().filter(|w| w.chars().all(|c| c.is_numeric())).map(str::to_string).collect();
        (words.len() >= MIN_TITLE_WORDS).then_some(TitleKey { words, numbers })
    }

    /// Same story: nearly the same words and exactly the same numbers ("Part 1" is not "Part 2").
    fn matches(&self, other: &TitleKey) -> bool {
        let shared = self.words.intersection(&other.words).count() as f64;
        let all = self.words.union(&other.words).count() as f64;
        self.numbers == other.numbers && shared / all >= TITLE_REPEAT_JACCARD
    }
}

/// What earlier issues already ran.
#[derive(Debug, Default)]
pub struct PublishedMemory {
    /// Canonical URLs of the last `REPEAT_LOOKBACK_DAYS` days.
    recent_urls: HashSet<String>,
    recent_titles: Vec<TitleKey>,
    /// Canonical URLs of every earlier issue; undated records are checked against these, since
    /// nothing else would ever tell that they are old.
    all_urls: HashSet<String>,
}

impl PublishedMemory {
    /// Reads `data/issues/YYYY-MM-DD.json` for every day before `issue_date`. Files that cannot
    /// be read are skipped with a warning: a gap in the memory must not stop the issue.
    pub fn load(root_dir: &Path, issue_date: &str, lookback_days: i64) -> Self {
        let mut memory = PublishedMemory::default();
        let Ok(date) = NaiveDate::parse_from_str(issue_date, "%Y-%m-%d") else {
            return memory;
        };
        let Ok(dir) = std::fs::read_dir(root_dir.join("data").join("issues")) else {
            return memory;
        };
        for path in dir.flatten().map(|e| e.path()) {
            // `<date>.tr.json` and the lite files have a longer stem and do not parse as a date.
            let day = path
                .file_name()
                .and_then(|n| n.to_str())
                .and_then(|n| n.strip_suffix(".json"))
                .and_then(|n| NaiveDate::parse_from_str(n, "%Y-%m-%d").ok());
            let Some(day) = day.filter(|d| *d < date) else {
                continue;
            };
            let issue = std::fs::read_to_string(&path)
                .ok()
                .and_then(|t| serde_json::from_str::<serde_json::Value>(&t).ok());
            let Some(issue) = issue else {
                println!("::warning::{day} sayısı okunamadı; tekrar belleğine katılmadı.");
                continue;
            };
            let recent = date - day <= Duration::days(lookback_days);
            for item in issue["items"].as_array().into_iter().flatten() {
                let url = canonicalize_url(item["url"].as_str().unwrap_or_default());
                if recent {
                    let title = item["original_title"].as_str().unwrap_or_default();
                    memory.recent_titles.extend(TitleKey::new(title));
                    if !url.is_empty() {
                        memory.recent_urls.insert(url.clone());
                    }
                }
                if !url.is_empty() {
                    memory.all_urls.insert(url);
                }
            }
        }
        memory
    }

    fn has_run(&self, cand: &RawCandidate) -> bool {
        let url = canonicalize_url(&cand.url);
        let undated = parse_published(&cand.published_at).is_none();
        self.recent_urls.contains(&url)
            || (undated && self.all_urls.contains(&url))
            || TitleKey::new(&cand.title)
                .is_some_and(|key| self.recent_titles.iter().any(|seen| seen.matches(&key)))
    }
}

/// Drops stale candidates and candidates an earlier issue already published.
pub fn filter_candidates(
    candidates: Vec<RawCandidate>,
    now: DateTime<Utc>,
    published: &PublishedMemory,
) -> (Vec<RawCandidate>, FreshnessStats) {
    let mut stats = FreshnessStats::default();
    let mut kept = Vec::with_capacity(candidates.len());
    for cand in candidates {
        if is_stale(&cand, now) {
            stats.dropped_stale += 1;
        } else if published.has_run(&cand) {
            stats.dropped_repeat += 1;
        } else {
            kept.push(cand);
        }
    }
    stats.kept = kept.len();
    (kept, stats)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ahbar_shared::Area;

    fn cand(url: &str, published_at: &str, is_paper: bool) -> RawCandidate {
        RawCandidate {
            source_id: "hn-show".into(),
            source_name: "Show HN".into(),
            area: Area::Cs,
            is_paper,
            authority_weight: 8.5,
            title: "Show HN: something long enough".into(),
            summary: String::new(),
            url: url.into(),
            authors: vec![],
            pdf_url: None,
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 3000,
            raw_tags: vec![],
            published_at: published_at.into(),
        }
    }

    fn now() -> DateTime<Utc> {
        DateTime::parse_from_rfc3339("2026-12-12T05:00:00Z")
            .unwrap()
            .with_timezone(&Utc)
    }

    #[test]
    fn all_time_show_hn_posts_are_stale() {
        let old = cand("https://github.com/DidierRLopes/GamestonkTerminal", "2021-02-25T10:00:00Z", false);
        assert!(is_stale(&old, now()));
        let fresh = cand("https://example.com/new", "2026-12-11T10:00:00Z", false);
        assert!(!is_stale(&fresh, now()));
    }

    #[test]
    fn papers_get_a_longer_window_and_missing_dates_are_kept() {
        let paper = cand("https://arxiv.org/abs/2612.00001", "2026-11-25T00:00:00Z", true);
        assert!(!is_stale(&paper, now()));
        let news = cand("https://example.com/a", "2026-11-25T00:00:00Z", false);
        assert!(is_stale(&news, now()));
        let undated = cand("https://example.com/b", "", false);
        assert!(!is_stale(&undated, now()));
        let rfc2822 = cand("https://example.com/c", "Thu, 10 Dec 2026 08:00:00 +0000", false);
        assert!(!is_stale(&rfc2822, now()));
    }

    #[test]
    fn urls_from_recent_issues_are_not_repeated() {
        let dir = std::env::temp_dir().join(format!("ahbar-fresh-{}", std::process::id()));
        let issues = dir.join("data").join("issues");
        std::fs::create_dir_all(&issues).unwrap();
        std::fs::write(
            issues.join("2026-12-11.json"),
            r#"{"items":[{"url":"https://www.byran.ee/posts/creation/?utm_source=hn"}]}"#,
        )
        .unwrap();
        // Older than the lookback window: must not count.
        std::fs::write(
            issues.join("2026-11-01.json"),
            r#"{"items":[{"url":"https://example.com/old-run"}]}"#,
        )
        .unwrap();

        let recent = PublishedMemory::load(&dir, "2026-12-12", REPEAT_LOOKBACK_DAYS);
        let (kept, stats) = filter_candidates(
            vec![
                cand("https://byran.ee/posts/creation", "2026-12-11T00:00:00Z", false),
                cand("https://example.com/old-run", "2026-12-11T00:00:00Z", false),
                cand("https://github.com/x/old", "2019-03-14T00:00:00Z", false),
            ],
            now(),
            &recent,
        );
        assert_eq!(stats.dropped_repeat, 1);
        assert_eq!(stats.dropped_stale, 1);
        assert_eq!(kept.len(), 1);
        assert_eq!(kept[0].url, "https://example.com/old-run");
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// Runs `titles_and_urls` as the issue of `day` and returns what a later run still accepts.
    fn accepted_after(day: &str, ran: &[(&str, &str)], new: Vec<RawCandidate>) -> Vec<String> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("ahbar-memory-{}-{nanos}", std::process::id()));
        let issues = dir.join("data").join("issues");
        std::fs::create_dir_all(&issues).unwrap();
        let items: Vec<_> = ran
            .iter()
            .map(|(title, url)| serde_json::json!({ "original_title": title, "url": url }))
            .collect();
        let text = serde_json::json!({ "items": items }).to_string();
        std::fs::write(issues.join(format!("{day}.json")), text).unwrap();
        std::fs::write(issues.join("2026-12-10.json"), "{ broken").unwrap();
        std::fs::write(issues.join("2026-12-10.tr.lite.json"), "{ ignored").unwrap();
        let memory = PublishedMemory::load(&dir, "2026-12-12", REPEAT_LOOKBACK_DAYS);
        let _ = std::fs::remove_dir_all(&dir);
        filter_candidates(new, now(), &memory).0.into_iter().map(|c| c.url).collect()
    }

    fn titled(title: &str, url: &str) -> RawCandidate {
        RawCandidate { title: title.into(), ..cand(url, "2026-12-11T00:00:00Z", true) }
    }

    /// 12.12 and 20.12.2026: the same Trail of Bits post ran twice, eight days apart.
    #[test]
    fn a_story_does_not_come_back_within_a_month() {
        let url = "https://blog.example.org/orjson";
        let paper = || vec![cand(url, "2026-11-20T00:00:00Z", true)];
        assert!(accepted_after("2026-12-04", &[("x", url)], paper()).is_empty());
        assert!(accepted_after("2026-11-11", &[("x", url)], paper()).is_empty());
        assert_eq!(accepted_after("2026-11-10", &[("x", url)], paper()), [url]);
    }

    #[test]
    fn undated_records_never_come_back() {
        let url = "https://jmlr.org/papers/v27/1.html";
        let undated = vec![cand(url, "", true)];
        assert!(accepted_after("2026-10-01", &[("x", url)], undated).is_empty());
    }

    /// Title pairs from the published issues of October-December 2026.
    #[test]
    fn the_same_title_under_another_address_is_a_repeat() {
        let ran = [
            ("A Deterministic Subexponential-Time Algorithm for the Discrete Logarithm Problem [pdf]", "https://eprint.iacr.org/2026/3020.pdf"),
            ("When the unthinkable happens: perceptions of monetary policy in tail events", "https://bis.example.org/1398"),
            ("Online Philosophy Resources Weekly Update", "https://dailynous.example.org/445"),
            ("Security updates for Friday", "https://lwn.example.org/1"),
            ("Bitcoin Optech Newsletter #434 Recap Podcast", "https://optech.example.org/434"),
            ("Formal verification of consensus protocols, part 1", "https://example.org/part-1"),
        ];
        let accepted = accepted_after(
            "2026-12-01",
            &ran,
            vec![
                titled("A Deterministic Subexponential-time Algorithm for the Discrete Logarithm Problem", "https://eprint.iacr.org/2026/3020"),
                titled("When the unthinkable happens : perceptions of monetary policy in tail events", "https://ecb.example.org/wp3315.pdf"),
                titled("Online Philosophy Resources Weekly Update", "https://dailynous.example.org/449"),
                titled("Security updates for Friday", "https://lwn.example.org/2"),
                titled("Bitcoin Optech Newsletter #435 Recap Podcast", "https://optech.example.org/435"),
                titled("Formal verification of consensus protocols, part 2", "https://example.org/part-2"),
            ],
        );
        assert_eq!(
            accepted,
            [
                "https://dailynous.example.org/449",
                "https://lwn.example.org/2",
                "https://optech.example.org/435",
                "https://example.org/part-2"
            ]
        );
    }
}
