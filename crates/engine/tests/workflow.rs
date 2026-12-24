//! Tests that execute the shell steps of `.github/workflows/daily-issue.yml` against throwaway
//! git repositories, so the publish/deliver rules are checked by running them, not by reading them.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

fn workflow_source() -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(".github/workflows/daily-issue.yml");
    fs::read_to_string(path)
        .expect("read daily-issue.yml")
        .replace("\r\n", "\n")
}

/// Returns the dedented `run: |` script of the step called `name`.
fn step_script(workflow: &str, name: &str) -> String {
    let marker = format!("- name: {name}\n");
    let start = workflow
        .find(&marker)
        .unwrap_or_else(|| panic!("workflow step not found: {name}"));
    let step = &workflow[start + marker.len()..];
    let step = &step[..step.find("\n      - name: ").unwrap_or(step.len())];
    let body = step
        .split_once("run: |\n")
        .unwrap_or_else(|| panic!("step has no run block: {name}"))
        .1;
    let script: String = body
        .lines()
        .take_while(|l| l.trim().is_empty() || l.starts_with("          "))
        .map(|l| format!("{}\n", l.get(10..).unwrap_or("")))
        .collect();
    assert!(
        !script.contains("${{"),
        "step '{name}' must take expressions through env, not inline"
    );
    script
}

/// Git Bash on Windows (never WSL's `bash.exe`), plain `bash` elsewhere.
fn bash() -> PathBuf {
    if !cfg!(windows) {
        return PathBuf::from("bash");
    }
    let out = Command::new("git").arg("--exec-path").output().expect("git --exec-path");
    let exec = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());
    exec.ancestors()
        .map(|a| a.join("bin").join("bash.exe"))
        .find(|p| p.exists())
        .expect("Git Bash next to git")
}

/// Runs a script the way Actions does (`bash -e -o pipefail`).
fn run_script(script: &str, cwd: &Path, envs: &[(&str, &str)]) -> Output {
    let file = cwd.parent().expect("parent").join(format!(
        "step-{}.sh",
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0)
    ));
    fs::write(&file, script).unwrap();
    Command::new(bash())
        .args(["--noprofile", "--norc", "-eo", "pipefail"])
        .arg(&file)
        .current_dir(cwd)
        .envs(envs.iter().copied())
        .output()
        .expect("run bash step")
}

fn git(cwd: &Path, args: &[&str]) -> String {
    let out = Command::new("git").current_dir(cwd).args(args).output().expect("spawn git");
    assert!(
        out.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout).trim().to_string()
}

fn commit_file(repo: &Path, rel: &str, text: &str, msg: &str) {
    let path = repo.join(rel);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(path, text).unwrap();
    git(repo, &["add", "."]);
    git(repo, &["commit", "-m", msg]);
}

/// `origin.git` plus two clones of `main`: `first` and `second`.
struct Sandbox {
    base: PathBuf,
    first: PathBuf,
    second: PathBuf,
}

impl Sandbox {
    fn new(tag: &str) -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let base = std::env::temp_dir().join(format!("ahbar-wf-{tag}-{}-{nanos}", std::process::id()));
        fs::create_dir_all(&base).unwrap();
        let (first, second) = (base.join("first"), base.join("second"));
        git(&base, &["init", "-q", "--bare", "-b", "main", "origin.git"]);
        git(&base, &["clone", "-q", "origin.git", "first"]);
        git(&first, &["checkout", "-q", "-B", "main"]);
        Self::identity(&first);
        commit_file(&first, "data/dispatch-log.json", "{}\n", "init");
        git(&first, &["push", "-q", "-u", "origin", "main"]);
        git(&base, &["clone", "-q", "-b", "main", "origin.git", "second"]);
        Self::identity(&second);
        Sandbox { base, first, second }
    }

    fn identity(repo: &Path) {
        git(repo, &["config", "user.name", "test"]);
        git(repo, &["config", "user.email", "test@example.org"]);
        git(repo, &["config", "core.autocrlf", "false"]);
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.base);
    }
}

/// 15.12.2026: a run that waited in the queue kept the tree of its trigger time, did not see the
/// issue and ledger pushed meanwhile, and published and mailed the same issue again.
#[test]
fn queued_run_moves_to_the_branch_tip_before_the_gate_decides() {
    let wf = workflow_source();
    assert!(wf.contains("ref: ${{ github.ref_name }}"), "checkout must name the branch");
    let sync = wf.find("- name: Sync to the current branch tip").expect("sync step");
    let gate = wf.find("id: gate").expect("gate step");
    assert!(sync < gate, "the sync must run before the gate");

    let sb = Sandbox::new("sync");
    commit_file(&sb.first, "data/issues/2026-12-15.json", "{}\n", "publish");
    git(&sb.first, &["push", "-q", "origin", "main"]);
    assert!(!sb.second.join("data/issues/2026-12-15.json").exists(), "queued run starts stale");

    let script = step_script(&wf, "Sync to the current branch tip");
    let out = run_script(&script, &sb.second, &[("BRANCH", "main")]);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    assert!(sb.second.join("data/issues/2026-12-15.json").exists());
    assert_eq!(git(&sb.second, &["rev-parse", "HEAD"]), git(&sb.first, &["rev-parse", "HEAD"]));
}

/// GitHub Models was shut down on 30.07.2026; the job must not keep asking for its permission.
#[test]
fn workflow_grants_no_permission_nobody_uses() {
    let wf = workflow_source();
    assert!(!wf.contains("GITHUB_MODELS"));
    assert!(!wf.contains("models: read"));
    assert!(wf.contains("permissions:\n  contents: write\n"));
}

/// Publishing from a tree of unknown age is worse than not publishing: the step must fail.
#[test]
fn sync_step_fails_closed_when_the_tip_cannot_be_fetched() {
    let sb = Sandbox::new("sync-fail");
    git(&sb.second, &["remote", "set-url", "origin", "missing.git"]);
    let script = step_script(&workflow_source(), "Sync to the current branch tip")
        .replace("sleep $((ATTEMPT * 5))", ":");
    let out = run_script(&script, &sb.second, &[("BRANCH", "main")]);
    assert!(!out.status.success());
}

/// Runs the gate as a scheduled run at `hour` o'clock TSİ of 2026-12-22; true when it skips.
fn gate_skips(repo: &Path, event: &str, hour: &str) -> bool {
    gate(repo, event, hour).contains("skip=true\n")
}

/// What the gate hands to the other steps.
fn gate(repo: &Path, event: &str, hour: &str) -> String {
    let script = step_script(&workflow_source(), "Decide whether this run has work to do");
    let clock = "date() { echo \"2026-12-22 $FAKE_HOUR\"; }\n";
    let output = repo.parent().unwrap().join("gate-output");
    let _ = fs::remove_file(&output);
    let out = run_script(
        &format!("{clock}{script}"),
        repo,
        &[
            ("EVENT_NAME", event),
            ("FAKE_HOUR", hour),
            ("GITHUB_OUTPUT", &output.to_string_lossy().replace('\\', "/")),
        ],
    );
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let text = fs::read_to_string(output).unwrap();
    assert!(text.contains("date=2026-12-22\n"), "{text}");
    text
}

#[test]
fn gate_keeps_working_until_the_issue_is_built_and_delivered() {
    let sb = Sandbox::new("gate");
    let repo = &sb.first;
    assert!(gate_skips(repo, "schedule", "04"), "too early to build");
    assert!(!gate_skips(repo, "schedule", "05"));
    assert!(!gate_skips(repo, "schedule", "16"), "a late first run still builds");

    commit_file(repo, "data/issues/2026-12-22.json", "{}\n", "issue");
    assert!(!gate_skips(repo, "schedule", "11"), "until noon delivery is resumed");
    assert!(!gate_skips(repo, "schedule", "16"), "published but never delivered");

    let ledger = |repo: &Path, today: &str| {
        let text = format!("{{\n  \"2026-12-21\": [\n    \"done:2026-12-21\"\n  ],\n  \"2026-12-22\": [\n    \"{today}\"\n  ]\n}}");
        commit_file(repo, "data/dispatch-log.json", &text, "ledger");
    };
    ledger(repo, "try:1");
    assert!(!gate_skips(repo, "schedule", "16"), "a delivery that is not complete is repeated");
    ledger(repo, "done:2026-12-22");
    assert!(!gate_skips(repo, "schedule", "11"));
    assert!(gate_skips(repo, "schedule", "12"));
    assert!(!gate_skips(repo, "workflow_dispatch", "16"), "a manual run always works");
}

/// 24.12.2026: the runs after 11:00, when the quota was back, left 63 of 90 records as they were.
#[test]
fn gate_asks_once_a_day_for_missing_summaries_after_the_quota_is_renewed() {
    let sb = Sandbox::new("gate-fill");
    let repo = &sb.first;
    let issue = |llm: usize, tr: usize| {
        // As the engine writes it: pretty-printed, stats before the records.
        let text = format!("{{\n  \"date\": \"2026-12-22\",\n  \"stats\": {{\n    \"qualified_items\": 90,\n    \"llm_count\": {llm},\n    \"tr_count\": {tr}\n  }},\n  \"items\": []\n}}");
        commit_file(repo, "data/issues/2026-12-22.json", &text, "issue");
    };
    let ledger = |entries: &str| {
        let text = format!("{{\n  \"2026-12-21\": [\n    \"fill:2026-12-21\"\n  ],\n  \"2026-12-22\": [\n    {entries}\n  ]\n}}");
        commit_file(repo, "data/dispatch-log.json", &text, "ledger");
    };
    let decision = |event: &str, hour: &str| {
        let text = gate(repo, event, hour);
        (text.contains("skip=true\n"), text.contains("fill=true\n"))
    };
    assert_eq!(decision("schedule", "11"), (false, false), "nothing published yet");

    ledger("\"done:2026-12-22\"");
    issue(27, 27);
    assert_eq!(decision("schedule", "10"), (false, false), "the quota is not back yet");
    assert_eq!(decision("schedule", "11"), (false, true));
    assert_eq!(decision("schedule", "16"), (false, true), "also when no run came at noon");
    assert_eq!(decision("workflow_dispatch", "16"), (false, true));
    ledger("\"done:2026-12-22\",\n    \"fill:2026-12-22\"");
    assert_eq!(decision("schedule", "16"), (true, false), "once a day");

    ledger("\"done:2026-12-22\"");
    issue(45, 45);
    assert_eq!(decision("schedule", "16"), (true, false), "half is enough");
    issue(90, 44);
    assert_eq!(decision("schedule", "16"), (false, true), "Turkish text counts as well");
}

/// Runs a publishing step, the push helper installed first, as the job does.
fn publish(repo: &Path, step: &str) -> Output {
    let wf = workflow_source();
    let temp = repo.parent().unwrap().to_string_lossy().replace('\\', "/");
    let envs = [
        ("RUNNER_TEMP", temp.as_str()),
        ("GITHUB_REF_NAME", "main"),
        ("ISSUE_DATE", "2026-12-22"),
    ];
    let helper = step_script(&wf, "Prepare the push helper").replace("sleep 2", ":");
    let out = run_script(&helper, repo, &envs);
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    // `cargo run ... -- <arguments>` starts the engine that was built for this test.
    let file = repo.parent().unwrap().join("commit-and-push.sh");
    let engine = env!("CARGO_BIN_EXE_ahbar-engine").replace('\\', "/");
    let cargo = format!("cargo() {{ while [ \"$1\" != -- ]; do shift; done; shift; \"{engine}\" \"$@\"; }}\n");
    fs::write(&file, cargo + &fs::read_to_string(&file).unwrap()).unwrap();
    run_script(&step_script(&wf, step), repo, &envs)
}

fn write_artifacts(repo: &Path, text: &str) {
    for rel in ["data/latest.json", "feed.xml", "feed/all.xml", "k/index.html", "index.html", "sw.js"] {
        let path = repo.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
    }
}

#[test]
fn issue_is_pushed_before_delivery_and_the_ledger_after_it_whatever_happens() {
    let wf = workflow_source();
    let at = |name: &str| wf.find(&format!("- name: {name}\n")).unwrap_or_else(|| panic!("{name}"));
    let order = [
        at("Build today's issue"),
        at("Complete missing summaries"),
        at("Commit & push daily issue artifacts"),
        at("Deliver the published issue"),
        at("Push the dispatch ledger"),
        at("Flag a low-quality issue"),
    ];
    assert!(order.windows(2).all(|w| w[0] < w[1]));
    let (build, deliver) = (&wf[order[0]..order[2]], &wf[order[3]..order[4]]);
    assert!(!build.contains("--send-") && !build.contains("TELEGRAM") && !build.contains("SMTP_"));
    assert!(deliver.contains("--deliver-only") && deliver.contains("--send-telegram"));
    assert!(!deliver.contains("always()"), "an issue that could not be pushed is not delivered");
    assert!(wf[order[4]..order[5]].contains("if: always() && contains("));
    let fill = &wf[order[1]..order[2]];
    assert!(fill.contains("steps.gate.outputs.fill == 'true'") && fill.contains("--complete-summaries"));

    let sb = Sandbox::new("publish");
    write_artifacts(&sb.first, "issue");
    fs::write(sb.first.join("data/subscribers.json"), "secret").unwrap();
    let out = publish(&sb.first, "Commit & push daily issue artifacts");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    let files = git(&sb.first, &["ls-tree", "-r", "--name-only", "origin/main"]);
    assert!(files.contains("k/index.html"), "{files}");
    assert!(!files.contains("subscribers.json"), "{files}");

    // Somebody pushes while the mails go out; the delivery then dies half way.
    git(&sb.second, &["pull", "-q"]);
    commit_file(&sb.second, "app.js", "new code\n", "code");
    git(&sb.second, &["push", "-q", "origin", "main"]);
    fs::write(sb.first.join("data/dispatch-log.json"), "{\"2026-12-22\":[\"h1:abc\"]}\n").unwrap();
    fs::write(sb.first.join("data/dispatch-log.json.tmp"), "half").unwrap();
    let out = publish(&sb.first, "Push the dispatch ledger");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    git(&sb.second, &["pull", "-q"]);
    let ledger = fs::read_to_string(sb.second.join("data/dispatch-log.json")).unwrap();
    assert!(ledger.contains("h1:abc"));
    assert!(sb.second.join("app.js").exists(), "the other push is kept");

    // Nothing new: no empty commit, no failure.
    let head = git(&sb.first, &["rev-parse", "HEAD"]);
    assert!(publish(&sb.first, "Push the dispatch ledger").status.success());
    assert_eq!(git(&sb.first, &["rev-parse", "HEAD"]), head);
}

fn engine(repo: &Path, args: &[&str]) {
    let out = Command::new(env!("CARGO_BIN_EXE_ahbar-engine"))
        .args(["--date", "2026-12-22", "--root"])
        .arg(repo)
        .args(args)
        .env_remove("GITHUB_OUTPUT")
        .output()
        .unwrap();
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
}

/// The version stamp of a page or of sw.js.
fn stamp(text: &str, before: &str) -> String {
    let at = text.find(before).unwrap_or_else(|| panic!("no {before}")) + before.len();
    text[at..].chars().take_while(char::is_ascii_hexdigit).collect()
}

/// While an issue is built, somebody pushes a new app.js with its new index.html and sw.js. The
/// issue's own copies used to win the rebase: the new page was undone, the stamp no longer matched
/// app.js, and `cargo test` stopped every later run.
#[test]
fn a_page_change_pushed_while_the_issue_is_built_survives_with_the_right_stamp() {
    let sb = Sandbox::new("race");
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..");
    for name in ["index.html", "sw.js", "app.js", "style.css", "boot.js", "manifest.json"] {
        fs::copy(root.join(name), sb.first.join(name)).unwrap();
    }
    git(&sb.first, &["add", "."]);
    git(&sb.first, &["commit", "-q", "-m", "shell"]);
    commit_file(&sb.first, "feed.xml", "old feed\n", "feed");
    git(&sb.first, &["push", "-q", "origin", "main"]);
    git(&sb.second, &["pull", "-q"]);

    // The run builds its issue from the old tree.
    engine(&sb.first, &["--offline"]);

    // Meanwhile: new code, a page changed right beside the generated parts, new stamps.
    let edit = |name: &str, f: &dyn Fn(String) -> String| {
        let path = sb.second.join(name);
        fs::write(&path, f(fs::read_to_string(&path).unwrap())).unwrap();
    };
    let old = stamp(&fs::read_to_string(sb.second.join("sw.js")).unwrap(), "const VERSION = \"");
    edit("app.js", &|t| t + "\n// new code\n");
    edit("index.html", &|t| {
        t.replace(&old, "aaaaaaaaaaaa").replace("<!-- AHBAR:DATE -->", "<i>new page</i><!-- AHBAR:DATE -->")
    });
    edit("sw.js", &|t| t.replace(&old, "aaaaaaaaaaaa"));
    // Deleted there, written here: a conflict that `-X theirs` leaves to the script.
    git(&sb.second, &["rm", "-q", "feed.xml"]);
    git(&sb.second, &["commit", "-q", "-am", "new page"]);
    git(&sb.second, &["push", "-q", "origin", "main"]);

    let out = publish(&sb.first, "Commit & push daily issue artifacts");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));

    git(&sb.second, &["pull", "-q"]);
    let read = |name: &str| fs::read_to_string(sb.second.join(name)).unwrap();
    let page = read("index.html");
    assert!(String::from_utf8_lossy(&out.stdout).contains("Resolved generated artifact conflict"));
    assert!(read("feed.xml").contains("<feed"));
    assert!(read("app.js").contains("// new code"));
    assert!(page.contains("<i>new page</i><!-- AHBAR:DATE --><b>22 Aralık 2026</b>"), "{page}");
    assert!(page.contains("data-pre=\"1\""), "today's issue is on the page");
    assert!(sb.second.join("data/issues/2026-12-22.json").exists());

    // What a run of the engine on the published tree would write is already there.
    let stamps = || [stamp(&read("index.html"), "app.js?v="), stamp(&read("sw.js"), "const VERSION = \""), stamp(&read("k/index.html"), "?v=")];
    let published = stamps();
    assert!(published.iter().all(|s| *s == published[0] && *s != old && *s != "aaaaaaaaaaaa"), "{published:?}");
    engine(&sb.second, &["--refresh-pages"]);
    assert_eq!(stamps(), published);
    assert_eq!(git(&sb.second, &["status", "--short", "index.html", "sw.js", "k"]), "");
}

#[test]
fn failed_push_fails_the_step() {
    let sb = Sandbox::new("push-fail");
    write_artifacts(&sb.first, "issue");
    git(&sb.first, &["remote", "set-url", "origin", "missing.git"]);
    let out = publish(&sb.first, "Commit & push daily issue artifacts");
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("::error::Push failed"));
}

#[test]
fn low_quality_issue_ends_in_a_red_run() {
    let sb = Sandbox::new("quality");
    let wf = workflow_source();
    let flag = &wf[wf.find("- name: Flag a low-quality issue\n").unwrap()..];
    // The build only warns: in the afternoon the completion pass has its turn, and the last word.
    assert!(flag.contains("if: always() && steps.fill.outputs.degraded != ''\n"));
    assert!(flag.contains("PROBLEM: ${{ steps.fill.outputs.degraded }}\n"));
    let script = step_script(&wf, "Flag a low-quality issue");
    let out = run_script(&script, &sb.first, &[("PROBLEM", "Sayı düşük kaliteyle çıktı")]);
    assert!(!out.status.success());
    assert!(String::from_utf8_lossy(&out.stdout).contains("::error::Sayı düşük"));
}

/// A tag can be moved to other code; this job can write to the repository and holds the secrets.
#[test]
fn actions_are_pinned_and_every_job_has_a_time_limit() {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows");
    for file in ["ci.yml", "daily-issue.yml"] {
        let wf = fs::read_to_string(dir.join(file)).unwrap();
        for line in wf.lines().filter_map(|l| l.trim().trim_start_matches("- ").strip_prefix("uses: ")) {
            let revision = line.split_whitespace().next().unwrap().split_once('@').unwrap().1;
            let pinned = revision.len() == 40 && revision.chars().all(|c| c.is_ascii_hexdigit());
            assert!(pinned, "{file}: {line}");
        }
        assert!(wf.contains("\n    timeout-minutes: "), "{file}");
    }
}
