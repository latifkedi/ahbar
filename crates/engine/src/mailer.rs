use crate::emit::escape_xml;
use ahbar_shared::{
    latex_to_email_unicode, sanitize_http_url, sign_subscriber_token, Area,
    ContentFilter, DailyIssue, DigestFrequency, DigestMode, EditionType, NewsItem,
    SubscriptionPreferences,
};
use lettre::message::header::{HeaderName, HeaderValue};
use lettre::message::MultiPart;
use lettre::transport::smtp::authentication::Credentials;
use lettre::{AsyncSmtpTransport, AsyncTransport, Message, Tokio1Executor};
use reqwest::Client;
use std::collections::HashSet;

/// Hard HTML byte ceiling to stay comfortably below Gmail's 102 KB clipping limit.
pub const MAX_EMAIL_HTML_BYTES: usize = 90_000;

const DEFAULT_SITE_BASE: &str = "https://latifkedi.github.io/ahbar";

// Light mode editorial broadsheet palette (all text tokens >= 4.5:1 WCAG AA)
const COLOR_PAPER_BG: &str = "#f8f6f0";
const COLOR_PANEL_BG: &str = "#f0ece1";
const COLOR_INK: &str = "#181714";
const COLOR_VERMILION: &str = "#b83a24";
const COLOR_MUTED: &str = "#4f4a3e";
const COLOR_RULE: &str = "#d8d0bf";

// Dark mode editorial palette (all text tokens >= 4.5:1 WCAG AA)
const COLOR_DARK_BG: &str = "#121210";
const COLOR_DARK_PANEL: &str = "#1a1916";
const COLOR_DARK_INK: &str = "#e8e3d5";
const COLOR_DARK_VERMILION: &str = "#e0755f";
const COLOR_DARK_MUTED: &str = "#b5ae9e";
const COLOR_DARK_RULE: &str = "#2e2c25";

/// Stands next to the source of a record that a Turkish mail has to print in English.
const ENGLISH_NOTE: &str = "(İngilizce)";

/// Rendered HTML and plain-text versions of one digest.
#[derive(Debug, Clone)]
pub struct RenderedEmail {
    pub html: String,
    pub text: String,
}

/// How a reader gets off the list. Only ways that really work are offered: the static site
/// cannot remove anybody, so without the API the way out is a mail to the sender.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Unsubscribe {
    /// The API's unsubscribe address; it answers RFC 8058 one-click POSTs.
    Api(String),
    /// `mailto:` link to the configured sender, who removes the address by hand.
    Mail(String),
    /// Neither an API nor a readable sender mailbox is configured.
    Unavailable,
}

impl Unsubscribe {
    /// `sender` is the configured sender mailbox (see `sender_mailbox_with`), never a default.
    pub fn new(
        api_base_url: Option<&str>,
        sender: Option<&str>,
        subscriber_email: &str,
        hmac_secret: &str,
        lang: &str,
    ) -> Self {
        if let Some(api) = api_base_url.and_then(sanitize_http_url) {
            return Unsubscribe::Api(format!(
                "{}/api/unsubscribe?email={}&token={}",
                api.trim_end_matches('/'),
                urlencoding_simple(subscriber_email.trim()),
                sign_subscriber_token(subscriber_email, hmac_secret)
            ));
        }
        let Some(mailbox) = sender.and_then(|s| validate_recipient_email(s).ok()) else {
            return Unsubscribe::Unavailable;
        };
        let subject = if lang.eq_ignore_ascii_case("tr") {
            "Ahbar aboneliğinden çık"
        } else {
            "Unsubscribe from Ahbar"
        };
        Unsubscribe::Mail(format!(
            "mailto:{}?subject={}",
            urlencoding_simple(&mailbox).replace("%40", "@"),
            urlencoding_simple(subject)
        ))
    }

    /// Link and its label for the message body.
    fn link(&self, is_tr: bool) -> Option<(&str, &'static str)> {
        match self {
            Unsubscribe::Api(url) if is_tr => Some((url, "Tek Tıkla Abonelikten Çık")),
            Unsubscribe::Api(url) => Some((url, "One-Click Unsubscribe")),
            Unsubscribe::Mail(url) if is_tr => Some((url, "Abonelikten çık (e-posta gönder)")),
            Unsubscribe::Mail(url) => Some((url, "Unsubscribe (sends an e-mail)")),
            Unsubscribe::Unavailable => None,
        }
    }

    /// `List-Unsubscribe` headers. The one-click header is a promise that a POST to the address
    /// unsubscribes (RFC 8058: HTTPS only), so it goes out with an HTTPS API address and nothing else.
    fn headers(&self) -> Vec<(&'static str, String)> {
        let (url, one_click) = match self {
            Unsubscribe::Api(url) => match validate_unsubscribe_url(url) {
                Some(url) => {
                    let https = url.starts_with("https://");
                    (url, https)
                }
                None => return Vec::new(),
            },
            Unsubscribe::Mail(url) if !url.contains(|c: char| c.is_control() || c == '>') => {
                (url.clone(), false)
            }
            _ => return Vec::new(),
        };
        let mut headers = vec![("List-Unsubscribe", format!("<{url}>"))];
        if one_click {
            headers.push(("List-Unsubscribe-Post", "List-Unsubscribe=One-Click".to_string()));
        }
        headers
    }

    fn headers_json(&self) -> Option<serde_json::Value> {
        let headers = self.headers();
        (!headers.is_empty())
            .then(|| headers.into_iter().map(|(k, v)| (k.to_string(), serde_json::Value::from(v))).collect())
    }
}

/// Mailbox behind the configured sender address, where an unsubscribe mail would be read.
/// The built-in default senders are nobody's mailbox, so they do not count.
pub fn sender_mailbox_with(lookup: impl Fn(&str) -> Option<String>) -> Option<String> {
    ["AHBAR_FROM_EMAIL", "AHBAR_FROM_ADDRESS", "SMTP_USER"]
        .iter()
        .filter_map(|key| lookup(key))
        .find_map(|raw| validate_recipient_email(&parse_sender_info(&raw, "").1).ok())
}

/// Personal links in a digest's footer.
#[derive(Debug, Clone)]
pub struct MailLinks {
    pub prefs_url: String,
    pub unsubscribe: Unsubscribe,
}

impl MailLinks {
    pub fn new(
        site_base_url: &str,
        subscriber_email: &str,
        hmac_secret: &str,
        unsubscribe: Unsubscribe,
    ) -> Self {
        MailLinks {
            prefs_url: format!(
                "{}/?prefs=1&email={}&token={}",
                sanitize_base_url(site_base_url),
                urlencoding_simple(subscriber_email.trim()),
                sign_subscriber_token(subscriber_email, hmac_secret)
            ),
            unsubscribe,
        }
    }
}

#[derive(Debug, Clone, Copy)]
struct RenderProfile {
    lead_cap: usize,
    per_area_cap: usize,
    lead_summary_max: usize,
    item_summary_max: usize,
    headline_max: usize,
    include_tags: bool,
    include_secondary_links: bool,
    max_areas: usize,
}

/// Selects the exact list of items for a subscriber according to their
/// Mode (Standard / Personalized / Hybrid), Density (ThreePerArea = 3 per category = 30 items,
/// Compact = 1 per category = 10 items, Comprehensive = 5 per category = 50 items),
/// Frequency, and ContentFilter (All / PapersOnly / CodeOnly).
pub fn select_items_for_subscriber<'a>(
    issue: &'a DailyIssue,
    prefs: &SubscriptionPreferences,
) -> Vec<&'a NewsItem> {
    match (issue.edition_type, prefs.frequency) {
        (EditionType::Weekend, DigestFrequency::WeekdaysOnly) => return Vec::new(),
        (EditionType::Daily, DigestFrequency::WeekendOnly) => return Vec::new(),
        _ => {}
    }

    let per_area = prefs.density.items_per_area();

    let matches_content_filter = |item: &NewsItem| -> bool {
        match prefs.content_filter {
            ContentFilter::All => true,
            ContentFilter::PapersOnly => item.is_paper,
            ContentFilter::CodeOnly => item.links.code_url.is_some(),
        }
    };

    let mut selected: Vec<&'a NewsItem> = Vec::new();

    match prefs.mode {
        DigestMode::Standard | DigestMode::Hybrid => {
            for area in Area::ALL {
                let mut count = 0;
                for item in issue.items.iter().filter(|i| i.area == area) {
                    if matches_content_filter(item) {
                        selected.push(item);
                        count += 1;
                        if count >= per_area {
                            break;
                        }
                    }
                }
            }
        }
        DigestMode::Personalized => {
            let active_areas = if prefs.areas.is_empty() {
                Area::ALL.to_vec()
            } else {
                prefs.areas.clone()
            };
            for area in active_areas {
                let mut count = 0;
                for item in issue.items.iter().filter(|i| i.area == area) {
                    let tag_ok = prefs.tags.is_empty()
                        || item
                            .tags
                            .iter()
                            .any(|t| prefs.tags.iter().any(|pt| pt == t));
                    if matches_content_filter(item) && tag_ok {
                        selected.push(item);
                        count += 1;
                        if count >= per_area {
                            break;
                        }
                    }
                }
            }
        }
    }

    selected
}

/// Renders both HTML (< 90 KB) and plain-text versions.
pub fn render_digest_email_bundle(
    issue: &DailyIssue,
    items: &[&NewsItem],
    links: &MailLinks,
    site_base_url: &str,
    lang: &str,
) -> RenderedEmail {
    RenderedEmail {
        html: render_digest_email_html_with_lang(issue, items, links, site_base_url, lang),
        text: render_digest_email_text_with_lang(issue, items, links, site_base_url, lang),
    }
}

/// Renders the redesigned academic broadsheet HTML email guaranteed to stay under 90 KB
/// (even for 90+ item issues) to prevent Gmail 102 KB clipping.
pub fn render_digest_email_html_with_lang(
    issue: &DailyIssue,
    items: &[&NewsItem],
    links: &MailLinks,
    site_base_url: &str,
    lang: &str,
) -> String {
    let active_areas = count_active_areas(items);
    let default_per_area = if active_areas <= 5 { 3 } else { 2 };

    let profiles = [
        RenderProfile {
            lead_cap: 5,
            per_area_cap: default_per_area,
            lead_summary_max: 210,
            item_summary_max: 190,
            headline_max: 150,
            include_tags: true,
            include_secondary_links: true,
            max_areas: 10,
        },
        RenderProfile {
            lead_cap: 4,
            per_area_cap: 1,
            lead_summary_max: 150,
            item_summary_max: 140,
            headline_max: 130,
            include_tags: false,
            include_secondary_links: true,
            max_areas: 10,
        },
        RenderProfile {
            lead_cap: 3,
            per_area_cap: 1,
            lead_summary_max: 100,
            item_summary_max: 90,
            headline_max: 100,
            include_tags: false,
            include_secondary_links: false,
            max_areas: 10,
        },
    ];

    for profile in profiles {
        let html = render_digest_html_with_profile(
            issue,
            items,
            links,
            site_base_url,
            lang,
            profile,
        );
        if html.len() < MAX_EMAIL_HTML_BYTES {
            return html;
        }
    }

    // Extreme fallback for adversarial inputs (e.g. massive URLs or entity-dense fields):
    // progressively reduce area count so the masthead, top headlines, and unsubscribe footer
    // always remain intact under MAX_EMAIL_HTML_BYTES.
    for max_areas in (0..=9).rev() {
        let profile = RenderProfile {
            lead_cap: 3,
            per_area_cap: 1,
            lead_summary_max: 70,
            item_summary_max: 60,
            headline_max: 80,
            include_tags: false,
            include_secondary_links: false,
            max_areas,
        };
        let html = render_digest_html_with_profile(
            issue,
            items,
            links,
            site_base_url,
            lang,
            profile,
        );
        if html.len() < MAX_EMAIL_HTML_BYTES {
            return html;
        }
    }

    // Absolute last resort: minimal safe envelope with masthead + links.
    render_digest_html_with_profile(
        issue,
        &[],
        links,
        site_base_url,
        lang,
        RenderProfile {
            lead_cap: 0,
            per_area_cap: 0,
            lead_summary_max: 0,
            item_summary_max: 0,
            headline_max: 60,
            include_tags: false,
            include_secondary_links: false,
            max_areas: 0,
        },
    )
}

fn render_digest_html_with_profile(
    issue: &DailyIssue,
    items: &[&NewsItem],
    links: &MailLinks,
    site_base_url: &str,
    lang: &str,
    profile: RenderProfile,
) -> String {
    let is_tr = lang.eq_ignore_ascii_case("tr");
    let base = sanitize_base_url(site_base_url);
    let full_site_url = issue_page_url(&base, &issue.date, "&all=1", is_tr);
    let web_url = issue_page_url(&base, &issue.date, "", is_tr);

    let leads = select_lead_headlines(items, profile.lead_cap, is_tr);
    let lead_ids: HashSet<&str> = leads.iter().map(|i| i.id.as_str()).collect();

    let total_issue_items = issue.stats.qualified_items.max(issue.items.len()).max(items.len());
    let edition_label = match (issue.edition_type, is_tr) {
        (EditionType::Daily, true) => format!("SAYI #{} · {}", issue.issue_number, issue.date),
        (EditionType::Daily, false) => format!("ISSUE #{} · {}", issue.issue_number, issue.date),
        (EditionType::Weekend, true) => {
            format!("HAFTA SONU #{} · {}", issue.issue_number, issue.date)
        }
        (EditionType::Weekend, false) => {
            format!("WEEKEND #{} · {}", issue.issue_number, issue.date)
        }
    };

    let preheader = build_preheader(&leads, &edition_label, is_tr);

    let mut html = String::with_capacity(32_768);
    html.push_str("<!DOCTYPE html>\n");
    html.push_str(&format!(
        "<html lang=\"{}\" dir=\"ltr\" xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\">\n<head>\n",
        if is_tr { "tr" } else { "en" }
    ));
    html.push_str("<meta charset=\"utf-8\">\n");
    html.push_str("<meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">\n");
    html.push_str("<meta name=\"x-apple-disable-message-reformatting\">\n");
    html.push_str("<meta name=\"format-detection\" content=\"telephone=no,address=no,email=no,date=no,url=no\">\n");
    html.push_str("<meta name=\"color-scheme\" content=\"light dark\">\n");
    html.push_str("<meta name=\"supported-color-schemes\" content=\"light dark\">\n");
    html.push_str(&format!(
        "<title>Ahbar · {}</title>\n",
        escape_html(&edition_label)
    ));
    html.push_str("<!--[if mso]><noscript><xml><o:OfficeDocumentSettings><o:PixelsPerInch>96</o:PixelsPerInch></o:OfficeDocumentSettings></xml></noscript><![endif]-->\n");
    html.push_str(&format!(
        "<style>\n\
        :root{{color-scheme:light dark;supported-color-schemes:light dark;}}\n\
        body,table,td{{mso-table-lspace:0pt;mso-table-rspace:0pt;}}\n\
        a{{color:{vermilion};}}\n\
        @media (prefers-color-scheme:dark){{\n\
          body,.ebg{{background-color:{dbg}!important;color:{dink}!important;}}\n\
          .epanel{{background-color:{dpanel}!important;border-color:{drule}!important;}}\n\
          .ink{{color:{dink}!important;}}\n\
          .muted{{color:{dmuted}!important;}}\n\
          .accent{{color:{dvermilion}!important;}}\n\
          .rule{{border-color:{drule}!important;}}\n\
          .pill{{background-color:{dpanel}!important;border-color:{drule}!important;color:{dink}!important;}}\n\
        }}\n\
        [data-ogsc] .ebg{{background-color:{dbg}!important;color:{dink}!important;}}\n\
        [data-ogsc] .epanel{{background-color:{dpanel}!important;border-color:{drule}!important;}}\n\
        [data-ogsc] .ink{{color:{dink}!important;}}\n\
        [data-ogsc] .muted{{color:{dmuted}!important;}}\n\
        [data-ogsc] .accent{{color:{dvermilion}!important;}}\n\
        @media only screen and (max-width:600px){{\n\
          .wrap{{padding:16px 12px!important;}}\n\
          .h-title{{font-size:17px!important;}}\n\
        }}\n\
        </style>\n",
        vermilion = COLOR_VERMILION,
        dbg = COLOR_DARK_BG,
        dpanel = COLOR_DARK_PANEL,
        dink = COLOR_DARK_INK,
        dmuted = COLOR_DARK_MUTED,
        dvermilion = COLOR_DARK_VERMILION,
        drule = COLOR_DARK_RULE,
    ));
    html.push_str("<!--[if mso]><style type=\"text/css\">body,table,td,p,a{font-family:Georgia,'Times New Roman',serif !important;}</style><![endif]-->\n");
    html.push_str("</head>\n");

    // Body + outer presentation wrapper
    html.push_str(&format!(
        "<body class=\"ebg\" style=\"margin:0;padding:0;background-color:{bg};color:{ink};font-family:-apple-system,BlinkMacSystemFont,'Segoe UI',Roboto,Helvetica,Arial,sans-serif;line-height:1.55;-webkit-text-size-adjust:100%;-ms-text-size-adjust:100%;\">\n",
        bg = COLOR_PAPER_BG,
        ink = COLOR_INK
    ));

    // Hidden preheader for inbox snippet preview
    html.push_str(&format!(
        "<div style=\"display:none;max-height:0;overflow:hidden;mso-hide:all;font-size:1px;line-height:1px;color:{bg};opacity:0;\">{pre}&zwnj;&nbsp;&zwnj;&nbsp;&zwnj;&nbsp;&zwnj;&nbsp;&zwnj;&nbsp;</div>\n",
        bg = COLOR_PAPER_BG,
        pre = escape_html(&preheader)
    ));

    html.push_str(&format!(
        "<table role=\"presentation\" class=\"ebg\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"background-color:{bg};\">\n<tr><td class=\"wrap\" align=\"center\" style=\"padding:24px 14px;\">\n",
        bg = COLOR_PAPER_BG
    ));
    html.push_str("<!--[if mso]><table role=\"presentation\" align=\"center\" border=\"0\" cellpadding=\"0\" cellspacing=\"0\" width=\"640\"><tr><td width=\"640\"><![endif]-->\n");
    html.push_str(&format!(
        "<table role=\"presentation\" class=\"ebg\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"max-width:640px;margin:0 auto;background-color:{bg};text-align:left;\">\n",
        bg = COLOR_PAPER_BG
    ));

    // 1. FIRST SCREEN — Compact Broadsheet Masthead (Date + Issue Number)
    let subtitle = if is_tr {
        "Bilim, Mühendislik ve Strateji Bülteni"
    } else {
        "Science, Engineering & Strategy Dispatch"
    };
    let read_online = if is_tr {
        "Web'de Oku ↗"
    } else {
        "Read Online ↗"
    };
    html.push_str(&format!(
        "<tr><td class=\"rule\" style=\"padding-bottom:12px;border-bottom:2px solid {ink};\">\n",
        ink = COLOR_INK
    ));
    html.push_str("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\">\n<tr>\n");
    html.push_str(&format!(
        "<td valign=\"bottom\"><h1 style=\"margin:0;font-family:Georgia,'Times New Roman',serif;font-size:24px;line-height:1.1;font-weight:700;letter-spacing:-0.02em;\"><a href=\"{url}\" class=\"ink\" style=\"color:{ink};text-decoration:none;\"><span aria-hidden=\"true\" class=\"accent\" style=\"color:{vermilion};\">&#9711;</span> Ahbar</a></h1></td>\n",
        url = escape_html(&web_url),
        ink = COLOR_INK,
        vermilion = COLOR_VERMILION
    ));
    html.push_str(&format!(
        "<td align=\"right\" valign=\"bottom\" class=\"accent\" style=\"font-size:11.5px;font-weight:700;letter-spacing:0.08em;color:{vermilion};text-transform:uppercase;\">{badge}</td>\n",
        vermilion = COLOR_VERMILION,
        badge = escape_html(&edition_label)
    ));
    html.push_str("</tr>\n<tr>\n");
    html.push_str(&format!(
        "<td style=\"padding-top:4px;font-size:12px;color:{muted};\" class=\"muted\">{sub}</td>\n",
        muted = COLOR_MUTED,
        sub = escape_html(subtitle)
    ));
    html.push_str(&format!(
        "<td align=\"right\" style=\"padding-top:4px;font-size:12px;\"><a href=\"{url}\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">{lbl}</a></td>\n",
        url = escape_html(&web_url),
        muted = COLOR_MUTED,
        lbl = escape_html(read_online)
    ));
    html.push_str("</tr>\n</table>\n</td></tr>\n");

    // 2. FIRST SCREEN — Today's Top 3–5 Headlines (Immediately Above the Fold)
    html.push_str("<tr><td style=\"padding:16px 0 8px 0;\">\n");
    if leads.is_empty() {
        let empty_msg = if is_tr {
            "Bu sayı için seçtiğiniz filtrelere uyan kayıt bulunamadı. Tüm güncel kayıtları web arşivinde inceleyebilirsiniz."
        } else {
            "No dispatches matched your current filters for this issue. Browse the complete edition on the web index."
        };
        html.push_str(&format!(
            "<table role=\"presentation\" class=\"epanel\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"background-color:{panel};border:1px solid {rule};border-left:3px solid {vermilion};\">\n<tr><td style=\"padding:16px;font-size:14px;color:{muted};\" class=\"muted\">{msg}</td></tr>\n</table>\n",
            panel = COLOR_PANEL_BG,
            rule = COLOR_RULE,
            vermilion = COLOR_VERMILION,
            muted = COLOR_MUTED,
            msg = escape_html(empty_msg)
        ));
    } else {
        let lead_heading = if is_tr {
            "GÜNÜN MANŞETLERİ"
        } else {
            "TODAY'S HEADLINES"
        };
        html.push_str(&format!(
            "<table role=\"presentation\" class=\"epanel\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"background-color:{panel};border:1px solid {rule};border-left:3px solid {vermilion};\">\n",
            panel = COLOR_PANEL_BG,
            rule = COLOR_RULE,
            vermilion = COLOR_VERMILION
        ));
        html.push_str(&format!(
            "<tr><td style=\"padding:14px 16px 6px 16px;\"><h2 class=\"accent\" style=\"margin:0;font-size:11.5px;font-weight:700;letter-spacing:0.1em;color:{vermilion};text-transform:uppercase;\">{h}</h2></td></tr>\n",
            vermilion = COLOR_VERMILION,
            h = escape_html(lead_heading)
        ));

        for (idx, item) in leads.iter().enumerate() {
            let detail_url = build_item_detail_url(&base, item, is_tr);
            let headline = clean_display_headline(item, is_tr, profile.headline_max);
            let summary = clean_display_summary(item, lang, profile.lead_summary_max);
            let source = source_line_html(item, is_tr, 48);
            let text_lang = text_lang_attr(item, is_tr);
            let row_border = if idx + 1 < leads.len() {
                format!("border-bottom:1px solid {};", COLOR_RULE)
            } else {
                String::new()
            };

            html.push_str(&format!(
                "<tr><td class=\"rule\" style=\"padding:10px 16px;{border}\">\n",
                border = row_border
            ));
            html.push_str("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\"><tr>\n");
            html.push_str(&format!(
                "<td width=\"26\" valign=\"top\" class=\"accent\" style=\"font-family:Georgia,'Times New Roman',serif;font-size:14px;font-weight:700;color:{vermilion};padding-top:2px;\">{:02}</td>\n",
                idx + 1,
                vermilion = COLOR_VERMILION
            ));
            html.push_str("<td valign=\"top\">\n");
            html.push_str(&format!(
                "<div class=\"muted\" style=\"font-size:11px;font-weight:600;letter-spacing:0.04em;color:{muted};text-transform:uppercase;margin-bottom:2px;\">{num} {area} <span aria-hidden=\"true\">·</span> {src}</div>\n",
                muted = COLOR_MUTED,
                num = escape_html(item.area.numeral()),
                area = escape_html(item.area.short_label(is_tr)),
                src = source
            ));
            html.push_str(&format!(
                "<h3{text_lang} class=\"h-title\" style=\"margin:0 0 4px 0;font-family:Georgia,'Times New Roman',serif;font-size:16px;line-height:1.3;font-weight:700;\"><a href=\"{url}\" class=\"ink\" style=\"color:{ink};text-decoration:none;\">{head}</a></h3>\n",
                url = escape_html(&detail_url),
                ink = COLOR_INK,
                head = escape_html(&headline)
            ));
            if !summary.is_empty() {
                html.push_str(&format!(
                    "<p{text_lang} class=\"muted\" style=\"margin:0;font-size:13.5px;line-height:1.5;color:{muted};\">{sum}</p>\n",
                    muted = COLOR_MUTED,
                    sum = escape_html(&summary)
                ));
            }
            html.push_str("</td></tr></table>\n</td></tr>\n");
        }
        html.push_str("</table>\n");
    }
    html.push_str("</td></tr>\n");

    // 3. Compact Area Index Strip (placed BELOW Top Headlines so first screen stays focused)
    let populated_areas: Vec<Area> = Area::ALL
        .iter()
        .copied()
        .filter(|&a| items.iter().any(|i| i.area == a))
        .take(profile.max_areas)
        .collect();

    if populated_areas.len() >= 2 {
        html.push_str(&format!(
            "<tr><td class=\"rule muted\" style=\"padding:8px 0 10px 0;border-bottom:1px solid {rule};font-size:12px;line-height:1.7;color:{muted};\">\n",
            rule = COLOR_RULE,
            muted = COLOR_MUTED
        ));
        let mut jump_links = Vec::with_capacity(populated_areas.len());
        for area in &populated_areas {
            jump_links.push(format!(
                "<a href=\"#area-{slug}\" class=\"ink\" style=\"color:{ink};text-decoration:none;white-space:nowrap;\"><span class=\"accent\" style=\"font-family:Georgia,serif;font-weight:700;color:{vermilion};\">{num}</span> {lbl}</a>",
                slug = escape_html(area.slug()),
                ink = COLOR_INK,
                vermilion = COLOR_VERMILION,
                num = escape_html(area.numeral()),
                lbl = escape_html(area.short_label(is_tr))
            ));
        }
        html.push_str(&jump_links.join(" <span aria-hidden=\"true\">·</span> "));
        html.push_str("\n</td></tr>\n");
    }

    // 4. Per-Area Sections: Best 1–3 items per area + "Sitede devamı" link for remaining items
    for area in &populated_areas {
        let area_items = select_area_items(items, *area, &lead_ids, profile.per_area_cap, is_tr);
        if area_items.is_empty() {
            continue;
        }

        let area_total_in_issue = issue
            .items
            .iter()
            .filter(|i| i.area == *area)
            .count()
            .max(items.iter().filter(|i| i.area == *area).count());

        let mut shown_ids_for_area: HashSet<&str> = HashSet::new();
        for l in leads.iter().filter(|i| i.area == *area) {
            shown_ids_for_area.insert(l.id.as_str());
        }
        for a in &area_items {
            shown_ids_for_area.insert(a.id.as_str());
        }
        let remaining = area_total_in_issue.saturating_sub(shown_ids_for_area.len());

        let area_title = if is_tr {
            area.title_tr()
        } else {
            area.title()
        };

        // Area header row
        html.push_str(&format!(
            "<tr><td id=\"area-{slug}\" class=\"rule\" style=\"padding:20px 0 6px 0;border-bottom:1px solid {rule};\">\n",
            slug = escape_html(area.slug()),
            rule = COLOR_RULE
        ));
        html.push_str("<table role=\"presentation\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\"><tr>\n");
        html.push_str(&format!(
            "<td><h2 class=\"ink\" style=\"margin:0;font-family:Georgia,'Times New Roman',serif;font-size:17px;line-height:1.25;font-weight:700;color:{ink};\"><span class=\"accent\" style=\"color:{vermilion};margin-right:6px;\">{num}</span>{title}</h2></td>\n",
            ink = COLOR_INK,
            vermilion = COLOR_VERMILION,
            num = escape_html(area.numeral()),
            title = escape_html(area_title)
        ));
        html.push_str(&format!(
            "<td align=\"right\" class=\"muted\" style=\"font-size:11.5px;color:{muted};white-space:nowrap;\">{shown}/{total}</td>\n",
            muted = COLOR_MUTED,
            shown = shown_ids_for_area.len(),
            total = area_total_in_issue
        ));
        html.push_str("</tr></table>\n</td></tr>\n");

        // Selected 1–3 items in this area
        for item in &area_items {
            let detail_url = build_item_detail_url(&base, item, is_tr);
            let safe_source_url =
                sanitize_http_url(&item.url).unwrap_or_else(|| detail_url.clone());
            let headline = clean_display_headline(item, is_tr, profile.headline_max);
            let summary = clean_display_summary(item, lang, profile.item_summary_max);
            let source = source_line_html(item, is_tr, 52);
            let text_lang = text_lang_attr(item, is_tr);

            let badge = item_primary_badge(item, is_tr);

            html.push_str(&format!(
                "<tr><td class=\"rule\" style=\"padding:12px 0;border-bottom:1px solid {rule};\">\n",
                rule = COLOR_RULE
            ));
            // Eyebrow meta line (source + optional badge)
            html.push_str(&format!(
                "<div class=\"muted\" style=\"font-size:11.5px;color:{muted};margin-bottom:3px;\">{src}",
                muted = COLOR_MUTED,
                src = source
            ));
            if let Some(badge_text) = badge {
                html.push_str(&format!(
                    " <span class=\"pill\" style=\"background-color:{panel};color:{ink};border:1px solid {rule};padding:1px 5px;font-size:10.5px;font-weight:600;\">{b}</span>",
                    panel = COLOR_PANEL_BG,
                    ink = COLOR_INK,
                    rule = COLOR_RULE,
                    b = escape_html(badge_text)
                ));
            }
            html.push_str("</div>\n");

            // Clean serif headline
            html.push_str(&format!(
                "<h3{text_lang} class=\"h-title\" style=\"margin:0 0 5px 0;font-family:Georgia,'Times New Roman',serif;font-size:16px;line-height:1.32;font-weight:700;\"><a href=\"{url}\" class=\"ink\" style=\"color:{ink};text-decoration:none;\">{head}</a></h3>\n",
                url = escape_html(&detail_url),
                ink = COLOR_INK,
                head = escape_html(&headline)
            ));

            // Concise summary
            if !summary.is_empty() {
                html.push_str(&format!(
                    "<p{text_lang} class=\"muted\" style=\"margin:0 0 7px 0;font-size:14px;line-height:1.55;color:{muted};\">{sum}</p>\n",
                    muted = COLOR_MUTED,
                    sum = escape_html(&summary)
                ));
            }

            // Action links + compact tags (no float — table-safe inline flow)
            let analysis_lbl = if is_tr { "Analiz →" } else { "Analysis →" };
            let source_lbl = if is_tr { "Kaynak ↗" } else { "Source ↗" };
            let code_lbl = if is_tr { "Kod" } else { "Code" };
            let archive_lbl = if is_tr { "Arşiv" } else { "Archive" };

            html.push_str(&format!(
                "<div class=\"muted\" style=\"font-size:12px;line-height:1.5;color:{muted};\">",
                muted = COLOR_MUTED
            ));
            html.push_str(&format!(
                "<a href=\"{url}\" class=\"accent\" style=\"color:{vermilion};font-weight:700;text-decoration:none;\">{lbl}</a>",
                url = escape_html(&detail_url),
                vermilion = COLOR_VERMILION,
                lbl = escape_html(analysis_lbl)
            ));
            html.push_str(&format!(
                " <span aria-hidden=\"true\">·</span> <a href=\"{url}\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">{lbl}</a>",
                url = escape_html(&safe_source_url),
                muted = COLOR_MUTED,
                lbl = escape_html(source_lbl)
            ));

            if profile.include_secondary_links {
                if let Some(ref pdf) = item.links.pdf_url {
                    if let Some(safe_pdf) = sanitize_http_url(pdf) {
                        html.push_str(&format!(
                            " <span aria-hidden=\"true\">·</span> <a href=\"{url}\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">PDF</a>",
                            url = escape_html(&safe_pdf),
                            muted = COLOR_MUTED
                        ));
                    }
                }
                if let Some(ref code) = item.links.code_url {
                    if let Some(safe_code) = sanitize_http_url(code) {
                        html.push_str(&format!(
                            " <span aria-hidden=\"true\">·</span> <a href=\"{url}\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">{lbl}</a>",
                            url = escape_html(&safe_code),
                            muted = COLOR_MUTED,
                            lbl = escape_html(code_lbl)
                        ));
                    }
                }
                let wayback_url = format!(
                    "https://web.archive.org/web/*/{}",
                    urlencoding_wayback(&safe_source_url)
                );
                html.push_str(&format!(
                    " <span aria-hidden=\"true\">·</span> <a href=\"{url}\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">{lbl}</a>",
                    url = escape_html(&wayback_url),
                    muted = COLOR_MUTED,
                    lbl = escape_html(archive_lbl)
                ));
            }

            if profile.include_tags && !item.tags.is_empty() {
                for tag in item.tags.iter().take(2) {
                    let clean_tag = truncate_chars_clean(tag, 24);
                    if !clean_tag.is_empty() {
                        html.push_str(&format!(
                            " <span aria-hidden=\"true\">·</span> <span>#{}</span>",
                            escape_html(&clean_tag)
                        ));
                    }
                }
            }
            html.push_str("</div>\n</td></tr>\n");
        }

        // "Sitede devamı" link when more items exist in this area
        if remaining > 0 {
            let area_site_url =
                issue_page_url(&base, &issue.date, &format!("&area={}", area.slug()), is_tr);
            let more_text = if is_tr {
                format!("Sitede devamı (+{} kayıt) →", remaining)
            } else {
                format!("More on site (+{} dispatches) →", remaining)
            };
            html.push_str(&format!(
                "<tr><td style=\"padding:8px 0 4px 0;\"><a href=\"{url}\" class=\"accent\" style=\"font-size:12.5px;font-weight:700;color:{vermilion};text-decoration:underline;\">{txt}</a></td></tr>\n",
                url = escape_html(&area_site_url),
                vermilion = COLOR_VERMILION,
                txt = escape_html(&more_text)
            ));
        }
    }

    // 5. Editorial Footer + Passwordless Preferences & One-Click Unsubscribe (Never Clipped)
    html.push_str(&format!(
        "<tr><td class=\"rule\" style=\"padding-top:22px;border-top:2px solid {ink};\">\n",
        ink = COLOR_INK
    ));
    let cta_text = if is_tr {
        format!("Sitede devamı: tüm {} kaydı gör →", total_issue_items)
    } else {
        format!("Continue on site: read all {} dispatches →", total_issue_items)
    };
    html.push_str(&format!(
        "<table role=\"presentation\" class=\"epanel\" width=\"100%\" cellpadding=\"0\" cellspacing=\"0\" border=\"0\" style=\"background-color:{panel};border:1px solid {rule};margin-bottom:14px;\">\n<tr><td align=\"center\" style=\"padding:12px 16px;\"><a href=\"{url}\" class=\"accent\" style=\"font-family:Georgia,'Times New Roman',serif;font-size:14.5px;font-weight:700;color:{vermilion};text-decoration:none;\">{cta}</a></td></tr>\n</table>\n",
        panel = COLOR_PANEL_BG,
        rule = COLOR_RULE,
        url = escape_html(&full_site_url),
        vermilion = COLOR_VERMILION,
        cta = escape_html(&cta_text)
    ));

    html.push_str(&format!(
        "<div class=\"muted\" style=\"font-size:12.5px;line-height:1.7;color:{muted};\">\n",
        muted = COLOR_MUTED
    ));
    if is_tr {
        html.push_str(&format!(
            "<a href=\"{base}/k/\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">Düz metin dizini (k/)</a> <span aria-hidden=\"true\">·</span> ",
            base = escape_html(&base),
            muted = COLOR_MUTED
        ));
        html.push_str(&format!(
            "<a href=\"{prefs}\" class=\"accent\" style=\"color:{vermilion};font-weight:600;text-decoration:underline;\">Etiket &amp; Tercih Yönetimi (Şifresiz)</a>",
            prefs = escape_html(&links.prefs_url),
            vermilion = COLOR_VERMILION
        ));
    } else {
        html.push_str(&format!(
            "<a href=\"{base}/k/en/\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">Plain-text index (k/)</a> <span aria-hidden=\"true\">·</span> ",
            base = escape_html(&base),
            muted = COLOR_MUTED
        ));
        html.push_str(&format!(
            "<a href=\"{prefs}\" class=\"accent\" style=\"color:{vermilion};font-weight:600;text-decoration:underline;\">Manage Tags &amp; Preferences (No Login)</a>",
            prefs = escape_html(&links.prefs_url),
            vermilion = COLOR_VERMILION
        ));
    }
    if let Some((url, label)) = links.unsubscribe.link(is_tr) {
        html.push_str(&format!(
            " <span aria-hidden=\"true\">·</span> <a href=\"{url}\" class=\"muted\" style=\"color:{muted};text-decoration:underline;\">{label}</a>\n",
            url = escape_html(url),
            muted = COLOR_MUTED
        ));
    }
    html.push_str("</div>\n</td></tr>\n");

    html.push_str("</table>\n");
    html.push_str("<!--[if mso]></td></tr></table><![endif]-->\n");
    html.push_str("</td></tr>\n</table>\n</body>\n</html>\n");
    html
}

/// Renders the structured plain-text version (`text/plain`) for `multipart/alternative` delivery.
#[allow(dead_code)]
pub fn render_digest_email_text_with_lang(
    issue: &DailyIssue,
    items: &[&NewsItem],
    links: &MailLinks,
    site_base_url: &str,
    lang: &str,
) -> String {
    let is_tr = lang.eq_ignore_ascii_case("tr");
    let base = sanitize_base_url(site_base_url);
    let full_site_url = issue_page_url(&base, &issue.date, "&all=1", is_tr);

    let active_areas = count_active_areas(items);
    let per_area_cap = if active_areas <= 5 { 3 } else { 2 };
    let leads = select_lead_headlines(items, 5, is_tr);
    let lead_ids: HashSet<&str> = leads.iter().map(|i| i.id.as_str()).collect();
    let total_issue_items = issue.stats.qualified_items.max(issue.items.len()).max(items.len());

    let mut out = String::with_capacity(8192);
    if is_tr {
        out.push_str(&format!(
            "AHBAR · SAYI #{} · {}\n",
            issue.issue_number, issue.date
        ));
    } else {
        out.push_str(&format!(
            "AHBAR · ISSUE #{} · {}\n",
            issue.issue_number, issue.date
        ));
    }
    out.push_str("================================================================\n\n");

    if leads.is_empty() {
        out.push_str(if is_tr {
            "Bu sayı için seçtiğiniz filtrelere uyan kayıt bulunamadı.\n\n"
        } else {
            "No dispatches matched your filters for this issue.\n\n"
        });
    } else {
        out.push_str(if is_tr {
            "GÜNÜN MANŞETLERİ\n----------------\n"
        } else {
            "TODAY'S HEADLINES\n-----------------\n"
        });
        for (idx, item) in leads.iter().enumerate() {
            let detail_url = build_item_detail_url(&base, item, is_tr);
            let headline = clean_display_headline(item, is_tr, 150);
            let summary = clean_display_summary(item, lang, 210);
            out.push_str(&format!(
                "{:02}. [{} {} · {}] {}\n",
                idx + 1,
                item.area.numeral(),
                item.area.short_label(is_tr),
                source_line_text(item, is_tr, 48),
                headline
            ));
            if !summary.is_empty() {
                out.push_str(&format!("    {}\n", summary));
            }
            out.push_str(&format!("    {}\n\n", detail_url));
        }
    }

    for area in Area::ALL {
        let area_items = select_area_items(items, area, &lead_ids, per_area_cap, is_tr);
        if area_items.is_empty() {
            continue;
        }
        let area_total = issue
            .items
            .iter()
            .filter(|i| i.area == area)
            .count()
            .max(items.iter().filter(|i| i.area == area).count());
        let mut shown_ids: HashSet<&str> = leads
            .iter()
            .filter(|i| i.area == area)
            .map(|i| i.id.as_str())
            .collect();
        for a in &area_items {
            shown_ids.insert(a.id.as_str());
        }
        let remaining = area_total.saturating_sub(shown_ids.len());

        let area_title = if is_tr { area.title_tr() } else { area.title() };
        out.push_str(&format!(
            "{}. {} ({}/{})\n----------------------------------------------------------------\n",
            area.numeral(),
            area_title,
            shown_ids.len(),
            area_total
        ));
        for item in &area_items {
            let detail_url = build_item_detail_url(&base, item, is_tr);
            let headline = clean_display_headline(item, is_tr, 150);
            let summary = clean_display_summary(item, lang, 190);
            out.push_str(&format!(
                "* {} · {}\n",
                headline,
                source_line_text(item, is_tr, 52)
            ));
            if !summary.is_empty() {
                out.push_str(&format!("  {}\n", summary));
            }
            out.push_str(&format!("  {}\n\n", detail_url));
        }
        if remaining > 0 {
            let area_url =
                issue_page_url(&base, &issue.date, &format!("&area={}", area.slug()), is_tr);
            if is_tr {
                out.push_str(&format!(
                    "  Sitede devamı (+{} kayıt): {}\n\n",
                    remaining, area_url
                ));
            } else {
                out.push_str(&format!(
                    "  More on site (+{} dispatches): {}\n\n",
                    remaining, area_url
                ));
            }
        }
    }

    out.push_str("================================================================\n");
    if is_tr {
        out.push_str(&format!(
            "Tüm {} kaydı sitede oku: {}\n",
            total_issue_items, full_site_url
        ));
        out.push_str(&format!("Düz metin dizini: {}/k/\n", base));
        out.push_str(&format!("Tercihler (Şifresiz): {}\n", links.prefs_url));
    } else {
        out.push_str(&format!(
            "Read all {} dispatches on site: {}\n",
            total_issue_items, full_site_url
        ));
        out.push_str(&format!("Plain-text index: {}/k/en/\n", base));
        out.push_str(&format!("Manage Preferences (No Login): {}\n", links.prefs_url));
    }
    if let Some((url, label)) = links.unsubscribe.link(is_tr) {
        out.push_str(&format!("{label}: {url}\n"));
    }
    out
}

fn select_lead_headlines<'a>(items: &[&'a NewsItem], cap: usize, is_tr: bool) -> Vec<&'a NewsItem> {
    if cap == 0 || items.is_empty() {
        return Vec::new();
    }

    // Among records of the same rank a Turkish mail leads with those that have Turkish words.
    let mut ranked: Vec<(usize, &'a NewsItem)> = items.iter().copied().enumerate().collect();
    ranked.sort_by(|(ia, a), (ib, b)| {
        b.is_top_pick
            .cmp(&a.is_top_pick)
            .then_with(|| is_foreign(a, is_tr).cmp(&is_foreign(b, is_tr)))
            .then_with(|| b.metrics.final_score.total_cmp(&a.metrics.final_score))
            .then_with(|| ia.cmp(ib))
    });

    let mut chosen: Vec<&'a NewsItem> = Vec::with_capacity(cap.min(items.len()));
    let mut used_areas: HashSet<Area> = HashSet::new();
    let mut used_ids: HashSet<&str> = HashSet::new();

    // Pass 1: maximize cross-disciplinary breadth across distinct areas
    for &(_, item) in &ranked {
        if chosen.len() >= cap {
            break;
        }
        if used_areas.insert(item.area) && used_ids.insert(item.id.as_str()) {
            chosen.push(item);
        }
    }

    // Pass 2: fill remaining lead slots with highest-ranked remaining dispatches
    for &(_, item) in &ranked {
        if chosen.len() >= cap {
            break;
        }
        if used_ids.insert(item.id.as_str()) {
            chosen.push(item);
        }
    }

    chosen
}

fn select_area_items<'a>(
    items: &[&'a NewsItem],
    area: Area,
    lead_ids: &HashSet<&str>,
    per_area_cap: usize,
    is_tr: bool,
) -> Vec<&'a NewsItem> {
    if per_area_cap == 0 {
        return Vec::new();
    }

    let mut area_ranked: Vec<(usize, &'a NewsItem)> = items
        .iter()
        .copied()
        .enumerate()
        .filter(|(_, item)| item.area == area)
        .collect();

    if area_ranked.is_empty() {
        return Vec::new();
    }

    area_ranked.sort_by(|(ia, a), (ib, b)| {
        b.is_top_pick
            .cmp(&a.is_top_pick)
            .then_with(|| is_foreign(a, is_tr).cmp(&is_foreign(b, is_tr)))
            .then_with(|| b.metrics.final_score.total_cmp(&a.metrics.final_score))
            .then_with(|| ia.cmp(ib))
    });

    let mut selected: Vec<&'a NewsItem> = area_ranked
        .iter()
        .map(|(_, item)| *item)
        .filter(|item| !lead_ids.contains(item.id.as_str()))
        .take(per_area_cap)
        .collect();

    // If every item in this area was already shown in Leads, show the top 1 so the area isn't hidden.
    if selected.is_empty() {
        selected.push(area_ranked[0].1);
    }

    selected
}

fn count_active_areas(items: &[&NewsItem]) -> usize {
    let mut areas = HashSet::new();
    for item in items {
        areas.insert(item.area);
    }
    areas.len()
}

fn build_preheader(leads: &[&NewsItem], edition_label: &str, is_tr: bool) -> String {
    if leads.is_empty() {
        return format!("Ahbar · {}", edition_label);
    }
    let titles: Vec<String> = leads
        .iter()
        .take(2)
        .map(|i| clean_display_headline(i, is_tr, 65))
        .collect();
    truncate_chars_clean(&format!("{} — {}", edition_label, titles.join(" · ")), 140)
}

/// Address of one issue on the site. The bare site shows the newest issue, so a link without
/// `issue` stopped working the next morning; the language is named for the same reason.
fn issue_page_url(base: &str, date: &str, query: &str, is_tr: bool) -> String {
    let lang = if is_tr { "tr" } else { "en" };
    format!("{}/?issue={}{}&lang={}", base, urlencoding_simple(date), query, lang)
}

fn build_item_detail_url(base: &str, item: &NewsItem, is_tr: bool) -> String {
    let query = format!("&item={}", urlencoding_simple(&item.id));
    issue_page_url(base, &item.issue_date, &query, is_tr)
}

fn sanitize_base_url(raw: &str) -> String {
    sanitize_http_url(raw)
        .unwrap_or_else(|| DEFAULT_SITE_BASE.to_string())
        .trim_end_matches('/')
        .to_string()
}

/// True for a record that a Turkish text shows in English because it has no Turkish words yet.
fn is_foreign(item: &NewsItem, is_tr: bool) -> bool {
    is_tr && !item.has_turkish()
}

/// `lang` attribute for the texts of a record, so that screen readers read English as English.
fn text_lang_attr(item: &NewsItem, is_tr: bool) -> &'static str {
    if is_foreign(item, is_tr) {
        " lang=\"en\""
    } else {
        ""
    }
}

/// Source line of a record in the HTML mail. `lang` keeps a Turkish mail from upper-casing the
/// "i" of a proper name to "İ".
fn source_line_html(item: &NewsItem, is_tr: bool, max_chars: usize) -> String {
    let name = truncate_chars_clean(&item.source_name, max_chars);
    let lang = if name.contains(['ğ', 'Ğ', 'ş', 'Ş', 'ı', 'İ']) { "tr" } else { "en" };
    let note = if is_foreign(item, is_tr) {
        format!(" <span style=\"font-weight:400;text-transform:none;\">{ENGLISH_NOTE}</span>")
    } else {
        String::new()
    };
    format!("<span lang=\"{lang}\">{}</span>{note}", escape_html(&name))
}

/// Source line of a record in the plain-text mail.
fn source_line_text(item: &NewsItem, is_tr: bool, max_chars: usize) -> String {
    let name = truncate_chars_clean(&item.source_name, max_chars);
    if is_foreign(item, is_tr) {
        format!("{name} {ENGLISH_NOTE}")
    } else {
        name
    }
}

fn clean_display_headline(item: &NewsItem, is_tr: bool, max_chars: usize) -> String {
    let raw = match &item.headline_tr {
        Some(headline_tr) if is_tr && item.has_turkish() => headline_tr,
        _ => &item.headline,
    };

    let mut s = raw.trim();
    // Strip redundant trailing " (<Area Title>)" and " — <Source Name>" injected by legacy fallback templates
    let area_suffix_tr = format!(" ({})", item.area.title_tr());
    let area_suffix_en = format!(" ({})", item.area.title());
    if let Some(stripped) = s.strip_suffix(&area_suffix_tr) {
        s = stripped.trim_end();
    } else if let Some(stripped) = s.strip_suffix(&area_suffix_en) {
        s = stripped.trim_end();
    }

    let source_emdash = format!(" — {}", item.source_name.trim());
    let source_hyphen = format!(" - {}", item.source_name.trim());
    if !item.source_name.trim().is_empty() {
        if let Some(stripped) = s.strip_suffix(&source_emdash) {
            s = stripped.trim_end();
        } else if let Some(stripped) = s.strip_suffix(&source_hyphen) {
            s = stripped.trim_end();
        }
    }

    let unicode = latex_to_email_unicode(s);
    truncate_chars_clean(&collapse_whitespace(&unicode), max_chars)
}

fn clean_display_summary(item: &NewsItem, lang: &str, max_chars: usize) -> String {
    if max_chars == 0 {
        return String::new();
    }
    // A Turkish summary under an English headline would be a half-translated record.
    let raw = item.simple_summary(if item.has_turkish() { lang } else { "en" });
    let unicode = latex_to_email_unicode(raw);
    truncate_chars_clean(&collapse_whitespace(&unicode), max_chars)
}

fn item_primary_badge(item: &NewsItem, is_tr: bool) -> Option<&'static str> {
    if item.tags.iter().any(|t| t == "open-weights" || t == "ai-models") {
        return Some(if is_tr { "Açık Model" } else { "Open Model" });
    }
    if item.links.code_url.is_some() {
        return Some(if is_tr { "Açık Kod" } else { "Code" });
    }
    if item.is_paper {
        return Some(if is_tr { "Bildiri" } else { "Paper" });
    }
    None
}

/// Text for HTML mail and Telegram. `&apos;` is XML: Telegram and Outlook print it as it stands.
fn escape_html(s: &str) -> String {
    escape_xml(s).replace("&apos;", "&#39;")
}

fn collapse_whitespace(s: &str) -> String {
    s.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// UTF-8 safe char truncation that prefers a clean word boundary and appends `…`.
fn truncate_chars_clean(s: &str, max_chars: usize) -> String {
    let trimmed = s.trim();
    if max_chars == 0 {
        return String::new();
    }
    if trimmed.chars().count() <= max_chars {
        return trimmed.to_string();
    }
    if max_chars == 1 {
        return "…".to_string();
    }
    let limit = max_chars - 1;
    let cut_byte = trimmed
        .char_indices()
        .nth(limit)
        .map(|(idx, _)| idx)
        .unwrap_or(trimmed.len());
    let prefix = &trimmed[..cut_byte];
    let clean = match prefix.rfind(char::is_whitespace) {
        Some(ws) if ws > cut_byte / 2 => prefix[..ws].trim_end(),
        _ => prefix.trim_end(),
    };
    format!("{}…", clean)
}

fn parse_sender_info(raw: &str, default_name: &str) -> (String, String) {
    let s = sanitize_header_value(raw);
    if let (Some(start), Some(end)) = (s.find('<'), s.rfind('>')) {
        if start < end {
            let name = s[..start].trim().trim_matches('"').trim();
            let email = s[start + 1..end].trim();
            return (
                if name.is_empty() {
                    default_name.to_string()
                } else {
                    name.to_string()
                },
                email.to_string(),
            );
        }
    }
    (default_name.to_string(), s)
}

/// Strips CR, LF, NUL and other ASCII control characters to prevent SMTP/HTTP header injection.
fn sanitize_header_value(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .collect::<String>()
        .trim()
        .to_string()
}

/// Validates a recipient email address strictly before SMTP/API dispatch.
pub fn validate_recipient_email(raw: &str) -> Result<String, String> {
    if raw.chars().any(|c| c.is_control()) {
        return Err("Recipient email contains control characters".to_string());
    }
    let trimmed = raw.trim();
    if trimmed.is_empty() || trimmed.len() > 254 || trimmed.chars().any(char::is_whitespace) {
        return Err("Invalid recipient email format".to_string());
    }
    let mut parts = trimmed.split('@');
    let local = parts.next().unwrap_or("");
    let domain = parts.next().unwrap_or("");
    if parts.next().is_some()
        || local.is_empty()
        || local.len() > 64
        || local.starts_with('.')
        || local.ends_with('.')
        || domain.len() < 3
        || !domain.contains('.')
        || domain.starts_with('.')
        || domain.ends_with('.')
        || !domain
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'))
    {
        return Err("Invalid recipient email format".to_string());
    }
    Ok(trimmed.to_string())
}

fn validate_unsubscribe_url(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.chars().any(|c| {
            c.is_control() || c.is_whitespace() || matches!(c, '<' | '>' | '"' | '\'')
        })
    {
        return None;
    }
    sanitize_http_url(trimmed)
}

/// Extracts the unsubscribe URL embedded in an Ahbar HTML email (for backwards-compatible callers).
#[cfg(test)]
pub fn extract_unsubscribe_url(html: &str) -> Option<String> {
    let mut search_from = 0usize;
    while let Some(rel_href) = html[search_from..].find("href=\"") {
        let start = search_from + rel_href + 6;
        let Some(rel_end) = html[start..].find('"') else {
            break;
        };
        let candidate = &html[start..start + rel_end];
        if candidate.contains("/api/unsubscribe") {
            let unescaped = candidate
                .replace("&amp;", "&")
                .replace("&quot;", "\"")
                .replace("&#39;", "'");
            return validate_unsubscribe_url(&unescaped);
        }
        search_from = start + rel_end + 1;
    }
    None
}

/// Converts an HTML email body into a readable plain-text fallback for `multipart/alternative`.
pub fn html_to_plain_text(html: &str) -> String {
    // Drop <head>...</head> and <style>...</style> blocks so CSS never leaks into plain text.
    let without_head = strip_tag_block(html, "head");
    let without_style = strip_tag_block(&without_head, "style");

    let mut out = String::with_capacity(without_style.len() / 2);
    let mut in_tag = false;
    let mut tag_buf = String::new();

    for ch in without_style.chars() {
        match ch {
            '<' => {
                in_tag = true;
                tag_buf.clear();
            }
            '>' => {
                in_tag = false;
                let tag_lower = tag_buf.trim().to_ascii_lowercase();
                if tag_lower.starts_with("/p")
                    || tag_lower.starts_with("/div")
                    || tag_lower.starts_with("/tr")
                    || tag_lower.starts_with("/h1")
                    || tag_lower.starts_with("/h2")
                    || tag_lower.starts_with("/h3")
                    || tag_lower.starts_with("br")
                {
                    out.push('\n');
                }
            }
            _ if in_tag => tag_buf.push(ch),
            _ => out.push(ch),
        }
    }

    let decoded = out
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'")
        .replace("&#9711;", "◯")
        .replace("&nbsp;", " ")
        .replace("&zwnj;", "");

    let mut lines: Vec<String> = Vec::new();
    for line in decoded.lines() {
        let cleaned = collapse_whitespace(line);
        if !cleaned.is_empty() {
            lines.push(cleaned);
        }
    }
    lines.join("\n")
}

fn strip_tag_block(input: &str, tag: &str) -> String {
    let lower = input.to_ascii_lowercase();
    let open = format!("<{}", tag);
    let close = format!("</{}>", tag);
    let mut result = String::with_capacity(input.len());
    let mut cursor = 0usize;

    while let Some(rel_start) = lower[cursor..].find(&open) {
        let start = cursor + rel_start;
        result.push_str(&input[cursor..start]);
        if let Some(rel_end) = lower[start..].find(&close) {
            cursor = start + rel_end + close.len();
        } else {
            cursor = input.len();
            break;
        }
    }
    if cursor < input.len() {
        result.push_str(&input[cursor..]);
    }
    result
}

/// Builds an RFC 5322 + RFC 2046 (`multipart/alternative`) SMTP `Message` with `List-Unsubscribe`, ready for transport.
pub fn build_smtp_message(
    from_header: &str,
    smtp_user: &str,
    to_email: &str,
    subject: &str,
    text_body: &str,
    html_body: &str,
    unsubscribe: &Unsubscribe,
) -> Result<Message, String> {
    let safe_to = validate_recipient_email(to_email)?;
    let safe_subject = sanitize_header_value(subject);
    let safe_from = sanitize_header_value(from_header);
    let safe_user = sanitize_header_value(smtp_user);

    let from_mailbox = match safe_from.parse() {
        Ok(f) => f,
        Err(_) => safe_user
            .parse()
            .map_err(|e| format!("Invalid SMTP sender address: {}", e))?,
    };
    let to_mailbox = safe_to
        .parse()
        .map_err(|e| format!("Invalid recipient email: {}", e))?;

    let mut builder = Message::builder()
        .from(from_mailbox)
        .to(to_mailbox)
        .subject(safe_subject);

    for (name, value) in unsubscribe.headers() {
        builder = builder.raw_header(HeaderValue::new(HeaderName::new_from_ascii_str(name), value));
    }

    let plain = if text_body.trim().is_empty() {
        html_to_plain_text(html_body)
    } else {
        text_body.to_string()
    };

    builder
        .multipart(MultiPart::alternative_plain_html(
            plain,
            html_body.to_string(),
        ))
        .map_err(|e| format!("Failed to build SMTP multipart message: {}", e))
}

/// Builds the Brevo REST API payload with both `htmlContent` and `textContent` plus unsubscribe headers.
pub fn build_brevo_payload(
    sender_name: &str,
    sender_email: &str,
    to_email: &str,
    subject: &str,
    text_body: &str,
    html_body: &str,
    unsubscribe: &Unsubscribe,
) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "sender": {
            "name": sanitize_header_value(sender_name),
            "email": sanitize_header_value(sender_email)
        },
        "to": [{ "email": sanitize_header_value(to_email) }],
        "subject": sanitize_header_value(subject),
        "htmlContent": html_body,
        "textContent": text_body
    });
    if let Some(headers) = unsubscribe.headers_json() {
        payload["headers"] = headers;
    }
    payload
}

/// Builds the Resend REST API payload with both `html` and `text` plus unsubscribe headers.
pub fn build_resend_payload(
    from_addr: &str,
    to_email: &str,
    subject: &str,
    text_body: &str,
    html_body: &str,
    unsubscribe: &Unsubscribe,
) -> serde_json::Value {
    let mut payload = serde_json::json!({
        "from": sanitize_header_value(from_addr),
        "to": [sanitize_header_value(to_email)],
        "subject": sanitize_header_value(subject),
        "html": html_body,
        "text": text_body
    });
    if let Some(headers) = unsubscribe.headers_json() {
        payload["headers"] = headers;
    }
    payload
}

fn resolve_smtp_host_with<F>(smtp_user: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    lookup("SMTP_HOST").unwrap_or_else(|| {
        if smtp_user.ends_with("@gmail.com") {
            "smtp.gmail.com".to_string()
        } else {
            "localhost".to_string()
        }
    })
}

fn resolve_smtp_from_with<F>(smtp_user: &str, lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    lookup("AHBAR_FROM_EMAIL")
        .or_else(|| lookup("AHBAR_FROM_ADDRESS"))
        .unwrap_or_else(|| format!("Ahbar Bülten <{}>", smtp_user))
}

fn resolve_brevo_from_with<F>(lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    lookup("AHBAR_FROM_EMAIL")
        .or_else(|| lookup("AHBAR_FROM_ADDRESS"))
        .unwrap_or_else(|| "digest@ahbar.dev".to_string())
}

fn resolve_resend_from_with<F>(lookup: F) -> String
where
    F: Fn(&str) -> Option<String>,
{
    lookup("AHBAR_FROM_EMAIL")
        .or_else(|| lookup("AHBAR_FROM_ADDRESS"))
        .unwrap_or_else(|| "Ahbar Digest <onboarding@resend.dev>".to_string())
}

/// Reads a setting; the environment in production, a table in tests.
pub type Lookup<'a> = &'a dyn Fn(&str) -> Option<String>;

/// Base addresses of the delivery services; tests point them at a local server.
pub struct Apis {
    pub telegram: String,
    pub resend: String,
    pub brevo: String,
}

impl Default for Apis {
    fn default() -> Self {
        Apis {
            telegram: "https://api.telegram.org".into(),
            resend: "https://api.resend.com".into(),
            brevo: "https://api.brevo.com/v3".into(),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MailProvider {
    Smtp,
    Brevo,
    Resend,
}

/// The service mails go out through, `None` if none is set up. A service chosen with
/// `EMAIL_PROVIDER` is never replaced by another one: its sender address may not be valid there.
pub fn mail_provider(lookup: Lookup<'_>) -> Result<Option<MailProvider>, String> {
    use MailProvider::{Brevo, Resend, Smtp};
    let is_set_up = |p: &MailProvider| match p {
        Smtp => lookup("SMTP_USER").is_some() && lookup("SMTP_PASS").is_some(),
        Brevo => lookup("BREVO_API_KEY").is_some(),
        Resend => lookup("RESEND_API_KEY").is_some(),
    };
    let chosen = match lookup("EMAIL_PROVIDER").map(|p| p.trim().to_lowercase()).as_deref() {
        None | Some("") => return Ok([Smtp, Brevo, Resend].into_iter().find(is_set_up)),
        Some("smtp" | "gmail") => Smtp,
        Some("brevo") => Brevo,
        Some("resend") => Resend,
        Some(_) => return Err("EMAIL_PROVIDER tanınmıyor (smtp, gmail, brevo ya da resend olmalı)".into()),
    };
    if is_set_up(&chosen) {
        Ok(Some(chosen))
    } else {
        Err(format!("EMAIL_PROVIDER {chosen:?} seçiyor ama onun anahtarı tanımlı değil"))
    }
}

/// How to reach the mail service.
pub struct MailRoute<'a> {
    pub client: &'a Client,
    pub apis: &'a Apis,
    pub lookup: Lookup<'a>,
    pub provider: MailProvider,
}

impl MailRoute<'_> {
    /// Sends one `multipart/alternative` mail. Resend sends a mail with a known `idempotency_key`
    /// only once in 24 hours, which covers a run that ended between sending and noting it down.
    pub async fn send(
        &self,
        to_email: &str,
        subject: &str,
        body: &RenderedEmail,
        unsubscribe: &Unsubscribe,
        idempotency_key: Option<&str>,
    ) -> Result<(), String> {
        let to = validate_recipient_email(to_email)?;
        let subject = sanitize_header_value(subject);
        let (text, html) = (body.text.as_str(), body.html.as_str());
        let setting = |key: &str| (self.lookup)(key).ok_or_else(|| format!("{key} tanımlı değil"));

        let request = match self.provider {
            MailProvider::Smtp => {
                let (user, pass) = (setting("SMTP_USER")?, setting("SMTP_PASS")?);
                let from = resolve_smtp_from_with(&user, self.lookup);
                let mail = build_smtp_message(&from, &user, &to, &subject, text, html, unsubscribe)?;
                return self.send_smtp(&user, &pass, mail).await;
            }
            MailProvider::Brevo => {
                let from = resolve_brevo_from_with(self.lookup);
                let (name, address) = parse_sender_info(&from, "Ahbar Bülten");
                self.client
                    .post(format!("{}/smtp/email", self.apis.brevo))
                    .header("api-key", setting("BREVO_API_KEY")?)
                    .json(&build_brevo_payload(&name, &address, &to, &subject, text, html, unsubscribe))
            }
            MailProvider::Resend => {
                let from = resolve_resend_from_with(self.lookup);
                let request = self
                    .client
                    .post(format!("{}/emails", self.apis.resend))
                    .bearer_auth(setting("RESEND_API_KEY")?)
                    .json(&build_resend_payload(&from, &to, &subject, text, html, unsubscribe));
                match idempotency_key {
                    Some(key) => request.header("Idempotency-Key", key),
                    None => request,
                }
            }
        };
        let resp = request.send().await.map_err(|e| e.to_string())?;
        if resp.status().is_success() {
            return Ok(());
        }
        let status = resp.status();
        let err_text = resp.text().await.unwrap_or_default();
        Err(format!("{:?} API error (HTTP {status}): {err_text}", self.provider))
    }

    /// Gmail with an app password, or any other mail server.
    async fn send_smtp(&self, user: &str, pass: &str, mail: Message) -> Result<(), String> {
        let host = resolve_smtp_host_with(user, self.lookup);
        let port: u16 = (self.lookup)("SMTP_PORT").and_then(|p| p.parse().ok()).unwrap_or(587);
        let builder = if port == 465 {
            AsyncSmtpTransport::<Tokio1Executor>::relay(&host)
        } else {
            AsyncSmtpTransport::<Tokio1Executor>::starttls_relay(&host)
        };
        let creds = Credentials::new(user.to_string(), pass.replace(' ', ""));
        let transport = builder
            .map_err(|e| format!("Failed to configure SMTP transport for {host}: {e}"))?
            .credentials(creds)
            .port(port)
            .timeout(Some(crate::DELIVERY_TIMEOUT))
            .build();
        let sent = transport.send(mail).await;
        sent.map(|_| ()).map_err(|e| format!("SMTP delivery error via {host}: {e}"))
    }
}

fn urlencoding_simple(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Encodes a target URL for Wayback Machine path embedding (`https://web.archive.org/web/*/<url>`).
fn urlencoding_wayback(url: &str) -> String {
    let mut out = String::with_capacity(url.len());
    for b in url.bytes() {
        if b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b':' | b'/') {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

/// Builds the HTML formatted text for Telegram Bot broadcast without ever splitting an HTML tag.
pub fn build_telegram_digest_text(issue: &DailyIssue, site_base_url: &str) -> String {
    let base = sanitize_base_url(site_base_url);
    let header = format!(
        "⚡ <b>Ahbar — Günlük Bilim &amp; Teknoloji Seçkisi</b> (Sayı #{})\n<i>{} · {} Nitelikli Kayıt</i>\n\n",
        issue.issue_number, issue.date, issue.stats.qualified_items
    );
    let footer = format!(
        "🌐 <a href=\"{}\">Tüm bülteni web üzerinde oku ({}) →</a>",
        escape_html(&issue_page_url(&base, &issue.date, "", true)),
        issue.items.len()
    );

    const TELEGRAM_SAFE_CHARS: usize = 3900;
    let footer_chars = footer.chars().count();
    let mut text = header;

    let mut picked = Vec::new();
    for area in Area::ALL {
        let in_area = || issue.items.iter().filter(move |i| i.area == area);
        if let Some(item) = in_area()
            .find(|i| i.is_top_pick && i.has_turkish())
            .or_else(|| in_area().find(|i| i.is_top_pick))
            .or_else(|| in_area().next())
        {
            picked.push(item);
        }
    }

    for item in picked.iter().take(10) {
        let title = clean_display_headline(item, true, 120);
        let summary = clean_display_summary(item, "tr", 220);
        let safe_url = sanitize_http_url(&item.url).unwrap_or_else(|| base.clone());
        let item_link = build_item_detail_url(&base, item, true);

        let block = format!(
            "<b>{} {}</b> · <a href=\"{}\">{}</a>\n{}\n<a href=\"{}\">Detay &amp; Analiz →</a> · <a href=\"{}\">Kaynak ↗</a>{}\n\n",
            item.area.numeral(),
            escape_html(item.area.title_tr()),
            escape_html(&item_link),
            escape_html(&title),
            escape_html(&summary),
            escape_html(&item_link),
            escape_html(&safe_url),
            if is_foreign(item, true) { format!(" {ENGLISH_NOTE}") } else { String::new() }
        );

        if text.chars().count() + block.chars().count() + footer_chars > TELEGRAM_SAFE_CHARS {
            break;
        }
        text.push_str(&block);
    }

    text.push_str(&footer);
    text
}

/// Dispatches a high-priority summary of the daily issue to Telegram via Bot API.
pub async fn dispatch_telegram_digest(
    client: &Client,
    api: &str,
    issue: &DailyIssue,
    bot_token: &str,
    chat_id: &str,
    site_base_url: &str,
) -> Result<String, String> {
    let text = build_telegram_digest_text(issue, site_base_url);
    let url = format!("{}/bot{}/sendMessage", api, bot_token);
    let payload = serde_json::json!({
        "chat_id": chat_id,
        "text": text,
        "parse_mode": "HTML",
        "disable_web_page_preview": true
    });

    let resp = client
        .post(&url)
        .json(&payload)
        .send()
        .await
        // The request URL holds the bot token.
        .map_err(|e| e.without_url().to_string())?;

    if !resp.status().is_success() {
        let err_body = resp.text().await.unwrap_or_default();
        return Err(format!("Telegram API error: {}", err_body));
    }

    Ok("telegram_ok".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ahbar_shared::{DigestDensity, IssueStats, ItemLinks, ItemMetrics, TechnicalDetail};
    use std::path::PathBuf;

    const API_UNSUB: &str = "https://api.example.org/api/unsubscribe?email=a%40b.org&token=abc";

    fn api_links() -> MailLinks {
        let unsubscribe = Unsubscribe::new(
            Some("https://api.example.org/"),
            Some("sender@example.org"),
            "reader@example.org",
            "secret",
            "tr",
        );
        MailLinks::new(DEFAULT_SITE_BASE, "reader@example.org", "secret", unsubscribe)
    }

    fn make_item(idx: usize, area: Area, is_top_pick: bool, headline: &str, summary: &str) -> NewsItem {
        NewsItem {
            id: format!("2026-11-28-{:02}-item-{}", idx, area.slug()),
            issue_date: "2026-11-28".to_string(),
            issue_number: 41,
            area,
            is_top_pick,
            is_paper: idx.is_multiple_of(2),
            headline: headline.to_string(),
            summary: summary.to_string(),
            headline_tr: Some(format!("{} — Kaynak {} ({})", headline, idx, area.title_tr())),
            summary_tr: Some(summary.to_string()),
            summary_simple: Some(summary.to_string()),
            summary_simple_tr: Some(summary.to_string()),
            summary_technical: None,
            summary_technical_tr: None,
            detail: TechnicalDetail::default(),
            original_title: headline.to_string(),
            authors: vec!["A. Researcher".to_string()],
            source_name: format!("Kaynak {}", idx),
            url: format!("https://example.org/paper/{}?ref=1&v=2", idx),
            links: ItemLinks {
                pdf_url: if idx.is_multiple_of(2) {
                    Some(format!("https://arxiv.org/pdf/2611.{:05}.pdf", idx))
                } else {
                    None
                },
                html_ar5iv_url: None,
                code_url: if idx.is_multiple_of(3) {
                    Some(format!("https://github.com/example/repo-{}", idx))
                } else {
                    None
                },
                discussion_url: None,
                discussion_label: None,
                clustered_sources: Vec::new(),
            },
            tags: vec!["systems".to_string(), "formal-methods".to_string(), "rust".to_string()],
            metrics: ItemMetrics {
                base_score: 10.0 + (idx as f64) * 0.1,
                llm_novelty: Some(8.5),
                llm_rigor: Some(8.5),
                final_score: 20.0 - (idx % 9) as f64,
                community_points: 100,
                cross_source_count: 2,
                citation_count: None,
                influential_citations: None,
            },
            published_at: "2026-11-28T05:00:00Z".to_string(),
            summary_quality: Default::default(),
            content_lang: None,
        }
    }

    fn make_90_item_issue(headline_repeat: usize, summary_repeat: usize) -> DailyIssue {
        let mut items = Vec::with_capacity(90);
        for (a_idx, &area) in Area::ALL.iter().enumerate() {
            for k in 0..9 {
                let idx = a_idx * 9 + k + 1;
                let head = format!(
                    "Sayısal doğrulama ve ölçeklenebilir çıkarım ({}) {}",
                    idx,
                    "Çığır açan sonuçlar & kuramsal sınırlar ".repeat(headline_repeat)
                );
                let sum = format!(
                    "Araştırmacılar $O(n \\log n)$ karmaşıklıkta çalışan yeni bir yaklaşım tanıttı ({}). {}",
                    idx,
                    "Türkçe çok baytlı karakterler ğşçıöüİ ve ölçüm verileri <detay> & \"alıntı\". ".repeat(summary_repeat)
                );
                items.push(make_item(idx, area, k < 3, &head, &sum));
            }
        }
        DailyIssue {
            issue_number: 41,
            date: "2026-11-28".to_string(),
            edition_type: EditionType::Daily,
            generated_at: "2026-11-28T05:00:00Z".to_string(),
            stats: IssueStats {
                sources_checked: 92,
                sources_healthy: 72,
                raw_items_scanned: 1600,
                clusters_formed: 1500,
                qualified_items: 90,
                top_picks_count: 30,
                ..Default::default()
            },
            items,
        }
    }

    fn hex_to_luminance(hex: &str) -> f64 {
        let h = hex.trim_start_matches('#');
        let r = u8::from_str_radix(&h[0..2], 16).unwrap() as f64 / 255.0;
        let g = u8::from_str_radix(&h[2..4], 16).unwrap() as f64 / 255.0;
        let b = u8::from_str_radix(&h[4..6], 16).unwrap() as f64 / 255.0;
        let lin = |c: f64| {
            if c <= 0.03928 {
                c / 12.92
            } else {
                ((c + 0.055) / 1.055).powf(2.4)
            }
        };
        0.2126 * lin(r) + 0.7152 * lin(g) + 0.0722 * lin(b)
    }

    fn contrast_ratio(fg: &str, bg: &str) -> f64 {
        let l1 = hex_to_luminance(fg);
        let l2 = hex_to_luminance(bg);
        let (hi, lo) = if l1 >= l2 { (l1, l2) } else { (l2, l1) };
        (hi + 0.05) / (lo + 0.05)
    }

    #[test]
    fn test_email_renders_directly_without_fluff() {
        let issue = DailyIssue {
            issue_number: 1,
            date: "2026-10-19".to_string(),
            edition_type: EditionType::Daily,
            generated_at: "2026-10-19T05:00:00Z".to_string(),
            stats: IssueStats::default(),
            items: Vec::new(),
        };
        let html = render_digest_email_html_with_lang(
            &issue,
            &[],
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "en",
        );
        assert!(html.contains("Ahbar"));
        assert!(html.contains("Manage Tags &amp; Preferences (No Login)"));
        assert!(html.contains("One-Click Unsubscribe"));
        assert!(html.len() < MAX_EMAIL_HTML_BYTES);
    }

    #[test]
    fn test_telegram_digest_formatting() {
        let issue = DailyIssue {
            issue_number: 42,
            date: "2026-10-19".to_string(),
            edition_type: EditionType::Daily,
            generated_at: "2026-10-19T05:00:00Z".to_string(),
            stats: IssueStats {
                qualified_items: 25,
                ..Default::default()
            },
            items: Vec::new(),
        };
        let text = build_telegram_digest_text(&issue, "https://latifkedi.github.io/ahbar");
        assert!(text.contains("Ahbar — Günlük Bilim &amp; Teknoloji Seçkisi"));
        assert!(text.contains("Sayı #42"));
    }

    #[test]
    fn test_90_item_issue_stays_strictly_under_90kb_tr_and_en() {
        let issue = make_90_item_issue(2, 4);
        let all_refs: Vec<&NewsItem> = issue.items.iter().collect();

        for lang in ["tr", "en"] {
            let html = render_digest_email_html_with_lang(
                &issue,
                &all_refs,
                &api_links(),
                "https://latifkedi.github.io/ahbar",
                lang,
            );
            assert!(
                html.len() < MAX_EMAIL_HTML_BYTES,
                "lang={} HTML exceeded 90 KB: {} bytes",
                lang,
                html.len()
            );
            assert!(html.contains("https://api.example.org/api/unsubscribe?email="));
            assert!(!html.contains("?unsub=1"), "the static site cannot unsubscribe anybody");
            assert!(html.contains("?prefs=1"));
        }
    }

    #[test]
    fn test_adversarial_huge_90_item_issue_never_exceeds_90kb_or_panics() {
        // Massive headlines, summaries full of HTML entities (&, <, >, ") and multi-byte UTF-8
        let mut issue = make_90_item_issue(20, 40);
        for item in &mut issue.items {
            item.headline = format!("🚀 {}", "&<>\"'ğşçıöüİ".repeat(400));
            item.headline_tr = Some(item.headline.clone());
            item.summary_simple = Some(format!("∑ {}", "&<>\"'ığüşöç🚀".repeat(600)));
            item.summary_simple_tr = item.summary_simple.clone();
            item.tags = (0..30).map(|t| format!("tag-{}-{}", t, "x".repeat(50))).collect();
        }
        let all_refs: Vec<&NewsItem> = issue.items.iter().collect();

        let html = render_digest_email_html_with_lang(
            &issue,
            &all_refs,
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "tr",
        );
        assert!(
            html.len() < MAX_EMAIL_HTML_BYTES,
            "adversarial HTML exceeded 90 KB: {} bytes",
            html.len()
        );
        assert!(html.contains("Tek Tıkla Abonelikten Çık"));
        assert!(html.contains("</html>"));
    }

    #[test]
    fn test_first_screen_headlines_before_areas_and_continuation_links() {
        let issue = make_90_item_issue(1, 2);
        let all_refs: Vec<&NewsItem> = issue.items.iter().collect();

        let html_tr = render_digest_email_html_with_lang(
            &issue,
            &all_refs,
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "tr",
        );
        let pos_masthead = html_tr.find("SAYI #41 · 2026-11-28").unwrap();
        let pos_leads = html_tr.find("GÜNÜN MANŞETLERİ").unwrap();
        let pos_area_cs = html_tr.find("id=\"area-cs\"").unwrap();
        assert!(pos_masthead < pos_leads);
        assert!(pos_leads < pos_area_cs);
        assert!(html_tr.contains("Sitede devamı (+"));
        // Verify 5 lead numbers exist (01..05)
        assert!(html_tr.contains(">01<"));
        assert!(html_tr.contains(">05<"));

        let html_en = render_digest_email_html_with_lang(
            &issue,
            &all_refs,
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "en",
        );
        assert!(html_en.contains("TODAY&#39;S HEADLINES"));
        assert!(html_en.contains("More on site (+"));
        // Ensure zero Turkish UI chrome leaked into English email
        assert!(!html_en.contains("GitHub Kaynak Kodu"));
        assert!(!html_en.contains("Ahbar Analizi"));
        assert!(!html_en.contains("Sitede devamı"));
        assert!(!html_en.contains("GÜNÜN MANŞETLERİ"));
    }

    #[test]
    fn test_dark_mode_mso_accessibility_and_palette_tokens() {
        let issue = make_90_item_issue(1, 1);
        let all_refs: Vec<&NewsItem> = issue.items.iter().collect();

        let html = render_digest_email_html_with_lang(
            &issue,
            &all_refs,
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "tr",
        );

        // Color-scheme & dark mode
        assert!(html.contains("<meta name=\"color-scheme\" content=\"light dark\">"));
        assert!(html.contains("<meta name=\"supported-color-schemes\" content=\"light dark\">"));
        assert!(html.contains("@media (prefers-color-scheme:dark)"));
        assert!(html.contains("[data-ogsc]"));

        // Outlook MSO conditionals
        assert!(html.contains("<!--[if mso]>"));
        assert!(html.contains("o:OfficeDocumentSettings"));

        // Palette tokens
        assert!(html.contains("#f8f6f0"));
        assert!(html.contains("#181714"));
        assert!(html.contains("#b83a24"));
        assert!(html.contains("#4f4a3e"));

        // Accessibility: lang, role="presentation" on every table, zero <img> without alt, no float
        assert!(html.contains("<html lang=\"tr\""));
        let table_count = html.matches("<table").count();
        let pres_count = html.matches("<table role=\"presentation\"").count();
        assert!(table_count > 5);
        assert_eq!(table_count, pres_count, "Every layout table must have role=\"presentation\"");

        // Every <img> (if present) must carry alt=
        for seg in html.split("<img").skip(1) {
            let end = seg.find('>').unwrap_or(seg.len());
            assert!(seg[..end].contains("alt="), "<img> missing alt attribute");
        }
        assert!(!html.contains("float:right"), "Outlook breaks on CSS float");
    }

    #[test]
    fn test_wcag_aa_contrast_ratios_light_and_dark() {
        // Light mode on paper (#f8f6f0) and panel (#f0ece1)
        for bg in [COLOR_PAPER_BG, COLOR_PANEL_BG] {
            assert!(
                contrast_ratio(COLOR_INK, bg) >= 4.5,
                "Light ink contrast failed on {}",
                bg
            );
            assert!(
                contrast_ratio(COLOR_MUTED, bg) >= 4.5,
                "Light muted contrast failed on {}: {:.2}",
                bg,
                contrast_ratio(COLOR_MUTED, bg)
            );
            assert!(
                contrast_ratio(COLOR_VERMILION, bg) >= 4.5,
                "Light vermilion contrast failed on {}: {:.2}",
                bg,
                contrast_ratio(COLOR_VERMILION, bg)
            );
        }

        // Dark mode on dark bg (#121210) and dark panel (#1a1916)
        for bg in [COLOR_DARK_BG, COLOR_DARK_PANEL] {
            assert!(contrast_ratio(COLOR_DARK_INK, bg) >= 4.5);
            assert!(contrast_ratio(COLOR_DARK_MUTED, bg) >= 4.5);
            assert!(contrast_ratio(COLOR_DARK_VERMILION, bg) >= 4.5);
        }
    }

    #[test]
    fn test_xss_and_protocol_injection_neutralized() {
        let mut item = make_item(
            1,
            Area::Cs,
            true,
            "<script>alert(1)</script> \" onclick=\"evil()",
            "<img src=x onerror=alert(1)>",
        );
        item.id = "id\"><script>x</script>".to_string();
        item.url = "javascript:alert(1)".to_string();
        item.links.pdf_url = Some("data:text/html,<script>alert(1)</script>".to_string());
        item.links.code_url = Some("vbscript:msgbox(1)".to_string());

        let issue = DailyIssue {
            issue_number: 7,
            date: "2026-11-28".to_string(),
            edition_type: EditionType::Daily,
            generated_at: "2026-11-28T05:00:00Z".to_string(),
            stats: IssueStats {
                qualified_items: 1,
                ..Default::default()
            },
            items: vec![item],
        };
        let refs: Vec<&NewsItem> = issue.items.iter().collect();

        let html = render_digest_email_html_with_lang(
            &issue,
            &refs,
            &api_links(),
            "javascript:alert(2)",
            "en",
        );

        assert!(!html.contains("<script"));
        assert!(!html.contains("<img"));
        assert!(!html.contains("javascript:"));
        assert!(!html.contains("data:text/html"));
        assert!(!html.contains("vbscript:"));
        assert!(html.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
        assert!(html.contains("&lt;img src=x onerror=alert(1)&gt;"));
        assert!(html.contains(DEFAULT_SITE_BASE));
    }

    #[test]
    fn test_plain_text_and_bundle_rendering() {
        let issue = make_90_item_issue(1, 1);
        let refs: Vec<&NewsItem> = issue.items.iter().collect();
        let bundle = render_digest_email_bundle(
            &issue,
            &refs,
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "tr",
        );
        assert!(bundle.html.len() < MAX_EMAIL_HTML_BYTES);
        assert!(bundle.text.contains("AHBAR · SAYI #41 · 2026-11-28"));
        assert!(bundle.text.contains("GÜNÜN MANŞETLERİ"));
        assert!(bundle.text.contains("Sitede devamı (+"));
        assert!(bundle.text.contains("Tek Tıkla Abonelikten Çık:"));
        assert!(bundle.text.contains("https://api.example.org/api/unsubscribe?email="));
    }

    #[test]
    fn test_smtp_message_multipart_alternative_and_list_unsubscribe_headers() {
        let unsub = "https://api.example.org/api/unsubscribe?email=a%40b.org&token=deadbeef";
        let msg = build_smtp_message(
            "Ahbar Bülten <digest@example.org>",
            "digest@example.org",
            "reader@example.org",
            "Ahbar Sayı #41",
            "Plain text body",
            "<html><body><p>HTML body</p></body></html>",
            &Unsubscribe::Api(unsub.to_string()),
        )
        .expect("SMTP message must build");

        let raw = String::from_utf8(msg.formatted()).expect("valid UTF-8 MIME");
        assert!(raw.contains("multipart/alternative"), "Missing multipart/alternative");
        assert!(raw.contains("text/plain"), "Missing text/plain part");
        assert!(raw.contains("text/html"), "Missing text/html part");
        assert!(
            raw.contains(&format!("List-Unsubscribe: <{}>", unsub)),
            "Missing List-Unsubscribe header:\n{}",
            raw
        );
        assert!(
            raw.contains("List-Unsubscribe-Post: List-Unsubscribe=One-Click"),
            "Missing List-Unsubscribe-Post header"
        );
    }

    #[test]
    fn test_brevo_and_resend_payloads_include_text_and_rfc8058_headers() {
        let unsub = API_UNSUB;
        let brevo = build_brevo_payload(
            "Ahbar",
            "digest@example.org",
            "reader@example.org",
            "Subject\r\nBcc: evil@attacker.com",
            "Plain body",
            "<p>HTML</p>",
            &Unsubscribe::Api(unsub.to_string()),
        );
        assert_eq!(brevo["textContent"], "Plain body");
        assert_eq!(brevo["htmlContent"], "<p>HTML</p>");
        assert_eq!(brevo["subject"], "SubjectBcc: evil@attacker.com");
        assert_eq!(
            brevo["headers"]["List-Unsubscribe"],
            format!("<{}>", unsub)
        );
        assert_eq!(
            brevo["headers"]["List-Unsubscribe-Post"],
            "List-Unsubscribe=One-Click"
        );

        let resend = build_resend_payload(
            "Ahbar <digest@example.org>",
            "reader@example.org",
            "Subject",
            "Plain body",
            "<p>HTML</p>",
            &Unsubscribe::Api(unsub.to_string()),
        );
        assert_eq!(resend["text"], "Plain body");
        assert_eq!(resend["html"], "<p>HTML</p>");
        assert_eq!(
            resend["headers"]["List-Unsubscribe"],
            format!("<{}>", unsub)
        );
        assert_eq!(
            resend["headers"]["List-Unsubscribe-Post"],
            "List-Unsubscribe=One-Click"
        );
    }

    /// Without the API the mails promised one-click unsubscription and linked to a page that could
    /// only pretend to do it.
    #[test]
    fn without_an_api_the_way_out_is_a_mail_to_the_sender() {
        let unsub = |lang| Unsubscribe::new(None, Some("sender+list@example.org"), "r@example.org", "s", lang);
        let address = "mailto:sender%2Blist@example.org?subject=Unsubscribe%20from%20Ahbar";
        assert_eq!(unsub("en"), Unsubscribe::Mail(address.to_string()));
        assert_eq!(unsub("en").headers(), [("List-Unsubscribe", format!("<{address}>"))]);
        for payload in [
            build_brevo_payload("A", "s@example.org", "r@example.org", "S", "t", "h", &unsub("en")),
            build_resend_payload("s@example.org", "r@example.org", "S", "t", "h", &unsub("en")),
        ] {
            assert!(payload["headers"].get("List-Unsubscribe-Post").is_none());
            assert_eq!(payload["headers"]["List-Unsubscribe"], format!("<{address}>"));
        }

        let issue = make_90_item_issue(1, 1);
        let refs: Vec<&NewsItem> = issue.items.iter().collect();
        for (lang, label) in [("tr", "Abonelikten çık (e-posta gönder)"), ("en", "Unsubscribe (sends an e-mail)")] {
            let links = MailLinks::new(DEFAULT_SITE_BASE, "r@example.org", "s", unsub(lang));
            let mail = render_digest_email_bundle(&issue, &refs, &links, DEFAULT_SITE_BASE, lang);
            for body in [&mail.html, &mail.text] {
                assert!(body.contains("mailto:sender%2Blist@example.org?subject="), "{lang}");
                assert!(body.contains(label), "{lang}");
                assert!(!body.contains("One-Click") && !body.contains("Tek Tıkla"));
                assert!(!body.contains("unsub=1"));
            }
        }
    }

    #[test]
    fn links_in_a_mail_still_work_when_the_next_issue_is_out() {
        let issue = make_90_item_issue(1, 1);
        let refs: Vec<&NewsItem> = issue.items.iter().collect();
        for lang in ["tr", "en"] {
            let mail = render_digest_email_bundle(&issue, &refs, &api_links(), DEFAULT_SITE_BASE, lang);
            let item = format!("/?issue=2026-11-28&item=2026-11-28-01-item-cs&lang={lang}");
            assert!(mail.text.contains(&item), "{lang}");
            assert!(mail.html.contains(&item.replace('&', "&amp;")), "{lang}");
            for body in [&mail.html, &mail.text] {
                assert!(!body.contains("?item=") && !body.contains("/?lang="), "{lang}");
                assert!(!body.contains("/?all=1") && !body.contains("lang=tr#area-"), "{lang}");
                assert!(!body.contains("/#area-") && !body.contains("lang=en#area-"), "{lang}");
            }
        }
        // "More on site" opens the area in that issue; the front page has no such section.
        let mut more = issue.clone();
        for item in &mut more.items {
            item.area = Area::Cs;
        }
        let refs: Vec<&NewsItem> = more.items.iter().collect();
        let mail = render_digest_email_bundle(&more, &refs, &api_links(), DEFAULT_SITE_BASE, "en");
        assert!(mail.text.contains("/?issue=2026-11-28&area=cs&lang=en"), "{}", mail.text);
        assert!(mail.html.contains("/?issue=2026-11-28&amp;area=cs&amp;lang=en"));
        let telegram = build_telegram_digest_text(&issue, DEFAULT_SITE_BASE);
        assert!(telegram.contains("/?issue=2026-11-28&amp;item=2026-11-28-01-item-cs&amp;lang=tr"));
    }

    #[test]
    fn unsubscribe_way_is_never_guessed() {
        let mailbox = |vars: &[(&str, &str)]| {
            sender_mailbox_with(|k| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()))
        };
        assert_eq!(mailbox(&[]), None, "default senders are nobody's mailbox");
        assert_eq!(mailbox(&[("SMTP_USER", "me@example.org")]).as_deref(), Some("me@example.org"));
        assert_eq!(
            mailbox(&[("AHBAR_FROM_EMAIL", "Ahbar <a@example.org>"), ("SMTP_USER", "me@example.org")])
                .as_deref(),
            Some("a@example.org")
        );
        assert_eq!(mailbox(&[("SMTP_USER", "apikey")]), None);

        let none = Unsubscribe::new(Some("ftp://x"), None, "r@example.org", "s", "tr");
        assert_eq!(none, Unsubscribe::Unavailable);
        assert!(none.headers().is_empty() && none.link(true).is_none());
        // One-click needs HTTPS; a plain-HTTP API still gets the ordinary header.
        let http = Unsubscribe::new(Some("http://api.example.org"), None, "r@example.org", "s", "tr");
        assert_eq!(http.headers().len(), 1);
        assert!(Unsubscribe::Mail("mailto:a@b.org\r\nX: 1".into()).headers().is_empty());
    }

    #[test]
    fn test_header_injection_and_invalid_recipient_rejected() {
        assert!(validate_recipient_email("a@b.com\r\nBcc: evil@x.com").is_err());
        assert!(validate_recipient_email("a@b.com\n").is_err());
        assert!(validate_recipient_email("not-an-email").is_err());
        assert!(validate_recipient_email("a@@b.com").is_err());
        assert!(validate_recipient_email(".a@b.com").is_err());
        assert!(validate_recipient_email("a@localhost").is_err());
        assert!(validate_recipient_email("reader@example.org").is_ok());

        // Malicious unsubscribe URL with CRLF or non-http scheme must be stripped
        assert!(validate_unsubscribe_url("https://example.org/u\r\nX-Evil: 1").is_none());
        assert!(validate_unsubscribe_url("javascript:alert(1)").is_none());
        assert!(validate_unsubscribe_url("https://example.org/u?a=1&b=2").is_some());

        // SMTP builder must reject control chars in recipient
        assert!(build_smtp_message(
            "digest@example.org",
            "digest@example.org",
            "victim@example.org\r\nBcc: attacker@evil.com",
            "Hi",
            "Plain",
            "<p>Hi</p>",
            &Unsubscribe::Unavailable
        )
        .is_err());
    }

    #[test]
    fn test_extract_unsubscribe_url_and_html_to_plain_text() {
        let issue = make_90_item_issue(1, 1);
        let refs: Vec<&NewsItem> = issue.items.iter().collect();
        let html = render_digest_email_html_with_lang(
            &issue,
            &refs,
            &api_links(),
            "https://latifkedi.github.io/ahbar",
            "tr",
        );

        let extracted = extract_unsubscribe_url(&html).expect("must extract unsubscribe URL");
        assert!(extracted.starts_with("https://api.example.org/api/unsubscribe?email="));
        assert!(extracted.contains("&token="));
        assert!(!extracted.contains("&amp;"));

        let plain = html_to_plain_text(&html);
        assert!(plain.contains("Ahbar"));
        assert!(plain.contains("GÜNÜN MANŞETLERİ"));
        assert!(!plain.contains("prefers-color-scheme"));
        assert!(!plain.contains("<table"));
    }

    /// On 24 December 63 of 90 records were English in the Turkish mail, with nothing to say so.
    #[test]
    fn a_turkish_mail_marks_the_records_it_has_to_print_in_english() {
        let mut issue = make_90_item_issue(0, 0);
        issue.items.truncate(2);
        let (english, half) = (&mut issue.items[0].clone(), &mut issue.items[1].clone());
        english.headline = "English only".into();
        english.headline_tr = None;
        english.summary_tr = None;
        english.summary_simple_tr = None;
        // A headline without a summary is no translation: the whole record stays English.
        half.headline = "Second in English".into();
        half.headline_tr = Some("Yarım çeviri".into());
        half.summary_simple = Some("English words.".into());
        half.summary_tr = None;
        issue.items = vec![english.clone(), half.clone()];
        let render = |issue: &DailyIssue, lang: &str| {
            let refs: Vec<&NewsItem> = issue.items.iter().collect();
            render_digest_email_bundle(issue, &refs, &api_links(), DEFAULT_SITE_BASE, lang)
        };

        let mail = render(&issue, "tr");
        let telegram = build_telegram_digest_text(&issue, DEFAULT_SITE_BASE);
        assert!(mail.text.contains("Kaynak 1 (İngilizce)] English only"), "{}", mail.text);
        assert!(mail.text.contains("Second in English") && !mail.text.contains("Yarım çeviri"));
        assert!(mail.html.contains(">(İngilizce)</span>") && mail.html.contains("<h3 lang=\"en\""));
        assert!(telegram.contains("Kaynak ↗</a> (İngilizce)\n"), "{telegram}");
        let english_mail = render(&issue, "en");
        assert!(!english_mail.html.contains("İngilizce") && !english_mail.text.contains("İngilizce"));

        let translated = make_90_item_issue(0, 0);
        let mail = render(&translated, "tr");
        assert!(!mail.html.contains(ENGLISH_NOTE) && !mail.text.contains(ENGLISH_NOTE));
        assert!(!build_telegram_digest_text(&translated, DEFAULT_SITE_BASE).contains(ENGLISH_NOTE));
    }

    /// Records of the same rank only: a top pick in English still beats a lesser one in Turkish.
    #[test]
    fn a_turkish_mail_leads_with_records_that_have_turkish_text() {
        let mut issue = make_90_item_issue(0, 0);
        issue.items.truncate(4); // three top picks and one that is not
        issue.items[0].metrics.final_score = 50.0;
        issue.items[0].headline_tr = None;
        issue.items[1].headline_tr = None;
        let refs: Vec<&NewsItem> = issue.items.iter().collect();
        let lead = |is_tr| select_lead_headlines(&refs, 1, is_tr)[0].id.as_str();
        assert_eq!(lead(true), issue.items[2].id);
        assert_eq!(lead(false), issue.items[0].id);
        let area = |is_tr| -> Vec<&str> {
            select_area_items(&refs, Area::Cs, &HashSet::new(), 4, is_tr).iter().map(|i| i.id.as_str()).collect()
        };
        assert_eq!(area(true)[0], issue.items[2].id);
        assert_eq!(area(true)[3], issue.items[3].id);
        assert_eq!(area(false)[0], issue.items[0].id);
        let telegram = build_telegram_digest_text(&issue, DEFAULT_SITE_BASE);
        assert!(telegram.contains(&issue.items[2].id) && !telegram.contains(&issue.items[0].id));
    }

    /// Telegram knows four named entities; readers saw "Google&apos;ın" in the digest.
    #[test]
    fn apostrophes_are_written_so_that_telegram_and_outlook_can_read_them() {
        let mut issue = make_90_item_issue(1, 1);
        issue.items.truncate(1);
        issue.items[0].headline_tr = Some("Google'ın yeni modeli".into());
        issue.items[0].summary_simple_tr = Some("Türkiye'de de <açık> & \"ücretsiz\", &apos; değil".into());
        let refs: Vec<&NewsItem> = issue.items.iter().collect();
        let mail = render_digest_email_bundle(&issue, &refs, &api_links(), DEFAULT_SITE_BASE, "tr");
        for body in [&mail.html, &build_telegram_digest_text(&issue, DEFAULT_SITE_BASE)] {
            assert!(body.contains("Google&#39;ın yeni modeli"));
            assert!(body.contains("Türkiye&#39;de de &lt;açık&gt; &amp; &quot;ücretsiz&quot;, &amp;apos; değil"));
            assert!(!body.contains("&apos;"));
        }
        assert!(mail.text.contains("Google'ın yeni modeli"));
        assert!(html_to_plain_text(&mail.html).contains("Google'ın yeni modeli"));
    }

    #[test]
    fn test_telegram_truncation_never_splits_html_tags() {
        let issue = make_90_item_issue(4, 8);
        let msg = build_telegram_digest_text(&issue, "https://latifkedi.github.io/ahbar");
        assert!(msg.chars().count() <= 4096);
        assert_eq!(msg.matches("<a ").count(), msg.matches("</a>").count());
        assert_eq!(msg.matches("<b>").count(), msg.matches("</b>").count());
    }

    #[test]
    fn test_select_items_frequency_and_filters() {
        let mut issue = make_90_item_issue(1, 1);
        issue.edition_type = EditionType::Weekend;
        let prefs = SubscriptionPreferences {
            email: "reader@example.org".to_string(),
            mode: DigestMode::Standard,
            density: DigestDensity::Compact,
            frequency: DigestFrequency::WeekdaysOnly,
            content_filter: ContentFilter::All,
            areas: Area::ALL.to_vec(),
            tags: Vec::new(),
            lang: "tr".to_string(),
            verified: true,
        };
        assert!(select_items_for_subscriber(&issue, &prefs).is_empty());

        let mut code_prefs = prefs.clone();
        code_prefs.frequency = DigestFrequency::Daily;
        code_prefs.content_filter = ContentFilter::CodeOnly;
        let code_items = select_items_for_subscriber(&issue, &code_prefs);
        assert!(!code_items.is_empty());
        assert!(code_items.iter().all(|i| i.links.code_url.is_some()));
    }

    #[test]
    fn test_real_latest_json_renders_under_90kb_for_both_languages() {
        let root = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..");
        let latest_path = root.join("data").join("latest.json");
        if !latest_path.exists() {
            return;
        }
        let raw = std::fs::read_to_string(&latest_path).expect("read latest.json");
        let issue: DailyIssue = serde_json::from_str(&raw).expect("parse latest.json");
        let all_refs: Vec<&NewsItem> = issue.items.iter().collect();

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
        let selected_30 = select_items_for_subscriber(&issue, &default_prefs);

        for lang in ["tr", "en"] {
            let html_all = render_digest_email_html_with_lang(
                &issue,
                &all_refs,
                &api_links(),
                "https://latifkedi.github.io/ahbar",
                lang,
            );
            assert!(
                html_all.len() < MAX_EMAIL_HTML_BYTES,
                "Real latest.json (lang={}, {} items) exceeded 90 KB: {} bytes",
                lang,
                issue.items.len(),
                html_all.len()
            );

            let html_30 = render_digest_email_html_with_lang(
                &issue,
                &selected_30,
                &api_links(),
                "https://latifkedi.github.io/ahbar",
                lang,
            );
            assert!(html_30.len() < MAX_EMAIL_HTML_BYTES);

            // Verify committed sample preview files also obey all invariants
            let sample_path = root.join("data").join(format!("sample-email-{}.html", lang));
            if sample_path.exists() {
                let sample = std::fs::read_to_string(&sample_path).expect("read sample email");
                assert!(
                    sample.len() < MAX_EMAIL_HTML_BYTES,
                    "sample-email-{}.html exceeded 90 KB: {} bytes",
                    lang,
                    sample.len()
                );
                assert!(sample.contains(&format!("<html lang=\"{}\"", lang)));
                assert!(sample.contains("color-scheme"));
                assert!(sample.contains("<!--[if mso]>"));
                assert!(sample.contains("#f8f6f0"));
                assert!(sample.contains("#181714"));
                assert!(sample.contains("#b83a24"));
            }
        }
    }

    #[test]
    fn test_blank_sender_and_smtp_host_env_fall_back_to_defaults() {
        let empty_lookup = |k: &str| match k {
            "AHBAR_FROM_EMAIL" | "AHBAR_FROM_ADDRESS" | "SMTP_HOST" => {
                let raw = "   ";
                let trimmed = raw.trim();
                (!trimmed.is_empty()).then(|| trimmed.to_string())
            }
            _ => None,
        };

        assert_eq!(
            resolve_resend_from_with(empty_lookup),
            "Ahbar Digest <onboarding@resend.dev>"
        );
        assert_eq!(resolve_brevo_from_with(empty_lookup), "digest@ahbar.dev");
        assert_eq!(
            resolve_smtp_from_with("sender@example.org", empty_lookup),
            "Ahbar Bülten <sender@example.org>"
        );
        assert_eq!(
            resolve_smtp_host_with("sender@gmail.com", empty_lookup),
            "smtp.gmail.com"
        );
        assert_eq!(
            resolve_smtp_host_with("sender@example.org", empty_lookup),
            "localhost"
        );

        // When AHBAR_FROM_EMAIL is blank but AHBAR_FROM_ADDRESS is set, fallback works
        let addr_only = |k: &str| match k {
            "AHBAR_FROM_EMAIL" => None,
            "AHBAR_FROM_ADDRESS" => Some("Ahbar <news@example.org>".to_string()),
            _ => None,
        };
        assert_eq!(
            resolve_resend_from_with(addr_only),
            "Ahbar <news@example.org>"
        );
        assert_eq!(
            resolve_brevo_from_with(addr_only),
            "Ahbar <news@example.org>"
        );
        assert_eq!(
            resolve_smtp_from_with("sender@example.org", addr_only),
            "Ahbar <news@example.org>"
        );
    }

    /// With EMAIL_PROVIDER=brevo and no Brevo key mails went out through Resend; with
    /// EMAIL_PROVIDER=resend and SMTP set up as well they did not go out at all.
    #[test]
    fn a_chosen_mail_provider_is_used_or_reported_but_never_replaced() {
        use MailProvider::{Brevo, Resend, Smtp};
        let provider = |vars: &[(&str, &str)]| {
            mail_provider(&|k: &str| vars.iter().find(|(n, _)| *n == k).map(|(_, v)| v.to_string()))
        };
        let smtp = [("SMTP_USER", "u"), ("SMTP_PASS", "p")];
        let all = [smtp[0], smtp[1], ("BREVO_API_KEY", "b"), ("RESEND_API_KEY", "r")];
        assert_eq!(provider(&[]), Ok(None));
        assert_eq!(provider(&[smtp[0]]), Ok(None), "half a login is none");
        assert_eq!(provider(&all), Ok(Some(Smtp)));
        assert_eq!(provider(&all[2..]), Ok(Some(Brevo)));
        assert_eq!(provider(&all[3..]), Ok(Some(Resend)));
        for (name, want) in [("smtp", Smtp), ("Gmail", Smtp), ("brevo", Brevo), (" resend ", Resend)] {
            let mut vars = vec![("EMAIL_PROVIDER", name)];
            vars.extend(all);
            assert_eq!(provider(&vars), Ok(Some(want)), "{name}");
        }
        assert!(provider(&[("EMAIL_PROVIDER", "brevo"), ("RESEND_API_KEY", "r")]).is_err());
        assert!(provider(&[("EMAIL_PROVIDER", "sendgrid"), ("RESEND_API_KEY", "r")]).is_err());
    }
}
