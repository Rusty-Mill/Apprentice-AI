//! The judge scripts must not simulate without an allocated seed block
//! (D203, D206, D243): a plain label run (only `SHARD`) stops before `cargo`
//! is called, and when `run.sh`/`report.sh` are parked on `main` they fail
//! closed even if `BLOCK` is set. Synthetic: `cargo` is a stub that records
//! its calls.
#![cfg(unix)]

use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

const ALL_SCRIPTS: &[&str] = &[
    "run.sh",
    "report.sh",
    "prior-run.sh",
    "prior-report.sh",
    "clone-prior-run.sh",
    "clone-prior-report.sh",
    "sleep-run.sh",
    "sleep-report.sh",
    "walls-traced-run.sh",
    "walls-traced-report.sh",
    "concepts-run.sh",
    "concepts-report.sh",
    "words-run.sh",
    "words-report.sh",
    "gaze-run.sh",
    "gaze-report.sh",
    "e1-run.sh",
    "e1-report.sh",
    "e3-run.sh",
    "e3-report.sh",
    "gate-tuned-run.sh",
    "gate-tuned-report.sh",
    "curiosity-tuned-run.sh",
    "curiosity-tuned-report.sh",
    "unlearn-dual-run.sh",
    "unlearn-dual-report.sh",
    "e2-run.sh",
    "e2-report.sh",
];

/// A directory this call alone creates (`create_dir` fails if the name is
/// taken), and removes when dropped.
struct Scratch(PathBuf);

impl Scratch {
    fn new() -> Self {
        static COUNT: AtomicUsize = AtomicUsize::new(0);
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_nanos());
        let name = format!(
            "judge-scripts-{}-{nanos}-{}",
            std::process::id(),
            COUNT.fetch_add(1, Ordering::Relaxed)
        );
        let dir = std::env::temp_dir().join(name);
        fs::create_dir(&dir).expect("exclusive scratch dir");
        Self(dir)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn script_path(script: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join(".github/judge")
        .join(script)
}

fn run(script: &str, env: &[(&str, &str)]) -> (bool, String, String) {
    let scratch = Scratch::new();
    let dir = &scratch.0;
    let log = dir.join("calls");
    let stub = dir.join("cargo");
    // Quoted, so a space in the temp path is safe.
    let body = format!("#!/bin/sh\necho \"$@\" >> '{}'\n", log.display());
    fs::write(&stub, body).expect("stub");
    fs::set_permissions(&stub, fs::Permissions::from_mode(0o755)).expect("chmod");
    let old = std::env::var_os("PATH").unwrap_or_default();
    let path =
        std::env::join_paths(std::iter::once(dir.clone()).chain(std::env::split_paths(&old)))
            .expect("PATH");
    let mut cmd = Command::new("bash");
    cmd.arg(script_path(script))
        .current_dir(dir)
        .env("PATH", path)
        .env_remove("BLOCK");
    cmd.envs(env.iter().copied());
    let out = cmd.output().expect("bash");
    let err = String::from_utf8_lossy(&out.stderr).into_owned();
    (
        out.status.success(),
        fs::read_to_string(&log).unwrap_or_default(),
        err,
    )
}

#[test]
fn every_judge_script_parses_cleanly_in_bash() {
    for script in ALL_SCRIPTS {
        let out = Command::new("bash")
            .arg("-n")
            .arg(script_path(script))
            .output()
            .expect("bash -n");
        assert!(
            out.status.success(),
            "{script} failed bash -n: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

#[test]
fn a_label_run_without_a_block_simulates_nothing() {
    for script in ALL_SCRIPTS {
        let (ok, calls, err) = run(script, &[("SHARD", "0")]);
        assert!(!ok, "{script} must fail without BLOCK");
        assert!(
            err.contains("BLOCK") && err.contains("no seed block is allocated"),
            "{script} failed without the missing-BLOCK guard diagnostic: {err}"
        );
        assert!(calls.is_empty(), "{script} called cargo: {calls}");
    }
}

#[test]
fn active_scripts_fail_closed_when_parked_and_reach_build_when_wired() {
    for script in ["run.sh", "report.sh"] {
        let body = fs::read_to_string(script_path(script)).expect("read script");
        let (ok, calls, err) = run(script, &[("SHARD", "0"), ("BLOCK", "9000")]);
        if body.contains("# Parked on main") {
            assert!(!ok, "{script} must fail while parked on main");
            assert!(
                err.contains("no active judge"),
                "{script} failed with unexpected stderr: {err}"
            );
            assert!(calls.is_empty(), "{script} called cargo: {calls}");
        } else {
            assert!(
                calls.starts_with("build --release --bin ")
                    || calls.starts_with("build --release --locked --bin "),
                "{script} wired on a judge PR did not reach cargo build: {calls}"
            );
        }
    }
}

#[test]
fn an_allocated_block_reaches_the_build() {
    let (_, calls, _) = run("prior-run.sh", &[("SHARD", "1"), ("BLOCK", "9000")]);
    assert!(calls.starts_with("build --release --bin prior"), "{calls}");
}

#[test]
fn the_clone_prior_run_reaches_its_own_binary_once_a_block_is_set() {
    let (_, calls, _) = run("clone-prior-run.sh", &[("SHARD", "1"), ("BLOCK", "9000")]);
    assert!(
        calls.starts_with("build --release --bin hippo_prior"),
        "{calls}"
    );
}

#[test]
fn held_walls_traced_and_concepts_scripts_reach_their_binaries_once_a_block_is_set() {
    for script in ["walls-traced-run.sh", "walls-traced-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "5701")]);
        assert!(
            calls.starts_with("build --release --locked --bin walls"),
            "{script}: {calls}"
        );
    }
    for script in ["concepts-run.sh", "concepts-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "6501")]);
        assert!(
            calls.starts_with("build --release --locked --bin concepts"),
            "{script}: {calls}"
        );
    }
    for script in ["words-run.sh", "words-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "6701")]);
        assert!(
            calls.starts_with("build --release --locked --bin words"),
            "{script}: {calls}"
        );
    }
    for script in ["gaze-run.sh", "gaze-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "6901")]);
        assert!(
            calls.starts_with("build --release --locked --bin gaze"),
            "{script}: {calls}"
        );
    }
    for script in ["e1-run.sh", "e1-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "7101")]);
        assert!(
            calls.starts_with("build --release --locked --bin e1"),
            "{script}: {calls}"
        );
    }
    for script in ["e3-run.sh", "e3-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "7301")]);
        assert!(
            calls.starts_with("build --release --locked --bin e3"),
            "{script}: {calls}"
        );
    }
    for script in ["gate-tuned-run.sh", "gate-tuned-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "7701")]);
        assert!(
            calls.starts_with("build --release --locked --bin gate"),
            "{script}: {calls}"
        );
    }
    for script in ["curiosity-tuned-run.sh", "curiosity-tuned-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "7901")]);
        assert!(
            calls.starts_with("build --release --locked --bin curiosity_judge"),
            "{script}: {calls}"
        );
    }
    for script in ["unlearn-dual-run.sh", "unlearn-dual-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "4901")]);
        assert!(
            calls.starts_with("build --release --locked --bin unlearn"),
            "{script}: {calls}"
        );
    }
    for script in ["e2-run.sh", "e2-report.sh"] {
        let (_, calls, _) = run(script, &[("SHARD", "1"), ("BLOCK", "8101")]);
        assert!(
            calls.starts_with("build --release --locked --bin e2"),
            "{script}: {calls}"
        );
    }
}
