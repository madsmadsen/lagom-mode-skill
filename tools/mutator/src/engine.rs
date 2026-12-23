// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of src/mutator/engine.py.

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::bind::{self, Span};
use crate::discover;
use crate::memory::{self, MemoryBudget, MemoryPool, MemoryReader};
use crate::metrics;
use crate::model::{FormResult, History, Language, LineSet, RunResult, Site, Status};
use crate::narrow::{self, Narrowed};
use crate::report;
use crate::runner::{self, Command, CommandRunner};
use crate::workers::{self, Halt, WorkerFailure};

/// What the baseline in the project root measured (MU-14).
pub struct Measured {
    pub passed: bool,
    pub seconds: f64,
    /// The tail of the output of a failed baseline.
    pub tail: String,
    /// The memory budget killed the baseline (MU-46 rule 5).
    pub memory_killed: bool,
}

/// Baseline cache: (command key, cwd) -> what the baseline measured.
type BaselineCache = HashMap<(String, String), Measured>;

/// The baseline cache, and whether the notice of MU-46 rule 3 has printed in this run.
#[derive(Default)]
pub struct Baselines {
    cache: BaselineCache,
    noticed: bool,
}

impl Baselines {
    pub fn new() -> Self {
        Self::default()
    }
}

type FormKey = (String, String);
type Digests = BTreeMap<FormKey, String>;
type Outcomes = BTreeMap<String, Status>;
type Coverage = HashMap<String, bool>;

const MIN_TIMEOUT_SECS: f64 = 2.0;
const MAX_TIMEOUT_SECS: f64 = u32::MAX as f64;
const TAIL_LINES: usize = 20;

pub struct MutateOptions<'a> {
    pub covered_lines: Option<&'a LineSet>,
    pub ignore_coverage: bool,
    pub mutate_all: bool,
    pub lines: Option<&'a LineSet>,
    pub test_command: Option<&'a str>,
    pub fast_test_command: Option<&'a str>,
    pub timeout_factor: f64,
    pub mutation_warning: usize,
    pub max_workers: Option<usize>,
    pub memory: MemoryBudget,
    /// Reads the memory of a process group.
    pub read_memory: MemoryReader,
}

struct Target<'a> {
    path: &'a Path,
    root: &'a Path,
    source: &'a str,
    file_key: &'a str,
    language: Language,
}

#[derive(Default)]
struct Tally {
    killed: usize,
    survived: usize,
    uncovered: usize,
}

/// Restore sources left mutated by an interrupted run; returns the restored paths.
pub fn restore_backups(root: &Path) -> Vec<PathBuf> {
    let base = root.join("target").join("mutator-backup");
    if !base.is_dir() {
        return Vec::new();
    }
    let mut backups = files_under(&base);
    backups.sort();
    backups
        .iter()
        .filter_map(|backup| restore_one(&base, root, backup))
        .collect()
}

/// Mutate one source file and record its results; returns what the caller should report.
pub fn mutate_file(
    path: &Path,
    root: &Path,
    runner: &CommandRunner,
    opts: &MutateOptions,
    baselines: &mut Baselines,
) -> RunResult {
    let root = resolve(root);
    let path = resolve(path);
    let file_key = metrics::source_key(&path, &root);
    let Some(language) = discover::language_of(&path) else {
        return skipped(file_key, "unsupported file");
    };
    let source = match read_source(&path) {
        Ok(text) => text,
        Err(reason) => return skipped(file_key, &reason),
    };
    let target = Target {
        path: &path,
        root: &root,
        source: &source,
        file_key: &file_key,
        language,
    };
    let found = bind::sites_in_file(&source, &path, &root, &file_key);
    let covered = coverage_map(&found, opts.covered_lines, opts.ignore_coverage);
    if let Some(message) = uncovered_warning(&file_key, found.len(), opts) {
        eprintln!("{message}");
    }
    let history = metrics::load_history(&root, &file_key);
    let digests = bind::form_digests(&source, &path, &root);
    let selected = select(&found, &covered, &history, &digests, opts);
    let mut outcomes = carry_forward(&found, &covered, &history, &digests);
    if let Some(message) = many_warning(&file_key, selected.len(), opts.mutation_warning) {
        eprintln!("{message}");
    }
    let mut guess = RunResult::default();
    if let Some(mut failure) = apply_selected(
        &target,
        &selected,
        runner,
        opts,
        baselines,
        &mut outcomes,
        &mut guess.guess_selected,
        &mut guess.guess_killed,
    ) {
        failure.guess_selected = guess.guess_selected;
        failure.guess_killed = guess.guess_killed;
        return failure;
    }
    let forms = form_results(&target, &digests, &found, &covered, &outcomes);
    let written = metrics::write_results(&root, &file_key, &forms, &outcomes);
    restore_if_dirty(&path, source.as_bytes());
    RunResult {
        statuses: statuses(&found, &covered, &outcomes),
        written: written
            .iter()
            .map(|item| item.to_string_lossy().into_owned())
            .collect(),
        sites: found,
        forms,
        path: file_key,
        guess_selected: guess.guess_selected,
        guess_killed: guess.guess_killed,
        ..RunResult::default()
    }
}

/// Scan one file and return the site inventory text.
pub fn scan_file(
    path: &Path,
    root: &Path,
    covered_lines: Option<&LineSet>,
    ignore_coverage: bool,
    lines: Option<&LineSet>,
) -> String {
    let root = resolve(root);
    let path = resolve(path);
    let file_key = metrics::source_key(&path, &root);
    let source = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) => return format!("Scan skipped {file_key}: {err}\n"),
    };
    let mut found = bind::sites_in_file(&source, &path, &root, &file_key);
    if let Some(set) = lines {
        found.retain(|site| set.contains(&site.line));
    }
    let covered = (!ignore_coverage && covered_lines.is_some())
        .then(|| coverage_map(&found, covered_lines, false));
    let history = metrics::load_history(&root, &file_key);
    let digests = bind::form_digests(&source, &path, &root);
    let changed = changed_forms(&history, &digests);
    report::format_scan(&file_key, &found, &changed, covered.as_ref())
}

fn skipped(file_key: String, reason: &str) -> RunResult {
    RunResult {
        path: file_key,
        skipped: reason.to_owned(),
        ..RunResult::default()
    }
}

fn resolve(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn read_source(path: &Path) -> Result<String, String> {
    let bytes = fs::read(path).map_err(|err| format!("cannot read: {err}"))?;
    String::from_utf8(bytes).map_err(|_| "file is not UTF-8".to_owned())
}

fn form_key(site: &Site) -> FormKey {
    (site.namespace.clone(), site.form_id.clone())
}

fn site_covered(site: &Site, lines: Option<&LineSet>, ignore_coverage: bool) -> bool {
    ignore_coverage
        || lines.is_some_and(|set| set.contains(&site.line) || set.contains(&site.anchor_line))
}

fn covered_at(covered: &Coverage, site: &Site) -> bool {
    covered[&site.mutation_id]
}

fn coverage_map(found: &[Site], lines: Option<&LineSet>, ignore_coverage: bool) -> Coverage {
    found
        .iter()
        .map(|site| {
            (
                site.mutation_id.clone(),
                site_covered(site, lines, ignore_coverage),
            )
        })
        .collect()
}

/// The stderr notice for sites that have no coverage data to judge them by.
fn uncovered_warning(file_key: &str, sites: usize, opts: &MutateOptions) -> Option<String> {
    if opts.covered_lines.is_some() || opts.ignore_coverage || sites == 0 {
        return None;
    }
    Some(format!(
        "No coverage data for {file_key}; its sites are uncovered. Pass --no-coverage to run them anyway."
    ))
}

fn many_warning(file_key: &str, selected: usize, mutation_warning: usize) -> Option<String> {
    (selected > mutation_warning)
        .then(|| format!("WARNING: {selected} covered mutations selected in {file_key}."))
}

/// True when the form's digest matches the snapshot, so its sites are unchanged.
fn unchanged(site: &Site, history: &History, digests: &Digests) -> bool {
    let key = form_key(site);
    history
        .forms
        .get(&key)
        .is_some_and(|prior| digests.get(&key) == Some(&prior.digest))
}

fn needs_run(site: &Site, history: &History, digests: &Digests, mutate_all: bool) -> bool {
    if mutate_all || !unchanged(site, history, digests) {
        return true;
    }
    history.outcomes.get(&site.mutation_id) != Some(&Status::Killed)
}

fn select(
    found: &[Site],
    covered: &Coverage,
    history: &History,
    digests: &Digests,
    opts: &MutateOptions,
) -> Vec<Site> {
    found
        .iter()
        .filter(|site| covered_at(covered, site))
        .filter(|site| opts.lines.is_none_or(|lines| lines.contains(&site.line)))
        .filter(|site| needs_run(site, history, digests, opts.mutate_all))
        .cloned()
        .collect()
}

fn carry_forward(
    found: &[Site],
    covered: &Coverage,
    history: &History,
    digests: &Digests,
) -> Outcomes {
    let by_id: HashMap<&str, &Site> = found
        .iter()
        .map(|site| (site.mutation_id.as_str(), site))
        .collect();
    history
        .outcomes
        .iter()
        .filter(|(mutation, _)| {
            by_id
                .get(mutation.as_str())
                .is_some_and(|site| covered_at(covered, site) && unchanged(site, history, digests))
        })
        .map(|(mutation, status)| (mutation.clone(), *status))
        .collect()
}

fn changed_forms(history: &History, digests: &Digests) -> HashSet<FormKey> {
    if history.forms.is_empty() {
        return HashSet::new();
    }
    digests
        .iter()
        .filter(|(key, digest)| {
            history
                .forms
                .get(*key)
                .is_none_or(|prior| prior.digest != **digest)
        })
        .map(|(key, _)| key.clone())
        .collect()
}

pub(crate) fn timeout_for(seconds: f64, factor: f64) -> Duration {
    let raw = seconds * factor;
    let secs = if raw.is_nan() {
        MIN_TIMEOUT_SECS
    } else {
        raw.clamp(MIN_TIMEOUT_SECS, MAX_TIMEOUT_SECS)
    };
    Duration::from_secs_f64(secs)
}

fn tail_of(output: &str) -> String {
    let lines = bind::splitlines(output);
    lines[lines.len().saturating_sub(TAIL_LINES)..].join("\n")
}

/// Runs the baseline in the project root with the whole budget of the pool as its limit (MU-46
/// rule 5). A run that the memory killed fails, whatever its exit code says. The error text when
/// the memory of the group could not be read (MU-46 rule 15).
pub fn measure_baseline(
    runner: &CommandRunner,
    command: &Command,
    cwd: &Path,
    pool: &MemoryPool,
) -> Result<Measured, String> {
    let result = runner.run_limited(command, cwd, None, pool.share(0));
    if let Some(error) = result.unreadable {
        return Err(error);
    }
    let passed = result.code == 0 && !result.memory_killed;
    Ok(Measured {
        passed,
        seconds: result.seconds,
        tail: if passed {
            String::new()
        } else {
            tail_of(&result.output)
        },
        memory_killed: result.memory_killed,
    })
}

/// The cached baseline for `key`, measured on a miss. An error is returned and never cached.
fn cached_baseline(
    cache: &mut BaselineCache,
    key: (String, String),
    measure: impl FnOnce() -> Result<Measured, String>,
) -> Result<&Measured, String> {
    Ok(match cache.entry(key) {
        std::collections::hash_map::Entry::Occupied(entry) => entry.into_mut(),
        std::collections::hash_map::Entry::Vacant(entry) => entry.insert(measure()?),
    })
}

/// The result of a run that the memory read ended (MU-46 rule 15). It has no snapshot.
fn unreadable_run(file_key: &str, error: String) -> RunResult {
    RunResult {
        path: file_key.to_owned(),
        unreadable: Some(error),
        ..RunResult::default()
    }
}

/// The failure of the baseline in the project root. A memory kill adds the reason and the last
/// line of MU-46 rule 5 after the first line.
pub fn baseline_failure(
    file_key: &str,
    command: &Command,
    measured: &Measured,
    memory: MemoryBudget,
) -> RunResult {
    let mut head = format!(
        "Baseline failed for {file_key}: {}",
        runner::display_command(command)
    );
    if measured.memory_killed {
        head.push_str(&format!(
            "\n{}\n{}",
            memory::limit_reason(memory.budget),
            memory.baseline_message()
        ));
    }
    failed_baseline(file_key, &head, &measured.tail)
}

/// The failure of the unmutated command in one worker (MU-27). It names the worker, the command
/// that failed (MU-39), and the reason, and says so when the command passes alone.
fn worker_baseline_failure(
    file_key: &str,
    failure: &WorkerFailure,
    memory: MemoryBudget,
) -> RunResult {
    let mut head = format!(
        "Baseline failed for {file_key} in worker {}: {}\n{}",
        failure.worker, failure.command, failure.reason
    );
    if failure.memory_killed {
        head.push('\n');
        head.push_str(&memory.baseline_message());
    }
    if failure.passes_alone {
        head.push_str("\nThe command passes alone. Run with --max-workers 1.");
    }
    failed_baseline(file_key, &head, &tail_of(&failure.output))
}

/// A failed baseline: the head lines, then the tail of the output when the tail is not empty.
fn failed_baseline(file_key: &str, head: &str, tail: &str) -> RunResult {
    let mut message = head.to_owned();
    if !tail.is_empty() {
        message.push('\n');
        message.push_str(tail);
    }
    RunResult {
        path: file_key.to_owned(),
        baseline_failed: true,
        baseline_message: message,
        ..RunResult::default()
    }
}

/// The notice of MU-46 rule 3 the first time that a file starts test commands, and nothing after
/// that. The first call sets the flag, whether or not there is a notice, because the notice does
/// not change during a run.
fn take_notice(noticed: &mut bool, notice: Option<String>) -> Option<String> {
    if std::mem::replace(noticed, true) {
        return None;
    }
    notice
}

/// Run the selected mutants. The worker count comes before the baseline (MU-38 rule 1). A run
/// with one worker measures the timeout in that worker and runs no baseline in the project root
/// (MU-38 rule 3). A run with more workers keeps the cached root baseline of MU-14 (MU-38
/// rule 2). A failed baseline aborts the file.
#[allow(clippy::too_many_arguments)]
fn apply_selected(
    target: &Target,
    selected: &[Site],
    runner: &CommandRunner,
    opts: &MutateOptions,
    baselines: &mut Baselines,
    outcomes: &mut Outcomes,
    guess_selected: &mut bool,
    guess_killed: &mut usize,
) -> Option<RunResult> {
    if selected.is_empty() {
        return None;
    }
    if let Some(notice) = take_notice(&mut baselines.noticed, opts.memory.notice()) {
        eprintln!("{notice}");
    }
    let (command, cwd) =
        runner::test_plan(target.root, target.path, target.language, opts.test_command);
    let chosen = choose_fast(target, &cwd, &command, opts);
    *guess_selected = chosen.selected();
    let count = workers::worker_count(selected.len(), opts.max_workers);
    let baseline = match choose_baseline(target, count, &command, &cwd, runner, opts, baselines) {
        Ok(baseline) => baseline,
        Err(result) => return Some(*result),
    };
    let spec = workers::RunSpec {
        command: &command,
        fast: chosen.fast(),
        cwd: &cwd,
        baseline,
        memory: opts.memory,
        read_memory: opts.read_memory,
    };
    let outcome = workers::run_mutants_counted(
        target.root,
        target.path,
        target.source.as_bytes(),
        selected,
        count,
        runner,
        &spec,
        target.file_key,
        outcomes,
    );
    if let Some(reason) = &outcome.dropped {
        eprintln!("Matching test dropped: {reason}");
    }
    *guess_killed = outcome.guess_killed;
    outcome.halt.map(|halt| match halt {
        Halt::Failure(failure) => worker_baseline_failure(target.file_key, &failure, opts.memory),
        Halt::Unreadable(error) => unreadable_run(target.file_key, error),
    })
}

/// The fast command of a file: the user fast command of MU-39, or the matching-test guess.
enum Chosen {
    None,
    User(Command),
    Guess(narrow::Guess),
}

impl Chosen {
    fn selected(&self) -> bool {
        matches!(self, Self::User(_) | Self::Guess(_))
    }

    fn fast(&self) -> Option<workers::FastCommand<'_>> {
        match self {
            Self::None => None,
            Self::User(command) => Some(workers::FastCommand::User(command)),
            Self::Guess(guess) => Some(workers::FastCommand::Guess {
                command: &guess.command,
                check: guess.check,
            }),
        }
    }
}

/// Picks and reports the fast command that replaces the full command, if any.
fn choose_fast(target: &Target, cwd: &Path, command: &Command, opts: &MutateOptions) -> Chosen {
    if let Some(text) = opts.fast_test_command {
        return Chosen::User(Command::Shell(text.to_string()));
    }
    match narrow::narrow(target.root, cwd, target.path, target.language, command) {
        Narrowed::Guess(guess) => {
            eprintln!(
                "Matching test first: {}",
                runner::display_command(&guess.command)
            );
            Chosen::Guess(guess)
        }
        Narrowed::Refused(reason) => {
            eprintln!("No matching test first: {reason}");
            Chosen::None
        }
        Narrowed::NoMatch => Chosen::None,
    }
}

/// Gives the root baseline or the one-worker baseline, or the run result that ends the file.
fn choose_baseline(
    target: &Target,
    count: usize,
    command: &Command,
    cwd: &Path,
    runner: &CommandRunner,
    opts: &MutateOptions,
    baselines: &mut Baselines,
) -> Result<workers::Baseline, Box<RunResult>> {
    if count == 1 {
        return Ok(workers::Baseline::Worker(opts.timeout_factor));
    }
    let key = (
        runner::command_key(command),
        cwd.to_string_lossy().into_owned(),
    );
    let measured = cached_baseline(&mut baselines.cache, key, || {
        let pool = MemoryPool::new(opts.memory.budget, 1, opts.read_memory);
        measure_baseline(runner, command, cwd, &pool)
    })
    .map_err(|error| Box::new(unreadable_run(target.file_key, error)))?;
    if !measured.passed {
        return Err(Box::new(baseline_failure(
            target.file_key,
            command,
            measured,
            opts.memory,
        )));
    }
    Ok(workers::Baseline::Root(timeout_for(
        measured.seconds,
        opts.timeout_factor,
    )))
}

fn group_by_form(sites: &[Site]) -> HashMap<FormKey, Vec<&Site>> {
    let mut grouped: HashMap<FormKey, Vec<&Site>> = HashMap::new();
    for site in sites {
        grouped.entry(form_key(site)).or_default().push(site);
    }
    grouped
}

fn tally(owned: &[&Site], covered: &Coverage, outcomes: &Outcomes) -> Tally {
    let mut tally = Tally::default();
    for site in owned {
        if !covered_at(covered, site) {
            tally.uncovered += 1;
            continue;
        }
        match outcomes.get(&site.mutation_id) {
            Some(Status::Killed) => tally.killed += 1,
            Some(Status::Survived) => tally.survived += 1,
            None => {}
        }
    }
    tally
}

fn form_result(
    target: &Target,
    digests: &Digests,
    key: FormKey,
    span: Span,
    sites: usize,
    tally: Tally,
) -> FormResult {
    let digest = digests.get(&key).cloned().unwrap_or_default();
    FormResult {
        namespace: key.0,
        id: key.1,
        name: span.name,
        private: span.private,
        file: target.file_key.to_owned(),
        line: span.start,
        end_line: span.end,
        digest,
        killed: tally.killed,
        survived: tally.survived,
        uncovered: tally.uncovered,
        sites,
    }
}

fn form_results(
    target: &Target,
    digests: &Digests,
    sites: &[Site],
    covered: &Coverage,
    outcomes: &Outcomes,
) -> Vec<FormResult> {
    let mut spans = bind::form_spans(target.source, target.path, target.root);
    spans.sort_by_key(|(_, span)| span.start);
    let grouped = group_by_form(sites);
    spans
        .into_iter()
        .map(|(key, span)| {
            let owned: &[&Site] = match grouped.get(&key) {
                Some(list) => list,
                None => &[],
            };
            let counts = tally(owned, covered, outcomes);
            form_result(target, digests, key, span, owned.len(), counts)
        })
        .collect()
}

fn status_label(site: &Site, covered: &Coverage, outcomes: &Outcomes) -> Option<&'static str> {
    if !covered_at(covered, site) {
        return Some("uncovered");
    }
    outcomes
        .get(&site.mutation_id)
        .map(|status| status.as_str())
}

fn statuses(found: &[Site], covered: &Coverage, outcomes: &Outcomes) -> BTreeMap<String, String> {
    found
        .iter()
        .filter_map(|site| {
            status_label(site, covered, outcomes)
                .map(|label| (site.mutation_id.clone(), label.to_owned()))
        })
        .collect()
}

fn restore_if_dirty(path: &Path, original: &[u8]) {
    if fs::read(path).is_ok_and(|current| current == original) {
        return;
    }
    if let Err(err) = fs::write(path, original) {
        eprintln!("mutator: could not restore {}: {err}", path.display());
    }
}

fn files_under(dir: &Path) -> Vec<PathBuf> {
    let mut found = Vec::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(current) = pending.pop() {
        let Ok(entries) = fs::read_dir(&current) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if entry.file_type().is_ok_and(|kind| kind.is_dir()) {
                pending.push(path);
            } else if path.is_file() {
                found.push(path);
            }
        }
    }
    found
}

fn restore_one(base: &Path, root: &Path, backup: &Path) -> Option<PathBuf> {
    let relative = backup.strip_prefix(base).ok()?;
    let target = root.join(relative);
    match write_restored(backup, &target) {
        Ok(()) => Some(target),
        Err(err) => {
            eprintln!("mutator: could not restore {}: {err}", target.display());
            None
        }
    }
}

fn write_restored(backup: &Path, target: &Path) -> io::Result<()> {
    let bytes = fs::read(backup)?;
    if let Some(parent) = target.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(target, bytes)?;
    fs::remove_file(backup)
}

#[cfg(test)]
mod tests {
    use super::*;
    use tempfile::{TempDir, tempdir};

    const SOURCE: &str = "def add(a, b):\n    if a > 0:\n        return a + b\n    return a + b\n";
    const CHECK: &str = "grep -q 'a > 0' src/demo.py";

    fn options(command: &str, mutate_all: bool) -> MutateOptions<'_> {
        MutateOptions {
            covered_lines: None,
            ignore_coverage: true,
            mutate_all,
            lines: None,
            test_command: Some(command),
            fast_test_command: None,
            timeout_factor: 10.0,
            mutation_warning: 50,
            max_workers: Some(1),
            memory: MemoryBudget::fixed(u64::MAX, 4 << 30),
            read_memory: memory::group_memory_bytes,
        }
    }

    fn refusing(_pgid: i32) -> io::Result<u64> {
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    // MU-46 rule 15: a group that cannot be read ends the run in a mutant run. The file gets no
    // snapshot, the source stays, and the result is the error.
    #[test]
    fn mu_46_an_unreadable_group_stops_the_run_and_writes_no_snapshot() {
        let (root, path) = project(SOURCE);
        let command = format!("{CHECK} || sleep 30");
        let opts = MutateOptions {
            read_memory: refusing,
            ..options(&command, true)
        };
        let result = run(&path, root.path(), &opts);
        assert_eq!(result.unreadable.as_deref(), Some("permission denied"));
        assert!(!result.baseline_failed && result.forms.is_empty());
        let snapshot = metrics::snapshot_path(root.path(), "demo").expect("snapshot path");
        assert!(!snapshot.exists());
        assert_eq!(fs::read_to_string(&path).expect("read"), SOURCE);
    }

    // MU-46 rule 15: a baseline that cannot be read is no `Baseline failed` result. The sole
    // worker baseline and the root baseline both return the error, and an error is never cached.
    #[test]
    fn mu_46_a_baseline_that_cannot_be_read_returns_the_error() {
        let (root, path) = project(SOURCE);
        let opts = MutateOptions {
            read_memory: refusing,
            ..options("sleep 30", true)
        };
        let result = run(&path, root.path(), &opts);
        assert_eq!(result.unreadable.as_deref(), Some("permission denied"));
        assert!(!result.baseline_failed && result.baseline_message.is_empty());
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 1, refusing);
        let error = measure_baseline(
            &CommandRunner::default(),
            &Command::Shell("sleep 30".to_owned()),
            dir.path(),
            &pool,
        );
        assert_eq!(error.err().as_deref(), Some("permission denied"));
        let mut cache = BaselineCache::new();
        let key = || ("k".to_owned(), "c".to_owned());
        assert!(cached_baseline(&mut cache, key(), || Err("denied".to_owned())).is_err());
        assert!(cache.is_empty(), "an error is not cached");
        let measured = || {
            Ok(Measured {
                passed: true,
                seconds: 1.5,
                tail: String::new(),
                memory_killed: false,
            })
        };
        assert!(
            (cached_baseline(&mut cache, key(), measured)
                .unwrap()
                .seconds
                - 1.5)
                .abs()
                < 1e-9
        );
        let hit = cached_baseline(&mut cache, key(), || Err("never called".to_owned()));
        assert!(hit.is_ok(), "a hit measures nothing");
    }

    // MU-46: the notice prints once per run, not once per file.
    #[test]
    fn mu_46_the_notice_is_taken_once_per_run() {
        let mut noticed = false;
        let text = || Some("notice".to_string());
        assert_eq!(take_notice(&mut noticed, text()), text());
        assert!(noticed);
        assert_eq!(take_notice(&mut noticed, text()), None);
        let mut none = false;
        assert_eq!(take_notice(&mut none, None), None);
    }

    const MIB: u64 = 1024 * 1024;

    /// A command that prints `held`, then touches `megabytes` of memory and waits.
    fn holding(megabytes: u64) -> Command {
        Command::Shell(format!(
            "python3 -c \"import time; print('held', flush=True); b = bytearray({megabytes} * 1024 * 1024); b[::4096] = b'x' * len(b[::4096]); time.sleep(30)\""
        ))
    }

    fn measure(command: &Command, budget: u64) -> Measured {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(budget, 1, memory::group_memory_bytes);
        measure_baseline(&CommandRunner::default(), command, dir.path(), &pool)
            .expect("the memory is readable")
    }

    // MU-46 rule 5: a root baseline that allocates more than the budget fails with a memory kill,
    // and the failure writes the reason and the last line after its first line.
    #[test]
    fn mu_46_root_baseline_over_the_budget_reports_the_memory_reason() {
        let command = holding(200);
        let measured = measure(&command, 32 * MIB);
        assert!(!measured.passed && measured.memory_killed);
        let budget = MemoryBudget::fixed(u64::MAX, 32 * MIB);
        let failure = baseline_failure("src/x.py", &command, &measured, budget);
        assert!(failure.baseline_failed);
        let lines: Vec<&str> = failure.baseline_message.lines().collect();
        assert!(
            lines[0].starts_with("Baseline failed for src/x.py: "),
            "{lines:?}"
        );
        assert_eq!(lines[1], "memory limit of 32 MiB");
        assert_eq!(lines[2], budget.baseline_message());
        assert_eq!(lines[3], "held");
        assert!(
            !failure
                .baseline_message
                .contains("The command passes alone.")
        );
    }

    // MU-46 rule 5: a budget at the cap says that nothing is left to raise.
    #[test]
    fn mu_46_root_baseline_at_the_cap_says_to_fix_the_tests() {
        let measured = Measured {
            passed: false,
            seconds: 0.0,
            tail: String::new(),
            memory_killed: true,
        };
        let budget = MemoryBudget::fixed(32 * MIB, 32 * MIB);
        let failure = baseline_failure("src/x.py", &Command::Shell("t".into()), &measured, budget);
        assert_eq!(
            failure.baseline_message,
            "Baseline failed for src/x.py: t\nmemory limit of 32 MiB\nMutator cannot run: the baseline tests need more than the memory cap of 32 MiB. Fix the tests."
        );
    }

    // MU-46 rule 5: a baseline under the budget keeps its result, and a failure that is not a
    // memory kill gets no memory text.
    #[test]
    fn mu_46_root_baseline_under_the_budget_keeps_its_result() {
        let passed = measure(&Command::Shell("exit 0".into()), 4096 * MIB);
        assert!(passed.passed && !passed.memory_killed && passed.tail.is_empty());
        let command = Command::Shell("echo noise; exit 3".into());
        let failed = measure(&command, 4096 * MIB);
        assert!(!failed.passed && !failed.memory_killed);
        assert_eq!(failed.tail, "noise");
        let budget = MemoryBudget::fixed(u64::MAX, 4096 * MIB);
        let result = baseline_failure("src/x.py", &command, &failed, budget);
        assert_eq!(
            result.baseline_message,
            "Baseline failed for src/x.py: echo noise; exit 3\nnoise"
        );
    }

    // MU-46 rule 5: a worker baseline that its own memory killed gets the lines of rule 5 after
    // the reason, and no line that the command passes alone.
    #[test]
    fn mu_46_a_worker_baseline_over_the_budget_by_itself_fails_with_the_memory_message() {
        let budget = MemoryBudget::fixed(u64::MAX, 32 * MIB);
        let failure = WorkerFailure {
            worker: 1,
            reason: memory::limit_reason(budget.budget),
            output: "held\n".into(),
            command: "t".into(),
            passes_alone: false,
            memory_killed: true,
        };
        let result = worker_baseline_failure("src/x.py", &failure, budget);
        assert_eq!(
            result.baseline_message,
            format!(
                "Baseline failed for src/x.py in worker 1: t\nmemory limit of 32 MiB\n{}\nheld",
                budget.baseline_message()
            )
        );
        let plain = WorkerFailure {
            reason: "exit code 1".into(),
            memory_killed: false,
            passes_alone: true,
            ..failure
        };
        let result = worker_baseline_failure("src/x.py", &plain, budget);
        assert_eq!(
            result.baseline_message,
            "Baseline failed for src/x.py in worker 1: t\nexit code 1\nThe command passes alone. Run with --max-workers 1.\nheld"
        );
    }

    fn project(source: &str) -> (TempDir, PathBuf) {
        let root = tempdir().expect("tempdir");
        fs::create_dir_all(root.path().join("src")).expect("mkdir");
        let path = root.path().join("src").join("demo.py");
        fs::write(&path, source).expect("write source");
        (root, path)
    }

    fn call_log() -> (TempDir, PathBuf) {
        let dir = tempdir().expect("tempdir");
        let log = dir.path().join("calls.log");
        (dir, log)
    }

    fn counted_command(log: &Path, check: &str) -> String {
        format!("echo call >> '{}'; {check}", log.display())
    }

    fn calls(log: &Path) -> usize {
        fs::read_to_string(log).map_or(0, |text| text.lines().count())
    }

    fn run(path: &Path, root: &Path, opts: &MutateOptions) -> RunResult {
        mutate_file(
            path,
            root,
            &CommandRunner::default(),
            opts,
            &mut Baselines::new(),
        )
    }

    // MU-19: mutate_all runs the baseline plus every site, and writes a snapshot.
    #[test]
    fn mu_19_mutate_all_runs_every_site_and_writes_snapshot() {
        let (root, path) = project(SOURCE);
        let (_dir, log) = call_log();
        let command = counted_command(&log, CHECK);
        let result = run(&path, root.path(), &options(&command, true));
        let form = &result.forms[0];
        assert_eq!(form.id, "defn/add");
        assert_eq!(form.namespace, "demo");
        assert_eq!((form.killed, form.survived, form.sites), (2, 2, 4));
        // one baseline in the sole worker, and every site
        assert_eq!(calls(&log), 1 + form.sites);
        assert_eq!(fs::read_to_string(&path).expect("read"), SOURCE);
        let snapshot = metrics::snapshot_path(root.path(), "demo").expect("snapshot path");
        assert!(snapshot.is_file());
    }

    // MU-19: an unchanged rerun reruns only the survivors; killed sites carry forward.
    #[test]
    fn mu_19_unchanged_rerun_runs_only_the_survivors() {
        let (root, path) = project(SOURCE);
        let (_dir, log) = call_log();
        let command = counted_command(&log, CHECK);
        run(&path, root.path(), &options(&command, true));
        let before = calls(&log);
        let second = run(&path, root.path(), &options(&command, false));
        // one baseline in the sole worker, and the two surviving sites
        assert_eq!(calls(&log) - before, 1 + 2);
        let form = &second.forms[0];
        assert_eq!((form.killed, form.survived), (2, 2));
    }

    // MU-19: a changed function reruns all of its sites.
    #[test]
    fn mu_19_changed_function_reruns_all_its_sites() {
        let (root, path) = project(SOURCE);
        let (_dir, log) = call_log();
        let command = counted_command(&log, CHECK);
        run(&path, root.path(), &options(&command, true));
        let changed = SOURCE.replace("if a > 0:", "if a > 0:  # positive");
        fs::write(&path, &changed).expect("write changed");
        let before = calls(&log);
        run(&path, root.path(), &options(&command, false));
        // one baseline in the sole worker, and all four sites
        assert_eq!(calls(&log) - before, 1 + 4);
    }

    // MU-38: a failing sole worker baseline writes no snapshot and leaves the source untouched.
    #[test]
    fn mu_38_failed_baseline_writes_no_snapshot() {
        let (root, path) = project(SOURCE);
        let result = run(&path, root.path(), &options("false", true));
        assert!(result.baseline_failed);
        let snapshot = metrics::snapshot_path(root.path(), "demo").expect("snapshot path");
        assert!(!snapshot.exists());
        assert_eq!(fs::read_to_string(&path).expect("read"), SOURCE);
    }

    // MU-38: a failing sole worker baseline keeps the bytes of an existing snapshot.
    #[test]
    fn mu_38_failed_baseline_keeps_existing_snapshot_bytes() {
        let (root, path) = project(SOURCE);
        run(&path, root.path(), &options("true", true));
        let snapshot = metrics::snapshot_path(root.path(), "demo").expect("snapshot path");
        let before = fs::read(&snapshot).expect("read snapshot");
        let result = run(&path, root.path(), &options("false", true));
        assert!(result.baseline_failed);
        assert_eq!(fs::read(&snapshot).expect("read snapshot"), before);
    }

    // MU-38: a failing sole worker baseline is flagged so the CLI can exit 2, with no forms.
    #[test]
    fn mu_38_failed_baseline_is_flagged_for_exit_two() {
        let (root, path) = project(SOURCE);
        let result = run(&path, root.path(), &options("false", true));
        assert!(result.baseline_failed);
        assert!(result.baseline_message.starts_with("Baseline failed for "));
        assert!(result.baseline_message.contains("src/demo.py"));
        assert!(result.forms.is_empty());
    }

    // MU-16: uncovered sites are counted and never executed.
    #[test]
    fn mu_16_uncovered_sites_are_counted_and_never_run() {
        let (root, path) = project(SOURCE);
        let (_dir, log) = call_log();
        let command = counted_command(&log, CHECK);
        let empty = LineSet::new();
        let opts = MutateOptions {
            covered_lines: Some(&empty),
            ignore_coverage: false,
            ..options(&command, true)
        };
        let result = run(&path, root.path(), &opts);
        assert_eq!(calls(&log), 0);
        let form = &result.forms[0];
        assert_eq!(
            (form.uncovered, form.killed, form.survived, form.sites),
            (4, 0, 0, 4)
        );
        assert_eq!(result.statuses.len(), 4);
        assert!(result.statuses.values().all(|label| label == "uncovered"));
    }

    // MU-16: a `+` on a continuation line is covered through its statement's anchor line.
    #[test]
    fn mu_16_site_inside_covered_multi_line_statement_is_run() {
        let source = "def add(a, b):\n    return (a\n            + b)\n";
        let (root, path) = project(source);
        let (_dir, log) = call_log();
        let command = counted_command(&log, "grep -q '+ b' src/demo.py");
        let lines = LineSet::from([2]);
        let opts = MutateOptions {
            covered_lines: Some(&lines),
            ignore_coverage: false,
            ..options(&command, true)
        };
        let result = run(&path, root.path(), &opts);
        let form = &result.forms[0];
        assert_eq!(form.uncovered, 0);
        assert_eq!(form.killed, 1);
    }

    // MU-15: the timeout is at least two seconds, scales with the baseline, and saturates.
    #[test]
    fn mu_15_timeout_has_a_two_second_floor_and_saturates() {
        assert_eq!(timeout_for(0.01, 10.0), Duration::from_secs(2));
        assert_eq!(timeout_for(0.5, 10.0), Duration::from_secs(5));
        assert_eq!(timeout_for(0.5, f64::NAN), Duration::from_secs(2));
        assert_eq!(
            timeout_for(f64::INFINITY, 10.0),
            Duration::from_secs(u64::from(u32::MAX))
        );
    }

    // MU-18: an interrupted mutant is restored from its backup and the backup removed.
    #[test]
    fn mu_18_restore_backups_puts_an_interrupted_mutant_back() {
        let root = tempdir().expect("tempdir");
        let source = root.path().join("src").join("demo.py");
        let backup = root.path().join("target/mutator-backup/src/demo.py");
        fs::create_dir_all(source.parent().expect("parent")).expect("mkdir");
        fs::create_dir_all(backup.parent().expect("parent")).expect("mkdir");
        fs::write(&source, "mutated\n").expect("write source");
        fs::write(&backup, "original\n").expect("write backup");
        let restored = restore_backups(root.path());
        assert_eq!(restored, vec![source.clone()]);
        assert_eq!(fs::read_to_string(&source).expect("read"), "original\n");
        assert!(!backup.exists());
    }

    // MU-18: missing directories are recreated and restores run in sorted path order.
    #[test]
    fn mu_18_restore_backups_recreates_directories_in_sorted_order() {
        let root = tempdir().expect("tempdir");
        let base = root.path().join("target/mutator-backup");
        fs::create_dir_all(base.join("src/b")).expect("mkdir");
        fs::write(base.join("src/b/two.py"), "two\n").expect("write");
        fs::write(base.join("src/a.py"), "one\n").expect("write");
        let restored = restore_backups(root.path());
        let src = root.path().join("src");
        assert_eq!(restored, vec![src.join("a.py"), src.join("b/two.py")]);
        assert_eq!(
            fs::read_to_string(src.join("b/two.py")).expect("read"),
            "two\n"
        );
        assert!(!base.join("src/a.py").exists());
    }

    // MU-18: without a backup directory nothing is restored.
    #[test]
    fn mu_18_restore_backups_without_backup_dir_restores_nothing() {
        let root = tempdir().expect("tempdir");
        assert!(restore_backups(root.path()).is_empty());
    }

    // MU-19: without a snapshot, scan marks nothing as changed and prints no footer.
    #[test]
    fn mu_19_scan_without_snapshot_marks_nothing() {
        let (root, path) = project(SOURCE);
        let out = scan_file(&path, root.path(), None, true, None);
        assert!(out.starts_with("Scan: 4 mutation sites in "), "{out}");
        assert!(!out.lines().any(|line| line.starts_with('*')), "{out}");
        assert!(!out.contains("marks a function"), "{out}");
    }

    // MU-19: with a snapshot, only the function whose text changed is starred.
    #[test]
    fn mu_19_scan_stars_only_the_changed_function() {
        let source = format!("{SOURCE}\ndef sub(a, b):\n    return a - b\n");
        let (root, path) = project(&source);
        run(&path, root.path(), &options("true", true));
        fs::write(&path, source.replace("return a - b", "return a * b")).expect("write");
        let out = scan_file(&path, root.path(), None, true, None);
        let starred: Vec<&str> = out
            .lines()
            .filter(|line| line.starts_with('*') && line.contains("[defn"))
            .collect();
        assert!(!starred.is_empty(), "{out}");
        assert!(
            starred.iter().all(|line| line.contains("[defn/sub]")),
            "{out}"
        );
        assert!(
            out.lines()
                .any(|line| line.starts_with(' ') && line.contains("[defn/add]")),
            "{out}"
        );
        assert!(out.ends_with("* marks a function whose text changed since the last snapshot.\n"));
    }

    // MU-16: scan marks every site on an uncovered line when coverage data is in use.
    #[test]
    fn mu_16_scan_marks_sites_on_uncovered_lines() {
        let (root, path) = project(SOURCE);
        let empty = LineSet::new();
        let out = scan_file(&path, root.path(), Some(&empty), false, None);
        assert_eq!(out.matches(" uncovered").count(), 4, "{out}");
    }

    // MU-16: scan marks nothing as uncovered when coverage checks are switched off.
    #[test]
    fn mu_16_scan_with_ignored_coverage_marks_nothing() {
        let (root, path) = project(SOURCE);
        let empty = LineSet::new();
        let out = scan_file(&path, root.path(), Some(&empty), true, None);
        assert!(!out.contains(" uncovered"), "{out}");
    }

    // MU-16: the uncovered-site notice needs missing coverage data, no ignore switch, and sites.
    #[test]
    fn mu_16_uncovered_warning_needs_missing_coverage_and_sites() {
        let lines = LineSet::from([2]);
        let no_data = MutateOptions {
            covered_lines: None,
            ignore_coverage: false,
            ..options("true", false)
        };
        let with_data = MutateOptions {
            covered_lines: Some(&lines),
            ignore_coverage: false,
            ..options("true", false)
        };
        let ignored = MutateOptions {
            covered_lines: None,
            ignore_coverage: true,
            ..options("true", false)
        };
        assert!(
            uncovered_warning("demo.py", 4, &no_data)
                .is_some_and(|message| message.starts_with("No coverage data for demo.py"))
        );
        assert!(uncovered_warning("demo.py", 0, &no_data).is_none());
        assert!(uncovered_warning("demo.py", 4, &with_data).is_none());
        assert!(uncovered_warning("demo.py", 4, &ignored).is_none());
    }

    // MU-19: the mutation warning fires only when more mutants are selected than the limit.
    #[test]
    fn mu_19_many_warning_fires_only_above_the_limit() {
        assert!(many_warning("demo.py", 50, 50).is_none());
        assert_eq!(
            many_warning("demo.py", 51, 50).as_deref(),
            Some("WARNING: 51 covered mutations selected in demo.py.")
        );
    }

    // MU-19: carry-forward keeps a prior outcome only for covered sites in an unchanged form.
    #[test]
    fn mu_19_carry_forward_needs_covered_and_unchanged_form() {
        let (root, path) = project(SOURCE);
        run(&path, root.path(), &options("true", true));
        let root_path = root.path().canonicalize().expect("canonical root");
        let path = path.canonicalize().expect("canonical path");
        let file_key = metrics::source_key(&path, &root_path);
        let history = metrics::load_history(&root_path, &file_key);
        let found = bind::sites_in_file(SOURCE, &path, &root_path, &file_key);
        let digests = bind::form_digests(SOURCE, &path, &root_path);
        let stale: Digests = digests
            .keys()
            .map(|key| (key.clone(), "stale".to_owned()))
            .collect();
        let covered = |flag: bool| -> Coverage {
            found
                .iter()
                .map(|site| (site.mutation_id.clone(), flag))
                .collect()
        };
        assert_eq!(
            carry_forward(&found, &covered(true), &history, &digests).len(),
            4
        );
        assert!(carry_forward(&found, &covered(false), &history, &digests).is_empty());
        assert!(carry_forward(&found, &covered(true), &history, &stale).is_empty());
    }

    // MU-38: a failed baseline message carries the tail of the command output after a newline.
    #[test]
    fn mu_38_failed_baseline_message_includes_output_tail() {
        let (root, path) = project(SOURCE);
        let result = run(&path, root.path(), &options("echo boom; false", true));
        assert!(
            result.baseline_message.ends_with("\nboom"),
            "{}",
            result.baseline_message
        );
    }

    // MU-18: restoring a source rewrites it when its bytes differ from the original.
    #[test]
    fn mu_18_restore_if_dirty_rewrites_a_changed_file() {
        let root = tempdir().expect("tempdir");
        let path = root.path().join("demo.py");
        fs::write(&path, "mutated\n").expect("write");
        restore_if_dirty(&path, b"original\n");
        assert_eq!(fs::read_to_string(&path).expect("read"), "original\n");
    }
}
