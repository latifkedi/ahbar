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
