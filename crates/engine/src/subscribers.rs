//! Who gets the daily mail: the subscriber lists of every configured source, merged by address.

use crate::mailer::Lookup;
use crate::{is_valid_email, normalize_email, DEV_HMAC_SECRET};
use ahbar_shared::{
    Area, ContentFilter, DigestDensity, DigestFrequency, DigestMode, SubscriptionPreferences,
};
use reqwest::{Client, RequestBuilder};
use serde::de::DeserializeOwned;
use serde_json::Value;
use std::collections::HashSet;
use std::fs;
use std::path::Path;

/// Contacts asked for per request; the most Resend and Brevo allow.
const RESEND_PAGE: usize = 100;
const BREVO_PAGE: usize = 500;
/// Ends the walk through a list whose service keeps promising another page.
const MAX_PAGES: usize = 200;

#[derive(Default)]
pub struct SubscriberList {
    pub subscribers: Vec<SubscriptionPreferences>,
    /// Sources that could not be read to their end: somebody may be missing from the list.
    pub failed: Vec<String>,
    /// A list that may well be empty was read; a fixed address is not one.
    pub has_list: bool,
    seen: HashSet<String>,
}

impl SubscriberList {
    /// Adds an address with the standard digest unless it is there already.
    fn add(&mut self, email: &str, lang: &str) {
        self.add_with_preferences(SubscriptionPreferences {
            email: email.to_string(),
            mode: DigestMode::Standard,
            density: DigestDensity::ThreePerArea,
            frequency: DigestFrequency::Daily,
            content_filter: ContentFilter::All,
            areas: Area::ALL.to_vec(),
            tags: Vec::new(),
            lang: lang.to_string(),
            verified: true,
        });
    }

    fn add_with_preferences(&mut self, mut sub: SubscriptionPreferences) {
        sub.email = normalize_email(&sub.email);
        if is_valid_email(&sub.email) && self.seen.insert(sub.email.clone()) {
            self.subscribers.push(sub);
        }
    }

    /// `why` must not contain the address of the source, which is a secret.
    fn check(&mut self, source: &str, result: Result<(), String>) {
        self.has_list = true;
        if let Err(why) = result {
            println!("::warning::Abone kaynağı okunamadı ({source}): {}", why.replace(char::is_control, " "));
            self.failed.push(source.to_string());
        }
    }
}

/// True when some setting says who should get mail.
pub fn is_configured(lookup: Lookup<'_>) -> bool {
    ["AHBAR_TO_EMAIL", "AHBAR_SHEET_CSV_URL", "AHBAR_SUBSCRIBERS_URL"]
        .iter()
        .any(|key| lookup(key).is_some())
}

/// Reads every configured source. One that fails is reported and named in `failed`.
pub async fn collect(
    client: &Client,
    root_dir: &Path,
    default_lang: &str,
    lookup: Lookup<'_>,
    resend_api: &str,
    brevo_api: &str,
) -> SubscriberList {
    let mut list = SubscriberList::default();

    let file = root_dir.join("data").join("subscribers.json");
    if file.exists() {
        let result = add_local_file(&mut list, &file);
        list.check("subscribers.json", result);
    }

    if let Some(url) = lookup("AHBAR_SHEET_CSV_URL") {
        let result = match text(client.get(&url)).await {
            // A sheet that is no longer published answers with a sign-in page.
            Ok(page) if page.trim_start().starts_with('<') => Err("CSV yerine web sayfası geldi".into()),
            Ok(csv) => {
                add_csv(&mut list, &csv, default_lang);
                Ok(())
            }
            Err(e) => Err(e),
        };
        list.check("AHBAR_SHEET_CSV_URL", result);
    }

    if let Some(url) = lookup("AHBAR_SUBSCRIBERS_URL") {
        let secret = lookup("AHBAR_HMAC_SECRET").unwrap_or_else(|| DEV_HMAC_SECRET.to_string());
        let result = match json(client.get(&url).bearer_auth(&secret)).await {
            Ok(answer) => add_worker_answer(&mut list, &answer, default_lang),
            Err(e) => Err(e),
        };
        list.check("AHBAR_SUBSCRIBERS_URL", result);
    }

    if let Some((key, audience)) = resolve_resend_audience_with(lookup) {
        let result = add_resend(&mut list, client, resend_api, &key, &audience, default_lang).await;
        list.check("Resend", result);
    }

    if let Some(key) = lookup("BREVO_API_KEY") {
        let list_id = lookup("BREVO_LIST_ID");
        let result =
            add_brevo(&mut list, client, brevo_api, &key, list_id.as_deref(), default_lang).await;
        list.check("Brevo", result);
    }

    for email in lookup("AHBAR_TO_EMAIL").iter().flat_map(|v| v.split(',')) {
        list.add(email, default_lang);
    }
    list
}

fn resolve_resend_audience_with(lookup: Lookup<'_>) -> Option<(String, String)> {
    lookup("RESEND_API_KEY").zip(lookup("RESEND_AUDIENCE_ID"))
}

async fn text(request: RequestBuilder) -> Result<String, String> {
    let reason = |e: reqwest::Error| e.without_url().to_string();
    let answer = request.send().await.map_err(reason)?;
    if !answer.status().is_success() {
        return Err(format!("HTTP {}", answer.status().as_u16()));
    }
    answer.text().await.map_err(reason)
}

async fn json(request: RequestBuilder) -> Result<Value, String> {
    serde_json::from_str(&text(request).await?).map_err(|_| "yanıt JSON değil".to_string())
}

fn records<'a>(answer: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    answer[key].as_array().ok_or_else(|| format!("yanıtta {key} listesi yok"))
}

fn add_local_file(list: &mut SubscriberList, path: &Path) -> Result<(), String> {
    let raw = fs::read_to_string(path).map_err(|e| e.to_string())?;
    // serde's message can quote the file, which holds addresses.
    let subs: Vec<SubscriptionPreferences> =
        serde_json::from_str(&raw).map_err(|e| format!("bozuk JSON, satır {}", e.line()))?;
    subs.into_iter().filter(|s| s.verified).for_each(|s| list.add_with_preferences(s));
    Ok(())
}

fn add_worker_answer(
    list: &mut SubscriberList,
    answer: &Value,
    default_lang: &str,
) -> Result<(), String> {
    for item in records(answer, "subscribers")? {
        // The worker lists confirmed addresses only. Should one that is not slip in, it gets no mail.
        let unconfirmed = matches!(&item["verified"], Value::Bool(false))
            || item["verified"].as_f64() == Some(0.0);
        if unconfirmed {
            continue;
        }
        let lang = item["lang"].as_str().map(|s| s.trim().to_ascii_lowercase());
        let areas: Vec<Area> = choices(&item["areas_json"]);
        list.add_with_preferences(SubscriptionPreferences {
            email: item["email"].as_str().unwrap_or_default().to_string(),
            mode: choice(&item["mode"]).unwrap_or(DigestMode::Standard),
            density: choice(&item["density"]).unwrap_or(DigestDensity::ThreePerArea),
            frequency: choice(&item["frequency"]).unwrap_or(DigestFrequency::Daily),
            content_filter: choice(&item["content_filter"]).unwrap_or(ContentFilter::All),
            areas: if areas.is_empty() { Area::ALL.to_vec() } else { areas },
            tags: choices(&item["tags_json"]),
            lang: lang
                .filter(|s| s == "tr" || s == "en")
                .unwrap_or_else(|| default_lang.to_string()),
            verified: true,
        });
    }
    Ok(())
}

/// A preference as the worker stores it; `None` for a value this version does not know.
fn choice<T: DeserializeOwned>(value: &Value) -> Option<T> {
    serde_json::from_value(value.clone()).ok()
}

/// The known ones of a list the worker stores as JSON text.
fn choices<T: DeserializeOwned>(value: &Value) -> Vec<T> {
    let list: Vec<Value> =
        value.as_str().and_then(|text| serde_json::from_str(text).ok()).unwrap_or_default();
    list.iter().filter_map(choice).collect()
}

async fn add_resend(
    list: &mut SubscriberList,
    client: &Client,
    api: &str,
    key: &str,
    audience: &str,
    default_lang: &str,
) -> Result<(), String> {
    let mut after: Option<String> = None;
    for _ in 0..MAX_PAGES {
        let mut request = client
            .get(format!("{api}/audiences/{audience}/contacts"))
            .query(&[("limit", RESEND_PAGE)])
            .bearer_auth(key);
        if let Some(id) = &after {
            request = request.query(&[("after", id)]);
        }
        let answer = json(request).await?;
        let contacts = records(&answer, "data")?;
        for c in contacts.iter().filter(|c| c["unsubscribed"].as_bool() != Some(true)) {
            list.add(c["email"].as_str().unwrap_or_default(), default_lang);
        }
        if answer["has_more"].as_bool() != Some(true) {
            return Ok(());
        }
        let last = contacts.last().and_then(|c| c["id"].as_str()).map(str::to_string);
        if last.is_none() || last == after {
            break;
        }
        after = last;
    }
    Err("liste sonuna kadar okunamadı".into())
}

async fn add_brevo(
    list: &mut SubscriberList,
    client: &Client,
    api: &str,
    key: &str,
    list_id: Option<&str>,
    default_lang: &str,
) -> Result<(), String> {
    let url = match list_id {
        Some(id) => format!("{api}/contacts/lists/{id}/contacts"),
        None => format!("{api}/contacts"),
    };
    for page in 0..MAX_PAGES {
        let request = client
            .get(&url)
            .query(&[("limit", BREVO_PAGE), ("offset", page * BREVO_PAGE)])
            .header("api-key", key);
        let answer = json(request).await?;
        let contacts = records(&answer, "contacts")?;
        for c in contacts.iter().filter(|c| c["emailBlacklisted"].as_bool() != Some(true)) {
            list.add(c["email"].as_str().unwrap_or_default(), default_lang);
        }
        if contacts.len() < BREVO_PAGE {
            return Ok(());
        }
    }
    Err("liste sonuna kadar okunamadı".into())
}

fn add_csv(list: &mut SubscriberList, csv_text: &str, default_lang: &str) {
    let text = csv_text.trim_start_matches('\u{feff}');
    let mut reader = csv::ReaderBuilder::new()
        .has_headers(false)
        .flexible(true)
        .trim(csv::Trim::All)
        .from_reader(text.as_bytes());
    // A header row (or any junk row) simply has no valid e-mail field and is skipped.
    for record in reader.records().flatten() {
        let email = record
            .iter()
            .map(|f| f.trim().trim_matches('"').trim())
            .find(|f| f.contains('@') && !f.starts_with("http") && is_valid_email(&normalize_email(f)));
        let lang = record.iter().map(str::to_ascii_lowercase).find(|f| f == "tr" || f == "en");
        if let Some(email) = email {
            list.add(email, lang.as_deref().unwrap_or(default_lang));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_http::MockServer;

    fn got(list: &SubscriberList) -> Vec<(&str, &str)> {
        list.subscribers.iter().map(|s| (s.email.as_str(), s.lang.as_str())).collect()
    }

    fn from_csv(csv: &str) -> SubscriberList {
        let mut list = SubscriberList::default();
        add_csv(&mut list, csv, "tr");
        list
    }

    #[test]
    fn test_parse_google_sheets_csv() {
        let list = from_csv(
            "Zaman damgası,E-posta,Bülten Dili\n\
             \"2026/10/20 18:30:00\",alice@example.com,tr\n\
             \"2026/10/20 18:35:00\",Bob@Example.Com,EN\n\
             \"2026/10/20 18:40:00\",ALICE@example.com,tr\n", // duplicate
        );
        assert_eq!(got(&list), [("alice@example.com", "tr"), ("bob@example.com", "en")]);
    }

    #[test]
    fn test_csv_variants_bom_crlf_quotes_blank_header() {
        let list = from_csv("\u{feff}\"Zaman, damgası\",E-posta,Dil\r\n\r\n\"2026/10/20, 18:30\",\"a@example.com\",tr\r\n,,\r\n\"x, y\",not-an-email,en\r\n2026/10/20,B@Example.com,EN\r\n");
        assert_eq!(got(&list), [("a@example.com", "tr"), ("b@example.com", "en")]);
    }

    #[test]
    fn test_csv_no_header_first_row_kept() {
        assert_eq!(from_csv("first@example.com,tr\nsecond@example.com,en").subscribers.len(), 2);
    }

    #[test]
    fn worker_answer_gives_language_and_leaves_out_unconfirmed_addresses() {
        let answer = serde_json::json!({
            "ok": true,
            "subscribers": [
                { "email": "Alice@Example.org", "lang": "en", "verified": 1 },
                { "email": "bob@example.org", "lang": "TR", "verified": true },
                { "email": "carol@example.org" },
                { "email": "dave@example.org", "lang": "de", "verified": 1 },
                { "email": "eve@example.org", "lang": "tr", "verified": 0 },
                { "email": "frank@example.org", "lang": "tr", "verified": false }
            ]
        });
        let mut list = SubscriberList::default();
        add_worker_answer(&mut list, &answer, "tr").unwrap();
        assert_eq!(
            got(&list),
            [
                ("alice@example.org", "en"),
                ("bob@example.org", "tr"),
                ("carol@example.org", "tr"),
                ("dave@example.org", "tr"),
            ]
        );
        assert!(add_worker_answer(&mut list, &serde_json::json!({ "ok": false }), "tr").is_err());
    }

    /// Everybody got the standard digest every day, whatever they had chosen.
    #[test]
    fn worker_preferences_are_kept_and_unknown_ones_fall_back() {
        let answer = serde_json::json!({ "subscribers": [
            {
                "email": "a@example.org", "verified": 1, "mode": "personalized",
                "density": "compact", "frequency": "weekend-only", "content_filter": "papers-only",
                "areas_json": "[\"ai\",\"no-such-area\",\"math\"]", "tags_json": "[\"llm\"]"
            },
            {
                "email": "b@example.org", "verified": 1, "mode": "?", "density": null,
                "areas_json": "not json", "tags_json": "[]"
            }
        ]});
        let mut list = SubscriberList::default();
        add_worker_answer(&mut list, &answer, "tr").unwrap();
        let (a, b) = (&list.subscribers[0], &list.subscribers[1]);
        assert_eq!((a.mode, a.density), (DigestMode::Personalized, DigestDensity::Compact));
        assert_eq!(a.frequency, DigestFrequency::WeekendOnly);
        assert_eq!(a.content_filter, ContentFilter::PapersOnly);
        assert_eq!(a.areas, [Area::Ai, Area::Math]);
        assert_eq!(a.tags, ["llm"]);
        assert_eq!((b.mode, b.density), (DigestMode::Standard, DigestDensity::ThreePerArea));
        assert_eq!((b.areas.len(), b.tags.len()), (Area::ALL.len(), 0));
    }

    #[test]
    fn resend_audience_needs_both_values() {
        let key_only = |k: &str| (k == "RESEND_API_KEY").then(|| "re_test".to_string());
        assert_eq!(resolve_resend_audience_with(&key_only), None);
    }

    async fn collect_with(server: &MockServer, vars: &[(&str, &str)]) -> SubscriberList {
        let lookup = |k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string());
        let nowhere = Path::new("no-such-root");
        collect(&Client::new(), nowhere, "tr", &lookup, &server.url, &server.url).await
    }

    fn ok(body: Value) -> (&'static str, String) {
        ("200 OK", body.to_string())
    }

    /// Only the first page of a list was ever read: Resend gives 20 contacts unless asked for more.
    #[tokio::test]
    async fn long_lists_are_read_to_the_last_page() {
        let contact = |n: usize| serde_json::json!({ "id": format!("c{n}"), "email": format!("r{n}@example.org") });
        let mut gone = contact(3);
        gone["unsubscribed"] = true.into();
        let server = MockServer::start(vec![
            ok(serde_json::json!({ "has_more": true, "data": [contact(1), contact(2)] })),
            ok(serde_json::json!({ "has_more": false, "data": [gone, contact(4)] })),
        ])
        .await;
        let vars = [("RESEND_API_KEY", "k"), ("RESEND_AUDIENCE_ID", "a1")];
        let list = collect_with(&server, &vars).await;
        assert_eq!(list.subscribers.len(), 3);
        assert!(list.failed.is_empty());
        assert!(server.request_head(0).starts_with("GET /audiences/a1/contacts?limit=100 "));
        assert!(server.request_head(1).starts_with("GET /audiences/a1/contacts?limit=100&after=c2 "));

        let full: Vec<Value> = (0..BREVO_PAGE).map(contact).collect();
        let server = MockServer::start(vec![
            ok(serde_json::json!({ "contacts": full })),
            ok(serde_json::json!({ "contacts": [contact(BREVO_PAGE)] })),
        ])
        .await;
        let list = collect_with(&server, &[("BREVO_API_KEY", "k"), ("BREVO_LIST_ID", "7")]).await;
        assert_eq!((list.subscribers.len(), list.failed.len()), (BREVO_PAGE + 1, 0));
        assert!(server.request_head(1).starts_with("GET /contacts/lists/7/contacts?limit=500&offset=500 "));
    }

    #[tokio::test]
    async fn a_source_that_cannot_be_read_is_named_and_the_others_still_count() {
        let server = MockServer::start(vec![
            ("200 OK", "<!DOCTYPE html><title>Sign in</title>".into()),
            ("503 Service Unavailable", String::new()),
            // Promises more but never moves on.
            ok(serde_json::json!({ "has_more": true, "data": [{ "id": "c1", "email": "r1@example.org" }] })),
            ok(serde_json::json!({ "has_more": true, "data": [{ "id": "c1", "email": "r1@example.org" }] })),
            ("200 OK", "not json".into()),
        ])
        .await;
        let url = server.url.clone();
        let list = collect_with(
            &server,
            &[
                ("AHBAR_SHEET_CSV_URL", &url),
                ("AHBAR_SUBSCRIBERS_URL", &url),
                ("RESEND_API_KEY", "k"),
                ("RESEND_AUDIENCE_ID", "a1"),
                ("BREVO_API_KEY", "k"),
                ("AHBAR_TO_EMAIL", "me@example.org, broken, ME@example.org"),
            ],
        )
        .await;
        assert_eq!(list.failed, ["AHBAR_SHEET_CSV_URL", "AHBAR_SUBSCRIBERS_URL", "Resend", "Brevo"]);
        assert_eq!(got(&list), [("r1@example.org", "tr"), ("me@example.org", "tr")]);
    }
}
