// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! End-to-end checks of MU-34 (AC-32): the form id of an entry holds a storage name, and the
//! privacy of a route handler reads its declared identifier. The tests fail on the earlier
//! version, which merged a route entry and a function that have one display name into one form,
//! and which read the privacy of a route handler from its route label.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use common::{git_commit_all, project, run, snapshot_text, snapshots, write};
use mutator::bind::{form_digests, form_spans, mutation_id, sites_in_file};
use mutator::edn::{Value, parse};

const SOURCE: &str = r#"def keep(a):
    return a + 1


def GET():
    return 1 + 2


def factory(app):
    @app.get("")
    def handler():
        return 3 + 4

    @app.get("/files/x._internal")
    def read():
        return 5 + 6

    @app.get("/y")
    def _secret():
        return 7 + 8
"#;

/// The form ids and the outcome keys of the one snapshot `m.edn`.
fn ids_of(dir: &Path) -> (BTreeSet<String>, BTreeSet<String>) {
    let value = parse(&snapshot_text(dir, "m.edn")).expect("valid EDN");
    let forms = value.get("forms").and_then(Value::as_vec).expect("forms");
    let form_ids = forms
        .iter()
        .map(|form| {
            form.get("id")
                .and_then(Value::as_str)
                .expect("id")
                .to_string()
        })
        .collect();
    let outcomes = match value.get("outcomes") {
        Some(Value::Map(pairs)) => pairs
            .iter()
            .map(|(key, _)| key.as_str().expect("key").to_string())
            .collect(),
        _ => BTreeSet::new(),
    };
    (form_ids, outcomes)
}

fn set(items: &[&str]) -> BTreeSet<String> {
    items.iter().map(ToString::to_string).collect()
}

/// A test command that passes on the original file and fails on every mutant. It writes a line to
/// `log` for each mutant that it sees.
fn command(dir: &Path, log: &Path) -> String {
    let original = dir.join("original.py");
    fs::write(&original, SOURCE).expect("original copy");
    format!(
        "if cmp -s src/m.py {original}; then exit 0; else echo mutant >> {log}; exit 1; fi",
        original = original.display(),
        log = log.display()
    )
}

/// The form id that the earlier version gave to the entry of the new form id `form`.
fn renamed(form: &str) -> &str {
    match form {
        "defn/[route] GET" => "defn/GET",
        "defn/GET /files/x._internal" => "defn-/GET /files/x._internal",
        "defn-/GET /y" => "defn/GET /y",
        other => other,
    }
}

fn project_with_source() -> tempfile::TempDir {
    let dir = project();
    write(dir.path(), "src/m.py", SOURCE);
    git_commit_all(dir.path());
    dir
}

// AC-32 (MU-34): a route entry and a function with the display name `GET` are two forms in the
// snapshot, and a URL that ends in `._internal` does not make its handler private.
#[test]
fn mu_34_ac_32_one_display_name_makes_two_forms() {
    let dir = project_with_source();
    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("mutants.log");
    let test_command = command(scratch.path(), &log);
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--test-command",
            &test_command,
            "src/m.py",
        ],
    );
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
    let (forms, outcomes) = ids_of(dir.path());
    assert_eq!(
        forms,
        set(&[
            "defn/keep",
            "defn/GET",
            "defn/factory",
            "defn/[route] GET",
            "defn/GET /files/x._internal",
            "defn-/GET /y",
        ])
    );
    assert_eq!(outcomes.len(), 7, "{outcomes:?}");
    assert_eq!(snapshots(dir.path()).len(), 1);
}

// AC-32 (MU-34): the snapshot of the earlier version holds one merged form `defn/GET`, a handler
// made private by its URL, and a handler made public although its name starts with an underscore.
// A run of this version keeps the outcomes of the forms that did not change, runs the sites of
// the forms that got a new id, and writes one file with the new ids and no old id.
#[test]
fn mu_34_ac_32_an_old_snapshot_keeps_unchanged_outcomes_and_renames_the_others() {
    let dir = project_with_source();
    let root = dir.path();
    let path = root.join("src/m.py");
    let outcomes: Vec<String> = sites_in_file(SOURCE, &path, root, "src/m.py")
        .iter()
        .map(|site| {
            let old = mutation_id(
                "src/m.py",
                &site.namespace,
                renamed(&site.form_id),
                site.start,
                site.end,
                &site.original,
                &site.mutant,
            );
            format!("{old:?} :killed")
        })
        .collect();
    let digests = form_digests(SOURCE, &path, root);
    let forms: Vec<String> = form_spans(SOURCE, &path, root)
        .into_iter()
        .filter(|((_, form), _)| form != "defn/[route] GET")
        .map(|((namespace, form), span)| {
            let old = renamed(&form);
            let digest = if old == "defn/GET" {
                "old-merged-digest".to_string()
            } else {
                digests[&(namespace, form.clone())].clone()
            };
            let kind = if old.starts_with("defn-") { "defn-" } else { "defn" };
            format!(
                "{{:id {old:?} :kind {kind:?} :file \"src/m.py\" :line {} :end-line {} :hash {digest:?} :killed 1 :survived 0 :uncovered 0 :sites 1}}",
                span.start, span.end
            )
        })
        .collect();
    let old_snapshot = format!(
        "{{:version 1 :tested-at \"2026-01-01T00:00:00+00:00\" :source \"src/m.py\" :namespace \"m\" :outcomes {{{}}} :forms [{}]}}",
        outcomes.join(" "),
        forms.join(" ")
    );
    write(root, ".metrics/mutate/m.edn", &old_snapshot);
    let (old_forms, _) = ids_of(root);
    assert!(old_forms.contains("defn-/GET /files/x._internal"));

    let scratch = tempfile::tempdir().unwrap();
    let log = scratch.path().join("mutants.log");
    let test_command = command(scratch.path(), &log);
    let out = run(
        root,
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--test-command",
            &test_command,
            "src/m.py",
        ],
    );
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);

    // Five sites run again: the two of `GET` (its digest changed with the split), the one of the
    // route `GET`, the one of the URL handler, and the one of `_secret`. The three sites of
    // `keep` and `factory` keep their outcomes and do not run.
    let reruns = fs::read_to_string(&log).unwrap_or_default().lines().count();
    assert_eq!(reruns, 5, "stdout:\n{}", out.stdout);
    let (forms, outcomes) = ids_of(root);
    assert_eq!(
        forms,
        set(&[
            "defn/keep",
            "defn/GET",
            "defn/factory",
            "defn/[route] GET",
            "defn/GET /files/x._internal",
            "defn-/GET /y",
        ])
    );
    assert_eq!(outcomes.len(), 7, "{outcomes:?}");
    assert!(outcomes.iter().all(|key| !key.contains("defn-/GET /files")));
    assert_eq!(snapshots(root).len(), 1);
}
