use ahbar_shared::{
    latex_to_html_math, sanitize_http_url, ArchiveEntry, Area, DailyIssue, EditionType, NewsItem,
    SourceHealthRecord, SummaryQuality, TechnicalDetail, CANON_TAGS,
};
use chrono::{Datelike, NaiveDate, Weekday};
use regex::Regex;
use std::collections::HashMap;
use std::fs;
use std::path::Path;
use std::sync::OnceLock;

/// Code assets whose bytes feed the cache-busting version (`?v=` query + `sw.js` VERSION).
const VERSIONED_ASSETS: [&str; 4] = ["app.js", "style.css", "boot.js", "manifest.json"];

/// Writes the chunked static JSON payloads (`data/latest.json`, `data/latest.<lang>.json`,
/// `data/latest.<lang>.lite.json`, the same set under `data/issues/<date>.*`,
/// `data/archive.json`, `data/health.json`, `data/tags.json`), the static Atom 1.0 feeds
/// (`feed/all.xml`, `feed/area-<slug>.xml`, `feed/tag-<slug>.xml`), the plain-text editions
/// (`k/index.html`, `k/en/index.html`), pre-renders the front page into `index.html`, and
/// stamps a content hash of the code assets into `index.html` (`?v=`) and `sw.js` (VERSION).
pub fn emit_all(
    root_dir: &Path,
    issue: &DailyIssue,
    health: &[SourceHealthRecord],
    site_base_url: &str,
) -> Result<(), String> {
    let data_dir = root_dir.join("data");
    let issues_dir = data_dir.join("issues");
    let feed_dir = root_dir.join("feed");
    let k_tr_dir = root_dir.join("k");
    let k_en_dir = k_tr_dir.join("en");

    fs::create_dir_all(&issues_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&feed_dir).map_err(|e| e.to_string())?;
    fs::create_dir_all(&k_en_dir).map_err(|e| e.to_string())?;

    // 1. Full bilingual data/latest.json + data/issues/<date>.json
    let latest_json = serde_json::to_string_pretty(issue).map_err(|e| e.to_string())?;
    fs::write(data_dir.join("latest.json"), &latest_json).map_err(|e| e.to_string())?;
    fs::write(issues_dir.join(format!("{}.json", issue.date)), &latest_json)
        .map_err(|e| e.to_string())?;

    // 2. Language-split payloads (full + lite) for latest and the dated issue
    for (lang, is_tr) in [("en", false), ("tr", true)] {
        let localized = build_localized_issue(issue, is_tr);
        let full = serde_json::to_string(&localized).map_err(|e| e.to_string())?;
        let lite = serde_json::to_string(&build_lite_value(&localized)?)
            .map_err(|e| e.to_string())?;
        for dir_prefix in [
            data_dir.join(format!("latest.{lang}")),
            issues_dir.join(format!("{}.{lang}", issue.date)),
        ] {
            let base = dir_prefix.to_string_lossy().to_string();
            fs::write(format!("{base}.json"), &full).map_err(|e| e.to_string())?;
            fs::write(format!("{base}.lite.json"), &lite).map_err(|e| e.to_string())?;
        }
    }

    // 3. data/archive.json
    update_archive_index(&data_dir, issue)?;

    // 4. data/health.json
    let health_json = serde_json::to_string_pretty(health).map_err(|e| e.to_string())?;
    fs::write(data_dir.join("health.json"), health_json).map_err(|e| e.to_string())?;

    // 5. data/tags.json (canonical tags metadata for frontend filter chips)
    emit_tags_metadata(&data_dir)?;

    // 6. Atom 1.0 feeds (root feed.xml + feed/all.xml + per-area + per-tag)
    let all_atom = build_atom_feed(
        "Ahbar — All Technical, Scientific & Strategic Dispatches",
        "Daily curated dispatches across computer science, AI, mathematics, physics, systems, biotech, cryptography, economics, geopolitics, and philosophy of science.",
        site_base_url,
        "feed/all.xml",
        &issue.generated_at,
        &issue.items,
    );
    fs::write(feed_dir.join("all.xml"), &all_atom).map_err(|e| e.to_string())?;
    fs::write(root_dir.join("feed.xml"), &all_atom).map_err(|e| e.to_string())?;

    let podcast_xml = build_podcast_feed(issue, site_base_url);
    fs::write(feed_dir.join("podcast.xml"), &podcast_xml).map_err(|e| e.to_string())?;

    for area in Area::ALL {
        let area_items: Vec<NewsItem> = issue
            .items
            .iter()
            .filter(|i| i.area == area)
            .cloned()
            .collect();
        let rel_path = format!("feed/area-{}.xml", area.slug());
        let xml = build_atom_feed(
            &format!("Ahbar · {}. {}", area.numeral(), area.title()),
            area.subtitle(),
            site_base_url,
            &rel_path,
            &issue.generated_at,
            &area_items,
        );
        fs::write(root_dir.join(&rel_path), xml).map_err(|e| e.to_string())?;
    }

    let mut by_tag: HashMap<String, Vec<NewsItem>> = HashMap::new();
    for item in &issue.items {
        for tag in &item.tags {
            by_tag.entry(tag.clone()).or_default().push(item.clone());
        }
    }
    for canon in CANON_TAGS {
        let items = by_tag.get(canon.slug).cloned().unwrap_or_default();
        let rel_path = format!("feed/tag-{}.xml", canon.slug);
        let xml = build_atom_feed(
            &format!("Ahbar · #{}", canon.label),
            &format!("Daily technical dispatches tagged with #{}.", canon.slug),
            site_base_url,
            &rel_path,
            &issue.generated_at,
            &items,
        );
        fs::write(root_dir.join(&rel_path), xml).map_err(|e| e.to_string())?;
    }

    // 7. Plain-text static editions
    let version = asset_version(root_dir);
    fs::write(
        k_tr_dir.join("index.html"),
        build_static_directory_html(issue, true, &version),
    )
    .map_err(|e| e.to_string())?;
    fs::write(
        k_en_dir.join("index.html"),
        build_static_directory_html(issue, false, &version),
    )
    .map_err(|e| e.to_string())?;

    // 8. Pre-render the front page into index.html and stamp asset versions
    inject_prerender_into_index_html(root_dir, issue, &version)?;
    stamp_service_worker(root_dir, &version)?;

    Ok(())
}

/// Single-language payload: `headline`, `summary`, `detail` already localized, `_tr`
/// duplicates stripped, and `content_lang` naming the language the text is really in. A record
/// is shown either wholly in Turkish or wholly in English, never half and half.
fn build_localized_issue(issue: &DailyIssue, is_tr: bool) -> DailyIssue {
    let items = issue
        .items
        .iter()
        .map(|item| {
            let d = &item.detail;
            let mut out = NewsItem {
                headline_tr: None,
                summary_tr: None,
                summary_simple_tr: None,
                summary_technical_tr: None,
                detail: TechnicalDetail {
                    problem_context_tr: None,
                    method_architecture_tr: None,
                    findings_tradeoffs_tr: None,
                    ..d.clone()
                },
                content_lang: Some("en".to_string()),
                ..item.clone()
            };
            if is_tr && item.has_turkish() {
                out.content_lang = Some("tr".to_string());
                out.headline = item.headline_tr.clone().unwrap_or_default();
                out.summary = item.summary_tr.clone().unwrap_or_default();
                out.summary_simple = item.summary_simple_tr.clone();
                out.summary_technical = item.summary_technical_tr.clone();
                out.detail.problem_context = d.problem_context_tr.clone().unwrap_or_default();
                out.detail.method_architecture =
                    d.method_architecture_tr.clone().unwrap_or_default();
                out.detail.findings_tradeoffs =
                    d.findings_tradeoffs_tr.clone().unwrap_or_default();
            }
            out
        })
        .collect();

    DailyIssue {
        items,
        ..issue.clone()
    }
}

/// First-screen payload for the client (`*.lite.json`): drops Layer-2 `detail` and the
/// clustered-source lists (≈ ⅔ of the bytes) and de-duplicates `summary_simple` when it
/// equals `summary`. The client lazily loads the full payload for detail/compare/export.
fn build_lite_value(issue: &DailyIssue) -> Result<serde_json::Value, String> {
    let mut v = serde_json::to_value(issue).map_err(|e| e.to_string())?;
    if let Some(obj) = v.as_object_mut() {
        obj.insert("lite".to_string(), serde_json::Value::Bool(true));
        if let Some(items) = obj.get_mut("items").and_then(|i| i.as_array_mut()) {
            for item in items.iter_mut() {
                if let Some(it) = item.as_object_mut() {
                    it.remove("detail");
                    if let Some(links) = it.get_mut("links").and_then(|l| l.as_object_mut()) {
                        links.remove("clustered_sources");
                    }
                    if it.get("summary_simple").is_some() && it.get("summary_simple") == it.get("summary") {
                        it.remove("summary_simple");
                    }
                }
            }
        }
    }
    Ok(v)
}

// ---------------------------------------------------------------- presentation helpers

/// `"Title — Source (Area)"` → `"Title"`: source and field are shown in the dateline.
/// Mirrors `cleanHeadline` in app.js.
pub fn clean_headline(headline: &str, source_name: &str) -> String {
    let mut h = headline.trim().to_string();
    let src = source_name.trim();
    if !src.is_empty() {
        for sep in [" — ", " – ", " - ", " | "] {
            let marker = format!("{sep}{src}");
            if let Some(at) = h.rfind(&marker) {
                if at > 0 {
                    let rest = h[at + marker.len()..].trim();
                    let paren_only = rest.starts_with('(')
                        && rest.ends_with(')')
                        && !rest[1..rest.len() - 1].contains(['(', ')']);
                    if rest.is_empty() || paren_only {
                        h = h[..at].trim().to_string();
                        break;
                    }
                }
            }
        }
    }
    if h.ends_with(')') {
        if let Some(open) = h.rfind(" (") {
            let inner = &h[open + 2..h.len() - 1];
            let is_area = Area::ALL
                .iter()
                .any(|a| a.title() == inner || a.title_tr() == inner);
            if is_area && open > 0 {
                h = h[..open].trim().to_string();
            }
        }
    }
    h
}

fn boilerplate_patterns() -> &'static [Regex] {
    static RE: OnceLock<Vec<Regex>> = OnceLock::new();
    RE.get_or_init(|| {
        [
            r"^(?s).{0,260}?tarafından yayımlanan [^:]{0,90}:\s*",
            r"^(?s).{0,220}?kaynağında sunulan [^:]{0,80}:\s*",
            r"^(?s).{0,220}?darboğazlarını inceler:\s*",
        ]
        .iter()
        .map(|p| Regex::new(p).expect("static boilerplate regex"))
        .collect()
    })
}

/// Strips the mechanical LLM-fallback prefix of older runs. Returns (text, was_stripped).
/// Mirrors `stripBoilerplate` in app.js.
pub fn strip_boilerplate(text: &str) -> (String, bool) {
    let s = text.trim();
    for re in boilerplate_patterns() {
        if re.is_match(s) {
            return (re.replace(s, "").trim().to_string(), true);
        }
    }
    (s.to_string(), false)
}

fn card_summary(item: &NewsItem) -> (String, bool) {
    let raw = item
        .summary_simple
        .as_deref()
        .filter(|s| !s.trim().is_empty())
        .unwrap_or(&item.summary);
    strip_boilerplate(raw)
}

/// Percent-encodes like JavaScript `encodeURIComponent` (unreserved: A-Z a-z 0-9 - _ . ! ~ * ' ( )).
pub fn encode_uri_component(s: &str) -> String {
    let mut out = String::with_capacity(s.len() * 3);
    for b in s.bytes() {
        let keep = b.is_ascii_alphanumeric()
            || matches!(b, b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')');
        if keep {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

pub fn wayback_url(raw_url: &str) -> Option<String> {
    sanitize_http_url(raw_url)
        .map(|u| format!("https://web.archive.org/web/*/{}", encode_uri_component(&u)))
}

const MONTHS_TR: [&str; 12] = [
    "Ocak", "Şubat", "Mart", "Nisan", "Mayıs", "Haziran", "Temmuz", "Ağustos", "Eylül", "Ekim",
    "Kasım", "Aralık",
];
const MONTHS_EN: [&str; 12] = [
    "January", "February", "March", "April", "May", "June", "July", "August", "September",
    "October", "November", "December",
];

fn weekday_name(w: Weekday, is_tr: bool) -> &'static str {
    match (w, is_tr) {
        (Weekday::Mon, true) => "Pazartesi",
        (Weekday::Tue, true) => "Salı",
        (Weekday::Wed, true) => "Çarşamba",
        (Weekday::Thu, true) => "Perşembe",
        (Weekday::Fri, true) => "Cuma",
        (Weekday::Sat, true) => "Cumartesi",
        (Weekday::Sun, true) => "Pazar",
        (Weekday::Mon, false) => "Monday",
        (Weekday::Tue, false) => "Tuesday",
        (Weekday::Wed, false) => "Wednesday",
        (Weekday::Thu, false) => "Thursday",
        (Weekday::Fri, false) => "Friday",
        (Weekday::Sat, false) => "Saturday",
        (Weekday::Sun, false) => "Sunday",
    }
}

/// `"2026-11-28"` → (`"28 Kasım 2026"`, `"Cumartesi"`). Unparseable input is returned as-is.
pub fn long_date(iso: &str, is_tr: bool) -> (String, String) {
    match NaiveDate::parse_from_str(iso.get(..10).unwrap_or(iso), "%Y-%m-%d") {
        Ok(d) => {
            let m = (d.month0()) as usize;
            let day = if is_tr {
                format!("{} {} {}", d.day(), MONTHS_TR[m], d.year())
            } else {
                format!("{} {} {}", d.day(), MONTHS_EN[m], d.year())
            };
            (day, weekday_name(d.weekday(), is_tr).to_string())
        }
        Err(_) => (iso.to_string(), String::new()),
    }
}

/// True for changelog / release-note / security-update / version-number headlines and Show HN
/// posts: low-signal as a front-page lead. Mirrored by `isWeakLead` in app.js.
fn is_weak_lead(item: &NewsItem) -> bool {
    static RE: OnceLock<Regex> = OnceLock::new();
    let re = RE.get_or_init(|| {
        Regex::new(
            r"(?i)(changelog|\breleases?\b|\breleased\b|release notes|security updates? for|^\s*show hn\b|\bv\d+(\.\d+)+\b|\b\d+\.\d+\.\d+\b)",
        )
        .expect("weak lead regex")
    });
    re.is_match(&item.headline)
        || re.is_match(&item.original_title)
        || item.source_name.to_ascii_lowercase().starts_with("show hn")
}

/// Front-page selection: one pick per area (first top pick, else first item; weak leads only as a
/// last resort), then ordered: non-weak leads first, LLM summaries first, papers first, then by
/// final score (stable). Mirrors `frontPagePicks` in app.js.
/// Lead + two seconds + four briefs. Mirrors `FRONT_PAGE_SLOTS` in app.js.
const FRONT_PAGE_SLOTS: usize = 7;

fn front_page_picks(issue: &DailyIssue) -> Vec<&NewsItem> {
    let mut picks: Vec<&NewsItem> = Area::ALL
        .iter()
        .filter_map(|area| {
            let in_area = || issue.items.iter().filter(|i| i.area == *area);
            in_area()
                .find(|i| i.is_top_pick && !is_weak_lead(i))
                .or_else(|| in_area().find(|i| !is_weak_lead(i)))
                .or_else(|| in_area().find(|i| i.is_top_pick))
                .or_else(|| in_area().next())
        })
        .collect();
    picks.sort_by(|a, b| {
        let key = |i: &NewsItem| {
            (
                is_weak_lead(i),
                i.summary_quality != SummaryQuality::Llm,
                !i.is_paper,
            )
        };
        key(a).cmp(&key(b)).then_with(|| {
            b.metrics
                .final_score
                .partial_cmp(&a.metrics.final_score)
                .unwrap_or(std::cmp::Ordering::Equal)
        })
    });
    picks
}

fn area_desc_tr(area: Area) -> &'static str {
    match area {
        Area::Cs => "Programlama dilleri, derleyiciler, dağıtık sistemler, veritabanları, biçimsel doğrulama ve açık kaynak.",
        Area::Ai => "Büyük dil modelleri, otonom ajanlar, öğrenme kuramı, bilgisayarlı görü, robotik ve çıkarım motorları.",
        Area::Math => "Sayılar kuramı, kombinatorik, mantık, biçimsel kanıt asistanları (Lean 4 / Rocq), cebir ve analiz.",
        Area::Physics => "Kuantum hesaplama, yoğun madde, astrofizik, yüksek enerji kuramı ve optik/fotonik.",
        Area::Systems => "İşletim sistemleri, çekirdek, yarı iletkenler, bilgisayar mimarisi, ağ protokolleri ve siber güvenlik.",
        Area::Bio => "Biyoinformatik, hesaplamalı sinirbilim, genomik, protein tasarımı, malzeme bilimi ve temiz enerji.",
        Area::Crypto => "Sıfır-bilgi kanıtları (ZKP), kuantum-sonrası kriptografi, mutabakat protokolleri ve akıllı sözleşme güvenliği.",
        Area::Econ => "Makroekonomi, para politikası, ekonometri, kantitatif finans, piyasa tasarımı ve sanayi iktisadı.",
        Area::Geopolitics => "Küresel strateji, teknoloji ve çip jeopolitiği, savunma analizi, enerji güvenliği ve uluslararası hukuk.",
        Area::Philosophy => "Bilim felsefesi, biçimsel epistemoloji, karar ve oyun kuramı, bilişsel bilimler ve karmaşık sistemler.",
    }
}

const XQ_TR: &str = "<span class=\"xq\" title=\"Bu özet yapay zekâ ile yazılmadı; kaynağın ilk cümlelerinden otomatik çıkarıldı.\">otomatik çıkarım</span>";

fn is_extractive_flag(item: &NewsItem, stripped: bool) -> bool {
    // `summary_quality` from the engine wins; `stripped` still flags boilerplate in legacy issues.
    item.summary_quality == SummaryQuality::Extractive || stripped
}

/// True when a card's dek would add nothing: empty, a few characters, or the headline again
/// (common for extractive summaries of title-only posts). Mirrors `dekAddsNothing` in app.js.
pub fn dek_adds_nothing(dek: &str, headline: &str) -> bool {
    let norm = |s: &str| -> String {
        s.chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect()
    };
    let d = norm(dek);
    d.chars().count() < 12 || d == norm(headline)
}

fn dek_html(sum: &str, head: &str, clamp: &str) -> String {
    if dek_adds_nothing(sum, head) {
        return String::new();
    }
    format!("<p class=\"dek {clamp}\">{}</p>", latex_to_html_math(sum))
}

fn story_html(item: &NewsItem, cls: &str, clamp_head: &str, clamp_dek: &str) -> String {
    let area = item.area;
    let (sum, stripped) = card_summary(item);
    let head = clean_headline(&item.headline, &item.source_name);
    format!(
        "<article class=\"{cls}\"><p class=\"dl\"><a class=\"rn\" href=\"?area={slug}\" data-area=\"{slug}\">{num} · {short}</a><span class=\"src\">{src}</span>{paper}{xq}</p><h3 class=\"hl {clamp_head}\"><a href=\"?item={id_enc}\" data-item=\"{id}\">{head}</a></h3>{dek}</article>",
        slug = area.slug(),
        num = area.numeral(),
        short = escape_xml(area.short_label(true)),
        src = escape_xml(&item.source_name),
        paper = if item.is_paper { "<span class=\"badge\">Makale</span>" } else { "" },
        xq = if is_extractive_flag(item, stripped) { XQ_TR } else { "" },
        id_enc = encode_uri_component(&item.id),
        id = escape_xml(&item.id),
        dek = dek_html(&sum, &head, clamp_dek),
        head = latex_to_html_math(&head),
    )
}

fn rec_card_html(item: &NewsItem, seq: usize) -> String {
    let (sum, stripped) = card_summary(item);
    let head = clean_headline(&item.headline, &item.source_name);
    let mut badges = String::new();
    if item.is_top_pick {
        badges.push_str("<span class=\"badge seal\">Seçki</span>");
    }
    if item.is_paper {
        badges.push_str("<span class=\"badge\">Makale</span>");
    }
    if item.links.code_url.is_some() {
        badges.push_str("<span class=\"badge\">Kod</span>");
    }
    if is_extractive_flag(item, stripped) {
        badges.push_str(XQ_TR);
    }
    let source_link = sanitize_http_url(&item.url)
        .map(|u| {
            format!(
                "<a href=\"{}\" target=\"_blank\" rel=\"noopener\" class=\"act\">Kaynak ↗</a>",
                escape_xml(&u)
            )
        })
        .unwrap_or_default();
    format!(
        "<article class=\"rec\" data-item-id=\"{id}\"><p class=\"dl\"><span class=\"rn\">{seq:02}</span><span class=\"src\">{src}</span>{badges}</p><h3 class=\"hl clamp4\"><a class=\"name\" href=\"?item={id_enc}\" data-item=\"{id}\">{head}</a></h3>{dek}<div class=\"rec-f\"><a href=\"?item={id_enc}\" class=\"act go\" data-item=\"{id}\">Analiz</a>{source_link}<button type=\"button\" class=\"act\" data-cmp=\"{id}\" aria-pressed=\"false\">karşılaştır</button><button type=\"button\" class=\"act save\" data-save=\"{id}\" aria-pressed=\"false\" aria-label=\"Okuma listesine kaydet (s)\" title=\"Okuma listesine kaydet (s)\">☆</button></div></article>",
        id = escape_xml(&item.id),
        id_enc = encode_uri_component(&item.id),
        src = escape_xml(&item.source_name),
        dek = dek_html(&sum, &head, "clamp4"),
        head = latex_to_html_math(&head),
    )
}

fn group_thousands_tr(n: usize) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, ch) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push('.');
        }
        out.push(ch);
    }
    out
}

/// Pre-rendered Turkish front page (`<div class="home" data-pre="1">`) for first paint.
/// The markup mirrors `renderHomeView` in app.js so the hydrated page does not shift.
pub fn render_prerendered_home_html(issue: &DailyIssue) -> String {
    let localized = build_localized_issue(issue, true);
    let issue = &localized;
    let mut out = String::with_capacity(65536);
    out.push_str("<div class=\"home\" data-pre=\"1\">");

    let picks = front_page_picks(issue);
    let on_front: Vec<&str> = picks.iter().take(FRONT_PAGE_SLOTS).map(|i| i.id.as_str()).collect();
    if let Some(lead) = picks.first() {
        out.push_str("<section class=\"front\" aria-labelledby=\"h-front\"><h2 class=\"kicker\" id=\"h-front\">Manşet<span>her alanın en güçlü kaydı, puana göre</span></h2><div class=\"front-grid\">");
        out.push_str(&story_html(lead, "lead", "clamp5", "clamp5"));
        out.push_str("<div class=\"seconds\">");
        for it in picks.iter().skip(1).take(2) {
            out.push_str(&story_html(it, "second", "clamp4", "clamp4"));
        }
        out.push_str("</div></div>");
        let briefs: Vec<&&NewsItem> = picks.iter().skip(3).take(FRONT_PAGE_SLOTS - 3).collect();
        if !briefs.is_empty() {
            out.push_str("<ol class=\"briefs\">");
            for it in briefs {
                out.push_str("<li class=\"brief\">");
                out.push_str(&story_html(it, "brief-a", "clamp4", "clamp3"));
                out.push_str("</li>");
            }
            out.push_str("</ol>");
        }
        out.push_str("</section>");
    }

    out.push_str(&format!(
        "<p class=\"tally\"><span><b>{}</b> kayıt tarandı</span><span><b>{}</b> birincil kaynak</span><span><b>{}</b> kayıt seçildi</span><span><b>{}</b> seçki</span><span>her gün yenilenir</span></p>",
        group_thousands_tr(issue.stats.raw_items_scanned),
        issue.stats.sources_checked,
        issue.items.len(),
        issue.stats.top_picks_count
    ));

    out.push_str(&format!(
        "<section class=\"index\" aria-labelledby=\"h-fx\"><h2 class=\"kicker\" id=\"h-fx\">Fihrist<span>{} alan · {} kanonik etiket</span></h2><ol class=\"fx\">",
        Area::ALL.len(),
        CANON_TAGS.len()
    ));
    for area in Area::ALL {
        let cnt = issue.items.iter().filter(|i| i.area == area).count();
        out.push_str(&format!(
            "<li><a class=\"fx-a\" href=\"?area={slug}\" data-area=\"{slug}\"><span class=\"fx-n\">{num}</span><span class=\"fx-t\">{title}</span><span class=\"fx-c\">{cnt} kayıt</span></a></li>",
            slug = area.slug(),
            num = area.numeral(),
            title = escape_xml(area.title_tr()),
        ));
    }
    out.push_str("</ol><p class=\"tryq\"><span>Dene:</span>");
    for q in ["llm", "rust", "zkp", "quantum", "lean 4", "monetary-policy", "geopolitics", "epistemology"] {
        out.push_str(&format!(
            "<a class=\"chip\" href=\"?q={}\" data-q=\"{}\">{}</a>",
            encode_uri_component(q),
            escape_xml(q),
            escape_xml(q)
        ));
    }
    out.push_str("</p></section>");

    let mut seq = 1usize;
    for area in Area::ALL {
        let area_items: Vec<&NewsItem> = issue.items.iter().filter(|i| i.area == area).collect();
        if area_items.is_empty() {
            continue;
        }
        out.push_str(&format!(
            "<section class=\"area\" id=\"sec-{slug}\" aria-labelledby=\"h-{slug}\"><header class=\"area-h\"><span class=\"area-n\" aria-hidden=\"true\">{num}</span><h2 class=\"area-t\" id=\"h-{slug}\"><a href=\"?area={slug}\" data-area=\"{slug}\">{title}</a></h2><p class=\"area-d\">{desc}</p><a class=\"area-more\" href=\"?area={slug}\" data-area=\"{slug}\">Alanın tüm {cnt} kaydı →</a></header><div class=\"cols3\">",
            slug = area.slug(),
            num = area.numeral(),
            title = escape_xml(area.title_tr()),
            desc = escape_xml(area_desc_tr(area)),
            cnt = area_items.len(),
        ));
        // Items already on the front page are not repeated in their field's preview.
        let preview = area_items
            .iter()
            .filter(|i| !on_front.contains(&i.id.as_str()))
            .take(3);
        for item in preview {
            out.push_str(&rec_card_html(item, seq));
            seq += 1;
        }
        out.push_str("</div></section>");
    }

    out.push_str(&format!(
        "<p class=\"allbtn\"><a class=\"btn\" href=\"?all=1\" data-all=\"1\">Tüm {} kaydı tek listede gör →</a></p>",
        issue.items.len()
    ));
    out.push_str("</div>");
    out
}

/// Plain-text edition (`k/index.html` TR, `k/en/index.html` EN): no JavaScript at all.
fn build_static_directory_html(issue: &DailyIssue, is_tr: bool, version: &str) -> String {
    let css_href = if is_tr { "../style.css" } else { "../../style.css" };
    let icon_href = if is_tr { "../icons/icon-192.svg" } else { "../../icons/icon-192.svg" };
    let home_href = if is_tr { "../?lang=tr" } else { "../../?lang=en" };
    let other_lang_href = if is_tr { "en/" } else { "../" };
    let other_lang_lbl = if is_tr { "English" } else { "Türkçe" };
    let feed_href = if is_tr { "../feed.xml" } else { "../../feed.xml" };
    let (day, weekday) = long_date(&issue.date, is_tr);

    let title = if is_tr {
        format!("Ahbar — Sayı {} · {} · Düz metin baskı", issue.issue_number, day)
    } else {
        format!("Ahbar — Issue {} · {} · Plain-text edition", issue.issue_number, day)
    };

    let mut html = String::with_capacity(96 * 1024);
    html.push_str(&format!(
        "<!doctype html>\n<html lang=\"{}\">\n<head>\n<meta charset=\"utf-8\">\n",
        if is_tr { "tr" } else { "en" }
    ));
    html.push_str("<meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\n");
    html.push_str("<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; style-src 'self'; img-src 'self' data:; font-src 'self'; object-src 'none'; base-uri 'none'; form-action 'none'\">\n");
    html.push_str("<meta name=\"color-scheme\" content=\"light dark\">\n");
    html.push_str(&format!("<title>{}</title>\n", escape_xml(&title)));
    html.push_str(&format!("<link rel=\"icon\" href=\"{icon_href}\" type=\"image/svg+xml\">\n"));
    html.push_str(&format!("<link rel=\"stylesheet\" href=\"{css_href}?v={version}\">\n"));
    html.push_str("</head>\n<body class=\"static\">\n<div class=\"wrap\">\n");

    html.push_str("<header class=\"mast\">\n<div class=\"mast-top\">\n");
    html.push_str(&format!(
        "  <a class=\"plate\" href=\"{home_href}\"><svg class=\"enso\" viewBox=\"0 0 60 60\" aria-hidden=\"true\"><path d=\"M43 12A22 22 0 1 0 51 30\"/></svg><span>Ahbar</span></a>\n"
    ));
    html.push_str(&format!(
        "  <nav class=\"acts\" aria-label=\"{}\">\n",
        if is_tr { "Bağlantılar" } else { "Links" }
    ));
    html.push_str(&format!(
        "    <a class=\"lnk\" href=\"{home_href}\">{}</a>\n",
        if is_tr { "← Etkileşimli baskı" } else { "← Interactive edition" }
    ));
    html.push_str(&format!("    <a class=\"lnk\" href=\"{feed_href}\">Atom / RSS</a>\n"));
    html.push_str(&format!(
        "    <a class=\"lnk\" href=\"{other_lang_href}\" lang=\"{}\">{other_lang_lbl}</a>\n",
        if is_tr { "en" } else { "tr" }
    ));
    html.push_str("  </nav>\n</div>\n<div class=\"rule2\" aria-hidden=\"true\"></div>\n</header>\n\n");

    html.push_str("<main id=\"list\" class=\"fieldpage\">\n");
    html.push_str(&format!(
        "<h1 class=\"ph\">{} <span class=\"n\">{}</span></h1>\n",
        escape_xml(&if is_tr {
            format!("Sayı {} · {}, {}", issue.issue_number, day, weekday)
        } else {
            format!("Issue {} · {}, {}", issue.issue_number, weekday, day)
        }),
        issue.items.len()
    ));

    html.push_str("<p class=\"lede\">");
    let jlinks: Vec<String> = Area::ALL
        .iter()
        .map(|area| {
            format!(
                "<a href=\"#sec-{}\"><span class=\"rn\">{}</span> {}</a>",
                area.slug(),
                area.numeral(),
                escape_xml(area.short_label(is_tr))
            )
        })
        .collect();
    html.push_str(&jlinks.join(" · "));
    html.push_str("</p>\n");

    let mut seq = 1usize;
    for area in Area::ALL {
        let area_items: Vec<&NewsItem> = issue.items.iter().filter(|i| i.area == area).collect();
        if area_items.is_empty() {
            continue;
        }
        let a_title = if is_tr { area.title_tr() } else { area.title() };
        html.push_str(&format!(
            "<section class=\"area\" id=\"sec-{slug}\" aria-labelledby=\"h-{slug}\">\n<header class=\"area-h\"><span class=\"area-n\" aria-hidden=\"true\">{num}</span><h2 class=\"area-t\" id=\"h-{slug}\">{title}</h2><span class=\"area-more\">{cnt}</span></header>\n<div class=\"list\">\n",
            slug = area.slug(),
            num = area.numeral(),
            title = escape_xml(a_title),
            cnt = area_items.len()
        ));

        for item in area_items {
            let raw_head = if is_tr {
                item.headline_tr.as_deref().unwrap_or(&item.headline)
            } else {
                &item.headline
            };
            let raw_sum = if is_tr {
                item.summary_tr.as_deref().unwrap_or(&item.summary)
            } else {
                &item.summary
            };
            let head = clean_headline(raw_head, &item.source_name);
            let (sum, stripped) = strip_boilerplate(raw_sum);
            let safe_item_url = sanitize_http_url(&item.url);
            html.push_str(&format!(
                "<article class=\"rec\"><div class=\"fol\" aria-hidden=\"true\">{seq:02}</div><div class=\"rb\">"
            ));
            seq += 1;
            html.push_str(&format!(
                "<p class=\"dl\"><span class=\"src\">{}</span>{}</p>",
                escape_xml(&item.source_name),
                if is_extractive_flag(item, stripped) {
                    if is_tr {
                        "<span class=\"xq\">otomatik çıkarım</span>"
                    } else {
                        "<span class=\"xq\">extractive</span>"
                    }
                } else {
                    ""
                }
            ));
            match &safe_item_url {
                Some(u) => html.push_str(&format!(
                    "<h3 class=\"hl\"><a href=\"{}\" rel=\"noopener\">{}</a></h3>",
                    escape_xml(u),
                    latex_to_html_math(&head)
                )),
                None => html.push_str(&format!("<h3 class=\"hl\">{}</h3>", latex_to_html_math(&head))),
            }
            if !dek_adds_nothing(&sum, &head) {
                html.push_str(&format!("<p class=\"dek\">{}</p>", latex_to_html_math(&sum)));
            }
            if !item.tags.is_empty() {
                html.push_str("<p class=\"tags\">");
                html.push_str(
                    &item
                        .tags
                        .iter()
                        .map(|t| format!("<span>#{}</span>", escape_xml(t)))
                        .collect::<Vec<_>>()
                        .join(""),
                );
                html.push_str("</p>");
            }
            html.push_str("<div class=\"rec-f\">");
            if let Some(safe_pdf) = item.links.pdf_url.as_deref().and_then(sanitize_http_url) {
                html.push_str(&format!(
                    "<a class=\"act\" href=\"{}\" rel=\"noopener\">PDF</a>",
                    escape_xml(&safe_pdf)
                ));
            }
            if let Some(wb) = wayback_url(&item.url) {
                html.push_str(&format!(
                    "<a class=\"act\" href=\"{}\" rel=\"noopener\">{}</a>",
                    escape_xml(&wb),
                    if is_tr { "arşiv" } else { "archive" }
                ));
            }
            html.push_str("</div></div></article>\n");
        }
        html.push_str("</div>\n</section>\n");
    }

    html.push_str("</main>\n");
    html.push_str(&format!(
        "<footer><p class=\"colo\">{}</p></footer>\n",
        if is_tr {
            "Ahbar · düz metin baskı · JavaScript gerektirmez · içerik yapay zekâ destekli otomatik seçki"
        } else {
            "Ahbar · plain-text edition · no JavaScript required · AI-assisted automated selection"
        }
    ));
    html.push_str("</div>\n</body>\n</html>\n");
    html
}

// ---------------------------------------------------------------- asset versioning

/// FNV-1a 64-bit over the code assets → 12 hex chars. Deterministic, dependency-free.
pub fn asset_version(root_dir: &Path) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for name in VERSIONED_ASSETS {
        for b in name.bytes().chain(std::iter::once(0u8)) {
            h ^= u64::from(b);
            h = h.wrapping_mul(0x0000_0100_0000_01b3);
        }
        if let Ok(bytes) = fs::read(root_dir.join(name)) {
            // Ignore CR so CRLF (autocrlf) and LF checkouts hash identically.
            for b in bytes.into_iter().filter(|b| *b != 0x0d) {
                h ^= u64::from(b);
                h = h.wrapping_mul(0x0000_0100_0000_01b3);
            }
        }
    }
    format!("{:012x}", h & 0xffff_ffff_ffff)
}

/// Rewrites every `"<asset>?v=<anything>"` reference to `"<asset>?v=<version>"` and adds the
/// query to bare `"<asset>"` references.
pub fn set_asset_query_versions(html: &str, version: &str) -> String {
    let mut out = html.to_string();
    for asset in ["style.css", "app.js", "boot.js"] {
        let mut result = String::with_capacity(out.len() + 32);
        let mut rest = out.as_str();
        let needle = format!("\"{asset}");
        while let Some(pos) = rest.find(&needle) {
            let after = pos + needle.len();
            result.push_str(&rest[..after]);
            let tail = &rest[after..];
            if let Some(stripped) = tail.strip_prefix("?v=") {
                let end = stripped.find('"').unwrap_or(stripped.len());
                result.push_str("?v=");
                result.push_str(version);
                rest = &stripped[end..];
            } else if tail.starts_with('"') {
                result.push_str("?v=");
                result.push_str(version);
                rest = tail;
            } else {
                rest = tail;
            }
        }
        result.push_str(rest);
        out = result;
    }
    out
}

/// Replaces the `const VERSION = "...";` line of sw.js.
pub fn set_sw_version(sw_src: &str, version: &str) -> String {
    let mut out = String::with_capacity(sw_src.len() + 16);
    for line in sw_src.split_inclusive('\n') {
        if line.trim_start().starts_with("const VERSION = ") {
            let nl = if line.ends_with("\r\n") {
                "\r\n"
            } else if line.ends_with('\n') {
                "\n"
            } else {
                ""
            };
            out.push_str(&format!("const VERSION = \"{version}\";{nl}"));
        } else {
            out.push_str(line);
        }
    }
    out
}

fn stamp_service_worker(root_dir: &Path, version: &str) -> Result<(), String> {
    let sw_path = root_dir.join("sw.js");
    if !sw_path.exists() {
        return Ok(());
    }
    let src = fs::read_to_string(&sw_path).map_err(|e| e.to_string())?;
    let next = set_sw_version(&src, version);
    if next != src {
        fs::write(&sw_path, next).map_err(|e| e.to_string())?;
    }
    Ok(())
}

fn inject_prerender_into_index_html(
    root_dir: &Path,
    issue: &DailyIssue,
    version: &str,
) -> Result<(), String> {
    let index_path = root_dir.join("index.html");
    if !index_path.exists() {
        return Ok(());
    }
    let mut index_html = fs::read_to_string(&index_path).map_err(|e| e.to_string())?;

    // Legacy shells inlined style.css between markers; under CSP style-src 'self' that block
    // is replaced by a versioned stylesheet link.
    let start_marker = "<!-- INLINE_CSS_START -->";
    let end_marker = "<!-- INLINE_CSS_END -->";
    if let (Some(s_idx), Some(e_idx)) = (index_html.find(start_marker), index_html.find(end_marker)) {
        if s_idx < e_idx {
            index_html.replace_range(
                s_idx..e_idx + end_marker.len(),
                "<link rel=\"stylesheet\" href=\"style.css\">",
            );
        }
    }

    let pre_start = "<!-- PRERENDER_START -->";
    let pre_end = "<!-- PRERENDER_END -->";
    if let (Some(s_idx), Some(e_idx)) = (index_html.find(pre_start), index_html.find(pre_end)) {
        if s_idx < e_idx {
            let pre_html = render_prerendered_home_html(issue);
            let replacement = format!("{}\n{}\n", pre_start, pre_html);
            index_html.replace_range(s_idx..e_idx, &replacement);
        }
    }

    stamp_masthead(&mut index_html, issue);

    index_html = set_asset_query_versions(&index_html, version);
    fs::write(&index_path, index_html).map_err(|e| e.to_string())?;
    Ok(())
}

/// Writes the issue number, edition, date and record count into the static masthead, which is
/// what search engines and readers without JavaScript see. The headline sentence belongs to the
/// page: only its two numbers are replaced. A missing place is reported and skipped.
fn stamp_masthead(html: &mut String, issue: &DailyIssue) {
    let (day, weekday) = long_date(&issue.date, true);
    let edition = match issue.edition_type {
        EditionType::Weekend => "Hafta sonu baskısı",
        EditionType::Daily => "Günlük baskı",
    };
    let missing = |what: &str| println!("::warning::index.html içinde {what} bulunamadı; eski metin kaldı.");

    for (id, text) in [
        ("ear-l", format!("<b>Sayı {}</b> · {edition}", issue.issue_number)),
        ("ear-r", format!("<b>{}</b> · {}", escape_xml(&day), escape_xml(&weekday))),
    ] {
        match element_text_range(html, id) {
            Some(range) => html.replace_range(range, &text),
            None => missing(&format!("id=\"{id}\"")),
        }
    }

    static NUMBERS: OnceLock<[Regex; 2]> = OnceLock::new();
    let [number, count] = NUMBERS.get_or_init(|| {
        [r"Sayı \d+", r"<em>\d+</em>"].map(|p| Regex::new(p).expect("valid masthead pattern"))
    });
    let Some(range) = element_text_range(html, "hero") else {
        return missing("id=\"hero\"");
    };
    let hero = html[range.clone()].to_string();
    if !number.is_match(&hero) || !count.is_match(&hero) {
        return missing("başlıktaki sayı ve kayıt adedi");
    }
    let hero = number.replace(&hero, format!("Sayı {}", issue.issue_number));
    let hero = count.replace(&hero, format!("<em>{}</em>", issue.items.len()));
    html.replace_range(range, &hero);
}

/// Byte range of the content of the element with this id. Enough for the masthead, whose
/// elements never contain another element of their own kind.
fn element_text_range(html: &str, id: &str) -> Option<std::ops::Range<usize>> {
    let at = html.find(&format!(" id=\"{id}\""))?;
    let open = html[..at].rfind('<')?;
    let tag: String = html[open + 1..].chars().take_while(char::is_ascii_alphanumeric).collect();
    let start = at + html[at..].find('>')? + 1;
    let end = start + html[start..].find(&format!("</{tag}>"))?;
    Some(start..end)
}

fn update_archive_index(data_dir: &Path, issue: &DailyIssue) -> Result<(), String> {
    let archive_path = data_dir.join("archive.json");
    let mut entries: Vec<ArchiveEntry> = if archive_path.exists() {
        let raw = fs::read_to_string(&archive_path).unwrap_or_default();
        serde_json::from_str(&raw).unwrap_or_default()
    } else {
        Vec::new()
    };

    entries.retain(|e| e.date != issue.date);

    let top_headlines: Vec<String> = issue
        .items
        .iter()
        .filter(|i| i.is_top_pick)
        .take(3)
        .map(|i| clean_headline(&i.headline, &i.source_name))
        .collect();

    entries.push(ArchiveEntry {
        issue_number: issue.issue_number,
        date: issue.date.clone(),
        edition_type: issue.edition_type,
        qualified_items: issue.stats.qualified_items,
        top_picks_count: issue.stats.top_picks_count,
        top_headlines,
    });

    entries.sort_by(|a, b| b.date.cmp(&a.date));

    let total = entries.len();
    for (idx, entry) in entries.iter_mut().enumerate() {
        entry.issue_number = (total - idx) as u32;
    }

    let json = serde_json::to_string_pretty(&entries).map_err(|e| e.to_string())?;
    fs::write(archive_path, json).map_err(|e| e.to_string())?;
    Ok(())
}

fn emit_tags_metadata(data_dir: &Path) -> Result<(), String> {
    let list: Vec<serde_json::Value> = CANON_TAGS
        .iter()
        .map(|t| {
            serde_json::json!({
                "slug": t.slug,
                "label": t.label,
                "area": t.area_slug
            })
        })
        .collect();
    let json = serde_json::to_string_pretty(&list).map_err(|e| e.to_string())?;
    fs::write(data_dir.join("tags.json"), json).map_err(|e| e.to_string())?;
    Ok(())
}

fn build_podcast_feed(issue: &DailyIssue, base_url: &str) -> String {
    let base = base_url.trim_end_matches('/');
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<rss version=\"2.0\" xmlns:itunes=\"http://www.itunes.com/dtds/podcast-1.0.dtd\" xmlns:content=\"http://purl.org/rss/1.0/modules/content/\">\n");
    xml.push_str("  <channel>\n");
    xml.push_str("    <title>Ahbar — Günlük Bilim ve Teknoloji Sesli Bülteni</title>\n");
    xml.push_str(&format!("    <link>{}/</link>\n", escape_xml(base)));
    xml.push_str("    <description>Yazılım mimarisi, yapay zekâ, matematik, kuantum fiziği, biyoteknoloji, kriptografi, ekonomi ve jeopolitik alanlarında günlük 5 dakikalık teknik sesli özet.</description>\n");
    xml.push_str("    <language>tr</language>\n");
    xml.push_str("    <itunes:author>Ahbar Autonomous Synthesizer</itunes:author>\n");
    xml.push_str("    <itunes:category text=\"Technology\"/>\n");
    xml.push_str("    <itunes:category text=\"Science\"/>\n");
    xml.push_str(&format!(
        "    <itunes:image href=\"{}/icons/icon-512.svg\"/>\n",
        escape_xml(base)
    ));
    xml.push_str("    <itunes:explicit>false</itunes:explicit>\n");

    let mut picks = Vec::new();
    for area in Area::ALL {
        if let Some(item) = issue
            .items
            .iter()
            .find(|i| i.area == area && i.is_top_pick)
            .or_else(|| issue.items.iter().find(|i| i.area == area))
        {
            picks.push(item);
        }
    }

    let mut desc_builder = String::new();
    desc_builder.push_str(&format!(
        "Ahbar Sayı #{} ({}):\n\n",
        issue.issue_number, issue.date
    ));
    for (idx, item) in picks.iter().enumerate() {
        let title = clean_headline(
            item.headline_tr.as_deref().unwrap_or(&item.headline),
            &item.source_name,
        );
        let (summary, _) = strip_boilerplate(item.summary_tr.as_deref().unwrap_or(&item.summary));
        desc_builder.push_str(&format!(
            "{}. [{}] {}\n{}\n\n",
            idx + 1,
            item.area.title_tr(),
            title,
            summary
        ));
    }

    xml.push_str("    <item>\n");
    xml.push_str(&format!(
        "      <title>Ahbar Günlük Bülten — Sayı #{} ({})</title>\n",
        issue.issue_number,
        escape_xml(&issue.date)
    ));
    xml.push_str(&format!(
        "      <link>{}/?date={}</link>\n",
        escape_xml(base),
        escape_xml(&issue.date)
    ));
    xml.push_str(&format!(
        "      <guid isPermaLink=\"false\">ahbar:podcast:{}:issue:{}</guid>\n",
        escape_xml(&issue.date),
        issue.issue_number
    ));
    xml.push_str(&format!(
        "      <pubDate>{}</pubDate>\n",
        escape_xml(&issue.generated_at)
    ));
    xml.push_str(&format!(
        "      <description>{}</description>\n",
        escape_xml(&desc_builder)
    ));
    xml.push_str("      <itunes:duration>300</itunes:duration>\n");
    xml.push_str("    </item>\n");
    xml.push_str("  </channel>\n");
    xml.push_str("</rss>\n");
    xml
}

fn build_atom_feed(
    title: &str,
    subtitle: &str,
    base_url: &str,
    self_rel: &str,
    updated_iso: &str,
    items: &[NewsItem],
) -> String {
    let base = base_url.trim_end_matches('/');
    let mut xml = String::new();
    xml.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    xml.push_str("<feed xmlns=\"http://www.w3.org/2005/Atom\">\n");
    xml.push_str(&format!("  <title>{}</title>\n", escape_xml(title)));
    xml.push_str(&format!("  <subtitle>{}</subtitle>\n", escape_xml(subtitle)));
    xml.push_str(&format!(
        "  <link href=\"{}/{}\" rel=\"self\" type=\"application/atom+xml\"/>\n",
        escape_xml(base),
        escape_xml(self_rel)
    ));
    xml.push_str(&format!("  <link href=\"{}/\"/>\n", escape_xml(base)));
    xml.push_str(&format!(
        "  <id>{}/{}</id>\n",
        escape_xml(base),
        escape_xml(self_rel)
    ));
    xml.push_str(&format!("  <updated>{}</updated>\n", escape_xml(updated_iso)));

    for item in items.iter().take(40) {
        let item_detail_url = format!(
            "{}/?issue={}&item={}",
            base,
            encode_uri_component(&item.issue_date),
            encode_uri_component(&item.id)
        );
        let safe_url = sanitize_http_url(&item.url).unwrap_or_else(|| item_detail_url.clone());
        // `<updated>` is mandatory in Atom; an undated record gets the time of the issue.
        let entry_updated = if item.published_at.trim().is_empty() {
            updated_iso
        } else {
            &item.published_at
        };
        xml.push_str("  <entry>\n");
        xml.push_str(&format!(
            "    <title>{}</title>\n",
            escape_xml(&clean_headline(&item.headline, &item.source_name))
        ));
        xml.push_str(&format!(
            "    <link href=\"{}\"/>\n",
            escape_xml(&item_detail_url)
        ));
        xml.push_str(&format!(
            "    <link rel=\"related\" href=\"{}\"/>\n",
            escape_xml(&safe_url)
        ));
        xml.push_str(&format!(
            "    <id>{}/item/{}</id>\n",
            escape_xml(base),
            escape_xml(&item.id)
        ));
        xml.push_str(&format!(
            "    <updated>{}</updated>\n",
            escape_xml(entry_updated)
        ));
        xml.push_str(&format!(
            "    <summary type=\"html\">{}</summary>\n",
            escape_xml(&format!(
                "<p>{}</p><p><strong>Source:</strong> <a href=\"{}\">{}</a> · <strong>Tags:</strong> {}</p>",
                escape_xml(&item.summary),
                escape_xml(&safe_url),
                escape_xml(&item.source_name),
                item.tags
                    .iter()
                    .map(|t| format!("#{}", escape_xml(t)))
                    .collect::<Vec<_>>()
                    .join(" ")
            ))
        ));
        xml.push_str("  </entry>\n");
    }

    xml.push_str("</feed>\n");
    xml
}

pub fn escape_xml(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;

    fn item(id: &str, area: &str, top: bool, score: f64, headline: &str, source: &str) -> serde_json::Value {
        json!({
            "id": id,
            "issue_date": "2026-11-28",
            "issue_number": 41,
            "area": area,
            "is_top_pick": top,
            "is_paper": true,
            "headline": headline,
            "summary": "Bilgisayar Bilimi & Yazılım alanında Kaynak X tarafından yayımlanan teknik araştırma ve analiz raporu: Real abstract sentence.",
            "headline_tr": format!("TR {headline}"),
            "summary_tr": "Bilgisayar Bilimi & Yazılım alanında Kaynak X tarafından yayımlanan teknik araştırma ve analiz raporu: Gerçek cümle.",
            "detail": {
                "problem_context": "ctx",
                "method_architecture": "method",
                "findings_tradeoffs": "findings",
                "bibtex": "@article{x}"
            },
            "original_title": "Original",
            "authors": ["A. Author"],
            "source_name": source,
            "url": "https://example.org/paper?a=1&b=2#frag",
            "links": {
                "pdf_url": "https://example.org/paper.pdf",
                "clustered_sources": [{"source_name": "HN", "title": "t", "url": "https://news.ycombinator.com/item?id=1", "points": 3}]
            },
            "tags": ["rust", "compilers"],
            "metrics": {"base_score": 1.0, "llm_novelty": 1.0, "llm_rigor": 1.0, "final_score": score, "community_points": 0, "cross_source_count": 1},
            "published_at": "2026-11-28T05:00:00Z"
        })
    }

    fn sample_issue() -> DailyIssue {
        serde_json::from_value(json!({
            "issue_number": 41,
            "date": "2026-11-28",
            "edition_type": "weekend",
            "generated_at": "2026-11-28T05:00:00Z",
            "stats": {"sources_checked": 92, "sources_healthy": 72, "raw_items_scanned": 1613, "clusters_formed": 10, "qualified_items": 3, "top_picks_count": 2},
            "items": [
                item("cs-1", "cs", true, 9.0, "Verified JIT <fast> — Kaynak X (Computer Science & Software)", "Kaynak X"),
                item("ai-1", "ai", true, 12.0, "Agents that plan", "Lab Blog"),
                item("ai-2", "ai", false, 15.0, "Second AI story", "Lab Blog")
            ]
        }))
        .expect("sample issue deserializes")
    }

    fn temp_root(tag: &str) -> PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!("ahbar-emit-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&dir).expect("temp dir");
        dir
    }

    #[test]
    fn escape_xml_escapes_all_five_entities() {
        assert_eq!(escape_xml("<a href=\"x\">O'Neil & co</a>"), "&lt;a href=&quot;x&quot;&gt;O&apos;Neil &amp; co&lt;/a&gt;");
    }

    #[test]
    fn clean_headline_strips_source_and_area_suffix() {
        assert_eq!(
            clean_headline("Show HN: e-ink frame — Show HN (Trending Repos & Tools) (Bilgisayar Bilimi & Yazılım)", "Show HN (Trending Repos & Tools)"),
            "Show HN: e-ink frame"
        );
        assert_eq!(clean_headline("Foo — Bar", "Bar"), "Foo");
        assert_eq!(clean_headline("Plain title", "Bar"), "Plain title");
        // Parentheses that are not an area title are kept.
        assert_eq!(clean_headline("Lean 4 (preview)", "Bar"), "Lean 4 (preview)");
        // Never reduces a headline to nothing.
        assert_eq!(clean_headline(" — Bar", "Bar"), "— Bar");
        assert_eq!(clean_headline("Rényi multi-entropy (Physics, Quantum & Space)", "arXiv"), "Rényi multi-entropy");
    }

    #[test]
    fn strip_boilerplate_removes_fallback_prefix_only() {
        let (t, hit) = strip_boilerplate("Fizik alanında arXiv (quant-ph) tarafından yayımlanan hakemli/ön-baskı araştırma makalesi: We compute X.");
        assert!(hit);
        assert_eq!(t, "We compute X.");
        let (t2, hit2) = strip_boilerplate("A normal summary: with a colon.");
        assert!(!hit2);
        assert_eq!(t2, "A normal summary: with a colon.");
    }

    #[test]
    fn wayback_url_is_percent_encoded_and_rejects_non_http() {
        assert_eq!(
            wayback_url("https://example.org/p?a=1&b=2#f").as_deref(),
            Some("https://web.archive.org/web/*/https%3A%2F%2Fexample.org%2Fp%3Fa%3D1%26b%3D2%23f")
        );
        assert_eq!(wayback_url("javascript:alert(1)"), None);
        assert_eq!(encode_uri_component("a b/ç"), "a%20b%2F%C3%A7");
    }

    #[test]
    fn long_date_formats_turkish_and_english() {
        assert_eq!(long_date("2026-11-28", true), ("28 Kasım 2026".to_string(), "Cumartesi".to_string()));
        assert_eq!(long_date("2026-11-28T05:00:00Z", false), ("28 November 2026".to_string(), "Saturday".to_string()));
        assert_eq!(long_date("not-a-date", true).0, "not-a-date");
    }

    #[test]
    fn summary_quality_flows_into_json_and_flags() {
        let mut issue = sample_issue();
        assert_eq!(issue.items[0].summary_quality, SummaryQuality::Llm, "missing field defaults to llm");
        issue.items[0].summary_quality = SummaryQuality::Extractive;
        let lite = build_lite_value(&issue).expect("lite");
        assert_eq!(lite["items"][0]["summary_quality"], "extractive");
        assert_eq!(lite["items"][1]["summary_quality"], "llm");
        assert!(is_extractive_flag(&issue.items[0], false));
        assert!(!is_extractive_flag(&issue.items[1], false));
        assert!(is_extractive_flag(&issue.items[1], true), "boilerplate-stripped legacy text is still flagged");
    }

    #[test]
    fn every_localized_record_names_the_language_it_is_really_in() {
        let mut issue = sample_issue();
        issue.items[1].headline_tr = None; // summary_tr alone would print a half-translated record
        issue.items[2].summary_tr = Some("  ".into());

        let tr = build_localized_issue(&issue, true);
        let langs: Vec<_> = tr.items.iter().map(|i| i.content_lang.as_deref()).collect();
        assert_eq!(langs, [Some("tr"), Some("en"), Some("en")]);
        assert!(tr.items[0].headline.starts_with("TR "));
        assert_eq!(tr.items[1].headline, issue.items[1].headline);
        assert_eq!(tr.items[1].summary, issue.items[1].summary, "record stays wholly English");

        let en = build_localized_issue(&issue, false);
        assert!(en.items.iter().all(|i| i.content_lang.as_deref() == Some("en")));
        let lite = build_lite_value(&tr).unwrap();
        assert_eq!(lite["items"][0]["content_lang"], "tr");
    }

    #[test]
    fn issues_published_before_the_new_fields_still_load() {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/issues");
        let mut loaded = 0;
        for entry in fs::read_dir(dir).unwrap().flatten() {
            let text = fs::read_to_string(entry.path()).unwrap();
            if text.contains("\"lite\":true") {
                continue; // lite payloads carry no detail and are never read back as an issue
            }
            let issue: DailyIssue = serde_json::from_str(&text)
                .unwrap_or_else(|e| panic!("{}: {e}", entry.path().display()));
            assert!(!issue.items.is_empty());
            loaded += 1;
        }
        assert!(loaded > 0);
    }

    #[test]
    fn atom_entries_have_a_date_a_lasting_link_and_a_stable_id() {
        let mut issue = sample_issue();
        issue.items[0].published_at = String::new();
        let xml = build_atom_feed("t", "s", "https://x.org", "feed.xml", "2026-12-22T05:00:00Z", &issue.items);
        assert!(!xml.contains("<updated></updated>"));
        assert_eq!(xml.matches("<updated>2026-12-22T05:00:00Z</updated>").count(), 2);
        // The link names its issue; the id stays as it was, or readers would show old entries anew.
        assert!(xml.contains("<link href=\"https://x.org/?issue=2026-11-28&amp;item=cs-1\"/>"));
        assert!(xml.contains("<id>https://x.org/item/cs-1</id>"));
    }

    #[test]
    fn weak_leads_are_demoted_from_front_page() {
        let mut issue = sample_issue();
        // ai-1 becomes a changelog with the best score; ai-2 is a normal story in the same area.
        issue.items[1].headline = "Discord Changelog November 25".to_string();
        issue.items[1].original_title = "Discord Changelog November 25".to_string();
        issue.items[1].metrics.final_score = 99.0;
        let ids: Vec<&str> = front_page_picks(&issue).iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["ai-2", "cs-1"], "weak top pick must not lead; got {ids:?}");

        // Only a weak item in the area: it stays on the page but sorts after non-weak picks.
        issue.items.remove(2);
        let ids: Vec<&str> = front_page_picks(&issue).iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["cs-1", "ai-1"]);

        for h in ["Security updates for Debian", "Foo v2.3.1 released", "Show HN: tiny db", "Release notes 4.0", "Tool 1.2.3"] {
            let mut it = issue.items[0].clone();
            it.headline = h.to_string();
            it.original_title = h.to_string();
            assert!(is_weak_lead(&it), "{h}");
        }
        let mut ok = issue.items[0].clone();
        ok.headline = "Verified JIT compilation for Rust".to_string();
        ok.original_title = "Verified JIT compilation for Rust".to_string();
        assert!(!is_weak_lead(&ok));
    }

    #[test]
    fn llm_summaries_and_papers_lead_the_front_page() {
        let mut issue = sample_issue();
        // cs-1: extractive but top score; ai-1: LLM paper; math-1: LLM non-paper, high score.
        issue.items[0].summary_quality = SummaryQuality::Extractive;
        issue.items[0].metrics.final_score = 50.0;
        issue.items.remove(2);
        let mut m = issue.items[1].clone();
        m.id = "math-1".to_string();
        m.area = Area::Math;
        m.is_paper = false;
        m.metrics.final_score = 40.0;
        issue.items.push(m);
        let ids: Vec<&str> = front_page_picks(&issue).iter().map(|i| i.id.as_str()).collect();
        assert_eq!(ids, vec!["ai-1", "math-1", "cs-1"]);
    }

    #[test]
    fn front_page_picks_one_per_area_ranked_by_score() {
        let issue = sample_issue();
        let ids: Vec<&str> = front_page_picks(&issue).iter().map(|i| i.id.as_str()).collect();
        // ai-1 is the AI top pick (ai-2 has a higher score but is not a top pick).
        assert_eq!(ids, vec!["ai-1", "cs-1"]);
    }

    #[test]
    fn front_page_items_are_not_repeated_in_field_previews() {
        let issue = sample_issue();
        let html = render_prerendered_home_html(&issue);
        let sections = html.split("<section class=\"area\"").skip(1).collect::<String>();
        assert!(!sections.contains("data-item-id=\"ai-1\""), "front-page lead repeated in its field");
        assert!(sections.contains("data-item-id=\"ai-2\""), "the rest of the field is still shown");
    }

    #[test]
    fn dek_that_repeats_the_headline_is_dropped() {
        assert!(dek_adds_nothing("UChicago qubits hold state longer.", "UChicago qubits hold state longer"));
        assert!(dek_adds_nothing("Comments", "Some headline"));
        assert!(!dek_adds_nothing("The team kept a qubit coherent for a second.", "UChicago qubits"));
    }

    #[test]
    fn asset_query_versions_replace_existing_and_bare_refs() {
        let html = r#"<link rel="stylesheet" href="style.css?v=dev"><script src="boot.js"></script><script src="app.js?v=old" data-x=""></script><a href="style.css.map">"#;
        let out = set_asset_query_versions(html, "abc123");
        assert!(out.contains(r#"href="style.css?v=abc123""#));
        assert!(out.contains(r#"src="boot.js?v=abc123""#));
        assert!(out.contains(r#"src="app.js?v=abc123" data-x="""#));
        assert!(out.contains(r#"href="style.css.map""#));
        assert_eq!(set_asset_query_versions(&out, "abc123"), out, "idempotent");
    }

    #[test]
    fn sw_version_line_is_rewritten() {
        let src = "/* c */\r\nconst VERSION = \"dev\";\r\nconst X = 1;\n";
        let out = set_sw_version(src, "f00d");
        assert_eq!(out, "/* c */\r\nconst VERSION = \"f00d\";\r\nconst X = 1;\n");
    }

    #[test]
    fn lite_payload_drops_detail_and_clusters_but_keeps_card_fields() {
        let issue = build_localized_issue(&sample_issue(), true);
        let v = build_lite_value(&issue).expect("lite");
        assert_eq!(v["lite"], json!(true));
        let first = &v["items"][0];
        assert!(first.get("detail").is_none());
        assert!(first["links"].get("clustered_sources").is_none());
        assert_eq!(first["links"]["pdf_url"], json!("https://example.org/paper.pdf"));
        assert_eq!(first["headline"], json!("TR Verified JIT <fast> — Kaynak X (Computer Science & Software)"));
        assert!(first.get("headline_tr").is_none());
    }

    #[test]
    fn emit_all_writes_lite_payloads_versioned_shell_and_strict_static_pages() {
        let root = temp_root("all");
        fs::write(root.join("style.css"), "body{}").unwrap();
        fs::write(root.join("app.js"), "1").unwrap();
        fs::write(root.join("boot.js"), "2").unwrap();
        fs::write(root.join("manifest.json"), "{}").unwrap();
        fs::write(root.join("sw.js"), "const VERSION = \"dev\";\n").unwrap();
        fs::write(
            root.join("index.html"),
            "<head><!-- INLINE_CSS_START --><style>old</style><!-- INLINE_CSS_END --><script src=\"boot.js?v=dev\"></script></head><main><!-- PRERENDER_START -->\n<!-- PRERENDER_END --></main><script src=\"app.js?v=dev\"></script>",
        )
        .unwrap();

        let issue = sample_issue();
        emit_all(&root, &issue, &[], "https://example.org/ahbar").expect("emit");
        let version = asset_version(&root);
        assert_eq!(version.len(), 12);

        let index = fs::read_to_string(root.join("index.html")).unwrap();
        assert!(!index.contains("<style>"), "inline CSS must be gone under style-src 'self'");
        assert!(index.contains(&format!("style.css?v={version}")));
        assert!(index.contains(&format!("app.js?v={version}")));
        assert!(index.contains(&format!("boot.js?v={version}")));
        assert!(index.contains("class=\"lead\""));
        assert!(index.contains("Verified JIT &lt;fast&gt;"), "headline escaped and cleaned");
        assert!(!index.contains("— Kaynak X"), "source suffix stripped from headline");
        assert!(index.contains("otomatik çıkarım"), "boilerplate summary flagged as extractive");
        assert!(!index.contains(" style=\""), "no inline style attributes");

        let sw = fs::read_to_string(root.join("sw.js")).unwrap();
        assert!(sw.contains(&format!("const VERSION = \"{version}\";")));

        for lang in ["tr", "en"] {
            let lite = fs::read_to_string(root.join(format!("data/latest.{lang}.lite.json"))).unwrap();
            let full = fs::read_to_string(root.join(format!("data/latest.{lang}.json"))).unwrap();
            assert!(lite.len() < full.len());
            assert!(!lite.contains("\"detail\""));
            assert!(root.join(format!("data/issues/2026-11-28.{lang}.lite.json")).exists());
        }

        let k = fs::read_to_string(root.join("k/index.html")).unwrap();
        assert!(!k.contains("unsafe-inline"));
        assert!(k.contains("https://web.archive.org/web/*/https%3A%2F%2Fexample.org%2Fpaper%3Fa%3D1%26b%3D2%23frag"));
        assert!(k.contains(&format!("../style.css?v={version}")));
        let k_en = fs::read_to_string(root.join("k/en/index.html")).unwrap();
        assert!(k_en.contains("lang=\"en\""));

        // Changing a code asset changes the version.
        fs::write(root.join("app.js"), "changed").unwrap();
        assert_ne!(asset_version(&root), version);

        let _ = fs::remove_dir_all(&root);
    }

    #[test]
    fn static_directory_pages_flag_extractive_summary_quality_without_boilerplate() {
        let mut issue = sample_issue();
        // Clean summaries (no boilerplate prefix), one Extractive and two Llm.
        for it in &mut issue.items {
            it.summary = "Clean technical summary without boilerplate.".to_string();
            it.summary_tr = Some("Dolgusuz temiz teknik özet.".to_string());
            it.summary_quality = SummaryQuality::Llm;
        }
        issue.items[1].summary_quality = SummaryQuality::Extractive;

        let html_tr = build_static_directory_html(&issue, true, "abc123");
        let html_en = build_static_directory_html(&issue, false, "abc123");

        assert_eq!(
            html_tr.matches("<span class=\"xq\">otomatik çıkarım</span>").count(),
            1,
            "k/index.html must flag exactly the Extractive item even without boilerplate"
        );
        assert_eq!(
            html_en.matches("<span class=\"xq\">extractive</span>").count(),
            1,
            "k/en/index.html must flag exactly the Extractive item even without boilerplate"
        );
    }

    /// The masthead stood at issue 41 of 28 November for weeks.
    #[test]
    fn masthead_follows_the_issue_and_survives_a_changed_page() {
        let issue = sample_issue();
        let mut html = "<p class=\"ear\" id=\"ear-l\"><b>Sayı 1</b> · eski</p>\n<p id=\"ear-r\">eski</p>\n<h1 class=\"hero\" id=\"hero\">Sayı 1: <em>90</em> kayıt, 3 dilde.</h1><p>kalan</p>".to_string();
        stamp_masthead(&mut html, &issue);
        let (no, n) = (issue.issue_number, issue.items.len());
        assert_eq!(
            html,
            format!("<p class=\"ear\" id=\"ear-l\"><b>Sayı {no}</b> · Hafta sonu baskısı</p>\n<p id=\"ear-r\"><b>28 Kasım 2026</b> · Cumartesi</p>\n<h1 class=\"hero\" id=\"hero\">Sayı {no}: <em>{n}</em> kayıt, 3 dilde.</h1><p>kalan</p>")
        );
        let once = html.clone();
        stamp_masthead(&mut html, &issue);
        assert_eq!(html, once, "idempotent");

        for odd in ["", "<main></main>", "<h1 id=\"hero\">Başka bir cümle</h1>", "<p id=\"ear-l\">", "<p id=\"ear-l\""] {
            let mut html = odd.to_string();
            stamp_masthead(&mut html, &issue);
            assert_eq!(html, odd);
        }
    }

    #[test]
    fn plain_text_edition_does_not_print_the_headline_twice() {
        let mut issue = sample_issue();
        issue.items.truncate(1);
        issue.items[0].headline = "A headline that says everything".into();
        issue.items[0].summary = "A headline that says everything.".into();
        assert!(!build_static_directory_html(&issue, false, "v").contains("class=\"dek\""));
        issue.items[0].summary = "The team measured something new.".into();
        assert!(build_static_directory_html(&issue, false, "v").contains("class=\"dek\""));
    }

    #[test]
    fn committed_sw_and_index_match_current_asset_version() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
        let expected = asset_version(&root);
        let sw = fs::read_to_string(root.join("sw.js")).expect("read sw.js");
        let index = fs::read_to_string(root.join("index.html")).expect("read index.html");

        assert!(
            sw.contains(&format!("const VERSION = \"{expected}\";")),
            "sw.js VERSION must match asset_version() = {expected}"
        );
        for asset in ["style.css", "boot.js", "app.js"] {
            assert!(
                index.contains(&format!("{asset}?v={expected}")),
                "index.html must reference {asset}?v={expected}"
            );
        }
    }
}
