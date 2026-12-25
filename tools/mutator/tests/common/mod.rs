// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Shared helpers for the end-to-end tests. Every test runs the built `mutator` binary.
#![allow(dead_code)]

use std::collections::BTreeMap;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::Command;

pub struct Out {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

pub fn bin() -> PathBuf {
    PathBuf::from(env!("CARGO_BIN_EXE_mutator"))
}

/// The text of a parity registry file: `coverage.toml` holds the runs, and `fixes.toml`
/// names every difference from the original (MU-PB-3).
pub fn parity_file(name: &str) -> String {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("parity")
        .join(name);
    fs::read_to_string(&path).unwrap_or_else(|e| panic!("reading {}: {e}", path.display()))
}

pub fn run(dir: &Path, args: &[&str]) -> Out {
    run_env(dir, args, &[])
}

pub fn run_env(dir: &Path, args: &[&str], env: &[(&str, &str)]) -> Out {
    let output = Command::new(bin())
        .args(args)
        .envs(env.iter().copied())
        .current_dir(dir)
        .output()
        .expect("spawn mutator");
    Out {
        code: output.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&output.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&output.stderr).into_owned(),
    }
}

fn git(dir: &Path, args: &[&str]) {
    let output = Command::new("git")
        .arg("-c")
        .arg("user.name=mutator-test")
        .arg("-c")
        .arg("user.email=mutator-test@example.com")
        .arg("-c")
        .arg("commit.gpgsign=false")
        .arg("-c")
        .arg("core.hooksPath=/dev/null")
        .arg("-c")
        .arg("init.defaultBranch=main")
        .args(args)
        .current_dir(dir)
        .output()
        .expect("spawn git");
    if !output.status.success() {
        eprintln!("{}", String::from_utf8_lossy(&output.stderr));
        panic!(
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        );
    }
}

/// An empty project directory that is a git repository.
pub fn project() -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temp dir");
    git(dir.path(), &["init", "-q"]);
    dir
}

pub fn write(dir: &Path, rel: &str, text: &str) {
    let path = dir.join(rel);
    fs::create_dir_all(path.parent().expect("parent dir")).expect("create dirs");
    fs::write(path, text).expect("write file");
}

pub fn git_commit_all(dir: &Path) {
    git(dir, &["add", "-A"]);
    git(dir, &["commit", "-q", "--allow-empty", "-m", "snapshot"]);
}

/// The lines that a command appended to `path`, in order.
pub fn logged(path: &Path) -> Vec<String> {
    fs::read_to_string(path)
        .unwrap_or_default()
        .lines()
        .map(str::to_string)
        .collect()
}

pub fn snapshot_text(dir: &Path, rel: &str) -> String {
    fs::read_to_string(dir.join(".metrics/mutate").join(rel)).expect("read snapshot")
}

/// Every snapshot under `.metrics/mutate`, keyed by relative path, with `:tested-at` removed.
pub fn snapshots(dir: &Path) -> BTreeMap<String, String> {
    let base = dir.join(".metrics/mutate");
    let mut found = BTreeMap::new();
    collect_snapshots(&base, &base, &mut found);
    found
}

fn collect_snapshots(base: &Path, current: &Path, found: &mut BTreeMap<String, String>) {
    let Ok(entries) = fs::read_dir(current) else {
        return;
    };
    for entry in entries {
        let path = entry.expect("dir entry").path();
        if path.is_dir() {
            collect_snapshots(base, &path, found);
        } else {
            let key = path
                .strip_prefix(base)
                .expect("under base")
                .to_string_lossy()
                .into_owned();
            let text = fs::read_to_string(&path).expect("read snapshot");
            found.insert(key, strip_tested_at(&text));
        }
    }
}

fn strip_tested_at(text: &str) -> String {
    const KEY: &str = ":tested-at \"";
    let mut out = text.to_string();
    while let Some(start) = out.find(KEY) {
        let value_start = start + KEY.len();
        let Some(close) = out[value_start..].find('"') else {
            break;
        };
        let mut end = value_start + close + 1;
        if out[end..].starts_with(' ') {
            end += 1;
        }
        out.replace_range(start..end, "");
    }
    out
}

/// A copy of `mutator/tests/fixtures/mu47/<fixture>` in a fresh git repository.
pub fn copy_mu47(fixture: &str) -> tempfile::TempDir {
    let dir = project();
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/mu47");
    copy_tree(&root.join(fixture), dir.path());
    dir
}

/// The `Matching test first:` line of a mutator run.
pub fn guess_line(out: &Out) -> &str {
    out.stderr
        .lines()
        .find(|line| line.starts_with("Matching test first: "))
        .unwrap_or_else(|| panic!("no guess line:\n{}", out.stderr))
}

/// True when `text` holds `wanted` as a complete line.
pub fn has_line(text: &str, wanted: &str) -> bool {
    text.lines().any(|line| line == wanted)
}

/// A copy of `mutator/parity/fixtures/<lang>` in a fresh git repository with one commit.
pub fn copy_fixture(lang: &str) -> tempfile::TempDir {
    let from = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("parity/fixtures")
        .join(lang);
    let dir = project();
    copy_tree(&from, dir.path());
    git_commit_all(dir.path());
    dir
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for entry in fs::read_dir(from).expect("read fixture dir") {
        let entry = entry.expect("dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_tree(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), &target).expect("copy fixture file");
        }
    }
}
/// Writes `body` as a script under `bin`, with the shell `header` as its first line.
pub fn write_program(bin: &Path, name: &str, header: &str, body: &str) {
    let path = bin.join(name);
    let script = format!("{header}\n{body}\n");
    fs::write(&path, script).expect("write fake program");
    let mut permissions = fs::metadata(&path).expect("meta").permissions();
    permissions.set_mode(0o755);
    fs::set_permissions(&path, permissions).expect("chmod fake program");
}
