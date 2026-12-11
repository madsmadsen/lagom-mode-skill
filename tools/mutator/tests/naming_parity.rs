// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! AC-31 (MU-9, MU-31, MU-32, MU-33): `mutator --lines` and `crapper --lines` name the same function.
//!
//! Both crates keep the same corpus in `tests/naming/`: the file `expected.txt` and the directory
//! `sources/`. The two copies are byte for byte the same, and `crapper` checks its copy against its own
//! scanner in `tools/crapper/tests/naming_parity.rs`. `crapper` is the reference, and it makes the rows.
//! No crate depends on the other. `ci/naming-corpus.sh` checks and syncs the two copies.
//!
//! `expected.txt` holds one block for each source in `tests/naming/sources/`. The rows of a block are
//! the entries that the crapper scanner gives for that source: name, namespace, first line, and last
//! line. CR-8 gives the names and namespaces of the entries, CR-22 the route labels of Python, CR-28 to
//! CR-33 the nested entries of the six languages, and CR-34 the hidden forms of Clojure. A case with a
//! `.cs` path uses the C# scanner of CR-40 and CR-41. The sources are
//! the fixtures of CR-28 to CR-33, the sources of the unit tests of the crapper language readers, and
//! cases for repeated names, route labels, anonymous callbacks, trait impls, local and anonymous Java
//! classes, Go methods, top-level names that a nested name would take, hidden forms, and test code in a
//! production Rust function.
//!
//! A block header is `== <source file> <path> <root> [cargo=<package> | gomod=<module>]`. The path
//! is the project-relative path of the file. The root is `-` for no root, `@tmp` for a temporary
//! project root that holds a `Cargo.toml` or a `go.mod`, or a literal root. A row has tabs
//! between its fields. To add a case or to make the rows again, read `ci/naming-corpus.sh`.

use mutator::functions::functions_in_file;
use mutator::model::Language;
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
        "cs" => Language::CSharp,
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
fn mu_33_ac_31_python_names_the_same_functions_as_crapper() {
    check(Language::Python);
}

#[test]
fn mu_33_ac_31_rust_names_the_same_functions_as_crapper() {
    check(Language::Rust);
}

#[test]
fn mu_33_ac_31_typescript_names_the_same_functions_as_crapper() {
    check(Language::TypeScript);
}

#[test]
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

// AC-31 (MU-33, MU-41): the C# cases of the corpus give the rows of the crapper scanner.
#[test]
fn mu_33_ac_31_csharp_names_the_same_functions_as_crapper() {
    check(Language::CSharp);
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

// AC-31 (MU-33): each source file on disk has a block in `expected.txt`, and each block has a source
// file. A file that no block lists is never checked, so it is an error.
#[test]
fn mu_33_ac_31_the_sources_on_disk_are_the_sources_in_the_expected_file() {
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

// AC-31 (MU-33): when the `crapper` crate sits beside this one, its copy of the corpus is byte for byte
// the same. The test reads files only. This crate does not depend on `crapper`. `ci/naming-corpus.sh
// check` makes the same check outside of cargo. A crate that is alone has nothing to compare.
#[test]
fn mu_33_ac_31_the_copy_of_the_corpus_in_crapper_is_identical() {
    let reference = Path::new(env!("CARGO_MANIFEST_DIR")).join("../crapper/tests/naming");
    if !reference.is_dir() {
        return;
    }
    assert!(
        tree(&data_dir()) == tree(&reference),
        "tools/mutator/tests/naming differs from tools/crapper/tests/naming. Run ci/naming-corpus.sh sync."
    );
}
