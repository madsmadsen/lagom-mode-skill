// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! One test for each entry of `parity/fixes.toml` (CR-PB-4, AC-12).
//!
//! Each fix has a run `fix-<id>` in `parity/coverage.toml`. The original at the
//! pinned commit recorded its output for that run in `parity/recorded/`. A test
//! states one property of the fixed behavior. The property is false for the
//! recorded output of the original and true for the output of the port. The
//! tests need no Python.
//!
//! One test, `cr_18_ac_27_fixtures_print_install_commands_and_restore_manifest_bytes`,
//! is the AC-27 matrix. It reads no recording. It runs the port on the four
//! install fixtures and checks the install command, the coverage, and that each
//! manifest byte and lockfile presence came back as it was (CR-18, AC-27).

#[allow(dead_code)]
mod common;

use common::{assert_no_snapshot, crapper_in, exit_code, stderr, write_file, CHOOSE_SOURCE};
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

struct Outcome {
    code: i32,
    stdout: String,
    stderr: String,
}

fn parity_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("parity")
}

fn run_table(fix: &str) -> toml::Value {
    let source =
        fs::read_to_string(parity_dir().join("coverage.toml")).expect("read coverage.toml");
    let table: toml::Table = toml::from_str(&source).expect("parse coverage.toml");
    let run_id = format!("fix-{fix}");
    table["run"]
        .as_array()
        .expect("coverage.toml has runs")
        .iter()
        .find(|run| run["id"].as_str() == Some(&run_id))
        .unwrap_or_else(|| panic!("{run_id} is not in coverage.toml"))
        .clone()
}

fn strings(run: &toml::Value, key: &str) -> Vec<String> {
    run.get(key)
        .and_then(toml::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(toml::Value::as_str)
                .map(String::from)
                .collect()
        })
        .unwrap_or_default()
}

fn copy_dir(from: &Path, to: &Path) {
    fs::create_dir_all(to).expect("create dir");
    for entry in fs::read_dir(from).expect("read dir") {
        let entry = entry.expect("dir entry");
        let target = to.join(entry.file_name());
        if entry.file_type().expect("file type").is_dir() {
            copy_dir(&entry.path(), &target);
        } else {
            fs::copy(entry.path(), target).expect("copy file");
        }
    }
}

fn setup(commands: &[String], project: &Path) {
    for command in commands {
        let status = Command::new("sh")
            .arg("-c")
            .arg(command)
            .current_dir(project)
            .env("GIT_AUTHOR_NAME", "parity")
            .env("GIT_AUTHOR_EMAIL", "parity@example.invalid")
            .env("GIT_COMMITTER_NAME", "parity")
            .env("GIT_COMMITTER_EMAIL", "parity@example.invalid")
            .status()
            .expect("setup starts");
        assert!(status.success(), "setup `{command}` failed");
    }
}

fn stubbed_path(project: &Path) -> OsString {
    let mut paths = vec![project.join(".stubs")];
    paths.extend(std::env::split_paths(
        &std::env::var_os("PATH").unwrap_or_default(),
    ));
    std::env::join_paths(paths).expect("PATH entries have no separator")
}

fn produced(fix: &str) -> Outcome {
    let run = run_table(fix);
    let temp = tempfile::tempdir().expect("tempdir");
    let project = temp.path().join("project");
    let fixture = run["fixture"].as_str().expect("run has a fixture");
    copy_dir(&parity_dir().join("fixtures").join(fixture), &project);
    setup(&strings(&run, "setup"), &project);
    let mut command = Command::new(env!("CARGO_BIN_EXE_crapper"));
    command
        .args(strings(&run, "args"))
        .current_dir(&project)
        .env("PATH", stubbed_path(&project));
    for entry in strings(&run, "env") {
        let (name, value) = entry.split_once('=').expect("env entry is NAME=VALUE");
        command.env(name, value.replace("{project}", &project.to_string_lossy()));
    }
    let done = command.output().expect("crapper runs");
    Outcome {
        code: done.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
    }
}

fn recorded(fix: &str) -> Outcome {
    let dir = parity_dir().join("recorded").join(format!("fix-{fix}"));
    let code = fs::read_to_string(dir.join("exit.txt")).expect("recorded exit.txt");
    let stderr = match fs::read_to_string(dir.join("stderr.txt")) {
        Ok(text) => text,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(error) => panic!("recorded stderr.txt of fix-{fix}: {error}"),
    };
    Outcome {
        code: code.trim().parse().expect("exit.txt holds a number"),
        stdout: fs::read_to_string(dir.join("stdout.txt")).expect("recorded stdout.txt"),
        stderr,
    }
}

/// `holds` is false for the recorded original and true for the port.
fn check(fix: &str, holds: impl Fn(&Outcome) -> bool) {
    assert!(
        !holds(&recorded(fix)),
        "{fix}: the property holds for the recorded original"
    );
    let port = produced(fix);
    assert!(
        holds(&port),
        "{fix}: the property fails for the port (exit {}):\n{}",
        port.code,
        port.stdout
    );
}

fn row_of<'a>(outcome: &'a Outcome, name: &str) -> Option<&'a str> {
    outcome
        .stdout
        .lines()
        .find(|line| line.split_whitespace().next() == Some(name))
}

fn has_coverage(outcome: &Outcome, name: &str, coverage: &str) -> bool {
    outcome.code == 0
        && row_of(outcome, name).is_some_and(|row| row.split_whitespace().any(|c| c == coverage))
}

// fix: vitest-package-manager (CR-18, AC-27). On the pnpm fixture, `big` has coverage 100.0.
#[test]
fn fix_vitest_package_manager_installs_with_pnpm_on_a_pnpm_project() {
    check("vitest-package-manager", |out| {
        has_coverage(out, "big", "100.0%")
    });
}

const INSTALL_MANIFESTS: &[&str] = &[
    "package.json",
    "package-lock.json",
    "npm-shrinkwrap.json",
    "pnpm-lock.yaml",
    "yarn.lock",
    "bun.lockb",
    "bun.lock",
];

fn install_manifest_bytes(project: &Path) -> Vec<Option<Vec<u8>>> {
    INSTALL_MANIFESTS
        .iter()
        .map(|name| {
            let path = project.join(name);
            path.is_file()
                .then(|| fs::read(path).expect("read manifest"))
        })
        .collect()
}

fn assert_fixture_install(fixture: &str, command: &str) {
    let temp = tempfile::tempdir().expect("tempdir");
    let project = temp.path().join("project");
    copy_dir(&parity_dir().join("fixtures").join(fixture), &project);
    let before = install_manifest_bytes(&project);
    assert!(!project.join("node_modules/@vitest/coverage-v8").exists());
    let done = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .current_dir(&project)
        .env("PATH", stubbed_path(&project))
        .output()
        .expect("crapper runs");
    let stderr = String::from_utf8_lossy(&done.stderr);
    assert!(
        stderr.contains(&format!(") {command}\n")),
        "{fixture}: install command missing from stderr:\n{stderr}"
    );
    let outcome = Outcome {
        code: done.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
    };
    assert!(
        has_coverage(&outcome, "big", "100.0%"),
        "{fixture}: coverage run failed:\n{}\n{stderr}",
        outcome.stdout
    );
    assert_eq!(
        install_manifest_bytes(&project),
        before,
        "{fixture}: manifest bytes or lockfile presence changed"
    );
}

// CR-18, AC-27: each manager command reaches stderr and restores existing and new lockfiles.
#[test]
fn cr_18_ac_27_fixtures_print_install_commands_and_restore_manifest_bytes() {
    for (fixture, manager_args) in [
        ("vitest-yarn", "yarn add -D --no-lockfile"),
        ("vitest-bun", "bun add -d --no-save"),
        ("vitest-package-manager-field", "pnpm add -D --no-lockfile"),
        ("vitest-pnpm", "pnpm add -D --no-lockfile"),
    ] {
        assert_fixture_install(
            fixture,
            &format!("{manager_args} --ignore-scripts @vitest/coverage-v8@2.1.9"),
        );
    }
}

// fix: vitest-npm-lockfile (CR-19, AC-28). npm keeps the locked semver, so the stub run covers `big` fully.
#[test]
fn fix_vitest_npm_lockfile_keeps_the_locked_dependency_version() {
    check("vitest-npm-lockfile", |out| {
        has_coverage(out, "big", "100.0%")
    });
}

// fix: vitest-untrusted-install (CR-23, AC-32). A file: version is not pinned and no install script runs.
#[test]
fn fix_vitest_untrusted_install_ignores_a_bad_version_and_install_scripts() {
    check("vitest-untrusted-install", |out| {
        has_coverage(out, "big", "100.0%")
    });
}

// fix: git-env (CR-20, AC-29). With GIT_DIR set to another repository, --changed still reads the project.
#[test]
fn fix_git_env_changed_ignores_git_variables_of_another_repository() {
    check("git-env", |out| {
        out.code == 0 && row_of(out, "staged_extra").is_some() && row_of(out, "unchanged").is_none()
    });
}

// fix: ts-shapes (CR-21, AC-30). The file of issue 20 gives seven entries.
#[test]
fn fix_ts_shapes_gives_seven_entries_for_the_file_of_issue_20() {
    check("ts-shapes", |out| {
        [
            "plain",
            "viaVar",
            "objectMethod",
            "method",
            "field",
            "legacy",
            "default",
        ]
        .iter()
        .all(|name| row_of(out, name).is_some())
    });
}

// fix: python-routes (CR-22, AC-31). Route handlers in a factory are entries, and the factory does not count them.
#[test]
fn fix_python_routes_makes_route_handlers_their_own_entries() {
    check("python-routes", |out| {
        let factory = row_of(out, "build_router").unwrap_or_default();
        out.stdout.contains("GET /users/{user_id}")
            && out.stdout.contains("POST /users")
            && out.stdout.contains("GET|POST /sync")
            && out.stdout.contains("GET /users#2")
            && factory.split_whitespace().any(|c| c == "3")
    });
}

// fix: python-nested-functions (CR-28, AC-39). An ordinary nested function is
// its own row. The archived python-routes recording of the original is the
// negative oracle for the exact same `decorate` function and module: the
// original gives `decorate` CC 2 and no child row.
#[test]
fn fix_python_nested_functions_makes_ordinary_nested_functions_their_own_entries() {
    let original = recorded("python-routes");
    let original_decorate = row_of(&original, "decorate").expect("original decorate row");
    assert_eq!(original_decorate.split_whitespace().nth(2), Some("2"));
    assert!(row_of(&original, "decorate.patched").is_none());

    let port = produced("python-nested-functions");
    assert_eq!(port.code, 0, "{}", port.stdout);
    let decorate = row_of(&port, "decorate").expect("port decorate row");
    let patched = row_of(&port, "decorate.patched").expect("port decorate.patched row");
    assert_eq!(
        [
            decorate.split_whitespace().nth(1),
            decorate.split_whitespace().nth(2)
        ],
        [Some("demo.api"), Some("1")]
    );
    assert_eq!(
        [
            patched.split_whitespace().nth(1),
            patched.split_whitespace().nth(2)
        ],
        [Some("demo.api"), Some("2")]
    );
}

/// Namespace and CC columns of the row for `name`.
fn namespace_and_cc<'a>(outcome: &'a Outcome, name: &str) -> Option<(&'a str, &'a str)> {
    let mut cells = row_of(outcome, name)?.split_whitespace().skip(1);
    Some((cells.next()?, cells.next()?))
}

// fix: rust-nested-functions (CR-29, AC-40). A nested fn item is its own row, and its
// decision points leave the enclosing method. The recording is the output of the port
// before CR-29, which matches the original.
#[test]
fn fix_rust_nested_functions_makes_nested_fn_items_their_own_entries() {
    check("rust-nested-functions", |out| {
        out.code == 0
            && namespace_and_cc(out, "run") == Some(("rustnested::Widget", "2"))
            && namespace_and_cc(out, "Widget.run.helper") == Some(("rustnested", "2"))
    });
}

// fix: go-nested-functions (CR-33, AC-44). A function literal bound to a name is its own row, and
// its decision points leave the enclosing function. The recording is the output of the port before CR-33.
#[test]
fn fix_go_nested_functions_makes_bound_function_literals_their_own_entries() {
    check("go-nested-functions", |out| {
        out.code == 0
            && namespace_and_cc(out, "Total") == Some(("example.com/gonested/calc", "3"))
            && namespace_and_cc(out, "Total.positive") == Some(("example.com/gonested/calc", "2"))
    });
}

// fix: ts-nested-functions (CR-30, AC-41). A function declaration or a name-bound arrow function
// inside a function is its own row, in TypeScript and in JavaScript. The recording is the output of the
// port before CR-30.
#[test]
fn fix_ts_nested_functions_makes_named_nested_functions_their_own_entries() {
    check("ts-nested-functions", |out| {
        out.code == 0
            && namespace_and_cc(out, "open") == Some(("box.Box", "3"))
            && namespace_and_cc(out, "Box.open.helper") == Some(("box", "2"))
            && namespace_and_cc(out, "pick") == Some(("util", "1"))
            && namespace_and_cc(out, "pick.sign") == Some(("util", "2"))
    });
}

// fix: java-nested-functions (CR-32, AC-43). A method of a local class and a method of an anonymous class
// are their own rows, and their decision points stay out of the method around them. The recording is the
// output of the port before CR-32.
#[test]
fn fix_java_nested_functions_makes_local_and_anonymous_class_methods_their_own_entries() {
    check("java-nested-functions", |out| {
        out.code == 0
            && namespace_and_cc(out, "play") == Some(("demo.pkg.Board", "2"))
            && namespace_and_cc(out, "play.Local.tick") == Some(("demo.pkg.Board", "2"))
            && namespace_and_cc(out, "play.<anon>.run") == Some(("demo.pkg.Board", "2"))
    });
}

// fix: clojure-nested-functions (CR-31, AC-42). A letfn binding and a named fn form are their own rows,
// and their decision points leave the defn around them. The recording is the output of the port before CR-31.
#[test]
fn fix_clojure_nested_functions_makes_letfn_bindings_and_named_fn_forms_their_own_entries() {
    check("clojure-nested-functions", |out| {
        out.code == 0
            && namespace_and_cc(out, "total") == Some(("demo.nested", "2"))
            && namespace_and_cc(out, "total.positive") == Some(("demo.nested", "2"))
            && namespace_and_cc(out, "total.named") == Some(("demo.nested", "2"))
    });
}

// fix: clojure-hidden-forms (CR-34, AC-45). A function in a quoted form, a `(quote ...)` list, a
// `(comment ...)` list, or a discarded form is no entry. The recording is the output of the port before CR-34.
#[test]
fn fix_clojure_hidden_forms_makes_no_entry_for_a_function_in_a_hidden_form() {
    check("clojure-hidden-forms", |out| {
        out.code == 0
            && namespace_and_cc(out, "host") == Some(("demo.hidden", "2"))
            && namespace_and_cc(out, "host.live") == Some(("demo.hidden", "2"))
            && ["host.dead", "host.quoted", "host.quoted-vector"]
                .into_iter()
                .chain(["host.quoted-list", "host.spaced", "host.discarded"])
                .all(|name| row_of(out, name).is_none())
    });
}

// fix: jacoco-doctype-subset (CR-24, AC-33). A DOCTYPE with an internal subset gives 75.0 for place.
#[test]
fn fix_jacoco_doctype_subset_reads_a_report_with_an_internal_subset() {
    check("jacoco-doctype-subset", |out| {
        has_coverage(out, "place", "75.0%")
    });
}

// fix: rust-test-code (CR-25, AC-34). Functions in a cfg(test) module and functions with #[test] or #[cfg(test)] are test code.
#[test]
fn fix_rust_test_code_leaves_out_cfg_test_modules_and_test_functions() {
    check("rust-test-code", |out| {
        let reported = |name| row_of(out, name).is_some();
        out.code == 0
            && reported("keep")
            && reported("prod_only")
            && !["unit_check", "unit_helper", "plain_check", "test_helper"]
                .into_iter()
                .any(reported)
    });
}

// fix: lines-option (CR-26, AC-35). With --lines 9, only `ok` is scored. The original rejects the option.
#[test]
fn fix_lines_option_scores_only_the_functions_that_hold_a_listed_line() {
    check("lines-option", |out| {
        out.code == 0 && row_of(out, "ok").is_some() && row_of(out, "choose").is_none()
    });
}

// fix: javascript-language-label (CR-27, AC-38). The Languages line names javascript for a project of .js and .mjs files.
#[test]
fn fix_javascript_language_label_names_javascript_for_js_files() {
    check("javascript-language-label", |out| {
        out.code == 0
            && out
                .stdout
                .lines()
                .any(|line| line == "Languages: javascript")
    });
}

// fix: coverage-command-exit-code (CR-36, AC-47). A coverage command that exits with 3 ends the run with exit 4 and no report.
#[test]
fn fix_coverage_command_exit_code_ends_the_run_with_exit_4() {
    check("coverage-command-exit-code", |out| {
        out.code == 4
            && out.stdout.is_empty()
            && out
                .stderr
                .lines()
                .any(|line| line == "Coverage command failed: exited with code 3")
    });
}

// fix: coverage-command-killed-by-signal (CR-36, AC-47). A coverage command killed by signal 9 ends the run with exit 4.
#[test]
fn fix_coverage_command_killed_by_signal_ends_the_run_with_exit_4() {
    check("coverage-command-killed-by-signal", |out| {
        out.code == 4
            && out
                .stderr
                .contains("Coverage command failed: killed by signal 9")
    });
}

// fix: coverage-command-start-failure (CR-36, AC-47). A coverage command that cannot start ends the run with exit 4.
#[test]
fn fix_coverage_command_start_failure_ends_the_run_with_exit_4() {
    check("coverage-command-start-failure", |out| {
        out.code == 4
            && out
                .stderr
                .contains("Coverage command failed: could not start: ")
    });
}

// fix: coverage-only (CR-37, AC-48). --coverage-only runs the coverage command and prints only the path of the report, with no table.
#[test]
fn fix_coverage_only_runs_the_command_and_prints_no_table() {
    check("coverage-only", |out| {
        out.code == 0
            && out.stdout.lines().count() == 1
            && out
                .stdout
                .trim_end()
                .ends_with("target/coverage/python/lcov.info")
    });
}

// fix: coverage-report (CR-38, AC-49). --coverage-report reads the named report, so discount gets a row.
#[test]
fn fix_coverage_report_reads_the_named_report() {
    check("coverage-report", |out| {
        out.code == 0 && row_of(out, "discount").is_some()
    });
}
// fix: csharp-language (CR-40, AC-52). The port reads C# with the TypeScript rules, so the
// fixture reports the language csharp and the entry Choose. The recorded original reads no C#.
#[test]
fn cr_40_csharp_language() {
    check("csharp-language", |out| {
        out.code == 0
            && out.stdout.contains("Languages: csharp")
            && namespace_and_cc(out, "Choose") == Some(("Demo.Board", "6"))
    });
}

// fix: csharp-coverage (CR-42, AC-54). The port runs dotnet test with the stub collector and
// merges the two per-project reports, so Add is covered. The recorded original reads no C#.
#[test]
fn cr_42_csharp_coverage() {
    check("csharp-coverage", |out| has_coverage(out, "Add", "100.0%"));
}

// fix: csharp-nested-functions (CR-41, AC-53). A local function and a bound lambda inside an
// entry are their own rows, and their decisions leave the enclosing entry.
#[test]
fn cr_41_csharp_nested_functions() {
    check("csharp-nested-functions", |out| {
        out.code == 0
            && namespace_and_cc(out, "Total") == Some(("Demo.Board", "1"))
            && namespace_and_cc(out, "Board.Total.add") == Some(("Demo", "2"))
            && namespace_and_cc(out, "Board..ctor.Check") == Some(("Demo", "1"))
    });
}

const CSHARP_INSTALL_FILES: &[&str] = &[
    "tests/Demo.Tests/Demo.Tests.csproj",
    "Directory.Packages.props",
];

fn csharp_install_bytes(project: &Path) -> Vec<Vec<u8>> {
    CSHARP_INSTALL_FILES
        .iter()
        .map(|name| fs::read(project.join(name)).expect("read project file"))
        .collect()
}

/// Run the fixture and assert that the project files are back at the bytes of the fixture.
fn assert_csharp_install_keeps_the_project_files(fixture: &str) {
    let run = run_table(fixture);
    let temp = tempfile::tempdir().expect("tempdir");
    let project = temp.path().join("project");
    copy_dir(&parity_dir().join("fixtures").join(fixture), &project);
    setup(&strings(&run, "setup"), &project);
    let before = csharp_install_bytes(&project);
    let done = Command::new(env!("CARGO_BIN_EXE_crapper"))
        .args(strings(&run, "args"))
        .current_dir(&project)
        .env("PATH", stubbed_path(&project))
        .output()
        .expect("crapper runs");
    let outcome = Outcome {
        code: done.status.code().unwrap_or(-1),
        stdout: String::from_utf8_lossy(&done.stdout).into_owned(),
        stderr: String::from_utf8_lossy(&done.stderr).into_owned(),
    };
    assert!(
        has_coverage(&outcome, "Add", "100.0%"),
        "{fixture}: coverage run failed:\n{}\n{}",
        outcome.stdout,
        outcome.stderr
    );
    assert_eq!(
        csharp_install_bytes(&project),
        before,
        "{fixture}: the project files changed"
    );
}

// fix: csharp-collector-install (CR-43, AC-55). The port adds the collector through the stub,
// restores the project file and Directory.Packages.props byte for byte, and the test run sees
// them back, so Add is covered. The recorded original reads no C#.
#[test]
fn cr_43_csharp_collector_install() {
    check("csharp-collector-install", |out| {
        has_coverage(out, "Add", "100.0%")
    });
    assert_csharp_install_keeps_the_project_files("csharp-collector-install");
}

// fix: blood-language (CR-51, AC-64). The port reads Blood, so the fixture reports the
// language blood and the entries choose and Greeter.Plain.greet. The recorded original reads no Blood.
#[test]
fn cr_51_blood_language() {
    check("blood-language", |out| {
        out.code == 0
            && out.stdout.contains("Languages: blood")
            && namespace_and_cc(out, "choose") == Some(("demo.app", "2"))
            && namespace_and_cc(out, "Greeter.Plain.greet") == Some(("demo.app", "1"))
    });
}

// fix: blood-coverage (CR-51, AC-64). The port runs blood-cov with the stub and reads its
// LCOV report, so add is covered. The recorded original reads no Blood.
#[test]
fn cr_51_blood_coverage() {
    check("blood-coverage", |out| has_coverage(out, "add", "100.0%"));
}

// fix: threshold-no-row-exit-6 (CR-46, item 3). --threshold with a table that has no row exits 6 and names it on stderr.
#[test]
fn fix_threshold_no_row_exit_6_ends_the_run_with_exit_6() {
    check("threshold-no-row-exit-6", |out| {
        out.code == 6
            && out
                .stderr
                .contains("CRAP threshold cannot be checked: the table has no row")
    });
}

// fix: empty-table-notes (CR-46, items 1 and 2). An empty table names its reason, and a line past the end of the file is named.
#[test]
fn fix_empty_table_notes_names_the_reason_and_the_line() {
    check("empty-table-notes", |out| {
        out.stderr
            .contains("No row: no function holds a line of --lines")
            && out.stderr.contains("Line 50 is past the end of app.py")
    });
}

// fix: source-changed-note (CR-46, item 4). A selected source file that changes while the coverage command runs is named on stderr.
#[test]
fn fix_source_changed_note_names_the_changed_file() {
    check("source-changed-note", |out| {
        out.stderr
            .contains("Source file changed while coverage ran: app.py")
    });
}

// fix: lcov-conflict-exit-5 (CR-44, AC-56). Two reports with different records for one scored file exit 5 with no table.
#[test]
fn fix_lcov_conflict_exit_5_ends_the_run_with_exit_5() {
    check("lcov-conflict-exit-5", |out| {
        out.code == 5
            && out.stdout.is_empty()
            && out
                .stderr
                .contains("Coverage reports conflict for app.py: ")
    });
}

// fix: incomplete-report-exit-5 (CR-45, AC-57). A report that stops in a record after a successful command exits 5.
#[test]
fn fix_incomplete_report_exit_5_ends_the_run_with_exit_5() {
    check("incomplete-report-exit-5", |out| {
        out.code == 5
            && out.stdout.is_empty()
            && out.stderr.contains("Coverage report is incomplete: ")
    });
}

// fix: incomplete-report-note (CR-45, AC-57). --use-existing-coverage names an incomplete report on stderr and exits as before.
#[test]
fn fix_incomplete_report_note_names_the_report() {
    check("incomplete-report-note", |out| {
        out.code == 0
            && out.stderr.contains("Coverage report is incomplete: ")
            && out.stderr.contains("coverage/lcov.info")
    });
}

// fix: sparse-branch-records (CR-49, AC-62). One branch record for a complexity 3 function uses line coverage under auto.
#[test]
fn fix_sparse_branch_records_uses_line_coverage_under_auto() {
    check("sparse-branch-records", |out| {
        out.code == 0
            && has_coverage(out, "choose", "100.0%")
            && row_of(out, "choose")
                .is_some_and(|row| row.split_whitespace().last() == Some("line"))
    });
}

// fix: coverage-basis-option (CR-48, AC-61). The port accepts --coverage-basis line and scores line coverage.
#[test]
fn fix_coverage_basis_option_scores_with_the_line_rule() {
    check("coverage-basis-option", |out| {
        out.code == 0 && has_coverage(out, "choose", "100.0%")
    });
}

// fix: basis-column (CR-50, AC-63). The table has a last Basis column.
#[test]
fn fix_basis_column_prints_a_basis_column_at_the_end() {
    check("basis-column", |out| {
        out.code == 0 && out.stdout.contains("Basis      ")
    });
}

// fix: explain-option (CR-47, AC-60). The port accepts --explain and prints the explanation block on stderr.
#[test]
fn fix_explain_option_prints_the_explain_block() {
    check("explain-option", |out| {
        out.code == 0
            && out.stderr.contains("Explain choose\n")
            && out.stderr.contains("  basis: line 6/6")
            && out
                .stderr
                .contains("  branches: 1 records, 2 decision points")
    });
}

// fix: version-option (CR-52). The port prints its version when --version is the only argument.
#[test]
fn fix_version_option_prints_the_version_and_exits_zero() {
    check("version-option", |out| {
        out.code == 0
            && out.stderr.is_empty()
            && out.stdout == format!("crapper {} (rust)\n", env!("CARGO_PKG_VERSION"))
    });
}

// CR-46: a changed source file is still named when the run ends on a conflict.
#[test]
fn cr_46_a_changed_source_is_named_when_the_run_also_has_a_conflict() {
    let temp = tempfile::tempdir().expect("tempdir");
    let root = temp.path();
    write_file(root, "app.py", CHOOSE_SOURCE);
    let command = "echo '# changed' >> app.py && mkdir -p coverage/one coverage/two && printf 'SF:app.py\\nDA:1,1\\nend_of_record\\n' > coverage/one/lcov.info && printf 'SF:app.py\\nDA:1,0\\nend_of_record\\n' > coverage/two/lcov.info";
    let output = crapper_in(root, &["--coverage-command", command, "app.py"]);
    assert_eq!(exit_code(&output), 5, "{}", stderr(&output));
    assert!(
        stderr(&output).contains("Coverage reports conflict for app.py: "),
        "{}",
        stderr(&output)
    );
    assert!(
        stderr(&output).contains("Source file changed while coverage ran: app.py"),
        "{}",
        stderr(&output)
    );
    assert_no_snapshot(root);
}
