// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
// upstream: https://github.com/unclebob/crapper
// upstream-commit: 6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d
// upstream-path: none

//! Blood coverage: run `blood-cov --lcov` in each `package.blood` module.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{coverage_report, exit_warning, modules_with, warn, Cmd};

pub(crate) fn cover_blood(
    root: &Path,
    files: &[PathBuf],
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
) -> Result<(), String> {
    cover_blood_with(root, files, exec, &mut warn)
}

fn cover_blood_with(
    root: &Path,
    files: &[PathBuf],
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    notify: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let modules = modules_with(files, ".blood", "package.blood", root);
    if modules.is_empty() {
        notify("No package.blood; skipping Blood coverage.");
        return Ok(());
    }
    for module in &modules {
        cover_blood_module(root, module, exec, notify)?;
    }
    Ok(())
}

fn cover_blood_module(
    root: &Path,
    module: &Path,
    exec: &mut dyn FnMut(&Cmd, &Path) -> i32,
    notify: &mut dyn FnMut(&str),
) -> Result<(), String> {
    let report = coverage_report(root, module, "blood")?;
    prepare_report(&report)?;
    let code = exec(&blood_command(&report), module);
    if let Some(message) = exit_warning("Blood", code, Some(module)) {
        notify(&message);
    }
    Ok(())
}

fn prepare_report(report: &Path) -> Result<(), String> {
    let dir = report
        .parent()
        .ok_or_else(|| format!("cannot find parent of {}", report.display()))?;
    fs::create_dir_all(dir).map_err(|err| format!("cannot create {}: {err}", dir.display()))?;
    match fs::remove_file(report) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(err) => Err(format!("cannot remove {}: {err}", report.display())),
    }
}

fn blood_command(report: &Path) -> Cmd {
    Cmd::Argv(vec![
        "blood-cov".to_string(),
        "--lcov".to_string(),
        report.display().to_string(),
        "test".to_string(),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(root: &Path, relative: &str, source: &str) -> PathBuf {
        let path = root.join(relative);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, source).unwrap();
        path
    }

    // CR-51: no package.blood warns and runs no command.
    #[test]
    fn cr_51_blood_without_package_runs_nothing_and_warns() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path();
        let source = write(root, "src/app.blood", "fn app() {}\n");
        let mut calls = 0;
        let mut warnings = Vec::new();
        cover_blood_with(
            root,
            &[source],
            &mut |_, _| {
                calls += 1;
                0
            },
            &mut |message| warnings.push(message.to_string()),
        )
        .expect("covers");
        assert_eq!(calls, 0);
        assert_eq!(warnings, ["No package.blood; skipping Blood coverage."]);
    }

    // CR-51: blood-cov runs per package.blood module with a fresh report path.
    #[test]
    fn cr_51_blood_runs_blood_cov_per_package_and_warns_on_failure() {
        let tmp = tempfile::tempdir().unwrap();
        let root = crate::discover::resolve(tmp.path());
        write(&root, "package.blood", "");
        write(&root, "svc/package.blood", "");
        let files = vec![
            write(&root, "src/app.blood", "fn app() {}\n"),
            write(&root, "svc/src/line.blood", "fn line() {}\n"),
        ];
        let stale = write(&root, "target/coverage/blood/lcov.info", "stale");
        let mut calls: Vec<(Cmd, PathBuf)> = Vec::new();
        let mut codes = [0, 3].into_iter();
        let mut warnings = Vec::new();
        {
            let mut exec = |cmd: &Cmd, cwd: &Path| {
                calls.push((cmd.clone(), cwd.to_path_buf()));
                codes.next().unwrap_or(0)
            };
            cover_blood_with(&root, &files, &mut exec, &mut |message| {
                warnings.push(message.to_string())
            })
            .expect("covers");
        }
        let root_report = coverage_report(&root, &root, "blood").expect("report path");
        let svc_module = root.join("svc");
        let svc_report = coverage_report(&root, &svc_module, "blood").expect("report path");
        assert_eq!(
            calls,
            [
                (blood_command(&root_report), root.clone()),
                (blood_command(&svc_report), svc_module.clone()),
            ]
        );
        assert!(!stale.exists());
        assert!(svc_report.parent().unwrap().is_dir());
        assert_eq!(
            warnings,
            [exit_warning("Blood", 3, Some(&svc_module)).unwrap()]
        );
    }

    // CR-51: the report path stays one argument when it holds spaces.
    #[test]
    fn cr_51_blood_command_keeps_report_path_one_argument() {
        let report = Path::new("/tmp/my module/target/coverage/blood/lcov.info");
        assert_eq!(
            blood_command(report),
            Cmd::Argv(vec![
                "blood-cov".into(),
                "--lcov".into(),
                "/tmp/my module/target/coverage/blood/lcov.info".into(),
                "test".into(),
            ])
        );
    }
}
