//! Fallback Turkish for records no model summarized: Google's public, key-less translate endpoint,
//! with formulas and technical terms protected. It is an unofficial service that may refuse a
//! runner at any time, so every failure is counted and reported, and a refusal stops it for the run.

use ahbar_shared::{split_math, Segment};
use regex::Regex;
use reqwest::{Client, StatusCode};
use std::collections::BTreeMap;
use std::sync::{Mutex, OnceLock};

const GTX_ENDPOINT: &str = "https://translate.googleapis.com/translate_a/single";
/// After this many failures in a row of any kind the endpoint is left alone for this run.
const FAILURE_TRIP: usize = 5;

#[derive(Debug, Default)]
struct GtxState {
    done: usize,
    failures: BTreeMap<String, usize>,
    in_a_row: usize,
    stopped: bool,
    skipped: usize,
}

#[derive(Debug)]
pub struct GtxTranslator {
    endpoint: String,
    state: Mutex<GtxState>,
}

impl Default for GtxTranslator {
    fn default() -> Self {
        Self::with_endpoint(GTX_ENDPOINT)
    }
}

impl GtxTranslator {
    pub fn with_endpoint(endpoint: &str) -> Self {
        Self { endpoint: endpoint.to_string(), state: Mutex::default() }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, GtxState> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Translates English text to Turkish, or returns `None` and records why it could not.
    pub async fn translate(&self, client: &Client, input: &str) -> Option<String> {
        {
            let mut st = self.lock();
            if st.stopped {
                st.skipped += 1;
                return None;
            }
        }
        match request_gtx(client, &self.endpoint, input).await {
            Ok(text) => {
                let mut st = self.lock();
                st.done += 1;
                st.in_a_row = 0;
                Some(text)
            }
            Err((reason, refused)) => {
                let mut st = self.lock();
                st.in_a_row += 1;
                *st.failures.entry(reason.clone()).or_insert(0) += 1;
                println!("[Ahbar Engine] Turkish fallback translation failed: {reason}");
                if refused || st.in_a_row >= FAILURE_TRIP {
                    st.stopped = true;
                    println!("::warning::Çeviri yedeği bu koşuda kapatıldı: {reason}");
                }
                None
            }
        }
    }

    /// One line for the run log; `None` when nothing went wrong.
    pub fn failure_report(&self) -> Option<String> {
        let st = self.lock();
        if st.failures.is_empty() {
            return None;
        }
        let reasons: Vec<String> =
            st.failures.iter().map(|(why, n)| format!("{why}: {n}")).collect();
        Some(format!(
            "Çeviri yedeği: {} başarılı, {} başarısız ({}), {} kayıt denenmeden atlandı",
            st.done,
            st.failures.values().sum::<usize>(),
            reasons.join(", "),
            st.skipped
        ))
    }
}

/// Sends one text. The error says what happened and whether the service refused us outright.
async fn request_gtx(
    client: &Client,
    endpoint: &str,
    input: &str,
) -> Result<String, (String, bool)> {
    let (math_masked, math_spans) = mask_latex_spans(input);
    let (masked, acronym_spans) = mask_acronyms(&math_masked);
    let network = |e: reqwest::Error| {
        (if e.is_timeout() { "zaman aşımı" } else { "ağ hatası" }.to_string(), false)
    };
    let resp = client
        .get(endpoint)
        .query(&[
            ("client", "gtx"),
            ("sl", "en"),
            ("tl", "tr"),
            ("dt", "t"),
            ("q", masked.as_str()),
        ])
        .send()
        .await
        .map_err(network)?;
    let status = resp.status();
    if !status.is_success() {
        let refused = matches!(status, StatusCode::TOO_MANY_REQUESTS | StatusCode::FORBIDDEN);
        return Err((format!("HTTP {}", status.as_u16()), refused));
    }
    let body = resp.text().await.map_err(network)?;
    let unreadable = || ("okunamayan yanıt".to_string(), false);
    let json: serde_json::Value = serde_json::from_str(&body).map_err(|_| unreadable())?;
    let translated: String = json[0]
        .as_array()
        .ok_or_else(unreadable)?
        .iter()
        .filter_map(|segment| segment[0].as_str())
        .collect();
    if translated.trim().is_empty() {
        return Err(unreadable());
    }

    let translated = unmask_latex_spans(&translated, &math_spans);
    let translated = unmask_acronyms(&translated, &acronym_spans);
    Ok(restore_mistranslated_acronyms(input, &translated))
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
            left.is_none_or(|c| !c.is_alphanumeric())
                && right.is_none_or(|c| !c.is_alphanumeric() || c == 's')
        });
        if present {
            for wrong in *wrong_forms {
                out = out.replace(wrong, acronym);
            }
        }
    }
    // Diffusion (models, equations) came back as "dağıtım", i.e. distribution or deployment.
    let source = original_en.to_lowercase();
    let says = |word: &str| source.contains(word);
    if says("diffusion") && !says("distribut") && !says("deploy") && !says("release") {
        out = out.replace("dağıtım ", "difüzyon ").replace("Dağıtım ", "Difüzyon ");
    }
    out
}

fn mask_latex_spans(text: &str) -> (String, Vec<String>) {
    let mut spans = Vec::new();
    let mut out = String::with_capacity(text.len());
    for segment in split_math(text) {
        match segment {
            Segment::Text(t) => out.push_str(&t),
            Segment::Math { raw, .. } => {
                out.push_str(&format!("[[M{}]]", spans.len()));
                spans.push(raw.to_string());
            }
        }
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

/// Tells Turkish from English by the small words every sentence has. The letters ğ, ş, ı and İ decide
/// only when there are none: "Erdoğan" and "Işık" also occur in English text.
pub fn is_likely_turkish(s: &str) -> bool {
    let (turkish, english) = count_small_words(s);
    let has_turkish_letters = s.contains(['ğ', 'Ğ', 'ş', 'Ş', 'ı', 'İ']);
    turkish > english || (turkish == english && has_turkish_letters)
}

/// Unlike the opposite of `is_likely_turkish`, false for a text that could be either.
pub fn is_likely_english(s: &str) -> bool {
    let (turkish, english) = count_small_words(s);
    english > turkish
}

fn count_small_words(s: &str) -> (usize, usize) {
    const TURKISH: &[&str] = &[
        "ve", "bir", "bu", "için", "ile", "olarak", "daha", "olan", "göre", "gibi",
        "çok", "kadar", "sonra", "ancak", "veya", "her", "ise", "ama", "değil", "yeni", "arasında",
    ];
    const ENGLISH: &[&str] = &[
        "the", "of", "and", "to", "in", "is", "for", "with", "that", "are", "from", "by", "a",
        "this", "we", "its", "at", "was", "were", "be", "it", "has", "have", "how", "their",
    ];
    // An apostrophe joins a Turkish suffix to a name: "NATO'da" is one word.
    let text = s.replace('İ', "i").to_lowercase();
    let words = text.split(|c: char| !(c.is_alphanumeric() || matches!(c, '\'' | '’')));
    let (mut turkish, mut english) = (0, 0);
    for word in words {
        turkish += usize::from(TURKISH.contains(&word));
        english += usize::from(ENGLISH.contains(&word));
    }
    (turkish, english)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::MockServer;

    #[test]
    fn a_turkish_name_does_not_make_an_english_text_turkish() {
        for text in [
            "Erdoğan meets the Greek prime minister in Ankara",
            "Işık and Dağdelen show how loops cut the cost of training.",
            "A study from İstanbul Technical University",
            "Summary 2 in English.",
            "Model beats de facto standard",
            "",
        ] {
            assert!(!is_likely_turkish(text), "{text}");
        }
        for text in [
            "Merkez Bankası Enflasyon Raporu ve Para Politikası Analizi",
            "Sıkı para politikası talep dengelenmesini destekliyor.",
            "Model daha iyi sonuç verdi.",
            "NATO'da \"The Art of War\" için yeni bir okuma ve tartışma",
            "İstanbul'da deprem riski",
        ] {
            assert!(is_likely_turkish(text), "{text}");
        }
    }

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
    fn known_mistranslations_are_repaired_only_when_the_source_says_so() {
        for (en, tr, repaired) in [
            ("Joint Discrete Diffusion Models", "Ortak Ayrık Dağıtım Modelleri", "Ortak Ayrık Difüzyon Modelleri"),
            ("Diffusion for distribution shift", "dağıtım kayması için difüzyon", "dağıtım kayması için difüzyon"),
            ("A Linux distribution", "Bir Linux dağıtım paketi", "Bir Linux dağıtım paketi"),
            ("Why LLMs forget", "Yüksek Lisans neden unutur", "LLM neden unutur"),
        ] {
            assert_eq!(restore_mistranslated_acronyms(en, tr), repaired);
        }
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

    /// 12.2026: the endpoint answered 429 for days and nothing in the log said so.
    #[tokio::test]
    async fn a_429_is_counted_reported_and_stops_the_run() {
        let server = MockServer::start(vec![("429 Too Many Requests", String::new()); 3]).await;
        let gtx = GtxTranslator::with_endpoint(&server.url);
        for _ in 0..3 {
            assert!(gtx.translate(&Client::new(), "A plain sentence.").await.is_none());
        }
        assert_eq!(server.hits(), 1, "no further request after a refusal");
        let report = gtx.failure_report().expect("failures are reported");
        assert!(report.contains("HTTP 429: 1"), "{report}");
        assert!(report.contains("2 kayıt denenmeden"), "{report}");
    }

    #[tokio::test]
    async fn one_bad_answer_does_not_stop_later_translations() {
        let ok = r#"[[["Düz bir cümle.","A plain sentence."]],null,"en"]"#;
        let server = MockServer::start(vec![
            ("500 Internal Server Error", String::new()),
            ("200 OK", "<html>".into()),
            ("200 OK", ok.into()),
        ])
        .await;
        let gtx = GtxTranslator::with_endpoint(&server.url);
        assert!(gtx.failure_report().is_none());
        assert!(gtx.translate(&Client::new(), "x").await.is_none());
        assert!(gtx.translate(&Client::new(), "x").await.is_none());
        let text = gtx.translate(&Client::new(), "A plain sentence.").await;
        assert_eq!(text.as_deref(), Some("Düz bir cümle."));
        let report = gtx.failure_report().unwrap();
        assert!(report.contains("1 başarılı, 2 başarısız"), "{report}");
        assert!(report.contains("HTTP 500: 1"), "{report}");
    }
}
