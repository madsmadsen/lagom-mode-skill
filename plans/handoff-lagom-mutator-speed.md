# Handoff: three mutator changes that cut the time of /implement runs

For a session in `~/src/lagom-mode-skill`. The investigation in `~/src/review-process-analysis/reports/plan-run-investigation_2026-12-06/` gives the reasons, mostly `deep-MutantCost.md`. Fable reviewed this document two times (`fable-review-mutator-handoff.md` and `fable-review-mutator-handoff-v2.md` in the same folder). This version applies each finding of both reviews. The mutator code below is at commit `9357ba5`.

## Rules of the repository

Follow `AGENTS.md` of `~/src/lagom-mode-skill`. For these changes it means:

1. Each change is a difference from the original mutator. Each change needs a new MU requirement and an AC in `docs/prd/mutator.md`, an entry in `tools/mutator/parity/fixes.toml` with `approved = false`, and a test that fails on the behavior of the original. Every entry in `fixes.toml` today has `approved = true`. Do not approve an entry, and do not change the pin in `tools/mutator/parity/test_status.py`. Mads Madsen approves the PRD changes and the `fixes.toml` entries.
2. Do not change the text of an approved `fixes.toml` entry. The entries at `fixes.toml` lines 93 and 117 hold the old root baseline text. The new entry names the sentence that it replaces.
3. Write the PRD text, the `fixes.toml` entry, the test and the code of one change in one commit, as commit `4023e5a` (MU-36) did. The approval comes after the commit.
4. Name the MU id in each test and in each commit message.
5. Add each action and its reason to `tools/mutator/LOG.md`.
6. Use the `lagom-mode` skill for the code, and give each small unit to the `code-writer` agent with a complete brief.
7. Load on the host: run at most one cargo command at a time for the crate, run `mutator` with `--max-workers 2`, and run mutation and parity work on scratch copies under `/tmp`, not in the repository.
8. The highest requirement today is MU-37 (`docs/prd/mutator.md` line 141), and the highest acceptance criterion is AC-36 (line 254). The new ids are MU-38 to MU-40 and AC-37 on.

The working tree has one change that is not part of this handoff: `tools/crapper/parity/fixtures/rust/target/coverage/rust/lcov.info` is deleted. Leave it as it is.

## Why

`review.ts` in `~/.omp/agent/commands/review-tools/` calls `mutator` one time for each file, with one test command. In revoly-review-repository both mutator rules use `max_workers: 1`. The rr-server rule runs the whole `cargo test -p rr-server` suite. One warm run of that suite takes 204 to 222 s, and 208 s of that is test time (54 test binaries).

In one call of `mutator` on one file, these steps run one after the other:

1. The coverage data. `mutate_file` (`engine.rs`) receives the covered lines in `opts` (`engine.rs` line 33). The coverage command or the `--coverage-report` files are read before it.
2. The root baseline (MU-14): `apply_selected` (`engine.rs` lines 352 to 393) runs `measure_baseline` (call at lines 369 to 371) once in the project root, with no timeout (line 301). Its time sets the timeout of each mutant (MU-15, `timeout_for`, factor 10, line 375). The `Baselines` map (`engine.rs` line 21) keeps it only for the files of one call, and `review.ts` makes one call for each file.
3. The worker baseline (MU-27): `workers::run_mutants` (called at `engine.rs` line 376) makes the workers and calls `check_workers` (`workers.rs` line 724). Each worker runs the test command at the same time, through `CommandRunner::run_limited` (`runner.rs` line 63, used at `workers.rs` lines 570 and 575) with the timeout of step 2. A worker links the project files (`link_children`, `workers.rs` line 202) but not `target` (`SKIP_LINK`, lines 31 to 49), so cargo builds every crate in each worker. The run folder `target/mutation-workers/run-<pid>-<n>` (`new_run_dir`, line 148) is removed at the end of the call (`RunDir`, line 117).
4. The mutants: each worker writes the next mutant, runs the full test command, and restores the file.

`apply_selected` returns early when no site is selected (`engine.rs` lines 360 to 362), `run_mutants` does the same (`workers.rs` lines 781 to 783), and `worker_count` gives at least 1 (line 144). So when the root baseline runs, workers always run after it.

Measured numbers from `deep-MutantCost.md`:

- The 8 runs of `crates/rr-server/src/verdict_tools.rs` in plan 46 took 1,907 to 2,252 s each, 16,467 s together, for 24 mutants. The 8 runs of `crates/rr-store/src/verdicts.rs` took 14,035 s.
- A cold build of 160 crates in a fresh worktree took 48.9 s and 59.4 s. A rebuild of rr-server after a change took 35.3 to 48.2 s. Both come from instrumented crapper logs.
- In plan 45, the rr-server worker baseline failed with `memory limit of 8196 MiB`, and the log shows `Compiling` lines of dependencies just before. This is a correlation. It does not prove that the cold build caused the memory failure.

The savings below come from the time model of `deep-MutantCost.md`. They are not measured. Measure each change as the section "How to measure" says.

## Order

1. MU-38 first and alone: the smallest change, about 210 s for each rr-server call.
2. MU-39 second: the largest saving, about 900 s for each `verdict_tools.rs` run in the model.
3. MU-40 last, and only after the probe of its section passes. It has the smallest saving and the largest risk.

An option with no release comes before all three: option A of `deep-MutantCost.md`, a narrower `test_command` for one file in `plans/.review/config.json` of revoly-review-repository. In the model it saves about 1,200 s for each `verdict_tools.rs` run. Its risk is a false survivor when only another test binary kills a mutant.

## MU-38: no root baseline when one worker runs

Mads Madsen chose this form on 2026-12-06: the root baseline stays when more than one worker runs. It goes only when one worker runs. A command that hangs only when several workers run keeps its baseline failure (`timed out after <s> seconds` and the `--max-workers 1` hint of MU-27). Both rules of revoly-review-repository use `max_workers: 1`, so they get the full saving.

These are the rules:

1. The port computes the number of workers of MU-17 before the baseline. `worker_count` (`workers.rs` line 141) is already public.
2. When more than one worker runs, nothing changes: the root baseline of MU-14 runs, and the worker baselines of MU-27 run with the timeout of MU-15 and the second run of MU-21.
3. When one worker runs, the port does not run the test command in the project root. The baseline of MU-27 in that worker runs with no timeout and with the memory limit of MU-25. It gets no second run of MU-21.
4. In the case of rule 3, the timeout of MU-15 is the time of the worker baseline multiplied by `--timeout-factor`, with a minimum of 2 seconds.

Change these texts in `docs/prd/mutator.md`: MU-14, MU-15, MU-25 (the sentence "The baseline run in the project root has no memory limit"), MU-27, MU-37 rule 8, AC-3, non-goal 2 (line 36), and the last row of the risk table in section 9.

Other files of the change:

- `tools/mutator/src/cli.rs` line 77: the help text "The baseline run has no limit." is no longer true for one worker. A change of the help text needs the next two items.
- `tools/mutator/parity/coverage.toml` lines 27 and 36: the runs `flag-help-short` and `flag-help-long` list each fix that changes the help text. Add the new fix id to both `fix` lists and to their comments. The parity runner then prints `FAIL` for these two runs until the approval (`parity/README.md` lines 77 and 78). That is expected.
- `tools/mutator/README.md`: add a numbered entry for the fix next to the entry of line 112 ("The original runs the baseline test command in the project root only").

Effects to state in the PRD and the tests:

- With one worker, a failing suite prints `Baseline failed for <file> in worker 0:` and no longer `Baseline failed for <file>:`. The parity runner does not compare stderr (`tools/mutator/parity/README.md` line 67). `review.ts` matches only the start `Baseline failed for ` (`review.ts` line 2146).
- The `Baselines` cache of `engine.rs` stays, because rule 2 still uses it.
- With one worker, a suite that fails in the root and passes in the worker no longer gives exit 2.
- With one worker, a suite that hangs hangs mutator. The root baseline has the same risk today, because it has no timeout. A hang that needs several workers cannot occur with one worker.
- The tests at `engine.rs` lines 639, 650, 662 and 888 still pass. They assert `starts_with("Baseline failed for ")`, `contains("src/demo.py")` and `ends_with("\nboom")`, and the worker message meets each one. Rename them to MU-38. The new test counts the runs of the test command with one worker and fails on a root run.
- Read the tests of AC-4 (`tests/timeouts.rs`), AC-13 (`tests/mu21_second_run.rs`) and AC-17 (`tests/memory_limit.rs`) before the change. They set a timeout from the baseline time.

Saving: one full suite run for each call with one worker, about 210 s for an rr-server file, about 1,700 s over the 8 `verdict_tools.rs` runs of plan 46. The root build can be cold in a new worktree, so the saving can be larger.

Risk: with one worker the worker baseline holds the build of step 3, so the timeout grows, in the model from about 2,100 s to about 2,600 s for an rr-server file. Only a mutant that hangs feels it.

## MU-39: a fast test command before the full one

A new option `--fast-test-command <command>`. These are the rules:

1. The baselines. With one worker (MU-38 rule 3), the worker runs the full command first. When it passes, the worker runs the fast command. Both runs have no timeout and no second run of MU-21, and both have the memory limit of MU-25. With more than one worker (MU-38 rule 2), the root baseline runs the full command only. Each worker then runs the full command, and when the full command passed in every worker, each worker runs the fast command. These worker runs use the timeout of MU-15 and get the second run of MU-21. A failed baseline of either command gives exit 2. The message of MU-27 holds the command that failed. The run that checks whether the command passes alone uses the command that failed.
2. Each mutant run of either command uses the timeout of MU-15, which comes from the full baseline only (the root baseline, or MU-38 rule 4). MU-21 applies to each mutant run.
3. For each mutant the port runs the fast command first. An exit code that is not 0 of the fast command counts as killed. A timeout of the fast command after the second run of MU-21, and a memory kill of the fast command, count as killed, as MU-15 and MU-25 say. When the fast command passes, the port runs the full command, and its result decides.
4. The snapshot keys and the exit codes 0, 2 and 3 do not change.
5. An empty value, or a value that starts with `-`, gives exit 1 and `--fast-test-command requires a value` (`take`, `cli.rs` lines 345 to 349). The option has no effect with `--scan` and with `--coverage-only`.
6. `--fast-test-command` without `--test-command` uses the default test command of the language as the full command.

Rule 2 prevents a false kill: each mutant run of the fast command holds a rebuild of 35 to 48 s, so a timeout of 10 times a warm fast baseline of a few seconds kills every mutant. Rule 3 keeps the cost of a hanging mutant at today's level. The tradeoff: a fast command that runs longer than 10 times the full baseline gives a kill. The fast baseline shows that case before any mutant runs.

PRD texts to change: MU-2 (its list of exceptions, line 44), AC-10 (line 200), non-goal 1 (line 35), MU-36 rule 5, AC-34 case 7, and the help text in `cli.rs`.

Other files of the change:

- `tools/mutator/tests/parity_map.rs`: the test `mu_ac_1_coverage_toml_covers_every_flag_and_table_row` fails until `PORT_ONLY_FLAGS` (line 210) holds `("--fast-test-command", "<fix id>")`.
- `tools/mutator/parity/coverage.toml` lines 27 and 36, and `tools/mutator/README.md`, as for MU-38.

Saving: in the model of `deep-MutantCost.md`, about 900 s for each `verdict_tools.rs` run when the fast command kills most mutants, minus one fast baseline run for each call. A mutant that only the full command kills costs the fast run in addition.

`review.ts` needs a plan in `~/src/review-process-analysis` after the release. It must change:

- `RULE_KEYS` (`review.ts` line 2941) gets `fast_test_command`, with the optional check of line 2963 (`given(...) && !isCommand`).
- `lagomCommands` (lines 3003 to 3009) passes the flag and returns the field.
- The `commands` field of `rowKey` (line 3097) and the run entry fields (line 2793) hold it.
- `BROWSER_WORD` (line 2988, used at line 3001) also tests the fast command.
- `commands.tsv` and the item gate script get a column, and the tests that compare the two change (line 2740).
- `review.ts` checks that `mutator --help` lists the flag before it passes it, as `toolShares` does (lines 2450 to 2458). An old binary exits 1 on an unknown flag.
- The base-run key takes the flag from the argv by itself (line 2316).

## MU-40: a kept cargo build folder for each worker

Do not start MU-40 before this probe passes. A passing baseline gives no output: `measure_baseline` returns an empty text on a pass (`engine.rs` lines 302 and 303), and `check_workers` returns nothing (`workers.rs` lines 732 to 735). So the probe writes the cargo output to its own log files.

1. Make the scratch copy: `git clone ~/src/revoly-review-repository /tmp/rrr-probe`. It has no `target` folder.
2. Call 1: in `/tmp/rrr-probe`, run `mutator --mutate-all --max-workers 1 --lines <n>` on one file of `crates/rr-domain/src/`, with the test command `CARGO_TARGET_DIR=/tmp/mt-probe cargo test -p rr-domain >> /tmp/mt-probe-1.log 2>&1`. `<n>` is a line of that file with a mutation site.
3. Call 2: the same on one file of `crates/rr-store/src/`, with the test command `CARGO_TARGET_DIR=/tmp/mt-probe cargo test -p rr-store >> /tmp/mt-probe-2.log 2>&1`. rr-store depends on rr-domain (`crates/rr-store/Cargo.toml` line 10).
4. The probe passes when `/tmp/mt-probe-2.log` has a line `Compiling rr-domain` with a path that holds `worker-0`. If that line is missing, a mutant of call 1 can stay in the build of call 2, and the design is not safe as written.
5. Record `du -sh /tmp/mt-probe` after each call. If the folder grows by the size of the workspace build on each call, MU-40 needs a rule that deletes the older builds.

The reason for the probe: today the build output of a call is removed with its run folder, so each call starts clean. In a kept folder, the last mutant build of a call stays. In the next call, the earlier file is a link to the real file with an older time stamp (`link_children`, `workers.rs` line 202). Each call writes a new private copy of its own file (`workers.rs` line 417), so the crate of that file rebuilds, but a crate of an earlier call can look current to cargo. `review.ts` reuses results by head, argv and tool sha256 (`review.ts` lines 3092 to 3099), so a wrong result can be reused.

Another option, with no mutator change: `RUSTC_WRAPPER=sccache` in the test command of the rule. Not checked: whether sccache is installed, and what it caches for this workspace. Measure it before MU-40.

If the probe passes, these are the rules:

1. For a Rust file, each worker runs the test command with `CARGO_TARGET_DIR=<root>/target/mutation-target/worker-<i>`, where `<i>` is the number of the worker. The folder stays after the call. The language does not reach `run_mutants` today, so it needs a new argument. The variable is set where the child process starts (`spawn`, `runner.rs` lines 181 to 195).
2. When `CARGO_TARGET_DIR` is already set in the environment of mutator, the port leaves it alone. A script that reads `./target/debug/...` in the worker fails the baseline otherwise.
3. A call takes a lock file for each kept folder for the whole call. When the lock is held, the port does not set the variable for that worker, and the worker builds inside its run folder, as today. Without the lock, a wait on the cargo lock counts in the mutant timeout and can give a false kill, and one call can rebuild a test binary while another call runs it.
4. The port deletes a kept folder when `Cargo.lock` of the root changed since the folder was made.
5. The worker path keeps its run number. A stable worker path breaks `is_worker_home` (`runner.rs` line 371), which needs a `run-` parent, so Python workers lose `PYTHONPATH`.
6. An AC proves that a later call never runs a binary that holds a mutant of an earlier call.

Facts for the rules:

- The coverage command runs in the root, not in a worker, so `cargo llvm-cov` is not affected.
- Different roots do not share a folder: the item gate worktree, the main checkout and each base worktree of `review.ts` have their own `<root>/target/mutation-target`. A base worktree below `$TMPDIR/omp-review/<slug>/` keeps its folders until `step-finish` removes the worktree.
- The main `target/` of revoly-review-repository is 29 GB (`deep-MutantCost.md`). Each kept worker folder holds its own debug build.

Saving: only the build of the dependencies. The crate of the file and the crates that depend on it rebuild in each call anyway. For a file in rr-server this is the cold build (48.9 to 59.4 s) minus the rebuild (35.3 to 48.2 s), less than 25 s for each call. Not measured. The first call, and each call after a change of `Cargo.lock`, still builds cold, so the memory peak of the cold build stays.

## Not needed

- A change that skips the coverage command when no site is on a changed line. Plan 55 of `~/src/review-process-analysis` gives such a file the coverage report of crapper (a coverage group of one), so mutator only reads the report.
- A cache of the root baseline across calls. MU-38 removes the root baseline where it costs the most.

## After the release

1. Install the new binary from a clean tree at the release commit: `cargo install --locked --path ~/src/lagom-mode-skill/tools/mutator`. MU-NFR-3 uses `--locked`. `~/.cargo/.crates.toml` names the earlier source `/private/tmp/lagom/tools/mutator`, and that folder no longer exists.
2. `review.ts` stores the sha256 of the tool program in its reuse keys (`review.ts` lines 2317 and 3098), so the first lagom run after the install reuses no earlier mutator result.
3. Install only when no item gate, no lagom run, no step-check and no mutator runs: `pgrep -f 'item-gate-'`, `pgrep -f 'review.ts lagom'`, `pgrep -f 'review.ts step-check'` and `pgrep -x mutator` must each exit with status 1. Stop the omp session of an open `/implement` run first, and resume it after the install.

## How to measure

Before and after each change, in a scratch copy of revoly-review-repository under `/tmp`:

1. Make the copy: `git clone ~/src/revoly-review-repository /tmp/rrr-measure`, then `git -C /tmp/rrr-measure checkout c0dec277c41155fb6c0994810deeaebaccc36e68`. That is the `head` of the step-check `plans/.review/46-finalization-status-and-met-checks/outputs/036-lagom-W2.json`, which ran mutator on `verdict_tools.rs` with 3 mutants.
2. Delete `.metrics/mutate/` before each run, or pass `--mutate-all`. A snapshot makes the next run differential (MU-19), so it can run 0 mutants.
3. Run the argv of that step-check:
   `mutator --coverage-command 'mkdir -p coverage && HTTP_PROXY=http://127.0.0.1:1 ALL_PROXY=http://127.0.0.1:1 cargo llvm-cov --lcov --output-path coverage/lcov.info -p rr-server' --test-command '<test command>' --max-workers 1 --max-memory-mb 16384 --lines 30,61,62,63,64,65,66 crates/rr-server/src/verdict_tools.rs`
   with `<test command>` = `date +%s >> /tmp/mt-times.log; HTTP_PROXY=http://127.0.0.1:1 ALL_PROXY=http://127.0.0.1:1 cargo test -p rr-server`. mutator prints no times, so the gaps between the lines of `/tmp/mt-times.log` give the time of each run.
4. For MU-39, add `--fast-test-command 'HTTP_PROXY=http://127.0.0.1:1 ALL_PROXY=http://127.0.0.1:1 cargo test -p rr-server --lib --test verdict_submit --test mcp'` (option A of `deep-MutantCost.md`).
5. Record the wall time, the times of `/tmp/mt-times.log`, the number of mutants and the result of each mutant. The result of each mutant must be the same before and after.
6. For MU-40, run two calls and record the second.

Each run takes about 2,000 s. The baseline before the changes is 1,907 to 2,252 s for 3 mutants.
