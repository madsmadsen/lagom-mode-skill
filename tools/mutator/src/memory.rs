// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Memory of a process group (MU-25, MU-46 rule 14). The original has no memory limit, so this file
//! has no counterpart in it.

const BYTES_PER_MIB: u64 = 1024 * 1024;

/// What `from_host` says when the host memory is unreadable or too small (MU-46).
pub const HOST_UNREADABLE: &str = "Cannot read the physical memory of the host.";

/// The memory budget of a run (MU-46). The cap is 80 percent of the host memory and the default
/// budget is 50 percent, both in bytes and rounded down. The budget is the smaller of the
/// `--max-memory-mb` value and the cap, and the value 0 gives the default budget.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryBudget {
    pub cap: u64,
    pub budget: u64,
    /// The `--max-memory-mb` value that the user gave, 0 for the default.
    requested_mb: u64,
}

impl MemoryBudget {
    pub fn new(host_bytes: u64, max_memory_mb: u64) -> Self {
        let cap = percent_of(host_bytes, 80);
        let budget = if max_memory_mb == 0 {
            percent_of(host_bytes, 50)
        } else {
            max_memory_mb.saturating_mul(BYTES_PER_MIB).min(cap)
        };
        Self {
            cap,
            budget,
            requested_mb: max_memory_mb,
        }
    }

    /// The budget for a host reading, or the message when the host is unreadable or its default
    /// budget is 0.
    pub fn from_host(host: std::io::Result<u64>, max_memory_mb: u64) -> Result<Self, &'static str> {
        let host = host.map_err(|_| HOST_UNREADABLE)?;
        if percent_of(host, 50) == 0 {
            return Err(HOST_UNREADABLE);
        }
        Ok(Self::new(host, max_memory_mb))
    }

    /// A budget with a given cap and budget, for tests.
    #[cfg(test)]
    pub fn fixed(cap: u64, budget: u64) -> Self {
        Self {
            cap,
            budget,
            requested_mb: 0,
        }
    }

    /// The budget in MiB, rounded down.
    pub fn budget_mib(&self) -> u64 {
        mib(self.budget)
    }

    /// The last line of the failure text when a baseline needs more than the budget (rule 5).
    pub fn baseline_message(&self) -> String {
        self.cannot_run("the baseline tests need", "the tests")
    }

    /// The last line of the failure text when a coverage command needs more than the budget
    /// (rule 13).
    pub fn coverage_message(&self) -> String {
        self.cannot_run("the coverage command needs", "the command")
    }

    fn cannot_run(&self, subject: &str, fix: &str) -> String {
        let cap = mib(self.cap);
        if self.budget == self.cap {
            format!(
                "Mutator cannot run: {subject} more than the memory cap of {cap} MiB. Fix {fix}."
            )
        } else {
            format!(
                "Mutator cannot run: {subject} more than the memory budget of {} MiB. Fix {fix}, or raise --max-memory-mb (the cap is {cap} MiB).",
                self.budget_mib()
            )
        }
    }

    /// The line that says the cap lowered an explicit `--max-memory-mb` value, if it did.
    pub fn notice(&self) -> Option<String> {
        let asked = self.requested_mb.saturating_mul(BYTES_PER_MIB);
        (asked > self.cap).then(|| {
            format!(
                "Memory budget {} MiB: the cap of {} MiB lowered the value of --max-memory-mb.",
                self.budget_mib(),
                mib(self.cap)
            )
        })
    }
}

/// Whole MiB in `bytes`, rounded down.
pub fn mib(bytes: u64) -> u64 {
    bytes / BYTES_PER_MIB
}

/// The reason of a run that the memory budget killed (MU-35, MU-27).
pub fn limit_reason(budget: u64) -> String {
    format!("memory limit of {} MiB", mib(budget))
}

fn percent_of(bytes: u64, percent: u128) -> u64 {
    u64::try_from(u128::from(bytes) * percent / 100).unwrap_or(u64::MAX)
}

/// The physical memory of the host in bytes: pages times the page size.
pub fn host_memory_bytes() -> std::io::Result<u64> {
    let value = |name| {
        // SAFETY: `sysconf` reads a system constant and has no other effect.
        let value = unsafe { libc::sysconf(name) };
        u64::try_from(value).map_err(|_| std::io::Error::last_os_error())
    };
    value(libc::_SC_PHYS_PAGES)?
        .checked_mul(value(libc::_SC_PAGESIZE)?)
        .ok_or_else(|| std::io::Error::other("host memory overflows"))
}

/// The memory limit of a command that runs alone: the budget and the reader of the memory
/// (MU-46 rules 6, 8 and 13).
#[derive(Clone, Copy, Debug)]
pub struct MemoryLimit {
    pub budget: MemoryBudget,
    pub read: MemoryReader,
}

impl MemoryLimit {
    /// The budget with the real reader of the memory.
    pub fn system(budget: MemoryBudget) -> Self {
        Self {
            budget,
            read: group_memory_bytes,
        }
    }

    /// A pool of one slot with the budget as its limit, for a command that runs alone.
    pub fn pool(&self) -> MemoryPool {
        MemoryPool::new(self.budget.budget, 1, self.read)
    }
}

/// Reads the memory of a process group in bytes.
pub type MemoryReader = fn(i32) -> std::io::Result<u64>;

/// What the pool says about a command after a read (MU-46 rule 4).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Decision {
    /// The command runs on.
    Keep,
    /// The sum is over the budget and this command is the smallest. `seen` is the end count at
    /// that moment, for `wait_after`. The kill is not a result.
    GiveWay { seen: u64 },
    /// The command alone is over the budget. The kill is the result.
    KillOwn,
}

/// One running command: whether it runs, the value of its last read, and its process group.
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    active: bool,
    read: Option<u64>,
    /// The process group of the command. An ended slot holds a stale id, so only an active slot
    /// counts.
    pgid: i32,
}

#[derive(Debug)]
struct PoolState {
    slots: Vec<Slot>,
    /// How many commands have ended or been killed for their own memory.
    ended: u64,
    /// The first error that ended the run, when a group could not be read (MU-46 rule 15).
    stop: Option<String>,
}

/// The shared memory budget of the commands of one run (MU-46 rules 4 and 11). One slot for each
/// worker. Every decision runs under one lock, so two commands never both give way on one snapshot.
#[derive(Debug)]
pub struct MemoryPool {
    budget: u64,
    reader: MemoryReader,
    state: std::sync::Mutex<PoolState>,
    changed: std::sync::Condvar,
}

/// The process groups of the active slots. A group id of 0 or below is left out, because a kill of
/// it would name the caller's group or every process.
fn active_groups(slots: &[Slot]) -> impl Iterator<Item = i32> + '_ {
    slots
        .iter()
        .filter(|slot| slot.active && slot.pgid > 0)
        .map(|slot| slot.pgid)
}

fn kill_group(pgid: i32) {
    // SAFETY: `pgid` is the group of an active command, which a worker has not reaped yet, and
    // it is above 0, so `-pgid` names that group only.
    unsafe { libc::kill(-pgid, libc::SIGKILL) };
}

/// What `verdict` says before the pool changes a slot.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Verdict {
    Keep,
    GiveWay,
    KillOwn,
}

fn read_of(slot: &Slot) -> u64 {
    slot.read.unwrap_or_default()
}

/// The sum of the reads of the active slots. A slot with no read counts 0.
fn active_sum(slots: &[Slot]) -> u64 {
    slots
        .iter()
        .filter(|slot| slot.active)
        .map(read_of)
        .fold(0, u64::saturating_add)
}

/// The active slot with the smallest read. A tie goes to the highest index. A slot with no read
/// is never the one.
fn smallest_active(slots: &[Slot]) -> Option<usize> {
    slots
        .iter()
        .enumerate()
        .filter(|(_, slot)| slot.active && slot.read.is_some())
        .min_by_key(|(index, slot)| (read_of(slot), std::cmp::Reverse(*index)))
        .map(|(index, _)| index)
}

/// What slot `index` must do after it stored a read.
fn verdict(slots: &[Slot], index: usize, budget: u64) -> Verdict {
    if read_of(&slots[index]) > budget {
        Verdict::KillOwn
    } else if active_sum(slots) > budget && smallest_active(slots) == Some(index) {
        Verdict::GiveWay
    } else {
        Verdict::Keep
    }
}

impl MemoryPool {
    pub fn new(budget: u64, slots: usize, reader: MemoryReader) -> Self {
        Self {
            budget,
            reader,
            state: std::sync::Mutex::new(PoolState {
                slots: vec![Slot::default(); slots],
                ended: 0,
                stop: None,
            }),
            changed: std::sync::Condvar::new(),
        }
    }

    pub fn budget(&self) -> u64 {
        self.budget
    }

    /// The share of slot `slot`.
    pub fn share(&self, slot: usize) -> MemoryShare<'_> {
        MemoryShare { pool: self, slot }
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, PoolState> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// How many commands ended and how many are active, for tests.
    #[cfg(test)]
    pub fn counts(&self) -> (u64, usize) {
        let state = self.lock();
        (
            state.ended,
            state.slots.iter().filter(|slot| slot.active).count(),
        )
    }

    /// The last stored read of slot `slot`, for tests.
    #[cfg(test)]
    pub fn read_of_slot(&self, slot: usize) -> Option<u64> {
        self.lock().slots[slot].read
    }

    /// Marks slot `slot` active with no read and the group `pgid`. True when the run has stopped
    /// already, so the caller kills its own group at once (MU-46 rule 15).
    fn start(&self, slot: usize, pgid: i32) -> bool {
        let mut state = self.lock();
        state.slots[slot] = Slot {
            active: true,
            read: None,
            pgid,
        };
        state.stop.is_some()
    }

    /// Ends the run because a group cannot be read: keeps the first error, kills the groups of
    /// the active slots of this pool, and wakes every waiting command.
    fn stop(&self, error: String) {
        let mut state = self.lock();
        state.stop.get_or_insert(error);
        active_groups(&state.slots).for_each(kill_group);
        self.changed.notify_all();
    }

    /// The error that stopped the run, if any.
    pub fn stopped(&self) -> Option<String> {
        self.lock().stop.clone()
    }

    /// Stores a read of slot `slot` and decides.
    fn store(&self, slot: usize, bytes: u64) -> Decision {
        let mut state = self.lock();
        state.slots[slot].read = Some(bytes);
        match verdict(&state.slots, slot, self.budget) {
            Verdict::Keep => Decision::Keep,
            Verdict::GiveWay => {
                state.slots[slot].active = false;
                Decision::GiveWay { seen: state.ended }
            }
            Verdict::KillOwn => {
                state.slots[slot].active = false;
                state.ended += 1;
                self.changed.notify_all();
                Decision::KillOwn
            }
        }
    }

    /// Marks slot `slot` inactive, counts the end and wakes the waiting commands.
    fn end(&self, slot: usize) {
        let mut state = self.lock();
        state.slots[slot].active = false;
        state.ended += 1;
        self.changed.notify_all();
    }

    /// Waits until another command has ended since `seen`, until no command is active, or until
    /// the run has stopped.
    fn wait_after(&self, seen: u64) {
        let mut state = self.lock();
        while state.ended <= seen
            && state.stop.is_none()
            && state.slots.iter().any(|slot| slot.active)
        {
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(std::sync::PoisonError::into_inner);
        }
    }
}

/// One slot of a pool: the part of the pool that one command uses.
#[derive(Clone, Copy, Debug)]
pub struct MemoryShare<'a> {
    pool: &'a MemoryPool,
    slot: usize,
}

impl MemoryShare<'_> {
    pub fn budget(&self) -> u64 {
        self.pool.budget
    }

    pub fn reader(&self) -> MemoryReader {
        self.pool.reader
    }

    /// Waits until another command ends since `seen` (MU-46 rule 11).
    pub fn wait_after(&self, seen: u64) {
        self.pool.wait_after(seen);
    }

    /// Marks the slot active. True when the run has stopped, and then the caller kills its group.
    pub fn start(&self, pgid: i32) -> bool {
        self.pool.start(self.slot, pgid)
    }

    /// Ends the run because the memory of a group cannot be read (MU-46 rule 15).
    pub fn stop(&self, error: String) {
        self.pool.stop(error);
    }

    pub fn store(&self, bytes: u64) -> Decision {
        self.pool.store(self.slot, bytes)
    }

    pub fn end(&self) {
        self.pool.end(self.slot);
    }
}

/// Total footprint in bytes of every process in the process group `pgid` (MU-46 rule 14). Zero
/// when the group is gone. An error when the system refuses to tell, for example in a sandbox.
#[cfg(target_os = "macos")]
pub fn group_memory_bytes(pgid: i32) -> std::io::Result<u64> {
    group_pids(pgid)?.into_iter().map(footprint_bytes).sum()
}

/// `PROC_PGRP_ONLY` of `<sys/proc_info.h>`: `proc_listpids` lists the processes of one group.
#[cfg(target_os = "macos")]
const PROC_PGRP_ONLY: u32 = 2;

/// The pids in group `pgid`. The buffer grows until the list fits. `proc_listpids` returns 0
/// both for an empty group and for a failure, so `errno` tells the two apart.
#[cfg(target_os = "macos")]
fn group_pids(pgid: i32) -> std::io::Result<Vec<i32>> {
    let Ok(group) = u32::try_from(pgid) else {
        return Ok(Vec::new());
    };
    let mut pids = vec![i32::default(); 256];
    loop {
        let size = i32::try_from(pids.len() * size_of::<i32>()).unwrap_or(i32::MAX);
        // SAFETY: `__error` returns the address of the thread's `errno`, which is writable.
        unsafe { *libc::__error() = i32::default() };
        // SAFETY: `pids` holds `size` writable bytes, and `proc_listpids` writes at most that many.
        let bytes =
            unsafe { libc::proc_listpids(PROC_PGRP_ONLY, group, pids.as_mut_ptr().cast(), size) };
        let count = usize::try_from(bytes).unwrap_or_default() / size_of::<i32>();
        if let Some(error) = listing_error(count, std::io::Error::last_os_error()) {
            return Err(error);
        }
        if count < pids.len() {
            pids.truncate(count);
            return Ok(pids);
        }
        pids.resize(pids.len() * 2, i32::default());
    }
}

/// The failure of a listing that found nothing. `proc_listpids` returns 0 for a failure too, and
/// then `errno` is not 0.
#[cfg(target_os = "macos")]
fn listing_error(count: usize, error: std::io::Error) -> Option<std::io::Error> {
    (count == 0 && error.raw_os_error().is_some_and(|code| code != 0)).then_some(error)
}

/// Footprint of one process, which counts compressed memory; zero when it is gone.
#[cfg(target_os = "macos")]
fn footprint_bytes(pid: i32) -> std::io::Result<u64> {
    let mut info = std::mem::MaybeUninit::<libc::rusage_info_v2>::zeroed();
    // SAFETY: `info` is a zeroed buffer of the size of `rusage_info_v2`, which the call fills for
    // the flavor `RUSAGE_INFO_V2`. The C type of the argument is a pointer to that buffer.
    let status = unsafe {
        libc::proc_pid_rusage(
            pid,
            libc::RUSAGE_INFO_V2,
            info.as_mut_ptr().cast::<libc::rusage_info_t>(),
        )
    };
    // SAFETY: the buffer was zeroed, and every field of the struct is a plain integer.
    let footprint = unsafe { info.assume_init() }.ri_phys_footprint;
    footprint_result(status, std::io::Error::last_os_error(), footprint)
}

/// The footprint of a process from the status of `proc_pid_rusage`. A process that is gone
/// (`ESRCH`) counts as 0, and another error is an error.
#[cfg_attr(not(any(test, target_os = "macos")), allow(dead_code))]
fn footprint_result(status: i32, error: std::io::Error, footprint: u64) -> std::io::Result<u64> {
    if status == i32::default() {
        return Ok(footprint);
    }
    match error.raw_os_error() {
        Some(libc::ESRCH) => Ok(u64::default()),
        _ => Err(error),
    }
}

/// Total resident plus swapped bytes of every process in the process group `pgid`, from `/proc`
/// (MU-46 rule 14).
#[cfg(not(target_os = "macos"))]
pub fn group_memory_bytes(pgid: i32) -> std::io::Result<u64> {
    // SAFETY: `sysconf` has no preconditions.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    proc_group_bytes(
        std::path::Path::new("/proc"),
        pgid,
        u64::try_from(page).unwrap_or(4096),
    )
}

/// Sums the resident pages of every `<proc_dir>/<pid>/stat` whose process group is `pgid`, plus
/// the `VmSwap` of its `status` file. Linux reads `/proc` this way. The function is public so that
/// every host can test it. An error when `proc_dir` cannot be listed. A process that ends during
/// the read counts as zero, and a missing status file counts as no swap.
pub fn proc_group_bytes(
    proc_dir: &std::path::Path,
    pgid: i32,
    page_size: u64,
) -> std::io::Result<u64> {
    let total = std::fs::read_dir(proc_dir)?
        .flatten()
        .filter_map(|entry| {
            let dir = entry.path();
            let (group, pages) = parse_stat(&std::fs::read_to_string(dir.join("stat")).ok()?)?;
            (group == pgid).then(|| {
                pages
                    .saturating_mul(page_size)
                    .saturating_add(swap_bytes(&dir))
            })
        })
        .sum();
    Ok(total)
}

/// The swapped bytes of the process in `dir`, 0 when its status file cannot be read.
fn swap_bytes(dir: &std::path::Path) -> u64 {
    std::fs::read_to_string(dir.join("status"))
        .map(|text| parse_swap(&text))
        .unwrap_or_default()
}

/// The swapped bytes in the text of a `status` file. The `VmSwap` value is in kibibytes. A text
/// with no `VmSwap` line gives 0.
pub fn parse_swap(text: &str) -> u64 {
    text.lines()
        .find_map(|line| line.strip_prefix("VmSwap:"))
        .and_then(|rest| rest.split_whitespace().next()?.parse::<u64>().ok())
        .map_or(0, |kibibytes| kibibytes.saturating_mul(1024))
}

/// The line that ends the run when the memory of a group cannot be read (MU-46 rule 15).
pub fn unreadable_message(error: &str) -> String {
    format!(
        "Mutator cannot run: it cannot read the memory of the test run ({error}), so it cannot keep the memory budget."
    )
}

/// The process group and the resident pages of one `/proc/<pid>/stat` line. The command name
/// sits in parentheses and can hold spaces and parentheses, so the fields start after the last `)`.
pub fn parse_stat(text: &str) -> Option<(i32, u64)> {
    let (_, rest) = text.rsplit_once(')')?;
    let fields: Vec<&str> = rest.split_whitespace().collect();
    // After the name: state, ppid, pgrp, ..., rss is the 22nd field after the name.
    Some((fields.get(2)?.parse().ok()?, fields.get(21)?.parse().ok()?))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GIB: u64 = 1024 * 1024 * 1024;

    #[test]
    fn mu_46_cap_is_80_percent_of_the_host_rounded_down() {
        assert_eq!(MemoryBudget::new(10 * GIB, 0).cap, 8 * GIB);
        assert_eq!(MemoryBudget::new(1003, 0).cap, 802);
    }

    #[test]
    fn mu_46_default_budget_is_50_percent_of_the_host_rounded_down() {
        assert_eq!(MemoryBudget::new(10 * GIB, 0).budget, 5 * GIB);
        assert_eq!(MemoryBudget::new(1003, 0).budget, 501);
    }

    #[test]
    fn mu_46_a_host_under_two_bytes_has_no_cap() {
        for host in [0, 1] {
            assert_eq!(
                MemoryBudget::from_host(Ok(host), 0),
                Err(HOST_UNREADABLE),
                "{host}"
            );
        }
        assert!(MemoryBudget::from_host(Ok(2), 0).is_ok());
        let error = std::io::Error::other("no");
        assert_eq!(MemoryBudget::from_host(Err(error), 0), Err(HOST_UNREADABLE));
    }

    #[test]
    fn mu_46_budget_is_the_smaller_of_flag_and_cap() {
        let host = 10 * GIB;
        assert_eq!(MemoryBudget::new(host, 6144).budget, 6 * GIB);
        assert_eq!(MemoryBudget::new(host, 100).budget, 100 * BYTES_PER_MIB);
        assert_eq!(MemoryBudget::new(host, 8192).budget, 8 * GIB);
    }

    #[test]
    fn mu_46_budget_zero_and_default_give_the_default_budget_and_above_the_cap_gives_the_cap() {
        let host = 10 * GIB;
        let default = MemoryBudget::new(host, 0);
        assert_eq!(default.budget, 5 * GIB);
        assert_eq!(MemoryBudget::new(host, 99_999_999).budget, default.cap);
        assert_eq!(MemoryBudget::new(host, u64::MAX).budget, default.cap);
    }

    #[test]
    fn mu_46_notice_when_the_cap_lowers_an_explicit_value() {
        let budget = MemoryBudget::new(10 * GIB, 99_999);
        assert_eq!(
            budget.notice().as_deref(),
            Some(
                "Memory budget 8192 MiB: the cap of 8192 MiB lowered the value of --max-memory-mb."
            )
        );
    }

    #[test]
    fn mu_46_no_notice_for_the_default_zero_or_a_value_under_the_cap() {
        for mb in [0, 1, 8192] {
            assert_eq!(MemoryBudget::new(10 * GIB, mb).notice(), None, "{mb}");
        }
    }

    #[test]
    fn mu_46_host_memory_is_read_from_the_system() {
        assert!(host_memory_bytes().expect("host memory") > 0);
    }

    const MIB: u64 = BYTES_PER_MIB;

    fn quiet(_pgid: i32) -> std::io::Result<u64> {
        Ok(0)
    }

    /// A pool whose slots are all active with no read.
    fn started(budget: u64, slots: usize) -> MemoryPool {
        let pool = MemoryPool::new(budget, slots, quiet);
        (0..slots).for_each(|slot| {
            pool.start(slot, 0);
        });
        pool
    }

    fn slot(active: bool, read: Option<u64>) -> Slot {
        Slot {
            active,
            read,
            pgid: i32::default(),
        }
    }

    /// MU-46 rule 4: the sum counts the active slots, and a slot with no read counts 0.
    #[test]
    fn mu_46_the_pool_sums_the_slots() {
        let slots = [slot(true, Some(5)), slot(true, None), slot(true, Some(7))];
        assert_eq!(active_sum(&slots), 12);
        assert_eq!(active_sum(&[]), 0);
        let huge = [slot(true, Some(u64::MAX)), slot(true, Some(1))];
        assert_eq!(active_sum(&huge), u64::MAX);
    }

    /// MU-46 rule 4: a released slot counts 0.
    #[test]
    fn mu_46_a_released_slot_counts_as_zero() {
        assert_eq!(active_sum(&[slot(false, Some(50)), slot(true, Some(7))]), 7);
        let pool = started(100, 2);
        assert_eq!(pool.store(0, 60), Decision::Keep);
        assert_eq!(pool.store(1, 60), Decision::GiveWay { seen: 0 });
        pool.start(1, 0);
        pool.end(0);
        assert_eq!(
            pool.store(1, 60),
            Decision::Keep,
            "slot 0 holds nothing now"
        );
    }

    /// MU-46 rule 4: a sum over the budget picks the active slot with the smallest read.
    #[test]
    fn mu_46_a_sum_over_the_budget_picks_the_smallest_slot() {
        let pool = started(100, 3);
        assert_eq!(pool.store(0, 50), Decision::Keep);
        assert_eq!(pool.store(2, 40), Decision::Keep);
        assert_eq!(pool.store(1, 30), Decision::GiveWay { seen: 0 });
        assert_eq!(pool.counts(), (0, 2), "a give way is not an end");
        assert_eq!(
            pool.store(0, 50),
            Decision::Keep,
            "slot 1 holds nothing now"
        );
    }

    /// MU-46 rule 4: the slot with the largest read is not picked while another slot is active.
    #[test]
    fn mu_46_the_largest_slot_is_not_picked_while_another_slot_is_active() {
        let pool = started(100, 3);
        assert_eq!(pool.store(1, 30), Decision::Keep);
        assert_eq!(pool.store(2, 40), Decision::Keep);
        assert_eq!(
            pool.store(0, 60),
            Decision::Keep,
            "130 is over, but 60 is the largest"
        );
        assert_eq!(pool.counts(), (0, 3));
    }

    /// MU-46 rule 4: on a tie the highest slot gives way and the lowest keeps running.
    #[test]
    fn mu_46_a_tie_picks_the_highest_slot() {
        let slots = [slot(true, Some(60)), slot(true, Some(60))];
        assert_eq!(smallest_active(&slots), Some(1));
        assert_eq!(verdict(&slots, 1, 100), Verdict::GiveWay);
        assert_eq!(verdict(&slots, 0, 100), Verdict::Keep);
    }

    /// MU-46 rule 4: a sum equal to the budget kills nothing, and a read equal to it is not over.
    #[test]
    fn mu_46_a_sum_equal_to_the_budget_kills_nothing() {
        let pool = started(100, 2);
        assert_eq!(pool.store(0, 50), Decision::Keep);
        assert_eq!(pool.store(1, 50), Decision::Keep);
        let alone = started(100, 1);
        assert_eq!(alone.store(0, 100), Decision::Keep);
        assert_eq!(alone.store(0, 101), Decision::KillOwn);
    }

    /// MU-46 rule 4: a command with no read is never the one that gives way.
    #[test]
    fn mu_46_a_command_with_no_read_is_never_the_candidate() {
        let slots = [slot(true, None), slot(true, Some(90)), slot(true, Some(20))];
        assert_eq!(smallest_active(&slots), Some(2));
        let waiting = [slot(true, None), slot(false, Some(1))];
        assert_eq!(smallest_active(&waiting), None);
        let pool = started(100, 3);
        assert_eq!(pool.store(1, 90), Decision::Keep);
        assert_eq!(pool.store(2, 20), Decision::GiveWay { seen: 0 });
    }

    /// MU-46 rule 4: a read over the budget by itself is killed at once, whatever the others hold,
    /// also when it is the smallest and also when a neighbor has no read yet.
    #[test]
    fn mu_46_a_command_over_the_budget_by_itself_never_gives_way() {
        let slots = [slot(true, Some(150)), slot(true, Some(200))];
        assert_eq!(smallest_active(&slots), Some(0));
        assert_eq!(verdict(&slots, 0, 100), Verdict::KillOwn);
        let pool = started(100, 2);
        assert_eq!(
            pool.store(0, 101),
            Decision::KillOwn,
            "the neighbor has no read"
        );
    }

    /// MU-46 rule 4: a kill for its own memory is a real end: it counts and frees the slot.
    #[test]
    fn mu_46_a_command_over_the_budget_by_itself_is_a_kill_for_good() {
        let pool = started(100, 2);
        assert_eq!(pool.store(0, 101), Decision::KillOwn);
        assert_eq!(pool.counts(), (1, 1));
        assert_eq!(
            pool.store(1, 100),
            Decision::Keep,
            "slot 0 holds nothing now"
        );
    }

    /// MU-46 rule 4: one lock covers store and decide, so two commands never both give way.
    #[test]
    fn mu_46_two_commands_never_both_give_way_on_one_snapshot() {
        for _ in 0..200 {
            let pool = started(100, 2);
            let gate = std::sync::Barrier::new(2);
            let ways = std::thread::scope(|scope| {
                let run = |slot| {
                    let (pool, gate) = (&pool, &gate);
                    scope.spawn(move || {
                        gate.wait();
                        usize::from(pool.store(slot, 60) != Decision::Keep)
                    })
                };
                let (first, second) = (run(0), run(1));
                first.join().unwrap() + second.join().unwrap()
            });
            assert!(ways <= 1, "both commands gave way");
        }
    }

    /// Runs `wait_after(seen)` in a thread and returns the channel that says when it returned.
    fn wait_in_thread(
        pool: &std::sync::Arc<MemoryPool>,
        seen: u64,
    ) -> std::sync::mpsc::Receiver<()> {
        let (sender, receiver) = std::sync::mpsc::channel();
        let pool = std::sync::Arc::clone(pool);
        std::thread::spawn(move || {
            pool.wait_after(seen);
            let _ = sender.send(());
        });
        receiver
    }

    const SOON: std::time::Duration = std::time::Duration::from_millis(150);
    const LATE: std::time::Duration = std::time::Duration::from_secs(10);

    /// MU-46 rule 11: a command that gave way waits until another command ends.
    #[test]
    fn mu_46_a_command_that_gave_way_waits_until_another_command_ends() {
        let pool = std::sync::Arc::new(started(100, 2));
        assert_eq!(pool.store(0, 60), Decision::Keep);
        assert_eq!(pool.store(1, 60), Decision::GiveWay { seen: 0 });
        let waiting = wait_in_thread(&pool, 0);
        assert!(waiting.recv_timeout(SOON).is_err(), "slot 0 still runs");
        pool.end(0);
        assert!(waiting.recv_timeout(LATE).is_ok(), "an end wakes the wait");
    }

    /// MU-46 rule 11: an end that happened before the wait started is seen.
    #[test]
    fn mu_46_the_wait_sees_an_end_that_came_first() {
        let pool = std::sync::Arc::new(started(100, 2));
        pool.end(0);
        assert!(wait_in_thread(&pool, 0).recv_timeout(LATE).is_ok());
    }

    /// MU-46 rule 11: a kill for good wakes a waiting command.
    #[test]
    fn mu_46_a_kill_for_good_wakes_a_waiting_command() {
        let pool = std::sync::Arc::new(MemoryPool::new(100, 3, quiet));
        pool.start(0, 0);
        pool.start(1, 0);
        let waiting = wait_in_thread(&pool, 0);
        assert!(waiting.recv_timeout(SOON).is_err());
        assert_eq!(pool.store(0, 101), Decision::KillOwn);
        assert!(waiting.recv_timeout(LATE).is_ok());
    }

    /// MU-46 rule 11: the wait ends when no other command is active.
    #[test]
    fn mu_46_the_wait_ends_when_no_other_command_is_active() {
        let idle = std::sync::Arc::new(MemoryPool::new(100, 2, quiet));
        assert!(wait_in_thread(&idle, 0).recv_timeout(LATE).is_ok());
    }

    fn cannot_run_budget(cap_mib: u64, budget_mib: u64) -> MemoryBudget {
        MemoryBudget::fixed(cap_mib * MIB, budget_mib * MIB)
    }

    /// MU-46 rule 5: a budget under the cap tells the user to raise the flag.
    #[test]
    fn mu_46_baseline_memory_message_says_to_raise_the_flag_below_the_cap() {
        assert_eq!(
            cannot_run_budget(100, 40).baseline_message(),
            "Mutator cannot run: the baseline tests need more than the memory budget of 40 MiB. Fix the tests, or raise --max-memory-mb (the cap is 100 MiB)."
        );
    }

    /// MU-46 rule 5: a budget at the cap has nothing to raise.
    #[test]
    fn mu_46_baseline_memory_message_says_to_fix_the_tests_at_the_cap() {
        assert_eq!(
            cannot_run_budget(100, 100).baseline_message(),
            "Mutator cannot run: the baseline tests need more than the memory cap of 100 MiB. Fix the tests."
        );
    }

    /// MU-46 rule 13: a budget under the cap tells the user to raise the flag.
    #[test]
    fn mu_46_coverage_memory_message_says_to_raise_the_flag_below_the_cap() {
        assert_eq!(
            cannot_run_budget(100, 40).coverage_message(),
            "Mutator cannot run: the coverage command needs more than the memory budget of 40 MiB. Fix the command, or raise --max-memory-mb (the cap is 100 MiB)."
        );
    }

    /// MU-46 rule 13: a budget at the cap has nothing to raise.
    #[test]
    fn mu_46_coverage_memory_message_says_to_fix_the_command_at_the_cap() {
        assert_eq!(
            cannot_run_budget(100, 100).coverage_message(),
            "Mutator cannot run: the coverage command needs more than the memory cap of 100 MiB. Fix the command."
        );
        assert_eq!(limit_reason(32 * MIB), "memory limit of 32 MiB");
        assert_eq!(limit_reason(32 * MIB + 5), "memory limit of 32 MiB");
    }

    /// MU-25: a group of two processes counts both, and a pid that is not a group counts nothing.
    #[cfg(target_os = "macos")]
    #[test]
    fn mu_25_group_memory_bytes_counts_every_process_of_the_group() {
        use std::os::unix::process::CommandExt;
        let mut child = std::process::Command::new("sh")
            .args(["-c", "sleep 30 & sleep 30; wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        let pgid = i32::try_from(child.id()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let pids = group_pids(pgid).unwrap();
        let total = group_memory_bytes(pgid).unwrap();
        // SAFETY: `pgid` names the group of the child spawned above.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
        let _ = child.wait();
        assert!(pids.len() >= 3, "sh and two sleeps, got {pids:?}");
        assert!(total >= 3 * 16 * 1024, "resident bytes: {total}");
        assert_eq!(group_memory_bytes(pgid).unwrap(), 0, "the group is gone");
        assert_eq!(group_memory_bytes(-1).unwrap(), 0);
    }

    /// MU-25: an empty listing is a failure only when `errno` is set, and a full one never is.
    #[cfg(target_os = "macos")]
    #[test]
    fn mu_25_an_empty_listing_with_errno_set_is_a_failure() {
        let denied = || std::io::Error::from_raw_os_error(libc::EPERM);
        let clear = || std::io::Error::from_raw_os_error(i32::default());
        assert_eq!(
            listing_error(0, denied()).unwrap().raw_os_error(),
            Some(libc::EPERM)
        );
        assert!(listing_error(0, clear()).is_none());
        assert!(listing_error(3, denied()).is_none());
        assert!(listing_error(0, std::io::Error::from(std::io::ErrorKind::Other)).is_none());
    }

    /// MU-25: a process that is gone has no footprint, and that is not a failure.
    #[cfg(target_os = "macos")]
    #[test]
    fn mu_25_footprint_of_a_gone_process_is_zero() {
        assert_eq!(footprint_bytes(i32::MAX).unwrap(), 0);
    }

    /// MU-25: a group larger than the first buffer is listed whole.
    #[cfg(target_os = "macos")]
    #[test]
    fn mu_25_group_pids_lists_more_processes_than_the_first_buffer() {
        use std::os::unix::process::CommandExt;
        let mut child = std::process::Command::new("sh")
            .args([
                "-c",
                "i=0; while [ $i -lt 300 ]; do sleep 30 & i=$((i+1)); done; wait",
            ])
            .process_group(0)
            .spawn()
            .unwrap();
        let pgid = i32::try_from(child.id()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let count = group_pids(pgid).unwrap().len();
        // SAFETY: `pgid` names the group of the child spawned above.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
        let _ = child.wait();
        assert!(count > 256, "listed {count}");
    }

    /// MU-25: the Linux reader takes pgrp and rss from `stat`, even when the name holds `) (`.
    #[test]
    fn mu_25_proc_stat_gives_group_and_resident_pages() {
        let text = "123 (a b) (c) S 1 777 777 0 -1 4194304 1 2 3 4 5 6 7 8 20 0 1 0 100 1000 25 18446744073709551615 0 0";
        assert_eq!(parse_stat(text), Some((777, 25)));
        assert_eq!(parse_stat("garbage"), None);
        assert_eq!(parse_stat("1 (x) S 1"), None);
    }

    /// MU-25: the Linux reader adds the processes of one group and skips the others.
    #[test]
    fn mu_25_proc_group_bytes_sums_only_the_group() {
        let dir = tempfile::tempdir().unwrap();
        let stat = |pid: &str, group: u32, pages: u32| {
            let line =
                format!("{pid} (x) S 1 {group} 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 1 1 {pages} 0");
            std::fs::create_dir(dir.path().join(pid)).unwrap();
            std::fs::write(dir.path().join(pid).join("stat"), line).unwrap();
        };
        stat("10", 5, 3);
        stat("11", 5, 4);
        stat("12", 6, 100);
        std::fs::create_dir(dir.path().join("self")).unwrap();
        assert_eq!(proc_group_bytes(dir.path(), 5, 4096).unwrap(), 7 * 4096);
        assert_eq!(proc_group_bytes(dir.path(), 9, 4096).unwrap(), 0);
    }

    /// MU-25: a `/proc` that cannot be listed is an error, not zero bytes.
    #[test]
    fn mu_25_an_unreadable_proc_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(proc_group_bytes(&dir.path().join("none"), 5, 4096).is_err());
    }

    /// A fake `/proc` entry of group `group` with `pages` resident pages and a status file.
    fn fake_process(dir: &std::path::Path, pid: &str, group: u32, pages: u32, status: &str) {
        let line = format!("{pid} (x) S 1 {group} 1 0 -1 0 0 0 0 0 0 0 0 0 20 0 1 0 1 1 {pages} 0");
        std::fs::create_dir(dir.join(pid)).unwrap();
        std::fs::write(dir.join(pid).join("stat"), line).unwrap();
        if !status.is_empty() {
            std::fs::write(dir.join(pid).join("status"), status).unwrap();
        }
    }

    /// MU-46 rule 14: the Linux reading adds the swapped memory to the resident memory.
    #[test]
    fn mu_46_linux_reading_adds_the_swapped_memory_to_the_resident_memory() {
        let dir = tempfile::tempdir().unwrap();
        fake_process(dir.path(), "10", 5, 3, "Name:\tx\nVmSwap:\t       8 kB\n");
        fake_process(dir.path(), "11", 5, 4, "VmSwap:\t 2 kB\n");
        fake_process(dir.path(), "12", 6, 100, "VmSwap:\t 999 kB\n");
        assert_eq!(
            proc_group_bytes(dir.path(), 5, 4096).unwrap(),
            7 * 4096 + 10 * 1024
        );
    }

    /// MU-46 rule 14: a status file with no `VmSwap` line, or no status file, counts no swap.
    #[test]
    fn mu_46_a_status_file_without_vmswap_counts_no_swap() {
        assert_eq!(parse_swap("Name:\tx\nVmRSS:\t 10 kB\n"), 0);
        assert_eq!(parse_swap(""), 0);
        assert_eq!(parse_swap("VmSwap:\n"), 0);
        assert_eq!(parse_swap("VmSwap: lots kB\n"), 0);
        let dir = tempfile::tempdir().unwrap();
        fake_process(dir.path(), "10", 5, 3, "");
        fake_process(dir.path(), "11", 5, 4, "Name:\tx\n");
        assert_eq!(proc_group_bytes(dir.path(), 5, 4096).unwrap(), 7 * 4096);
    }

    /// MU-46 rule 14: the value of `VmSwap` is in kibibytes.
    #[test]
    fn mu_46_vmswap_is_read_in_kibibytes() {
        assert_eq!(parse_swap("VmSwap:\t       1 kB\n"), 1024);
        assert_eq!(
            parse_swap("Name:\tx\nVmSwap:\t 12 kB\nThreads:\t1\n"),
            12_288
        );
        assert_eq!(parse_swap(&format!("VmSwap: {} kB", u64::MAX)), u64::MAX);
    }

    /// MU-46 rule 14: a process that ended during the read counts as 0 on both systems.
    #[test]
    fn mu_46_a_process_that_ended_counts_as_zero_memory() {
        let gone = || std::io::Error::from_raw_os_error(libc::ESRCH);
        assert_eq!(footprint_result(-1, gone(), 77).unwrap(), 0);
        let denied = std::io::Error::from_raw_os_error(libc::EPERM);
        assert_eq!(
            footprint_result(-1, denied, 77).unwrap_err().raw_os_error(),
            Some(libc::EPERM)
        );
        assert_eq!(footprint_result(0, gone(), 77).unwrap(), 77);
        assert!(footprint_result(-1, std::io::Error::other("x"), 77).is_err());
        let dir = tempfile::tempdir().unwrap();
        std::fs::create_dir(dir.path().join("10")).unwrap();
        fake_process(dir.path(), "11", 5, 4, "");
        assert_eq!(proc_group_bytes(dir.path(), 5, 4096).unwrap(), 4 * 4096);
    }

    /// MU-46 rule 14: a live group that the test starts in its own process group has memory.
    #[test]
    fn mu_46_the_memory_of_a_live_group_is_above_zero() {
        use std::os::unix::process::CommandExt;
        let mut child = std::process::Command::new("sleep")
            .arg("30")
            .process_group(0)
            .spawn()
            .unwrap();
        let pgid = i32::try_from(child.id()).unwrap();
        let total = group_memory_bytes(pgid);
        let _ = child.kill();
        let _ = child.wait();
        assert!(total.unwrap() > 0);
    }

    /// MU-46 rule 15: the message names the error.
    #[test]
    fn mu_46_unreadable_memory_message_names_the_error() {
        assert_eq!(
            unreadable_message("Operation not permitted"),
            "Mutator cannot run: it cannot read the memory of the test run (Operation not permitted), so it cannot keep the memory budget."
        );
    }

    /// A child in its own process group that sleeps, and the guard that kills it.
    struct Sleeper(std::process::Child);

    impl Sleeper {
        fn new() -> Self {
            use std::os::unix::process::CommandExt;
            Self(
                std::process::Command::new("sleep")
                    .arg("30")
                    .process_group(0)
                    .spawn()
                    .unwrap(),
            )
        }

        fn pgid(&self) -> i32 {
            i32::try_from(self.0.id()).unwrap()
        }

        /// True when the child ended within 10 seconds.
        fn ended(&mut self) -> bool {
            let deadline = std::time::Instant::now() + LATE;
            while std::time::Instant::now() < deadline {
                if self.0.try_wait().unwrap().is_some() {
                    return true;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            false
        }
    }

    impl Drop for Sleeper {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    /// MU-46 rule 15: the stop kills the groups of the active slots only, and only of this pool.
    #[test]
    fn mu_46_kill_all_kills_the_active_slots_only() {
        let (mut active, mut ended, mut other) = (Sleeper::new(), Sleeper::new(), Sleeper::new());
        let pool = MemoryPool::new(100, 2, quiet);
        pool.start(0, active.pgid());
        pool.start(1, ended.pgid());
        pool.end(1);
        pool.stop("denied".to_owned());
        assert!(active.ended(), "the active group is killed");
        assert!(!ended.ended_within(SOON), "an ended slot is skipped");
        assert!(!other.ended_within(SOON), "another pool is not touched");
    }

    impl Sleeper {
        fn ended_within(&mut self, time: std::time::Duration) -> bool {
            std::thread::sleep(time);
            self.0.try_wait().unwrap().is_some()
        }
    }

    /// MU-46 rule 15: the kill names the group, so a member that is not the leader dies too.
    #[test]
    fn mu_46_the_stop_kills_every_member_of_the_group() {
        use std::os::unix::process::CommandExt;
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("pids");
        let script = format!("sleep 30 & echo $! > '{}'; wait", file.display());
        let mut leader = std::process::Command::new("sh")
            .args(["-c", &script])
            .process_group(0)
            .spawn()
            .unwrap();
        let pgid = i32::try_from(leader.id()).unwrap();
        let deadline = std::time::Instant::now() + LATE;
        let member = loop {
            let text = std::fs::read_to_string(&file).unwrap_or_default();
            if let Ok(pid) = text.trim().parse::<i32>() {
                break pid;
            }
            assert!(std::time::Instant::now() < deadline, "no member pid");
            std::thread::sleep(std::time::Duration::from_millis(10));
        };
        let pool = MemoryPool::new(100, 1, quiet);
        pool.start(0, pgid);
        pool.stop("denied".to_owned());
        let _ = leader.wait();
        let deadline = std::time::Instant::now() + LATE;
        // SAFETY: signal 0 only tests whether the member that this test started still exists.
        while unsafe { libc::kill(member, 0) } == 0 && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        // SAFETY: as above, and the kill below is for the member that this test started.
        let alive = unsafe { libc::kill(member, 0) } == 0;
        if alive {
            // SAFETY: `member` is the background child of the shell that this test started.
            unsafe { libc::kill(member, libc::SIGKILL) };
        }
        assert!(!alive, "the member outside the leader survived the stop");
    }

    /// MU-46 rule 15: the groups to kill are the active slots with a positive id.
    #[test]
    fn mu_46_rule_15_kills_only_the_groups_of_its_own_pool() {
        let live = |pgid| Slot {
            active: true,
            read: None,
            pgid,
        };
        let gone = Slot {
            active: false,
            ..live(30)
        };
        let slots = [live(10), gone, live(0), live(-4), live(1), Slot::default()];
        assert_eq!(active_groups(&slots).collect::<Vec<_>>(), [10, 1]);
    }

    /// MU-46 rule 15: a command that starts after the stop is told so, and the first error stays.
    #[test]
    fn mu_46_start_after_stop_kills_its_own_group() {
        let pool = MemoryPool::new(100, 2, quiet);
        assert!(!pool.start(0, 0), "no stop yet");
        assert_eq!(pool.stopped(), None);
        pool.stop("first".to_owned());
        pool.stop("second".to_owned());
        assert_eq!(pool.stopped().as_deref(), Some("first"));
        assert!(pool.start(1, 0), "the run has stopped");
    }

    /// MU-46 rule 15: the stop wakes a waiting command, though no command ended.
    #[test]
    fn mu_46_the_stop_flag_wakes_a_waiting_command() {
        let pool = std::sync::Arc::new(started(100, 2));
        let waiting = wait_in_thread(&pool, 0);
        assert!(waiting.recv_timeout(SOON).is_err(), "both commands run");
        pool.stop("denied".to_owned());
        assert!(waiting.recv_timeout(LATE).is_ok());
    }
}
