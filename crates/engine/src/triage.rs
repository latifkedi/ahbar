use crate::ingest::{clean_html_text, normalize_whitespace, RawCandidate};
use crate::llm::{llm_client, FreeLlmRouter, LlmEvalOutput, ENGINE_USER_AGENT};
use crate::translate::{is_likely_turkish, GtxTranslator};
use ahbar_shared::{
    canonicalize_url, compute_base_score, extract_canonical_arxiv_id,
    hamming_distance, is_sponsored_or_clickbait, normalize_tags, sanitize_and_validate_latex,
    simhash_64, token_jaccard_similarity, Area, ClusteredSource, ItemLinks, ItemMetrics, NewsItem,
    SummaryQuality, TechnicalDetail,
};
use regex::Regex;
use reqwest::Client;
use std::collections::{HashMap, HashSet};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Calibrated title Jaccard threshold (0.60–0.70 range): merges genuine phrasing/prefix
/// duplicates within the same area while keeping distinct sub-topic papers separate.
pub const TITLE_JACCARD_THRESHOLD: f64 = 0.62;
const SIMHASH_MAX_HAMMING: u32 = 6;
const SIMHASH_MIN_JACCARD: f64 = 0.55;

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

/// Ranking score. With a model's opinion: 55% base score, 25% novelty, 20% rigor. Without one,
/// nothing is invented: the opinion's 45% share falls back to the record's own base score, held
/// to the same 10-point ceiling a rating has, so both kinds of record stay comparable.
fn final_score(base: f64, novelty: Option<f64>, rigor: Option<f64>) -> f64 {
    let own = base.min(10.0);
    let score = base * 0.55 + novelty.unwrap_or(own) * 0.25 + rigor.unwrap_or(own) * 0.20;
    (score * 100.0).round() / 100.0
}

/// Network services stage 2 uses; tests point them at local servers.
pub struct Services {
    llm: Option<(Client, FreeLlmRouter)>,
    http: Option<Client>,
    translator: GtxTranslator,
    sample_texts: bool,
    /// Longest total wait for the translator and for citation counts. Both answer one record at a
    /// time and could otherwise outlast the time the workflow gives the build.
    translation_time: Duration,
    citation_time: Duration,
}

const TRANSLATION_TIME: Duration = Duration::from_secs(6 * 60);
const CITATION_TIME: Duration = Duration::from_secs(2 * 60);

/// Time a run may still spend waiting for one service.
struct TimeBudget {
    left: Duration,
    skipped: usize,
}

impl TimeBudget {
    fn new(left: Duration) -> Self {
        TimeBudget { left, skipped: 0 }
    }

    /// Waits for `work` as long as the budget lasts; `None` once it is used up.
    async fn spend<T>(&mut self, work: impl std::future::Future<Output = Option<T>>) -> Option<T> {
        if self.left.is_zero() {
            self.skipped += 1;
            return None;
        }
        let started = Instant::now();
        let result = tokio::time::timeout(self.left, work).await;
        self.left = self.left.saturating_sub(started.elapsed());
        if result.is_err() {
            self.left = Duration::ZERO;
            self.skipped += 1;
        }
        result.ok().flatten()
    }

    fn report(&self, service: &str) {
        if self.skipped > 0 {
            println!("::warning::{service} için ayrılan süre doldu; {} kayıt onsuz yayımlanıyor.", self.skipped);
        }
    }
}

impl Services {
    pub fn live() -> Self {
        Services {
            llm: llm_client().map(|c| (c, FreeLlmRouter::from_env())),
            http: Client::builder()
                .user_agent(ENGINE_USER_AGENT)
                .timeout(Duration::from_secs(18))
                .build()
                .ok(),
            translator: GtxTranslator::default(),
            sample_texts: false,
            translation_time: TRANSLATION_TIME,
            citation_time: CITATION_TIME,
        }
    }

    /// No clients at all, so an offline run cannot reach the network.
    pub fn offline() -> Self {
        Services {
            llm: None,
            http: None,
            translator: GtxTranslator::default(),
            sample_texts: true,
            translation_time: TRANSLATION_TIME,
            citation_time: CITATION_TIME,
        }
    }
}

/// Stage 2: Selects top candidates per Area across all 10 areas (`I` – `X`),
/// runs bilingual LLM technical evaluation & synthesis via `FreeLlmRouter` with clean
/// extractive fallback (zero template filler), validates canonical tags & LaTeX,
/// tracks `SummaryQuality` (`"llm"` | `"extractive"`), and marks top 3 items per area as Top Picks.
pub async fn stage2_evaluate_with_quality(
    clusters: Vec<ClusteredCandidate>,
    issue_date: &str,
    issue_number: u32,
    services: &Services,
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

    let http_client = services.http.as_ref();
    let llm_evals = match &services.llm {
        Some((client, router)) => router.evaluate_all(client, &selected_clusters).await,
        None => selected_clusters.iter().map(|_| None).collect(),
    };

    let mut translation = TimeBudget::new(services.translation_time);
    let mut citations = TimeBudget::new(services.citation_time);
    let mut evaluated = Vec::new();
    for (idx, (cluster, llm_eval)) in selected_clusters.into_iter().zip(llm_evals).enumerate() {
        let item_id = make_item_id(issue_date, idx + 1, &cluster.primary.title);

        let mut llm_eval = llm_eval.unwrap_or_else(|| extractive_summary(&cluster));
        if services.sample_texts {
            apply_sample_turkish(&mut llm_eval, &cluster.primary.title);
        }
        if llm_eval.headline_tr.is_none() || llm_eval.summary_tr.is_none() {
            // Both or neither, as in the model's answers: half a translation is not printed.
            let turkish = if reads_turkish(&llm_eval.headline, &llm_eval.summary) {
                Some((llm_eval.headline.clone(), llm_eval.summary.clone()))
            } else if let Some(client) = http_client {
                let (headline, summary) = (&llm_eval.headline, &llm_eval.summary);
                translation.spend(translate_record(client, &services.translator, headline, summary)).await
            } else {
                None
            };
            (llm_eval.headline_tr, llm_eval.summary_tr) = turkish.unzip();
        }

        let summary_quality = llm_eval.quality;

        let mut merged_raw_tags = cluster.primary.raw_tags.clone();
        merged_raw_tags.extend(llm_eval.tags);
        let tags = normalize_tags(&merged_raw_tags);

        let final_score = final_score(cluster.base_score, llm_eval.novelty, llm_eval.rigor);

        let bibtex = cluster
            .primary
            .is_paper
            .then(|| generate_bibtex(&item_id, &cluster.primary, issue_date));

        let abstract_excerpt = if !cluster.primary.summary.is_empty() {
            Some(sanitize_and_validate_latex(&cluster.primary.summary))
        } else {
            None
        };

        let mut academic_meta = AcademicGraphData::default();
        if let Some(client) = http_client {
            if let Some(arx_id) = extract_arxiv_id(&cluster.primary.url) {
                if let Some(meta) = citations.spend(fetch_academic_graph_metadata(client, &arx_id)).await {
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
            content_lang: None,
        };

        evaluated.push(EvaluatedItem {
            item,
            summary_quality,
        });
    }

    if let Some(report) = services.translator.failure_report() {
        println!("::warning::{report}");
    }
    translation.report("Çeviri yedeği");
    citations.report("Atıf sayıları");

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
    services: &Services,
) -> Vec<NewsItem> {
    stage2_evaluate_with_quality(clusters, issue_date, issue_number, services)
        .await
        .into_iter()
        .map(|e| e.item)
        .collect()
}

/// Asks the model again for the records of a published issue that lack its summary or their Turkish
/// text, and merges every good answer into its own record. Returns how many records got better.
pub async fn complete_records(
    items: &mut [NewsItem],
    client: &Client,
    router: &FreeLlmRouter,
) -> usize {
    let wanted = records_to_complete(items);
    let clusters: Vec<ClusteredCandidate> =
        wanted.iter().map(|&i| cluster_from_item(&items[i])).collect();
    let evals = router.evaluate_all(client, &clusters).await;
    let mut improved = 0;
    for (i, eval) in wanted.into_iter().zip(evals) {
        if let Some(eval) = eval {
            improved += usize::from(merge_eval(&mut items[i], eval));
        }
    }
    improved
}

/// Positions of the records worth another request. The few requests go to records without any model
/// summary first, and among those to the top picks; otherwise the order of the issue is kept.
fn records_to_complete(items: &[NewsItem]) -> Vec<usize> {
    let summarized = |i: usize| items[i].summary_quality == SummaryQuality::Llm;
    let mut wanted: Vec<usize> =
        (0..items.len()).filter(|&i| !summarized(i) || !items[i].has_turkish()).collect();
    wanted.sort_by_key(|&i| (summarized(i), !items[i].is_top_pick));
    wanted
}

/// The model's input for a published record. `abstract_excerpt` holds the text the source sent; a
/// record without one had nothing but its title.
fn cluster_from_item(item: &NewsItem) -> ClusteredCandidate {
    let text = item.detail.abstract_excerpt.as_ref().unwrap_or(&item.summary);
    ClusteredCandidate {
        primary: RawCandidate {
            source_id: String::new(),
            source_name: item.source_name.clone(),
            area: item.area,
            is_paper: item.is_paper,
            authority_weight: 0.0,
            title: item.original_title.clone(),
            summary: text.clone(),
            url: item.url.clone(),
            authors: item.authors.clone(),
            pdf_url: item.links.pdf_url.clone(),
            html_ar5iv_url: item.links.html_ar5iv_url.clone(),
            code_url: item.links.code_url.clone(),
            discussion_url: item.links.discussion_url.clone(),
            discussion_label: item.links.discussion_label.clone(),
            community_points: item.metrics.community_points,
            raw_tags: item.tags.clone(),
            published_at: item.published_at.clone(),
        },
        fingerprint: 0,
        cross_source_count: item.metrics.cross_source_count,
        total_community_points: item.metrics.community_points,
        clustered_sources: item.links.clustered_sources.clone(),
        base_score: item.metrics.base_score,
    }
}

/// Puts a late answer of the model into a published record; false when the record stays as it is.
/// A model summary that is already there is kept and only gets the Turkish text it lacks, and Turkish
/// text is never given up for an answer without any. The id, the place in the issue, the top-pick
/// mark and `final_score`, which the page sorts by, stay what readers have already seen.
fn merge_eval(item: &mut NewsItem, eval: LlmEvalOutput) -> bool {
    let clean = |s: String| sanitize_and_validate_latex(&s);
    let turkish = eval.headline_tr.is_some() && eval.summary_tr.is_some();
    let summarized = item.summary_quality == SummaryQuality::Llm;
    if eval.quality != SummaryQuality::Llm || (!turkish && (summarized || item.has_turkish())) {
        return false;
    }

    item.headline_tr = eval.headline_tr.map(clean);
    item.summary_tr = eval.summary_tr.map(clean);
    item.summary_simple_tr = eval.summary_simple_tr.map(clean);
    item.summary_technical_tr = eval.summary_technical_tr.map(clean);
    item.detail.problem_context_tr = eval.problem_context_tr.map(clean);
    item.detail.method_architecture_tr = eval.method_architecture_tr.map(clean);
    item.detail.findings_tradeoffs_tr = eval.findings_tradeoffs_tr.map(clean);
    if summarized {
        return true;
    }

    item.headline = clean(fit_headline(&eval.headline, &item.original_title));
    item.summary = clean(eval.summary);
    item.summary_simple = eval.summary_simple.map(clean);
    item.summary_technical = eval.summary_technical.map(clean);
    item.detail.problem_context = clean(eval.problem_context);
    item.detail.method_architecture = clean(eval.method_architecture);
    item.detail.findings_tradeoffs = clean(eval.findings_tradeoffs);
    item.metrics.llm_novelty = eval.novelty;
    item.metrics.llm_rigor = eval.rigor;
    let mut tags = item.tags.clone();
    tags.extend(eval.tags);
    item.tags = normalize_tags(&tags);
    item.summary_quality = SummaryQuality::Llm;
    true
}

/// Longest extractive summary. Only a single sentence longer than this is ever cut.
const MAX_EXTRACT_CHARS: usize = 420;
/// Longest text handed to the translation fallback, which takes it in the request address.
const MAX_TRANSLATED_CHARS: usize = 1200;

/// Clean extractive fallback used only when every LLM provider fails or is unconfigured.
/// Extracts the first 1–2 meaningful sentences with HTML/boilerplate removed and
/// NEVER emits canned mechanical template filler.
fn extractive_summary(cluster: &ClusteredCandidate) -> LlmEvalOutput {
    let raw_title = clean_extractive_text(&cluster.primary.title);
    let cleaned_summary = clean_extractive_text(&cluster.primary.summary);

    let headline = raw_title.clone();

    // Whole sentences only: the second one is left out rather than cut in the middle.
    let mut sentences = extract_clean_sentences(&cleaned_summary, 2);
    if sentences.iter().map(|s| s.chars().count() + 1).sum::<usize>() > MAX_EXTRACT_CHARS {
        sentences.truncate(1);
    }
    let summary = if sentences.is_empty() { raw_title.clone() } else { sentences.join(" ") };

    // The source's sentences are not a problem/method/findings analysis and nobody rated the
    // record, so those fields stay empty instead of being filled with look-alikes.
    LlmEvalOutput {
        headline,
        summary,
        headline_tr: None,
        summary_tr: None,
        summary_simple: None,
        summary_simple_tr: None,
        summary_technical: None,
        summary_technical_tr: None,
        problem_context: String::new(),
        method_architecture: String::new(),
        findings_tradeoffs: String::new(),
        problem_context_tr: None,
        method_architecture_tr: None,
        findings_tradeoffs_tr: None,
        novelty: None,
        rigor: None,
        tags: Vec::new(),
        quality: SummaryQuality::Extractive,
    }
}

/// Fills in the hand-written Turkish of an offline sample record (`seed::baseline_candidates`).
fn apply_sample_turkish(eval: &mut LlmEvalOutput, title: &str) {
    if let Some((headline, summary)) = crate::seed::sample_turkish(title) {
        eval.headline_tr = Some(headline);
        eval.summary_tr = Some(summary);
    }
}

/// Splits "Show HN: title" into its label (with separator) and the title.
fn split_hn_label(headline: &str) -> (String, &str) {
    for name in ["Show HN", "Ask HN", "Tell HN", "Launch HN"] {
        let rest = headline.strip_prefix(name).map(str::trim_start);
        let title = rest.and_then(|r| r.strip_prefix([':', '–', '-'])).map(str::trim);
        if let Some(title) = title.filter(|t| !t.is_empty()) {
            return (format!("{name}: "), title);
        }
    }
    (String::new(), headline)
}

/// Text that is already Turkish (TCMB, TEPAV, EDAM, Sarkaç) is kept as it is. Judged as a whole: a
/// Turkish name in the headline does not make an English summary Turkish.
fn reads_turkish(headline: &str, summary: &str) -> bool {
    is_likely_turkish(&format!("{headline}\n{summary}"))
}

/// Machine translation of headline and summary, or `None` when there is no reliable one.
async fn translate_record(
    client: &Client,
    gtx: &GtxTranslator,
    headline_en: &str,
    summary_en: &str,
) -> Option<(String, String)> {
    let headline = headline_en.replace('\n', " ");
    // "Show HN" is a name: translated, it became "HN'yi göster" or was torn apart.
    let (label, headline) = split_hn_label(&headline);
    let summary = truncate_at_word(&summary_en.replace('\n', " "), MAX_TRANSLATED_CHARS);
    tokio::time::sleep(Duration::from_millis(55)).await;
    let translated = gtx.translate(client, &format!("{headline}\n{summary}")).await?;
    let mut lines = translated.lines().map(str::trim).filter(|s| !s.is_empty());
    // Anything but exactly two lines means the texts can no longer be told apart.
    match (lines.next(), lines.next(), lines.next()) {
        (Some(h), Some(s), None) => Some((format!("{label}{h}"), s.to_string())),
        _ => None,
    }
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

    // Nature journals: "Nature Physics, Published online: 08 December 2026; doi:10.1038/s415..."
    // before the text, or before a mere copy of the title.
    static CITATION_RE: OnceLock<Option<Regex>> = OnceLock::new();
    if let Some(re) = CITATION_RE.get_or_init(|| {
        Regex::new(r"(?i)^\s*[^,;.]{2,80}, Published online: \d{1,2} \p{L}+ \d{4}; ?doi:10\.\S+\s*").ok()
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
        Regex::new(r"^\s*(?:Focus|Overview|Summary|Key takeaways)\s+(\p{Lu})").ok()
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

    // Many feeds cut their text anywhere; the torn last sentence is dropped if there is another.
    let is_torn = |s: &String| {
        s.ends_with("...") || !s.ends_with(|c: char| ".!?:)\"”’»。！？".contains(c))
    };
    if raw_sentences.len() > 1 && raw_sentences.last().is_some_and(is_torn) {
        raw_sentences.pop();
    }

    let mut meaningful: Vec<String> = raw_sentences
        .iter()
        .filter(|s| is_meaningful_sentence(s))
        .take(max_sentences)
        .map(|s| truncate_at_word(s, MAX_EXTRACT_CHARS))
        .collect();

    if meaningful.is_empty() {
        if let Some(first) = raw_sentences.into_iter().find(|s| !s.trim().is_empty()) {
            meaningful.push(truncate_at_word(&first, MAX_EXTRACT_CHARS));
        }
    }

    meaningful
}

/// Cuts at a word boundary to at most `max_chars` characters, marking the cut with "…".
pub fn truncate_at_word(s: &str, max_chars: usize) -> String {
    let Some((end, _)) = s.char_indices().nth(max_chars) else {
        return s.to_string();
    };
    let slice = &s[..end];
    let cut = slice.rfind(' ').unwrap_or(end);
    format!("{}…", slice[..cut].trim_end_matches([' ', ',', ';', ':']))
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

/// Name of the journal a source is, for the few sources that are one. Everything else (preprint
/// servers, institutes, sites that collect links) must not be cited as a journal.
fn journal_name(source_id: &str) -> Option<&'static str> {
    Some(match source_id {
        "nature-physics" => "Nature Physics",
        "nature-biotech" => "Nature Biotechnology",
        "nature-bt-comp" => "Nature Computational Science",
        "nature-mach-intell" => "Nature Machine Intelligence",
        "quantum-journal" => "Quantum",
        "jmlr-papers" => "Journal of Machine Learning Research",
        "elife-recent" => "eLife",
        _ => return None,
    })
}

/// Citation with only what is known: no journal unless the source is one, no author unless the
/// source names the author.
fn generate_bibtex(id: &str, cand: &RawCandidate, issue_date: &str) -> String {
    let year = [cand.published_at.as_str(), issue_date]
        .into_iter()
        .find_map(|d| d.get(..4).filter(|y| y.bytes().all(|b| b.is_ascii_digit())));
    // Link sites give the person who posted the link; some feeds give the word "author".
    let names_authors = !matches!(cand.source_id.as_str(), "hacker-news-top" | "hn-show" | "lobsters");
    let authors: Vec<&str> = cand
        .authors
        .iter()
        .map(|a| a.trim())
        .filter(|a| names_authors && !a.is_empty() && !a.eq_ignore_ascii_case("author"))
        .collect();
    let arxiv_id = extract_arxiv_id(&cand.url);
    let journal = journal_name(&cand.source_id).filter(|_| arxiv_id.is_none());

    let mut fields = vec![("title", format!("{{{}}}", cand.title))];
    if !authors.is_empty() {
        fields.push(("author", authors.join(" and ")));
    }
    fields.extend(year.map(|y| ("year", y.to_string())));
    fields.extend(journal.map(|j| ("journal", j.to_string())));
    if let Some(arxiv_id) = arxiv_id {
        fields.push(("eprint", arxiv_id));
        fields.push(("archivePrefix", "arXiv".to_string()));
    }
    fields.push(("url", cand.url.clone()));
    let body: Vec<String> = fields.iter().map(|(k, v)| format!("  {k} = {{{v}}}")).collect();
    let kind = if journal.is_some() { "article" } else { "misc" };
    format!("@{kind}{{{},\n{}\n}}", id.replace('-', "_"), body.join(",\n"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::MockServer;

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

    #[test]
    fn test_extractive_summary_clean_and_zero_template_filler() {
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

        let eval = extractive_summary(&cluster);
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

        let empty_eval = extractive_summary(&empty_cluster);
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

    #[test]
    fn ranking_uses_only_real_signals_when_no_model_rated_the_record() {
        assert_eq!(final_score(8.0, Some(9.0), Some(7.0)), 8.05);
        assert_eq!(final_score(8.0, None, None), 8.0);
        // More authority, sources or points always ranks higher; paper or not plays no part.
        assert!(final_score(16.0, None, None) > final_score(9.0, None, None));
        assert_eq!(final_score(16.0, None, None), 13.3, "the missing 45% is capped like a rating");
    }

    #[tokio::test]
    async fn extractive_record_has_no_ratings_and_no_made_up_sections() {
        let cluster = stage1_cluster_and_rank(vec![make_candidate(
            Area::Ai,
            "Sparse Attention Benchmarks on ARM64",
            "We benchmark sparse attention kernels on three chips. Bandwidth drops by 42 percent. \
             The kernels use a blocked layout. Accuracy does not change at all.",
            "https://example.org/sparse",
        )]);
        let out = stage2_evaluate_with_quality(cluster, "2026-12-22", 1, &Services::offline()).await;
        let v = out[0].to_json_with_quality().unwrap();
        assert_eq!(v["summary_quality"], "extractive");
        assert!(v["metrics"].get("llm_novelty").is_none(), "{v}");
        assert!(v["metrics"].get("llm_rigor").is_none(), "{v}");
        for section in ["problem_context", "method_architecture", "findings_tradeoffs"] {
            assert_eq!(v["detail"][section], "", "{section}");
        }
        assert!(v["detail"]["abstract_excerpt"].as_str().unwrap().contains("blocked layout"));
    }

    /// A partial LLM answer costs only the record it left out, and that one gets the fallback.
    #[tokio::test]
    async fn only_the_record_missing_from_the_batch_falls_back() {
        let answer = serde_json::json!({ "items": [{
            "id": "r1",
            "headline": "Model headline",
            "summary": "Model summary.",
            "headline_tr": "Model başlığı",
            "summary_tr": "Modelin yazdığı özet.",
            "novelty": 8.0,
            "rigor": 7.0
        }]});
        let body = serde_json::json!({ "choices": [{ "message": { "content": answer.to_string() } }] });
        let llm = MockServer::start(vec![("200 OK", body.to_string())]).await;
        let gtx = MockServer::start(vec![(
            "200 OK",
            r#"[[["Çevrilmiş başlık\n","x"],["Çevrilmiş özet cümlesi.","y"]]]"#.to_string(),
        )])
        .await;
        let services = Services {
            llm: Some((Client::new(), FreeLlmRouter::for_test(&llm.url))),
            http: Some(Client::new()),
            translator: GtxTranslator::with_endpoint(&gtx.url),
            sample_texts: false,
            translation_time: TRANSLATION_TIME,
            citation_time: CITATION_TIME,
        };
        let mut first = make_candidate(Area::Ai, "First story here", "First text.", "https://example.org/1");
        first.community_points = 500;
        let second = make_candidate(
            Area::Ai,
            "Unrelated kernel benchmark",
            "Second source sentence.",
            "https://example.org/2",
        );
        let clusters = stage1_cluster_and_rank(vec![first, second]);
        let out = stage2_evaluate_with_quality(clusters, "2026-12-22", 1, &services).await;

        let by_url = |u: &str| &out.iter().find(|e| e.item.url == u).unwrap().item;
        let (a, b) = (by_url("https://example.org/1"), by_url("https://example.org/2"));
        assert_eq!(a.summary_quality, SummaryQuality::Llm);
        assert_eq!(a.headline, "Model headline");
        assert_eq!(a.metrics.llm_novelty, Some(8.0));
        assert_eq!(b.summary_quality, SummaryQuality::Extractive);
        assert_eq!(b.summary, "Second source sentence.");
        assert_eq!(b.headline_tr.as_deref(), Some("Çevrilmiş başlık"));
        assert_eq!(b.summary_tr.as_deref(), Some("Çevrilmiş özet cümlesi."));
        assert_eq!(b.metrics.llm_novelty, None);
        assert_eq!(gtx.hits(), 1, "the summarized record needs no translation");
    }

    /// A published issue of `n` extractive records without Turkish text, the last one a top pick.
    async fn published_items(n: usize) -> Vec<NewsItem> {
        let services = Services { http: None, ..Services::offline() };
        let names = ["Compiler rewrite", "Orbital telescope", "Protein folding", "Zero knowledge"];
        let clusters = (0..n)
            .map(|i| {
                let url = format!("https://example.org/{i}");
                let text = format!("The source sentence number {i} says what was built and why.");
                make_candidate(Area::ALL[i], names[i], &text, &url)
            })
            .collect();
        let clusters = stage1_cluster_and_rank(clusters);
        let mut items = stage2_evaluate_and_summarize(clusters, "2026-12-22", 1, &services).await;
        for (i, item) in items.iter_mut().enumerate() {
            item.is_top_pick = i + 1 == n;
        }
        items
    }

    fn late_answer(turkish: bool) -> LlmEvalOutput {
        LlmEvalOutput {
            headline: "Model headline".to_string(),
            summary: "Model summary.".to_string(),
            headline_tr: turkish.then(|| "Model başlığı".to_string()),
            summary_tr: turkish.then(|| "Modelin yazdığı özet.".to_string()),
            problem_context: "A problem.".to_string(),
            novelty: Some(9.0),
            rigor: Some(8.0),
            tags: vec!["rust".to_string()],
            quality: SummaryQuality::Llm,
            ..extractive_summary(&cluster_from_item(&NewsItem {
                original_title: "Any title at all".to_string(),
                ..blank_item()
            }))
        }
    }

    fn blank_item() -> NewsItem {
        NewsItem {
            id: "2026-12-22-01-any".to_string(),
            issue_date: "2026-12-22".to_string(),
            issue_number: 1,
            area: Area::Ai,
            is_top_pick: true,
            is_paper: false,
            headline: "Source headline".to_string(),
            summary: "Source sentence.".to_string(),
            headline_tr: None,
            summary_tr: None,
            summary_simple: None,
            summary_simple_tr: None,
            summary_technical: None,
            summary_technical_tr: None,
            detail: TechnicalDetail {
                abstract_excerpt: Some("Source sentence. And all the rest of it.".to_string()),
                ..TechnicalDetail::default()
            },
            original_title: "Source headline".to_string(),
            authors: Vec::new(),
            source_name: "Test Source".to_string(),
            url: "https://example.org/1".to_string(),
            links: ItemLinks::default(),
            tags: vec!["llm".to_string()],
            metrics: ItemMetrics {
                base_score: 6.0,
                llm_novelty: None,
                llm_rigor: None,
                final_score: 6.0,
                community_points: 0,
                cross_source_count: 1,
                citation_count: None,
                influential_citations: None,
            },
            published_at: "2026-12-22T00:00:00Z".to_string(),
            summary_quality: SummaryQuality::Extractive,
            content_lang: None,
        }
    }

    #[test]
    fn a_late_model_answer_fills_the_record_but_not_its_place() {
        let mut item = blank_item();
        assert_eq!(cluster_from_item(&item).primary.summary, "Source sentence. And all the rest of it.");
        assert!(merge_eval(&mut item, late_answer(true)));
        assert_eq!((item.headline.as_str(), item.summary.as_str()), ("Model headline", "Model summary."));
        assert!(item.has_turkish());
        assert_eq!(item.summary_quality, SummaryQuality::Llm);
        assert_eq!(item.detail.problem_context, "A problem.");
        assert_eq!(item.detail.abstract_excerpt, blank_item().detail.abstract_excerpt);
        assert_eq!(item.tags, ["llm", "rust"]);
        assert_eq!(item.metrics.llm_novelty, Some(9.0));
        assert_eq!(item.metrics.final_score, 6.0, "the page sorts by it");
        assert_eq!((item.id, item.is_top_pick), (blank_item().id, true));
    }

    #[test]
    fn a_late_answer_never_makes_a_record_worse() {
        // Without Turkish it still is an improvement on a record that has none either ...
        let mut item = blank_item();
        assert!(merge_eval(&mut item, late_answer(false)));
        assert_eq!(item.summary, "Model summary.");
        // ... but not on one that is translated, nor on one the model has already summarized.
        let mut item = blank_item();
        item.headline_tr = Some("Çeviri".to_string());
        item.summary_tr = Some("Çevrilmiş özet.".to_string());
        assert!(!merge_eval(&mut item, late_answer(false)));
        assert_eq!((item.summary.as_str(), item.summary_tr.as_deref()), ("Source sentence.", Some("Çevrilmiş özet.")));

        let mut item = NewsItem { summary_quality: SummaryQuality::Llm, ..blank_item() };
        assert!(!merge_eval(&mut item, late_answer(false)));
        assert!(merge_eval(&mut item, late_answer(true)), "the missing Turkish text is added");
        assert_eq!(item.summary, "Source sentence.", "the good summary stays");
        assert_eq!(item.summary_tr.as_deref(), Some("Modelin yazdığı özet."));
        assert_eq!(item.metrics.llm_novelty, None);

        let mut fallback = late_answer(true);
        fallback.quality = SummaryQuality::Extractive;
        assert!(!merge_eval(&mut blank_item(), fallback));
    }

    /// The answer covers one of the two records asked for; the finished one is not asked for.
    #[tokio::test]
    async fn the_completion_pass_asks_only_for_what_is_missing() {
        let answer = serde_json::json!({ "items": [{
            "id": "r1",
            "headline": "Model headline",
            "summary": "Model summary.",
            "headline_tr": "Model başlığı",
            "summary_tr": "Modelin yazdığı özet."
        }]});
        let body = serde_json::json!({ "choices": [{ "message": { "content": answer.to_string() } }] });
        let llm = MockServer::start(vec![("200 OK", body.to_string())]).await;

        let mut items = published_items(3).await;
        assert!(merge_eval(&mut items[0], late_answer(true)));
        assert_eq!(records_to_complete(&items), [2, 1], "top picks first");
        let before = items.clone();
        let router = FreeLlmRouter::for_test(&llm.url);
        assert_eq!(complete_records(&mut items, &Client::new(), &router).await, 1);

        let asked = llm.request_body(0);
        assert!(asked.contains(&before[1].original_title) && asked.contains(&before[2].original_title));
        assert!(!asked.contains(&before[0].original_title));
        assert_eq!(items[2].headline, "Model headline");
        assert_eq!(items[1].headline, before[1].headline);
        let ids = |list: &[NewsItem]| list.iter().map(|i| i.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&items), ids(&before));
        // Everybody is served: no request at all.
        let mut done = vec![items[0].clone()];
        assert_eq!(complete_records(&mut done, &Client::new(), &router).await, 0);
        assert_eq!(llm.hits(), 1);
    }

    /// Up to 90 records wait for the translator one after another: with 18 s each, 27 minutes.
    #[tokio::test]
    async fn a_slow_translator_costs_its_time_budget_and_no_more() {
        let gtx = MockServer::start(vec![(crate::test_http::HANG, String::new()); 3]).await;
        let services = Services {
            llm: None,
            http: Some(Client::new()),
            translator: GtxTranslator::with_endpoint(&gtx.url),
            sample_texts: false,
            translation_time: Duration::from_millis(400),
            citation_time: Duration::ZERO,
        };
        let story = |n: usize, title: &str| {
            make_candidate(Area::Ai, title, "One source sentence.", &format!("https://example.org/{n}"))
        };
        let clusters = stage1_cluster_and_rank(vec![
            story(1, "First story here"),
            story(2, "Unrelated kernel benchmark"),
            story(3, "Quantum sensors in hospitals"),
        ]);
        let started = Instant::now();
        let out = stage2_evaluate_with_quality(clusters, "2026-12-22", 1, &services).await;
        assert!(started.elapsed() < Duration::from_secs(5), "{:?}", started.elapsed());
        assert_eq!((out.len(), gtx.hits()), (3, 1), "every record is published, one request was made");
        assert!(out.iter().all(|e| !e.item.has_turkish()));
    }

    #[tokio::test]
    async fn turkish_source_text_is_kept_as_the_turkish_version() {
        let clusters = stage1_cluster_and_rank(vec![make_candidate(
            Area::Econ,
            "Merkez Bankası Enflasyon Raporu ve Para Politikası Analizi",
            "<p>Türkiye ekonomisinde çekirdek enflasyon eğilimi üçüncü çeyrekte belirgin biçimde yavaşladı. Sıkı para politikası ve makro ihtiyati adımlar talep dengelenmesini destekliyor.</p>",
            "https://example.org/tr-rapor",
        )]);
        let out = stage2_evaluate_with_quality(clusters, "2026-11-29", 42, &Services::offline()).await;
        assert_eq!(out.len(), 1);
        let item = &out[0].item;
        assert_eq!(item.summary_quality, SummaryQuality::Extractive);
        assert_eq!(
            item.headline_tr.as_deref(),
            Some("Merkez Bankası Enflasyon Raporu ve Para Politikası Analizi")
        );
        let tr_sum = item.summary_tr.as_deref().unwrap_or("");
        assert!(tr_sum.contains("çekirdek enflasyon eğilimi"));
        assert!(!tr_sum.contains("tarafından yayımlanan"));
        assert_eq!(out[0].to_json_with_quality().unwrap()["summary_quality"], "extractive");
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
        for (raw, clean) in [
            // Nature Physics 11.12.2026, Nature Biotechnology 12.12.2026, SIPRI 12.12.2026.
            ("Nature Physics, Published online: 08 December 2026; doi:10.1038/s41567-026-03545-4 Electronic states have been probed.", "Electronic states have been probed."),
            ("Nature Biotechnology, Published online: 09 December 2026; doi:10.1038/s41587-026-03413-9", ""),
            ("Summary As pressure on land grows, tensions escalate.", "As pressure on land grows, tensions escalate."),
            ("Published online: a history of preprints, in ten parts.", "Published online: a history of preprints, in ten parts."),
            ("Summary judgments are rare.", "Summary judgments are rare."),
        ] {
            assert_eq!(clean_extractive_text(raw), clean);
        }
        assert_eq!(clean_extractive_text("Focused ion beams cut silicon."), "Focused ion beams cut silicon.");
    }

    #[test]
    fn extracts_are_whole_sentences() {
        let long = format!("The first sentence is {} long.", "quite ".repeat(45).trim());
        assert!(long.chars().count() > 260);
        let summary_of = |text: &str| {
            let cand = make_candidate(Area::Cs, "A new method for measuring the effect", text, "https://example.org/a");
            extractive_summary(&stage1_cluster_and_rank(vec![cand])[0]).summary
        };
        assert_eq!(summary_of(&long), long, "a long sentence is not cut at 260");
        assert_eq!(summary_of(&format!("{long} {long}")), long, "the second does not fit");
        assert_eq!(
            summary_of("The team measured the effect twice. A second run confirmed it. A third"),
            "The team measured the effect twice. A second run confirmed it."
        );
        assert_eq!(
            summary_of("The team measured the effect twice. After that, the authors of the..."),
            "The team measured the effect twice."
        );
        let endless = "word ".repeat(200);
        let cut = summary_of(&endless);
        assert!(cut.ends_with("word…") && cut.chars().count() <= MAX_EXTRACT_CHARS + 1, "{cut}");
        // Characters, not bytes: Turkish and Chinese text is not cut earlier than English.
        assert_eq!(truncate_at_word("ğüşiöç ğüşiöç", 13), "ğüşiöç ğüşiöç");
        assert_eq!(truncate_at_word("ğüşiöç, ğüşiöç", 10), "ğüşiöç…");
    }

    #[test]
    fn hn_labels_are_kept_out_of_the_translation() {
        for (headline, label, title) in [
            ("Show HN: No Slop UI", "Show HN: ", "No Slop UI"),
            ("Show HN:GVX - Containers", "Show HN: ", "GVX - Containers"),
            ("Ask HN – Which laptop?", "Ask HN: ", "Which laptop?"),
            ("Show HN:", "", "Show HN:"),
            ("Show HNers the door", "", "Show HNers the door"),
        ] {
            assert_eq!(split_hn_label(headline), (label.to_string(), title), "{headline}");
        }
    }

    /// Hugging Face Daily Papers was cited as the journal of 114 arXiv papers in December 2026.
    #[test]
    fn a_citation_names_a_journal_only_when_there_is_one() {
        let paper = |source_id: &str, url: &str, authors: &[&str]| {
            let mut cand = make_candidate(Area::Ai, "Mixture-of-Loops Transformer", "", url);
            cand.source_id = source_id.to_string();
            cand.authors = authors.iter().map(|a| a.to_string()).collect();
            cand.published_at = "2025-12-30T00:00:00Z".to_string();
            generate_bibtex("2026-01-02-01-x", &cand, "2026-01-02")
        };
        assert_eq!(
            paper("hf-daily-papers", "https://arxiv.org/abs/2512.34923", &["Ada Lovelace", "Alan Turing"]),
            "@misc{2026_01_02_01_x,\n  title = {{Mixture-of-Loops Transformer}},\n  author = {Ada Lovelace and Alan Turing},\n  year = {2025},\n  eprint = {2512.34923},\n  archivePrefix = {arXiv},\n  url = {https://arxiv.org/abs/2512.34923}\n}"
        );
        let posted = paper("hacker-news-top", "https://arxiv.org/abs/2512.34923", &["frozenseven"]);
        assert!(!posted.contains("author") && posted.contains("eprint = {2512.34923}"), "{posted}");
        let nature = paper("nature-physics", "https://www.nature.com/articles/s1", &["Ada Lovelace"]);
        assert!(nature.starts_with("@article{") && nature.contains("journal = {Nature Physics}"));
        let report = paper("bis-research", "https://www.bis.org/publications/x", &["author"]);
        assert!(report.starts_with("@misc{"), "{report}");
        assert!(!report.contains("journal") && !report.contains("author"), "{report}");
    }

    #[tokio::test]
    async fn a_record_without_a_model_summary_keeps_its_citation() {
        let mut cand = make_candidate(
            Area::Ai,
            "Mixture-of-Loops Transformer",
            "The team trained a model with loops and measured it.",
            "https://arxiv.org/abs/2512.34923",
        );
        cand.is_paper = true;
        let clusters = stage1_cluster_and_rank(vec![cand]);
        let items = stage2_evaluate_and_summarize(clusters, "2026-01-02", 1, &Services::offline()).await;
        assert_eq!(items[0].summary_quality, SummaryQuality::Extractive);
        assert!(items[0].detail.method_architecture.is_empty());
        assert!(items[0].detail.bibtex.as_deref().unwrap().starts_with("@misc{"));
    }
}
