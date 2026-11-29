// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! AC-31 (MU-9, MU-31, MU-32, MU-33): `mutator --lines` and `crapper --lines` name the same function.
//!
//! `tests/naming/expected.txt` holds one block for each source in `tests/naming/sources/`. The
//! rows of a block are the entries that the crapper scanner gives for that source: name,
//! namespace, first line, and last line. CR-8 gives the names and namespaces of the entries, CR-22
//! the route labels of Python, and CR-28 to CR-33 the nested entries of the six languages. The
//! sources are the fixtures of CR-28 to CR-33, the sources of the unit tests of the crapper
//! language readers, and cases for repeated names, route labels, anonymous callbacks, trait
//! impls, local and anonymous Java classes, and Go methods. The port does not depend on crapper.
//! The rows are data, made by running the `functions_in_file` of crapper on each block header.
//!
//! A block header is `== <source file> <path> <root> [cargo=<package> | gomod=<module>]`. The path
//! is the project-relative path of the file. The root is `-` for no root, `@tmp` for a temporary
//! project root that holds a `Cargo.toml` or a `go.mod`, or a literal root. A row has tabs
//! between its fields.

use mutator::functions::functions_in_file;
use mutator::model::Language;
use std::fs;
use std::path::Path;

struct Case {
    file: String,
    path: String,
    root: String,
    extras: Vec<String>,
    rows: Vec<String>,
}

fn data_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/naming")
}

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

fn language_of(path: &str) -> Language {
    match path.rsplit('.').next().expect("an extension") {
        "py" => Language::Python,
        "rs" => Language::Rust,
        "go" => Language::Go,
        "java" => Language::Java,
        "clj" | "cljs" | "cljc" => Language::Clojure,
        _ => Language::TypeScript,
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

/// The rows of the port for one case, in the order of the port.
fn port_rows(case: &Case) -> Vec<String> {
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

fn sorted(rows: &[String]) -> Vec<String> {
    let mut rows = rows.to_vec();
    rows.sort();
    rows
}

fn describe(case: &Case, port: &[String]) -> String {
    let missing: Vec<&String> = case.rows.iter().filter(|row| !port.contains(row)).collect();
    let extra: Vec<&String> = port.iter().filter(|row| !case.rows.contains(row)).collect();
    format!(
        "{}\n  crapper only: {missing:?}\n  mutator only: {extra:?}",
        case.file
    )
}

/// Compares the entries of the port with the rows of crapper for each case of `language`.
fn check(language: Language) {
    let mut checked = 0;
    let mut failures = Vec::new();
    for case in cases()
        .iter()
        .filter(|case| language_of(&case.path) == language)
    {
        checked += 1;
        let port = port_rows(case);
        if sorted(&port) != sorted(&case.rows) {
            failures.push(describe(case, &port));
        } else if port != case.rows {
            failures.push(format!("{}\n  same entries in another order", case.file));
        }
    }
    assert!(checked >= 3, "{language:?} has cases");
    assert!(
        failures.is_empty(),
        "{} differences:\n{}",
        failures.len(),
        failures.join("\n")
    );
}

// AC-31 (MU-9, MU-31, MU-32, MU-33): for each source, the port gives the same entries as crapper:
// the same names, namespaces, and lines, in the same order. One test for each language.
#[test]
#[ignore = "MU-33 pending"]
fn mu_33_ac_31_python_names_the_same_functions_as_crapper() {
    check(Language::Python);
}

#[test]
fn mu_33_ac_31_rust_names_the_same_functions_as_crapper() {
    check(Language::Rust);
}

#[test]
#[ignore = "MU-33 pending"]
fn mu_33_ac_31_typescript_names_the_same_functions_as_crapper() {
    check(Language::TypeScript);
}

#[test]
#[ignore = "MU-33 pending"]
fn mu_33_ac_31_clojure_names_the_same_functions_as_crapper() {
    check(Language::Clojure);
}

#[test]
fn mu_33_ac_31_java_names_the_same_functions_as_crapper() {
    check(Language::Java);
}

#[test]
fn mu_33_ac_31_go_names_the_same_functions_as_crapper() {
    check(Language::Go);
}
