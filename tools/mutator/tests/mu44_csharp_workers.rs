// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! MU-44 (AC-42): a C# run isolates each worker from the root build output. The root and each
//! folder that holds a `*.csproj` file are real, each project folder gets its own `bin` and `obj`,
//! the project and solution files are copied, the root MSBuild and NuGet files stay out, and the
//! run folder sits below `target/.csharp/mutation-workers`. The tests build each project tree
//! inline and run no `dotnet`.

mod common;

use common::{run, write};
use mutator::workers::{create_workers, delete_tree, new_run_dir, run_dir_parent};
use std::fs;
use std::path::{Path, PathBuf};

/// Builds one worker of `relative` under the run folder that `relative` selects.
fn build(root: &Path, relative: &str, cwd: &Path) -> (PathBuf, PathBuf) {
    let base = new_run_dir(&run_dir_parent(root, relative)).expect("run dir");
    let original = fs::read(root.join(relative)).expect("read source");
    let worker =
        create_workers(&base, root, relative, &original, 1, cwd).expect("workers")[0].clone();
    (base, worker)
}

fn real_dir(worker: &Path, relative: &str) -> bool {
    let path = worker.join(relative);
    !path.is_symlink() && path.is_dir()
}

fn real_file(worker: &Path, relative: &str) -> bool {
    let path = worker.join(relative);
    !path.is_symlink() && path.is_file()
}

fn is_link(worker: &Path, relative: &str) -> bool {
    worker.join(relative).is_symlink()
}

fn empty_dir(worker: &Path, relative: &str) -> bool {
    real_dir(worker, relative)
        && fs::read_dir(worker.join(relative))
            .expect("read dir")
            .next()
            .is_none()
}

// AC-42: the root and each project folder are real, and each project folder gets an empty real
// `bin` and `obj`. The project files are copies. A plain file of a project folder stays a link.
#[test]
fn mu_44_csharp_worker_has_its_own_obj_and_bin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Sol.sln", "solution\n");
    write(root, "Lib/Lib.csproj", "<Project/>\n");
    write(
        root,
        "Lib/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    write(root, "Lib/notes.txt", "notes\n");
    write(root, "Lib/bin/old.dll", "old\n");
    write(root, "Tests/Tests.csproj", "<Project/>\n");
    write(root, "Tests/Tests.cs", "class T {}\n");
    let (base, worker) = build(root, "Lib/Calc.cs", root);
    for folder in ["Lib", "Tests"] {
        assert!(real_dir(&worker, folder), "{folder} is a link");
        assert!(empty_dir(&worker, &format!("{folder}/bin")), "{folder}/bin");
        assert!(empty_dir(&worker, &format!("{folder}/obj")), "{folder}/obj");
        assert!(
            real_file(
                &worker,
                &format!("{folder}/{}.csproj", folder.split('/').next().unwrap())
            ),
            "{folder} project file"
        );
    }
    assert!(real_file(&worker, "Lib/Calc.cs"));
    assert_eq!(
        fs::read(worker.join("Lib/Calc.cs")).unwrap(),
        fs::read(root.join("Lib/Calc.cs")).unwrap()
    );
    assert!(real_file(&worker, "Tests/Tests.csproj"));
    assert!(real_file(&worker, "Sol.sln"));
    assert!(is_link(&worker, "Lib/notes.txt"));
    delete_tree(&base).unwrap();
}

// AC-42: the test project folders too, in the layout of the evidence. Each of the two test
// projects builds into its own `bin` and `obj`.
#[test]
fn mu_44_csharp_test_project_has_its_own_obj_and_bin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Sol.sln", "solution\n");
    write(root, "Lib/Lib.csproj", "<Project/>\n");
    write(
        root,
        "Lib/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    write(root, "Lib.TestsA/ATests.csproj", "<Project/>\n");
    write(root, "Lib.TestsA/ATests.cs", "class A {}\n");
    write(root, "Lib.TestsB/BTests.csproj", "<Project/>\n");
    write(root, "Lib.TestsB/BTests.cs", "class B {}\n");
    let (base, worker) = build(root, "Lib/Calc.cs", root);
    for (folder, project) in [
        ("Lib.TestsA", "Lib.TestsA/ATests.csproj"),
        ("Lib.TestsB", "Lib.TestsB/BTests.csproj"),
    ] {
        assert!(real_dir(&worker, folder), "{folder} is a link");
        assert!(empty_dir(&worker, &format!("{folder}/bin")), "{folder}/bin");
        assert!(empty_dir(&worker, &format!("{folder}/obj")), "{folder}/obj");
        assert!(real_file(&worker, project), "{project}");
    }
    delete_tree(&base).unwrap();
}

// AC-42: a project at the root keeps its own `bin` and `obj` too. Its project file and solution
// file are copies, and a project file under `obj` is not searched for.
#[test]
fn mu_44_csharp_root_project_has_its_own_obj_and_bin() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Lib.csproj", "<Project/>\n");
    write(root, "Sol.sln", "solution\n");
    write(
        root,
        "Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    write(root, "bin/old.dll", "old\n");
    write(root, "obj/Lib.csproj", "<Project/>\n");
    write(root, "Tests/Tests.csproj", "<Project/>\n");
    write(root, "Tests/CalcTests.cs", "class T {}\n");
    let (base, worker) = build(root, "Calc.cs", root);
    assert!(empty_dir(&worker, "bin"), "root bin");
    assert!(empty_dir(&worker, "obj"), "root obj");
    assert!(
        !worker.join("obj/Lib.csproj").exists(),
        "the search entered obj"
    );
    assert!(real_file(&worker, "Lib.csproj"));
    assert!(real_file(&worker, "Sol.sln"));
    assert!(real_file(&worker, "Calc.cs"));
    assert!(real_dir(&worker, "Tests"));
    assert!(empty_dir(&worker, "Tests/bin"));
    assert!(empty_dir(&worker, "Tests/obj"));
    delete_tree(&base).unwrap();
}

// AC-42: the worker copies each `*.csproj` of a project folder and each `*.sln` and `*.slnx` of
// the root and of the test-command folder. A solution file in another project folder stays a link,
// and so does a plain file of the root.
#[test]
fn mu_44_csharp_worker_copies_project_files() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Sol.slnx", "solution\n");
    write(root, "notes.txt", "notes\n");
    write(root, "src/Sol.sln", "solution\n");
    write(root, "src/Lib/Lib.csproj", "<Project/>\n");
    write(
        root,
        "src/Lib/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    write(root, "src/Lib/Extra.sln", "solution\n");
    write(root, "Tests/Tests.csproj", "<Project/>\n");
    write(root, "Tests/Tests.cs", "class T {}\n");
    let (base, worker) = build(root, "src/Lib/Calc.cs", &root.join("src"));
    assert!(real_file(&worker, "Sol.slnx"), "root slnx");
    assert!(real_file(&worker, "src/Sol.sln"), "test-command sln");
    assert!(real_file(&worker, "src/Lib/Lib.csproj"));
    assert!(real_file(&worker, "Tests/Tests.csproj"));
    assert!(is_link(&worker, "src/Lib/Extra.sln"));
    assert!(is_link(&worker, "notes.txt"));
    delete_tree(&base).unwrap();
}

// AC-42: the root MSBuild and NuGet files are neither linked nor copied, in any letter case. A
// folder outside the root as the test command folder changes nothing.
#[test]
fn mu_44_csharp_root_msbuild_files_are_not_linked_or_copied() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    let names = [
        "global.json",
        "directory.build.props",
        "directory.build.targets",
        "directory.packages.props",
        "nuget.config",
    ];
    for name in names {
        write(root, name, "root\n");
    }
    write(root, "src/Lib/Lib.csproj", "<Project/>\n");
    write(
        root,
        "src/Lib/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    let outside = tempfile::tempdir().unwrap();
    let (base, worker) = build(root, "src/Lib/Calc.cs", outside.path());
    for name in names {
        assert!(
            !worker.join(name).exists() && !worker.join(name).is_symlink(),
            "{name} is in the worker"
        );
    }
    delete_tree(&base).unwrap();
}

// AC-42: the same names in a folder below the root that the worker makes real are copies: a
// project folder, a folder on the mutated path, and the test-command folder.
#[test]
fn mu_44_csharp_nested_msbuild_files_are_copied() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Directory.Build.props", "root\n");
    write(root, "src/Directory.Build.props", "src");
    write(root, "src/Lib/Directory.Build.props", "lib");
    write(root, "src/Lib/Lib.csproj", "<Project/>\n");
    write(
        root,
        "src/Lib/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    write(root, "tools/Directory.Packages.props", "tools");
    write(root, "tools/notes.txt", "notes\n");
    let (base, worker) = build(root, "src/Lib/Calc.cs", &root.join("tools"));
    for (relative, wanted) in [
        ("src/Directory.Build.props", "src"),
        ("src/Lib/Directory.Build.props", "lib"),
        ("tools/Directory.Packages.props", "tools"),
    ] {
        assert!(real_file(&worker, relative), "{relative} is a link");
        assert_eq!(fs::read_to_string(worker.join(relative)).unwrap(), wanted);
    }
    assert!(!worker.join("Directory.Build.props").exists());
    assert!(is_link(&worker, "tools/notes.txt"));
    delete_tree(&base).unwrap();
}

// AC-42: TestResults at the root and in the test-command folder is not linked.
#[test]
fn mu_44_csharp_worker_does_not_link_test_results() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path();
    write(root, "Sol.sln", "solution\n");
    write(root, "TestResults/root.txt", "root\n");
    write(root, "src/TestResults/src.txt", "src\n");
    write(
        root,
        "src/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    write(root, "src/Lib/Lib.csproj", "<Project/>\n");
    let (base, worker) = build(root, "src/Calc.cs", &root.join("src"));
    for relative in ["TestResults", "src/TestResults"] {
        assert!(
            !worker.join(relative).exists() && !worker.join(relative).is_symlink(),
            "{relative} is in the worker"
        );
    }
    delete_tree(&base).unwrap();
}

// AC-42: the rules read only a C# file. A Python worker links `bin`, and a C# root with no
// project file links its `bin` of scripts too (MU-44 rule 5).
#[test]
fn mu_44_csharp_rules_do_not_touch_a_python_bin() {
    let python = tempfile::tempdir().unwrap();
    let root = python.path();
    write(root, "pyproject.toml", "[project]\nname = 'demo'\n");
    write(root, "src/m.py", "def f(a):\n    return a > 1\n");
    write(root, "bin/tool.sh", "#!/bin/sh\n");
    let (base, worker) = build(root, "src/m.py", root);
    assert!(is_link(&worker, "bin"), "a Python worker links bin");
    assert!(real_file(&worker, "pyproject.toml"));
    delete_tree(&base).unwrap();

    let csharp = tempfile::tempdir().unwrap();
    let root = csharp.path();
    write(root, "Sol.sln", "solution\n");
    write(root, "bin/tool.sh", "#!/bin/sh\n");
    write(root, "src/Lib/Lib.csproj", "<Project/>\n");
    write(
        root,
        "src/Lib/Calc.cs",
        "class Calc { bool F() { return true; } }\n",
    );
    let (base, worker) = build(root, "src/Lib/Calc.cs", root);
    assert!(
        is_link(&worker, "bin"),
        "a C# root with no project file links bin"
    );
    assert!(real_file(&worker, "Sol.sln"));
    delete_tree(&base).unwrap();
}

// MU-44 rule 9: both help forms name the run folder of a C# file.
#[test]
fn mu_44_csharp_short_help_names_the_worker_tree() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["-h"]);
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
    assert!(
        out.stdout
            .contains("A C# run uses target/.csharp/mutation-workers."),
        "short help:\n{}",
        out.stdout
    );
}

#[test]
fn mu_44_csharp_long_help_names_the_worker_tree() {
    let dir = tempfile::tempdir().unwrap();
    let out = run(dir.path(), &["--help"]);
    assert_eq!(out.code, 0, "stderr:\n{}", out.stderr);
    assert!(
        out.stdout
            .contains("A C# run uses target/.csharp/mutation-workers."),
        "long help:\n{}",
        out.stdout
    );
}
