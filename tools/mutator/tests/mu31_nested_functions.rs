// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! End-to-end checks of MU-31 and MU-32 (AC-26 to AC-28): a mutation site in a nested function
//! belongs to the nested entry. The tests fail on the original, which binds every site of a
//! nested function to the enclosing function, and which has no entry for a nested function.

mod common;

use common::{git_commit_all, project, run, snapshot_text, snapshots, write};

const PYTHON: &str = "def outer(a):\n    def inner(b):\n        return b > 1\n    return a > 2\n";
const RUST: &str = "fn outer(a: i32) -> bool {\n    fn inner(b: i32) -> bool {\n        b > 1\n    }\n    inner(a) && a > 2\n}\n";
const TYPESCRIPT: &str = "function outer(a) {\n  function inner(b) {\n    return b > 1;\n  }\n  const arrow = (c) => c > 2;\n  return a > 3;\n}\n";
const GO: &str = "package demo\n\nfunc Outer(a int) bool {\n\thelper := func(b int) bool { return b > 1 }\n\treturn helper(a) && a > 2\n}\n";
const CLOJURE: &str = "(defn f [x] (letfn [(g [y] (> y 1))] (> (g x) 2)))\n";
const JAVA: &str = "class C {\n  boolean run(int a) {\n    Object o = new Object() { boolean f(int b) { return b > 1; } };\n    Object p = new Object() { boolean f(int b) { return b > 2; } };\n    return a > 3;\n  }\n}\n";

/// The function names in the `[defn/<name>]` and `[defn-/<name>]` tags of a scan, with
/// neighbors that repeat a name merged.
fn scanned_functions(stdout: &str) -> Vec<&str> {
    let mut names: Vec<&str> = stdout
        .lines()
        .filter_map(|line| line.rsplit_once('[')?.1.strip_suffix(']')?.split_once('/'))
        .map(|(_, name)| name)
        .collect();
    names.dedup();
    names
}

fn scan(file: &str, source: &str) -> String {
    let dir = project();
    write(dir.path(), file, source);
    let out = run(dir.path(), &["--scan", "--no-coverage", file]);
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
    out.stdout
}

// AC-26 (MU-31, MU-32): in each of the six languages, a scan gives the sites of a nested
// function to the nested entry and the other sites to the enclosing function.
#[test]
fn mu_31_ac_26_scan_binds_nested_sites_to_the_nested_entry() {
    let cases: [(&str, &str, &[&str]); 6] = [
        ("src/m.py", PYTHON, &["outer.inner", "outer"]),
        ("src/lib.rs", RUST, &["outer.inner", "outer"]),
        (
            "src/m.ts",
            TYPESCRIPT,
            &["outer.inner", "outer.arrow", "outer"],
        ),
        ("src/m.go", GO, &["Outer.helper", "Outer"]),
        ("src/m.clj", CLOJURE, &["f.g", "f"]),
        (
            "src/C.java",
            JAVA,
            &["run.<anon>.f", "run.<anon>.f#2", "run"],
        ),
    ];
    for (file, source, expected) in cases {
        let stdout = scan(file, source);
        assert_eq!(scanned_functions(&stdout), expected, "{file}:\n{stdout}");
    }
}

// AC-27 (MU-31, MU-32): a nested Python function has the sites of its own lines. The snapshot
// holds one form for the nested function, with its two killed sites, and one form for the
// enclosing function, with its one killed site.
#[test]
fn mu_31_ac_27_nested_function_has_its_own_form_in_the_snapshot() {
    let dir = project();
    write(dir.path(), "src/m.py", PYTHON);
    write(
        dir.path(),
        "check.sh",
        "grep -Fq 'return b > 1' src/m.py && grep -Fq 'return a > 2' src/m.py\n",
    );
    git_commit_all(dir.path());
    let out = run(
        dir.path(),
        &[
            "--no-coverage",
            "--max-workers",
            "1",
            "--test-command",
            "sh check.sh",
            "src/m.py",
        ],
    );
    assert_eq!(
        out.code, 0,
        "stderr:\n{}\nstdout:\n{}",
        out.stderr, out.stdout
    );
    let text = snapshot_text(dir.path(), "m.edn");
    for form in ["defn/outer", "defn/outer.inner"] {
        let wanted = format!(":id \"{form}\" :kind \"defn\" :file \"src/m.py\"");
        assert!(text.contains(&wanted), "{wanted} not in\n{text}");
    }
    assert!(
        text.contains(":killed 1 :survived 0 :uncovered 0 :sites 1}"),
        "{text}"
    );
    assert!(
        text.contains(":killed 2 :survived 0 :uncovered 0 :sites 2}"),
        "{text}"
    );
}

// AC-28 (MU-31): names with dots, `<anon>` and `#2` are valid form ids. The snapshot of two runs
// is the same, and the second run reads the first snapshot, so it runs the survivors again and
// no more.
#[test]
fn mu_31_ac_28_nested_form_ids_are_valid_and_stable() {
    let dir = project();
    write(dir.path(), "src/C.java", JAVA);
    git_commit_all(dir.path());
    let args = [
        "--no-coverage",
        "--max-workers",
        "1",
        "--test-command",
        "true",
    ];
    let first = run(dir.path(), &args);
    assert_eq!(first.code, 3, "stderr:\n{}", first.stderr);
    let snapshot = snapshots(dir.path());
    let text = &snapshot["C.edn"];
    for form in ["defn/run", "defn/run.<anon>.f", "defn/run.<anon>.f#2"] {
        assert!(
            text.contains(&format!(":id \"{form}\"")),
            "{form} not in\n{text}"
        );
    }
    let second = run(dir.path(), &args);
    assert_eq!(second.code, 3, "stderr:\n{}", second.stderr);
    assert_eq!(snapshots(dir.path()), snapshot);
    assert_eq!(
        second.stdout.matches("SURVIVED").count(),
        4,
        "{}",
        second.stdout
    );
}
