//! End-to-end run of the real binary with `--offline`: no network, no secrets, a throwaway root.

use std::fs;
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
