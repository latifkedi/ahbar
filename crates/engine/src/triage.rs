use crate::ingest::{clean_html_text, normalize_whitespace, RawCandidate};
use ahbar_shared::{
    canonicalize_url, compute_base_score, env_nonempty, extract_canonical_arxiv_id,
    hamming_distance, is_sponsored_or_clickbait, normalize_tags, sanitize_and_validate_latex,
    simhash_64, token_jaccard_similarity, Area, ClusteredSource, ItemLinks, ItemMetrics, NewsItem,
    SummaryQuality, TechnicalDetail,
};
use regex::Regex;
use reqwest::{Client, StatusCode};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::Duration;

/// Calibrated title Jaccard threshold (0.60–0.70 range): merges genuine phrasing/prefix
/// duplicates within the same area while keeping distinct sub-topic papers separate.
pub const TITLE_JACCARD_THRESHOLD: f64 = 0.62;
const SIMHASH_MAX_HAMMING: u32 = 6;
const SIMHASH_MIN_JACCARD: f64 = 0.55;
const DEFAULT_MAX_RETRIES_PER_PROVIDER: usize = 2;
const DEFAULT_BACKOFF_BASE: Duration = Duration::from_millis(200);
const MAX_BACKOFF: Duration = Duration::from_secs(2);

#[derive(Debug, Clone)]
pub struct ClusteredCandidate {
    pub primary: RawCandidate,
    pub fingerprint: u64,
    pub cross_source_count: u32,
    pub total_community_points: u32,
    pub clustered_sources: Vec<ClusteredSource>,
    pub base_score: f64,
}

/// Output of Stage 2 evaluation paired with `summary_quality` (`"llm"` | `"extractive"`).
#[derive(Debug, Clone)]
pub struct EvaluatedItem {
    pub item: NewsItem,
    #[allow(dead_code)]
    pub summary_quality: SummaryQuality,
}

impl EvaluatedItem {
    /// Serializes `item` to a JSON object with the `summary_quality` (`"llm"` | `"extractive"`)
    /// field attached at top level, ready for frontend / emit integration.
    #[allow(dead_code)]
    pub fn to_json_with_quality(&self) -> Result<serde_json::Value, serde_json::Error> {
        let mut val = serde_json::to_value(&self.item)?;
        if let Some(obj) = val.as_object_mut() {
            obj.insert(
                "summary_quality".to_string(),
                serde_json::to_value(self.summary_quality)?,
            );
        }
        Ok(val)
    }
}

/// Stage 1: Filters out sponsored/clickbait noise, clusters duplicate stories
/// via URL canonicalization + same-area SimHash/Jaccard similarity, and computes BaseScore.
pub fn stage1_cluster_and_rank(candidates: Vec<RawCandidate>) -> Vec<ClusteredCandidate> {
    let mut clusters: Vec<ClusteredCandidate> = Vec::new();
    let mut cluster_urls: Vec<String> = Vec::new();

    for cand in candidates {
        if is_sponsored_or_clickbait(&cand.title, &cand.summary, &cand.url) {
            continue;
        }
        if cand.title.len() < 12 {
            continue;
        }

        let fp = simhash_64(&cand.title);
        let norm_url = normalize_url(&cand.url);

        let mut matched_idx = None;
        for (idx, existing) in clusters.iter().enumerate() {
            let same_url = !norm_url.is_empty() && norm_url == cluster_urls[idx];
            let same_area = cand.area == existing.primary.area;
            let sim_title = if same_area {
                let jaccard = token_jaccard_similarity(&cand.title, &existing.primary.title);
                jaccard >= TITLE_JACCARD_THRESHOLD
                    || (fp != 0
                        && existing.fingerprint != 0
                        && hamming_distance(fp, existing.fingerprint) <= SIMHASH_MAX_HAMMING
                        && jaccard >= SIMHASH_MIN_JACCARD)
            } else {
                false
            };

            if same_url || sim_title {
                matched_idx = Some(idx);
                break;
            }
        }

        if let Some(idx) = matched_idx {
            let cluster = &mut clusters[idx];
            cluster.cross_source_count += 1;
            cluster.total_community_points = cluster
                .total_community_points
                .saturating_add(cand.community_points);

            if cluster.primary.pdf_url.is_none() && cand.pdf_url.is_some() {
                cluster.primary.pdf_url = cand.pdf_url.clone();
            }
            if cluster.primary.html_ar5iv_url.is_none() && cand.html_ar5iv_url.is_some() {
                cluster.primary.html_ar5iv_url = cand.html_ar5iv_url.clone();
            }
            if cluster.primary.code_url.is_none() && cand.code_url.is_some() {
                cluster.primary.code_url = cand.code_url.clone();
            }
            if cluster.primary.discussion_url.is_none() && cand.discussion_url.is_some() {
                cluster.primary.discussion_url = cand.discussion_url.clone();
                cluster.primary.discussion_label = cand.discussion_label.clone();
            }
            if cluster.primary.summary.len() < cand.summary.len() {
                cluster.primary.summary = cand.summary.clone();
            }

            cluster.clustered_sources.push(ClusteredSource {
                source_name: cand.source_name.clone(),
                title: cand.title.clone(),
                url: cand.url.clone(),
                points: if cand.community_points > 0 {
                    Some(cand.community_points)
                } else {
                    None
                },
            });
            if let Some(ref disc_url) = cand.discussion_url {
                if !cluster.clustered_sources.iter().any(|s| &s.url == disc_url) {
                    cluster.clustered_sources.push(ClusteredSource {
                        source_name: cand
                            .discussion_label
                            .clone()
                            .unwrap_or_else(|| "Community Discussion".to_string()),
                        title: format!("Discussion: {}", cand.title),
                        url: disc_url.clone(),
                        points: Some(cand.community_points),
                    });
                }
            }
        } else {
            let mut clustered_sources = vec![ClusteredSource {
                source_name: cand.source_name.clone(),
                title: cand.title.clone(),
                url: cand.url.clone(),
                points: if cand.community_points > 0 {
                    Some(cand.community_points)
                } else {
                    None
                },
            }];
            if let Some(ref disc_url) = cand.discussion_url {
                clustered_sources.push(ClusteredSource {
                    source_name: cand
                        .discussion_label
                        .clone()
                        .unwrap_or_else(|| "Discussion".to_string()),
                    title: format!("Discussion: {}", cand.title),
                    url: disc_url.clone(),
                    points: Some(cand.community_points),
                });
            }

            cluster_urls.push(norm_url);
            clusters.push(ClusteredCandidate {
                total_community_points: cand.community_points,
                primary: cand,
                fingerprint: fp,
                cross_source_count: 1,
                clustered_sources,
                base_score: 0.0,
            });
        }
    }

    for cluster in &mut clusters {
        let has_code = cluster.primary.code_url.is_some();
        cluster.base_score = compute_base_score(
            cluster.primary.authority_weight,
            cluster.cross_source_count,
            cluster.total_community_points,
            has_code,
        );
    }

    clusters.sort_by(|a, b| {
        b.base_score
            .partial_cmp(&a.base_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    clusters
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderKind {
    Gemini,
    OpenAiCompatible,
}

#[derive(Debug, Clone)]
struct LlmProvider {
    name: &'static str,
    kind: ProviderKind,
    endpoint: String,
    api_key: String,
    model: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ProviderFailure {
    /// HTTP 429: immediately fail over to the next provider without sleeping/retrying.
    RateLimited,
    /// Permanent client/auth error (400/401/403/404): move directly to next provider.
    Permanent,
    /// Transient transport/5xx/408/malformed-response error: eligible for exponential backoff retry.
    Transient,
}

/// Multi-provider Free LLM Router configuration (inspired by `tashfeenahmed/freellmapi`).
/// Stacks free tiers across FreeLLMAPI proxy, Google Gemini, Groq, Cerebras, OpenRouter `:free`,
/// Mistral La Plateforme, and GitHub Models with exponential backoff on transient failures
/// and immediate failover on rate-limit (`429`).
#[derive(Debug, Default)]
struct ProviderState {
    last_call: Option<tokio::time::Instant>,
    consecutive_rate_limits: usize,
    consecutive_failures: usize,
    disabled: bool,
}

/// Free tiers allow only a handful of requests per minute. Without pacing, 90 back-to-back
/// calls burned the Gemini quota after ~18 items and every later item fell back to extractive.
const DEFAULT_LLM_MIN_INTERVAL_MS: u64 = 6_500;
/// Longest wait we honour from a provider's `retryDelay` before giving up on that call.
const MAX_RATE_LIMIT_WAIT: Duration = Duration::from_secs(65);
/// After this many 429s in a row, a provider is skipped for the rest of the run.
const RATE_LIMIT_TRIP: usize = 4;
/// After this many failed calls in a row of any kind (three items' worth of retries), a provider
/// is skipped for the rest of the run, so a broken one can't add half an hour of retries.
const FAILURE_TRIP: usize = 9;

#[derive(Debug)]
struct FreeLlmRouter {
    providers: Vec<LlmProvider>,
    max_retries: usize,
    backoff_base: Duration,
    min_interval: Duration,
    max_rate_limit_wait: Duration,
    state: std::sync::Mutex<Vec<ProviderState>>,
}

impl FreeLlmRouter {
    fn from_env() -> Self {
        let mut providers = Vec::new();

        if let Some(base_url) =
            env_nonempty("FREELLMAPI_URL").or_else(|| env_nonempty("OPENAI_BASE_URL"))
        {
            let endpoint = if base_url.ends_with("/chat/completions") {
                base_url
            } else {
                format!("{}/v1/chat/completions", base_url.trim_end_matches('/'))
            };
            let api_key = env_nonempty("FREELLMAPI_KEY")
                .or_else(|| env_nonempty("OPENAI_API_KEY"))
                .unwrap_or_else(|| "freellmapi".to_string());
            let model = env_nonempty("FREELLMAPI_MODEL").unwrap_or_else(|| "auto".to_string());
            providers.push(LlmProvider {
                name: "freellmapi",
                kind: ProviderKind::OpenAiCompatible,
                endpoint,
                api_key,
                model,
            });
        }

        if let Some(key) = env_nonempty("GEMINI_API_KEY") {
            let model = gemini_model_from(env_nonempty("GEMINI_MODEL"));
            providers.push(LlmProvider {
                name: "gemini",
                kind: ProviderKind::Gemini,
                // The key travels in the `x-goog-api-key` header, never in the URL.
                endpoint: gemini_endpoint(&model),
                api_key: key,
                model,
            });
        }

        if let Some(key) = env_nonempty("GROQ_API_KEY") {
            providers.push(LlmProvider {
                name: "groq",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: "https://api.groq.com/openai/v1/chat/completions".to_string(),
                api_key: key,
                model: "llama-3.3-70b-versatile".to_string(),
            });
        }

        if let Some(key) = env_nonempty("CEREBRAS_API_KEY") {
            providers.push(LlmProvider {
                name: "cerebras",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: "https://api.cerebras.ai/v1/chat/completions".to_string(),
                api_key: key,
                model: "llama-3.3-70b".to_string(),
            });
        }

        if let Some(key) = env_nonempty("OPENROUTER_API_KEY") {
            providers.push(LlmProvider {
                name: "openrouter",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: "https://openrouter.ai/api/v1/chat/completions".to_string(),
                api_key: key,
                model: "meta-llama/llama-3.3-70b-instruct:free".to_string(),
            });
        }

        if let Some(key) = env_nonempty("MISTRAL_API_KEY") {
            providers.push(LlmProvider {
                name: "mistral",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: "https://api.mistral.ai/v1/chat/completions".to_string(),
                api_key: key,
                model: "mistral-small-latest".to_string(),
            });
        }

        // GitHub Models works with the workflow's own GITHUB_TOKEN (`permissions: models: read`),
        // so it is a free second provider that needs no extra account or secret.
        if let Some(key) = env_nonempty("GITHUB_MODELS_TOKEN") {
            providers.push(LlmProvider {
                name: "github-models",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: "https://models.github.ai/inference/chat/completions".to_string(),
                api_key: key,
                model: env_nonempty("GITHUB_MODELS_MODEL")
                    .unwrap_or_else(|| "openai/gpt-4o-mini".to_string()),
            });
        }

        let min_interval_ms = env_nonempty("AHBAR_LLM_MIN_INTERVAL_MS")
            .and_then(|v| v.trim().parse::<u64>().ok())
            .unwrap_or(DEFAULT_LLM_MIN_INTERVAL_MS);

        Self {
            providers,
            max_retries: DEFAULT_MAX_RETRIES_PER_PROVIDER,
            backoff_base: DEFAULT_BACKOFF_BASE,
            min_interval: Duration::from_millis(min_interval_ms),
            max_rate_limit_wait: MAX_RATE_LIMIT_WAIT,
            state: std::sync::Mutex::new(Vec::new()),
        }
    }

    /// Router with no pacing; tests fill in `providers` and the retry settings.
    #[cfg(test)]
    fn bare() -> Self {
        Self {
            providers: Vec::new(),
            max_retries: 0,
            backoff_base: Duration::ZERO,
            min_interval: Duration::ZERO,
            max_rate_limit_wait: Duration::ZERO,
            state: std::sync::Mutex::new(Vec::new()),
        }
    }

    fn with_state<R>(&self, idx: usize, f: impl FnOnce(&mut ProviderState) -> R) -> R {
        let mut guard = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if guard.len() < self.providers.len() {
            guard.resize_with(self.providers.len(), ProviderState::default);
        }
        f(&mut guard[idx])
    }

    /// Sleeps until `min_interval` has passed since this provider's previous call.
    async fn pace(&self, idx: usize) {
        if self.min_interval.is_zero() {
            return;
        }
        let wait = self.with_state(idx, |st| {
            st.last_call.and_then(|t| {
                let next = t + self.min_interval;
                next.checked_duration_since(tokio::time::Instant::now())
            })
        });
        if let Some(w) = wait {
            tokio::time::sleep(w).await;
        }
        self.with_state(idx, |st| st.last_call = Some(tokio::time::Instant::now()));
    }

    fn any_provider_left_after(&self, idx: usize) -> bool {
        (idx + 1..self.providers.len()).any(|j| !self.with_state(j, |st| st.disabled))
    }

    async fn evaluate(&self, client: &Client, cluster: &ClusteredCandidate) -> Option<LlmEvalOutput> {
        for (idx, provider) in self.providers.iter().enumerate() {
            if self.with_state(idx, |st| st.disabled) {
                continue;
            }
            for attempt in 0..=self.max_retries {
                self.pace(idx).await;
                let outcome = match provider.kind {
                    ProviderKind::Gemini => {
                        call_gemini_eval(client, &provider.endpoint, &provider.api_key, cluster)
                            .await
                    }
                    ProviderKind::OpenAiCompatible => {
                        call_openai_compatible_eval(
                            client,
                            &provider.endpoint,
                            &provider.api_key,
                            &provider.model,
                            cluster,
                        )
                        .await
                    }
                };
                if let Err((failure, detail)) = &outcome {
                    eprintln!(
                        "[Ahbar Engine] LLM provider {} failed ({:?}, attempt {}/{}): {}",
                        provider.name,
                        failure,
                        attempt + 1,
                        self.max_retries + 1,
                        detail
                    );
                    let tripped = self.with_state(idx, |st| {
                        st.consecutive_failures += 1;
                        if st.consecutive_failures >= FAILURE_TRIP {
                            st.disabled = true;
                        }
                        st.disabled
                    });
                    if tripped {
                        eprintln!(
                            "[Ahbar Engine] LLM provider {} skipped for the rest of this run ({} failed calls in a row).",
                            provider.name, FAILURE_TRIP
                        );
                        break;
                    }
                }
                if let Err((ProviderFailure::RateLimited, detail)) = &outcome {
                    let tripped = self.with_state(idx, |st| {
                        st.consecutive_rate_limits += 1;
                        if detail.contains("[daily-quota]")
                            || st.consecutive_rate_limits >= RATE_LIMIT_TRIP
                        {
                            st.disabled = true;
                        }
                        st.disabled
                    });
                    if tripped {
                        eprintln!(
                            "[Ahbar Engine] LLM provider {} skipped for the rest of this run (quota exhausted).",
                            provider.name
                        );
                        break;
                    }
                    // Last provider standing: wait as long as it asks (bounded) instead of
                    // dropping straight to an extractive summary.
                    if !self.any_provider_left_after(idx) && attempt < self.max_retries {
                        let wait = parse_hint_retry_after(detail)
                            .map(Duration::from_secs)
                            .unwrap_or(self.min_interval.saturating_mul(2))
                            .min(self.max_rate_limit_wait);
                        if !wait.is_zero() {
                            tokio::time::sleep(wait).await;
                            continue;
                        }
                    }
                } else if outcome.is_ok() {
                    self.with_state(idx, |st| {
                        st.consecutive_rate_limits = 0;
                        st.consecutive_failures = 0;
                    });
                }
                let outcome = outcome.map_err(|(failure, _)| failure);

                match outcome {
                    Ok(mut eval) => {
                        eval.quality = SummaryQuality::Llm;
                        return Some(eval);
                    }
                    Err(ProviderFailure::RateLimited) | Err(ProviderFailure::Permanent) => {
                        // Immediately fail over to the next provider without sleeping or retrying.
                        break;
                    }
                    Err(ProviderFailure::Transient) => {
                        if attempt < self.max_retries {
                            let shift = attempt.min(6) as u32;
                            let delay = self
                                .backoff_base
                                .saturating_mul(1u32 << shift)
                                .min(MAX_BACKOFF);
                            if !delay.is_zero() {
                                tokio::time::sleep(delay).await;
                            }
                        }
                    }
                }
            }
        }

        None
    }
}

/// Longest headline we accept from the model; past this it reads as a paragraph.
const MAX_HEADLINE_CHARS: usize = 140;

/// Keeps the model's headline when it is headline-sized, otherwise the source's own title.
fn fit_headline(llm_headline: &str, original_title: &str) -> String {
    let h = llm_headline.trim().trim_end_matches('.').trim();
    if !h.is_empty() && h.chars().count() <= MAX_HEADLINE_CHARS {
        return h.to_string();
    }
    let t = original_title.trim();
    if t.is_empty() {
        h.to_string()
    } else {
        t.to_string()
    }
}

/// Items kept per area in each issue (10 areas × 9 = 90).
const ITEMS_PER_AREA: usize = 9;
/// No single source may fill more than this many of an area's slots. Without it, one feed
/// with big community scores (e.g. Show HN) took every Computer Science slot.
const MAX_PER_SOURCE_PER_AREA: usize = 3;

/// Takes up to `limit` clusters from a score-sorted list, at most `per_source` per source.
/// If the cap leaves slots empty (an area with few sources), the best skipped items fill them.
fn select_diverse(
    sorted: Vec<ClusteredCandidate>,
    limit: usize,
    per_source: usize,
) -> Vec<ClusteredCandidate> {
    let mut chosen = Vec::new();
    let mut overflow = Vec::new();
    let mut per_source_count: HashMap<String, usize> = HashMap::new();
    for c in sorted {
        if chosen.len() >= limit {
            break;
        }
        let n = per_source_count.entry(c.primary.source_name.clone()).or_insert(0);
        if *n < per_source {
            *n += 1;
            chosen.push(c);
        } else {
            overflow.push(c);
        }
    }
    for c in overflow {
        if chosen.len() >= limit {
            break;
        }
        chosen.push(c);
    }
    chosen
}

/// Reorders clusters (already grouped by area, best first) to rank-major order.
fn interleave_by_area_rank(clusters: Vec<ClusteredCandidate>) -> Vec<ClusteredCandidate> {
    let mut rank_in_area: HashMap<Area, usize> = HashMap::new();
    let mut keyed: Vec<(usize, usize, ClusteredCandidate)> = clusters
        .into_iter()
        .map(|c| {
            let r = rank_in_area.entry(c.primary.area).or_insert(0);
            let rank = *r;
            *r += 1;
            let area_idx = Area::ALL
                .iter()
                .position(|a| *a == c.primary.area)
                .unwrap_or(usize::MAX);
            (rank, area_idx, c)
        })
        .collect();
    keyed.sort_by_key(|(rank, area_idx, _)| (*rank, *area_idx));
    keyed.into_iter().map(|(_, _, c)| c).collect()
}

/// Stage 2: Selects top candidates per Area across all 10 areas (`I` – `X`),
/// runs bilingual LLM technical evaluation & synthesis via `FreeLlmRouter` with clean
/// extractive fallback (zero template filler), validates canonical tags & LaTeX,
/// tracks `SummaryQuality` (`"llm"` | `"extractive"`), and marks top 3 items per area as Top Picks.
pub async fn stage2_evaluate_with_quality(
    clusters: Vec<ClusteredCandidate>,
    issue_date: &str,
    issue_number: u32,
) -> Vec<EvaluatedItem> {
    // Group by area and take up to 9 top candidates per area (~90 items total max across 10 areas)
    let mut by_area: HashMap<Area, Vec<ClusteredCandidate>> = HashMap::new();
    for c in clusters {
        by_area.entry(c.primary.area).or_default().push(c);
    }

    let mut selected_clusters = Vec::new();
    for area in Area::ALL {
        if let Some(mut list) = by_area.remove(&area) {
            list.sort_by(|a, b| {
                b.base_score
                    .partial_cmp(&a.base_score)
                    .unwrap_or(std::cmp::Ordering::Equal)
            });
            for item in select_diverse(list, ITEMS_PER_AREA, MAX_PER_SOURCE_PER_AREA) {
                selected_clusters.push(item);
            }
        }
    }

    // Summarize in rank order across areas (every area's #1 first, then every #2, …) so that
    // if the free LLM quota runs out mid-run, the stories that lead the page still got the LLM.
    selected_clusters = interleave_by_area_rank(selected_clusters);

    let router = FreeLlmRouter::from_env();
    let http_client = Client::builder()
        .user_agent(ENGINE_USER_AGENT)
        .timeout(Duration::from_secs(18))
        .build()
        .ok();

    let mut evaluated = Vec::new();
    for (idx, cluster) in selected_clusters.into_iter().enumerate() {
        let item_id = make_item_id(issue_date, idx + 1, &cluster.primary.title);

        let llm_eval = if let Some(ref client) = http_client {
            if let Some(eval) = router.evaluate(client, &cluster).await {
                eval
            } else {
                extractive_summary_synthesis(Some(client), &cluster).await
            }
        } else {
            extractive_summary_synthesis(None, &cluster).await
        };

        let summary_quality = llm_eval.quality;

        let mut merged_raw_tags = cluster.primary.raw_tags.clone();
        merged_raw_tags.extend(llm_eval.tags);
        let tags = normalize_tags(&merged_raw_tags, cluster.primary.area.slug());

        let final_score =
            ((cluster.base_score * 0.55 + llm_eval.novelty * 0.25 + llm_eval.rigor * 0.20) * 100.0)
                .round()
                / 100.0;

        let bibtex = if cluster.primary.is_paper {
            Some(generate_bibtex(
                &item_id,
                &cluster.primary.title,
                &cluster.primary.authors,
                &cluster.primary.url,
                &cluster.primary.source_name,
                issue_date,
            ))
        } else {
            None
        };

        let abstract_excerpt = if !cluster.primary.summary.is_empty() {
            Some(sanitize_and_validate_latex(&cluster.primary.summary))
        } else {
            None
        };

        let mut academic_meta = AcademicGraphData::default();
        if let Some(ref client) = http_client {
            if let Some(arx_id) = extract_arxiv_id(&cluster.primary.url) {
                if let Some(meta) = fetch_academic_graph_metadata(client, &arx_id).await {
                    academic_meta = meta;
                }
            }
        }

        let item = NewsItem {
            id: item_id,
            issue_date: issue_date.to_string(),
            issue_number,
            area: cluster.primary.area,
            is_top_pick: false,
            is_paper: cluster.primary.is_paper,
            headline: sanitize_and_validate_latex(&fit_headline(
                &llm_eval.headline,
                &cluster.primary.title,
            )),
            summary: sanitize_and_validate_latex(&llm_eval.summary),
            headline_tr: llm_eval
                .headline_tr
                .map(|s| sanitize_and_validate_latex(&s)),
            summary_tr: llm_eval
                .summary_tr
                .map(|s| sanitize_and_validate_latex(&s)),
            summary_simple: llm_eval
                .summary_simple
                .map(|s| sanitize_and_validate_latex(&s)),
            summary_simple_tr: llm_eval
                .summary_simple_tr
                .map(|s| sanitize_and_validate_latex(&s)),
            summary_technical: llm_eval
                .summary_technical
                .map(|s| sanitize_and_validate_latex(&s)),
            summary_technical_tr: llm_eval
                .summary_technical_tr
                .map(|s| sanitize_and_validate_latex(&s)),
            detail: TechnicalDetail {
                problem_context: sanitize_and_validate_latex(&llm_eval.problem_context),
                method_architecture: sanitize_and_validate_latex(&llm_eval.method_architecture),
                findings_tradeoffs: sanitize_and_validate_latex(&llm_eval.findings_tradeoffs),
                problem_context_tr: llm_eval
                    .problem_context_tr
                    .map(|s| sanitize_and_validate_latex(&s)),
                method_architecture_tr: llm_eval
                    .method_architecture_tr
                    .map(|s| sanitize_and_validate_latex(&s)),
                findings_tradeoffs_tr: llm_eval
                    .findings_tradeoffs_tr
                    .map(|s| sanitize_and_validate_latex(&s)),
                abstract_excerpt,
                bibtex,
                author_institutions: academic_meta.author_institutions,
            },
            original_title: cluster.primary.title.clone(),
            authors: cluster.primary.authors.clone(),
            source_name: cluster.primary.source_name.clone(),
            url: cluster.primary.url.clone(),
            links: ItemLinks {
                pdf_url: cluster.primary.pdf_url.clone(),
                html_ar5iv_url: cluster.primary.html_ar5iv_url.clone(),
                code_url: cluster.primary.code_url.clone(),
                discussion_url: cluster.primary.discussion_url.clone(),
                discussion_label: cluster.primary.discussion_label.clone(),
                clustered_sources: cluster.clustered_sources,
            },
            tags,
            metrics: ItemMetrics {
                base_score: cluster.base_score,
                llm_novelty: llm_eval.novelty,
                llm_rigor: llm_eval.rigor,
                final_score,
                community_points: cluster.total_community_points,
                cross_source_count: cluster.cross_source_count,
                citation_count: academic_meta.citation_count,
                influential_citations: academic_meta.influential_citations,
            },
            published_at: cluster.primary.published_at,
            summary_quality,
        };

        evaluated.push(EvaluatedItem {
            item,
            summary_quality,
        });
    }

    // Sort all items descending by final_score
    evaluated.sort_by(|a, b| {
        b.item
            .metrics
            .final_score
            .partial_cmp(&a.item.metrics.final_score)
            .unwrap_or(std::cmp::Ordering::Equal)
    });

    // Select Top Picks: top 3 items from each of the 10 areas (30 Top Picks total)
    let mut area_top_counts: HashMap<Area, usize> = HashMap::new();
    for entry in &mut evaluated {
        let count = area_top_counts.entry(entry.item.area).or_insert(0);
        if *count < 3 {
            entry.item.is_top_pick = true;
            *count += 1;
        }
    }

    evaluated
}

/// Stage 2 wrapper returning `Vec<NewsItem>` for callers that do not yet consume `EvaluatedItem`.
pub async fn stage2_evaluate_and_summarize(
    clusters: Vec<ClusteredCandidate>,
    issue_date: &str,
    issue_number: u32,
) -> Vec<NewsItem> {
    stage2_evaluate_with_quality(clusters, issue_date, issue_number)
        .await
        .into_iter()
        .map(|e| e.item)
        .collect()
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct LlmEvalOutput {
    headline: String,
    summary: String,
    #[serde(default)]
    headline_tr: Option<String>,
    #[serde(default)]
    summary_tr: Option<String>,
    #[serde(default)]
    summary_simple: Option<String>,
    #[serde(default)]
    summary_simple_tr: Option<String>,
    #[serde(default)]
    summary_technical: Option<String>,
    #[serde(default)]
    summary_technical_tr: Option<String>,
    #[serde(default)]
    problem_context: String,
    #[serde(default)]
    method_architecture: String,
    #[serde(default)]
    findings_tradeoffs: String,
    #[serde(default)]
    problem_context_tr: Option<String>,
    #[serde(default)]
    method_architecture_tr: Option<String>,
    #[serde(default)]
    findings_tradeoffs_tr: Option<String>,
    novelty: f64,
    rigor: f64,
    #[serde(default)]
    tags: Vec<String>,
    #[serde(skip)]
    quality: SummaryQuality,
}

fn classify_http_failure(status: StatusCode) -> ProviderFailure {
    if status == StatusCode::TOO_MANY_REQUESTS {
        ProviderFailure::RateLimited
    } else if status.is_server_error() || status == StatusCode::REQUEST_TIMEOUT {
        ProviderFailure::Transient
    } else {
        ProviderFailure::Permanent
    }
}

fn parse_llm_json_payload(raw_text: &str) -> Result<LlmEvalOutput, ProviderFailure> {
    let cleaned = raw_text
        .trim()
        .trim_start_matches("```json")
        .trim_start_matches("```")
        .trim_end_matches("```")
        .trim();
    let parsed: LlmEvalOutput =
        serde_json::from_str(cleaned).map_err(|_| ProviderFailure::Transient)?;
    if parsed.headline.trim().is_empty() || parsed.summary.trim().is_empty() {
        return Err(ProviderFailure::Transient);
    }
    Ok(parsed)
}

const GEMINI_DEFAULT_MODEL: &str = "gemini-3.6-flash";

/// Resolves the Gemini model: `GEMINI_MODEL` when set and non-blank, otherwise the default.
fn gemini_model_from(env_value: Option<String>) -> String {
    env_value
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .unwrap_or_else(|| GEMINI_DEFAULT_MODEL.to_string())
}

fn gemini_endpoint(model: &str) -> String {
    format!(
        "https://generativelanguage.googleapis.com/v1beta/models/{}:generateContent",
        model
    )
}

/// Short, secret-free description of a provider failure: status code plus a trimmed body
/// excerpt with the API key (and any `key=` query value) removed.
fn describe_http_failure(status: StatusCode, body: &str, api_key: &str) -> String {
    format!("HTTP {} {}", status.as_u16(), sanitize_snippet(body, api_key))
}

fn sanitize_snippet(text: &str, api_key: &str) -> String {
    let mut out = text.split_whitespace().collect::<Vec<_>>().join(" ");
    if !api_key.is_empty() {
        out = out.replace(api_key, "[redacted]");
    }
    // Strip `key=<value>` query fragments that might be echoed back inside a URL.
    let mut cleaned = String::with_capacity(out.len());
    let mut rest = out.as_str();
    while let Some(pos) = rest.find("key=") {
        cleaned.push_str(&rest[..pos]);
        cleaned.push_str("key=[redacted]");
        let tail = &rest[pos + 4..];
        let end = tail
            .find(|c: char| !(c.is_ascii_alphanumeric() || c == '-' || c == '_'))
            .unwrap_or(tail.len());
        rest = &tail[end..];
    }
    cleaned.push_str(rest);
    cleaned.chars().take(200).collect()
}

type EvalError = (ProviderFailure, String);

fn transport_error(e: reqwest::Error) -> EvalError {
    // `without_url` guarantees no request URL (and thus no query secret) is printed.
    (ProviderFailure::Transient, format!("transport error: {}", e.without_url()))
}

const GITHUB_API_VERSION: &str = "2022-11-28";
const ENGINE_USER_AGENT: &str = concat!("ahbar-engine/", env!("CARGO_PKG_VERSION"));

fn is_github_models_endpoint(endpoint: &str) -> bool {
    endpoint.starts_with("https://models.github.ai/")
}

/// Reads a 2xx body as JSON. When it is not JSON, the error says what came back (status,
/// content type, the first characters), so a misbehaving provider can be diagnosed from the log.
async fn read_json_body(resp: reqwest::Response, api_key: &str) -> Result<serde_json::Value, EvalError> {
    let status = resp.status();
    let content_type = resp
        .headers()
        .get(reqwest::header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("none")
        .to_string();
    let final_url = resp.url().clone();
    let text = resp.text().await.map_err(transport_error)?;
    serde_json::from_str(&text).map_err(|_| {
        (
            ProviderFailure::Transient,
            describe_unreadable_body(status, &content_type, final_url.host_str(), &text, api_key),
        )
    })
}

fn describe_unreadable_body(
    status: StatusCode,
    content_type: &str,
    host: Option<&str>,
    body: &str,
    api_key: &str,
) -> String {
    let snippet = sanitize_snippet(body, api_key);
    format!(
        "unreadable JSON response (HTTP {}, content-type {}, host {}, {} bytes): {}",
        status.as_u16(),
        content_type,
        host.unwrap_or("?"),
        body.len(),
        if snippet.is_empty() { "<empty body>".to_string() } else { snippet }
    )
}

async fn http_failure(resp: reqwest::Response, api_key: &str) -> EvalError {
    let status = resp.status();
    let body = resp.text().await.unwrap_or_default();
    let failure = classify_http_failure(status);
    let mut detail = describe_http_failure(status, &body, api_key);
    if failure == ProviderFailure::RateLimited {
        // The snippet is cut at 200 chars, so surface the quota facts before it.
        let (per_day, retry) = rate_limit_hints(&body);
        let mut prefix = String::new();
        if per_day {
            prefix.push_str("[daily-quota] ");
        }
        if let Some(secs) = retry {
            prefix.push_str(&format!("[retry-after={}s] ", secs));
        }
        detail = format!("{}{}", prefix, detail);
    }
    (failure, detail)
}

/// Reads a provider's 429 body: is it a per-day quota, and how long does it ask us to wait?
fn rate_limit_hints(body: &str) -> (bool, Option<u64>) {
    let lower = body.to_ascii_lowercase();
    let per_day = lower.contains("perday") || lower.contains("per_day") || lower.contains("per day");
    let retry = lower.find("retrydelay").and_then(|pos| {
        let tail = &lower[pos..];
        let digits_start = tail.find(|c: char| c.is_ascii_digit())?;
        let digits: String = tail[digits_start..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        digits.parse::<u64>().ok()
    });
    (per_day, retry)
}

fn parse_hint_retry_after(detail: &str) -> Option<u64> {
    let pos = detail.find("[retry-after=")?;
    let tail = &detail[pos + "[retry-after=".len()..];
    let digits: String = tail.chars().take_while(|c| c.is_ascii_digit()).collect();
    digits.parse().ok()
}

async fn call_gemini_eval(
    client: &Client,
    endpoint: &str,
    api_key: &str,
    cluster: &ClusteredCandidate,
) -> Result<LlmEvalOutput, EvalError> {
    let prompt = build_llm_prompt(cluster);
    let payload = serde_json::json!({
        "contents": [{ "parts": [{ "text": prompt }] }],
        "generationConfig": {
            "temperature": 0.2,
            "responseMimeType": "application/json"
        }
    });

    let resp = client
        .post(endpoint)
        .header("x-goog-api-key", api_key)
        .json(&payload)
        .send()
        .await
        .map_err(transport_error)?;
    if !resp.status().is_success() {
        return Err(http_failure(resp, api_key).await);
    }
    let body = read_json_body(resp, api_key).await?;
    let text = body["candidates"][0]["content"]["parts"][0]["text"]
        .as_str()
        .ok_or((ProviderFailure::Transient, "no candidate text in response".to_string()))?;
    parse_llm_json_payload(text).map_err(|f| (f, "malformed model JSON".to_string()))
}

async fn call_openai_compatible_eval(
    client: &Client,
    endpoint: &str,
    api_key: &str,
    model: &str,
    cluster: &ClusteredCandidate,
) -> Result<LlmEvalOutput, EvalError> {
    let prompt = build_llm_prompt(cluster);
    let payload = serde_json::json!({
        "model": model,
        "temperature": 0.2,
        "response_format": { "type": "json_object" },
        "messages": [
            {
                "role": "system",
                "content": "You are a strict bilingual (English & Turkish) technical editor for Ahbar, a scientific, engineering, economic, and strategic digest. Respond only with valid JSON matching the requested schema. Never use marketing hype."
            },
            {
                "role": "user",
                "content": prompt
            }
        ]
    });

    let mut req = client.post(endpoint).bearer_auth(api_key);
    if is_github_models_endpoint(endpoint) {
        // GitHub's REST conventions (Accept + API version), as its docs show for this endpoint.
        req = req
            .header(reqwest::header::ACCEPT, "application/vnd.github+json")
            .header("X-GitHub-Api-Version", GITHUB_API_VERSION);
    } else {
        req = req.header(reqwest::header::ACCEPT, "application/json");
    }
    let resp = req.json(&payload).send().await.map_err(transport_error)?;
    if !resp.status().is_success() {
        return Err(http_failure(resp, api_key).await);
    }
    let body = read_json_body(resp, api_key).await?;
    let text = body["choices"][0]["message"]["content"]
        .as_str()
        .ok_or((ProviderFailure::Transient, "no message content in response".to_string()))?;
    parse_llm_json_payload(text).map_err(|f| (f, "malformed model JSON".to_string()))
}

fn build_llm_prompt(cluster: &ClusteredCandidate) -> String {
    format!(
        r#"Analyze this technical/scientific/strategic entry and return a JSON object with keys:
- "headline": a short newspaper-style headline in English, at most 12 words and 90 characters, one clause, no trailing period, stating what was proved, built, measured, or analyzed (zero hype). Put the details in "summary", not here.
- "summary": 1 concise technical paragraph in English (3-4 sentences) explaining the mechanism, method, and result (use $...$ for math formulas).
- "summary_simple": 1-2 plain, accessible, layman sentences in English explaining what this means in practice, its real-world impact, or why it matters to everyday users and developers (no heavy jargon).
- "summary_technical": 2-3 precise sentences in English detailing the specific mechanism, mathematical model, architecture, or benchmark metric.
- "headline_tr": a short newspaper-style headline in natural Turkish, at most 12 words and 90 characters, one clause, no trailing period, stating what was proved, built, measured, or analyzed.
- "summary_tr": 1 concise technical paragraph in natural Turkish explaining the mechanism, method, and result.
- "summary_simple_tr": 1-2 plain, accessible, layman sentences in Turkish explaining the real-world impact (halka ve sektöre yansıyan sade özet, jargonsuz).
- "summary_technical_tr": 2-3 precise sentences in Turkish on the technical mechanism, architecture, and metric.
- "problem_context": 2-3 sentences in English on the bottleneck or open problem addressed.
- "method_architecture": 2-3 sentences in English on the mathematical proof, algorithm, empirical model, or system architecture.
- "findings_tradeoffs": 2-3 sentences in English on empirical benchmarks, complexity bounds, policy implications, and practical trade-offs.
- "problem_context_tr": Natural Turkish translation of problem_context.
- "method_architecture_tr": Natural Turkish translation of method_architecture.
- "findings_tradeoffs_tr": Natural Turkish translation of findings_tradeoffs.
- "novelty": float 1.0 to 10.0 rating technical novelty.
- "rigor": float 1.0 to 10.0 rating empirical or formal rigor.
- "tags": array of 2-3 lowercase canonical technical tags.

Source: {} ({})
Title: {}
Abstract/Content: {}
URL: {}"#,
        cluster.primary.source_name,
        cluster.primary.area.title(),
        cluster.primary.title,
        cluster.primary.summary,
        cluster.primary.url
    )
}

/// Clean extractive fallback used only when every LLM provider fails or is unconfigured.
/// Extracts the first 1–2 meaningful sentences with HTML/boilerplate removed and
/// NEVER emits canned mechanical template filler.
async fn extractive_summary_synthesis(
    client: Option<&Client>,
    cluster: &ClusteredCandidate,
) -> LlmEvalOutput {
    let raw_title = clean_extractive_text(&cluster.primary.title);
    let cleaned_summary = clean_extractive_text(&cluster.primary.summary);

    let all_sentences = extract_clean_sentences(&cleaned_summary, 4);
    let lead_sentences: Vec<String> = all_sentences.iter().take(2).cloned().collect();

    let headline = raw_title.clone();

    let summary = if !lead_sentences.is_empty() {
        truncate_at_word(&lead_sentences.join(" "), 420)
    } else if !cleaned_summary.is_empty() {
        truncate_at_word(&cleaned_summary, 320)
    } else {
        raw_title.clone()
    };

    let summary_simple = lead_sentences
        .first()
        .cloned()
        .unwrap_or_else(|| summary.clone());
    let summary_technical = lead_sentences.get(1).cloned();

    let problem_context = all_sentences.first().cloned().unwrap_or_default();
    let method_architecture = all_sentences.get(1).cloned().unwrap_or_default();
    let findings_tradeoffs = all_sentences.get(2).cloned().unwrap_or_default();

    let tr_bundle = synthesize_turkish_companion(
        client,
        cluster,
        &headline,
        &summary,
        &problem_context,
        &method_architecture,
        &findings_tradeoffs,
    )
    .await;

    let (
        headline_tr,
        summary_tr,
        summary_simple_tr,
        summary_technical_tr,
        problem_context_tr,
        method_architecture_tr,
        findings_tradeoffs_tr,
    ) = match tr_bundle {
        Some((h_tr, s_tr, p_tr, m_tr, f_tr)) => (
            Some(h_tr),
            Some(s_tr.clone()),
            Some(s_tr),
            if m_tr.is_empty() { None } else { Some(m_tr.clone()) },
            if p_tr.is_empty() { None } else { Some(p_tr) },
            if m_tr.is_empty() { None } else { Some(m_tr) },
            if f_tr.is_empty() { None } else { Some(f_tr) },
        ),
        None => (None, None, None, None, None, None, None),
    };

    let novelty = (7.4 + (cluster.cross_source_count as f64 * 0.4)).min(9.8);
    let rigor = if cluster.primary.is_paper { 8.8 } else { 8.2 };

    LlmEvalOutput {
        headline,
        summary,
        headline_tr,
        summary_tr,
        summary_simple: Some(summary_simple),
        summary_simple_tr,
        summary_technical,
        summary_technical_tr,
        problem_context,
        method_architecture,
        findings_tradeoffs,
        problem_context_tr,
        method_architecture_tr,
        findings_tradeoffs_tr,
        novelty,
        rigor,
        tags: cluster.primary.raw_tags.clone(),
        quality: SummaryQuality::Extractive,
    }
}

async fn synthesize_turkish_companion(
    client: Option<&Client>,
    cluster: &ClusteredCandidate,
    headline_en: &str,
    summary_en: &str,
    problem_en: &str,
    method_en: &str,
    findings_en: &str,
) -> Option<(String, String, String, String, String)> {
    let title = cluster.primary.title.trim();

    // 1. Check curated baseline dispatches with hand-crafted Turkish technical summaries
    if let Some(curated) = curated_baseline_turkish(title) {
        return Some(curated);
    }

    // 2. If source text is already Turkish (e.g. TCMB, TEPAV, EDAM, Sarkaç), keep native Turkish
    if is_likely_turkish(headline_en) || is_likely_turkish(summary_en) {
        return Some((
            headline_en.to_string(),
            summary_en.to_string(),
            problem_en.to_string(),
            method_en.to_string(),
            findings_en.to_string(),
        ));
    }

    // 3. Zero-key Free Neural Translation (GTX endpoint) with math formula preservation
    if let Some(c) = client {
        let h_clean = headline_en.replace('\n', " ");
        let s_clean = truncate_chars(&summary_en.replace('\n', " "), 360);
        let p_clean = truncate_chars(&problem_en.replace('\n', " "), 220);
        let m_clean = truncate_chars(&method_en.replace('\n', " "), 220);
        let f_clean = truncate_chars(&findings_en.replace('\n', " "), 200);

        let mut fields = vec![h_clean.as_str(), s_clean.as_str()];
        let has_p = !p_clean.is_empty();
        let has_m = !m_clean.is_empty();
        let has_f = !f_clean.is_empty();
        if has_p {
            fields.push(p_clean.as_str());
        }
        if has_m {
            fields.push(m_clean.as_str());
        }
        if has_f {
            fields.push(f_clean.as_str());
        }
        let combined = fields.join("\n");

        tokio::time::sleep(Duration::from_millis(55)).await;
        if let Some(translated) = translate_en_to_tr_gtx(c, &combined).await {
            let lines: Vec<&str> = translated
                .lines()
                .map(|s| s.trim())
                .filter(|s| !s.is_empty())
                .collect();
            if lines.len() >= 2 {
                let head_tr = lines[0].to_string();
                let sum_tr = lines[1].to_string();
                let mut cursor = 2usize;
                let prob_tr = if has_p {
                    let v = lines.get(cursor).copied().unwrap_or("").to_string();
                    cursor += 1;
                    v
                } else {
                    String::new()
                };
                let meth_tr = if has_m {
                    let v = lines.get(cursor).copied().unwrap_or("").to_string();
                    cursor += 1;
                    v
                } else {
                    String::new()
                };
                let find_tr = if has_f {
                    lines.get(cursor).copied().unwrap_or("").to_string()
                } else {
                    String::new()
                };
                return Some((head_tr, sum_tr, prob_tr, meth_tr, find_tr));
            }
        }
    }

    // 4. Offline / translation unavailable: NEVER emit mechanical template filler.
    None
}

fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        s.to_string()
    } else {
        let mut out: String = s.chars().take(max_chars).collect();
        out.push('…');
        out
    }
}

/// Calls the public zero-key `translate.googleapis.com/translate_a/single?client=gtx` endpoint
/// while masking inline `$...$` LaTeX formulas as `[[M0]]`, `[[M1]]` and technical acronyms as
/// `[[A0]]`, `[[A1]]` so both stay bit-exact (no "LLM" -> "Yüksek Lisans" mistranslation).
async fn translate_en_to_tr_gtx(client: &Client, input: &str) -> Option<String> {
    let (math_masked, math_spans) = mask_latex_spans(input);
    let (masked, acronym_spans) = mask_acronyms(&math_masked);
    let resp = client
        .get("https://translate.googleapis.com/translate_a/single")
        .query(&[
            ("client", "gtx"),
            ("sl", "en"),
            ("tl", "tr"),
            ("dt", "t"),
            ("q", masked.as_str()),
        ])
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let json: serde_json::Value = resp.json().await.ok()?;
    let sentences = json.get(0)?.as_array()?;
    let mut translated = String::new();
    for seg in sentences {
        if let Some(piece) = seg.get(0).and_then(|v| v.as_str()) {
            translated.push_str(piece);
        }
    }

    if translated.trim().is_empty() {
        return None;
    }

    let translated = unmask_latex_spans(&translated, &math_spans);
    let translated = unmask_acronyms(&translated, &acronym_spans);
    Some(restore_mistranslated_acronyms(input, &translated))
}

/// Acronyms that must never be lowercase-translated by the extractive EN->TR layer.
const PRESERVED_ACRONYMS: &[&str] = &[
    "LLM", "GPU", "API", "CPU", "RAM", "HTTP", "TCP", "UDP", "SQL", "JSON", "XML", "YAML",
    "CLI", "IDE", "NLP", "ML", "AI", "TLS", "HBM", "SSD", "NVMe", "EVM", "zkVM",
];

/// Masks standalone uppercase technical acronyms as `[[A0]]`, `[[A1]]` ... before they
/// reach the machine-translation endpoint. A token is masked only when it is an exact
/// entry in `PRESERVED_ACRONYMS` and is not glued to other word characters (so
/// "LLMs" or "api" are left alone). LaTeX spans are masked first, so their `[[M0]]`
/// placeholders are never picked up here.
fn mask_acronyms(text: &str) -> (String, Vec<String>) {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut spans: Vec<String> = Vec::new();
    let mut i = 0;

    while i < chars.len() {
        if chars[i].is_ascii_uppercase() {
            let start = i;
            while i < chars.len() && (chars[i].is_ascii_uppercase() || chars[i].is_ascii_digit()) {
                i += 1;
            }
            let token: String = chars[start..i].iter().collect();
            let glued_right = i < chars.len() && chars[i].is_alphabetic();
            let glued_left = start > 0 && chars[start - 1].is_alphanumeric();
            if PRESERVED_ACRONYMS.contains(&token.as_str()) && !glued_left && !glued_right {
                let idx = spans.len();
                spans.push(token);
                out.push_str(&format!("[[A{}]]", idx));
            } else {
                out.push_str(&token);
            }
        } else {
            out.push(chars[i]);
            i += 1;
        }
    }

    (out, spans)
}

/// Restores `[[A0]]` style placeholders after translation, tolerating whitespace
/// MT engines sometimes inject inside the bracket token.
fn unmask_acronyms(text: &str, spans: &[String]) -> String {
    if spans.is_empty() {
        return text.to_string();
    }
    static TOKEN_RE: OnceLock<Option<Regex>> = OnceLock::new();
    let re = TOKEN_RE.get_or_init(|| Regex::new(r"\[\s*\[\s*[Aa]\s*(\d+)\s*\]\s*\]").ok());
    match re {
        Some(re) => re
            .replace_all(text, |caps: &regex::Captures| {
                let idx = caps[1].parse::<usize>().unwrap_or(usize::MAX);
                spans
                    .get(idx)
                    .cloned()
                    .unwrap_or_else(|| caps[0].to_string())
            })
            .into_owned(),
        None => text.to_string(),
    }
}

/// Safety net: MT engines sometimes expand "LLM" to "Yüksek Lisans". Only repair
/// this when the English source actually contained that acronym, so genuine
/// "master's degree" prose is never rewritten.
fn restore_mistranslated_acronyms(original_en: &str, translated_tr: &str) -> String {
    const WRONG_EXPANSIONS: &[(&str, &[&str])] = &[
        ("LLM", &["Yüksek Lisans", "yüksek lisans", "Lisans Üstü", "lisans üstü"]),
        ("GPU", &["Grafik İşlem Birimi", "grafik işlem birimi"]),
        ("API", &["Uygulama Programlama Arayüzü", "uygulama programlama arayüzü"]),
        ("CPU", &["Merkezi İşlem Birimi", "merkezi işlem birimi"]),
    ];

    let mut out = translated_tr.to_string();
    for (acronym, wrong_forms) in WRONG_EXPANSIONS {
        let present = original_en.match_indices(acronym).any(|(idx, _)| {
            let left = original_en[..idx].chars().next_back();
            let right = original_en[idx + acronym.len()..].chars().next();
            left.map_or(true, |c| !c.is_alphanumeric())
                && right.map_or(true, |c| !c.is_alphanumeric())
        });
        if present {
            for wrong in *wrong_forms {
                out = out.replace(wrong, acronym);
            }
        }
    }
    out
}

fn mask_latex_spans(text: &str) -> (String, Vec<String>) {
    let mut spans = Vec::new();
    let mut out = String::with_capacity(text.len());
    let chars: Vec<char> = text.chars().collect();
    let mut i = 0;

    while i < chars.len() {
        if chars[i] == '$' {
            let is_display = i + 1 < chars.len() && chars[i + 1] == '$';
            let delim_len = if is_display { 2 } else { 1 };
            let mut j = i + delim_len;
            let mut end = None;
            while j < chars.len() {
                if is_display {
                    if j + 1 < chars.len() && chars[j] == '$' && chars[j + 1] == '$' {
                        end = Some(j + 2);
                        break;
                    }
                } else if chars[j] == '$' {
                    end = Some(j + 1);
                    break;
                }
                j += 1;
            }
            if let Some(end_idx) = end {
                let inner: String = chars[i + delim_len..end_idx - delim_len].iter().collect();
                if is_display || ahbar_shared::is_likely_latex_math(&inner) {
                    let raw_math: String = chars[i..end_idx].iter().collect();
                    let idx = spans.len();
                    spans.push(raw_math);
                    out.push_str(&format!("[[M{}]]", idx));
                    i = end_idx;
                    continue;
                }
            }
        }
        out.push(chars[i]);
        i += 1;
    }

    (out, spans)
}

fn unmask_latex_spans(text: &str, spans: &[String]) -> String {
    let mut out = text.to_string();
    for (idx, span) in spans.iter().enumerate() {
        let pat1 = format!("[[M{}]]", idx);
        let pat2 = format!("[ [M{}] ]", idx);
        let pat3 = format!("[[m{}]]", idx);
        out = out
            .replace(&pat1, span)
            .replace(&pat2, span)
            .replace(&pat3, span);
    }
    out
}

fn is_likely_turkish(s: &str) -> bool {
    let has_tr_chars = s
        .chars()
        .any(|c| matches!(c, 'ğ' | 'Ğ' | 'ş' | 'Ş' | 'ı' | 'İ'));
    let low = s.to_ascii_lowercase();
    has_tr_chars || low.contains(" için ") || low.contains(" olarak ") || low.contains(" ve ")
}

fn curated_baseline_turkish(title: &str) -> Option<(String, String, String, String, String)> {
    // I. CS
    if title.contains("Zero-Copy Region Inference") {
        return Some((
            "Asenkron Rust durum makineleri için sıfır-kopya (zero-copy) bölge çıkarımı: askıya alma noktaları arasındaki gereksiz yığın (heap) tahsislerini ortadan kaldırır.".to_string(),
            "Rust'taki async/await durum makineleri için yaşam süresi (lifetime) projeksiyonlu çekirdek bir kalkülüs üzerinde sağlamlığı kanıtlanan bölge tabanlı ödünç alma analizi, üreteç çerçeve boyutlarını $38\\%$ küçültür ve Tokio iş yüklerinde `unsafe` kod kullanmadan kuyruk gecikmesini $1.42\\times$ iyileştirir.".to_string(),
            "Asenkron Rust görevlerinde `.await` sınırları boyunca taşınan yerel değişkenlerin yığın çerçevelerini şişirmesi ve önbellek yerelliğini bozması sorununu ele alır.".to_string(),
            "MIR (Mid-level IR) aşamasında çalışan bölge tabanlı bir borçlanma çıkarım geçişi ile örtüşmeyen yaşam sürelerini aynı bellek yuvasında birleştirir.".to_string(),
            "Yüksek eşzamanlıklı Tokio ağ iş yüklerinde çerçeve boyutunu $38\\%$ azaltır ve p99 kuyruk gecikmesini $1.42\\times$ düşürür.".to_string(),
        ));
    }
    if title.contains("Deterministic B-Tree Compaction") {
        return Some((
            "Serileştirilebilir anlık görüntü yalıtımı (SSI) altında deterministik B-ağacı sıkıştırması ile en kötü durum G/Ç karmaşıklığı sınırlandırıldı.".to_string(),
            "Uzun süreli okuma anlık görüntülerinin eski sayfa sürümlerini tuttuğu MVCC depolama motorlarında yazma büyütmesini önlemek için ufuk-bölümlü B-epsilon ağaçları tanıtıldı; NVMe dizilerinde en kötü durum sıkıştırma G/Ç maliyeti $O((B \\log_B N)/M)$ ile sınırlandırıldı.".to_string(),
            "MVCC veritabanlarında uzun süren analitik sorguların eski sayfa sürümlerini kilitleyerek yazma büyütmesine (write amplification) yol açmasını çözer.".to_string(),
            "Anahtar uzayını zaman damgası ufuklarına göre bölümleyen B-epsilon ağaç yapısı ile aktif ve geçmiş sürümleri deterministik olarak ayırır.".to_string(),
            "Sıkı serileştirilebilirlikten ödün vermeden NVMe SSD dizilerinde kuyruk yazma gecikmesini ve G/Ç büyütmesini $O((B \\log_B N)/M)$ sınırında tutar.".to_string(),
        ));
    }
    if title.contains("Byzantine Fault Injection and Split-Brain Recovery") {
        return Some((
            "Mutabakat tabanlı nesne depolarında Bizans hata enjeksiyonu ve bölünmüş-beyin (split-brain) kurtarma analizi.".to_string(),
            "Beş farklı Raft ve Paxos depolama motoru üzerinde yürütülen deterministik simülasyon testleri, asimetrik ağ bölünmeleri ve NVMe `fsync` duraklamaları altında bayat okuma (stale read) hatalarını ortaya çıkardı; geliştirilen TLA+ değişmez denetleyicisi doğrusallaştırılabilirlik ihlallerini $40\\text{ saniye}$ altında yeniden üretir.".to_string(),
            "Dağıtık mutabakat motorlarında asimetrik ağ bölünmeleri ile disk G/Ç gecikmelerinin üst üste bindiği durumlarda oluşan doğrusallaştırılabilirlik ihlallerini inceler.".to_string(),
            "Deterministik simülasyon testini biçimsel TLA+ durum uzayı değişmez (invariant) denetimiyle birleştirerek hatalı lider değişim izlerini yakalar.".to_string(),
            "Üretim sınıfı Raft/Paxos motorlarındaki bölünmüş-beyin kurtarma hatalarını $40\\text{ saniyelik}$ simülasyon süresinde deterministik olarak tespit eder.".to_string(),
        ));
    }

    // II. AI
    if title.contains("Sub-Quadratic Sparse Attention") {
        return Some((
            "1 milyon token bağlamda Blok-Spektral Yönlendirme (BSR) ile $O(L \\log L)$ karmaşıklığında alt-karesel seyrek dikkat mekanizması.".to_string(),
            "Standart öz-dikkat mekanizmasının $O(L^2)$ darboğazını aşmak için anahtar-değer bloklarını düşük dereceli Chebyshev tabanına izdüşüren Blok-Spektral Yönlendirme (BSR), FlashAttention-3 doğruluğunu korurken KV-önbellek bant genişliğini $4.7\\times$ azaltır.".to_string(),
            "Milyon tokenlık uzun bağlamlı çıkarımda tam öz-dikkat mekanizmasının $O(L^2)$ bellek ve hesaplama darboğazını hedef alır.".to_string(),
            "Anahtar-değer bloklarını Chebyshev polinom tabanında spektral kovalar halinde özetleyip sorguları yalnızca en yüksek enerjili $k$ bloğa $O(L \\log L)$ zamanda yönlendirir.".to_string(),
            "Kod muhakemesi ve uzun bağlam testlerinde tam dikkat doğruluğunu korurken KV-önbellek bellek trafiğini $4.7\\times$ düşürür.".to_string(),
        ));
    }
    if title.contains("Verified Tool-Use Trajectories") {
        return Some((
            "Çok adımlı kodlama ajanları için biçimsel önkoşullarla doğrulanmış araç kullanım yörüngeleri.".to_string(),
            "Otonom kodlama ajanlarının hatalı ara hipotezlerde yıkıcı kabuk veya dosya sistemi işlemleri yürütmesini engellemek için MCP araç şemalarına Hoare tarzı durum önkoşulları eklendi; geçersiz eylem dalları yürütme öncesinde budanarak SWE-bench Verified başarısı $32\\%$ daha az token ile $11.4\\%$ artırıldı.".to_string(),
            "Çok adımlı otonom yazılım ajanlarının yanlış hipotez dallarında dosya sistemini bozması ve gereksiz token harcaması sorununu çözer.".to_string(),
            "Araç çağrısı şemalarına hafif sıklet Hoare mantığı önkoşulları ekleyerek durum geçişlerini yürütme öncesinde statik olarak doğrular.".to_string(),
            "SWE-bench Verified üzerinde çözüm oranını $11.4\\%$ yükseltirken toplam token ve araç çağrısı maliyetini $32\\%$ düşürür.".to_string(),
        ));
    }
    if title.contains("Sharp Non-Asymptotic Generalization Bounds for LoRA") {
        return Some((
            "Ağır kuyruklu gradyanlar altında LoRA ince ayarı için keskin asimptotik-olmayan PAC-Bayes genelleme sınırları.".to_string(),
            "Düşük dereceli uyarlamanın (LoRA) küçük alan derlemlerinde ve yüksek gradyan varyansında aşırı uyuma (overfitting) neden direndiği, kararlı derece $\\text{sr}(BA) \\ll r$ ile ölçeklenen asimptotik-olmayan PAC-Bayes sınırlarıyla kanıtlandı.".to_string(),
            "LoRA adaptörlerinin küçük veri kümelerinde tam model ince ayarına kıyasla neden daha yüksek genelleme kararlılığı gösterdiğini matematiksel olarak açıklar.".to_string(),
            "Ağır kuyruklu stokastik gradyan gürültüsü altında adaptör matrislerinin kararlı derecesine ($\text{sr}(BA)$) dayalı PAC-Bayes sınırları türetir.".to_string(),
            "Derece-$16$ ($r=16$) adaptörlerin örneklem karmaşıklığında tam ince ayarı yakaladığını ve ezberlemeyi bastırdığını doğrular.".to_string(),
        ));
    }

    // III. Math
    if title.contains("Improved Polymath Bounds") {
        return Some((
            "$\\mathbb{F}_p^n$ içinde aritmetik dizi içermeyen yoğun kümeler için iyileştirilmiş $(cp)^n$ üst sınırı ve Lean 4 ile biçimsel doğrulama.".to_string(),
            "Dilim-derecesi (slice-rank) polinom spektral kararlılığı kullanılarak $\\mathbb{F}_p^n$ içindeki üç terimli aritmetik dizi içermeyen altkümeler için $c < 0.841$ ile $(cp)^n$ üst sınırı kanıtlandı; temel kombinatorik indirgeme Lean 4 / Mathlib üzerinde bütünüyle mekanize edildi.".to_string(),
            "Sonlu cisimler üzerindeki vektör uzaylarında üç terimli aritmetik dizi içermeyen (cap-set) kümelerin maksimum yoğunluk sınırını sıkılaştırır.".to_string(),
            "Dilim-derecesi polinom yöntemi ile spektral kararlılık lemmasını birleştirir ve tüm kanıt ağacını Lean 4 / Mathlib üzerinde doğrular.".to_string(),
            "Klasik Ellenberg-Gijswijt sınırındaki sabiti düşük karakteristikli cisimler için $c < 0.841$ değerine indirir.".to_string(),
        ));
    }
    if title.contains("Global Regularity for Fractional Navier-Stokes") {
        return Some((
            "Lions üssünün altında kesirli Navier-Stokes denklemleri için küresel $C^\\infty$ düzenlilik kanıtı.".to_string(),
            "3 boyutlu sıkıştırılamaz Navier-Stokes denklemlerinde kesirli sönümleme $(-\\Delta)^\\alpha u$ teriminin $\\alpha = 5/4$ sınırının altında tekillik üretip üretmediği sorunu, uzay-zaman girdap filamentleri boyunca nicel De Giorgi-Nash-Moser salınım sönümü kullanılarak $\\alpha > 5/4 - \\varepsilon_0$ bölgesi için küresel düzenlilikle çözüldü.".to_string(),
            "3B kesirli Navier-Stokes denklemlerinde kritik Lions üssü $\\alpha = 5/4$ altında pürüzsüz çözümlerin patlama (blow-up) yapıp yapmadığı açık problemini ele alır.".to_string(),
            "Girdap (vorticity) filamentleri boyunca nicel De Giorgi-Nash-Moser eşitsizlikleri ve çok ölçekli enerji sönümü uygular.".to_string(),
            "$\\alpha > 5/4 - \\varepsilon_0$ rejiminde sonlu zamanda tekillik oluşmadığını ve küresel $C^\\infty$ düzenliliğin korunduğunu kanıtlar.".to_string(),
        ));
    }
    if title.contains("Effective Chabauty-Kim Method") {
        return Some((
            "Sayı cisimleri üzerinde cinsiyeti $g \\ge 3$ olan hipereliptik eğriler için efektif Chabauty-Kim algoritması.".to_string(),
            "Mordell-Weil derecesinin eğri cinsiyetine ($g$) eşit olduğu durumlarda rasyonel noktaların belirlenmesi için değişmeli-olmayan $p$-adik tekrarlı integraller üzerinden Selmer çeşitlilikleri üzerinde Coleman-Gross yüksekliklerini hesaplayan açık bir algoritma sunuldu ve cinsiyeti $3$ olan hipereliptik eğri ailesinin tüm rasyonel noktaları sertifikalandırıldı.".to_string(),
            "Klasik Chabauty yönteminin uygulanamadığı $r = g \\ge 2$ rejimindeki cebirsel eğriler üzerinde rasyonel noktaların sonlu kümesini bulma problemini çözer.".to_string(),
            "Selmer çeşitlilikleri üzerinde $p$-adik Coleman-Gross yükseklikleri ve değişmeli-olmayan temel grup bölümlerini hesaplar.".to_string(),
            "Cinsiyeti $3$ olan hipereliptik eğri aileleri için rasyonel noktaların tam listesini bilgisayar destekli sertifika ile üretir.".to_string(),
        ));
    }

    // IV. Physics
    if title.contains("Fault-Tolerant Logical Magic-State") {
        return Some((
            "İki değişkenli bisiklet (bivariate bicycle) kuantum LDPC kodları üzerinde sabit derinlikli ve hata-toleranslı sihirli durum damıtımı.".to_string(),
            "Yüzey kodlarının mantıksal kübit başına $1{,}000+$ fiziksel kübit gereksinimini aşmak için $[[144, 12, 12]]$ qLDPC kodları üzerinde doğrudan çalışan sabit derinlikli sihirli durum fabrikası kuruldu; düzlemsel örgü cerrahisine kıyasla $6.8\\times$ daha az fiziksel kübitle $10^{-9}$ altı mantıksal $T$-kapısı hatasına ulaşıldı.".to_string(),
            "Evrensel hata-toleranslı kuantum hesaplamada en büyük fiziksel kübit maliyetini oluşturan sihirli durum (magic-state) damıtım darboğazını çözer.".to_string(),
            "Yüksek oranlı $[[144, 12, 12]]$ iki değişkenli bisiklet qLDPC kodları üzerinde kod-içi (in-place) sabit derinlikli mantıksal ölçüm devreleri tanımlar.".to_string(),
            "Gerçekçi $p \\approx 10^{-3}$ kapı hata oranlarında yüzey kodlarına kıyasla $6.8\\times$ daha az fiziksel kübit kullanarak $10^{-9}$ altı mantıksal hata oranı sağlar.".to_string(),
        ));
    }
    if title.contains("Fractional Quantum Anomalous Hall Superconductivity") {
        return Some((
            "Rombohedral beş katmanlı grafende sıfır manyetik alanda kesirli kuantum anormal Hall süperiletkenliği gözlemlendi.".to_string(),
            "hBN hizalı rombohedral beş katmanlı grafende yapılan taşınım spektroskopisi, sıfır dış manyetik alanda $\\nu = -2/3$ kesirli topolojik Chern yalıtkanı durumundan doğrudan doğan ve $T_c = 380\\text{ mK}$ altında kayıpsız akım taşıyan bir süperiletken kubbe ortaya çıkardı.".to_string(),
            "Sıfır manyetik alanda kesirli Chern yalıtkanları ile alışılmadık süperiletkenliğin aynı faz diyagramında bir arada bulunup bulunamayacağı sorusunu yanıtlar.".to_string(),
            "hBN ile hizalanmış beş katmanlı rombohedral grafen heteroyapılarında milikelvin sıcaklıkta elektrostatik kapılama ve taşınım spektroskopisi uygular.".to_string(),
            "$\\nu = -2/3$ kesirli topolojik durumun hemen komşuluğunda $T_c = 380\\text{ mK}$ kritik sıcaklığa sahip kayıpsız süperiletken faz geçişini doğrular.".to_string(),
        ));
    }
    if title.contains("Conformal Bootstrap Bounds") {
        return Some((
            "$\\text{AdS}_5 \\times S^5$ uzayında graviton saçılma genlikleri üzerinde konformal önyükleme (bootstrap) sınırları.".to_string(),
            "Sonlu 't Hooft kuplajı $\\lambda$ değerlerinde süperkütleçekim genliklerine gelen pertürbatif-olmayan sicim düzeltmeleri, dağılım bağıntıları ve çaprazlama simetrisiyle sınırlandırıldı; sayısal konformal önyükleme ve lokalizasyon girdileri birleştirilerek ilk üç yüksek-türevli Wilson katsayısı tüm kuplajlarda $0.04\\%$ hassasiyetle belirlendi.".to_string(),
            "Sonlu kuplaj rejiminde kuantum kütleçekim saçılma genliklerinin pertürbatif-olmayan sicim düzeltmelerini yüksek hassasiyetle hesaplama problemini ele alır.".to_string(),
            "Süpersimetrik lokalizasyon kısıtlarını hiperbolik dağılım bağıntıları ve sayısal konformal önyükleme (bootstrap) optimizasyonuyla birleştirir.".to_string(),
            "İlk üç yüksek-türevli Wilson katsayısını tüm 't Hooft kuplaj aralığında $0.04\\%$ hata payı içinde sıkıştırır.".to_string(),
        ));
    }

    // V. Systems
    if title.contains("Hardware-Enforced Capability Tagging") {
        return Some((
            "Çekirdek ağ halkalarında (io_uring / DMA) donanım destekli yetenek etiketlemesi ile Use-After-Free açıklıklarının deterministik olarak engellenmesi.".to_string(),
            "Linux çekirdeğindeki yüksek hızlı `io_uring` ve sıfır-kopya DMA halkalarını IOMMU sınırında doğrulanan CHERI/MTE bellek yetenek etiketlerine bağlayan mimari, $400\\text{ Gb/s}$ hat hızında yalnızca $1.8\\%$ ek yükle zamansal bellek takma adı (temporal aliasing) hatalarını yakalar.".to_string(),
            "Linux çekirdeğinde asenkron G/Ç (`io_uring`) ve paylaşımlı DMA halkalarında sıkça istismar edilen sayfa düzeyi Use-After-Free güvenlik açıklarını hedef alır.".to_string(),
            "Tanımlayıcı halkalarını işlemci ve IOMMU tarafından donanımsal olarak denetlenen ince taneli CHERI/MTE bellek yetenek (capability) etiketleriyle eşleştirir.".to_string(),
            "$400\\text{ Gb/s}$ ağ iş yüklerinde paket işleme hacmini temel çizginin $1.8\\%$ dahilinde tutarken zamansal bellek ihlallerini deterministik olarak durdurur.".to_string(),
        ));
    }
    if title.contains("Open-Source Out-of-Order RISC-V Vector Core") {
        return Some((
            "Spekülatif matris yazmaç yeniden adlandırmalı açık kaynaklı sırasız (out-of-order) RISC-V vektör çekirdeği.".to_string(),
            "Karma FP8/BF16 çekirdeklerinde yazmaç dosyası portlarının doygunluğa ulaşarak süperskaler boru hatlarını durdurmasını önlemek için matris akümülatör yeniden adlandırmasını skaler ROB girdilerinden ayıran açık kaynaklı SystemVerilog `RV64GCV` çekirdeği $5\\text{ nm}$ sürecinde üretildi ve $3.1\\text{ TFLOPS/W}$ verime ulaştı.".to_string(),
            "Uzun vektör ve matris komutlarının süperskaler işlemcilerde yazmaç dosyası port darboğazı nedeniyle boru hattı duraklamalarına yol açmasını çözer.".to_string(),
            "Matris akümülatör yeniden adlandırma tablosunu skaler yeniden sıralama tamponundan (ROB) ayıran çift katmanlı `RV64GCV` mikro-mimarisi sunar.".to_string(),
            "$5\\text{ nm}$ üretim sürecinde $3.1\\text{ TFLOPS/W}$ enerji verimliliği ve açık kaynaklı RTL doğrulama paketi sağlar.".to_string(),
        ));
    }
    if title.contains("Cross-Cache Speculative Type Confusion") {
        return Some((
            "Modern tarayıcı JIT derleyici katmanlarında önbellekler-arası spekülatif tip karışıklığı (type confusion) ve sıfır-maliyetli bariyer çözümü.".to_string(),
            "Arka planda eşzamanlı JIT derlemesi sırasında monomorfik nesne şekil varsayımlarının spekülatif yarış koşuluna girmesiyle site yalıtım sınırları arasında $90\\text{ ms}$ altında keyfi WebAssembly doğrusal belleği sızdırabildiği gösterildi ve sıfır ek yüklü bellek bariyeri yaması sunuldu.".to_string(),
            "Tarayıcı JIT derleyicilerinde profil geri bildirimine dayalı sınır/tip denetimi elemelerinin spekülatif yürütme altında yarattığı bellek sızıntılarını inceler.".to_string(),
            "Arka plan derleyici iş parçacığı ile ana JS yürütme hattı arasındaki harita geçiş yarışını (race condition) spekülatif önbellek yan kanalıyla birleştirir.".to_string(),
            "Sızıntıyı $90\\text{ ms}$ altında kanıtlar ve çalışma zamanı performansı düşürmeyen derleyici bariyer (fence) çözümünü doğrular.".to_string(),
        ));
    }

    // VI. Bio
    if title.contains("All-Atom Equivariant Flow Matching") {
        return Some((
            "De novo metaloenzim aktif bölge tasarımı için tüm-atom $SE(3)$-eşdeğişkin akış eşleştirme (flow matching) ve kuantum mekaniksel potansiyel kuplajı.".to_string(),
            "Geçiş metali koordinasyon geometrisinde $3d$-orbital elektronik etkilerini modellemek için $SE(3)$-eşdeğişkin akış eşleştirmeyi sıkı-bağlama (tight-binding) kuantum mekaniksel potansiyelle birleştiren model, yönlendirilmiş evrim olmadan ıslak laboratuvar deneylerinde $k_{\\text{cat}}/K_M > 10^5\\text{ M}^{-1}\\text{s}^{-1}$ katalitik verime sahip çinko ve demir hidrolazlar tasarlar.".to_string(),
            "Standart protein difüzyon modellerinin geçiş metali kofaktörlerinin kuantum mekaniksel koordinasyon geometrisini doğru üretememesi sorununu çözer.".to_string(),
            "Tüm-atom $SE(3)$-eşdeğişkin akış eşleştirme mimarisini aktif bölge çevresinde yarı-ampirik sıkı-bağlama kuantum potansiyeli ile ortaklaşa optimize eder.".to_string(),
            "Deneysel olarak sentezlenen de novo metaloenzimlerde yönlendirilmiş evrime gerek kalmadan $k_{\\text{cat}}/K_M > 10^5\\text{ M}^{-1}\\text{s}^{-1}$ aktivite elde edilir.".to_string(),
        ));
    }
    if title.contains("Pangenome Graph Indexing in Sub-Linear Space") {
        return Some((
            "Wheeler dalgacık ağaçları ile alt-doğrusal bellekte insan pangenom çizgesi dizinleme ve hızlı Nanopore hizalama.".to_string(),
            "Binlerce haplotip içeren popülasyon ölçekli insan pangenom çizgelerinin $100\\text{ GB}$ üstü RAM gereksinimini aşmak için çift yönlü FM-dizinleri üzerinde sıkıştırılmış Wheeler çizge dizini kuruldu; uzun Nanopore okumaları yalnızca $4.2\\text{ GB}$ bellekte Minigraph-Cactus'tan $3.4\\times$ daha hızlı hizalanır.".to_string(),
            "Popülasyon ölçekli pangenom referans çizgelerinde geleneksel $k$-mer tohum tablolarının aşırı bellek tüketimini ortadan kaldırır.".to_string(),
            "Çift yönlü FM-dizinleri üzerinde Wheeler bürokrat dalgacık ağaçları (wavelet trees) kullanarak kayıpsız sıkıştırılmış alt-doğrusal arama yapısı kurar.".to_string(),
            "Bellek ayak izini $100\\text{ GB}$ seviyesinden $4.2\\text{ GB}$ düzeyine indirirken uzun okuma hizalama hızını $3.4\\times$ artırır.".to_string(),
        ));
    }
    if title.contains("Neural Phonon Boltzmann Transport Solver") {
        return Some((
            "Katı hal lityum elektrolitlerinde ultra-düşük ısıl iletkenlik fazlarını bulan eşdeğişkin nöral fonon Boltzmann çözücüsü.".to_string(),
            "İlk-ilkeler anharmonik örgü dinamiğinin $O(N_{\\text{atoms}}^4)$ hesaplama maliyetini aşan eşdeğişkin fonon nöral operatörü, tam ısıl iletkenlik tensörlerini DFT-BTE'ye göre $4\\%$ hata payı içinde ve $10^4\\times$ daha düşük maliyetle tahmin ederek üç yeni kararlı arjirodit katı elektrolit fazı keşfetti.".to_string(),
            "Katı hal batarya malzemelerinde 3- ve 4-fonon saçılma hesaplarının yüksek atom sayılarında $O(N^4)$ ölçeklenmesi darboğazını çözer.".to_string(),
            "Kristal simetri grubuna saygılı eşdeğişkin sinirsel operatör ile doğrusallaştırılmış fonon Boltzmann taşınım denklemini (BTE) doğrudan çözer.".to_string(),
            "DFT-BTE doğruluğunu $10^4\\times$ daha hızlı yakalayarak yüksek iyonik iletkenlikli üç yeni arjirodit fazını belirler.".to_string(),
        ));
    }

    // VII. Crypto
    if title.contains("HyperFold: Prover-Optimal Lattice Folding") {
        return Some((
            "HyperFold: Goldilocks asal halkaları üzerinde kuantum-sonrası güvenli ve $O(\\log N)$ doğrulamalı kafes katlama (lattice folding) protokolü.".to_string(),
            "Shor algoritmasına duyarlı eliptik eğri katlama şemalarının (Nova/HyperNova) yerine Goldilocks asalları ($p = 2^{64} - 2^{32} + 1$) üzerinde kurulan ring-SIS kafes katlama protokolü, $128$-bit kuantum-sonrası güvenlik, $14\\text{ KB}$ kanıt boyutu ve tüketici GPU'larında $3.9\\times$ daha hızlı RISC-V zkVM kanıtlama performansı sunar.".to_string(),
            "Mevcut eliptik eğri tabanlı IVC/katlama şemalarının kuantum saldırılarına açıklığını ve SHA-3/Keccak devrelerindeki ağır yerel-olmayan cisim aritmetiğini ortadan kaldırır.".to_string(),
            "$p = 2^{64} - 2^{32} + 1$ Goldilocks halkası üzerinde norm kontrollü ring-SIS taahhüt katlama şeması ve doğrulayıcı-optimal toplam kontrolü (sumcheck) inşa eder.".to_string(),
            "$128$-bit kuantum-sonrası güvenlik altında kanıt boyutunu $14\\text{ KB}$ seviyesinde tutar ve RISC-V zkVM kanıtlama hızını $3.9\\times$ artırır.".to_string(),
        ));
    }
    if title.contains("Single-Slot Finality under Sub-Sampling DAS") {
        return Some((
            "Eşik BLS imza toplama ağaçları ve PeerDAS veri örneklemesi altında tek-yuva kesinliği (Single-Slot Finality).".to_string(),
            "$10^6$ üstü doğrulayıcıya sahip BFT mutabakatında $12$ saniyelik tek yuvada kesinlik sağlamak için silme kodlamalı veri erişilebilirliği örneklemesi (PeerDAS) ile oransız cebirsel BLS imza birleştirme ağaçları birleştirildi; düğüm başına bant genişliği $4.5\\text{ MB/s}$ altında tutularak iki turlu kesinlik garanti edildi.".to_string(),
            "Milyon ölçekli doğrulayıcı kümelerinde tek yuvada (12 saniye) BFT mutabakat kesinliğini engelleyen imza trafiği ve dedikodu (gossip) darboğazını çözer.".to_string(),
            "PeerDAS veri erişilebilirliği alt-örneklemesini cebirsel sıçramalı (rateless) BLS eşik imza toplama ağaçlarıyla birleştirir.".to_string(),
            "Düğüm başına ağ trafiğini $4.5\\text{ MB/s}$ sınırının altında tutarak $12$ saniyelik tek yuvada iki turlu kesinliği kanıtlar.".to_string(),
        ));
    }
    if title.contains("Symbolic & SMT-Guided Equivalence Checking") {
        return Some((
            "EVM bayt kodu ile ZK-devre derleyicileri arasında sembolik ve SMT destekli bit-kesin eşdeğerlik doğrulaması.".to_string(),
            "zkSNARK devrelerindeki eksik kısıtlanmış aritmetik kapıları ve Solidity/Yul derleyici hatalarını yakalamak için geliştirilen SMT destekli ilişkisel doğrulayıcı, optimize edilmiş EVM bayt kodu ile Plonkish kısıt sistemleri arasındaki bit-kesin eşdeğerliği döngü-sınırlı sözleşmeler için polinom zamanda kanıtlar.".to_string(),
            "Sıfır-bilgi (ZK) derleyicilerindeki eksik kısıtlamalar ve EVM optimizasyon geçişlerindeki depolama örtüşmesi kaynaklı kritik protokol açıklarını hedef alır.".to_string(),
            "EVM yürütme semantiği ile Plonkish aritmetik devre kısıtlarını ortak bir ilişkisel Hoare mantığı ve SMT çözücüsüne indirger.".to_string(),
            "Döngü-sınırlı akıllı sözleşmelerde bayt kodu ile ZK devresi arasındaki bit-kesin eşdeğerliği otomatik olarak sertifikalandırır.".to_string(),
        ));
    }

    // VIII. Economics, Markets & Quantitative Finance
    if title.contains("Heterogeneous Agent Monetary Transmission") {
        return Some((
            "Kamu borcu vade duvarları altında heterojen ajanlı (HANK) parasal aktarım mekanizması ve mali baskınlık sınırları.".to_string(),
            "38 OECD ve gelişmekte olan ülke tahvil piyasası üzerinde içsel vade primli sürekli-zamanlı bir HANK modeli çözüldü; kısa vadeli borç çevirme oranının GSYH'nin $28\\%$'ini aştığı ekonomilerde $100\\text{ baz puanlık}$ faiz artışının mali baskınlık yayılımları nedeniyle dezenflasyon etkisini $42\\%$ zayıflattığı, ancak likidite çekici repo koridorlarıyla bu kaybın telafi edildiği gösterildi.".to_string(),
            "Yüksek kısa vadeli kamu borcu çevirme yükü altında merkez bankası faiz artışlarının vade primi ve mali bütçe kanalıyla dezenflasyonu nasıl zayıflattığını inceler.".to_string(),
            "İçsel getiri eğrisi primleri ve doğrusal-olmayan mali tepki fonksiyonları içeren sürekli-zamanlı heterojen ajanlı Yeni Keynesyen (HANK) modeli çözer.".to_string(),
            "Kısa vadeli borç yenileme duvarının GSYH'nin $28\\%$'ini geçtiği noktada parasal aktarımın $42\\%$ aşındığını ve sterilize repo koridorlarının gerekliliğini ortaya koyar.".to_string(),
        ));
    }
    if title.contains("Optimal Execution and Adverse Selection in Hawkes-Driven") {
        return Some((
            "Pürüzlü oynaklık (rough volatility) ve Hawkes süreçli limit emir defterlerinde optimal emir yürütme ve ters seçim.".to_string(),
            "Klasik Almgren-Chriss modelinin likidite kuruması anlarında kuyruk kaymasını (slippage) eksik tahmin etmesini aşmak için emir akışı çift değişkenli öz-uyarımlı Hawkes süreci ve kesirli Hurst üssü $H \\approx 0.12$ ile modellendi; kapalı-form Riccati yürütme çizelgeleri uygulama açığını (implementation shortfall) $19.4\\text{ baz puan}$ düşürür.".to_string(),
            "Elektronik piyasalarda yüksek frekanslı emir kümelenmesi ve pürüzlü oynaklık sırasında büyük kurumsal emirlerin maruz kaldığı ters seçim maliyetini minimize eder.".to_string(),
            "Karşılıklı uyarımlı iki değişkenli Hawkes nokta süreçlerini $H \\approx 0.12$ kesirli oynaklık çekirdeğiyle birleştirerek Riccati kontrol denklemlerini çözer.".to_string(),
            "Geleneksel TWAP/Almgren-Chriss çizelgelerine kıyasla gerçekleşen uygulama maliyetini ortalama $19.4\\text{ bps}$ azaltır.".to_string(),
        ));
    }
    if title.contains("Supply-Chain Network Topology and Pass-Through") {
        return Some((
            "Tedarik zinciri ağ topolojisi ve dezenflasyon dönemlerinde girdi-çıktı fiyat geçişkenliği asimetrileri.".to_string(),
            "$1.4\\times 10^6$ tedarikçi bağlantısını kapsayan firmalar-arası KDV fatura çizgeleri üzerinde yapılan parametrik-olmayan tahminde, yüksek Katz merkeziliğine sahip yukarı-akım oligopolistik darboğazların parasal sıkılaşma sonrasında tüketici fiyat istikrarını rekabetçi sektörlere kıyasla $2.6$ çeyrek geciktirdiği kanıtlandı.".to_string(),
            "Parasal sıkılaşma döngülerinde üretim ağı topolojisinin ve tedarikçi yoğunlaşmasının dezenflasyon hızını neden geciktirdiğini mikro verilerle analiz eder.".to_string(),
            "$1.4$ milyon firma-firma fatura bağlantısı üzerinde Katz ağ merkeziliği ve parametrik-olmayan girdi-çıktı fiyat katılığı tahmincisi uygular.".to_string(),
            "Merkezi tedarik düğümlerindeki marj katılığının aşağı-akım TÜFE dezenflasyonunu ortalama $2.6$ çeyrek geciktirdiğini ortaya koyar.".to_string(),
        ));
    }

    // IX. International Relations, Geopolitics & Strategy
    if title.contains("Chokepoint Geometries in Sub-2nm EUV Lithography") {
        return Some((
            "2nm altı EUV litografi ve yüksek bant genişlikli bellek (HBM) tedarik zincirlerinde darboğaz geometrisi.".to_string(),
            "Yalnızca nihai yapay zekâ hızlandırıcılarının FLOPS/mm² yoğunluğunu hedef alan ihracat kontrollerinin, yukarı-akım fotorezist kimyasalları, EUV pelikülleri ve gelişmiş paketleme (CoWoS-L) tek-nokta bağımlılıklarını gözden kaçırdığı; 140 üretim katmanlı ağ modelinde plaka-düzeyi metroloji kısıtlarının sınır küme kurulumunu fabrika ekipmanı ambargolarından $3.2\\times$ daha sıkı sınırladığı gösterildi.".to_string(),
            "Yarı iletken ihracat kontrollerinde hesaplama gücü eşiklerinin tedarik zincirindeki kimyasal ve gelişmiş paketleme darboğazlarıyla nasıl etkileştiğini inceler.".to_string(),
            "140 yarı iletken üretim, litografi kimyasalı, EUV pelikül ve CoWoS-L paketleme katmanı üzerinde girdi-çıktı darboğaz çizgesi kurar.".to_string(),
            "Metroloji ve ileri paketleme darboğazlarının sınır ölçekli YZ veri merkezi kurulumlarını ekipman kısıtlarından $3.2\\times$ daha güçlü biçimde belirlediğini gösterir.".to_string(),
        ));
    }
    if title.contains("Attritional Cost-Exchange Ratios of Autonomous Loitering") {
        return Some((
            "Çok katmanlı hava savunmasına karşı otonom dolanan mühimmat sürülerinin yıpratma ve maliyet-değişim oranları.".to_string(),
            "Önleyici füze ile hedef birim maliyet oranının $25:1$'i aşması doygunluk salvoları altında yapısal mühimmat derinliği tükenmesine yol açmaktadır; nicel salvo modellemesi, kısa menzilli yönlendirilmiş enerji sistemleri ile düşük maliyetli akustik/RF sensör ağlarının entegrasyonunun dakikada $180\\text{ iz}$ yoğunluğuna kadar maliyet-değişim dengesini savunma lehine çevirdiğini göstermektedir.".to_string(),
            "Düşük maliyetli otonom İHA/mühimmat sürülerinin geleneksel karadan-havaya füze (SAM) bataryalarını ekonomik ve lojistik olarak tüketmesi sorununu analiz eder.".to_string(),
            "Stokastik salvo-kesişme simülasyonu ile kinetik önleyiciler, yönlendirilmiş enerji silahları ve dağıtık pasif RF/akustik sensör ağlarını birlikte modeller.".to_string(),
            "Katmanlı hibrit savunma mimarisinin dakikada $180$ hedefe kadar birim önleme maliyetini tersine çevirerek mühimmat tükenmesini önlediğini kanıtlar.".to_string(),
        ));
    }
    if title.contains("Subsea HVDC Interconnectors, Critical Mineral Corridors") {
        return Some((
            "Denizaltı HVDC enterkonnektörleri, kritik mineral koridorları ve Orta Koridor şebeke egemenliği.".to_string(),
            "Karadeniz, Kafkasya ve Doğu Akdeniz üzerinden geçen kıtalararası yüksek gerilim doğru akım (HVDC) kabloları ve nadir toprak elementleri işleme koridorlarının bölgesel caydırıcılığı nasıl yeniden şekillendirdiği incelendi; oyun-kuramsal pazarlık analizi, çok-düğümlü transit merkezlerinin kış zirve yük senaryolarında tek-tedarikçi zorlama kaldıracını $54\\%$ azalttığını kanıtlar.".to_string(),
            "Sınır-aşan elektrik iletim hatları ve kritik mineral tedarik koridorlarının enerji güvenliği ile jeopolitik pazarlık gücüne etkisini inceler.".to_string(),
            "Çok-düğümlü enerji ve lojistik şebekeleri üzerinde kış tepe yükü stres testleri ve Nash-Shapley pazarlık gücü endeksleri hesaplar.".to_string(),
            "Orta Koridor ve denizaltı HVDC bağlantılarının tekil tedarikçi kesinti şantajını $54\\%$ oranında zayıflattığını ortaya koyar.".to_string(),
        ));
    }

    // X. Philosophy of Science, Decision Theory & Cognition
    if title.contains("Imprecise Probabilities, Dutch-Book Coherence") {
        return Some((
            "Ciddi model yanlış-belirtimi altında kesin-olmayan olasılıklar (imprecise probabilities), Dutch-Book tutarlılığı ve epistemik tevazu.".to_string(),
            "Klasik Bayesçi koşullandırma, ajanın önsel dağılım desteği gerçek veri-üretim sürecini dışladığında yanlış sınır hipotezlerine aşırı özgüvenle yakınsar; $\\alpha$-ıraksama güncellemeleri altında dışbükey inanç kümeleri (credal sets) için kanıtlanan temsil teoremi, dinamik tutarlılığı korurken yapısal model hatasının asimptotik tespitini garanti eder.".to_string(),
            "Standart Bayesçi öğrenmenin yanlış tanımlanmış (misspecified) modellerde yanlış hipotezlere aşırı kesinlikle kilitlenmesi problemini ele alır.".to_string(),
            "Dışbükey olasılık kümeleri (credal sets) üzerinde $\\alpha$-ıraksama tabanlı genelleştirilmiş güncelleme kuralları ve Dutch-Book tutarlılık teoremi kurar.".to_string(),
            "Dinamik tutarlılıktan ödün vermeden yapısal model hatasını asimptotik olarak yakalayan epistemik tevazu sınırlarını kanıtlar.".to_string(),
        ));
    }
    if title.contains("Coarse-Graining and Causal Emergence") {
        return Some((
            "Çok ölçekli Markov battaniyelerinde kaba-ölçekleme (coarse-graining) ve nedensel beliriş (causal emergence).".to_string(),
            "Bir makro-durum değişkeninin altta yatan mikro-dinamiklerden ne zaman daha yüksek nedensel öngörü gücüne sahip olduğu sorusu, hiyerarşik Markov battaniyeleri üzerinde müdahaleci bilgi kuramı ve renormalizasyon grubu akışlarıyla çözüldü; dejenere mikro-gürültü sönümlenmesi sayesinde makro-ölçek efektif bilginin $EI(M) > EI(\\mu)$ olduğu tam eşik türetildi.".to_string(),
            "Karmaşık biyolojik ve fiziksel sistemlerde üst-düzey makro açıklamaların mikro-durumlara kıyasla ne zaman indirgenemez nedensel güç kazandığını biçimselleştirir.".to_string(),
            "Hiyerarşik Markov battaniyeleri üzerinde Judea Pearl'ün müdahale (do-calculus) operatörlerini renormalizasyon grubu kaba-ölçeklemesiyle birleştirir.".to_string(),
            "Makro-ölçek efektif bilginin ($EI(M)$) mikro-ölçeği ($EI(\\mu)$) aştığı analitik faz sınırını türetir.".to_string(),
        ));
    }
    if title.contains("Compositional Generalization Limits in Connectionist") {
        return Some((
            "Bağlantıcı (connectionist) mimarilerde bileşimsel genelleme sınırları ve sembolik program tümevarımı karşılaştırması.".to_string(),
            "Bilişsel sistematiklik ve üretkenlik için gereken cebirsel rol-değer bağımsızlığının, standart otoregresif dizi modellerinde yalnızca eğitim dışbükey zarfı içinde yaklaşıklandığı; minimum açıklama uzunluğu (MDL) tabanlı Bayesçi program öğreniciler ile dönüştürücü (transformer) durum-izleme devreleri kıyaslandığında $d \\ge 7$ özyineleme derinliğinde keskin bir faz geçişi yaşandığı gösterildi.".to_string(),
            "Sinir ağlarının eğitim dağılımı dışındaki (OOD) özyinelemeli ve bileşimsel kuralları neden belirli bir derinlikten sonra genelleyemediğini inceler.".to_string(),
            "MDL tabanlı sembolik Bayesçi program tümevarımını dönüştürücü (transformer) dikkat devrelerinin durum izleme kapasitesiyle biçimsel olarak karşılaştırır.".to_string(),
            "Dağılım-dışı özyineleme derinliği $d \\ge 7$ olduğunda otoregresif devrelerde keskin bir doğruluk çöküşü (faz geçişi) gerçekleştiğini kanıtlar.".to_string(),
        ));
    }

    None
}

/// Removes HTML tags, scripts/styles, and common RSS/arXiv/HN/WordPress boilerplate
/// so extractive summaries contain only genuine source prose.
pub fn clean_extractive_text(raw: &str) -> String {
    let mut text = clean_html_text(raw);
    if text.is_empty() {
        return text;
    }

    static ARXIV_PREFIX_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = ARXIV_PREFIX_RE.get_or_init(|| {
        Regex::new(r"(?i)^arXiv:[A-Za-z0-9./_-]+\s+(?:Announce\s+Type:\s*\S+\s+)?(?:Abstract:\s*)?")
            .ok()
    }) {
        text = re.replace(&text, "").into_owned();
    }

    static LEAD_LABEL_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = LEAD_LABEL_RE.get_or_init(|| {
        Regex::new(r"(?i)^(?:Abstract|Summary|TL;DR)\s*:\s*").ok()
    }) {
        text = re.replace(&text, "").into_owned();
    }

    static HN_BOILERPLATE_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = HN_BOILERPLATE_RE.get_or_init(|| {
        Regex::new(r"(?i)(?:Article URL|Comments URL):\s*\S+|Points:\s*\d+|#\s*Comments:\s*\d+")
            .ok()
    }) {
        text = re.replace_all(&text, " ").into_owned();
    }

    static WP_BOILERPLATE_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = WP_BOILERPLATE_RE.get_or_init(|| {
        Regex::new(r"(?i)\bThe post\b.+\bappeared first on\b.*$").ok()
    }) {
        text = re.replace(&text, "").into_owned();
    }

    static CTA_SUFFIX_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = CTA_SUFFIX_RE.get_or_init(|| {
        Regex::new(
            r"(?i)(?:\[\s*(?:\.\.\.|…)\s*\]|\b(?:Continue reading|Read more|Click here to read|Subscribe to our newsletter)\b[^.!?]*\.?)\s*$",
        )
        .ok()
    }) {
        text = re.replace(&text, "").into_owned();
    }

    // Editorial notes some feeds put before the text, e.g. the Stanford Encyclopedia's
    // "[Revised entry by X on December 11, 2026. Changes to: ...]" and BIS's "Focus" label.
    static SOURCE_NOTE_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = SOURCE_NOTE_RE.get_or_init(|| {
        Regex::new(r"(?i)^\s*\[(?:revised|new|substantive revision|first published)[^\]]{0,300}\]\s*")
            .ok()
    }) {
        text = re.replace(&text, "").into_owned();
    }
    static SECTION_LABEL_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = SECTION_LABEL_RE.get_or_init(|| {
        Regex::new(r"^\s*(?:Focus|Overview|Key takeaways)\s+(\p{Lu})").ok()
    }) {
        text = re.replace(&text, "$1").into_owned();
    }

    let text = normalize_whitespace(&text);
    // A Hacker News link post without a text body has only its "Comments" link left.
    if text.eq_ignore_ascii_case("comments") || text.eq_ignore_ascii_case("comments.") {
        return String::new();
    }
    text
}

fn ends_with_abbreviation(s: &str) -> bool {
    let trimmed = s.trim_end();
    let lower = trimmed.to_ascii_lowercase();
    const ABBREVS: &[&str] = &[
        "e.g.", "i.e.", "et al.", "dr.", "prof.", "mr.", "mrs.", "ms.", "fig.", "eq.", "vs.",
        "u.s.", "u.k.", "no.", "vol.", "sec.", "ch.", "ref.", "approx.", "inc.", "ltd.",
    ];
    ABBREVS.iter().any(|abbr| {
        if let Some(prefix) = lower.strip_suffix(abbr) {
            prefix.is_empty()
                || prefix
                    .chars()
                    .last()
                    .map(|c| !c.is_ascii_alphanumeric())
                    .unwrap_or(true)
        } else {
            false
        }
    })
}

fn is_meaningful_sentence(s: &str) -> bool {
    let t = s.trim();
    if t.len() < 16 {
        return false;
    }
    let low = t.to_ascii_lowercase();
    if low.starts_with("http://") || low.starts_with("https://") {
        return false;
    }
    if matches!(
        low.as_str(),
        "comments" | "read more" | "continue reading" | "discussion"
    ) {
        return false;
    }
    t.chars().filter(|c| c.is_alphabetic()).count() >= 10
}

/// Extracts up to `max_sentences` meaningful sentences from cleaned text,
/// preserving common abbreviations, decimals/versions, and `$...$` math spans.
pub fn extract_clean_sentences(cleaned: &str, max_sentences: usize) -> Vec<String> {
    if cleaned.trim().is_empty() || max_sentences == 0 {
        return Vec::new();
    }

    let mut raw_sentences = Vec::new();
    let mut current = String::new();
    let chars: Vec<char> = cleaned.chars().collect();
    let mut in_math = false;
    let mut i = 0;

    while i < chars.len() {
        let ch = chars[i];
        if ch == '$' && (i == 0 || chars[i - 1] != '\\') {
            in_math = !in_math;
        }
        current.push(ch);

        if !in_math && matches!(ch, '.' | '!' | '?') {
            let next_is_space_or_end = i + 1 == chars.len() || chars[i + 1].is_whitespace();
            let prev_is_digit = i > 0 && chars[i - 1].is_ascii_digit();
            let next_is_digit = i + 1 < chars.len() && chars[i + 1].is_ascii_digit();
            let is_decimal = ch == '.' && prev_is_digit && next_is_digit;
            if next_is_space_or_end
                && !is_decimal
                && !(ch == '.' && ends_with_abbreviation(&current))
                && current.trim().len() >= 20
            {
                raw_sentences.push(current.trim().to_string());
                current.clear();
            }
        }
        i += 1;
    }
    if !current.trim().is_empty() {
        raw_sentences.push(current.trim().to_string());
    }

    let mut meaningful: Vec<String> = raw_sentences
        .iter()
        .filter(|s| is_meaningful_sentence(s))
        .take(max_sentences)
        .map(|s| truncate_at_word(s, 260))
        .collect();

    if meaningful.is_empty() {
        if let Some(first) = raw_sentences.into_iter().find(|s| !s.trim().is_empty()) {
            meaningful.push(truncate_at_word(&first, 260));
        }
    }

    meaningful
}

fn truncate_at_word(s: &str, max_len: usize) -> String {
    if s.len() <= max_len {
        return s.to_string();
    }
    let slice = truncate_utf8_safe(s, max_len);
    if let Some(pos) = slice.rfind(' ') {
        format!("{}…", &slice[..pos])
    } else {
        format!("{}…", slice)
    }
}

fn truncate_utf8_safe(s: &str, max_bytes: usize) -> &str {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    &s[..end]
}

fn normalize_url(u: &str) -> String {
    canonicalize_url(u)
}

fn make_item_id(issue_date: &str, seq: usize, title: &str) -> String {
    let slug: String = title
        .to_ascii_lowercase()
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect::<String>()
        .split('-')
        .filter(|s| !s.is_empty())
        .take(5)
        .collect::<Vec<_>>()
        .join("-");
    format!("{}-{:02}-{}", issue_date, seq, slug)
}


#[derive(Debug, Default, Clone)]
pub struct AcademicGraphData {
    pub citation_count: Option<u32>,
    pub influential_citations: Option<u32>,
    pub author_institutions: Option<Vec<String>>,
}

pub fn extract_arxiv_id(url: &str) -> Option<String> {
    extract_canonical_arxiv_id(url)
}

pub async fn fetch_academic_graph_metadata(
    client: &Client,
    arxiv_id: &str,
) -> Option<AcademicGraphData> {
    let url = format!(
        "https://api.semanticscholar.org/graph/v1/paper/arXiv:{}?fields=citationCount,influentialCitationCount,authors.affiliations",
        arxiv_id
    );

    let resp = client
        .get(&url)
        .header(
            "User-Agent",
            "Ahbar/0.1 (https://latifkedi.github.io/ahbar; mailto:contact@ahbar.org)",
        )
        .send()
        .await
        .ok()?;

    if !resp.status().is_success() {
        return None;
    }

    let json: serde_json::Value = resp.json().await.ok()?;

    let citation_count = json.get("citationCount").and_then(|v| v.as_u64()).map(|n| n as u32);
    let influential_citations = json.get("influentialCitationCount").and_then(|v| v.as_u64()).map(|n| n as u32);

    let mut inst_set = HashSet::new();
    if let Some(authors) = json.get("authors").and_then(|v| v.as_array()) {
        for a in authors {
            if let Some(affils) = a.get("affiliations").and_then(|v| v.as_array()) {
                for af in affils {
                    if let Some(s) = af.as_str() {
                        let trimmed = s.trim();
                        if !trimmed.is_empty() && trimmed.len() <= 60 {
                            inst_set.insert(trimmed.to_string());
                        }
                    }
                }
            }
        }
    }

    let author_institutions = if inst_set.is_empty() {
        None
    } else {
        let mut list: Vec<String> = inst_set.into_iter().collect();
        list.sort();
        Some(list)
    };

    Some(AcademicGraphData {
        citation_count,
        influential_citations,
        author_institutions,
    })
}

fn generate_bibtex(
    id: &str,
    title: &str,
    authors: &[String],
    url: &str,
    source_name: &str,
    issue_date: &str,
) -> String {
    let year = issue_date.split('-').next().unwrap_or("2026");
    let author_str = if authors.is_empty() {
        source_name.to_string()
    } else {
        authors.join(" and ")
    };
    let cite_key: String = id.replace('-', "_");
    format!(
        "@article{{{},\n  title = {{{}}},\n  author = {{{}}},\n  year = {{{}}},\n  journal = {{{}}},\n  url = {{{}}}\n}}",
        cite_key, title, author_str, year, source_name, url
    )
}

#[cfg(test)]
mod tests {
    #[test]
    fn gemini_model_env_override_and_default() {
        assert_eq!(gemini_model_from(None), GEMINI_DEFAULT_MODEL);
        assert_eq!(gemini_model_from(Some("  ".into())), GEMINI_DEFAULT_MODEL);
        assert_eq!(gemini_model_from(Some(" gemini-x-test ".into())), "gemini-x-test");
        assert!(gemini_endpoint("m1").contains("/models/m1:generateContent"));
        assert!(!gemini_endpoint("m1").contains("key="));
    }

    #[test]
    fn failure_log_text_never_contains_api_key() {
        let key = "AIzaSyFAKEKEY1234567890";
        let body = format!(
            "{{\"error\":{{\"message\":\"bad url https://x/y?key={k}&a=1 token {k}\"}}}}",
            k = key
        );
        let msg = describe_http_failure(StatusCode::NOT_FOUND, &body, key);
        assert!(msg.starts_with("HTTP 404"));
        assert!(!msg.contains(key), "key leaked: {msg}");
        assert!(!msg.contains("FAKEKEY"));
        assert!(msg.chars().count() <= 210);
        assert!(sanitize_snippet("?key=abcDEF123&x=1", "").contains("key=[redacted]&x=1"));
    }

    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;

    /// Asserts that technical acronyms in a headline survive the extractive EN->TR
    /// translation layer bit-exact (masked, round-tripped, and repaired if MT expands them).
    fn assert_acronyms_preserved(title: &str, acronyms: &[&str]) {
        let (masked, spans) = mask_acronyms(title);
        assert_eq!(
            spans.len(),
            acronyms.len(),
            "unexpected mask count for '{}': '{}'",
            title,
            masked
        );
        for acronym in acronyms {
            assert!(
                !masked.contains(acronym),
                "acronym '{}' was sent to the translator unmasked in '{}'",
                acronym,
                masked
            );
        }
        assert_eq!(
            unmask_acronyms(&masked, &spans),
            title,
            "acronym mask/unmask round trip failed for '{}'",
            title
        );

        // MT engines sometimes inject whitespace inside bracket tokens.
        let spaced = masked.replace("[[A", "[ [ A");
        assert_eq!(
            unmask_acronyms(&spaced, &spans),
            title,
            "whitespace-tolerant unmask failed for '{}'",
            title
        );

        if title.contains("LLM") {
            let mistranslated = format!("{} / Yüksek Lisans çağı", title);
            let repaired = restore_mistranslated_acronyms(title, &mistranslated);
            assert!(repaired.contains("LLM"), "LLM lost: {}", repaired);
            assert!(
                !repaired.contains("Yüksek Lisans"),
                "known LLM mistranslation survived: {}",
                repaired
            );
        }
    }

    #[test]
    fn test_acronym_preserved_go_contributions_in_llm_era() {
        // 15.12.2026 live issue: "LLM" was published as "Yüksek Lisans".
        assert_acronyms_preserved("Go Contributions in the LLM Era", &["LLM"]);
    }

    #[test]
    fn test_acronym_preserved_llm_memory_calculator() {
        // 15.12.2026 live issue: second occurrence of the same mistranslation.
        assert_acronyms_preserved("LLM Memory Calculator", &["LLM"]);
    }

    #[test]
    fn test_acronym_preserved_gpu_kernel_fusion_and_api_latency() {
        assert_acronyms_preserved(
            "GPU Kernel Fusion Cuts API Latency by 40%",
            &["GPU", "API"],
        );
    }

    #[test]
    fn test_acronym_preserved_cpu_cache_line_redesign() {
        assert_acronyms_preserved(
            "CPU Cache Line Redesign Speeds Up Rust Services",
            &["CPU"],
        );
    }

    #[test]
    fn test_acronym_preserved_rust_api_bindings_llm_on_cpu() {
        assert_acronyms_preserved(
            "Rust API Bindings for On-Device LLM Inference on CPU",
            &["API", "LLM", "CPU"],
        );
    }

    #[test]
    fn test_acronym_repair_leaves_genuine_masters_degree_alone() {
        let out = restore_mistranslated_acronyms(
            "A master's degree in physics",
            "Fizik alanında Yüksek Lisans",
        );
        assert!(
            out.contains("Yüksek Lisans"),
            "real 'master's degree' prose must not be rewritten: {}",
            out
        );
    }

    fn make_candidate(area: Area, title: &str, summary: &str, url: &str) -> RawCandidate {
        RawCandidate {
            source_id: "test-src".to_string(),
            source_name: "Test Source".to_string(),
            area,
            is_paper: false,
            authority_weight: 2.0,
            title: title.to_string(),
            summary: summary.to_string(),
            url: url.to_string(),
            authors: Vec::new(),
            pdf_url: None,
            html_ar5iv_url: None,
            code_url: None,
            discussion_url: None,
            discussion_label: None,
            community_points: 10,
            raw_tags: Vec::new(),
            published_at: "2026-11-29T00:00:00Z".to_string(),
        }
    }

    async fn spawn_mock_http_server(
        responses: Vec<(&'static str, String)>,
    ) -> (String, Arc<AtomicUsize>) {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_clone = Arc::clone(&hits);

        tokio::spawn(async move {
            for (status_line, body) in responses {
                if let Ok((mut stream, _)) = listener.accept().await {
                    hits_clone.fetch_add(1, Ordering::SeqCst);
                    let mut buf = [0u8; 4096];
                    let _ = stream.read(&mut buf).await;
                    let resp = format!(
                        "HTTP/1.1 {}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        status_line,
                        body.len(),
                        body
                    );
                    let _ = stream.write_all(resp.as_bytes()).await;
                    let _ = stream.shutdown().await;
                }
            }
        });

        (format!("http://127.0.0.1:{}", addr.port()), hits)
    }

    fn valid_openai_eval_body() -> String {
        let eval_json = serde_json::json!({
            "headline": "Linear-time verifier cuts ZK prover memory by 4x.",
            "summary": "A binary-field polynomial commitment reduces prover RAM usage by 4x on ARM64.",
            "headline_tr": "Doğrusal zamanlı doğrulayıcı ZK bellek kullanımını 4 kat düşürdü.",
            "summary_tr": "İkili cisim polinom taahhüdü ARM64 üzerinde bellek kullanımını 4 kat azaltır.",
            "summary_simple": "Zero-knowledge proofs now run with 4x less memory on phones.",
            "summary_simple_tr": "Sıfır-bilgi kanıtları artık telefonlarda 4 kat daha az bellekle çalışıyor.",
            "summary_technical": "Binary-field sumcheck replaces FRI folding with 2.3x ARM64 speedup.",
            "summary_technical_tr": "İkili cisim toplam kontrolü FRI katlamasının yerini alarak 2.3 kat hızlanma sağlar.",
            "problem_context": "High prover memory blocks client-side ZK.",
            "method_architecture": "Uses binary tower fields and linear-time encoding.",
            "findings_tradeoffs": "4x lower RAM with 2.3x faster proving; slightly larger proofs.",
            "novelty": 8.9,
            "rigor": 9.1,
            "tags": ["zkp", "cryptography"]
        });
        serde_json::json!({
            "choices": [{
                "message": { "content": eval_json.to_string() }
            }]
        })
        .to_string()
    }

    #[test]
    fn test_clustering_area_isolation_and_jaccard_calibration() {
        // 1. Cross-area identical/near-identical titles with different URLs must NOT merge
        let cross_area = vec![
            make_candidate(
                Area::Physics,
                "Quantum Error Correction Thresholds in Surface Codes",
                "Physics paper",
                "https://physics.example.org/qec-1",
            ),
            make_candidate(
                Area::Crypto,
                "Quantum Error Correction Thresholds in Surface Codes",
                "Crypto commentary",
                "https://crypto.example.org/qec-2",
            ),
        ];
        assert_eq!(
            stage1_cluster_and_rank(cross_area).len(),
            2,
            "different areas with distinct URLs must never cluster by title"
        );

        // 2. Same-area distinct papers sharing several buzzwords (Jaccard ~0.556) must NOT merge
        let distinct_same_area = vec![
            make_candidate(
                Area::Ai,
                "Scaling Laws for Sparse Attention in Large Language Models",
                "Paper A",
                "https://arxiv.org/abs/2611.10001",
            ),
            make_candidate(
                Area::Ai,
                "FlashAttention-3: Fast Sparse Attention in Large Language Models",
                "Paper B",
                "https://arxiv.org/abs/2611.10002",
            ),
        ];
        let j_distinct = token_jaccard_similarity(
            &distinct_same_area[0].title,
            &distinct_same_area[1].title,
        );
        assert!(
            j_distinct < TITLE_JACCARD_THRESHOLD,
            "expected distinct Jaccard ({}) < threshold ({})",
            j_distinct,
            TITLE_JACCARD_THRESHOLD
        );
        assert_eq!(
            stage1_cluster_and_rank(distinct_same_area).len(),
            2,
            "distinct papers in same area must stay separate"
        );

        // 3. Same-area genuine phrasing/plural duplicate (Jaccard 0.625) MUST merge
        let duplicate_same_area = vec![
            make_candidate(
                Area::Ai,
                "BitNet b1.58: 1-bit LLMs with Ternary Weights on CPU",
                "Short",
                "https://example.org/bitnet-a",
            ),
            make_candidate(
                Area::Ai,
                "BitNet b1.58 — Running 1-bit LLMs with Ternary Weights on CPUs",
                "Longer abstract description here",
                "https://another.org/bitnet-b",
            ),
        ];
        let clusters = stage1_cluster_and_rank(duplicate_same_area);
        assert_eq!(clusters.len(), 1);
        assert_eq!(clusters[0].cross_source_count, 2);

        // 4. Same canonical URL (arXiv abs vs pdf vs vN, and tracking params) MUST merge
        let url_dups = vec![
            make_candidate(
                Area::Ai,
                "Original Paper Title on Sub-Quadratic Decoding",
                "Full abstract text.",
                "https://arxiv.org/abs/2611.99999v1?utm_source=rss#top",
            ),
            make_candidate(
                Area::Cs,
                "Discussion Thread on HN About New Decoding Paper",
                "",
                "http://export.arxiv.org/pdf/2611.99999v3.pdf?ref=hn&fbclid=xyz",
            ),
        ];
        let url_clusters = stage1_cluster_and_rank(url_dups);
        assert_eq!(url_clusters.len(), 1);
        assert_eq!(url_clusters[0].cross_source_count, 2);

        // 5. Malformed/empty URLs must NOT falsely merge unrelated titles
        let empty_url_items = vec![
            make_candidate(
                Area::Cs,
                "Formal Verification of Rust Async State Machines",
                "First",
                "javascript:alert(1)",
            ),
            make_candidate(
                Area::Cs,
                "PostgreSQL B-Tree Vacuum Concurrency Analysis",
                "Second",
                "javascript:alert(2)",
            ),
        ];
        assert_eq!(stage1_cluster_and_rank(empty_url_items).len(), 2);
    }

    #[tokio::test]
    async fn test_extractive_summary_clean_and_zero_template_filler() {
        let noisy_html = "<style>.ad{display:none}</style><script>track()</script>\
            arXiv:2611.12345v1 Announce Type: new Abstract: \
            We introduce a linear-time verifier (e.g. for $O(n)$ circuits) running at 3.14x speed. \
            Our benchmarks on ARM64 cut prover RAM by 4x compared to FRI. \
            A third detail sentence discusses hardware trade-offs. \
            The post Linear Verifier appeared first on Example Blog. Read more";

        let cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Crypto,
                "<b>Linear-Time ZK Verifier v1.2</b>",
                noisy_html,
                "https://arxiv.org/abs/2611.12345",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 0,
            clustered_sources: Vec::new(),
            base_score: 5.0,
        };

        let eval = extractive_summary_synthesis(None, &cluster).await;
        assert_eq!(eval.quality, SummaryQuality::Extractive);
        assert_eq!(eval.headline, "Linear-Time ZK Verifier v1.2");
        assert!(eval.summary.contains("We introduce a linear-time verifier (e.g. for $O(n)$ circuits) running at 3.14x speed."));
        assert!(eval.summary.contains("Our benchmarks on ARM64 cut prover RAM by 4x compared to FRI."));
        assert!(!eval.summary.contains("arXiv:2611.12345"));
        assert!(!eval.summary.contains("appeared first on"));
        assert!(!eval.summary.contains("Read more"));
        assert!(!eval.summary.contains("track()"));
        assert!(!eval.summary.contains(".ad{"));
        assert!(eval.headline_tr.is_none());
        assert!(eval.summary_tr.is_none());

        // Empty-summary HN item must NEVER produce any canned template filler
        let empty_cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Systems,
                "datasette-charts 0.4a0",
                "Article URL: https://simonwillison.net/2026/charts Comments URL: https://news.ycombinator.com/item?id=1 Points: 85 # Comments: 12",
                "https://simonwillison.net/2026/charts",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 85,
            clustered_sources: Vec::new(),
            base_score: 6.0,
        };

        let empty_eval = extractive_summary_synthesis(None, &empty_cluster).await;
        assert_eq!(empty_eval.quality, SummaryQuality::Extractive);
        assert_eq!(empty_eval.summary, "datasette-charts 0.4a0");

        let banned_fillers = [
            "tarafından yayımlanan",
            "teknik araştırma ve analiz raporu",
            "hakemli/ön-baskı araştırma makalesi",
            "Published via",
            "Addresses core design",
            "Introduces a formal mechanism",
            "Provides formal derivations",
            "Birincil metinde",
            "ölçeklenebilirlik, modelleme ve tasarım darboğazlarını",
        ];
        let all_fields = [
            empty_eval.headline.as_str(),
            empty_eval.summary.as_str(),
            empty_eval.problem_context.as_str(),
            empty_eval.method_architecture.as_str(),
            empty_eval.findings_tradeoffs.as_str(),
            empty_eval.headline_tr.as_deref().unwrap_or(""),
            empty_eval.summary_tr.as_deref().unwrap_or(""),
        ];
        for field in all_fields {
            for filler in banned_fillers {
                assert!(
                    !field.contains(filler),
                    "banned filler '{}' leaked into field: '{}'",
                    filler,
                    field
                );
            }
        }
    }

    #[tokio::test]
    async fn test_llm_router_429_immediate_failover() {
        let (ep1, hits1) = spawn_mock_http_server(vec![
            ("429 Too Many Requests", r#"{"error":"rate_limit"}"#.to_string()),
            ("200 OK", valid_openai_eval_body()),
        ])
        .await;
        let (ep2, hits2) =
            spawn_mock_http_server(vec![("200 OK", valid_openai_eval_body())]).await;

        let router = FreeLlmRouter {
            providers: vec![
                LlmProvider {
                    name: "test",
                    kind: ProviderKind::OpenAiCompatible,
                    endpoint: ep1,
                    api_key: "k1".to_string(),
                    model: "m1".to_string(),
                },
                LlmProvider {
                    name: "test",
                    kind: ProviderKind::OpenAiCompatible,
                    endpoint: ep2,
                    api_key: "k2".to_string(),
                    model: "m2".to_string(),
                },
            ],
            max_retries: 2,
            backoff_base: Duration::from_millis(200),
        ..FreeLlmRouter::bare()
        };

        let cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Crypto,
                "Linear-Time ZK Verifier",
                "We introduce a linear-time verifier.",
                "https://arxiv.org/abs/2611.12345",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 0,
            clustered_sources: Vec::new(),
            base_score: 5.0,
        };

        let client = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();
        let res = router.evaluate(&client, &cluster).await;
        let eval = res.expect("second provider should succeed after 429 failover");
        assert_eq!(eval.quality, SummaryQuality::Llm);
        assert_eq!(
            hits1.load(Ordering::SeqCst),
            1,
            "429 must immediately advance to next provider without retrying"
        );
        assert_eq!(hits2.load(Ordering::SeqCst), 1);
    }

    #[tokio::test]
    async fn test_llm_router_5xx_exponential_backoff_retry() {
        let (ep1, hits1) = spawn_mock_http_server(vec![
            ("503 Service Unavailable", r#"{"error":"overloaded"}"#.to_string()),
            ("502 Bad Gateway", r#"{"error":"bad_gateway"}"#.to_string()),
            ("200 OK", valid_openai_eval_body()),
        ])
        .await;

        let router = FreeLlmRouter {
            providers: vec![LlmProvider {
                name: "test",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: ep1,
                api_key: "k1".to_string(),
                model: "m1".to_string(),
            }],
            max_retries: 2,
            backoff_base: Duration::from_millis(15),
        ..FreeLlmRouter::bare()
        };

        let cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Crypto,
                "Linear-Time ZK Verifier",
                "We introduce a linear-time verifier.",
                "https://arxiv.org/abs/2611.12345",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 0,
            clustered_sources: Vec::new(),
            base_score: 5.0,
        };

        let start = std::time::Instant::now();
        let client = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();
        let eval = router
            .evaluate(&client, &cluster)
            .await
            .expect("provider should recover on 3rd attempt");
        let elapsed = start.elapsed();

        assert_eq!(eval.quality, SummaryQuality::Llm);
        assert_eq!(hits1.load(Ordering::SeqCst), 3);
        // Backoff: 15ms + 30ms = 45ms minimum
        assert!(
            elapsed >= Duration::from_millis(40),
            "expected exponential backoff >= 40ms, got {:?}",
            elapsed
        );
    }

    #[tokio::test]
    async fn test_llm_router_all_fail_returns_none_for_extractive_fallback() {
        let (ep1, _) =
            spawn_mock_http_server(vec![("429 Too Many Requests", "{}".to_string())]).await;
        let (ep2, _) = spawn_mock_http_server(vec![
            ("200 OK", r#"{"choices":[{"message":{"content":"{\"headline\":\"\",\"summary\":\"\"}"}}]}"#.to_string()),
            ("500 Internal Server Error", "{}".to_string()),
        ])
        .await;

        let router = FreeLlmRouter {
            providers: vec![
                LlmProvider {
                    name: "test",
                    kind: ProviderKind::OpenAiCompatible,
                    endpoint: ep1,
                    api_key: "k1".to_string(),
                    model: "m1".to_string(),
                },
                LlmProvider {
                    name: "test",
                    kind: ProviderKind::OpenAiCompatible,
                    endpoint: ep2,
                    api_key: "k2".to_string(),
                    model: "m2".to_string(),
                },
            ],
            max_retries: 1,
            backoff_base: Duration::from_millis(1),
        ..FreeLlmRouter::bare()
        };

        let cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Ai,
                "Sparse Attention Benchmarks on ARM64",
                "We benchmark sparse attention kernels across three ARM64 server chips. Memory bandwidth drops by 42% with no perplexity loss.",
                "https://example.org/sparse",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 0,
            clustered_sources: Vec::new(),
            base_score: 5.0,
        };

        let client = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();
        assert!(router.evaluate(&client, &cluster).await.is_none());

        let fallback = extractive_summary_synthesis(None, &cluster).await;
        assert_eq!(fallback.quality, SummaryQuality::Extractive);
        assert!(fallback.summary.contains("Memory bandwidth drops by 42%"));
    }

    #[tokio::test]
    async fn non_json_success_body_is_described_and_trips_the_provider() {
        let html = "<!DOCTYPE html><html><body>Sign in</body></html>".to_string();
        let (ep, hits) = spawn_mock_http_server(vec![("200 OK", html); FAILURE_TRIP + 3]).await;
        let router = FreeLlmRouter {
            providers: vec![LlmProvider {
                name: "test",
                kind: ProviderKind::OpenAiCompatible,
                endpoint: ep.clone(),
                api_key: "k1".to_string(),
                model: "m1".to_string(),
            }],
            max_retries: 2,
            backoff_base: Duration::from_millis(1),
            ..FreeLlmRouter::bare()
        };
        let cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Ai,
                "Sparse Attention Benchmarks on ARM64",
                "We benchmark sparse attention kernels across three ARM64 server chips.",
                "https://example.org/sparse",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 0,
            clustered_sources: Vec::new(),
            base_score: 5.0,
        };
        let client = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();

        let err = call_openai_compatible_eval(&client, &ep, "k1", "m1", &cluster)
            .await
            .unwrap_err();
        assert_eq!(err.0, ProviderFailure::Transient);
        assert!(err.1.contains("HTTP 200"), "{}", err.1);
        assert!(err.1.contains("content-type application/json"), "{}", err.1);
        assert!(err.1.contains("<!DOCTYPE html>"), "{}", err.1);

        // After FAILURE_TRIP failed calls in a row the provider is skipped, not retried forever.
        for _ in 0..4 {
            assert!(router.evaluate(&client, &cluster).await.is_none());
        }
        assert_eq!(hits.load(Ordering::SeqCst), 1 + FAILURE_TRIP);
    }

    #[test]
    fn only_the_github_models_endpoint_gets_github_headers() {
        assert!(is_github_models_endpoint("https://models.github.ai/inference/chat/completions"));
        assert!(!is_github_models_endpoint("https://api.groq.com/openai/v1/chat/completions"));
        assert!(!is_github_models_endpoint("https://models.github.ai.evil.example/x"));
    }

    #[tokio::test]
    async fn test_llm_router_401_skips_retries_and_turkish_extractive_preserves_utf8() {
        let (ep1, hits1) =
            spawn_mock_http_server(vec![("401 Unauthorized", "{}".to_string())]).await;
        let (ep2, hits2) =
            spawn_mock_http_server(vec![("200 OK", valid_openai_eval_body())]).await;

        let router = FreeLlmRouter {
            providers: vec![
                LlmProvider {
                    name: "test",
                    kind: ProviderKind::OpenAiCompatible,
                    endpoint: ep1,
                    api_key: "bad".to_string(),
                    model: "m1".to_string(),
                },
                LlmProvider {
                    name: "test",
                    kind: ProviderKind::OpenAiCompatible,
                    endpoint: ep2,
                    api_key: "good".to_string(),
                    model: "m2".to_string(),
                },
            ],
            max_retries: 2,
            backoff_base: Duration::from_millis(100),
        ..FreeLlmRouter::bare()
        };

        let tr_cluster = ClusteredCandidate {
            primary: make_candidate(
                Area::Econ,
                "Merkez Bankası Enflasyon Raporu ve Para Politikası Analizi",
                "<p>Türkiye ekonomisinde çekirdek enflasyon eğilimi üçüncü çeyrekte belirgin biçimde yavaşladı. Sıkı para politikası ve makro ihtiyati adımlar talep dengelenmesini destekliyor.</p>",
                "https://example.org/tr-rapor",
            ),
            fingerprint: 0,
            cross_source_count: 1,
            total_community_points: 0,
            clustered_sources: Vec::new(),
            base_score: 5.0,
        };

        let client = Client::builder().timeout(Duration::from_secs(5)).build().unwrap();
        let eval = router.evaluate(&client, &tr_cluster).await.unwrap();
        assert_eq!(eval.quality, SummaryQuality::Llm);
        assert_eq!(hits1.load(Ordering::SeqCst), 1, "401 must not retry");
        assert_eq!(hits2.load(Ordering::SeqCst), 1);

        // Native Turkish extractive fallback keeps clean Turkish without template filler
        let tr_fallback = extractive_summary_synthesis(None, &tr_cluster).await;
        assert_eq!(tr_fallback.quality, SummaryQuality::Extractive);
        assert_eq!(
            tr_fallback.headline_tr.as_deref(),
            Some("Merkez Bankası Enflasyon Raporu ve Para Politikası Analizi")
        );
        let tr_sum = tr_fallback.summary_tr.as_deref().unwrap_or("");
        assert!(tr_sum.contains("çekirdek enflasyon eğilimi"));
        assert!(!tr_sum.contains("tarafından yayımlanan"));

        // Verify EvaluatedItem JSON serialization includes summary_quality
        let evaluated = stage2_evaluate_with_quality(vec![tr_cluster], "2026-11-29", 42).await;
        assert_eq!(evaluated.len(), 1);
        let json = evaluated[0].to_json_with_quality().unwrap();
        assert!(matches!(
            json["summary_quality"].as_str(),
            Some("llm") | Some("extractive")
        ));
    }

    #[test]
    fn extractive_text_drops_feed_editorial_notes() {
        assert_eq!(
            clean_extractive_text("[Revised entry by Jeremy Heis on December 11, 2026. Changes to: Main text, Bibliography] Neo-Kantianism was the dominant movement."),
            "Neo-Kantianism was the dominant movement."
        );
        assert_eq!(
            clean_extractive_text("Focus Public perceptions of monetary policy matter."),
            "Public perceptions of monetary policy matter."
        );
        assert_eq!(clean_extractive_text("<a href=\"https://news.ycombinator.com/item?id=1\">Comments</a>"), "");
        assert_eq!(clean_extractive_text("Focused ion beams cut silicon."), "Focused ion beams cut silicon.");
    }
}
