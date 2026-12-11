// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-45 (AC-43): the C# coverage run installs the coverlet collector for one short window,
//! restores the project files before the test run, and merges the report of each test project
//! into one `lcov.info` for the solution. A fake `dotnet` on a restricted PATH stands in for
//! the .NET SDK, so the test needs no SDK and runs no `dotnet`.

mod common;

use common::{git_commit_all, logged, project, run_env, write};
use std::fs;
use std::os::unix::fs::PermissionsExt;

const BOARD: &str = "class Board\n{\n    void Plan()\n    {\n    }\n}\n";
const TEST_PROJECT: &str = "<Project Sdk=\"Microsoft.NET.Sdk\">\n  <ItemGroup>\n    <PackageReference Include=\"Microsoft.NET.Test.Sdk\" Version=\"17.14.2\" />\n  </ItemGroup>\n</Project>\n";
const INSTALL_NOTICE: &str = "The project files are restored before the test run.";

/// `{log}`, `{project}`, and `{raw}` are replaced before the script is written.
///
/// `add` appends the collector to the project file, `restore` does nothing, and `test` fails
/// when the project file still names the collector and otherwise writes two reports in two
/// GUID folders, as coverlet does for two test projects (EVIDENCE §12).
const FAKE_DOTNET: &str = r#"#!/bin/sh
echo "$*" >> "{log}"
case "$1" in
add)
  printf '<!-- coverlet.collector -->\n' >> "$2"
  ;;
restore)
  ;;
test)
  if grep -q 'coverlet.collector' "{project}"; then
    echo "the project file is not restored" >&2
    exit 2
  fi
  raw=
  previous=
  for argument in "$@"; do
    if [ "$previous" = "--results-directory" ]; then raw="$argument"; fi
    previous="$argument"
  done
  mkdir -p "$raw/aaaaaaaa-0000-4000-8000-000000000001"
  mkdir -p "$raw/bbbbbbbb-0000-4000-8000-000000000002"
  printf 'SF:src/Demo/Board.cs\nDA:5,1\nBRDA:5,0,0,1\nend_of_record\n' \
    > "$raw/aaaaaaaa-0000-4000-8000-000000000001/coverage.info"
  printf 'SF:src/Demo/Board.cs\nDA:5,2\nBRDA:5,0,1,0\nend_of_record\n' \
    > "$raw/bbbbbbbb-0000-4000-8000-000000000002/coverage.info"
  ;;
esac
exit 0
"#;

// AC-43, MU-45: the add runs first, the project file holds its first bytes when the test run
// starts, the test run says --no-restore, and the two project reports merge into one lcov.info.
#[test]
fn mu_45_csharp_coverage_installs_the_collector_restores_the_files_and_merges_the_reports() {
    let proj = project();
    let root = proj.path();
    write(root, "Demo.sln", "");
    write(root, "src/Demo/Board.cs", BOARD);
    write(root, "tests/Demo.Tests/Demo.Tests.csproj", TEST_PROJECT);
    let project_file = root.join("tests/Demo.Tests/Demo.Tests.csproj");
    let original = fs::read(&project_file).expect("read project file");
    git_commit_all(root);

    let tools = tempfile::tempdir().expect("tools dir");
    let bin = tools.path().display().to_string();
    let log = tools.path().join("dotnet.log").display().to_string();
    let script = FAKE_DOTNET
        .replace("{log}", &log)
        .replace("{project}", &project_file.display().to_string());
    let dotnet = tools.path().join("dotnet");
    fs::write(&dotnet, script).expect("write fake dotnet");
    fs::set_permissions(&dotnet, fs::Permissions::from_mode(0o755)).expect("chmod fake dotnet");

    let path = format!("{bin}:/usr/bin:/bin");
    let out = run_env(
        root,
        &[
            "--test-command",
            "true",
            "--max-workers",
            "1",
            "src/Demo/Board.cs",
        ],
        &[("PATH", path.as_str())],
    );

    assert_eq!(out.code, 0, "stderr: {}", out.stderr);
    assert!(out.stderr.contains(INSTALL_NOTICE), "{}", out.stderr);
    assert_eq!(fs::read(&project_file).expect("read project"), original);

    let calls = logged(&tools.path().join("dotnet.log"));
    let add = calls
        .iter()
        .position(|line| line.starts_with("add "))
        .expect("add call");
    let restore = calls
        .iter()
        .position(|line| line.starts_with("restore "))
        .expect("restore call");
    let test = calls
        .iter()
        .position(|line| line.starts_with("test "))
        .expect("test call");
    assert!(add < restore && restore < test, "{calls:?}");
    assert!(calls[test].contains("--no-restore"), "{calls:?}");

    let merged = fs::read_to_string(root.join("target/coverage/csharp/lcov.info"))
        .expect("merged report");
    assert_eq!(
        merged,
        "SF:src/Demo/Board.cs\nDA:5,3\nBRDA:5,0,0,1\nBRDA:5,0,1,0\nend_of_record\n"
    );
    assert!(!root.join("target/coverage/csharp/raw").exists());
}
