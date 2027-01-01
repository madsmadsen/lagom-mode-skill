// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! End-to-end tests for the `dryer` binary. Each test runs the compiled CLI in
//! a fresh project directory named `proj` and checks what a user would see.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

const A_PY: &str = "def total_price(items, tax):\n    subtotal = 0\n    for item in items:\n        subtotal += item.price * item.quantity\n    result = subtotal + subtotal * tax\n    result = result + 1\n    return round(result, 2)\n";
const B_PY: &str = "def sum_cost(entries, rate):\n    running = 0\n    for entry in entries:\n        running += entry.cost * entry.count\n    final = running + running * rate\n    return round(final, 2)\n";
const TSX: &str = "export function totalPrice(items: Item[], tax: number): number {\n  let subtotal = 0;\n  for (const item of items) {\n    subtotal += item.price * item.quantity;\n  }\n  const result = subtotal + subtotal * tax;\n  return result;\n}\n";
const TS: &str = "export function sumCost(entries: Item[], rate: number): number {\n  let running = 0;\n  for (const entry of entries) {\n    running += entry.cost * entry.count;\n  }\n  const final = running + running * rate;\n  return final;\n}\n";
const JAVA: &str = "class Totals {\n    int totalPrice(int[] items, int tax) {\n        int subtotal = 0;\n        for (int item : items) {\n            subtotal += item * tax;\n        }\n        int result = subtotal + subtotal * tax;\n        result = result + 1;\n        return result;\n    }\n}\n";
const JSX_A: &str = "export function totalPrice(items, tax) {\n  let subtotal = 0;\n  for (const item of items) {\n    subtotal += item.price * item.quantity;\n  }\n  const result = subtotal + subtotal * tax;\n  return <span>{result}</span>;\n}\n";
const JSX_B: &str = "export function sumCost(entries, rate) {\n  let running = 0;\n  for (const entry of entries) {\n    running += entry.cost * entry.count;\n  }\n  const final = running + running * rate;\n  tally = tally + 1;\n  return <span>{final}</span>;\n}\n";

const RUST_A: &str = "pub fn invoice_total(orders: &[Order]) -> u64 {\n    let mut sum: u64 = 0;\n    let mut count: u64 = 0;\n    for order in orders {\n        if order.paid && order.domestic {\n            count = count + 1;\n            sum = sum + order.amount;\n        }\n    }\n    let tax = sum / 10;\n    sum + tax + count\n}\n";
const RUST_B: &str = "pub fn receipt_total(orders: &[Order]) -> u64 {\n    let mut sum: u64 = 0;\n    let mut count: u64 = 0;\n    for order in orders {\n        if order.paid && order.domestic {\n            count = count + 1;\n            sum = sum + order.amount;\n        }\n    }\n    let tax = sum / 10;\n    let fee = count * 2;\n    sum + tax + count + fee\n}\n";

const PAIR_BLOCK: &str = "DUPLICATE score=0.86\n  a.py:1-7\n  b.py:1-6\n";
const NO_CANDIDATES: &str = "No duplicate candidates found.\n";
const NO_SOURCES: &str = "No source files to analyze.\n";
const PAIR_EDN: &str = "{:candidates [\n {:score 0.857142857143\n  :language \"python\"\n  :left {:file \"a.py\", :start-line 1, :end-line 7}\n  :right {:file \"b.py\", :start-line 1, :end-line 6}\n  :left-nodes 84\n  :right-nodes 71}\n]}\n";

struct Project {
    _dir: tempfile::TempDir,
    root: PathBuf,
}

impl Project {
    fn new() -> Self {
        let dir = tempfile::tempdir().expect("create tempdir");
        let root = dir.path().join("proj");
        fs::create_dir(&root).expect("create proj dir");
        Self { _dir: dir, root }
    }

    fn write(&self, rel: &str, content: &str) -> &Self {
        let path = self.root.join(rel);
        fs::create_dir_all(path.parent().expect("fixture has a parent")).expect("create dirs");
        fs::write(&path, content).expect("write fixture");
        self
    }

    fn run(&self, args: &[&str]) -> Output {
        Command::new(env!("CARGO_BIN_EXE_dryer"))
            .current_dir(&self.root)
            .args(args)
            .output()
            .expect("run dryer")
    }

    /// Runs dryer with `dir` first on `PATH`, which fakes the Git program.
    fn run_with_path(&self, args: &[&str], dir: &std::path::Path) -> Output {
        let path = format!(
            "{}:{}",
            dir.display(),
            std::env::var("PATH").unwrap_or_default()
        );
        Command::new(env!("CARGO_BIN_EXE_dryer"))
            .current_dir(&self.root)
            .env("PATH", path)
            .args(args)
            .output()
            .expect("run dryer")
    }

    fn git(&self, args: &[&str]) {
        let out = Command::new("git")
            .current_dir(&self.root)
            .args(["-c", "commit.gpgsign=false"])
            .args(args)
            .output()
            .expect("run git");
        assert!(
            out.status.success(),
            "git {args:?} failed: {}",
            String::from_utf8_lossy(&out.stderr)
        );
    }

    fn canonical_root(&self) -> PathBuf {
        fs::canonicalize(&self.root).expect("canonicalize project root")
    }
}

fn text_of(out: &Output) -> String {
    String::from_utf8(out.stdout.clone()).expect("stdout is utf8")
}

fn stderr_of(out: &Output) -> String {
    String::from_utf8(out.stderr.clone()).expect("stderr is utf8")
}

// DR-1
#[test]
fn dr1_help_prints_usage_and_exits_0() {
    let project = Project::new();
    let out = project.run(&["--help"]);
    assert_eq!(out.status.code(), Some(0));
    assert!(text_of(&out).starts_with("Usage: dryer"));
}

// DR-13, AC-3
#[test]
fn dr13_unknown_format_exits_2() {
    let project = Project::new();
    let out = project.run(&["--format", "xml"]);
    assert_eq!(out.status.code(), Some(2));
    assert_eq!(stderr_of(&out), "Unknown format: xml\n");
}

// DR-13, AC-3
#[test]
fn dr13_unknown_option_exits_1() {
    let project = Project::new();
    let out = project.run(&["--nope"]);
    assert_eq!(out.status.code(), Some(1));
    assert!(stderr_of(&out).starts_with("Unknown option: --nope"));
}

// DR-13, AC-3
#[test]
fn dr13_threshold_without_value_exits_1() {
    let project = Project::new();
    let out = project.run(&["--threshold"]);
    assert_eq!(out.status.code(), Some(1));
}

// DR-2, AC-6
#[test]
fn dr2_rejected_flag_forms_exit_1() {
    let project = Project::new();
    project.write("a.py", A_PY);
    let cases: [&[&str]; 6] = [
        &["--threshold", "abc"],
        &["--min-lines", "-1"],
        &["--min-lines", "2.5"],
        &["--min-nodes"],
        &["--root"],
        &["--bogus"],
    ];
    for args in cases {
        let out = project.run(args);
        assert_eq!(out.status.code(), Some(1), "args {args:?}");
    }
}

// DR-3, DR-4
#[test]
fn dr3_dr4_text_report_and_snapshot_match_edn_stdout() {
    let project = Project::new();
    project.write("a.py", A_PY).write("b.py", B_PY);

    let text = project.run(&[]);
    assert_eq!(text.status.code(), Some(0));
    assert_eq!(text_of(&text), PAIR_BLOCK);
    let expected_last = format!(
        "Wrote {}/.metrics/dry.edn",
        project.canonical_root().display()
    );
    assert_eq!(
        stderr_of(&text).lines().last(),
        Some(expected_last.as_str())
    );

    let edn = project.run(&["--edn"]);
    assert_eq!(edn.status.code(), Some(0));
    assert_eq!(text_of(&edn), PAIR_EDN);
    let snapshot = fs::read(project.root.join(".metrics/dry.edn")).expect("read snapshot");
    assert_eq!(edn.stdout, snapshot);
}

// DR-12, AC-5
#[test]
fn dr12_threshold_controls_which_pairs_are_reported() {
    let project = Project::new();
    project.write("a.py", A_PY).write("b.py", B_PY);

    let low = project.run(&["--threshold", "0.8"]);
    assert_eq!(text_of(&low), PAIR_BLOCK);

    let high = project.run(&["--threshold", "0.9"]);
    assert_eq!(text_of(&high), NO_CANDIDATES);
}

// DR-12, AC-5
#[test]
fn dr12_min_lines_keeps_form_with_exactly_that_many_lines() {
    // b.py has exactly 6 lines and a.py has 7.
    let project = Project::new();
    project.write("a.py", A_PY).write("b.py", B_PY);

    let at_limit = project.run(&["--min-lines", "6"]);
    assert_eq!(text_of(&at_limit), PAIR_BLOCK);

    let over_limit = project.run(&["--min-lines", "7"]);
    assert_eq!(text_of(&over_limit), NO_CANDIDATES);
}

// DR-12, AC-5
#[test]
fn dr12_min_nodes_keeps_form_with_exactly_that_many_nodes() {
    // b.py has exactly 71 normalized nodes (`:right-nodes 71` in the EDN).
    let project = Project::new();
    project.write("a.py", A_PY).write("b.py", B_PY);

    let at_limit = project.run(&["--min-nodes", "71"]);
    assert_eq!(text_of(&at_limit), PAIR_BLOCK);

    let over_limit = project.run(&["--min-nodes", "72"]);
    assert_eq!(text_of(&over_limit), NO_CANDIDATES);
}

// DR-6
#[test]
fn dr6_skipped_directories_are_not_compared() {
    let project = Project::new();
    for dir in ["node_modules", "vendor", "target", "test", "spec"] {
        project
            .write(&format!("{dir}/a.py"), A_PY)
            .write(&format!("{dir}/b.py"), B_PY);
    }
    project.write("src/a.py", A_PY).write("src/b.py", B_PY);

    let out = project.run(&[]);
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=0.86\n  src/a.py:1-7\n  src/b.py:1-6\n"
    );
}

// DR-5, DR-14
#[test]
fn dr5_unknown_extensions_are_ignored() {
    let project = Project::new();
    project
        .write("a.txt", A_PY)
        .write("b.txt", B_PY)
        .write("c.rb", A_PY)
        .write("d.rb", B_PY)
        .write("e.d.ts", TS)
        .write("f.d.ts", TS);

    let out = project.run(&[]);
    assert_eq!(text_of(&out), NO_SOURCES);
}

// DR-14, AC-11, AC-9: the test of fix js-read-as-typescript in parity/fixes.toml.
// The original prints "No source files to analyze." here.
#[test]
fn dr14_jsx_only_project_reports_the_pair() {
    let project = Project::new();
    project
        .write("src/a.jsx", JSX_A)
        .write("src/b.jsx", JSX_B)
        .write("src/a.test.jsx", JSX_A);

    let out = project.run(&["--threshold", "0.8"]);
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=0.85\n  src/a.jsx:1-8\n  src/b.jsx:1-9\n"
    );
    let high = project.run(&["--threshold", "0.9"]);
    assert_eq!(text_of(&high), NO_CANDIDATES);
    let edn = project.run(&["--edn", "--threshold", "0.8"]);
    assert!(text_of(&edn).contains(":language \"typescript\""));
}

// DR-14, AC-11, AC-9: the test of fixes help-long-names-javascript and
// help-short-names-javascript in parity/fixes.toml. The help text of the
// original does not name JavaScript.
#[test]
fn dr14_help_names_javascript() {
    let project = Project::new();
    for flag in ["--help", "-h"] {
        let out = project.run(&[flag]);
        let text = text_of(&out);
        assert!(
            text.contains("JavaScript (.js .jsx .mjs .cjs)"),
            "{flag}: {text}"
        );
    }
}

// DR-14
#[test]
fn dr14_each_javascript_extension_is_scanned() {
    let a_js = JSX_A.replace("<span>{result}</span>", "result");
    let b_js = JSX_B.replace("<span>{final}</span>", "final");
    for ext in ["js", "mjs", "cjs"] {
        let project = Project::new();
        project
            .write(&format!("a.{ext}"), &a_js)
            .write(&format!("b.{ext}"), &b_js);

        let out = project.run(&["--threshold", "0.5"]);
        let text = text_of(&out);
        assert!(text.starts_with("DUPLICATE score="), "{ext}: {text}");
        assert_ne!(text, NO_SOURCES, "{ext}");
    }
}

// DR-5
#[test]
fn dr5_tsx_and_ts_are_compared_as_typescript() {
    let project = Project::new();
    project.write("a.tsx", TSX).write("b.ts", TS);

    let edn = project.run(&["--edn"]);
    assert_eq!(
        text_of(&edn),
        "{:candidates [\n {:score 1.0\n  :language \"typescript\"\n  :left {:file \"a.tsx\", :start-line 1, :end-line 8}\n  :right {:file \"b.ts\", :start-line 1, :end-line 8}\n  :left-nodes 86\n  :right-nodes 86}\n]}\n"
    );
}

// DR-7, AC-4
#[test]
fn dr7_changed_compares_only_changed_files() {
    let project = Project::new();
    project.write("p.py", A_PY).write("q.py", B_PY);
    project.git(&["init", "-q"]);
    project.git(&["add", "-A"]);
    project.git(&[
        "-c",
        "user.email=a@b",
        "-c",
        "user.name=n",
        "commit",
        "-qm",
        "base",
    ]);

    // p.py is modified, r.py is staged, s.py is untracked; q.py is unchanged.
    project.write("p.py", &format!("{A_PY}# edit\n"));
    project.write("r.py", A_PY);
    project.git(&["add", "r.py"]);
    project.write("s.py", B_PY);

    let out = project.run(&["--changed"]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=1.00\n  p.py:1-7\n  r.py:1-7\n\nDUPLICATE score=0.86\n  p.py:1-7\n  s.py:1-6\n\nDUPLICATE score=0.86\n  r.py:1-7\n  s.py:1-6\n"
    );
}

// DR-7, AC-4
#[test]
fn dr7_changed_outside_git_exits_128() {
    let project = Project::new();
    project.write("p.py", A_PY);

    let out = project.run(&["--changed"]);
    assert_eq!(out.status.code(), Some(128));
    assert!(!stderr_of(&out).is_empty());
}

// DR-NFR-1, AC-7
#[test]
fn dr_nfr_1_repeated_runs_write_identical_snapshot() {
    let project = Project::new();
    project.write("a.py", A_PY).write("b.py", B_PY);

    project.run(&[]);
    let first = fs::read(project.root.join(".metrics/dry.edn")).expect("read first snapshot");
    project.run(&[]);
    let second = fs::read(project.root.join(".metrics/dry.edn")).expect("read second snapshot");
    assert_eq!(first, second);
}

// DR-10
#[test]
fn dr10_python_function_and_java_method_are_not_paired() {
    let project = Project::new();
    project.write("a.py", A_PY).write("Totals.java", JAVA);

    let out = project.run(&["--threshold", "0.1"]);
    assert_eq!(text_of(&out), NO_CANDIDATES);
}

// DR-16, AC-13: the test of fix unreadable-file-warns-and-continues in
// parity/fixes.toml. A source file that dryer cannot read gives one warning on
// stderr, and the other files still fill the report. The original stops with a
// Python traceback and reports nothing.
#[test]
fn dr16_unreadable_file_warns_and_the_scan_goes_on() {
    let project = Project::new();
    project.write("a.py", A_PY).write("b.py", B_PY);
    std::os::unix::fs::symlink("/nonexistent/target.py", project.root.join("locked.py"))
        .expect("create broken symlink");

    let out = project.run(&[]);
    assert_eq!(out.status.code(), Some(0));
    assert_eq!(text_of(&out), PAIR_BLOCK);
    let err = stderr_of(&out);
    assert!(err.starts_with("dryer: locked.py: "), "stderr was {err:?}");
    assert_eq!(
        err.lines()
            .filter(|line| line.starts_with("dryer: "))
            .count(),
        1
    );
    // DR-16: the snapshot covers the two files that the port could read and
    // does not name the file that it could not read.
    let snapshot =
        fs::read_to_string(project.root.join(".metrics/dry.edn")).expect("read snapshot");
    assert!(
        snapshot.contains(":file \"a.py\""),
        "snapshot was {snapshot:?}"
    );
    assert!(
        snapshot.contains(":file \"b.py\""),
        "snapshot was {snapshot:?}"
    );
    assert!(!snapshot.contains("locked.py"), "snapshot was {snapshot:?}");
}

// DR-15, AC-9: the test of fix rust-test-code-left-out in parity/fixes.toml. The original
// compares functions in a module with #[cfg(test)] that is not named tests, so it reports this pair.
#[test]
fn dr15_cfg_test_module_functions_are_not_compared() {
    let in_test_module = |body: &str| format!("#[cfg(test)]\nmod unit_tests {{\n{body}}}\n");
    let project = Project::new();
    project
        .write("src/a.rs", &in_test_module(RUST_A))
        .write("src/b.rs", &in_test_module(RUST_B));
    let out = project.run(&["--threshold", "0.8"]);
    assert_eq!(text_of(&out), NO_CANDIDATES);

    let production = Project::new();
    production
        .write("src/a.rs", RUST_A)
        .write("src/b.rs", RUST_B);
    let out = production.run(&["--threshold", "0.8"]);
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=0.86\n  src/a.rs:1-12\n  src/b.rs:1-13\n"
    );
}

// DR-13: a Git process that a signal kills gives the exit status of the
// original, which is 256 minus the signal number. A fake `git` kills itself
// with signal 9 and then with signal 15.
#[cfg(unix)]
#[test]
fn dr13_a_git_process_killed_by_a_signal_gives_256_minus_the_signal() {
    use std::os::unix::fs::PermissionsExt;

    for (signal, expected) in [(9, 247), (15, 241)] {
        let project = Project::new();
        project.write("a.py", A_PY);
        let bin = project.root.join("fakebin");
        fs::create_dir_all(&bin).expect("create fake bin dir");
        let script = bin.join("git");
        fs::write(&script, format!("#!/bin/sh\nkill -{signal} $$\n")).expect("write fake git");
        fs::set_permissions(&script, fs::Permissions::from_mode(0o755)).expect("chmod fake git");

        let out = project.run_with_path(&["--changed"], &bin);
        assert_eq!(
            out.status.code(),
            Some(expected),
            "signal {signal}: status {:?}, stderr {:?}",
            out.status,
            stderr_of(&out)
        );
    }
}

/// The path and the text of one source file of a parity fixture.
macro_rules! fixture_file {
    ($dir:literal, $file:literal) => {
        (
            concat!("src/", $file),
            include_str!(concat!("../parity/fixtures/", $dir, "/src/", $file)),
        )
    };
}

/// The text report of a run with `--threshold 0.6` on a project that holds `files`.
fn report_at_0_6(files: &[(&str, &str)]) -> String {
    let project = Project::new();
    for (path, text) in files {
        project.write(path, text);
    }
    text_of(&project.run(&["--threshold", "0.6"]))
}

// DR-17: fix nested-python-function-own-form. A function inside a function pairs with a top-level
// function. The original prints No duplicate candidates found.
#[test]
fn dr17_a_named_nested_python_function_is_compared() {
    let report = report_at_0_6(&[
        fixture_file!("nested-python", "a.py"),
        fixture_file!("nested-python", "b.py"),
    ]);
    assert_eq!(
        report,
        "DUPLICATE score=0.71\n  src/a.py:2-9\n  src/b.py:1-6\n"
    );
}

// DR-17: fix nested-rust-fn-own-form. A fn item inside a function pairs with a top-level function.
#[test]
fn dr17_a_nested_rust_fn_is_compared() {
    let report = report_at_0_6(&[
        fixture_file!("nested-rust", "a.rs"),
        fixture_file!("nested-rust", "b.rs"),
    ]);
    assert_eq!(
        report,
        "DUPLICATE score=0.68\n  src/a.rs:2-15\n  src/b.rs:1-12\n"
    );
}

// DR-17: fix nested-typescript-function-own-form. An arrow function that a name binds inside a
// function pairs with a top-level function. The callback in the same function does not.
#[test]
fn dr17_a_named_nested_typescript_arrow_function_is_compared() {
    let report = report_at_0_6(&[
        fixture_file!("nested-typescript", "a.ts"),
        fixture_file!("nested-typescript", "b.ts"),
    ]);
    assert_eq!(
        report,
        "DUPLICATE score=0.62\n  src/a.ts:2-11\n  src/b.ts:1-8\n"
    );
}

// DR-17: fix nested-java-method-own-form. A method of a local class pairs with a method. The
// lambda in the same method does not.
#[test]
fn dr17_a_method_of_a_local_java_class_is_compared() {
    let report = report_at_0_6(&[
        fixture_file!("nested-java", "A.java"),
        fixture_file!("nested-java", "B.java"),
    ]);
    assert_eq!(
        report,
        "DUPLICATE score=0.67\n  src/A.java:4-13\n  src/B.java:2-9\n"
    );
}

// DR-17: fix nested-go-function-literal-own-form. A function literal that a name binds inside a
// function pairs with a function. The goroutine literal in the same function does not.
#[test]
fn dr17_a_named_go_function_literal_is_compared() {
    let report = report_at_0_6(&[
        fixture_file!("nested-go", "a.go"),
        fixture_file!("nested-go", "b.go"),
    ]);
    assert_eq!(
        report,
        "DUPLICATE score=0.61\n  src/a.go:4-13\n  src/b.go:3-10\n"
    );
}

// DR-17: fix nested-clojure-function-own-form. A letfn binding inside a defn pairs with a defn.
// The anonymous fn in the same defn does not.
#[test]
fn dr17_a_letfn_binding_is_compared() {
    let report = report_at_0_6(&[
        fixture_file!("nested-clojure", "a.clj"),
        fixture_file!("nested-clojure", "b.clj"),
    ]);
    assert_eq!(
        report,
        "DUPLICATE score=0.68\n  src/a.clj:4-9\n  src/b.clj:3-7\n"
    );
}

// DR-18: fix contained-forms-do-not-pair. A method of a class inside a function scores 0.87 with
// that function in the original. The function holds the method, so the port reports no pair.
#[test]
fn dr18_a_method_does_not_pair_with_the_function_that_holds_it() {
    let report = report_at_0_6(&[fixture_file!("contained-python", "a.py")]);
    assert_eq!(report, NO_CANDIDATES);
}

// DR-19: fix nullish-assignment-operator. The port keeps `??=`, so a function that holds it no
// longer pairs with one that holds the dropped `&&=`. The original drops both tokens and prints
// the pair at score 1.00.
#[test]
fn dr19_nullish_assignment_breaks_the_identical_pair() {
    let project = Project::new();
    project
        .write(
            "src/a.ts",
            include_str!("../parity/fixtures/nullish-assign/src/a.ts.txt"),
        )
        .write(
            "src/b.ts",
            include_str!("../parity/fixtures/nullish-assign/src/b.ts.txt"),
        );
    let out = project.run(&[
        "--threshold",
        "1.0",
        "--min-lines",
        "3",
        "--min-nodes",
        "10",
    ]);
    assert_eq!(text_of(&out), NO_CANDIDATES);
}

// DR-20: fix csharp-forms. The port reads .cs files and reports the pair of two C# methods.
// The original prints No source files to analyze.
#[test]
fn dr20_csharp_pair_is_reported() {
    let project = Project::new();
    project
        .write(
            "src/a.cs",
            include_str!("../parity/fixtures/csharp/src/a.cs.txt"),
        )
        .write(
            "src/b.cs",
            include_str!("../parity/fixtures/csharp/src/b.cs.txt"),
        );
    let out = project.run(&[]);
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=1.00\n  src/a.cs:3-12\n  src/b.cs:3-12\n"
    );
}

// DR-20: fixes help-long-names-csharp and help-short-names-csharp. The help text of the
// original does not name C#.
#[test]
fn dr20_help_names_csharp() {
    let project = Project::new();
    for flag in ["--help", "-h"] {
        let out = project.run(&[flag]);
        let text = text_of(&out);
        assert!(text.contains("C# (.cs)"), "{flag}: {text}");
    }
}

// DR-21: fix blood-forms. Two Blood functions that differ only in local names, literals, and
// field names score 1.00, while a different called function name breaks the identical pair.
#[test]
fn dr21_blood_pair_and_called_name() {
    let project = Project::new();
    project
        .write(
            "src/a.blood",
            "fn alpha(l: Line) -> u64 {\n    let base = l.qty * 3\n    let kept = l.items.filter(|x| x.qty > base)\n    let count = kept.count()\n    count + 1\n}\n",
        )
        .write(
            "src/b.blood",
            "fn alpha(o: Line) -> u64 {\n    let start = o.price * 7\n    let kept = o.rows.filter(|y| y.price > start)\n    let count = kept.count()\n    count + 2\n}\n",
        );
    let out = project.run(&[
        "--threshold",
        "1.0",
        "--min-lines",
        "3",
        "--min-nodes",
        "10",
    ]);
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=1.00\n  src/a.blood:1-6\n  src/b.blood:1-6\n"
    );

    let changed = Project::new();
    changed
        .write(
            "src/a.blood",
            "fn alpha(xs: List<u64>) -> u64 {\n    xs.filter(|x| x > 0)\n}\n",
        )
        .write(
            "src/b.blood",
            "fn alpha(xs: List<u64>) -> u64 {\n    xs.map(|x| x > 0)\n}\n",
        );
    let out = changed.run(&["--threshold", "1.0", "--min-lines", "3", "--min-nodes", "5"]);
    assert_eq!(text_of(&out), NO_CANDIDATES);
}

// DR-21: fixes help-long-names-blood and help-short-names-blood. The help text names Blood
// and lists the `.blood` extension.
#[test]
fn dr21_help_names_blood() {
    let project = Project::new();
    for flag in ["--help", "-h"] {
        let out = project.run(&[flag]);
        let text = text_of(&out);
        assert!(text.contains("Blood (.blood)"), "{flag}: {text}");
    }
}

// DR-20: a .cs file below a folder named obj is not compared, and a Python file there is.
#[test]
fn dr20_csharp_obj_files_are_left_out() {
    let project = Project::new();
    project
        .write(
            "src/obj/a.cs",
            include_str!("../parity/fixtures/csharp/src/a.cs.txt"),
        )
        .write(
            "src/obj/b.cs",
            include_str!("../parity/fixtures/csharp/src/b.cs.txt"),
        )
        .write("src/a.py", A_PY)
        .write("src/b.py", B_PY);
    let out = project.run(&[]);
    assert_eq!(
        text_of(&out),
        "DUPLICATE score=0.86\n  src/a.py:1-7\n  src/b.py:1-6\n"
    );
}

// DR-22, fixes version-option: --version is the only argument. It prints the version from
// Cargo.toml and a line end on stdout, prints nothing on stderr, and exits 0.
#[test]
fn dr22_version_only_argument_prints_version_and_exits_zero() {
    let project = Project::new();
    let out = project.run(&["--version"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(
        text_of(&out),
        format!("dryer {} (rust)\n", env!("CARGO_PKG_VERSION"))
    );
    assert_eq!(stderr_of(&out), "");
}

// DR-22: --version as the only argument writes no file.
#[test]
fn dr22_version_only_argument_writes_no_file() {
    let project = Project::new();
    let before = root_entries(&project.root);
    let out = project.run(&["--version"]);
    assert_eq!(out.status.code(), Some(0), "stderr: {}", stderr_of(&out));
    assert_eq!(root_entries(&project.root), before);
}

fn root_entries(root: &std::path::Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(root)
        .expect("read project root")
        .map(|entry| {
            entry
                .expect("dir entry")
                .file_name()
                .to_string_lossy()
                .into_owned()
        })
        .collect();
    names.sort();
    names
}

// DR-22: with another argument next to --version, the behavior of today stays: unknown option.
#[test]
fn dr22_version_with_another_argument_keeps_today_behavior() {
    let project = Project::new();
    let out = project.run(&["--version", "--threshold", "0.8"]);
    assert_eq!(out.status.code(), Some(1));
    assert_eq!(text_of(&out), "");
    assert!(
        stderr_of(&out).starts_with("Unknown option: --version"),
        "stderr was: {}",
        stderr_of(&out)
    );
}

// DR-22, fixes help-long-lists-version-option and help-short-lists-version-option:
// the help text lists --version.
#[test]
fn dr22_help_lists_version_option() {
    let project = Project::new();
    for flag in ["--help", "-h"] {
        let out = project.run(&[flag]);
        assert_eq!(out.status.code(), Some(0), "{flag}: {}", stderr_of(&out));
        assert!(
            text_of(&out).contains("  --version                     Print the version and exit."),
            "{flag}: {}",
            text_of(&out)
        );
    }
}
