// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Port of src/mutator/runner.py.

use std::ffi::{OsStr, OsString};
use std::fs;
use std::io::{self, PipeReader, Read};
use std::os::unix::fs::PermissionsExt;
use std::os::unix::process::{CommandExt, ExitStatusExt};
use std::path::{Path, PathBuf};
use std::process::{self, Child, ExitStatus, Stdio};
use std::sync::atomic::{AtomicI32, Ordering};
use std::thread;
use std::time::{Duration, Instant};

use crate::fs_util::holds_extension;
use crate::memory::{Decision, MemoryShare};
use crate::model::Language;

const POLL_INTERVAL: Duration = Duration::from_millis(5);
const TIMED_OUT_CODE: i32 = 124;
const SPAWN_FAILED_CODE: i32 = 127;
const UNKNOWN_EXIT_CODE: i32 = 1;
/// The code of a run that `SIGKILL` ended: 128 plus the signal, as a shell reports it.
const KILLED_CODE: i32 = 128 + libc::SIGKILL;
/// A run is measured for memory every 50 milliseconds or later (MU-46 rule 4).
const MEMORY_POLL: Duration = Duration::from_millis(50);

/// The number of process groups that the signal handler can list (MU-46 rule 7).
const GROUP_SLOTS: usize = 1024;
/// The signals that kill the running groups before they end the port (MU-46 rule 7).
const KILL_SIGNALS: [libc::c_int; 4] = [libc::SIGINT, libc::SIGQUIT, libc::SIGTERM, libc::SIGHUP];

/// The process group ids of the running commands, 0 for a free slot. The handler of a signal
/// reads it, so it holds atomics and nothing that takes a lock.
static GROUPS: [AtomicI32; GROUP_SLOTS] = [const { AtomicI32::new(0) }; GROUP_SLOTS];

/// A test command: a shell string the user typed, or an argument vector run without a shell.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    Shell(String),
    Argv(Vec<String>),
}

/// The outcome of one command run.
#[derive(Clone, Debug)]
pub struct CommandResult {
    pub code: i32,
    pub timed_out: bool,
    /// The run was killed because of its memory (MU-25, MU-46 rule 4).
    pub memory_killed: bool,
    /// `Some(seen)` when the pool made the run give way beside other commands (MU-46 rule 11).
    /// Then the kill is not a result, and `seen` is the end count for `wait_after`.
    pub gave_way: Option<u64>,
    /// The error text when the memory of the group could not be read three times in a row, which
    /// ends the run (MU-46 rule 15).
    pub unreadable: Option<String>,
    pub seconds: f64,
    pub output: String,
    /// The signal that ended the run, when the tool did not send it itself.
    pub signal: Option<i32>,
    /// The spawn error text, when the command could not start.
    pub start_error: Option<String>,
}

/// Runs commands, printing each one to stderr first when verbose.
#[derive(Clone, Debug, Default)]
pub struct CommandRunner {
    pub verbose: bool,
}

impl CommandRunner {
    /// Run `command` in `cwd`, merging stdout and stderr into `output`. The pool of `share`
    /// kills the run when its memory goes over the budget (MU-25, MU-46 rule 4).
    pub fn run_limited(
        &self,
        command: &Command,
        cwd: &Path,
        timeout: Option<Duration>,
        share: MemoryShare<'_>,
    ) -> CommandResult {
        if self.verbose {
            eprintln!("+ ({}) {}", cwd.display(), display_command(command));
        }
        let started = Instant::now();
        let (finish, output) = execute(command, cwd, timeout, share);
        CommandResult {
            code: finish.code,
            timed_out: finish.timed_out,
            memory_killed: finish.memory_killed,
            gave_way: finish.gave_way,
            unreadable: finish.unreadable,
            seconds: started.elapsed().as_secs_f64(),
            output,
            signal: finish.signal,
            start_error: finish.start_error,
        }
    }
}

/// A shell-looking rendering. An argument vector is quoted so it can be pasted.
pub fn display_command(command: &Command) -> String {
    match command {
        Command::Shell(text) => text.clone(),
        Command::Argv(parts) => parts
            .iter()
            .map(String::as_str)
            .map(shell_quote)
            .collect::<Vec<_>>()
            .join(" "),
    }
}

/// A stable identity for a command, used as a baseline cache key.
pub fn command_key(command: &Command) -> String {
    match command {
        Command::Shell(text) => format!("sh\0{text}"),
        Command::Argv(parts) => std::iter::once("argv")
            .chain(parts.iter().map(String::as_str))
            .collect::<Vec<_>>()
            .join("\0"),
    }
}

/// The nearest directory at or above `start` that holds `marker`, never above `stop`.
pub fn nearest(start: &Path, marker: &str, stop: &Path) -> Option<PathBuf> {
    let start_dir = if start.is_dir() {
        start
    } else {
        start.parent()?
    };
    let stop = resolved(stop);
    let mut current = resolved(start_dir);
    loop {
        if current.join(marker).is_file() {
            return Some(current);
        }
        if current == stop {
            return None;
        }
        current = current.parent()?.to_path_buf();
    }
}

/// The test command and the directory it runs in.
///
/// A user override stays a shell string. Every generated command is an argument vector,
/// so a package path is one argument.
pub fn test_plan(
    root: &Path,
    source: &Path,
    language: Language,
    override_command: Option<&str>,
) -> (Command, PathBuf) {
    let root = resolved(root);
    match override_command.filter(|text| !text.is_empty()) {
        Some(text) => (Command::Shell(text.to_string()), root),
        None => plan(language, &root, source),
    }
}

/// How a run ended.
#[derive(Default)]
struct Finish {
    code: i32,
    timed_out: bool,
    memory_killed: bool,
    gave_way: Option<u64>,
    unreadable: Option<String>,
    /// The run killed its group: a timeout, a memory kill, or a wait error.
    killed: bool,
    signal: Option<i32>,
    start_error: Option<String>,
}

fn execute(
    command: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    share: MemoryShare<'_>,
) -> (Finish, String) {
    execute_in(&GROUPS, command, cwd, timeout, share)
}

/// Runs `command` and lists its process group in `slots` while it runs (MU-46 rule 7).
fn execute_in(
    slots: &[AtomicI32],
    command: &Command,
    cwd: &Path,
    timeout: Option<Duration>,
    share: MemoryShare<'_>,
) -> (Finish, String) {
    let (mut child, reader) = match spawn(command, cwd) {
        Ok(parts) => parts,
        Err(error) => {
            let text = error.to_string();
            let failed = Finish {
                code: SPAWN_FAILED_CODE,
                start_error: Some(text.clone()),
                ..Finish::default()
            };
            return (failed, text);
        }
    };
    let mut slot = i32::try_from(child.id())
        .ok()
        .and_then(|pgid| take_slot(slots, pgid));
    let drain = thread::spawn(move || read_all(reader));
    let finish = run_started(&mut child, timeout, share);
    release(&finish, share);
    // A process outside the group can hold the pipe, so a killed run clears its slot first.
    if finish.killed {
        clear_slot(slots, slot.take());
    }
    let output = drain.join().unwrap_or_default();
    clear_slot(slots, slot.take());
    (finish, output)
}

/// How a command of `run_session` ended.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SessionRun {
    /// The exit code, 128 plus the signal for a run that a signal ended.
    pub code: i32,
    /// The signal that ended the run, when the tool did not send it itself.
    pub signal: Option<i32>,
    /// The pool killed the run because its own memory went over the budget (MU-46 rule 8).
    pub memory_killed: bool,
    /// The error text when the memory of the group could not be read (MU-46 rule 15).
    pub unreadable: Option<String>,
}

/// Runs `process` with its stdout and stderr as the caller set them, no standard input, and no
/// controlling terminal, because it starts in its own session (MU-46 rule 8). The session leader
/// has the process group id of its pid, so the memory read, the kill and the list of rule 7 work
/// as for `run_limited`. A memory kill is the result, because the command runs alone.
pub fn run_session(
    process: &mut process::Command,
    share: MemoryShare<'_>,
) -> io::Result<SessionRun> {
    run_session_in(&GROUPS, process, share)
}

/// The result of `setsid` from its return value: the pid of the new session, or -1 with the OS
/// error. It calls only async-signal-safe functions, so `pre_exec` can use it.
fn setsid_result(rc: libc::pid_t) -> io::Result<()> {
    if rc == -1 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn run_session_in(
    slots: &[AtomicI32],
    process: &mut process::Command,
    share: MemoryShare<'_>,
) -> io::Result<SessionRun> {
    process.stdin(Stdio::null());
    // SAFETY: `setsid` is async-signal-safe and the closure touches nothing else.
    unsafe {
        process.pre_exec(|| setsid_result(libc::setsid()));
    }
    let mut child = process.spawn()?;
    let slot = i32::try_from(child.id())
        .ok()
        .and_then(|pgid| take_slot(slots, pgid));
    let finish = run_started(&mut child, None, share);
    release(&finish, share);
    clear_slot(slots, slot);
    Ok(SessionRun {
        code: finish.code,
        signal: finish.signal,
        memory_killed: finish.memory_killed,
        unreadable: finish.unreadable,
    })
}

/// Lists `pgid` in the first free slot. A full slice skips the entry.
fn take_slot(slots: &[AtomicI32], pgid: i32) -> Option<usize> {
    slots.iter().position(|slot| {
        slot.compare_exchange(0, pgid, Ordering::SeqCst, Ordering::SeqCst)
            .is_ok()
    })
}

fn clear_slot(slots: &[AtomicI32], index: Option<usize>) {
    if let Some(index) = index {
        slots[index].store(0, Ordering::SeqCst);
    }
}

/// Kills each listed process group with `SIGKILL`. It takes no lock and does not allocate,
/// so the handler of a signal can call it.
fn kill_groups(slots: &[AtomicI32]) {
    // SAFETY: `kill` is async-signal-safe, and `-pgid` names a group of a command.
    kill_groups_with(slots, |pgid| unsafe {
        libc::kill(-pgid, libc::SIGKILL);
    });
}

/// Calls `kill` with each positive group id in `slots`. A free slot holds 0, and a group id of
/// 0 or below would name the caller's group or every process.
fn kill_groups_with(slots: &[AtomicI32], mut kill: impl FnMut(i32)) {
    for slot in slots {
        let pgid = slot.load(Ordering::SeqCst);
        if pgid > 0 {
            kill(pgid);
        }
    }
}

/// Kills the running groups, then ends the port by the same signal. `SA_RESETHAND` put the
/// default action back, so `raise` ends the whole process when the handler returns.
extern "C" fn on_signal(signal: libc::c_int) {
    kill_groups(&GROUPS);
    // SAFETY: `raise` is async-signal-safe.
    unsafe { libc::raise(signal) };
}

/// Whether the port takes a signal, from its current disposition. A signal that is ignored
/// stays ignored, for example `SIGHUP` under `nohup`.
fn should_install(disposition: libc::sighandler_t) -> bool {
    disposition != libc::SIG_IGN
}

/// Installs the handler for `SIGINT`, `SIGQUIT`, `SIGTERM` and `SIGHUP` unless the port ignores
/// the signal (MU-46 rule 7). It runs once from `main`.
pub fn install_signal_handlers() {
    for signal in KILL_SIGNALS {
        // SAFETY: `sigaction` gets zeroed structs that it fills or reads, and a handler that
        // only calls async-signal-safe functions.
        unsafe {
            let mut current: libc::sigaction = std::mem::zeroed();
            if libc::sigaction(signal, std::ptr::null(), &mut current) != 0
                || !should_install(current.sa_sigaction)
            {
                continue;
            }
            let mut action: libc::sigaction = std::mem::zeroed();
            action.sa_sigaction = on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t;
            action.sa_flags = libc::SA_RESETHAND;
            libc::sigemptyset(&mut action.sa_mask);
            libc::sigaction(signal, &action, std::ptr::null_mut());
        }
    }
}

fn spawn(command: &Command, cwd: &Path) -> io::Result<(Child, PipeReader)> {
    let (reader, writer) = io::pipe()?;
    let mut process = build_process(command)?;
    process
        .current_dir(cwd)
        .env("PYTHONDONTWRITEBYTECODE", "1")
        .stdout(Stdio::from(writer.try_clone()?))
        .stderr(Stdio::from(writer))
        .process_group(0);
    if let Some(path) = worker_python_path(cwd) {
        process.env("PYTHONPATH", path);
    }
    let child = process.spawn()?;
    Ok((child, reader))
}

fn build_process(command: &Command) -> io::Result<process::Command> {
    match command {
        Command::Shell(text) => {
            let mut process = process::Command::new("sh");
            process.arg("-c").arg(text);
            Ok(process)
        }
        Command::Argv(argv) => {
            let (program, args) = argv.split_first().ok_or_else(|| {
                io::Error::new(io::ErrorKind::InvalidInput, "empty argument vector")
            })?;
            let mut process = process::Command::new(program);
            process.args(args);
            Ok(process)
        }
    }
}

fn read_all(mut reader: PipeReader) -> String {
    let mut bytes = Vec::new();
    // A read error ends the capture; the bytes read before it are kept.
    let _ = reader.read_to_end(&mut bytes);
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Why `wait_for` stopped waiting.
#[derive(Debug)]
enum Wait {
    Exited(ExitStatus),
    TimedOut,
    /// The pool killed the run. `Some(seen)` when it gave way (MU-46 rule 11).
    OverMemory(Option<u64>),
    /// The memory of the group could not be read three times in a row (MU-46 rule 15).
    Unreadable(String),
}

/// Releases the slot of a command that ended. A memory kill has released it already, in the pool.
fn release(finish: &Finish, share: MemoryShare<'_>) {
    if !finish.memory_killed {
        share.end();
    }
}

/// The group id of a child, which is its pid because the child leads its own group. 0 when the pid
/// does not fit, and the pool skips such an entry.
fn group_of(child: &Child) -> i32 {
    i32::try_from(child.id()).unwrap_or_default()
}

/// Enters the child in the pool and waits for it. A run that starts after the pool stopped is
/// killed at once (MU-46 rule 15).
fn run_started(child: &mut Child, timeout: Option<Duration>, share: MemoryShare<'_>) -> Finish {
    if share.start(group_of(child)) {
        kill_group_and_reap(child);
        return Finish {
            code: KILLED_CODE,
            killed: true,
            ..Finish::default()
        };
    }
    finish(child, timeout, share)
}

fn finish(child: &mut Child, timeout: Option<Duration>, share: MemoryShare<'_>) -> Finish {
    let outcome = wait_for(child, timeout, memory_watch(child, share));
    if let Ok(Wait::Exited(status)) = outcome {
        return Finish {
            code: exit_code(status),
            signal: status.signal(),
            ..Finish::default()
        };
    }
    if let Ok(Wait::Unreadable(error)) = &outcome {
        // The pool kills the groups of the active commands, this one included, and the others stop.
        share.stop(error.clone());
    }
    kill_group_and_reap(child);
    let ended = match outcome {
        Ok(Wait::TimedOut) => Finish {
            code: TIMED_OUT_CODE,
            timed_out: true,
            ..Finish::default()
        },
        Ok(Wait::OverMemory(gave_way)) => Finish {
            code: KILLED_CODE,
            memory_killed: true,
            gave_way,
            ..Finish::default()
        },
        Ok(Wait::Unreadable(error)) => Finish {
            code: KILLED_CODE,
            unreadable: Some(error),
            ..Finish::default()
        },
        _ => Finish {
            code: UNKNOWN_EXIT_CODE,
            ..Finish::default()
        },
    };
    Finish {
        killed: true,
        ..ended
    }
}

/// The number of failed reads in a row that ends the run (MU-46 rule 15).
const READ_FAILURES: u32 = 3;

/// Whether the run ends after `failures` failed reads in a row.
fn read_failure_ends_the_run(failures: u32) -> bool {
    failures >= READ_FAILURES
}

/// The count of failed reads in a row after one more read. A good read sets it to 0.
fn failures_after(failures: u32, read_worked: bool) -> u32 {
    if read_worked {
        u32::default()
    } else {
        failures.saturating_add(1)
    }
}

/// Reads the memory of a process group and stores it in the slot of its command.
struct MemoryWatch<'a> {
    pgid: i32,
    last: Instant,
    /// Failed reads in a row.
    failures: u32,
    share: MemoryShare<'a>,
}

/// Whether a watch reads again, from the time since the start or the last read (MU-46 rule 4).
fn read_due(elapsed: Duration) -> bool {
    elapsed.checked_sub(MEMORY_POLL).is_some()
}

impl MemoryWatch<'_> {
    /// What the pool says after a read. Keep when it is too soon to read again, and after a failed
    /// read that is not the third in a row. The error text when the third read in a row fails.
    fn poll(&mut self) -> Result<Decision, String> {
        if !read_due(self.last.elapsed()) {
            return Ok(Decision::Keep);
        }
        self.last = Instant::now();
        let read = (self.share.reader())(self.pgid);
        self.failures = failures_after(self.failures, read.is_ok());
        match read {
            Ok(used) => Ok(self.share.store(used)),
            Err(error) if read_failure_ends_the_run(self.failures) => Err(error.to_string()),
            Err(_) => Ok(Decision::Keep),
        }
    }
}

fn memory_watch<'a>(child: &Child, share: MemoryShare<'a>) -> Option<MemoryWatch<'a>> {
    Some(MemoryWatch {
        pgid: i32::try_from(child.id()).ok()?,
        last: Instant::now(),
        failures: u32::default(),
        share,
    })
}

/// What the watch decides.
fn over_memory(watch: &mut Option<MemoryWatch<'_>>) -> Result<Decision, String> {
    watch.as_mut().map_or(Ok(Decision::Keep), MemoryWatch::poll)
}

fn wait_for(
    child: &mut Child,
    timeout: Option<Duration>,
    mut watch: Option<MemoryWatch<'_>>,
) -> io::Result<Wait> {
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Wait::Exited(status));
        }
        // Some once the elapsed time reaches the limit.
        if timeout.is_some_and(|limit| started.elapsed().checked_sub(limit).is_some()) {
            return Ok(Wait::TimedOut);
        }
        match over_memory(&mut watch) {
            Ok(Decision::Keep) => {}
            Ok(Decision::GiveWay { seen }) => return Ok(Wait::OverMemory(Some(seen))),
            Ok(Decision::KillOwn) => return Ok(Wait::OverMemory(None)),
            Err(error) => return Ok(Wait::Unreadable(error)),
        }
        thread::sleep(POLL_INTERVAL);
    }
}

fn kill_group_and_reap(child: &mut Child) {
    if let Ok(pid) = i32::try_from(child.id()) {
        // SAFETY: `pid` is the child's pid and the child was spawned with `process_group(0)`,
        // so `-pid` names its own process group. The child is not reaped yet, so the pid and
        // the group id cannot be reused by another process before this call.
        unsafe { libc::kill(-pid, libc::SIGKILL) };
    }
    let _ = child.wait();
}

fn exit_code(status: ExitStatus) -> i32 {
    status
        .code()
        .or_else(|| status.signal().map(|signal| 128 + signal))
        .unwrap_or(UNKNOWN_EXIT_CODE)
}

fn shell_quote(part: &str) -> String {
    if !part.is_empty() && part.chars().all(is_shell_safe) {
        return part.to_string();
    }
    format!("'{}'", part.replace('\'', r#"'"'"'"#))
}

fn is_shell_safe(character: char) -> bool {
    character.is_ascii_alphanumeric() || "_@%+=:,./-".contains(character)
}

fn worker_python_path(cwd: &Path) -> Option<OsString> {
    let worker = worker_home(cwd)?;
    let mut entries = source_entries(cwd, &worker);
    if let Some(current) = std::env::var_os("PYTHONPATH").filter(|value| !value.is_empty()) {
        entries.push(current);
    }
    if entries.is_empty() {
        return None;
    }
    Some(join_path_list(&entries))
}

fn worker_home(cwd: &Path) -> Option<PathBuf> {
    cwd.ancestors()
        .find(|candidate| is_worker_home(candidate))
        .map(Path::to_path_buf)
}

fn is_worker_home(candidate: &Path) -> bool {
    let Some(run) = candidate.parent() else {
        return false;
    };
    let Some(workers) = run.parent() else {
        return false;
    };
    name(candidate).starts_with("worker-")
        && name(run).starts_with("run-")
        && name(workers) == "mutation-workers"
}

fn name(path: &Path) -> &str {
    path.file_name().and_then(OsStr::to_str).unwrap_or("")
}

fn source_entries(cwd: &Path, worker: &Path) -> Vec<OsString> {
    let candidates = [
        cwd.join("src"),
        cwd.to_path_buf(),
        worker.join("src"),
        worker.to_path_buf(),
    ];
    let mut found: Vec<PathBuf> = Vec::new();
    for directory in candidates {
        if !found.contains(&directory) && directory.is_dir() {
            found.push(directory);
        }
    }
    found.into_iter().map(PathBuf::into_os_string).collect()
}

fn join_path_list(entries: &[OsString]) -> OsString {
    let mut joined = OsString::new();
    for (index, entry) in entries.iter().enumerate() {
        if index > 0 {
            joined.push(":");
        }
        joined.push(entry);
    }
    joined
}

fn plan(language: Language, root: &Path, source: &Path) -> (Command, PathBuf) {
    match language {
        Language::Clojure => {
            let directory = nearest_marker(source, root, &["deps.edn", "bb.edn"]);
            (clojure_command(&directory), directory)
        }
        Language::Java | Language::Go => marked_plan(language, root, source),
        Language::TypeScript => {
            let directory = nearest_marker(source, root, &["package.json"]);
            (argv(["npm", "test"]), directory)
        }
        Language::Rust => {
            let directory = nearest_marker(source, root, &["Cargo.toml"]);
            (argv(["cargo", "test"]), directory)
        }
        Language::Python => {
            let directory =
                nearest_marker(source, root, &["pyproject.toml", "pytest.ini", "setup.cfg"]);
            (python_command(&directory), directory)
        }
        // MU-43: C# runs `dotnet test` at the nearest solution folder, else in the root.
        Language::CSharp => {
            let directory = nearest_extension(source, root, &["sln", "slnx"])
                .unwrap_or_else(|| root.to_path_buf());
            (argv(["dotnet", "test"]), directory)
        }
        Language::Blood => {
            let directory = nearest_marker(source, root, &["package.blood"]);
            (argv(["blood", "test"]), directory)
        }
    }
}

/// The test command of the two languages that run a marked test in their build tool.
fn marked_plan(language: Language, root: &Path, source: &Path) -> (Command, PathBuf) {
    if matches!(language, Language::Go) {
        let directory = nearest_marker(source, root, &["go.mod"]);
        let package = go_package(&directory, source);
        (
            argv(["go", "test", "-count=1", package.as_str()]),
            directory,
        )
    } else {
        let directory = nearest_marker(source, root, &["pom.xml"]);
        (
            argv(["mvn", "-q", "test", "-DexcludeTags=no-mutate"]),
            directory,
        )
    }
}

/// The nearest directory at or above `start` that holds a file with one of `extensions`, never above
/// `stop`. It is the walk of `nearest` for a file extension (MU-43).
fn nearest_extension(start: &Path, stop: &Path, extensions: &[&str]) -> Option<PathBuf> {
    let start_dir = if start.is_dir() {
        start
    } else {
        start.parent()?
    };
    let stop = resolved(stop);
    let mut current = resolved(start_dir);
    loop {
        if holds_extension(&current, extensions) {
            return Some(current);
        }
        if current == stop {
            return None;
        }
        current = current.parent()?.to_path_buf();
    }
}

pub fn nearest_marker(source: &Path, root: &Path, markers: &[&str]) -> PathBuf {
    markers
        .iter()
        .find_map(|marker| nearest(source, marker, root))
        .unwrap_or_else(|| root.to_path_buf())
}

fn argv<'a>(parts: impl IntoIterator<Item = &'a str>) -> Command {
    Command::Argv(parts.into_iter().map(str::to_string).collect())
}

fn clojure_command(directory: &Path) -> Command {
    if let Some(command) = babashka_command(directory) {
        return command;
    }
    deps_command(&read(&directory.join("deps.edn")))
}

fn babashka_command(directory: &Path) -> Option<Command> {
    let bb = directory.join("bb.edn");
    if !bb.is_file() || directory.join("deps.edn").is_file() {
        return None;
    }
    if read(&bb).contains("spec") {
        Some(argv(["bb", "spec", "--tag", "~no-mutate"]))
    } else {
        Some(argv(["bb", "test"]))
    }
}

fn deps_command(text: &str) -> Command {
    match (text.contains(":spec"), text.contains("speclj")) {
        (true, true) => argv(["clj", "-M:spec", "--tag", "~no-mutate"]),
        (true, false) => argv(["clj", "-M:spec"]),
        (false, _) => argv(["clj", "-M:test"]),
    }
}

fn python_command(directory: &Path) -> Command {
    let interpreter = project_interpreter(directory);
    if uses_pytest(directory) {
        argv([interpreter.as_str(), "-m", "pytest"])
    } else {
        argv([interpreter.as_str(), "-m", "unittest", "discover"])
    }
}

fn uses_pytest(directory: &Path) -> bool {
    directory.join("pytest.ini").is_file()
        || directory.join("conftest.py").is_file()
        || read(&directory.join("pyproject.toml")).contains("pytest")
        || read(&directory.join("setup.cfg")).contains("pytest")
}

/// The project's virtualenv, or `python3` when the project has none.
///
/// The path stays absolute and the symlink is left in place: a worker does not link `.venv`,
/// and resolving `bin/python` would leave the virtualenv.
fn project_interpreter(directory: &Path) -> String {
    [".venv", "venv"]
        .iter()
        .map(|name| directory.join(name).join("bin").join("python"))
        .find(|candidate| is_executable_file(candidate))
        .map_or_else(
            || "python3".to_string(),
            |candidate| absolute(&candidate).display().to_string(),
        )
}

fn is_executable_file(path: &Path) -> bool {
    fs::metadata(path).is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & 0o111 != 0)
}

fn go_package(directory: &Path, source: &Path) -> String {
    let source_dir = resolved(source);
    let relative = source_dir
        .parent()
        .and_then(|dir| dir.strip_prefix(resolved(directory)).ok());
    match relative {
        Some(relative) if !relative.as_os_str().is_empty() => {
            format!("./{}", relative.display())
        }
        _ => ".".to_string(),
    }
}

fn read(path: &Path) -> String {
    fs::read_to_string(path).unwrap_or_default()
}

fn resolved(path: &Path) -> PathBuf {
    fs::canonicalize(path).unwrap_or_else(|_| absolute(path))
}

fn absolute(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::memory::{self, MemoryPool};
    use crate::model::Language;
    use std::os::unix::fs::symlink;
    use std::sync::{Mutex, PoisonError};
    use std::time::{Duration, Instant};
    use tempfile::tempdir;

    fn shell(text: &str) -> Command {
        Command::Shell(text.to_string())
    }

    fn run_in(command: &Command, cwd: &Path) -> CommandResult {
        run_unlimited(command, cwd, None)
    }

    /// Runs with a pool of one slot whose budget no run reaches.
    fn run_unlimited(command: &Command, cwd: &Path, timeout: Option<Duration>) -> CommandResult {
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        CommandRunner::default().run_limited(command, cwd, timeout, pool.share(0))
    }

    fn write_file(path: &Path, text: &str) {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).expect("create parent directory");
        }
        fs::write(path, text).expect("write fixture file");
    }

    fn write_executable(path: &Path) {
        write_file(path, "#!/bin/sh\n");
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).expect("chmod fixture");
    }

    fn display(path: &Path) -> String {
        path.display().to_string()
    }

    static ENV_LOCK: Mutex<()> = Mutex::new(());

    /// Runs `body` with PYTHONPATH set to `value` (or unset), then restores the previous value.
    fn with_python_path<T>(value: Option<&str>, body: impl FnOnce() -> T) -> T {
        let _guard = ENV_LOCK.lock().unwrap_or_else(PoisonError::into_inner);
        let previous = std::env::var_os("PYTHONPATH");
        set_python_path(value.map(OsStr::new));
        let result = body();
        set_python_path(previous.as_deref());
        result
    }

    fn set_python_path(value: Option<&OsStr>) {
        // SAFETY: every caller holds ENV_LOCK, so no other test in this module changes the environment at the same time.
        unsafe {
            match value {
                Some(value) => std::env::set_var("PYTHONPATH", value),
                None => std::env::remove_var("PYTHONPATH"),
            }
        }
    }

    fn python_path_in(cwd: &Path) -> String {
        run_in(&shell(r#"printf %s "$PYTHONPATH""#), cwd).output
    }

    // MU-14: the baseline runs the test command and keeps its exit status.
    #[test]
    fn mu_14_exit_code_is_the_child_exit_code() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(&shell("exit 3"), dir.path());
        assert_eq!(result.code, 3);
        assert!(!result.timed_out);
    }

    // MU-14: a child killed by a signal reports 128 plus the signal number.
    #[test]
    fn mu_14_signal_exit_is_128_plus_signal() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(&shell("kill -9 $$"), dir.path());
        assert_eq!(result.code, 137);
    }

    // MU-14: stdout and stderr end up in one output string.
    #[test]
    fn mu_14_output_merges_stdout_and_stderr() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(&shell("echo out; echo err >&2"), dir.path());
        assert_eq!(result.output, "out\nerr\n");
    }

    // MU-14: a missing program is a spawn failure with exit code 127.
    #[test]
    fn mu_14_missing_binary_exits_127() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(&argv(["mu-no-such-binary-xyz"]), dir.path());
        assert_eq!(result.code, 127);
        assert!(!result.timed_out && !result.memory_killed);
        assert!(!result.output.is_empty());
    }

    // MU-14: an empty argument vector cannot spawn, so it reports 127 without panicking.
    #[test]
    fn mu_14_empty_argv_exits_127() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(&Command::Argv(Vec::new()), dir.path());
        assert_eq!(result.code, 127);
    }

    // MU-14: an argument vector never goes through a shell.
    #[test]
    fn mu_14_argv_is_not_split_by_a_shell() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(&argv(["/bin/echo", "a;echo no"]), dir.path());
        assert_eq!(result.code, 0);
        assert_eq!(result.output, "a;echo no\n");
    }

    // MU-14: the child never writes Python bytecode.
    #[test]
    fn mu_14_python_writes_no_bytecode() {
        let dir = tempdir().expect("tempdir");
        let result = run_in(
            &shell(r#"printf %s "$PYTHONDONTWRITEBYTECODE""#),
            dir.path(),
        );
        assert_eq!(result.output, "1");
    }

    // MU-17: inside a worker, the worker's sources come first on PYTHONPATH.
    #[test]
    fn mu_17_worker_overlay_puts_worker_sources_first_on_python_path() {
        let tmp = tempdir().expect("tempdir");
        let worker = tmp.path().join("target/mutation-workers/run-1/worker-0");
        let src = worker.join("src");
        fs::create_dir_all(&src).expect("create worker src");
        let result = run_in(&shell(r#"printf %s "$PYTHONPATH""#), &worker);
        let expected = format!("{}:{}", display(&src), display(&worker));
        assert!(
            result.output.starts_with(expected.as_str()),
            "{}",
            result.output
        );
    }

    // MU-17: only a worker-N directory under run-N under mutation-workers is a worker home.
    #[test]
    fn mu_17_worker_home_needs_the_worker_run_and_workers_names() {
        assert_eq!(
            worker_home(Path::new("/p/target/mutation-workers/run-1/worker-0/sub")),
            Some(PathBuf::from("/p/target/mutation-workers/run-1/worker-0"))
        );
        assert_eq!(worker_home(Path::new("/p/other/run-1/worker-0")), None);
        assert_eq!(
            worker_home(Path::new("/p/mutation-workers/job/worker-0")),
            None
        );
    }

    // MU-17: a worker with no src directory puts only the worker directory on PYTHONPATH.
    #[test]
    fn mu_17_worker_overlay_skips_missing_source_directories() {
        let tmp = tempdir().expect("tempdir");
        let worker = tmp.path().join("target/mutation-workers/run-1/worker-0");
        fs::create_dir_all(&worker).expect("create worker");
        let output = with_python_path(None, || python_path_in(&worker));
        assert_eq!(output, display(&worker));
    }

    // MU-17: a parent PYTHONPATH is kept after the worker entries.
    #[test]
    fn mu_17_worker_overlay_appends_the_parent_python_path() {
        let tmp = tempdir().expect("tempdir");
        let worker = tmp.path().join("target/mutation-workers/run-1/worker-0");
        let src = worker.join("src");
        fs::create_dir_all(&src).expect("create worker src");
        let output = with_python_path(Some("/mu/parent"), || python_path_in(&worker));
        assert_eq!(
            output,
            format!("{}:{}:/mu/parent", display(&src), display(&worker))
        );
    }

    // MU-17: an empty parent PYTHONPATH adds no empty entry.
    #[test]
    fn mu_17_worker_overlay_ignores_an_empty_parent_python_path() {
        let tmp = tempdir().expect("tempdir");
        let worker = tmp.path().join("target/mutation-workers/run-1/worker-0");
        let src = worker.join("src");
        fs::create_dir_all(&src).expect("create worker src");
        let output = with_python_path(Some(""), || python_path_in(&worker));
        assert_eq!(output, format!("{}:{}", display(&src), display(&worker)));
    }

    // MU-15: a timed-out command is killed, reports 124, and returns before the sleep ends.
    #[test]
    fn mu_15_timeout_kills_the_process_group() {
        let dir = tempdir().expect("tempdir");
        let started = Instant::now();
        let result = run_unlimited(
            &shell("sleep 5"),
            dir.path(),
            Some(Duration::from_millis(200)),
        );
        // The output reader only sees end-of-file once every writer is gone, so an early
        // return proves the shell's `sleep` child died with the group.
        assert!(started.elapsed() < Duration::from_secs(2));
        assert!(result.seconds < 2.0);
        assert!(result.timed_out);
        assert!(!result.memory_killed);
        assert_eq!(result.code, 124);
    }

    // MU-15: output written before the timeout is kept.
    #[test]
    fn mu_15_timeout_keeps_output_written_before_the_kill() {
        let dir = tempdir().expect("tempdir");
        let result = run_unlimited(
            &shell("echo started; sleep 5"),
            dir.path(),
            Some(Duration::from_millis(200)),
        );
        assert!(result.timed_out);
        assert_eq!(result.output, "started\n");
    }

    // MU-14: a spawn failure is never reported as a timeout, even when a limit is set.
    #[test]
    fn mu_14_spawn_failure_is_not_a_timeout() {
        let dir = tempdir().expect("tempdir");
        let result = run_unlimited(
            &argv(["mu-no-such-binary-xyz"]),
            dir.path(),
            Some(Duration::from_secs(5)),
        );
        assert_eq!(result.code, 127);
        assert!(!result.timed_out);
    }

    // MU-15: a timeout kills the whole process group, so a background grandchild dies too.
    #[test]
    fn mu_15_timeout_kills_background_grandchildren() {
        let dir = tempdir().expect("tempdir");
        let marker = dir.path().join("survivor");
        let script = format!(
            "(sleep 1; touch '{}') >/dev/null 2>&1 & sleep 30 >/dev/null 2>&1",
            display(&marker)
        );
        let result = run_unlimited(
            &shell(&script),
            dir.path(),
            Some(Duration::from_millis(200)),
        );
        assert!(result.timed_out);
        std::thread::sleep(Duration::from_millis(1500));
        assert!(
            !marker.exists(),
            "a background grandchild survived the timeout"
        );
    }

    // MU-25: a run whose process group is over the limit is killed, and it is not a timeout.
    // MU-46 rule 4: the kill of its own memory is for good, so it did not give way.
    #[test]
    fn mu_25_a_run_over_the_memory_limit_is_killed_and_is_not_a_timeout() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(1, 1, memory::group_memory_bytes);
        let result = CommandRunner::default().run_limited(
            &shell("sleep 30"),
            dir.path(),
            Some(Duration::from_secs(60)),
            pool.share(0),
        );
        assert!(result.memory_killed);
        assert_eq!(result.gave_way, None);
        assert!(!result.timed_out);
        assert_eq!(result.code, 137);
        assert!(result.seconds < 5.0, "took {} s", result.seconds);
    }

    // MU-25: a run under the limit ends by itself. The limit also works with no timeout.
    #[test]
    fn mu_25_a_run_under_the_limit_is_not_killed() {
        let dir = tempdir().expect("tempdir");
        let runner = CommandRunner::default();
        for timeout in [Some(Duration::from_secs(60)), None] {
            let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
            let result = runner.run_limited(
                &shell("sleep 0.5; exit 3"),
                dir.path(),
                timeout,
                pool.share(0),
            );
            assert!(!result.memory_killed && !result.timed_out);
            assert_eq!(result.code, 3);
        }
        let pool = MemoryPool::new(1, 1, memory::group_memory_bytes);
        let result = runner.run_limited(&shell("sleep 30"), dir.path(), None, pool.share(0));
        assert!(result.memory_killed, "no timeout, limit 1 byte");
    }

    // MU-46 rule 4: the watch reads again from 50 milliseconds on.
    #[test]
    fn mu_46_a_watch_reads_again_from_50_ms() {
        assert!(read_due(Duration::from_millis(50)));
        assert!(read_due(Duration::from_secs(5)));
    }

    // MU-46 rule 4: the watch does not read before 50 milliseconds.
    #[test]
    fn mu_46_a_watch_does_not_read_before_50_ms() {
        assert!(!read_due(Duration::ZERO));
        assert!(!read_due(Duration::from_millis(49)));
    }

    fn pgid_reader(pgid: i32) -> io::Result<u64> {
        Ok(u64::try_from(pgid).expect("pgid"))
    }

    fn old_watch(pgid: i32, share: MemoryShare<'_>, age: Duration) -> MemoryWatch<'_> {
        MemoryWatch {
            pgid,
            last: Instant::now().checked_sub(age).expect("instant"),
            failures: u32::default(),
            share,
        }
    }

    // MU-25: the memory is read once each `MEMORY_POLL`, and it is over only above the limit.
    #[test]
    fn mu_25_memory_watch_reads_after_the_poll_time_and_compares_with_the_limit() {
        let old = Duration::from_secs(5);
        let decide = |pgid: i32, limit: u64, age: Duration| {
            let pool = MemoryPool::new(limit, 1, pgid_reader);
            pool.share(0).start(0);
            old_watch(pgid, pool.share(0), age).poll().unwrap()
        };
        assert_eq!(decide(1000, 1, Duration::ZERO), Decision::Keep, "too soon");
        assert_eq!(decide(40, 41, old), Decision::Keep);
        assert_eq!(decide(41, 41, old), Decision::Keep);
        assert_eq!(decide(42, 41, old), Decision::KillOwn);
        let pool = MemoryPool::new(41, 1, pgid_reader);
        pool.share(0).start(0);
        let mut again = old_watch(42, pool.share(0), old);
        assert_eq!(again.poll().unwrap(), Decision::KillOwn);
        assert_eq!(
            again.poll().unwrap(),
            Decision::Keep,
            "the read time moved on"
        );
    }

    static FAILED_READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    fn failing_sample(_pgid: i32) -> io::Result<u64> {
        FAILED_READS.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        Err(io::Error::from(io::ErrorKind::PermissionDenied))
    }

    // MU-46 rule 15: when the memory cannot be read three times in a row, the wait ends with the
    // error, long before the timeout, and the reader was called three times.
    #[test]
    fn mu_46_a_failing_reader_ends_the_wait_at_the_third_read() {
        let dir = tempdir().expect("tempdir");
        let (mut child, _reader) = spawn(&shell("sleep 30"), dir.path()).expect("spawn");
        let pool = MemoryPool::new(1, 1, failing_sample);
        let watch = old_watch(
            i32::try_from(child.id()).expect("pid"),
            pool.share(0),
            Duration::from_secs(5),
        );
        let started = Instant::now();
        let outcome = wait_for(&mut child, Some(Duration::from_secs(20)), Some(watch));
        kill_group_and_reap(&mut child);
        assert!(
            matches!(&outcome, Ok(Wait::Unreadable(error)) if error == "permission denied"),
            "{outcome:?}"
        );
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(FAILED_READS.load(std::sync::atomic::Ordering::SeqCst), 3);
    }

    // MU-46 rule 15: a command whose reader always fails is killed at the third read, the run
    // stops, and the error is the result. The slot is released.
    #[test]
    fn mu_46_a_failing_reader_kills_the_command_and_ends_the_run_with_exit_2() {
        fn refusing(_pgid: i32) -> io::Result<u64> {
            Err(io::Error::from(io::ErrorKind::PermissionDenied))
        }
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 1, refusing);
        let started = Instant::now();
        let result = CommandRunner::default().run_limited(
            &shell("sleep 30"),
            dir.path(),
            None,
            pool.share(0),
        );
        assert_eq!(result.unreadable.as_deref(), Some("permission denied"));
        assert_eq!(result.code, KILLED_CODE);
        assert!(!result.memory_killed && result.gave_way.is_none());
        assert_eq!(pool.stopped().as_deref(), Some("permission denied"));
        assert_eq!(pool.counts(), (1, 0));
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    // MU-46 rule 15: a command that starts after the stop is killed by its own caller.
    #[test]
    fn mu_46_a_run_after_the_stop_is_killed_at_once() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        pool.share(0).stop("denied".to_owned());
        let started = Instant::now();
        let result = CommandRunner::default().run_limited(
            &shell("sleep 30"),
            dir.path(),
            None,
            pool.share(0),
        );
        assert_eq!(result.code, KILLED_CODE);
        assert!(result.unreadable.is_none() && !result.timed_out);
        assert!(started.elapsed() < Duration::from_secs(10));
        assert_eq!(pool.counts(), (1, 0));
    }

    // MU-46 rule 15: `run_started` kills a child that starts after the stop and marks the kill.
    #[test]
    fn mu_46_run_started_after_the_stop_marks_the_kill() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        pool.share(0).stop("denied".to_owned());
        let (mut child, _reader) = spawn(&shell("sleep 30"), dir.path()).expect("spawn");
        let finish = run_started(&mut child, None, pool.share(0));
        assert!(finish.killed);
        assert_eq!(finish.code, KILLED_CODE);
        assert!(
            child.try_wait().expect("wait").is_some(),
            "the group is dead"
        );
    }

    // MU-46 rule 15: the run ends at the third failed read in a row, and not before.
    #[test]
    fn mu_46_one_or_two_failed_reads_do_not_end_the_run() {
        assert!(!read_failure_ends_the_run(0));
        assert!(!read_failure_ends_the_run(1));
        assert!(!read_failure_ends_the_run(2));
        let pool = MemoryPool::new(u64::MAX, 1, failing_sample);
        let old = Duration::from_secs(5);
        let mut watch = old_watch(1, pool.share(0), old);
        assert_eq!(watch.poll(), Ok(Decision::Keep));
        assert_eq!(watch.failures, 1);
        watch.last = Instant::now().checked_sub(old).expect("instant");
        assert_eq!(watch.poll(), Ok(Decision::Keep));
        assert_eq!(watch.failures, 2);
    }

    // MU-46 rule 15: the third failed read in a row ends the run, and a later one does too.
    #[test]
    fn mu_46_the_third_failed_read_in_a_row_ends_the_run() {
        assert!(read_failure_ends_the_run(3));
        assert!(read_failure_ends_the_run(4));
        let pool = MemoryPool::new(u64::MAX, 1, failing_sample);
        let old = Duration::from_secs(5);
        let mut watch = old_watch(1, pool.share(0), old);
        watch.failures = 2;
        assert_eq!(watch.poll(), Err("permission denied".to_owned()));
    }

    static READS: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

    /// Fails twice, then works, again and again: never three failures in a row.
    fn flaky_sample(_pgid: i32) -> io::Result<u64> {
        match READS.fetch_add(1, std::sync::atomic::Ordering::SeqCst) % 3 {
            2 => Ok(0),
            _ => Err(io::Error::from(io::ErrorKind::PermissionDenied)),
        }
    }

    // MU-46 rule 15: a good read sets the count of failed reads to 0.
    #[test]
    fn mu_46_a_good_read_resets_the_failure_count() {
        assert_eq!(failures_after(2, true), 0);
        assert_eq!(failures_after(2, false), 3);
        assert_eq!(failures_after(u32::MAX, false), u32::MAX);
        let pool = MemoryPool::new(u64::MAX, 1, flaky_sample);
        let old = Duration::from_secs(5);
        let mut watch = old_watch(1, pool.share(0), old);
        for round in 0..9 {
            watch.last = Instant::now().checked_sub(old).expect("instant");
            assert_eq!(watch.poll(), Ok(Decision::Keep), "read {round}");
            assert_eq!(watch.failures, [1, 2, 0][round % 3], "read {round}");
        }
    }

    // MU-25: `over_memory` keeps with no watch.
    #[test]
    fn mu_25_over_memory_keeps_with_no_watch() {
        assert_eq!(over_memory(&mut None), Ok(Decision::Keep));
    }

    // MU-46 rule 4: a timeout releases the slot and counts one end.
    #[test]
    fn mu_46_a_timeout_releases_the_slot() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 2, memory::group_memory_bytes);
        let result = CommandRunner::default().run_limited(
            &shell("sleep 5"),
            dir.path(),
            Some(Duration::from_millis(200)),
            pool.share(0),
        );
        assert!(result.timed_out);
        assert_eq!(pool.counts(), (1, 0));
    }

    // MU-46 rule 4: a kill for the own memory counts one end, not two.
    #[test]
    fn mu_46_a_memory_kill_releases_the_slot_once() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(1, 1, memory::group_memory_bytes);
        let result = CommandRunner::default().run_limited(
            &shell("sleep 30"),
            dir.path(),
            None,
            pool.share(0),
        );
        assert!(result.memory_killed);
        assert_eq!(pool.counts(), (1, 0));
    }

    // MU-46 rule 4: the wait-error path (code 1, no mark) releases the slot, and a memory kill
    // that the pool released already does not release it again.
    #[test]
    fn mu_46_the_wait_error_path_releases_the_slot() {
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        let share = pool.share(0);
        share.start(0);
        release(
            &Finish {
                memory_killed: true,
                ..Finish::default()
            },
            share,
        );
        assert_eq!(pool.counts(), (0, 1));
        release(
            &Finish {
                code: UNKNOWN_EXIT_CODE,
                ..Finish::default()
            },
            share,
        );
        assert_eq!(pool.counts(), (1, 0));
    }

    // MU-46 rule 11: a run that gave way says so, with the end count of that moment.
    #[test]
    fn mu_46_a_run_that_gave_way_carries_the_end_count() {
        fn sixty(_pgid: i32) -> io::Result<u64> {
            Ok(60)
        }
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(100, 2, sixty);
        pool.share(0).start(0);
        assert_eq!(pool.share(0).store(60), Decision::Keep);
        let result = CommandRunner::default().run_limited(
            &shell("sleep 30"),
            dir.path(),
            None,
            pool.share(1),
        );
        assert!(result.memory_killed);
        assert_eq!(result.gave_way, Some(0));
        assert_eq!(pool.counts(), (0, 1), "a give way is not an end");
    }

    /// A `sleep 30` in its own process group. Drop kills and reaps it.
    struct Sleeper(Child);

    impl Sleeper {
        fn start() -> Self {
            let child = process::Command::new("sleep")
                .arg("30")
                .process_group(0)
                .spawn()
                .expect("spawn sleep");
            Self(child)
        }

        fn pgid(&self) -> i32 {
            i32::try_from(self.0.id()).expect("pid fits")
        }

        fn alive(&mut self) -> bool {
            self.0.try_wait().expect("try_wait").is_none()
        }

        fn wait_signal(&mut self) -> Option<i32> {
            self.0.wait().expect("wait").signal()
        }
    }

    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    fn slots<const N: usize>() -> [AtomicI32; N] {
        std::array::from_fn(|_| AtomicI32::new(0))
    }

    // MU-46 rule 7: the loop kills every listed group.
    #[test]
    fn mu_46_kill_groups_kills_every_listed_group() {
        let mut first = Sleeper::start();
        let mut second = Sleeper::start();
        let list = slots::<3>();
        list[0].store(first.pgid(), Ordering::SeqCst);
        list[2].store(second.pgid(), Ordering::SeqCst);
        kill_groups(&list);
        assert_eq!(first.wait_signal(), Some(libc::SIGKILL));
        assert_eq!(second.wait_signal(), Some(libc::SIGKILL));
    }

    // MU-46 rule 7: an empty slot kills nothing, and a group that is not listed lives on.
    #[test]
    fn mu_46_kill_groups_skips_empty_slots() {
        let mut listed = Sleeper::start();
        let mut unlisted = Sleeper::start();
        let list = slots::<3>();
        list[1].store(listed.pgid(), Ordering::SeqCst);
        kill_groups(&list);
        assert_eq!(listed.wait_signal(), Some(libc::SIGKILL));
        assert!(unlisted.alive());
        kill_groups(&slots::<2>());
        assert!(unlisted.alive());
    }

    // MU-46 rule 7: only a positive group id reaches the kill. 0, -1 and a negative id are
    // skipped, 1 and a large id are passed on. The test records the calls and signals nothing.
    #[test]
    fn mu_46_kill_groups_passes_on_only_positive_group_ids() {
        let list = [0, -1, 1, 2, i32::MAX, -7].map(AtomicI32::new);
        let mut seen = Vec::new();
        kill_groups_with(&list, |pgid| seen.push(pgid));
        assert_eq!(seen, [1, 2, i32::MAX]);
    }

    // MU-46 rule 7: the kill reaches a member of the group that is not its leader.
    #[test]
    fn mu_46_kill_groups_reaches_a_member_that_is_not_the_leader() {
        use std::io::BufRead;
        let mut leader = process::Command::new("sh")
            .args(["-c", "sleep 30 & echo $!; wait"])
            .stdout(Stdio::piped())
            .process_group(0)
            .spawn()
            .expect("spawn sh");
        let mut line = String::new();
        io::BufReader::new(leader.stdout.take().expect("stdout"))
            .read_line(&mut line)
            .expect("read pid");
        let member: i32 = line.trim().parse().expect("member pid");
        let list = slots::<1>();
        list[0].store(i32::try_from(leader.id()).expect("pid"), Ordering::SeqCst);
        kill_groups(&list);
        let _ = leader.wait();
        let deadline = Instant::now() + Duration::from_secs(5);
        // SAFETY: signal 0 only checks that the process exists.
        while unsafe { libc::kill(member, 0) } == 0 {
            assert!(Instant::now() < deadline, "the member of the group lives");
            thread::sleep(Duration::from_millis(10));
        }
    }

    // MU-46 rule 7: a full slice skips the entry and holds no new value.
    #[test]
    fn mu_46_a_full_slice_skips_the_entry() {
        let list = [AtomicI32::new(7), AtomicI32::new(8)];
        assert_eq!(take_slot(&list, 9), None);
        assert_eq!(list[0].load(Ordering::SeqCst), 7);
        assert_eq!(list[1].load(Ordering::SeqCst), 8);
    }

    // MU-46 rule 7: a taken slot holds the group, the next entry takes the next slot, and a
    // cleared slot is free again.
    #[test]
    fn mu_46_a_cleared_slot_is_free_again() {
        let list = slots::<2>();
        assert_eq!(take_slot(&list, 11), Some(0));
        assert_eq!(list[0].load(Ordering::SeqCst), 11);
        assert_eq!(take_slot(&list, 12), Some(1));
        clear_slot(&list, Some(0));
        assert_eq!(list[0].load(Ordering::SeqCst), 0);
        assert_eq!(list[1].load(Ordering::SeqCst), 12);
        assert_eq!(take_slot(&list, 13), Some(0));
        clear_slot(&list, None);
        assert_eq!(list[0].load(Ordering::SeqCst), 13);
    }

    // MU-46 rule 7: a cleared slot holds exactly 0, a clear of another slot changes nothing, and
    // the next entry takes the same index again.
    #[test]
    fn mu_46_a_cleared_slot_holds_zero() {
        let list = [AtomicI32::new(5), AtomicI32::new(6)];
        clear_slot(&list, Some(1));
        assert_eq!(list[0].load(Ordering::SeqCst), 5);
        assert_eq!(list[1].load(Ordering::SeqCst), 0);
        assert_eq!(take_slot(&list, 9), Some(1));
        assert_eq!(list[1].load(Ordering::SeqCst), 9);
    }

    // MU-46 rule 7: the port keeps a signal that it ignores, and takes any other.
    #[test]
    fn mu_46_the_handler_is_not_installed_for_an_ignored_signal() {
        assert!(!should_install(libc::SIG_IGN));
        assert!(should_install(libc::SIG_DFL));
        assert!(should_install(
            on_signal as extern "C" fn(libc::c_int) as libc::sighandler_t
        ));
    }

    // MU-46 rule 7: a run lists its group while it runs, and clears the entry when it ends.
    #[test]
    fn mu_46_a_finished_run_clears_its_slot() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        let list = slots::<2>();
        let (finish, _) = thread::scope(|scope| {
            let run = scope
                .spawn(|| execute_in(&list, &shell("sleep 1"), dir.path(), None, pool.share(0)));
            let deadline = Instant::now() + Duration::from_secs(5);
            while list[0].load(Ordering::SeqCst) == 0 {
                assert!(Instant::now() < deadline, "the slot was never taken");
                thread::sleep(Duration::from_millis(5));
            }
            run.join().expect("run")
        });
        assert_eq!(finish.code, 0);
        assert_eq!(list[0].load(Ordering::SeqCst), 0);
    }

    // MU-46 rule 7: a killed run clears its slot before the wait for the output pipe, which a
    // process outside the group can hold open.
    #[test]
    fn mu_46_a_killed_run_clears_its_slot_before_the_output_pipe_closes() {
        let dir = tempdir().expect("tempdir");
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        let list = slots::<2>();
        let holder = "perl -e 'use POSIX; POSIX::setsid(); exec \"sleep\", \"3\"' & sleep 30";
        thread::scope(|scope| {
            let run = scope.spawn(|| {
                execute_in(
                    &list,
                    &shell(holder),
                    dir.path(),
                    Some(Duration::from_millis(300)),
                    pool.share(0),
                )
            });
            let deadline = Instant::now() + Duration::from_secs(5);
            while list[0].load(Ordering::SeqCst) == 0 {
                assert!(Instant::now() < deadline, "the slot was never taken");
                thread::sleep(Duration::from_millis(5));
            }
            while list[0].load(Ordering::SeqCst) != 0 {
                assert!(Instant::now() < deadline, "the slot was never cleared");
                thread::sleep(Duration::from_millis(5));
            }
            assert!(!run.is_finished(), "the pipe holder is still alive");
            let (finish, _) = run.join().expect("run");
            assert!(finish.timed_out);
        });
    }

    // MU-14: display renders shell text as typed and quotes each argument part.
    #[test]
    fn mu_14_display_command_quotes_argv_parts_like_shlex() {
        assert_eq!(display_command(&shell("go test ./...")), "go test ./...");
        assert_eq!(
            display_command(&argv(["go", "test", "./my dir"])),
            "go test './my dir'"
        );
        assert_eq!(
            display_command(&argv(["echo", "it's"])),
            r#"echo 'it'"'"'s'"#
        );
        assert_eq!(display_command(&argv(["echo", ""])), "echo ''");
    }

    // MU-14: a shell string and an argument vector never share a cache key.
    #[test]
    fn mu_14_command_key_separates_shell_and_argv() {
        assert_eq!(command_key(&argv(["a", "b"])), "argv\0a\0b");
        assert_eq!(command_key(&shell("a b")), "sh\0a b");
        assert_ne!(command_key(&shell("a b")), command_key(&argv(["a", "b"])));
    }

    // MU-14: nearest walks up from the source to the marker and stops at the root.
    #[test]
    fn mu_14_nearest_walks_up_to_the_marker() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        let nested = root.join("src/demo");
        fs::create_dir_all(&nested).expect("create nested");
        write_file(&root.join("pyproject.toml"), "");
        let source = nested.join("app.py");
        write_file(&source, "x = 1\n");
        let root_resolved = root.canonicalize().expect("canonical root");
        assert_eq!(
            nearest(&source, "pyproject.toml", &root),
            Some(root_resolved.clone())
        );
        assert_eq!(
            nearest(&nested, "pyproject.toml", &root),
            Some(root_resolved)
        );
        assert_eq!(nearest(&source, "missing.toml", &root), None);
    }

    // MU-14: clojure picks babashka or clojure aliases from the project files.
    #[test]
    fn mu_14_clojure_commands_follow_the_project_files() {
        let tmp = tempdir().expect("tempdir");
        let bb = tmp.path().join("bb-spec");
        write_file(&bb.join("bb.edn"), r#"{:tasks {spec "spec"}}"#);
        assert_eq!(
            clojure_command(&bb),
            argv(["bb", "spec", "--tag", "~no-mutate"])
        );

        let bb_test = tmp.path().join("bb-test");
        write_file(
            &bb_test.join("bb.edn"),
            r#"{:tasks {test (clojure "-M:test")}}"#,
        );
        assert_eq!(clojure_command(&bb_test), argv(["bb", "test"]));

        let mixed = tmp.path().join("mixed");
        write_file(&mixed.join("bb.edn"), r#"{:tasks {spec "spec"}}"#);
        write_file(&mixed.join("deps.edn"), "{:deps {}}");
        assert_eq!(clojure_command(&mixed), argv(["clj", "-M:test"]));

        let spec = tmp.path().join("spec");
        write_file(
            &spec.join("deps.edn"),
            "{:aliases {:spec {:extra-deps {speclj/speclj {}}}}}",
        );
        assert_eq!(
            clojure_command(&spec),
            argv(["clj", "-M:spec", "--tag", "~no-mutate"])
        );

        let spec_only = tmp.path().join("spec-only");
        write_file(&spec_only.join("deps.edn"), "{:aliases {:spec {}}}");
        assert_eq!(clojure_command(&spec_only), argv(["clj", "-M:spec"]));

        let plain = tmp.path().join("plain");
        write_file(&plain.join("deps.edn"), "{:deps {}}");
        assert_eq!(clojure_command(&plain), argv(["clj", "-M:test"]));
    }

    // MU-14: a project virtualenv is used by absolute path, and .venv wins over venv.
    #[test]
    fn mu_14_python_command_uses_an_absolute_project_interpreter() {
        let tmp = tempdir().expect("tempdir");
        let project = tmp.path().join("proj");
        let dot = project.join(".venv/bin/python");
        write_executable(&dot);
        write_file(&project.join("pytest.ini"), "[pytest]\n");
        assert_eq!(
            python_command(&project),
            argv([display(&dot).as_str(), "-m", "pytest"])
        );

        let other = tmp.path().join("other");
        let plain = other.join("venv/bin/python");
        write_executable(&plain);
        assert_eq!(
            python_command(&other),
            argv([display(&plain).as_str(), "-m", "unittest", "discover"])
        );

        let dot_other = other.join(".venv/bin/python");
        write_executable(&dot_other);
        assert_eq!(
            python_command(&other),
            argv([display(&dot_other).as_str(), "-m", "unittest", "discover"])
        );
    }

    // MU-14: a virtualenv symlink is kept, not resolved to its target.
    #[test]
    fn mu_14_python_command_keeps_the_virtualenv_symlink() {
        let tmp = tempdir().expect("tempdir");
        let project = tmp.path().join("proj");
        let target = project.join("real-python");
        write_executable(&target);
        let link = project.join(".venv/bin/python");
        fs::create_dir_all(link.parent().expect("link parent")).expect("create venv bin");
        symlink(&target, &link).expect("symlink venv python");
        write_file(&project.join("pytest.ini"), "[pytest]\n");
        assert_eq!(
            python_command(&project),
            argv([display(&link).as_str(), "-m", "pytest"])
        );
    }

    // MU-14: a virtualenv that cannot run, or a missing project, falls back to python3.
    #[test]
    fn mu_14_python_command_falls_back_when_the_virtualenv_cannot_run() {
        let tmp = tempdir().expect("tempdir");
        let project = tmp.path().join("proj");
        write_file(&project.join(".venv/bin/python"), "");
        assert_eq!(
            python_command(&project),
            argv(["python3", "-m", "unittest", "discover"])
        );

        let missing = tmp.path().join("missing");
        fs::create_dir_all(&missing).expect("create missing project");
        assert_eq!(
            python_command(&missing),
            argv(["python3", "-m", "unittest", "discover"])
        );
    }

    // MU-14: pytest is chosen by pytest.ini, conftest.py, setup.cfg, or pyproject mention.
    #[test]
    fn mu_14_python_commands_pick_pytest_or_unittest() {
        let tmp = tempdir().expect("tempdir");
        let pytest_ini = tmp.path().join("py");
        write_file(&pytest_ini.join("pytest.ini"), "[pytest]\n");
        assert_eq!(
            python_command(&pytest_ini),
            argv(["python3", "-m", "pytest"])
        );

        let unit = tmp.path().join("unit");
        fs::create_dir_all(&unit).expect("create unit project");
        assert_eq!(
            python_command(&unit),
            argv(["python3", "-m", "unittest", "discover"])
        );

        let cfg = tmp.path().join("cfg");
        write_file(&cfg.join("setup.cfg"), "[tool:pytest]\n");
        assert_eq!(python_command(&cfg), argv(["python3", "-m", "pytest"]));

        let project = tmp.path().join("proj");
        write_file(
            &project.join("pyproject.toml"),
            "[project]\ndependencies=['pytest']\n",
        );
        assert_eq!(python_command(&project), argv(["python3", "-m", "pytest"]));

        let plain_pyproject = tmp.path().join("plain-pyproject");
        write_file(&plain_pyproject.join("pyproject.toml"), "[project]\n");
        assert_eq!(
            python_command(&plain_pyproject),
            argv(["python3", "-m", "unittest", "discover"])
        );

        let conf = tmp.path().join("conf");
        write_file(&conf.join("conftest.py"), "");
        assert_eq!(python_command(&conf), argv(["python3", "-m", "pytest"]));
    }

    // MU-14: a go package path with metacharacters or spaces reaches go as one argument.
    #[test]
    fn mu_14_go_package_path_is_one_argument() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        let package = root.join("a;echo no");
        write_file(&root.join("go.mod"), "module example.com/demo\n");
        let source = package.join("widget.go");
        write_file(&source, "package main\nfunc Run() int { return 1 }\n");
        let root_resolved = root.canonicalize().expect("canonical root");

        let (command, directory) = test_plan(&root, &source, Language::Go, None);
        assert_eq!(command, argv(["go", "test", "-count=1", "./a;echo no"]));
        assert_eq!(directory, root_resolved);
        let Command::Argv(parts) = &command else {
            panic!("go plan must be an argument vector");
        };
        let echoed = run_in(&argv(["/bin/echo", parts[3].as_str()]), &directory);
        assert_eq!(echoed.code, 0);
        assert_eq!(echoed.output, "./a;echo no\n");

        let spaced = root.join("my dir/widget.go");
        write_file(&spaced, "package main\nfunc Run() int { return 1 }\n");
        let (spaced_command, _) = test_plan(&root, &spaced, Language::Go, None);
        assert_eq!(spaced_command, argv(["go", "test", "-count=1", "./my dir"]));
    }

    // MU-14: the package of a source at the module root is "."
    #[test]
    fn mu_14_go_package_at_module_root_is_dot() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(&root.join("go.mod"), "module example.com/demo\n");
        let source = root.join("widget.go");
        write_file(&source, "package main\n");
        let (command, _) = test_plan(&root, &source, Language::Go, None);
        assert_eq!(command, argv(["go", "test", "-count=1", "."]));
    }

    // MU-14: a non-empty override is a shell string; an empty one falls back to the plan.
    #[test]
    fn mu_14_test_plan_uses_the_override_as_a_shell_string() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(&root.join("go.mod"), "module example.com/demo\n");
        let source = root.join("widget.go");
        write_file(&source, "package main\n");
        let root_resolved = root.canonicalize().expect("canonical root");

        let (command, directory) = test_plan(&root, &source, Language::Go, Some("go test ./..."));
        assert_eq!(command, shell("go test ./..."));
        assert_eq!(directory, root_resolved);

        let (empty, _) = test_plan(&root, &source, Language::Go, Some(""));
        assert_eq!(empty, argv(["go", "test", "-count=1", "."]));
    }

    // MU-14: clojure runs in the directory of its deps.edn.
    #[test]
    fn mu_14_test_plan_clojure_runs_in_the_deps_directory() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(&root.join("deps.edn"), "{:deps {}}");
        let source = root.join("src/core.clj");
        write_file(&source, "(ns core)\n");
        let (command, directory) = test_plan(&root, &source, Language::Clojure, None);
        assert_eq!(command, argv(["clj", "-M:test"]));
        assert_eq!(directory, root.canonicalize().expect("canonical root"));
    }

    // MU-14: java runs mvn in the directory of the nearest pom.xml.
    #[test]
    fn mu_14_test_plan_java_runs_mvn_in_the_pom_directory() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        let module = root.join("module");
        write_file(&module.join("pom.xml"), "<project/>");
        let source = module.join("src/A.java");
        write_file(&source, "class A {}\n");
        let (command, directory) = test_plan(&root, &source, Language::Java, None);
        assert_eq!(
            command,
            argv(["mvn", "-q", "test", "-DexcludeTags=no-mutate"])
        );
        assert_eq!(directory, module.canonicalize().expect("canonical module"));
    }

    // MU-14: typescript runs npm test in the nearest package.json directory.
    #[test]
    fn mu_14_test_plan_typescript_runs_npm_test() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(&root.join("package.json"), "{}");
        let source = root.join("src/index.ts");
        write_file(&source, "export {};\n");
        let (command, directory) = test_plan(&root, &source, Language::TypeScript, None);
        assert_eq!(command, argv(["npm", "test"]));
        assert_eq!(directory, root.canonicalize().expect("canonical root"));
    }

    // MU-14: rust runs cargo test in the nearest Cargo.toml directory.
    #[test]
    fn mu_14_test_plan_rust_runs_cargo_test() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(&root.join("Cargo.toml"), "[package]\n");
        let source = root.join("src/lib.rs");
        write_file(&source, "\n");
        let (command, directory) = test_plan(&root, &source, Language::Rust, None);
        assert_eq!(command, argv(["cargo", "test"]));
        assert_eq!(directory, root.canonicalize().expect("canonical root"));
    }

    // MU-48: blood runs `blood test` in the nearest folder with package.blood.
    #[test]
    fn mu_48_blood_test_plan_uses_the_nearest_package() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        let module = root.join("svc");
        write_file(&module.join("package.blood"), "");
        let source = module.join("src/app.blood");
        write_file(&source, "fn app() {}\n");
        let (command, directory) = test_plan(&root, &source, Language::Blood, None);
        assert_eq!(command, argv(["blood", "test"]));
        assert_eq!(directory, module.canonicalize().expect("canonical module"));
        let bare = root.join("src/app.blood");
        write_file(&bare, "fn app() {}\n");
        let (command, directory) = test_plan(&root, &bare, Language::Blood, None);
        assert_eq!(command, argv(["blood", "test"]));
        assert_eq!(directory, root.canonicalize().expect("canonical root"));
    }

    // MU-41: each language arm of the default plan gives its command in the project root, the C#
    // arm included.
    #[test]
    fn mu_41_csharp_test_plan_covers_each_language() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(&root.join("src/app.py"), "x = 1\n");
        let root_resolved = root.canonicalize().expect("canonical root");
        let source = root_resolved.join("src/app.py");
        let cases: Vec<(Language, Vec<&str>)> = vec![
            (Language::Clojure, vec!["clj", "-M:test"]),
            (
                Language::Java,
                vec!["mvn", "-q", "test", "-DexcludeTags=no-mutate"],
            ),
            (Language::Go, vec!["go", "test", "-count=1", "./src"]),
            (Language::TypeScript, vec!["npm", "test"]),
            (Language::Rust, vec!["cargo", "test"]),
            (
                Language::Python,
                vec!["python3", "-m", "unittest", "discover"],
            ),
            (Language::CSharp, vec!["dotnet", "test"]),
        ];
        for (language, parts) in cases {
            let (command, directory) = test_plan(&root_resolved, &source, language, None);
            assert_eq!(command, argv(parts), "{language:?}");
            assert_eq!(directory, root_resolved, "{language:?}");
        }
    }

    // MU-14: python uses the project's .venv interpreter when pyproject mentions pytest.
    #[test]
    fn mu_14_test_plan_python_uses_the_project_venv() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path().join("proj");
        write_file(
            &root.join("pyproject.toml"),
            "[project]\ndependencies=['pytest']\n",
        );
        write_executable(&root.join(".venv/bin/python"));
        let source = root.join("src/app.py");
        write_file(&source, "x = 1\n");
        let root_resolved = root.canonicalize().expect("canonical root");
        let venv = display(&root_resolved.join(".venv/bin/python"));
        let (command, directory) = test_plan(&root, &source, Language::Python, None);
        assert_eq!(command, argv([venv.as_str(), "-m", "pytest"]));
        assert_eq!(directory, root_resolved);
    }

    // MU-44: the run folder of a C# file is below target/.csharp/mutation-workers, and the run
    // folder of a Python file is below target/mutation-workers. worker_home finds both.
    #[test]
    fn mu_44_csharp_worker_tree_is_under_a_dot_folder() {
        let tmp = tempdir().expect("tempdir");
        let root = tmp.path();
        let csharp = crate::workers::run_dir_parent(root, "src/Lib/Calc.cs");
        assert_eq!(csharp, root.join("target/.csharp/mutation-workers"));
        let run = crate::workers::new_run_dir(&csharp).expect("C# run dir");
        let worker = run.join("worker-0");
        fs::create_dir(&worker).expect("C# worker dir");
        assert_eq!(worker_home(&worker), Some(worker.clone()));
        let other = crate::workers::run_dir_parent(root, "src/app.py");
        assert_eq!(other, root.join("target/mutation-workers"));
        let run = crate::workers::new_run_dir(&other).expect("Python run dir");
        let worker = run.join("worker-0");
        fs::create_dir(&worker).expect("Python worker dir");
        assert_eq!(worker_home(&worker), Some(worker.clone()));
    }

    /// Runs `process` with its stdout in a file and a pool that no run reaches, in a session.
    fn session_output(process: &mut process::Command, dir: &Path) -> (SessionRun, String) {
        let file = dir.join("out");
        process.stdout(fs::File::create(&file).expect("create the output file"));
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        let run = run_session(process, pool.share(0)).expect("the command starts");
        (
            run,
            fs::read_to_string(&file).expect("read the output file"),
        )
    }

    // AC-44 case 11 (MU-46 rule 8): a command under the limit keeps its exit code and its output.
    #[test]
    fn mu_46_coverage_command_under_the_budget_keeps_its_status() {
        let tmp = tempdir().expect("tempdir");
        let mut ok = process::Command::new("sh");
        ok.args(["-c", "echo out; exit 0"]);
        let (run, text) = session_output(&mut ok, tmp.path());
        assert_eq!((run.code, run.signal, run.memory_killed), (0, None, false));
        assert_eq!(text, "out\n");
        let mut failing = process::Command::new("sh");
        failing.args(["-c", "echo out; exit 3"]);
        let (run, text) = session_output(&mut failing, tmp.path());
        assert_eq!((run.code, run.signal, run.memory_killed), (3, None, false));
        assert_eq!(text, "out\n");
        let mut killed = process::Command::new("sh");
        killed.args(["-c", "kill -9 $$"]);
        let (run, _) = session_output(&mut killed, tmp.path());
        assert_eq!(run.signal, Some(libc::SIGKILL));
        assert_eq!(run.code, KILLED_CODE);
        assert!(!run.memory_killed);
    }

    // AC-44 case 9 and 10 (MU-46 rule 8): a command whose memory is over the budget is killed, and
    // the kill is the result. The reader says that the group holds 100 bytes of a budget of 1.
    #[test]
    fn mu_46_a_session_command_over_the_budget_is_killed_for_good() {
        let pool = MemoryPool::new(1, 1, |_| Ok(100));
        let mut process = process::Command::new("sleep");
        process.arg("30").stdout(process::Stdio::null());
        let started = Instant::now();
        let run = run_session(&mut process, pool.share(0)).expect("the command starts");
        assert!(run.memory_killed);
        assert_eq!(run.code, KILLED_CODE);
        assert!(started.elapsed() < Duration::from_secs(10));
    }

    // AC-44 case 11 (MU-46 rule 8): the command reads end of file from standard input, also when
    // the caller offered input.
    #[test]
    fn mu_46_coverage_command_reads_end_of_file() {
        use std::io::Write;
        let tmp = tempdir().expect("tempdir");
        let (reader, mut writer) = io::pipe().expect("pipe");
        writer.write_all(b"data\n").expect("write input");
        drop(writer);
        let mut process = process::Command::new("sh");
        process
            .args([
                "-c",
                "if read line; then echo \"data $line\"; else echo eof; fi",
            ])
            .stdin(Stdio::from(reader));
        let (run, text) = session_output(&mut process, tmp.path());
        assert_eq!(run.code, 0);
        assert_eq!(text, "eof\n");
    }

    // AC-44 case 11 (MU-46 rule 8): the session id and the process group id of the command equal
    // its pid, so it has no controlling terminal and `kill(-pid)` reaches it.
    #[test]
    fn mu_46_coverage_command_runs_in_its_own_session() {
        let tmp = tempdir().expect("tempdir");
        let mut process = process::Command::new("python3");
        process.args([
            "-c",
            "import os; print(os.getpid(), os.getsid(0), os.getpgrp())",
        ]);
        let (run, text) = session_output(&mut process, tmp.path());
        assert_eq!(run.code, 0);
        let ids: Vec<i32> = text
            .split_whitespace()
            .map(|word| word.parse().expect("an id"))
            .collect();
        assert_eq!(ids.len(), 3, "{text}");
        assert_eq!(ids[0], ids[1], "the session id is the pid");
        assert_eq!(ids[0], ids[2], "the process group id is the pid");
        assert_ne!(ids[0], process::id() as i32);
    }

    // AC-44 case 12 (MU-46 rule 8): the group of a running command is listed for the signal
    // handler, and the entry is free again when the command ends.
    #[test]
    fn mu_46_a_session_command_is_listed_while_it_runs_and_cleared_after() {
        let slots = [const { AtomicI32::new(0) }; 4];
        let pool = MemoryPool::new(u64::MAX, 1, memory::group_memory_bytes);
        let run = thread::scope(|scope| {
            let runner = scope.spawn(|| {
                let mut process = process::Command::new("sleep");
                process.arg("30").stdout(process::Stdio::null());
                run_session_in(&slots, &mut process, pool.share(0)).expect("the command starts")
            });
            let start = Instant::now();
            while slots[0].load(Ordering::SeqCst) == 0 {
                assert!(start.elapsed() < Duration::from_secs(10), "never listed");
                thread::sleep(Duration::from_millis(5));
            }
            kill_groups(&slots);
            runner.join().expect("the runner ends")
        });
        assert_eq!(run.signal, Some(libc::SIGKILL));
        assert!(slots.iter().all(|slot| slot.load(Ordering::SeqCst) == 0));
    }

    // MU-46 rule 8: a failed `setsid` is an error, and a pid of any size is a started session.
    #[test]
    fn mu_46_setsid_result_is_an_error_only_for_minus_one() {
        assert!(setsid_result(-1).is_err());
        assert!(setsid_result(0).is_ok());
        assert!(setsid_result(1).is_ok());
        assert!(setsid_result(12345).is_ok());
    }
}
