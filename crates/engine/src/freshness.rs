//! Freshness and repeat suppression.
//!
//! Two failure modes kept the same story on the front page for days:
//! 1. Algolia's relevance endpoint returns the *all-time* most popular Show HN posts
//!    (some from 2012-2021), and their huge point totals win the ranking every day.
//! 2. Nothing remembered what earlier issues already ran, so an evergreen item that
//!    kept appearing in a feed was re-published daily.
//!
//! This module drops candidates that are too old for a daily digest and candidates
//! whose canonical URL already appeared in one of the last few issues.

use crate::ingest::RawCandidate;
use ahbar_shared::canonicalize_url;
use chrono::{DateTime, Duration, NaiveDate, Utc};
use std::collections::HashSet;
use std::path::Path;

/// Non-paper items (news, blog posts, Show HN, releases) older than this are not news.
pub const MAX_NEWS_AGE_DAYS: i64 = 10;
/// Papers and long-form research move slower; give them a longer window.
pub const MAX_PAPER_AGE_DAYS: i64 = 30;
/// A URL that ran in any of the previous N issues is not repeated.
pub const REPEAT_LOOKBACK_DAYS: i64 = 7;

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

/// Collects canonical URLs from the issues published in the `lookback_days` days
/// strictly before `issue_date` (`data/issues/YYYY-MM-DD.json`).
pub fn recent_issue_urls(root_dir: &Path, issue_date: &str, lookback_days: i64) -> HashSet<String> {
    let mut urls = HashSet::new();
    let Ok(date) = NaiveDate::parse_from_str(issue_date, "%Y-%m-%d") else {
        return urls;
    };
    for back in 1..=lookback_days {
        let day = date - Duration::days(back);
        let path = root_dir
            .join("data")
            .join("issues")
            .join(format!("{}.json", day.format("%Y-%m-%d")));
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(value) = serde_json::from_str::<serde_json::Value>(&text) else {
            continue;
        };
        if let Some(items) = value.get("items").and_then(|v| v.as_array()) {
            for item in items {
                if let Some(u) = item.get("url").and_then(|v| v.as_str()) {
                    let c = canonicalize_url(u);
                    if !c.is_empty() {
                        urls.insert(c);
                    }
                }
            }
        }
    }
    urls
}

/// Drops stale candidates and candidates already published in a recent issue.
pub fn filter_candidates(
    candidates: Vec<RawCandidate>,
    now: DateTime<Utc>,
    recent_urls: &HashSet<String>,
) -> (Vec<RawCandidate>, FreshnessStats) {
    let mut stats = FreshnessStats::default();
    let mut kept = Vec::with_capacity(candidates.len());
    for cand in candidates {
        if is_stale(&cand, now) {
            stats.dropped_stale += 1;
            continue;
        }
        let canon = canonicalize_url(&cand.url);
        if !canon.is_empty() && recent_urls.contains(&canon) {
            stats.dropped_repeat += 1;
            continue;
        }
        kept.push(cand);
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

        let recent = recent_issue_urls(&dir, "2026-12-12", REPEAT_LOOKBACK_DAYS);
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
}
