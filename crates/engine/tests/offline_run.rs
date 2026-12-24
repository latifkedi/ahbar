//! End-to-end run of the real binary with `--offline`: no network, no secrets, a throwaway root.

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const DATE: &str = "2026-12-22";

struct Root(PathBuf);

impl Root {
    fn new(tag: &str) -> Self {
        let dir = std::env::temp_dir().join(format!("ahbar-e2e-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("data")).unwrap();
        // The static shell the engine writes into, as it is in the repository.
        let repo = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for name in ["index.html", "sw.js", "app.js", "style.css", "boot.js", "manifest.json"] {
            if repo.join(name).exists() {
                fs::copy(repo.join(name), dir.join(name)).unwrap();
            }
        }
        Root(dir)
    }

    fn engine(&self, extra: &[&str], envs: &[(&str, &str)]) -> Output {
        let mut cmd = Command::new(env!("CARGO_BIN_EXE_ahbar-engine"));
        cmd.env_clear();
        for keep in ["PATH", "SystemRoot", "TEMP", "TMP", "TMPDIR", "HOME"] {
            if let Some(v) = std::env::var_os(keep) {
                cmd.env(keep, v);
            }
        }
        cmd.args(["--date", DATE, "--root"])
            .arg(&self.0)
            .args(extra)
            .envs(envs.iter().copied());
        cmd.output().expect("run engine")
    }

    fn run(&self, extra: &[&str], envs: &[(&str, &str)]) -> Output {
        self.engine(&[&["--offline"], extra].concat(), envs)
    }

    fn json(&self, rel: &str) -> serde_json::Value {
        let text = fs::read_to_string(self.0.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
        serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel}: {e}"))
    }
}

impl Drop for Root {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn stdout(out: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    )
}

#[test]
fn offline_run_writes_a_complete_issue() {
    let root = Root::new("full");
    let out = root.run(&[], &[]);
    assert!(out.status.success(), "{}", stdout(&out));

    let issue = root.json(&format!("data/issues/{DATE}.json"));
    let items = issue["items"].as_array().unwrap();
    assert_eq!(items.len(), 30);
    // Contract with the page: counts in stats, no ratings nobody gave, a language on every record.
    assert_eq!(issue["stats"]["llm_count"], 0);
    assert_eq!(issue["stats"]["tr_count"], 30);
    assert!(items.iter().all(|i| i["metrics"].get("llm_novelty").is_none()));
    for (file, lang) in [("data/latest.tr.json", "tr"), ("data/latest.en.lite.json", "en")] {
        let edition = root.json(file);
        assert!(edition["items"].as_array().unwrap().iter().all(|i| i["content_lang"] == lang));
    }
    assert_eq!(root.json("data/latest.tr.json")["date"], DATE);
    assert_eq!(root.json("data/latest.en.json")["date"], DATE);
    assert_eq!(root.json("data/archive.json")[0]["date"], DATE);
    assert!(fs::read_to_string(root.0.join("feed.xml")).unwrap().contains("<feed"));
    // A podcast feed without any audio in it was published until December 2026.
    assert!(!root.0.join("feed/podcast.xml").exists());
    // The real shell still has the places the engine writes the day into.
    let index = fs::read_to_string(root.0.join("index.html")).unwrap();
    assert!(index.contains("<!-- AHBAR:DATE --><b>22 Aralık 2026</b> · Salı<!-- /AHBAR:DATE -->"));
    assert!(index.contains("<!-- AHBAR:ISSUE --><b>Sayı 1</b> · Günlük baskı<!-- /AHBAR:ISSUE -->"));
    assert!(!stdout(&out).contains("işareti yok"), "{}", stdout(&out));
}

#[test]
fn damaged_archive_stops_the_run_and_stays_as_it_is() {
    let root = Root::new("archive");
    let archive = root.0.join("data/archive.json");
    fs::write(&archive, "[{\"issue_number\": 63,").unwrap();
    let out = root.run(&[], &[]);
    assert!(!out.status.success());
    assert!(stdout(&out).contains("::error::data/archive.json bozuk"), "{}", stdout(&out));
    assert_eq!(fs::read_to_string(&archive).unwrap(), "[{\"issue_number\": 63,");
    assert!(!root.0.join("data/latest.json").exists(), "nothing else is written either");
}

/// The delivery run of the workflow, here without any address or key: nothing to send, but the
/// pass is recorded, nothing is rebuilt, and a damaged ledger stops everything.
#[test]
fn delivery_run_builds_nothing_and_needs_a_readable_ledger() {
    let root = Root::new("deliver");
    let deliver = ["--deliver-only", "--send-emails", "--send-telegram", "--force-regenerate"];
    let out = root.engine(&deliver, &[]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert!(!root.0.join("data/latest.json").exists(), "no issue, nothing built");
    assert!(!root.0.join("data/dispatch-log.json").exists());

    assert!(root.run(&[], &[]).status.success());
    let issue_file = root.0.join(format!("data/issues/{DATE}.json"));
    let before = fs::read_to_string(&issue_file).unwrap();
    let out = root.engine(&deliver, &[]);
    assert!(out.status.success(), "{}", stdout(&out));
    assert_eq!(fs::read_to_string(&issue_file).unwrap(), before);
    assert_eq!(root.json("data/dispatch-log.json")[DATE][0], format!("done:{DATE}"));

    fs::write(root.0.join("data/dispatch-log.json"), "{").unwrap();
    let out = root.engine(&deliver, &[]);
    assert!(!out.status.success());
    assert!(stdout(&out).contains("::error::Gönderim defteri bozuk"), "{}", stdout(&out));
    assert_eq!(fs::read_to_string(root.0.join("data/dispatch-log.json")).unwrap(), "{");
}

/// A run that could not mail at all used to end green, with the day marked as delivered.
#[test]
fn delivery_that_is_not_possible_fails_the_run_and_leaves_the_day_open() {
    let root = Root::new("blocked");
    assert!(root.run(&[], &[]).status.success());
    let deliver = ["--deliver-only", "--send-emails", "--send-telegram"];
    let cases: [(&[(&str, &str)], &str); 4] = [
        (&[("CI", "true"), ("RESEND_API_KEY", "re_test")], "AHBAR_HMAC_SECRET tanımsız"),
        (&[("EMAIL_PROVIDER", "brevo"), ("RESEND_API_KEY", "re_test")], "EMAIL_PROVIDER Brevo seçiyor"),
        (&[("AHBAR_TO_EMAIL", "reader@example.org")], "Alıcı tanımlı ama"),
        (&[("RESEND_API_KEY", "re_test")], "Hiç alıcı yok"),
    ];
    for (vars, why) in cases {
        let out = root.engine(&deliver, vars);
        assert!(!out.status.success(), "{}", stdout(&out));
        assert!(stdout(&out).contains(&format!("::error::{why}")), "{}", stdout(&out));
    }
    assert_eq!(root.json("data/dispatch-log.json")[DATE], serde_json::json!(["try:4"]));

    // A manual run without the mails says nothing about them.
    assert!(root.engine(&["--deliver-only", "--send-telegram"], &[]).status.success());
    assert_eq!(root.json("data/dispatch-log.json")[DATE], serde_json::json!(["try:4"]));
}

/// Sample records are invented, so an offline run must not deliver them even when asked to.
#[test]
fn offline_run_never_delivers() {
    let root = Root::new("nodeliver");
    let out = root.run(
        &["--send-emails", "--send-telegram"],
        &[
            ("AHBAR_TO_EMAIL", "reader@example.org"),
            ("AHBAR_HMAC_SECRET", "test-secret"),
            ("TELEGRAM_BOT_TOKEN", "1:test"),
            ("TELEGRAM_CHAT_ID", "1"),
        ],
    );
    let log = stdout(&out);
    assert!(out.status.success(), "{log}");
    assert!(log.contains("delivery are disabled"), "{log}");
    assert!(!log.contains("Starting automated daily dispatch"), "{log}");
    assert!(!root.0.join("data/dispatch-log.json").exists());
}

/// The invented samples must never land on top of a real publication.
#[test]
fn offline_run_refuses_a_root_with_live_data() {
    let root = Root::new("live");
    let health = r#"[{"id":"a","name":"A","area":"cs","url":"https://a.example","status":"ok","items_fetched":1,"latency_ms":1,"last_checked":"2026-12-22T05:00:00Z"}]"#;
    fs::write(root.0.join("data/health.json"), health).unwrap();
    let out = root.run(&[], &[]);
    assert!(!out.status.success(), "{}", stdout(&out));
    assert!(!root.0.join(format!("data/issues/{DATE}.json")).exists());
    assert_eq!(fs::read_to_string(root.0.join("data/health.json")).unwrap(), health);
}

/// Answers one request after another with the given status line and body; then the port is closed.
fn model_server(answers: Vec<(&'static str, String)>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for (status, body) in answers {
            let (stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(stream);
            let (mut line, mut length) = (String::new(), 0);
            while reader.read_line(&mut line).unwrap() > 2 {
                if let Some(n) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                    length = n.trim().parse().unwrap();
                }
                line.clear();
            }
            reader.read_exact(&mut vec![0; length]).unwrap();
            let head = format!("HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
            reader.get_mut().write_all((head + &body).as_bytes()).unwrap();
        }
    });
    url
}

/// 24.12.2026: the quota ran out in the morning and 63 of 90 records stayed without a summary all
/// day, although the quota was back at 11:00.
#[test]
fn completion_pass_fills_the_published_issue_and_changes_nothing_else() {
    let root = Root::new("complete");
    let out = root.engine(&["--complete-summaries"], &[]);
    assert!(!out.status.success(), "there is no issue to complete");
    assert!(root.run(&[], &[]).status.success());
    let issue_file = format!("data/issues/{DATE}.json");
    let (before, health) = (root.json(&issue_file), root.json("data/health.json"));

    // Nine records are answered, then the quota is used up again.
    let records: Vec<_> = (1..=9)
        .map(|i| {
            serde_json::json!({
                "id": format!("r{i}"),
                "headline": "A headline of the model",
                "summary": "What the model says about it.",
                "headline_tr": "Modelin başlığı",
                "summary_tr": "Bu kayıt için modelin yazdığı kısa bir özet."
            })
        })
        .collect();
    let content = serde_json::json!({ "items": records }).to_string();
    let answer = serde_json::json!({ "choices": [{ "message": { "content": content } }] });
    let url = model_server(vec![("200 OK", answer.to_string()), ("429 Too Many Requests", "{}".to_string())]);
    let output = root.0.join("github-output");
    fs::write(&output, "").unwrap(); // Actions makes the file, the engine only appends to it.
    let envs = [
        ("FREELLMAPI_URL", url.as_str()),
        ("AHBAR_LLM_MIN_INTERVAL_MS", "0"),
        ("GITHUB_OUTPUT", output.to_str().unwrap()),
        ("AHBAR_TO_EMAIL", "reader@example.org"),
        ("RESEND_API_KEY", "re_test"),
    ];
    let out = root.engine(&["--complete-summaries"], &envs);
    let log = stdout(&out);
    assert!(out.status.success(), "{log}");
    assert!(log.contains("9 record(s) improved") && !log.contains("dispatch to"), "{log}");

    let after = root.json(&issue_file);
    assert_eq!(after, root.json("data/latest.json"));
    assert_eq!(after["stats"]["llm_count"], 9);
    assert_eq!(after["stats"]["tr_count"], 30);
    for key in ["issue_number", "date", "generated_at"] {
        assert_eq!(after[key], before[key], "{key}");
    }
    let list = |issue: &serde_json::Value, key: &str| -> Vec<serde_json::Value> {
        issue["items"].as_array().unwrap().iter().map(|i| i[key].clone()).collect()
    };
    for key in ["id", "is_top_pick", "url", "source_name"] {
        assert_eq!(list(&after, key), list(&before, key), "{key}");
    }
    let filled = list(&after, "summary_tr").iter().filter(|s| s.as_str().is_some_and(|s| s.contains("modelin yazdığı"))).count();
    assert_eq!(filled, 9);
    assert_eq!(root.json("data/health.json"), health);
    assert_eq!(root.json("data/archive.json").as_array().unwrap().len(), 1);
    assert_eq!(root.json("data/dispatch-log.json")[DATE], serde_json::json!([format!("fill:{DATE}")]));
    // Nine of thirty is still a poor issue, and now nobody else will mend it.
    assert!(fs::read_to_string(&output).unwrap().starts_with("degraded=Sayı düşük kaliteyle"));
}
