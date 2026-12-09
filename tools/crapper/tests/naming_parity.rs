// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! The naming corpus (CR-35, AC-46): the sources and the expected rows that `mutator` checks too.
//!
//! `mutator --lines` and `crapper --lines` must name the same function (MU-33). Both crates keep the
//! same corpus in `tests/naming/`: the file `expected.txt` and the directory `sources/`. The two
//! copies are byte for byte the same. This crate is the reference. `mutator` has a copy and reads
//! the same rows in its own test `tests/naming_parity.rs`. No crate depends on the other.
//!
//! A block of `expected.txt` starts with the header `== <source file> <path> <root> [cargo=<package> |
//! gomod=<module>]`. The path is the project-relative path of the file. The root is `-` for no root,
//! `@tmp` for a temporary project root that holds a `Cargo.toml` or a `go.mod`, or a literal root.
//! The rows below the header are the entries of the scanner of this crate: name, namespace, first
//! line, and last line, with tabs between the fields.
//!
//! A case with a `.cs` path uses the C# scanner of CR-40 and CR-41.
//!
//! To add a case: put the source in `tests/naming/sources/`, add its header line to `expected.txt`
//! with no rows, run the regeneration below, read the new rows, and copy the corpus to `mutator`
//! with `ci/naming-corpus.sh sync`. To regenerate the rows after a change of the scanner:
//!
//! ```bash
//! NAMING_REGENERATE=1 cargo test --test naming_parity
//! ```
//!
//! The regeneration rewrites each row of `expected.txt` with the scanner of this crate. Read the
//! diff before you commit it.

use crapper::languages::functions_in_file;
use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

struct Case {
    file: String,
    path: String,
    root: String,
    extras: Vec<String>,
    rows: Vec<String>,
}

fn data_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming")
}

const HEADER_NOTE: &str = "# Expected rows of the scanner of crapper (CR-8, CR-21, CR-22, CR-28 to CR-34, CR-40, CR-41). The file is the same in crapper and mutator. See naming_parity.rs.";

fn cases() -> Vec<Case> {
    let text = fs::read_to_string(data_dir().join("expected.txt")).expect("expected.txt");
    let mut cases: Vec<Case> = Vec::new();
    for line in text.lines().filter(|line| !line.starts_with('#')) {
        if let Some(header) = line.strip_prefix("== ") {
            let parts: Vec<&str> = header.split(' ').collect();
            cases.push(Case {
                file: parts[0].to_string(),
                path: parts[1].to_string(),
                root: parts[2].to_string(),
                extras: parts[3..].iter().map(ToString::to_string).collect(),
                rows: Vec::new(),
            });
        } else if !line.is_empty() {
            cases
                .last_mut()
                .expect("a row follows a header")
                .rows
                .push(line.to_string());
        }
    }
    cases
}

fn language_of(path: &str) -> &'static str {
    match path.rsplit('.').next().expect("an extension") {
        "py" => "python",
        "rs" => "rust",
        "go" => "go",
        "java" => "java",
        "clj" | "cljs" | "cljc" => "clojure",
        "cs" => "csharp",
        _ => "typescript",
    }
}

/// A project root that holds the manifest file that the case names.
fn temporary_root(extras: &[String]) -> tempfile::TempDir {
    let dir = tempfile::tempdir().expect("temporary root");
    for extra in extras {
        if let Some(package) = extra.strip_prefix("cargo=") {
            let manifest = format!("[package]\nname = \"{package}\"\nversion = \"0.1.0\"\n");
            fs::write(dir.path().join("Cargo.toml"), manifest).expect("Cargo.toml");
        }
        if let Some(module) = extra.strip_prefix("gomod=") {
            fs::write(dir.path().join("go.mod"), format!("module {module}\n")).expect("go.mod");
        }
    }
    dir
}

/// The rows of this crate for one case, in the order of the scanner.
fn scanner_rows(case: &Case) -> Vec<String> {
    let source = fs::read_to_string(data_dir().join("sources").join(&case.file)).expect("source");
    let temporary = (case.root == "@tmp").then(|| temporary_root(&case.extras));
    let root = match (&temporary, case.root.as_str()) {
        (Some(dir), _) => dir.path().to_str().expect("utf-8 root").to_string(),
        (None, "-") => String::new(),
        (None, literal) => literal.to_string(),
    };
    functions_in_file(language_of(&case.path), &source, &case.path, &root)
        .iter()
        .map(|f| {
            format!(
                "{}\t{}\t{}\t{}",
                f.name, f.namespace, f.start_line, f.end_line
            )
        })
        .collect()
}

fn header_of(case: &Case) -> String {
    let mut header = format!("== {} {} {}", case.file, case.path, case.root);
    for extra in &case.extras {
        header.push(' ');
        header.push_str(extra);
    }
    header
}

fn expected_text(cases: &[Case], rows_of: impl Fn(&Case) -> Vec<String>) -> String {
    let mut text = format!("{HEADER_NOTE}\n");
    for case in cases {
        text.push_str(&header_of(case));
        text.push('\n');
        for row in rows_of(case) {
            text.push_str(&row);
            text.push('\n');
        }
    }
    text
}

fn source_files() -> BTreeSet<String> {
    fs::read_dir(data_dir().join("sources"))
        .expect("sources directory")
        .map(|entry| {
            entry
                .expect("entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect()
}

/// Every file below `dir`, as a path relative to `dir` and the bytes of the file.
fn tree(dir: &Path) -> Vec<(String, Vec<u8>)> {
    let mut found = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    while let Some(current) = stack.pop() {
        for entry in fs::read_dir(&current).expect("read dir") {
            let path = entry.expect("entry").path();
            if path.is_dir() {
                stack.push(path);
            } else {
                let name = path.strip_prefix(dir).expect("below dir");
                found.push((
                    name.to_string_lossy().into_owned(),
                    fs::read(&path).expect("read file"),
                ));
            }
        }
    }
    found.sort();
    found
}

// CR-35, AC-46: `NAMING_REGENERATE=1` writes the rows of the scanner of this crate. Without it, the
// test checks that the rows of the file are the rows of the scanner, for each source, in order.
#[test]
fn cr_35_ac_46_the_rows_of_the_corpus_are_the_rows_of_the_scanner() {
    let cases = cases();
    if std::env::var_os("NAMING_REGENERATE").is_some() {
        let text = expected_text(&cases, scanner_rows);
        fs::write(data_dir().join("expected.txt"), text).expect("write expected.txt");
        return;
    }
    let failures: Vec<String> = cases
        .iter()
        .filter(|case| scanner_rows(case) != case.rows)
        .map(|case| {
            format!(
                "{}\n  expected: {:?}\n  scanner:  {:?}",
                case.file,
                case.rows,
                scanner_rows(case)
            )
        })
        .collect();
    assert!(
        failures.is_empty(),
        "{} differences. Run NAMING_REGENERATE=1 cargo test --test naming_parity, read the diff, then ci/naming-corpus.sh sync:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// CR-35, AC-46: each source file on disk has a block in `expected.txt`, and each block has a source
// file. A file that no block lists is never checked, so it is an error.
#[test]
fn cr_35_ac_46_the_sources_on_disk_are_the_sources_in_the_expected_file() {
    let listed: Vec<String> = cases().into_iter().map(|case| case.file).collect();
    let unique: BTreeSet<String> = listed.iter().cloned().collect();
    assert_eq!(unique.len(), listed.len(), "a source has two blocks");
    let on_disk = source_files();
    let unlisted: Vec<&String> = on_disk.difference(&unique).collect();
    let missing: Vec<&String> = unique.difference(&on_disk).collect();
    assert!(
        unlisted.is_empty() && missing.is_empty(),
        "sources with no block: {unlisted:?}\nblocks with no source: {missing:?}"
    );
}

// CR-35, AC-46: when the `mutator` crate sits beside this one, its copy of the corpus is byte for byte
// the same. The test reads files only. This crate does not depend on `mutator`. `ci/naming-corpus.sh
// check` makes the same check outside of cargo. A crate that is alone has nothing to compare. The
// regeneration run skips the check, because the copy is stale until `ci/naming-corpus.sh sync`.
#[test]
fn cr_35_ac_46_the_copy_of_the_corpus_in_mutator_is_identical() {
    let other = Path::new(env!("CARGO_MANIFEST_DIR")).join("../mutator/tests/naming");
    if !other.is_dir() || std::env::var_os("NAMING_REGENERATE").is_some() {
        return;
    }
    assert!(
        tree(&data_dir()) == tree(&other),
        "tools/mutator/tests/naming differs from tools/crapper/tests/naming. Run ci/naming-corpus.sh sync."
    );
}
