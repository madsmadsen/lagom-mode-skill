// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-43 (AC-41): the default C# test command is `dotnet test` as an argument vector, with no
//! filter, in the nearest folder above the source file that holds a `*.sln` or `*.slnx` file, else
//! in the project root. The tests check the plan data and run no `dotnet`.

mod common;

use common::write;
use mutator::model::Language;
use mutator::runner::{Command, test_plan};
use std::path::{Path, PathBuf};

fn dotnet_test() -> Command {
    Command::Argv(
        ["dotnet", "test"]
            .iter()
            .map(|part| part.to_string())
            .collect(),
    )
}

fn plan(root: &Path, source: &Path) -> (Command, PathBuf) {
    test_plan(root, source, Language::CSharp, None)
}

// AC-41: the command is `dotnet test` with no filter, and it runs in the nearest folder that holds
// a `*.sln` file, above the source file.
#[test]
fn mu_43_csharp_runs_dotnet_test_at_the_solution() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/Sol.sln", "solution\n");
    write(root, "src/Lib/App.cs", "class App {}\n");
    write(root, "src/Lib/notes.txt", "notes\n");
    let (command, directory) = plan(root, &root.join("src/Lib/App.cs"));
    assert_eq!(command, dotnet_test());
    assert_eq!(
        directory,
        root.join("src").canonicalize().expect("canonical src")
    );
}

// AC-41: a directory as the source file takes the same walk. The nearest folder wins, not the root.
#[test]
fn mu_43_csharp_runs_dotnet_test_at_the_nearest_folder() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/Sol.sln", "solution\n");
    std::fs::create_dir_all(root.join("src/Lib")).unwrap();
    let (command, directory) = plan(root, &root.join("src/Lib"));
    assert_eq!(command, dotnet_test());
    assert_eq!(
        directory,
        root.join("src").canonicalize().expect("canonical src")
    );
}

// AC-41: a lone `.slnx` file is a solution too, and the folder that holds it is the nearest one.
#[test]
fn mu_43_csharp_runs_dotnet_test_at_a_slnx_solution() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "app/Sol.slnx", "solution\n");
    write(root, "app/src/App.cs", "class App {}\n");
    let (command, directory) = plan(root, &root.join("app/src/App.cs"));
    assert_eq!(command, dotnet_test());
    assert_eq!(
        directory,
        root.join("app").canonicalize().expect("canonical app")
    );
}

// AC-41: a root with no solution file is the folder of the command.
#[test]
fn mu_43_csharp_runs_dotnet_test_at_the_root_without_a_solution() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "src/App.cs", "class App {}\n");
    let (command, directory) = plan(root, &root.join("src/App.cs"));
    assert_eq!(command, dotnet_test());
    assert_eq!(directory, root.canonicalize().expect("canonical root"));
}
