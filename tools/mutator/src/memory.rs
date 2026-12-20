// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
// SPDX-License-Identifier: MIT
//! Resident memory of a process group (MU-25). The original has no memory limit, so this file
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
            read: group_resident_bytes,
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

/// One running command: whether it runs, and the value of its last read.
#[derive(Clone, Copy, Debug, Default)]
struct Slot {
    active: bool,
    read: Option<u64>,
}

#[derive(Debug)]
struct PoolState {
    slots: Vec<Slot>,
    /// How many commands have ended or been killed for their own memory.
    ended: u64,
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

    /// Marks slot `slot` active with no read.
    fn start(&self, slot: usize) {
        self.lock().slots[slot] = Slot {
            active: true,
            read: None,
        };
    }

    /// Forgets the read of slot `slot`, for a command whose memory cannot be read any more.
    fn clear_read(&self, slot: usize) {
        self.lock().slots[slot].read = None;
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

    /// Waits until another command has ended since `seen`, or until no command is active.
    fn wait_after(&self, seen: u64) {
        let mut state = self.lock();
        while state.ended <= seen && state.slots.iter().any(|slot| slot.active) {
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

    pub fn start(&self) {
        self.pool.start(self.slot);
    }

    pub fn clear_read(&self) {
        self.pool.clear_read(self.slot);
    }

    pub fn store(&self, bytes: u64) -> Decision {
        self.pool.store(self.slot, bytes)
    }

    pub fn end(&self) {
        self.pool.end(self.slot);
    }
}

/// Total resident bytes of every process in the process group `pgid`. Zero when the group is
/// gone. An error when the system refuses to tell, for example in a sandbox.
#[cfg(target_os = "macos")]
pub fn group_resident_bytes(pgid: i32) -> std::io::Result<u64> {
    group_pids(pgid)?.into_iter().map(resident_bytes).sum()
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

/// Resident bytes of one process; zero when it is gone.
#[cfg(target_os = "macos")]
fn resident_bytes(pid: i32) -> std::io::Result<u64> {
    let mut info = std::mem::MaybeUninit::<libc::proc_taskinfo>::zeroed();
    let size = i32::try_from(size_of::<libc::proc_taskinfo>()).unwrap_or(i32::MAX);
    // SAFETY: `info` is a zeroed buffer of `size` bytes, the size of `proc_taskinfo`.
    let filled = unsafe {
        libc::proc_pidinfo(
            pid,
            libc::PROC_PIDTASKINFO,
            u64::default(),
            info.as_mut_ptr().cast(),
            size,
        )
    };
    if filled == size {
        // SAFETY: `proc_pidinfo` filled the whole struct.
        return Ok(unsafe { info.assume_init() }.pti_resident_size);
    }
    let error = std::io::Error::last_os_error();
    match error.raw_os_error() {
        Some(libc::ESRCH) => Ok(0),
        _ => Err(error),
    }
}

/// Total resident bytes of every process in the process group `pgid`, from `/proc`.
#[cfg(not(target_os = "macos"))]
pub fn group_resident_bytes(pgid: i32) -> std::io::Result<u64> {
    // SAFETY: `sysconf` has no preconditions.
    let page = unsafe { libc::sysconf(libc::_SC_PAGESIZE) };
    proc_group_bytes(
        std::path::Path::new("/proc"),
        pgid,
        u64::try_from(page).unwrap_or(4096),
    )
}

/// Sums the resident pages of every `<proc_dir>/<pid>/stat` whose process group is `pgid`.
/// Linux reads `/proc` this way. The function is public so that every host can test it. An
/// error when `proc_dir` cannot be listed. A process that ends during the read counts as zero.
pub fn proc_group_bytes(
    proc_dir: &std::path::Path,
    pgid: i32,
    page_size: u64,
) -> std::io::Result<u64> {
    let total = std::fs::read_dir(proc_dir)?
        .flatten()
        .filter_map(|entry| std::fs::read_to_string(entry.path().join("stat")).ok())
        .filter_map(|text| parse_stat(&text))
        .filter(|(group, _)| *group == pgid)
        .map(|(_, pages)| pages.saturating_mul(page_size))
        .sum();
    Ok(total)
}

/// The stderr line for a read that failed. The run goes on without the memory limit.
pub fn unreadable_notice(error: &std::io::Error) -> String {
    format!(
        "Cannot read the memory of the test run ({error}). The memory limit does not apply to it."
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
        (0..slots).for_each(|slot| pool.start(slot));
        pool
    }

    fn slot(active: bool, read: Option<u64>) -> Slot {
        Slot { active, read }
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
        pool.start(1);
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
        pool.start(0);
        pool.start(1);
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
    fn mu_25_group_resident_bytes_counts_every_process_of_the_group() {
        use std::os::unix::process::CommandExt;
        let mut child = std::process::Command::new("sh")
            .args(["-c", "sleep 30 & sleep 30; wait"])
            .process_group(0)
            .spawn()
            .unwrap();
        let pgid = i32::try_from(child.id()).unwrap();
        std::thread::sleep(std::time::Duration::from_millis(300));
        let pids = group_pids(pgid).unwrap();
        let total = group_resident_bytes(pgid).unwrap();
        // SAFETY: `pgid` names the group of the child spawned above.
        unsafe { libc::kill(-pgid, libc::SIGKILL) };
        let _ = child.wait();
        assert!(pids.len() >= 3, "sh and two sleeps, got {pids:?}");
        assert!(total >= 3 * 16 * 1024, "resident bytes: {total}");
        assert_eq!(group_resident_bytes(pgid).unwrap(), 0, "the group is gone");
        assert_eq!(group_resident_bytes(-1).unwrap(), 0);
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

    /// MU-25: a process that is gone has no resident memory, and that is not a failure.
    #[cfg(target_os = "macos")]
    #[test]
    fn mu_25_resident_bytes_of_a_gone_process_is_zero() {
        assert_eq!(resident_bytes(i32::MAX).unwrap(), 0);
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

    /// MU-25: a `/proc` that cannot be listed is an error, not zero bytes, and the notice names it.
    #[test]
    fn mu_25_an_unreadable_proc_is_an_error_and_the_notice_says_the_limit_is_off() {
        let dir = tempfile::tempdir().unwrap();
        let error = proc_group_bytes(&dir.path().join("none"), 5, 4096).unwrap_err();
        let notice = unreadable_notice(&error);
        assert!(
            notice.starts_with("Cannot read the memory of the test run ("),
            "{notice}"
        );
        assert!(
            notice.ends_with(" The memory limit does not apply to it."),
            "{notice}"
        );
        assert!(notice.contains(&error.to_string()), "{notice}");
    }
}
