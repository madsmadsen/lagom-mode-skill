// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-41 (AC-39): the port reads C# files. The tests prove the discovery rules, the entries and
//! names of the C# scanner of crapper, the privacy rule, and that the names survive the EDN
//! snapshot history.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use common::{git_commit_all, project, run, write};
use mutator::bind::{form_id, is_private};
use mutator::discover::{below_obj, is_test_file, iter_source_files, language_of};
use mutator::edn::{Value, parse};
use mutator::functions::functions_in_file;
use mutator::model::{Function, Language};

fn canonical(root: &Path, relative: &str) -> std::path::PathBuf {
    fs::canonicalize(root.join(relative)).expect("canonical path")
}

fn found(root: &Path) -> Vec<std::path::PathBuf> {
    iter_source_files(&[root.to_path_buf()])
}

fn entries(source: &str) -> Vec<Function> {
    functions_in_file(Language::CSharp, source, "src/Demo/Board.cs", "/proj")
}

fn private_of(source: &str, start_line: usize) -> bool {
    let entry = entries(source)
        .into_iter()
        .find(|entry| entry.start_line == start_line)
        .expect("entry at line");
    is_private(
        Language::CSharp,
        entry.declared_name(),
        source,
        entry.start_line,
        entry.end_line,
    )
}

/// The form ids of every snapshot below `.metrics/mutate`, in one set.
fn snapshot_ids(root: &Path) -> BTreeSet<String> {
    let base = root.join(".metrics/mutate");
    let mut found = BTreeSet::new();
    let mut stack = vec![base];
    while let Some(dir) = stack.pop() {
        let Ok(items) = fs::read_dir(&dir) else {
            continue;
        };
        for item in items.flatten() {
            let path = item.path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            let text = fs::read_to_string(&path).expect("read snapshot");
            let value = parse(&text).expect("valid EDN");
            let forms = value.get("forms").and_then(Value::as_vec).expect("forms");
            for form in forms {
                found.insert(
                    form.get("id")
                        .and_then(Value::as_str)
                        .expect("id")
                        .to_string(),
                );
            }
        }
    }
    found
}

// AC-39 (MU-5, MU-41): `.cs` is a C# source file and the walk finds it.
#[test]
fn mu_41_csharp_files_are_found() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/Demo/Board.cs", "class Board { }\n");
    assert_eq!(
        language_of(Path::new("src/Demo/Board.cs")),
        Some(Language::CSharp)
    );
    assert_eq!(found(root), vec![canonical(root, "src/Demo/Board.cs")]);
}

// AC-39 (MU-6, MU-41, D10): a `.cs` file whose name ends in `Tests.cs` or `Test.cs`, or whose
// path holds a `.Tests` or `.Test` folder, is a test file and no source of a walk.
#[test]
fn mu_41_csharp_test_files_are_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    for name in [
        "src/BoardTests.cs",
        "src/BoardTest.cs",
        "src/Demo.Tests/Board.cs",
        "src/Demo.Test/Board.cs",
    ] {
        write(root, name, "class Board { }\n");
        assert!(is_test_file(&root.join(name)), "{name}");
    }
    write(root, "src/Board.cs", "class Board { }\n");
    assert_eq!(found(root), vec![canonical(root, "src/Board.cs")]);
}

// AC-39 (MU-6, MU-41, D14): a `.cs` file below a folder named `obj` is left out of the walk.
#[test]
fn mu_41_csharp_obj_is_skipped() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(
        root,
        "src/obj/Demo.AssemblyInfo.cs",
        "class Generated { }\n",
    );
    write(root, "src/Demo/Board.cs", "class Board { }\n");
    assert_eq!(found(root), vec![canonical(root, "src/Demo/Board.cs")]);
    assert!(below_obj(&root.join("src/obj/Demo.AssemblyInfo.cs"), root));
    assert!(!below_obj(&root.join("src/Demo/Board.cs"), root));
    // A file whose own name is `obj` is not below a folder named `obj`.
    assert!(!below_obj(&root.join("src/obj"), root));
}

// AC-39 (MU-6, MU-41, D14): the obj rule reads C# files only, so a Python or Go file below `obj`
// stays in the walk.
#[test]
fn mu_41_csharp_obj_rule_leaves_other_languages_alone() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/obj/helper.py", "def helper():\n    return 1\n");
    write(root, "src/obj/main.go", "package main\n\nfunc main() {}\n");
    assert_eq!(
        found(root),
        vec![
            canonical(root, "src/obj/helper.py"),
            canonical(root, "src/obj/main.go"),
        ]
    );
}

// AC-39 (MU-7, MU-41, D14): `--changed` drops a `.cs` file below a folder named `obj`, relative to
// the project root, and keeps the other changed `.cs` files.
#[test]
fn mu_41_csharp_changed_file_below_obj_is_skipped() {
    let dir = project();
    let root = dir.path();
    write(root, "src/Keep.cs", "class Keep { }\n");
    write(root, "src/obj/Gen.cs", "class Gen { }\n");
    git_commit_all(root);
    write(root, "src/Keep.cs", "class Keep { int n = 1; }\n");
    write(root, "src/obj/Gen.cs", "class Gen { int n = 1; }\n");
    let out = run(root, &["--changed", "--scan", "--no-coverage"]);
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
    assert!(
        out.stdout.contains("src/Keep.cs"),
        "stdout:\n{}",
        out.stdout
    );
    assert!(!out.stdout.contains("Gen.cs"), "stdout:\n{}", out.stdout);
}

// AC-39 (MU-41): a private method gives a private form id.
#[test]
fn mu_41_csharp_private_method_has_a_private_form_id() {
    let source =
        "class Board\n{\n    private int Hide(int a)\n    {\n        return a + 1;\n    }\n}\n";
    assert!(private_of(source, 3));
    let entry = entries(source).into_iter().next().expect("one entry");
    assert_eq!(form_id(entry.form_name(), true), "defn-/Hide");
}

// AC-39 (MU-41): a method with no access modifier is public.
#[test]
fn mu_41_csharp_method_without_a_modifier_is_public() {
    let source = "class Board\n{\n    int Show(int a)\n    {\n        return a + 1;\n    }\n}\n";
    assert!(!private_of(source, 3));
    let entry = entries(source).into_iter().next().expect("one entry");
    assert_eq!(form_id(entry.form_name(), false), "defn/Show");
}

// AC-39 (MU-41): the privacy of a constructor reads the header only, so `private Board()` is
// private and `public Board()` is public whatever `own_name` gives for `.ctor`.
#[test]
fn mu_41_csharp_private_constructor_is_private() {
    let source = concat!(
        "class Board\n{\n",
        "    private Board(int size)\n    {\n        _ = size;\n    }\n\n",
        "    public Board()\n    {\n    }\n}\n",
    );
    let found = entries(source);
    let names: Vec<(usize, &str)> = found
        .iter()
        .map(|entry| (entry.start_line, entry.name.as_str()))
        .collect();
    assert_eq!(names, vec![(3, ".ctor"), (8, ".ctor")]);
    assert!(private_of(source, 3));
    assert!(!private_of(source, 8));
}

// AC-39 (MU-34, MU-41): a route entry has an empty declared identifier, so its route label never
// makes it private.
#[test]
fn mu_41_csharp_route_entry_is_public() {
    let source = concat!(
        "app.MapGet(\"/users\", () =>\n",
        "{\n",
        "    return 1;\n",
        "});\n",
    );
    let entry = entries(source).into_iter().next().expect("route entry");
    assert_eq!(entry.name, "GET /users");
    assert_eq!(entry.namespace, "Program");
    assert_eq!(entry.declared.as_deref(), Some(""));
    assert_eq!(entry.declared_name(), "");
    assert!(!is_private(
        Language::CSharp,
        entry.declared_name(),
        source,
        entry.start_line,
        entry.end_line,
    ));
    assert_eq!(form_id(entry.form_name(), false), "defn/GET /users");
}

// AC-39 (MU-33, MU-41): a lambda that a local declaration binds inside a route callback is not
// an entry of its own. crapper reports no entry for it, and the route keeps its label.
#[test]
fn mu_41_csharp_bound_lambda_in_a_route_callback_is_not_an_entry() {
    let source = concat!(
        "app.MapGet(\"/users\", () =>\n",
        "{\n",
        "    Func<int, int> f = x => x + 1;\n",
        "    return f(0);\n",
        "});\n",
    );
    let found = entries(source);
    let names: Vec<&str> = found.iter().map(|entry| entry.name.as_str()).collect();
    assert_eq!(names, ["GET /users"]);
}

// AC-39 (MU-41, MU-34, R94): a mutation run writes the snapshot with the `.ctor`,
// `Board..ctor.Check`, and `operator +` form ids, a second run reads that history back with no
// changed form, and a `--lines` filter on the constructor line selects the `.ctor` form alone.
#[test]
fn mu_41_csharp_snapshot_keeps_dot_ctor_and_operator_names() {
    let dir = project();
    let root = dir.path();
    write(
        root,
        "src/Demo/Board.cs",
        concat!(
            "namespace Demo\n{\n    public class Board\n    {\n",
            "        public static Board operator +(Board a, Board b) =>\n",
            "            new Board(a.GetHashCode() + b.GetHashCode());\n\n",
            "        public Board(int n)\n        {\n",
            "            int Check(int x) => x + 1;\n",
            "            if (n > 0) { }\n",
            "        }\n    }\n}\n",
        ),
    );
    git_commit_all(root);
    let first = run(
        root,
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--test-command",
            "exit 0",
            "src/Demo/Board.cs",
        ],
    );
    assert_eq!(first.code, 3, "stderr:\n{}", first.stderr);
    let ids = snapshot_ids(root);
    for id in ["defn/.ctor", "defn/Board..ctor.Check", "defn/operator +"] {
        assert!(ids.contains(id), "{id} is missing from {ids:?}");
    }

    // The second run reads the history back: no form looks changed, and the lines filter on the
    // `if (n > 0)` line (line 11) selects the sites of the constructor only.
    let second = run(
        root,
        &[
            "--scan",
            "--no-coverage",
            "--lines",
            "11",
            "src/Demo/Board.cs",
        ],
    );
    assert_eq!(second.code, 0, "stderr:\n{}", second.stderr);
    assert!(
        second.stdout.contains("[defn/.ctor]"),
        "stdout:\n{}",
        second.stdout
    );
    assert!(
        !second.stdout.contains("[defn/operator +]"),
        "stdout:\n{}",
        second.stdout
    );
    assert!(
        !second.stdout.contains("[defn/Board..ctor.Check]"),
        "stdout:\n{}",
        second.stdout
    );
    assert!(
        !second.stdout.contains('*'),
        "a form looks changed:\n{}",
        second.stdout
    );
}

// AC-39 (MU-41, R94): a file with no declared namespace keeps the outcomes of its nested
// entries. The namespace of such an entry is empty, and a run still writes a snapshot that a
// second run reads back with no changed form.
#[test]
fn mu_41_csharp_snapshot_keeps_a_nested_entry_of_a_file_without_a_namespace() {
    let dir = project();
    let root = dir.path();
    write(
        root,
        "src/Board.cs",
        concat!(
            "public class Board\n{\n    public void Run(int n)\n    {\n",
            "        int Check(int x) => x + 1;\n",
            "        if (n > 0) { }\n",
            "    }\n}\n",
        ),
    );
    git_commit_all(root);
    let first = run(
        root,
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--test-command",
            "exit 0",
            "src/Board.cs",
        ],
    );
    assert_eq!(first.code, 3, "stderr:\n{}", first.stderr);
    let ids = snapshot_ids(root);
    assert!(
        ids.contains("defn/Board.Run.Check"),
        "the nested form is missing from {ids:?}"
    );
    let second = run(root, &["--scan", "--no-coverage", "src/Board.cs"]);
    assert_eq!(second.code, 0, "stderr:\n{}", second.stderr);
    assert!(
        second.stdout.contains("[defn/Board.Run.Check]"),
        "stdout:\n{}",
        second.stdout
    );
    assert!(
        !second.stdout.contains('*'),
        "a form looks changed:\n{}",
        second.stdout
    );
}

// AC-39 (MU-41, R92): the short help and the long help name C# in their language lists, and the
// two help runs of `parity/coverage.toml` name the fixes `help-short-names-csharp` and
// `help-long-names-csharp` for the difference from the original.
#[test]
fn mu_41_csharp_help_names_the_language() {
    let dir = tempfile::tempdir().unwrap();
    let short = run(dir.path(), &["-h"]);
    assert_eq!(short.code, 0, "stderr:\n{}", short.stderr);
    assert!(short.stdout.contains("C#"), "short help:\n{}", short.stdout);
    assert!(
        short.stdout.contains("coverlet"),
        "short help:\n{}",
        short.stdout
    );
    let long = run(dir.path(), &["--help"]);
    assert_eq!(long.code, 0, "stderr:\n{}", long.stderr);
    assert!(long.stdout.contains("C#"), "long help:\n{}", long.stdout);
    assert!(
        long.stdout.contains("coverlet"),
        "long help:\n{}",
        long.stdout
    );
}
