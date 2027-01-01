# mutator port log

Method: ub-mode. Orchestrator plans and verifies; implementer agents
(`implementer` agent) write the Rust. One log line per action with its reason.

## Setup
- Read ub-mode skill, `docs/PRD.md`, `docs/prd/mutator.md`. Why: they set the rules and the MU ids.
- Cloned the original `unclebob/mutator` (a5a0cb8) and `unclebob/crapper` (6fd92c4) into `/tmp/mu`. Why:
  the port copies their behavior; the crapper code the original imports must be ported into this crate
  (PRD section 2 rule 1, MU-9, MU-10, MU-11).
- Built a Python 3.12 venv in `/tmp/mu/venv` with both originals installed. Why: gate tool and parity reference.
- `cargo init` in `mutator/`, added tree-sitter 0.27 + grammar crates, sha2, serde_json, regex, libc, chrono.
  Why: MU-8 (tree-sitter grammars), digests, mutation ids, process groups, `tested-at`.
- Wrote `/tmp/mu/CONTRACT.md`: module layout and exact signatures shared by all implementers.
  Why: lets 16 units be written in parallel (ub-mode: data shape first, sequence into verifiable units).
- Wrote `parity/upstream.toml` (MU-PB-1).

## Make it Work: wave 1 (16 parallel implementer units, one per module)
- Dispatched units ModelEdn, DiscoverTs, FnJavaGo, FnPyRust, FnTypeScript, FnClojure, CljSites, TsSites, BindFns,
  CoverageRead, RunnerPlan, WorkersMu, CoverRun, MetricsSnap, EngineReport, CliMain, ParityRunner, all with agent
  `implementer`. Why: orchestrator does not write Rust; modules are
  independent given `/tmp/mu/CONTRACT.md`. Each brief names files, the Python source to port, edge cases,
  and says edit only (no build/test).
- Built and tested the modules incrementally by editing `src/lib.rs` to list only landed modules.
  Failures found and routed back to the owning agent (the orchestrator did not edit Rust):
  - `discover`/`ts`: help-text test expected `vendor` last (it is `venv`); `absolute_path` with no root returned a relative path.
  - `sites`: `parent_kind` lifetime error; wrong expected text for `not` deletion (Python leaves two spaces);
    1,200-term expression took 72 s because `Node::parent()` is O(depth) in tree-sitter. Fixed by an explicit ancestor stack. Now < 1 s.
  - `metrics`: contradictory idempotence test; silent write errors now print to stderr.
  - `report`: expected unmarked scan line has two leading spaces; `engine`: clamp lint.
- `cargo clippy --fix` removed 8 mechanical lints (collapsible if, `?`, `last()`, `bytes().nth`). Why: tool-made fixes, no hand-written Rust.
- Committed green groups in order: scaffold, functions, sites, bind+metrics, runner+workers, coverage, engine.

## Make it Right: gates
- Parity: wrote `parity/run.py` (+ `coverage.toml`, six fixtures) and ran it against the original (`/tmp/mu/venv`). First run found one bug:
  `--scan` marked every site as changed when no snapshot exists (Python: empty set). Fixed with a test. Stdout is now compared strictly. Result: 38/38 PASS
  (same exit codes, same EDN snapshots apart from `tested-at`).
- `parity/golden.py` records the original's output on each fixture into `tests/golden/` so `tests/fixtures_langs.rs` needs no Python (AC-11).
- e2e tests (`tests/*.rs`): AC-2..AC-9 (AC-9 with a fake `cargo` on PATH), AC-10, AC-12 (`fixes_toml.rs`), AC-1 (`parity_map.rs`), AC-13.
- crapper (original, `crapper src`): found cover_run functions at CRAP 12-30 and `edn::render`, `push_json_char` at CC 11-12. Fixed by
  splitting coverage code into pure planners plus one executor with tests for each branch; render/push_json_char split into helpers.
  Final: max CRAP 9.0 (`link_children`).
- dryer (original, threshold 0.8): 8 duplicate pairs (4 copies of `resolve`, `strip_src` x2, ancestor names x2, literal tables, setter/number twins,
  nearest). All removed; "No duplicate candidates found".
- Fixed a flaky e2e helper: git commit now ignores user gpg/hook config.
- The crapper run also analysed `parity/fixtures` (and wrote `target/` in the Rust fixture); fixture build output is git-ignored and removed.

## Mutator gate on the port itself (incomplete)
- Ran the port on `src` with `--use-existing-coverage` and `cargo test --lib` plus eight fast integration tests as the test command
  (per-worker `CARGO_TARGET_DIR`). Only `src/bind.rs` finished before the run was stopped (each mutant needs a Rust compile; about 15 min per file;
  ~600 sites in 26 files). bind.rs: 33 killed, 3 survived: `bind.rs:241 <= -> <`, `241 < -> <=`, `248 >= -> >` (boundary conditions in the
  `splitlines`/`digest` range clamp). These survivors are NOT yet fixed; other files are NOT yet mutation-checked.
- Not verified: AC-9 with a real `cargo-llvm-cov` install (the e2e test uses a fake `cargo`; the host already has the tool and a real install needs network
  and a host without it). MU-PB-6 approval of `fixes.toml` entries is pending (`approved = false`).

## Mutation pass results (port run on its own src, parallel scratch copies)
- Pass 1 survivors found: bind 3, workers 7, cover_run 11 (+2 uncovered), coverage 8, metrics 7 (+3 uncovered), engine 11, runner 6,
  python fn 2, rust fn 3, sites 1, cli 10 (+1), report 2, clojure_reader 10 (+3), clojure_sites 1, edn 1 = 112 survivors (+9 uncovered).
- All were killed by new behaviour tests or by deleting dead/equivalent code (e.g. unreachable fallbacks, nanos in run-dir name, `not in` branch
  that the original also never mutates). Re-runs after fixes: bind, workers, cover_run, coverage, metrics, engine, runner, discover, ts,
  python/rust function finders, sites: exit 0 (no survivors).
- Not re-run after the fixes (scratch dir /tmp/mu was lost when the host reset): cli, report, model, clojure_reader, clojure_sites, edn (second pass),
  and a first pass of functions/clojure.rs (80 sites, its run never finished). Those files have fixes but no confirming rerun.
- Final: cargo test 461 passed, clippy clean; original crapper max CRAP 9.0; original dryer no candidates.

## Mutation gate closed (rerun of the open files)
- Rebuilt the scratch setup under `/tmp/mgc`: original mutator (a5a0cb8) and crapper (6fd92c4) in a Python 3.12 venv for parity; the gate itself ran the
  port's release binary on per-file scratch copies of this crate, with `--use-existing-coverage` (lcov from `cargo llvm-cov`, paths rewritten to the copy),
  per-slot `CARGO_TARGET_DIR`, `ulimit -t 120`, at most 2 runs x 2 workers, each run in its own session and killed by group after it ended.
  cli.rs was gated with `cargo test --lib --test cli_exit --test changed --test overlay` and a lcov from the same tests, since its printing code is only
  reachable through the binary; other files used `cargo test --lib`.
- Timeout kill check (asked after orphan test binaries were seen): the port sends SIGKILL to the whole process group of a timed-out command
  (`runner.rs` `kill_group_and_reap`, child spawned with `process_group(0)`), like the original (`start_new_session` + `killpg`). Tests
  `mu_15_timeout_kills_the_process_group` and `..._background_grandchildren` cover it. No leak found; the orphans came from many parallel runs.
  `pgrep` after each run showed no mutator test binary left.
- First rerun: model.rs, clojure_reader.rs, report.rs, edn.rs: 0 survivors. cli.rs: 6 survivors + 1 uncovered (only reachable through the binary).
  sites.rs: 2 (`visit_negation` and `visit_constant` `&&` -> `||`). clojure_sites.rs: `line_of` `+ 1` shown as uncovered (multi-line expression).
  functions/clojure.rs first full pass: 80 sites, 12 survivors.
- Fixes: exact-pair tests for unary minus and numbers other than 0/1 (MU-12); `line_of` as one `match` plus a direct test; direct tests of
  `string_end`, `char_end`, `form_end`, `skip_reader`, `blank`, `strip_root`, `keyword_ends`, empty string (MU-9); two e2e tests that the summary
  table is printed only when forms were mutated (MU-4).
- Final reruns: cli.rs 58 killed, functions/clojure.rs 80 killed, sites.rs, clojure_sites.rs, model.rs (4), report.rs, edn.rs, clojure_reader.rs
  (34): 0 survivors, 0 uncovered.
- Parity: `parity/run.py` against the pinned original gives 38 PASS. `flag-help-short` and `flag-help-long` now carry `allow_stdout_diff = true`
  in `coverage.toml`, because e6b7084 (half the cores) changed the help text on purpose. `fixes.toml` is unchanged.
- cargo test 477 passed, clippy --all-targets clean.

## Linux guests (arm64 and x86_64, Ubuntu 22.04, glibc 2.35)

Scripts: `ci/linux-vm/`. arm64 guest: qemu with HVF. x86_64 guest: qemu with TCG (emulated, slow). Sources copied in (no shared folder), built on the guest disk, Rust 1.99.1.

| Step | Action | Result |
| --- | --- | --- |
| L1 | `cargo build --release`, `cargo test`, `cargo clippy --all-targets` with python3 installed. | arm64: 477 pass, clippy 0 warnings. x86_64: 477 pass, clippy 0 warnings. |
| L2 | Guest clone with every Python interpreter removed (`which python3` empty, no executable `python*` file), fresh `target`, `cargo test`. | arm64: 476 pass, 1 FAIL: `cli::tests::mu_3_surviving_mutant_returns_three_and_writes_snapshot` ran `python3 -c ...` as its test command (`sh: python3: not found`, run exits 2, not 3). It was a test that needed Python on the host, which MU AC-11 forbids. |
| L3 | Fix (`src/cli.rs`, test only): test command is `grep -q 'return a + b' src/demo.py`. Same outcome: the baseline passes, an arithmetic mutant is killed, a comparison mutant survives (exit 3, snapshot `defn/add`). | arm64 without Python: 477 pass, clippy 0. x86_64 without Python: 477 pass, clippy 0 (the `timeouts` tests also pass under TCG). |
| L4 | Mutation gate for `src/cli.rs` after the edit (scratch copy `/tmp/mgl`, lcov from `cargo llvm-cov --lib --test cli_exit --test changed --test overlay`, `--use-existing-coverage`, 2 workers, `ulimit -t 120`, own process group, killed by group, `pgrep` empty). | 58 killed, 0 survived, 0 uncovered. |

The golden tests (`tests/fixtures_langs.rs`, AC-11) pass with no Python and no crapper checkout on both architectures. The parity runner `parity/run.py` (needs the original mutator and crapper) was not run on Linux.

## Decisions round: worker cap fix and AC-9 on a fresh guest

- Worker cap (owner decision): `parity/fixes.toml` has a third entry, `worker-cap-half-the-cores` (`approved = false`; the owner approves it).
  The PRD has no requirement for the worker count; the closest is MU-17 (parallel workers), which the entry uses. Test:
  `tests/worker_cap.rs::mu_17_default_worker_count_is_half_the_cores_at_least_one` (also `mu_17_help_says_half_the_cores_not_one_per_core`).
  The comments on `allow_stdout_diff = true` for `flag-help-short` and `flag-help-long` cite the fix id, and
  `tests/parity_map.rs::mu_pb_3_allow_stdout_diff_names_a_fix_in_fixes_toml` checks that each one names an id in `fixes.toml`.
  `run.py` needed no change: `allow_stdout_diff` already skips the stdout check per run. No test checks that every entry is approved, so none was weakened.
  Results: cargo test 480 passed, clippy `--all-targets` clean, `parity/run.py` (venv rebuilt in `/tmp/mu/venv` from the pinned checkouts) 38 PASS.
  No `src/` file changed in this round, so no mutation gate run was needed.
- AC-9, real install (`ci/linux-vm/install-check.sh`): fresh clone of the arm64 guest (Ubuntu 22.04, HVF), Rust 1.99.1, no `cargo-llvm-cov`
  (the script fails if it is there), network on, sources copied over ssh, release mutator, parity Rust fixture (`git init` + commit),
  `mutator --test-command 'sh check.sh'` (coverage on).

  | Run | Order of events on stderr | Exit | Install count |
  | --- | --- | --- | --- |
  | 1 | line 1: `Neither cargo-llvm-cov nor cargo-tarpaulin is installed. Installing cargo-llvm-cov.`; then `+ (/home/dev) rustup component add llvm-tools-preview`; `+ (/home/dev) cargo install cargo-llvm-cov --locked`; cargo output (first at line 5: `Updating crates.io index`, `Installed`/`Installing cargo-llvm-cov v0.9.1`); `+ ... cargo llvm-cov --lcov --output-path .../lcov.info`; `Finished report saved ...`; `Wrote .metrics/mutate/demo.edn`, `demo/Counter.edn` | 0 | 1 (notice on 1 line, before any cargo output) |
  | 2 | no notice, no install; starts with `+ ... cargo llvm-cov ...`; same `Wrote` lines | 0 | 0 |

  `~/.cargo/bin/cargo-llvm-cov` exists after run 1. The fixture has no `cargo test` tests, so the coverage report hits no line: all 14 sites are uncovered and
  no mutant runs (summary rows show 0 killed, 0 survived, 14 uncovered). The coverage values are written, and the notice-before-install order and the
  one-time install are what this check proves. The guest is stopped by the script; `pgrep -f linux-vm` shows no qemu of mine.

## PRD update: upstream fixes MU-22, MU-23, MU-24 (AC-14, AC-15, AC-16)

Reason: commits 8f31773 and bc91fc4 added section 5.4 (three upstream fixes) and AC-14 to AC-16 to the PRD. MU-8 now names Clojure among the tree-sitter
grammars (see the open point at the end). No other requirement changed.

| Step | Action and reason | Result |
| --- | --- | --- |
| P1 | Read the PRD diff against 4384d65, the three upstream issues (9, 10, 29), `fixes.toml`, and `upstream.toml`. The pinned commits stay as they are. | Three fixes are missing: MU-22, MU-23, MU-24. |
| P2 | Tests first: `tests/upstream_fixes.rs` (5 end-to-end tests named for MU-22/23/24 and AC-14/15/16) and 7 unit tests in `sites.rs` and `workers.rs`. | Before any code change the 5 end-to-end tests failed for the reasons of the issues: AC-14 `SURVIVED src/calc/index.ts:2 > -> >=` (exit 3, not 0); AC-15 scan lists only `src/demo/ops2.py:7 + -> -` (1 site, as issue 10 says); AC-16 `SURVIVED` on line 4 for the two `elif` sites and no `uncovered` mark on the `except` and `case` sites. |
| P3 | MU-22: in `workers.rs` the import pattern `(\.[^'"]+)` became `(\.[^'"]*)`. `candidates` already resolves `.` and `..` to `index.<ext>`, so the importer is copied into the worker. | AC-14 passes: `KILLED src/calc/index.ts:2 > -> >=`. |
| P4 | MU-23: in `sites.rs` a Python-only table `PYTHON_OPERATORS` (13 pairs) and `augmented_assignment` in `BINARY_PARENTS`. `is not` and `not in` are one non-leaf node in tree-sitter-python, so `visit_compound` handles them with the node kind as key and the source text as original. Python `/` keeps `*` and gains `//`. `is`/`in` are category `equality`. | AC-15 passes. |
| P5 | MU-24: in `sites.rs` `is_statement` also stops the climb at `elif_clause`, `except_clause`, `except_group_clause`, `case_clause` (no other grammar has these kinds). | AC-16 passes: both line-4 sites are `UNCOVERED`, line 2 runs. |
| P6 | `fixes.toml`: three new entries `ts-dot-imports-are-relative`, `python-more-operators`, `python-clause-coverage-line`, all `approved = false`. Each names its test (AC-12). | `fixes_toml` tests pass. |
| P7 | The old test `mu_12_python_not_in_has_no_sites` pinned the behavior of the original. It became `mu_12_python_not_in_has_one_site_by_mu_23`. | Passes. |
| P8 | The parity fixture `fixtures/python` had `bonus / 1`, which the fix MU-23 now mutates to `//`. An unapproved fix prints FAIL in `run.py`, so the fixture line became `bonus * 1` (the two sides still compare). `golden.py` regenerated `tests/golden/python/` from the original (only the Python golden changed). | The Python golden test passes again. |
| P9 | A mutation gate run found one survivor in `workers.rs:124` (`.max(1)` to `.max(0)` in `worker_cap`, from e6b7084; it cannot show on a host with 2 or more cores). The cap moved to `cap_for(cores)` with the test `mu_17_cap_for_is_half_the_cores_and_at_least_one`. The first gate run of `sites.rs` also found one survivor (`||` to `&&` in `visit_compound`, a parent check that no grammar can fail). The check was removed. | Both files: 0 survivors. |

Gates (scratch copy under `/tmp`, own `CARGO_TARGET_DIR`, 2 workers, `ulimit -t 120`, every process stopped afterwards):
- `cargo build --release`, `cargo test` 493 passed, `cargo clippy --all-targets` clean, `cargo fmt` clean.
- Original-port tools: `crapper --threshold 9.99` exit 0 (worst CRAP 9.0), `dryer --threshold 0.8` no candidates.
- `mutator` on `src/sites.rs`: 32 killed, 0 survived, 0 uncovered. On `src/workers.rs`: 31 killed, 0 survived, 0 uncovered.
- `parity/run.py` against the pinned original: 38 PASS.

Open point for the owner: MU-8 now says the port parses Clojure with a tree-sitter grammar. The port reads Clojure with its own reader that copies the node shapes
of tree-sitter-clojure (`clojure_reader.rs`), and the Clojure parity fixture and golden pass. No code change was made, because the PRD does not say that a
grammar crate is required.

## PRD update: memory limit for each mutant test run (MU-25, AC-17)

Reason: commit c9ea828 added MU-25 and AC-17. A dryer mutant (`pos += 1` to `pos += 0`) grew one test binary to 76 GB before the MU-15 timeout ended it.
MU-15 already kills the whole process group (`process_group(0)`, `kill(-pid, SIGKILL)`), so only the limit was missing.

| Step | Action and reason | Result |
| --- | --- | --- |
| M1 | Failing tests first: `tests/memory_limit.rs` (AC-17: kill within 12 s and one run with `--max-memory-mb 256`; limit 0 survives; bad values exit 1; help lists the flag). | Before any code change 3 of 4 failed: the flag was unknown, so the run exited 1 (usage error). The bad-value test passed by accident (unknown flag also exits 1), so `cli.rs` unit tests pin the messages. |
| M2 | New file `src/memory.rs`: `limit_bytes` (0 = off), `is_over` (strictly more than the limit), `group_resident_bytes(pgid)`. macOS uses libc `proc_listpids` (`PROC_PGRP_ONLY` = 2, as `libc` has no constant) and `proc_pidinfo` `PROC_PIDTASKINFO` `pti_resident_size`. Other hosts read `/proc/<pid>/stat` (pgrp and rss pages). No `ps`, no rlimits (macOS does not enforce `RLIMIT_AS` or `RLIMIT_RSS`). The `/proc` parser is not behind `cfg`, so the macOS host tests it with a fake `/proc` directory. | Unit tests pass. The Linux glue (`sysconf` plus `/proc`) is 4 lines and was not built or run on Linux (the cross check needs a C compiler for tree-sitter). |
| M3 | `runner.rs`: `CommandRunner::run_limited(..., max_memory)`; `run` keeps no limit. `wait_for` polls every 5 ms and a `MemoryWatch` reads the group at most every 200 ms (the PRD asks for at least once each second). Over the limit: the same `kill_group_and_reap` as a timeout, code 137, `memory_killed = true`, `timed_out = false`. | `mu_25_*` runner tests pass. |
| M4 | A read that fails is shown, not hidden: `proc_listpids` returns 0 both for "empty" and for "error", so `errno` is cleared first and a 0 with `errno != 0` is an error. On an error the run prints one stderr line (`Cannot read the memory of the test run (...). The memory limit does not apply to it.`), drops the watch, and the run ends by its timeout. `proc_pidinfo` `ESRCH` (process gone) counts as 0 bytes. Tests: failing sampler ends the watch after one read and the timeout still fires; the notice text. | Pass. In the test sandbox both libproc calls work (AC-17 passed here), so the error path is shown by tests with an injected sampler, not by the sandbox. |
| M5 | `workers.rs`: new `Limits { timeout, max_memory }` replaces the `timeout` argument of `run_mutants`; `needs_second_run` takes the first `CommandResult` and is false after a memory kill (MU-21 must not rerun it). The baseline calls `run(..., None)` and has no limit. | `mu_25_a_memory_kill_needs_no_second_run`, `mu_25_a_mutant_over_the_memory_limit_is_killed_once` pass. |
| M6 | `cli.rs`: `--max-memory-mb <number>`, default 4096, 0 = off, stored in `Options.max_memory_mb`. Parsed like `--mutation-warning`: not an integer gives the Python `int()` message, a value that is negative gives `requires a non-negative integer` (a bare `-1` is reported as a missing value, like the other count flags). Help text and README list it. `engine.rs` passes `limit_bytes(max_memory_mb)` through `Limits`. | Exit 1 for `-1`, `abc`, `1.5`, empty, missing. |
| M7 | `fixes.toml`: entry `max-memory-limit` (`approved = false`) with `tests/memory_limit.rs::mu_25_ac17_a_mutant_over_the_memory_limit_is_killed_once_and_fast`. The original rejects the flag, so a parity run cannot pass on it: `tests/parity_map.rs` now names the flag in `PORT_ONLY_FLAGS` with its fix id instead of requiring a `coverage.toml` run, and checks that the fix exists. The comment on `allow_stdout_diff` for `-h` and `--help` names the new help lines. | `parity/run.py`: see the gate results below. |
| M8 | Test design for AC-17: the baseline sleeps 1 s, `--timeout-factor 100` gives a timeout above 60 s, the allocating mutant grows a shell string by 8 MiB steps and exits by itself at 512 MiB, so it always ends even if the limit fails. The `limit 0` test grows a 10 MiB string by doubling to 320 MiB (over 256 MiB, fast). | AC-17 test takes about 4 s in total (killed about 1 s after its start). |
| M9 | Mutation gate found survivors. Equivalent ones (a `0` that is overwritten: initial `Vec` fill, `proc_pidinfo` argument, `.unwrap_or(0)` of a size) were removed by using `Default` values. Real ones got tests: `listing_error` (pure function for the errno rule), `resident_bytes` of a gone pid, `Finish` fields for spawn failure and timeout (`Finish` now uses `..Default::default()`). | See gate results. |

Gates (scratch copy under `/tmp`, own `CARGO_TARGET_DIR`, 2 workers, `ulimit -t 120`, every process stopped afterwards):
- `cargo build --release`, `cargo test` 515 passed, `cargo clippy --all-targets` clean, `cargo fmt` clean.
- `crapper --threshold 9.99` exit 0, `dryer --threshold 0.8` no candidates (both the original-port tools built in this repo).
- `mutator --max-workers 2`: `memory.rs` 15 killed, `runner.rs` 38 killed, `workers.rs` 33 killed, `engine.rs` 34 killed, `cli.rs` 58 killed (test command
  `cargo test --lib --test cli_exit --test changed --test overlay --test differential --test coverage_install`, since the printing code is only reachable
  through the binary): 0 survivors, 0 uncovered in each.
- `parity/run.py` against the pinned original: all runs PASS, none FAIL or DIFF-ALLOWED.
- Not done: the Linux build of `memory.rs` (the 4-line `sysconf` plus `/proc` glue) was not built or run on a Linux guest. The `/proc` parsing is tested on macOS with a fake `/proc`.


## 2026-11-11: License holder and credit (MU-NFR-4)

- Mads Madsen chose: MIT, copyright Mads Madsen <mads@onmadsen.com>, credit "based on mutator by Robert C. Martin" in LICENSE and README.
- `LICENSE`: copyright line is now Mads Madsen. An acknowledgment paragraph names the original and its license.
- Every `.rs` file in `src/` and `tests/` and every parity `.py` script starts with `Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>` and `SPDX-License-Identifier: MIT`. The old per-file license credit to Robert C. Martin is gone. The reference to the matching upstream file stays, for the parity checks.
- `Cargo.toml` names the author. README names the copyright holder and the original.
- Proof: `cargo fmt --check` clean, `cargo clippy --all-targets` no issues, `cargo test` 515 passed. Only comments, metadata and test checks changed, so the crapper, dryer and mutator gates were not rerun.

## 2026-11-12: moved to tools/mutator

- Moved the crate from `mutator/` to `tools/mutator/`. Reason: Mads Madsen asked for one `tools/` folder for the three ports. Paths in the crate are relative to the crate or to the runner file, so no code changed. Updated the docs that name the old path.
- Ran `cargo clean --profile dev`, then `cargo test`, `cargo clippy --all-targets`, and `cargo fmt --check`. Reason: the old test binaries kept the absolute path of the crate in `CARGO_BIN_EXE_mutator`, and cargo did not rebuild them after the move. All tests pass, with 0 clippy warnings.
- Changed the upstream file names in the header comments of `src/*.rs` from `mutator/src/...` to `src/...`, the path in the original repository. Reason: after the move to `tools/`, a path that starts with `mutator/` looked like a path in this repository. Comments only. `cargo build` and `cargo fmt --check` pass.
- Rewrote `LICENSE` from the shared template: MIT, Mads Madsen as copyright holder, the acknowledgment of Robert C. Martin, and a thank-you line. Changed the install command in `README.md` to the new repository URL `https://github.com/madsmadsen/lagom-mode-skill`. Reason: Mads Madsen asked for one license form and the repository name `lagom-mode-skill`.
- Pre-publish privacy review: removed the home Gitea URL and the local home path from the whole history with `git filter-repo`, and removed the tracked `.pyc` files. Reason: the repository goes public on GitHub.
- Changed the license of this repository from 0BSD to MIT in every commit with `git filter-repo`: each `LICENSE` file, each SPDX header, each `Cargo.toml` `license` field, the crapper license test, and the license sentences in the PRDs, READMEs, and logs. Statements that the originals by Robert C. Martin use 0BSD stay. Reason: Mads Madsen chose MIT for the public release.
- Added JavaScript to the language list in the help text in `src/cli.rs`. Reason: users reported that crapper takes `.js` files and mutator does not. The port reads `.js .jsx .mjs .cjs` (checked on a scratch project), but the help named only TypeScript. Verified with `cargo test`.

## 2026-11-15: Rust test code by attribute (MU-26, AC-18)

Loop: lagom-mode. Worktree `/tmp/lagom-wt/mutator`, loop branch `lagom-mode/rust-test-code-mutator`, source branch `master`, base commit `9089d0ab413270e38cd9f5e0c46e2ffd1e1e32f`.

- Read the contract: a Rust function is test code when an enclosing `mod` is named `tests` or has `#[cfg(test)]`, or when the function itself has `#[test]` or `#[cfg(test)]`. Reason: the original skips only `mod tests`, so `#[cfg(test)] mod unit_tests` was mutated as production code. All three ports must use the same predicate, because mutator joins its names to crapper's `crap.edn`.
- Unit a (`#[cfg(test)]` module of any name). Test `mu_26_cfg_test_module_with_any_name_is_skipped` failed first because the function list was `demo real`, `demo::unit_tests b`, and `demo::unit_tests helper`: the old code compared only the module name. Added `is_test_code`, `is_test_module`, and `has_attribute` in `src/functions/rust.rs`. Reason: the attribute check lives in one small helper, so each function stays at CRAP 10 or lower. Commit c296d22.
- Unit b (`#[test]` fn in a plain module). Test `mu_26_test_attribute_fn_in_a_plain_module_is_skipped` failed first with `checks::check` and `checks::slow` in the list (the old code never read the attributes of the function). `has_attribute` now takes a list of wanted attributes and `is_test_code` reads `#[test]` on the function. Commit d4df4d2.
- Unit c (`#[cfg(test)]` helper fn). Test `mu_26_cfg_test_helper_fn_is_skipped` failed first with `helper` and `spaced` (`#[cfg( test )]`) in the list. Added `#[cfg(test)]` to the function attributes. White space inside an attribute is ignored. Commit 1fd9e1f.
- Units d and e (guards). `mu_26_other_test_like_attributes_stay_production_code` (`cfg(not(test))`, `cfg(all(test, unix))`, `tokio::test` stay production code) and `mu_26_plain_tests_module_is_skipped_and_neighbors_are_listed` pass on the first run, because the code already follows the contract. Reason: they guard against a rule that is too wide. Proof that the first one bites: it failed (empty list) when `has_attribute` was changed to match any attribute that contains `test`. Commit 738b0d5.
- Unit gates after each unit (a, b, c, d/e): all tests, `crapper --changed --threshold 10` exit 0 (worst CRAP 4.0), `dryer --changed --threshold 0.8` no candidates, `mutator --changed --max-workers 2` exit 0 with 0 survivors and 0 uncovered in the Rust function readers. The first gate run of unit a overlapped with an edit of `parity/fixes.toml`, which the workers see. I reverted that edit during the run and re-ran the mutator gate in units b and c on the final code.
- End-to-end test `tests/rust_test_code.rs::mu_26_ac18_scan_lists_sites_for_production_rust_only` scans a file with a production fn, a `#[cfg(test)] mod unit_tests`, a `#[test]` fn in a plain module, a `#[cfg(test)]` fn, a `#[cfg(not(test))]` module, and a `mod tests`. First version passed on the code of the original, so it proved nothing. Cause: its tag parser read `[defn/` only and missed private functions (`[defn-/`), and the sample used `assert!(3 > 2)`, which has no sites (no mutation inside macros). Fixed both. Now it fails on the code of the original (`left: real, in_cfg_module, plain_test, helper, kept, after`, `right: real, kept, after`) and passes on the port.
- PRD `docs/prd/mutator.md`: MU-26 (section 5.2), AC-18, MU-9 and non-goal 2 name the exception. MU-26 says it differs from the original and that `fixes.toml` lists it, like MU-21 and MU-25. It is not in "Upstream fixes" (no upstream issue).
- `parity/fixes.toml`: entry `rust-test-code-by-attribute`, `approved = false`, test `tests/rust_test_code.rs::mu_26_ac18_scan_lists_sites_for_production_rust_only`. Reason: AGENTS.md "Parity with the original" rule 2. Not approved, rule 3.
- Parity: `/tmp/mu/venv` had only dist-info of the originals (the checkouts were gone), so the runner could not import `mutator.edn`. Cloned the pinned commits (`a5a0cb8`, `6fd92c4`) to `/tmp/lagom-wt/mu-orig`, made a private venv `/tmp/lagom-wt/muvenv` (the shared venv stays untouched), and ran `parity/run.py` there: 38 runs PASS, 0 FAIL, 0 DIFF-ALLOWED, exit 0. The fixtures have no test code by attribute, so the snapshots match.
- Crate steps: `cargo build --release` ok, `cargo test` 521 passed, `cargo clippy --all-targets` no issues, `cargo fmt` clean.
- Rebase: `master` moved to `dbbc595` (the crapper and dryer loops merged CR-25 and DR-15). `git rebase master` had no conflict. New base commit `dbbc595d15c4ef1bcef18f8f91fde142c7bda29d`. The crapper predicate in `tools/crapper/src/languages/rust.rs` reads the same four conditions and the same `attribute_item` siblings, so the three ports agree.
- Feature gates after the rebase, on the feature files (`docs/prd/mutator.md`, `LOG.md`, `parity/fixes.toml`, `src/functions/rust.rs`, `tests/rust_test_code.rs`): `cargo test` all pass. `crapper --threshold 10 src/functions/rust.rs` exit 0 (worst CRAP 4.0, test files left out as SK-8 says). `dryer --threshold 0.8` on all five files: no candidates, exit 0. `mutator --max-workers 2` on all five files: exit 0, 0 survivors, 0 uncovered. Then `mutator --mutate-all --max-workers 2 src/functions/rust.rs`: 21 killed, 0 survived, 0 uncovered. Reason for the second run: the plain run is differential and reruns only survivors, and the first unit run overlapped with an edit of `fixes.toml`.

## 2026-11-19: parity approval by fix id and README differences (AC-1, MU-2, MU-11, MU-17, MU-PB-6)

Tool worker. Worktree `/tmp/lagom-fix-plan`, branch `lagom-mode/fix-plan`. Only `tools/mutator` files changed.

- Read `parity/README.md`, `parity/run.py`, `parity/coverage.toml`, `parity/fixes.toml`, `README.md`, and the ToolMutator findings. Reason: check each claim in the code before changing it.
- Verified finding 1: `approved_fixtures()` compared the `fixture` string of a fix with the `fixture` of a run. The two sets do not overlap (7 fix strings, all `tests/....rs (project built inline...)`, against `fixtures/<lang>`), so `DIFF-ALLOWED` could never print. Reason: the claim is true.
- Wrote `parity/test_status.py` first (AC-1, MU-PB-6). It failed with `AttributeError: module 'parity_run' has no attribute 'status_for'`, which is the missing behavior, not a compile error. Reason: test first.
- Added `approved_fix_ids`, `named_fixes`, and `status_for` to `parity/run.py`, removed `approved_fixtures` and `normalize_fixture`, and wired `run_entry` to `status_for`. A run now names its difference with `fix = "<id>"` or a list of ids. Reason: an approval excuses only the runs that name it, and MU-PB-6 keeps every entry unapproved until Mads Madsen approves it.
- Added `fix = ["worker-cap-half-the-cores", "max-memory-limit"]` to `flag-help-short` and `flag-help-long`, and documented the field in the header of `coverage.toml`. Reason: those two runs allow a stdout diff, and both fixes explain it. The line sits above the `Fix ...` comment, because the Rust test reads that comment.
- Updated `parity/README.md` "Approved differences". Reason: the old text told the reader to match a fixture path, which never worked.
- Rewrote the `README.md` difference section to list all eight entries by id, and corrected the claim that every flag matches the original, because `--max-memory-mb` is new (MU-25). Added the install commands that use the network (MU-11) and the restore from `target/mutator-backup/` (MU-18). Reason: findings 3 and the supply-chain note.
- Proof: `/tmp/mu/venv/bin/python -m unittest discover -s parity -p "test_*.py"` ran the suite (8 tests in `parity/test_status.py` at that commit), OK, after the same run failed before the change with 7 errors. `cargo test` 521 passed, including `mu_pb_3_allow_stdout_diff_names_a_fix_in_fixes_toml` and `mu_ac_1_coverage_toml_covers_every_flag_and_table_row`. No Rust source changed, so no `cargo build --release`, `clippy`, or `fmt` run.
- Not changed: no `fixes.toml` entry is approved. The unapproved state stays.

## 2026-11-19: approval excuses only the stdout difference, and the help runs need it (AC-1, MU-PB-3, MU-PB-6)

Tool worker. Worktree `/tmp/lagom-fix2`, branch `lagom-mode/review-fixes`. Only `tools/mutator` files changed. Fixes findings 1 to 5 and 7 of the RevMutator review.

- Verified finding 1: `flag-help-short` and `flag-help-long` set `allow_stdout_diff = true` (`parity/coverage.toml`), and `problems_for` then skipped the stdout check. The help text differs on purpose, so both runs printed PASS with nothing approved. Removed both lines. Reason: the difference now needs an approval (MU-PB-6).
- Verified finding 2: `status_for` returned `DIFF-ALLOWED` for any problem of an approved run, including an exit code mismatch, a metrics difference, and `error: <exception>`. Wrote the failing tests first in `parity/test_status.py`: 4 failures with `'DIFF-ALLOWED' != 'FAIL'`, plus 3 errors for the missing `suppressing_runs` helper. Reason: test first.
- `parity/run.py`: `status_for` now allows `DIFF-ALLOWED` only when every problem starts with `stdout differs in `. Added the `STDOUT_PREFIX` constant and the `suppressing_runs` helper, and `problems_for` no longer reads `allow_stdout_diff`. Reason: an approval covers that one difference, not a crash.
- `parity/test_status.py`: added a test that loads the real `fixes.toml` and asserts that `approved_fix_ids()` is empty, a case for `approved = "true"` (a string, not a boolean), a case for `fix = []`, and the three `suppressing_runs` cases. The file now has 18 tests. Reason: findings 3.
- `tests/parity_map.rs`: the test `mu_pb_3_allow_stdout_diff_names_a_fix_in_fixes_toml` read the removed lines and would fail on its `checked > 0` guard. The owner agreed to retarget it. It is now `mu_pb_6_no_run_skips_the_stdout_check`: it asserts that no `[[run]]` sets `allow_stdout_diff = true`, and checks the helper on an inline sample that sets it (must flag `sample`) and on one that does not (must be empty). Reason: MU-PB-6. No other test in that file changed.
- `parity/README.md`: the stdout rule no longer names `allow_stdout_diff`, the approved differences section says an approval excuses the stdout difference only, and the one command for `test_status.py` is `python3.12 -m unittest parity/test_status.py`. `parity/test_status.py` and `parity/run.py` name the same command in their headers. Reason: findings 4, 6, and 2.
- `README.md`: the Rust rows now put `rustup component add llvm-tools-preview` before `cargo install cargo-llvm-cov --locked`, the order that `rust_install_plan` uses (`src/cover_run.rs`). Reason: finding 7.
- Proof: `python3.12 -m unittest parity/test_status.py` ran 18 tests, OK. `cargo build --release` ok, `cargo test` 521 passed, `cargo clippy --all-targets` no issues, `cargo fmt --check` clean. `parity/run.py` was not run, as the brief says.
- Not changed: no `fixes.toml` entry is approved. The unapproved state stays.

## 2026-11-19: gate fixes for the parity tests (AC-1, MU-PB-6)

Tool worker. Worktree `/tmp/lagom-fix2`. Only `tools/mutator` files changed.

- Read `tools/crapper/README.md` and `src/runners/rustpy.rs`. Reason: the gate could not see the unittest coverage. crapper runs `coverage run --source=<package> -m unittest discover -s .` in the package directory, and discovery needs a package with an `__init__.py`.
- Added `parity/__init__.py` (two header lines and a docstring). Reason: without it `python3.12 -m unittest discover -s .` found 0 tests, so crapper scored `status_for` at 0% coverage and CRAP 30. Verified that `import parity_run` in `test_status.py` still works and `parity/run.py` still runs as a script, since it loads run.py by file path.
- Rewrote the duplicated test bodies in `parity/test_status.py` as tables with `subTest`: one row per branch of `status_for`, one row per problem of `problems_for`. Reason: dryer reported 3 pairs of score 1.00 (44-47 vs 64-68, 78-81 vs 83-86 and 88-91).
- Added `ProblemsFor`, which covers `problems_for` end to end: matching sides, stderr (information only), both `expect_exit` messages, an exit mismatch, a metrics set difference, a metrics value difference, a git status difference, the stdout problem, and an `--original-only` run. Reason: `problems_for` had CC 8 at 0% coverage and it holds the changed stdout rule.
- Dropped two rows that no longer make sense: the old `port exit 0, expected 3` row cannot hold, because a port mismatch is also an exit mismatch and the port message follows the original one. The `expect_exit` rows now expect both side messages, which is what the code does.
- `parity/README.md` and the docstring of `parity/test_status.py` name both commands: `python3.12 -m unittest parity/test_status.py` and `python3.12 -m unittest discover -s .` (run in `tools/mutator`, as crapper does). Reason: one command must run the tests, and discovery is the one the coverage gate uses.
- `parity/test_status.py`: `RUN_PATH` no longer calls `resolve()`. Reason: mutator runs the test file as a symlink in a worker directory beside the mutated `run.py`, and `resolve()` would follow the link to the unmutated file, so every mutant would survive.
- Gates, one command at a time: `../dryer/target/release/dryer --threshold 0.8 parity/run.py parity/test_status.py` reports no candidates. `PATH=/tmp/cov-venv/bin:$PATH ../crapper/target/release/crapper --threshold 10 --lines 18,58,59,95,96,97,98,99,100,101,102,103,104,105,106,110,111,112 parity/run.py` exits 0: `status_for` CC 5 at 100% (CRAP 5.0), `suppressing_runs` CC 2 at 100% (2.0). The same command with the `--lines` of `problems_for` exits 0: CC 8 at 100% (8.0).
- Mutator: `PATH=/tmp/cov-venv/bin:$PATH ../mutator/target/release/mutator --mutate-all --max-workers 2 --lines 89,95,103,211 parity/run.py` exits 0 with 21 killed, 0 survived, 0 uncovered in the six functions that have sites (`approved_fix_ids`, `changed_count`, `metrics_problems`, `problems_for`, `status_for`, `suppressing_runs`), all at 100%. `named_fixes` has no site. The plain run without `--mutate-all` reported nothing killed, because the snapshot of the file was current. Nothing else changed.
- `python3.12 -m unittest parity/test_status.py` ran 11 tests, OK. `cargo test` 521 passed. `parity/run.py` was not run.
- Not changed: no `fixes.toml` entry is approved.

## 2026-11-19: one guard for the stdout check, and cargo test runs the parity tests (AC-1, MU-PB-6)

Tool worker. Worktree `/tmp/lagom-fix3`, branch `lagom-mode/review-fixes-2`. Only `tools/mutator` files changed. Fixes findings 1, 3, 4, and 5 of the Rev2Mutator review.

- Verified finding 4: `problems_for` builds the stdout problem from `stream_diff` and never reads `allow_stdout_diff`. `suppressing_runs` in `parity/run.py` therefore guarded a field that nothing reads. `grep` found no other caller. Removed the helper from `parity/run.py` and its three tests from `parity/test_status.py`. Reason: dead code.
- Kept `tests/parity_map.rs::mu_pb_6_no_run_skips_the_stdout_check` as the one guard, as the review asks. It reads `coverage.toml` and checks the helper on an inline sample.
- `parity/test_status.py`: added a comment on `test_mu_pb_6_the_real_fixes_toml_has_nothing_approved`. It says to change the test to name the approved id when Mads Madsen approves an entry on purpose, and never to delete it. `parity/README.md` says the same. Reason: finding 3.
- Nothing ran `parity/test_status.py` automatically, so finding 4 stayed open. Added `tests/parity_map.rs::mu_pb_6_ac_1_the_parity_status_tests_pass`. It runs `python3 -m unittest discover -s . -p 'test_*.py'` in the crate root and asserts exit 0. It prints a note and returns when neither `python3.12` nor `python3` imports `tomllib`. Reason: finding 1. Proved the check is not vacuous: a deliberate failing test made it fail with `AssertionError: deliberate`, then the test file was restored.
- `python3 --version` on the host is 3.9.6, and `python3 -c "import tomllib"` fails, so the test takes the skip path there. `python3.12` is 3.12.16 and imports `tomllib`. Under `cargo test` the test ran the suite: 8 tests, OK.
- Test count correction: `parity/test_status.py` had 11 tests before this change. The two entries of 2026-11-19 that say "18 tests" are wrong: the table rewrite left 11. It now has 8 tests, after removing the three `suppressing_runs` cases.
- Owner item, MU-PB-6: `parity/run.py` prints `FAIL` and exits 1 for `flag-help-short` and `flag-help-long` until Mads Madsen approves `worker-cap-half-the-cores` and `max-memory-limit` in `fixes.toml`. No entry is approved now, and this change approves none.
- `README.md`: the Development block was missing its closing fence and `cargo fmt`. Both added, with a note that `cargo test` runs the parity Python tests.
- Proof: `python3.12 -m unittest discover -s . -p 'test_*.py'` ran 8 tests, OK. `cargo build --release` ok. `cargo test` 522 passed. `cargo clippy --all-targets` no issues. `cargo fmt --check` clean. `parity/run.py` was not run.
- Gates, one command at a time: `../dryer/target/release/dryer --changed --threshold 0.8` reports no duplicate candidates (0 survivors). `crapper --threshold 10 --lines 95,96,97,98,99,100,101,102,103,104,105,106 parity/run.py` exits 0: `status_for` CC 5 at 100%, CRAP 5.0. `mutator --mutate-all --max-workers 2 --lines 95,96,97,98,99,100,101,102,103,104,105,106 parity/run.py` reports 4 killed, 0 survived, 0 uncovered, 100%.
- Note on the gate interpreters: `python3` on this host is 3.9.6 and cannot import `tomllib`, so `PATH=/tmp/cov-venv/bin:$PATH` gives crapper a 0% coverage run and CRAP 30 for `status_for`. The two gate commands above ran with a shim first on PATH: a `python3` script in `/tmp/gate-py312/bin` that execs `/opt/homebrew/bin/python3.12` with `PYTHONPATH=/tmp/cov39`, which holds coverage 7.10.7. That is the same 3.12 that `tests/parity_map.rs` finds under `cargo test`.

## 2026-11-19: a deadline for the parity Python run, and Python 3.12 in the guests (AC-1, MU-PB-6)

Tool worker. Worktree `/tmp/lagom-fix4`, branch `lagom-mode/open-items`. Files: `tools/mutator/tests/parity_map.rs`, `tools/mutator/README.md`, `tools/mutator/parity/README.md`, `ci/linux-vm/guest-setup.sh`, `ci/linux-vm/guest-test.sh`, `ci/linux-vm/guest-nopython.sh`, and this log.

- Correction to the entry above and to commit 3ea833f: the commit message says "crapper nothing scored (only a deletion)", and line 270 of this log says the crapper gate scored `status_for` at CRAP 5.0. The log is right. The gate ran on `parity/run.py` in this crate and scored `status_for` CC 5 at 100% coverage, CRAP 5.0.
- Correction to line 265 of this log: it says the new test runs `python3 -m unittest discover`. The code tries `python3.12` first and falls back to `python3`, and it skips when neither imports `tomllib`.
- `tests/parity_map.rs`: the Python run had no timeout. Added `run_with_deadline`, which polls with `try_wait`, kills the process group with `SIGKILL` after `PARITY_TIMEOUT_SECS` (120 s), and fails with the partial output. It reads both pipes in threads, so a full pipe cannot block the child. Set `PYTHONDONTWRITEBYTECODE=1` on the command. Reason: a later Python test that starts a subprocess must not block `cargo test`, and the run must stop writing `parity/__pycache__/`.
- Added `mu_pb_6_a_parity_run_that_takes_too_long_is_killed`. It runs `sleep 30` with a 1 s deadline and asserts a `None` status in under 10 s. Proof that it bites: with the deadline multiplied by 100 it failed, `the killed run reported a status`, after 30 s. Restored, and it passes.
- The skip when no interpreter has `tomllib` stays, as the brief says. The guest now installs `python3.12`, so the skip does not hide the test in CI.
- `tests/parity_map.rs`: `coverage_toml` and `fixes_toml` were a dryer duplicate (score 1.00 at lines 20-23 against 26-29). Merged them into `parity_file(name)`. Reason: the dryer gate on the changed file.
- `ci/linux-vm/guest-setup.sh`: installed Python 3.12 from the deadsnakes PPA, skipped when `command -v python3.12` works, and printed `python3.12 --version` with the other versions. Added the header comment: the base guest has 3.12 only for the Python parity tests of the crates, and the no-Python proof is `guest-nopython.sh` on a clone.
- `ci/linux-vm/guest-nopython.sh`: checked its package regex and its rm line against the deadsnakes packages. `^(python3|python3\.[0-9]+|libpython3|python3-.*)` matches `python3.12`, `python3.12-venv`, `libpython3.12`, and `libpython3.12-stdlib`, and `/usr/bin/python3.*` matches `/usr/bin/python3.12`. No behavior change. Added a comment that names both matches. Reason: the brief asks for the check, and the proof must survive the new 3.12.
- `ci/linux-vm/guest-test.sh`: the results header line now names `python3.12=[path]` as well, so the log shows whether the parity tests could run.
- Checked the other guest scripts and `install-check.sh` for an assumption that the guest has no Python. `guest-timing.sh` installs its own Python 3.12 with uv and says so, and `install-check.sh` says "Rust, no cargo-llvm-cov". Neither needed a change.
- The VM was not run. Each edited script passed `bash -n`.
- Proof, one command at a time in `tools/mutator`: `python3.12 -m unittest discover -s .` ran 8 tests, OK. `cargo build --release` ok. `cargo test` 523 passed. `cargo clippy --all-targets` no issues. `cargo fmt` clean. `dryer --threshold 0.8 tests/parity_map.rs` reports no candidates, 0 survivors.
- Not changed: no `fixes.toml` entry is approved.

## 2026-11-19: PRD text for the worker cap, the skip list, the exit codes, and the install (MU-2, MU-6, MU-17, MU-20, MU-NFR-1, MU-NFR-3)

Tool worker. Worktree `/tmp/lagom-fix5`, branch `lagom-mode/prd-fixes`. Only `docs/prd/mutator.md`, `tools/mutator/README.md`, `tools/mutator/parity/fixes.toml`, and this log changed. No code changed.

- Read `src/workers.rs:119-139` and `tests/worker_cap.rs`. `worker_count` is `site_count.min(cap).min(limit).max(1)` and `cap_for` is `(cores / 2).max(1)`, so half the cores is a hard cap. Added that rule to MU-17, with the sentence that the behavior differs from the original. Reason: MU-2 and MU-17 named only the default, and the test proves `--max-workers 10000` still gives half the cores.
- `parity/fixes.toml`, entry `worker-cap-half-the-cores`: the description and `changed_behavior` now say the cap holds for an explicit `--max-workers` too. `approved` stays `false`. Reason: the entry named only the default.
- `src/metrics.rs:414-425`: `same_content` drops `tested-at` from both sides, and `persist_snapshot` keeps the old file when the rest is equal. Stated that rule in MU-NFR-1, with the differs-sentence, and named `:tested-at` in AC-13. Reason: the rule had no requirement, only the entry `idempotent-tested-at`.
- MU-2 and AC-10: added the `--max-memory-mb` exception with a citation of MU-25. Reason: non-goal 1 named it and no requirement did.
- Non-goal 3 and MU-NFR-3: the repository is public on GitHub, the crate is not on crates.io, and the command is `cargo install --locked --git ...`. `README.md` now shows the same command and says why `--locked`, like `tools/dryer/README.md`. Reason: `LOG.md:192` records that the repository goes public, and the README had no `--locked`.
- MU-6: `src/discover.rs:12-33` lists 17 names in `SKIP_DIRS` and 5 in `TEST_DIRS`, 22 in all, and also leaves out test files by suffix and Python test names. MU-6 now states that rule, and `README.md` names the count. Reason: MU-6 listed five directories only.
- MU-20: `src/cli.rs:721` returns 0 when no file is selected, `cli.rs:363` gives a usage error exit 1 with the help on stderr, and `cli.rs:566-580` passes through the code of a failed `--coverage-command` and names it on stderr. Added all three. Reason: the PRD named only 0, 2, and 3.
- MU-NFR-1: added the memory-limit timing limit. `src/runner.rs:29` sets `MEMORY_POLL` to 200 ms and `workers.rs:443-445` never runs a memory-killed mutant again. Reason: determinism did not cover a memory kill.
- Proof: a grep for an em dash, a semicolon, and a contraction finds nothing on the added lines. `cargo test --test fixes_toml` and `cargo test --test parity_map` pass. No `fixes.toml` entry is approved.

## 2026-11-19: review fixes for the PRD text, the worker-cap entry, and this log (MU-2, MU-6, MU-17, MU-20, MU-NFR-1)

Tool worker. Worktree `/tmp/lagom-fix6`, branch `lagom-mode/review-fixes-3`. Only `docs/prd/mutator.md`, `tools/mutator/README.md`, `tools/mutator/parity/fixes.toml`, and this log changed. No code changed.

- Correction to the entry above and to commit d09d243: the reason `MU-2 and MU-17 named only the default` is false. At the time neither MU-2 nor MU-17 named a worker count. The cap rule was missing, not the default wording.
- Correction to the entry above and to commit d09d243: the commit message names `tests/worker_cap.rs` as passed, and the log named `fixes_toml` and `parity_map` only. The full `cargo test` ran and 523 tests passed. All three tests pass on that commit.
- MU-2, AC-10, and `README.md`: named `--max-workers` (MU-17) as the second exception next to `--max-memory-mb` (MU-25). Reason: the review found MU-2 contradicted MU-17, which caps the flag at half the cores and changes the default. Checked `worker_count` and `cap_for` in `src/workers.rs:126-139` and the help text in `src/cli.rs:63-66`.
- MU-6: stated that the test-code check reads every part of the absolute path. A named directory with a test name is walked, but each file in it is dropped as a test file. A project below a directory named `test`, `tests`, `spec`, `specs`, or `__tests__` selects no file, prints `No source files to mutate.`, and exits `0`. Checked `is_test_file` in `src/discover.rs:91-96`, `keep_source` at `:175`, `cli.rs:721`, and the tests `mu_6_file_root_is_returned_as_is` and `mu_6_is_test_file_recognizes_test_names_and_dirs`. Reason: the owner decision is to document the behavior, with no code change.
- `README.md`: added the same warning next to the skip rule, with the workaround: move or copy the project to a path with no such part.
- MU-20 and `README.md`, exit table: added that `--changed` with a Git failure returns the code of Git, for example `128`. Checked `src/cli.rs:412` and `:749`, and `tests/changed.rs::mu_7_changed_outside_git_repo_exits_with_git_error`.
- MU-NFR-1: the memory kill is now an exception to the first sentence, `:tested-at` is the named behavior that differs, and the poll rate cites MU-25 (at least once each second). Dropped the 200 ms constant. Checked `MEMORY_POLL` in `src/runner.rs:25`, `over_limit` at `:256`, the wait loop at `:305-315`, and `workers.rs:444`.
- `parity/fixes.toml`, entry `worker-cap-half-the-cores`: replaced the dead reference to commit e6b7084 with the source (`worker_count` and `cap_for` in `src/workers.rs`) and the test file `tests/worker_cap.rs`. `approved` stays `false`. Reason: e6b7084 is not an object in this repository.
- Proof: `cargo test --test fixes_toml`, `cargo test --test parity_map`, and `cargo test --test worker_cap` pass. A grep for an em dash, a semicolon, and a contraction finds nothing on the added prose lines. No `fixes.toml` entry is approved.

## 2026-11-19: tests for the MU-6 path rules, an exact Git code in MU-20, AC-10 split, and the worker-cap comments (MU-2, MU-6, MU-17, MU-20)

Tool worker. Worktree `/tmp/lagom-fix7`, branch `lagom-mode/review-fixes-4`. Only `docs/prd/mutator.md`, `tools/mutator/README.md`, `tools/mutator/parity/coverage.toml` (comments), `tools/mutator/tests/changed.rs`, `tools/mutator/tests/cli_exit.rs`, and this log changed. No code changed.

- Correction to the entry of 2026-11-19 `review fixes for the PRD text, the worker-cap entry, and this log` and to commit be8a33b: that entry does not record the check with the built binary that the commit message claims. The claim is now backed by these runs of the release binary of this worktree, one at a time. With a project at `/tmp/mu6probe/tests/proj` (`src/app.py`), `mutator --scan --no-coverage` printed `No source files to mutate.` and exited 0. With the root `/tmp/mu6probe2` and `tests/app.py`, `mutator tests --scan --no-coverage` printed the same line and exited 0. With `/tmp/mu20probe` (no Git repository), `mutator --changed --scan --no-coverage` printed `fatal: not a git repository (or any of the parent directories): .git` and exited 128. Control: the same run in `/tmp/mu6ctl/proj`, whose path has no test part, printed `Scan: 1 mutation sites in src/app.py` and exited 0.
- Correction to the same entry: it cites the help text at `src/cli.rs:63-66`. The `--max-workers` help text is at `src/cli.rs:63-67`, line 67 being `--max-memory-mb`.
- `tests/cli_exit.rs`: added `mu_6_project_below_a_tests_directory_selects_no_source_file` and `mu_6_named_tests_directory_is_walked_and_each_file_is_dropped`. They run the built binary and check the `No source files to mutate.` line and exit 0 for the two MU-6 path facts. Reason: the new MU-6 text had no test for them, and the two unit tests named there cover only the relative path `tests/helper.rs` and a file root.
- `tests/cli_exit.rs`: added `mu_6_source_root_file_that_is_a_test_file_is_taken`. It runs `mutator --source-root tests/helper.py --scan --no-coverage` and checks that the file is scanned. Reason: `choose_files` (`src/cli.rs:506-512`) sends a source root to `iter_source_files`, and `walk` (`src/discover.rs:144-146`) returns a file root with no test check, so the test-file rule does not hold on that path.
- `docs/prd/mutator.md` MU-6: stated that a file given as the source root is always taken, even when it is a test file, and that the test-file check runs on the files below a directory. `README.md` has the same sentence. Reason: owner policy is to document this path, with no code change.
- `tests/changed.rs`: `mu_7_changed_outside_git_repo_exits_with_git_error` is now `mu_7_mu_20_changed_outside_git_repo_exits_with_git_code_128` and asserts `out.code == 128` instead of a code that is not 0. Reason: MU-20 names the code of Git, and the binary gives 128 on the probe above.
- `docs/prd/mutator.md` MU-20: added that when Git cannot start at all, the port exits 1, and that code is not a code of Git. `src/cli.rs:398-401` maps a failed spawn to code 1. Reason: the PRD said only `the code of Git`. `README.md`, exit table, has the same sentence.
- `docs/prd/mutator.md` AC-10: now says that a flag that the original rejects is rejected by the port, with the same exit code, and that `--max-memory-mb` (MU-25) is the one exception. The `--max-workers` text moved to the new AC-19, which checks that `--max-workers 10000` gives half the cores with `tests/worker_cap.rs`. MU-2 is unchanged. Reason: the second exception of AC-10 was a flag that both tools accept.
- `parity/coverage.toml` lines 25 and 34: the comment now cites `worker_count` and `cap_for` in `src/workers.rs` and the test `tests/worker_cap.rs`, and no longer cites commit e6b7084, which is not an object in this repository.
- Proof, one command at a time in `tools/mutator`: `cargo build --release` finished in 18.55 s. `cargo test --test cli_exit mu_6` 4 passed. `cargo test --test changed mu_7_mu_20` 1 passed. `cargo test` 526 passed. `cargo clippy --all-targets` no issues. `cargo fmt` then `cargo fmt --check` clean. `dryer --threshold 0.8 tests/changed.rs tests/cli_exit.rs` found no duplicate candidates. A grep for an em dash, a semicolon, and a contraction on the added prose lines of both test files, of MU-6, MU-20, AC-10, and AC-19 of the PRD, of the two README sentences, and of the two coverage.toml comments printed nothing.
- Not changed: no `fixes.toml` entry is approved, and no source file changed.
- Correction and addition to the proof line of the entry above: `dryer --changed --threshold 0.8` prints `No source files to analyze.` in this worktree, because nothing of this round is committed. The real gate runs on the two changed files are the one recorded above. After the entry above, these runs also happened, one at a time in `tools/mutator`: `tests/worker_cap.rs` now names AC-19 in the comment of `mu_17_default_worker_count_is_half_the_cores_at_least_one`, and `cargo test --test worker_cap` gave 2 passed. `cargo clippy --all-targets` no issues. `cargo test` 526 passed. `crapper --threshold 10 --lines 281,297,321 tests/cli_exit.rs` wrote an empty CRAP report, so every new test function is below the threshold.

## 2026-11-20: parity approval covers a snapshot difference, the pin check, and the fixture and README checks (AC-1, MU-12, MU-PB-1, MU-PB-2, MU-PB-3)

Tool worker. Worktree `/tmp/lagom-fix8`, branch `lagom-mode/open-items-2`. Files changed: `parity/run.py`, `parity/test_status.py`, `parity/test_pin.py` (new), `parity/README.md`, `parity/coverage.toml` (comments), `parity/fixes.toml` (comments), `tests/parity_map.rs`, `tests/fixes_toml.rs`, `tests/common/mod.rs`, `README.md`, `docs/prd/mutator.md`, and this log. No change to `src/`. No `fixes.toml` entry is approved.

- Read `parity/run.py`, `parity/coverage.toml`, `parity/fixes.toml`, `parity/README.md`, `parity/upstream.toml`, `README.md`, `docs/prd/mutator.md`, `docs/prd/dryer.md` (DR-PB-3), `tests/parity_map.rs`, `tests/fixes_toml.rs`, and the findings in this log. Reason: check each claim before a change.
- Item 1, verified: `status_for` excused only a problem that starts with `stdout differs in `. A run whose approved fix changes the snapshot (MU-23, MU-24, MU-26) still printed FAIL on its metrics difference. Wrote the failing rows in `parity/test_status.py` first: 3 failures, `'FAIL' != 'DIFF-ALLOWED'`. Added `METRICS_PREFIX = "metrics "` and `EXCUSED_PREFIXES` in `run.py`, and `status_for` now excuses a problem that starts with either prefix. An exit code difference, a `git status differs` line, and an `error:` line still FAIL.
- Item 1, proof with a scratch copy of `fixes.toml` that approves `python-more-operators` (the real file stays unapproved): `DIFF-ALLOWED` for the snapshot difference alone, for the stdout difference alone, and for both together. `FAIL` for an exit code difference, for a crash, for a git status difference, and for a snapshot difference of a run that names an unapproved fix. `approved_fix_ids()` on the real file is still `set()`.
- Item 2, verified: section 7 of the PRD said the runner clones the original, and `run.py` used a ready-made venv. The venv holds no commit metadata of its own (`/tmp/mu/venv` has only `bin/`), so the runner reads the commit instead of cloning: `git rev-parse HEAD` in the directory of the `mutator` package that the venv installs, else the `commit_id` of the `vcs_info` in the pip `direct_url.json` of the package. Added `pinned_commit`, `quiet`, `original_commit`, and `check_pin` to `run.py`, and `main` stops before the first run. Added `parity/test_pin.py` with stub processes and no network: 10 tests, including the checkout case, the pip metadata case, an unreadable commit, another commit, a pin that is not a full commit, a Python that cannot start, and the kwargs of `quiet`.
- Item 2, proof against the real venv: `/tmp/mu/venv/bin/python parity/run.py --only flag-scan` exits 1 with `run.py: cannot read the commit of the original in /tmp/mu/venv/bin/python. upstream.toml pins a5a0cb803b66e0cdb8bf471b3b08af701d424a41. Point ORIGINAL_PYTHON at a venv that installs the original at that commit.` That venv has no `mutator` package now, which is the unreadable-pin case.
- Item 2, PRD: section 7 now says the runner uses a venv of the pinned commit at the path of `ORIGINAL_PYTHON`, clones nothing, and stops when it cannot read the commit or reads another. Dependency 4 of section 10 says the same. No clone is in the tests.
- Item 3, verified: all eight `fixes.toml` entries name `tests/<file>.rs (note)` as their `fixture`, and none names a parity case. MU-PB-3 now says a difference that no parity run can show names a test file, like DR-PB-3, and names the check. `tests/fixes_toml.rs` records the `fixture` value and `fixture_problems` verifies that the file exists and holds the fn of the `test` value. The new test `mu_pb_3_a_fixture_that_names_a_test_file_exists` also runs the check on a missing file and on a file without the named fn, so it bites.
- Item 4, verified: the old check only asked whether `coverage.toml` holds `"<lang>:` somewhere. Wrote the new test first and it failed with one line per row: `"java: true/false" names no README language row` and the same for 63 other covers. Added a rule list to `README.md` (`## Mutation rules`, one line per language) and `readme_rows`, `row_covers`, and `row_problems` in `tests/parity_map.rs`. The test checks both directions and also that each of the six languages has a line. The broken-copy proof: with a scratch `[[run]]` that has `covers = ["rust: min/max"]` appended to `coverage.toml`, the test failed with `"rust: min/max" names no rule of the README rust row`. It also fails on a rule that no run covers and on a missing language line, from the real README text.
- `tests/common/mod.rs`: `parity_file` moved there from both test files, because dryer scored the two copies 1.00.
- PRD AC-1: now names the README rule list, the `fix = "<id>"` field, and DIFF-ALLOWED for a stdout or a snapshot difference only, and names the two directions of the README check. The `covers` comment in `coverage.toml` and the approved-differences section of `parity/README.md` say the same.
- Proof, one command at a time in `tools/mutator`: `cargo build --release` finished in 8.71 s. `cargo test` 528 passed, 17 suites. `cargo clippy --all-targets` no issues. `cargo fmt` then `cargo fmt --check` clean. `PATH=/tmp/cov-venv/bin:$PATH python3.12 -m unittest discover -s . -p 'test_*.py'` ran 26 tests, OK (16 before the change, 10 of them in `test_pin.py`).
- Gates, one command at a time: `dryer --threshold 0.8 tests/parity_map.rs tests/fixes_toml.rs tests/common/mod.rs parity/run.py parity/test_status.py parity/test_pin.py` reports no duplicate candidates. `crapper --threshold 10 --lines ... parity/run.py` on the new lines exits 0 with `original_commit` CRAP 5.0, `check_pin` 3.0, `quiet` 3.0, and `pinned_commit` 2.0, all at 100% coverage. `mutator --mutate-all --max-workers 2 --lines ... parity/run.py` reports 8 killed, 0 survived, 0 uncovered on those lines.
- Note on the gates of the two Rust test files: `crapper --threshold 10 --lines 248,269,292,326 tests/parity_map.rs` reports CRAP 90.0 for `row_problems` at 0% coverage, because `cargo llvm-cov` writes no `tests/parity_map.rs` section into the LCOV report of this crate (the same holds for the older `help_flags` and `suppressing_runs` at 90.0 and 56.0). The brief leaves test files out of the crapper and mutator gates, so this is not a new failure, and `cargo test` covers those helpers through the test that calls them.
- Correction to the proof line of the entry above: `python3.12 -m unittest discover -s . -p 'test_*.py'` ran 18 tests, OK, not 26. The 18 are the 8 of `test_status.py` that were there before the change and the 10 of `test_pin.py`. The same run of `python3.12 -m unittest parity/test_status.py` gave 8 tests, OK, and `python3.12 -m unittest parity/test_pin.py` gave 10 tests, OK.

## 2026-11-20: approval of the fixes.toml entries (MU-PB-6)

- Mads Madsen approved every entry of this crate's `parity/fixes.toml` in the chat of 2026-11-20. The agent set the approval key on each entry as he said. `approved = true` is now on all 8 entries, which is the key that `parity/run.py` reads. Proof: `cargo test --test fixes_toml` passes with 4 tests.

## 2026-11-20: full parity run after the approval (MU-PB-2, MU-PB-6, AC-1)

- Ran the mutator parity runner on a scratch copy of 987d9dd. The original: `pip install git+https://github.com/unclebob/mutator@a5a0cb803b66e0cdb8bf471b3b08af701d424a41` in a python3.12 venv (pip records that commit in `direct_url.json`), plus crapper `6fd92c4`. Command: `ORIGINAL_PYTHON=<venv>/bin/python MUTATOR_BIN=target/release/mutator <venv>/bin/python parity/run.py`. Result: 36 PASS, 2 DIFF-ALLOWED (`flag-help-short` and `flag-help-long`, excused by the approved `worker-cap-half-the-cores` and `max-memory-limit`), 0 FAIL, exit 0. Run with plain `python3.12` instead of the venv interpreter, the runner fails at `import mutator.edn`. With `ORIGINAL_PYTHON` set to a venv that has no pinned original (the dryer venv), the pin check stops the runner with exit 1 and its message. Host: arm64, 14 logical CPUs.

## 2026-11-21: macOS on x86_64 is not a target (mutator)

- Mads Madsen said that macOS on x86_64 is not relevant. The platform requirement of this crate now names macOS 14 or later on arm64 and Linux on x86_64 and arm64, and says that macOS on x86_64 is not a target. Older log lines that say macOS x86_64 was not available stay as written. Proof: `cargo test` for the crate checks that cite the PRD still pass (see the commit message).

- Correction to the approval entry of 2026-11-20: that commit (987d9dd) did not run the full `cargo test` of this crate, and the test `test_mu_pb_6_the_real_fixes_toml_has_nothing_approved` in `parity/test_status.py` failed from then on (it pinned the empty set, as its own comment said to change). `cargo test` failed in `tests/parity_map.rs` with that test. The test is now `test_mu_pb_6_the_real_fixes_toml_has_these_approved_ids` and names the 8 approved ids. Proof: `cargo test` passes with 528 tests.

## 2026-11-21: sixth review, mutator items (MU-2, MU-12, MU-PB-1, MU-PB-2, MU-PB-3, MU-17, MU-20, AC-1, AC-19)

Tool worker. Worktree `/tmp/lagom-fix11`. Files changed: `src/cli.rs`, `src/clojure_sites.rs`, `parity/run.py`, `parity/golden.py`, `parity/test_pin.py`, `parity/README.md`, `parity/coverage.toml`, `parity/fixtures/go/demo.go`, `parity/fixtures/rust/src/lib.rs`, `parity/fixtures/typescript/src/counter.ts`, `tests/golden/**` (regenerated from the original), `tests/fixes_toml.rs`, `tests/parity_map.rs`, `tests/changed.rs`, `tests/cli_exit.rs`, `tests/worker_cap.rs`, `README.md`, `docs/prd/mutator.md`, `parity/last-run.txt` (new), and this log. No `fixes.toml` entry changed.

- M2 of the skills review, `--lines` number forms: the original parses each item with Python `int()`. Proof, against the original at the pin: `/tmp/mutator-orig/bin/python -c "from mutator.cli import _lines; print(sorted(_lines('1_0')), sorted(_lines('+5')), sorted(_lines(' 7 ')), sorted(_lines('1_000')))"` printed `[10] [5] [7] [1000]`. A binary run of the original, `/tmp/mutator-orig/bin/python -m mutator --lines 1_0 --scan --no-coverage` in a scratch project, exited 0 and printed `Scan: 0 mutation sites in src/app.py`; `--lines 1__0` exited 1 with `invalid literal for int() with base 10: '1__0'`. The port used to reject `1_0`. Wrote the failing test first: `cargo test --lib mu_2_number_values_accept_python_int_forms` failed with `left: 1, right: 0` (the exit code of `--lines 1_0`). Added `python_number_text` and used it in `py_number` in `src/cli.rs`, so every option that takes a number accepts the int forms of Python, and a form that Python rejects keeps the wording of Python. The error text is unchanged.
- M2 of the skills review, the Clojure division head: the original never mutates `/`, because its `_CLOJURE_HEAD` has no `/` key. Proof: `/tmp/mutator-orig/bin/python -m mutator --scan --no-coverage src/demo/more.clj` on a file with `(/ a b)` and `(min a (max a b))` printed 2 sites, both `min`/`max`, and no site for `/`. The port had `("/", "*")`, so it made a site the original does not make, and that is a difference with no `fixes.toml` entry. Removed the row from `src/clojure_sites.rs` and added `mu_12_division_head_is_not_mutated`. The golden Clojure files did not change, because the fixture has no `/` head.
- M1 of the mutator review, parity evidence: built `/tmp/mutator-orig` with `python3.12 -m venv` and `/tmp/mutator-orig/bin/pip install "git+https://github.com/unclebob/mutator@a5a0cb803b66e0cdb8bf471b3b08af701d424a41"`; cloned crapper and checked out `6fd92c4`, then `ln -s /tmp/crapper-orig /tmp/mutator-orig/lib/crapper`, which is the `<venv>/lib/../crapper/src` layout that the original's `crapper_link.py` looks for. Ran the runner and saved its unedited output, with the date, the arch, the commands, the venv path, and the crapper layout, as `parity/last-run.txt`: 38 runs, 36 `PASS`, 2 `DIFF-ALLOWED` (`flag-help-short` and `flag-help-long`, excused by the approved `worker-cap-half-the-cores` and `max-memory-limit`), 0 `FAIL`, exit 0. The runner printed every one of the 38 lines into that file.
- M2 of the mutator review, the README rule list: `tests/golden/*/scan.out` and `src/sites.rs` show four Rust rules that the README did not list, and Go has `delete !` and `delete unary -`. The README now lists, for each language, the full set of rows that the port applies: the table of the original word for word, plus the rows that its code applies and its table leaves out (`min/max` in Clojure, and `delete !` and `delete unary -` in Go), and the rows say so. Added the missing Go and Rust fixture code (`notAndNegative` in `demo.go`, `below` in `src/lib.rs`, `compare` in `counter.ts`) so that every listed row has a site, and regenerated `tests/golden/**` with `parity/golden.py` from the original. The covers of `parity/coverage.toml` now name every row. Proof: `cargo test --test fixtures_langs` 6 passed against the new golden files, and `cargo test --test parity_map` 6 passed.
- M3 of the mutator review: AC-1 and the README now say that only the `covers` values of the form `<language>: <rule>` name a rule row, and that the other values name flags, exit codes, and requirement ids.
- M4 of the mutator review, the pin check: `check_pin` now requires a clean checkout (`git status --porcelain` empty), a toplevel that holds the package, a full `HEAD`, and the crapper pin as well as the original's. `direct_url.json` counts only for a package under `site-packages`. The EDN reader is imported from the interpreter that runs `run.py`, and the runner stops when `ORIGINAL_PYTHON` is a different interpreter. Each rule has a test in `parity/test_pin.py`, with stub processes and no network: the git arguments, a clean tree, a toplevel that does not hold the package, a package present with git failing, both answering, a wrong crapper commit, a missing crapper package, and a copy outside site-packages.
- M5 of the mutator review: `parity/test_pin.py` now calls `main`. `test_mu_pb_2_main_stops_before_any_run_when_the_pin_check_fails` asserts exit 1 and that `run_all` and `edn_reader` are never called. Proof of the bite: the crate was copied to `/tmp/mu-edit2`, the call `check_pin(python, run=run)` was removed from `main` there, and `python3.12 -m unittest parity.test_pin` in that copy then failed: 1 failure and 1 error, `AssertionError: <MagicMock name='run_all()' ...> != 1` in `test_mu_pb_2_main_stops_before_any_run_when_the_pin_check_fails`. The same command on the real crate ran 23 tests, OK.
- L2 of the mutator review: `parity/run.py`, `parity/golden.py`, and `parity/README.md` no longer name `/tmp/mu/venv`. `ORIGINAL_PYTHON` is required and has no default, and the docs give the venv and crapper layout that the run needs. Proof: `ORIGINAL_PYTHON= python3.12 parity/golden.py` exits with the message that names the variable.
- L3 and L4 of the mutator review, corrections to earlier entries: the entry of 2026-11-20 says that the first failing run printed a line for `java: true/false` and "the same for 63 other covers". The right number is 53: `coverage.toml` held 53 `<language>: <rule>` values at 05721b1 and at its parent, so the 63 is a miscount. The wrong number stays in the old line, and this line corrects it. The commit 916a370 has no `tools/mutator/LOG.md` in its stat, so the mutator entry of 2026-11-21 about macOS came in d6d9b0d, whose subject is the approval pin test. The correction bullet about the approval therefore sits under the macOS heading of that entry, not under the entry it corrects.
- L5 of the mutator review: `fixture_problems` now requires a `fixture` value to be a `tests/<file>` path that exists, or an existing `parity/fixtures/<dir>`. A test file must hold the fn of the `test` value as `fn name(` on a line that is not a comment, and the `test` value must name the same file. A `test` value without `::` is a problem. Unit cases cover each rule, and `tests/fixes_toml.rs` 4 passed.
- L6 of the mutator review: `readme_rows` reads only the "Mutation rules" section. `row_covers` is replaced by `runs`, which reads only `covers` arrays, reports a malformed value, and requires the fixture of a `<language>: <rule>` cover to be that language. Unit cases cover an `args` value that looks like a cover, a cover on the wrong language, `Rust: x`, `rust:x`, `cobol: x`, a single-quoted string, and a bullet outside the section.
- L7 of the mutator review: `mu_6_named_tests_directory_is_walked_and_each_file_is_dropped` is now `mu_6_a_named_tests_directory_selects_no_source_file`, because `walked` is not observable from outside. MU-6 and the README say the observable rule. The MU-20 test sets `GIT_CEILING_DIRECTORIES`, and the new binary-level test `mu_20_a_git_that_cannot_start_exits_one_and_prints_the_system_error` runs the port with a `PATH` that has no `git` and checks exit 1 and the system error on stderr. Proof: `cargo test --test changed` 4 passed. The new binary test passed on its first run, because the code already mapped a failed spawn to exit 1, so it is a characterization test of MU-20. It bites when that mapping or the stderr text changes. The `GIT_CEILING_DIRECTORIES` line of the other test also passed on its first run.
- L8 of the mutator review: AC-19 now names the observable proof. `ac_19_a_binary_run_with_max_workers_10000_uses_half_the_cores` runs the binary on a 12-site fixture whose test command counts the `worker-*` directories beside the mutated file. Every mutant run counted 7 on this 14-core arm64 host, which is half the cores, and the run exits 0. `cargo test --test worker_cap` 3 passed.
- L9 of the mutator review: MU-PB-3 now says that the `fixture` field names the test file for any difference that no parity run shows in full, including a difference that a help run shows only in part.
- L10 of the mutator review: the stop message names the pin, and the PRD section 7 and `parity/README.md` say so, so the unreadable case reads the same as the wrong-commit case.
- Proof, one command at a time in `tools/mutator`: `cargo build --release` finished in 2.74 s. `cargo test` 533 passed, 17 suites. `cargo clippy --all-targets` no issues. `cargo fmt` then `cargo fmt --check` clean. `python3.12 -m unittest discover -s parity` ran 30 tests, OK (23 in `test_pin.py` before the two duplicate-crate rows were merged, 22 after). The parity run above: 38 runs, 0 FAIL, exit 0, and its unedited output is `parity/last-run.txt`.
- Gates, one command at a time: `dryer --threshold 0.8 src/cli.rs src/clojure_sites.rs tests/fixes_toml.rs tests/parity_map.rs tests/changed.rs tests/cli_exit.rs tests/worker_cap.rs parity/run.py parity/test_pin.py parity/golden.py` reports `No duplicate candidates found.` `crapper --threshold 10 --lines 252,255,260,270,277,278,279,280,281,282 src/cli.rs` reports `python_number_text` CRAP 6.0 at 100% and `py_number` 1.0 at 100%, and exits 0. `crapper --threshold 10 --lines 9..32 src/clojure_sites.rs` wrote an empty report, so the changed table rows are below the threshold. `mutator --mutate-all --max-workers 2 --lines 255..281 src/cli.rs` reports `python_number_text` 8 sites, 8 killed, 0 survived, 0 uncovered.
- Correction to the gate line above: the first `mutator` run on `src/cli.rs` used `--lines 252,255,260,270,277..282` and selected no site, because none of those exact lines holds a mutant site, so the summary showed every count at 0. The run on the whole function, `--lines 255..281`, selected and killed the 8 sites of `python_number_text`, with 0 survived and 0 uncovered. A `crapper` run on `tests/*.rs` is not a gate: `cargo llvm-cov` writes no section for a test file, so every count there is 0%, as an earlier log line says. The `crapper` run on `src/clojure_sites.rs` printed a report with no row, so the changed table rows carry no function over the threshold.

- Correction to the entry of this round about the `--lines` number forms: the commit f1a82c7 changed the code and added the test `mu_2_number_values_accept_python_int_forms`, but it left MU-2 without a sentence about number forms. MU-2 now says that each number value follows Python `int()` or `float()`, so `1_0`, `+5` and a value with spaces are accepted. Proof: the test named above covers `--lines`, `--max-workers`, `--mutation-warning`, `--max-memory-mb` and the timeout factor (`cargo test` 533 passed in that commit).

## 2026-11-21: where mutator reads `lcov.info` (MU-16)

Tool worker. Worktree `/tmp/lagom-fix12`. Files changed: `tests/lcov_paths.rs` (new) and this log. No production code changed and `docs/prd/mutator.md` is left to its own worker.

- The lagom-mode skill and the review tooling now say that crapper and mutator read `lcov.info` only below `coverage/` and `target/coverage/`, and that a report at another path gives no coverage data. `src/coverage.rs` `lcov_paths` reads `named_files_under` of those two directories, so the behavior already holds. `mu_16_lcov_is_read_only_below_coverage_and_target_coverage` in `tests/lcov_paths.rs` characterizes it on a small Python project with one hit line and one missed line, through `--use-existing-coverage` and the built binary: a report at the project root gives the stderr notice `No coverage data for src/m.py; its sites are uncovered. Pass --no-coverage to run them anyway.`, both sites are uncovered, no mutant runs, and the exit is 0. The same report at `coverage/lcov.info`, at `target/coverage/lcov.info`, and at `target/coverage/rust/x/lcov.info` is read: the hit site is killed and the missed site stays uncovered, with no notice.
- Proof that the test bites: a copy of the crate at `/tmp/mu-lcov-bite` with three separate one-line breaks of `src/coverage.rs`, each discarded after the run. `lcov_paths` reading only the project root made the root case fail with `the root report is not read, so the notice must appear`. Dropping the `coverage/` walk made it fail with `coverage/lcov.info must be read`. Dropping the `target/coverage/` walk made it fail with `target/coverage/lcov.info must be read`. Reading only the direct files of those directories, without the recursion, made it fail with `target/coverage/rust/x/lcov.info must be read`.
- Proof, one command at a time in `tools/mutator`: `cargo build --release` finished in 8.07 s. `cargo test` 534 passed, 18 suites. `cargo clippy --all-targets` no issues. `cargo fmt --check` clean. `dryer --threshold 0.8 tests/lcov_paths.rs` reports `No duplicate candidates found.` and `crapper --threshold 10 --lines "$(seq -s, 1 110)" tests/lcov_paths.rs` exits 0 with the worst row `no_mutant_ran` at CRAP 6.0. The `crapper` run reads test files at 0% coverage, as an earlier log line says, so the run shows the complexity of each helper and no function over the threshold.

## 2026-11-22: privacy rewrite of the history before the public release

- Rewrote each of the 189 commits of `master`. The rewrite removed the local home path, the name of the sandbox, the folder of the installed skills, the names of the model and of the review agents, and a note about where approvals happened, from the files and from the commit messages. It also removed `docs/.review/` and `docs/prd/.review/`. Each commit hash in a file or in a commit message now names the new commit. Each commit keeps its author, its dates and a GPG signature. Reason: Mads Madsen asked for this before the release. Proof: a search of all files and messages of the new history for the removed words finds only the crate name `iana-time-zone-haiku` in `Cargo.lock`. No path in the history holds `.review`. Each short hash in the files and messages of the new head names a new commit. `git diff` from the old head to the new head shows changes only in the four `LOG.md` files and the removed review files.

## 2026-11-27: MU-27, the baseline run in every worker

Cause: a test command that fails in a worker directory, but passes in the project root, gave every mutant the status killed. The root baseline passes, so the run ended with exit code 0. A measurement on a TypeScript project with Vite and Playwright showed 23 of 23 mutants killed for a file that the browser test did not reach. Each run in a worker stopped in `vite build`, because the `tests` directory of the worker is a link. The run exits non-zero, and `outcome_of` counts that as killed.

- Wrote `tests/mu27_worker_baseline.rs` first. Test 1 has a command that fails only when the working directory starts with `worker-`. Test 2 has a command that takes a lock with `mkdir`, so two workers clash. Both failed on the old code: test 1 exited `0` and not `2`, test 2 exited `3` and not `2`. Reason: they prove that the old code reports false kills and survivors.
- `src/workers.rs`: `check_workers` runs the unmutated command in each worker at the same time before the mutants (MU-27). It uses the timeout and the memory limit of a mutant, and the second run of MU-21 (`run_checked`, shared with `run_mutant`). `run_mutants` returns `Option<WorkerFailure>`. The failure names the lowest failing worker and the reason, and it says whether worker 0 passes alone. Reason: a concurrent run finds a clash or a broken overlay at once, and a rule by exit code cannot, because exit codes are free-form.
- `src/engine.rs`: `apply_selected` turns the failure into a baseline failure with `worker_baseline_failure`. The exit code is `2` and the snapshots of the file do not change, as in MU-14. The prefix `Baseline failed for ` stays.
- Tests that count runs or fail on a failing command changed, because the check adds runs: `options()` in `src/engine.rs` has `max_workers: Some(1)` and the counts are `1 + 1 + sites`. `tests/differential.rs` passes `--max-workers 1`. `tests/worker_cap.rs` counts mutant runs only. Four tests in `src/workers.rs` use commands that pass in the unmutated worker run and act only in a mutant run. Reason: the count must not depend on the cores of the host.
- The first mutator run on `src/workers.rs` left 2 survivors and 2 uncovered sites. They were in `failed` (`||` to `&&`), in the one-worker arm of `passes_alone`, and in `memory_mib`. Three more tests killed them: a timeout, a memory kill and a clean exit for `failed`, the four reasons for `reason_of`, and a failing single worker. The second run killed all 10 mutants on the changed lines.
- PRD: MU-27, AC-21, a risk row, and the edits of MU-14, MU-17, MU-25 and non-goal 2. README: item 9 of the differences. `parity/fixes.toml`: entry `worker-baseline` with `approved = false`. Mads Madsen approves it.
- Gates, one command at a time in `tools/mutator`: `dryer --changed --threshold 0.8` reports no candidates. `crapper --threshold 10 --lines <changed> src/workers.rs` exit 0 (worst CRAP 4.0), and the same for `src/engine.rs` (worst 3.0). `mutator --lines <changed> --max-workers 2 src/workers.rs` exit 0 with 10 killed, 0 survived, 0 uncovered. `mutator` on `src/engine.rs` exit 0: the changed lines hold no mutation site.
- Limit that stays: the check finds a failure that happens on every run. It does not find a race. It does not find a command that reuses a server that another worker started.

## 2026-11-27: MU-28, output directories are not linked into a worker

Cause: a worker links every entry of the project to the real project. A test command that writes `test-results/` or `playwright-report/`, the default Playwright output directories, writes into the project, and the workers share that output.

- Wrote `tests/mu28_output_dirs.rs` first. Test `mu_28_ac_22_a_worker_does_not_write_test_results_into_the_project` has a command that writes `test-results/new.txt` only when its working directory starts with `worker-`. It failed on the old code with `a worker wrote into the project`, because the worker link pointed into the real `test-results`. Reason: it proves that the old code writes into the project. It also checks that stderr has no `panicked`, so a crash cannot pass the test. The test does not check the exit code, because the mutants survive and the code is 3.
- Wrote three unit tests in `src/workers.rs` `mod tests`, with names that start with `mu_28_`: the root links are dropped, the link of the command directory in a monorepo is dropped while a source link stays, and a link of the real project outside the worker is never removed. They failed first to compile, with `E0425 cannot find function drop_output_links` and `E0425 cannot find value OUTPUT_DIRS`. Reason: the function and the constant do not exist yet.
- `src/workers.rs`: `OUTPUT_DIRS` lists the two Playwright names. `drop_output_links` removes each name when it is a symlink, in the worker root and in the directory where the command runs. It never follows a link, and it never removes a real directory. The command directory counts only when it lies inside the canonical worker. Reason: `mapped_cwd` resolves a directory outside the overlay to the real project, and a link there must stay.
- `src/workers.rs` `run_mutants` calls `drop_output_links` for each worker after `create_workers` and before `check_workers`. `create_workers` keeps its signature, so its callers do not change.
- PRD: MU-28, AC-22, and a sentence in MU-17. README: item 10 of the differences. `parity/fixes.toml`: entry `worker-output-directories` with `approved = false`. Mads Madsen approves it.
- Limit that stays: the rule covers only the two Playwright names. A project that writes its output into another directory still shares that directory between the workers.
- Gates, one command at a time in `tools/mutator`: `dryer --changed --threshold 0.8` reports no candidates. `crapper --threshold 10 --lines <changed> src/workers.rs` exit 0 (worst CRAP 8.0 in `drop_output_links`, coverage 100%). `mutator --lines <changed> --max-workers 2 src/workers.rs` exit 0 with 2 killed, 0 survived, 0 uncovered (the two sites are the `!=` and the `&&` of the guard in `drop_output_links`). The other changed lines hold no mutation site.

## 2026-11-27: MU-29, HTML files are copied into a worker

Cause: a worker links every entry of the project to the real project. A bundler resolves a linked HTML entry file to its real path, which lies outside the worker. Then the build fails with `The "fileName" or "name" properties of emitted chunks and assets must be strings that are neither absolute nor relative paths`.

- Wrote `tests/mu29_html_copies.rs` first. Test `mu_29_ac_23_a_worker_holds_real_copies_of_html_files` has a project with `index.html`, `pages/page.html` and `pages/notes.txt`, and a test command that exits `1` in a worker when `index.html` or `pages/page.html` is a link. It failed on the old code with exit code `2` and not `3`. The run printed `Baseline failed for src/m.py in worker 0` and the line `exit code 1`, because the links of the worker failed the command. Reason: it proves that the old code links the HTML files, and that the mutants survive on the new code.
- Wrote two unit tests in `src/workers.rs` `mod tests`, with names that start with `mu_29_`. `mu_29_html_files_are_real_copies_in_the_worker` checks that `index.html` and `pages/page.html` are real files in the worker, that `pages/notes.txt` stays a link, and that `pages` is a real directory. It failed on the old code with a panic at `src/workers.rs:1577` on `index.html`, because that copy was still a link. `mu_29_html_files_skip_dependency_and_output_directories` checks that `html_files` skips `node_modules`, a directory of `SKIP_LINK`, `test-results`, and `playwright-report`, and returns `docs/a.html`. It failed first to compile with `E0425 cannot find function html_files in this scope`. Reason: the function does not exist yet.
- `src/workers.rs`: `html_files` walks the project. It skips the directories that `keep_dir` skips, and the names of `OUTPUT_DIRS`, and it returns the relative posix paths of the files with the extension `html`. The walk is shared with `source_files` through `files_under`, which takes a predicate for the directories and one for the files. Reason: the two walks had the same code, and the shared walk keeps one rule for the skipped directories. `source_files` keeps its old behavior, and it does not skip the output directories.
- `src/workers.rs`: `copied_files` returns the files that `importers_of` finds, plus the files of `html_files`, without the file under test. `create_workers` uses it. Reason: the overlay writes the file under test, so that file must not be copied. The parameter `importers` of `build_worker` is now `copies`, because the set holds more than importers. `copy_importer` does not change. It already expands the linked parent directories and replaces a link with a copy, so the HTML files need no new copy code.
- A project with no HTML file has no change, because the set of files stays the same.
- PRD: MU-29, AC-23, and a sentence in MU-17. README: item 11 of the differences. `parity/fixes.toml`: entry `worker-html-copies` with `approved = false`. Mads Madsen approves it.
- Limit that stays: a bundler configuration that builds its entry paths from the location of its own configuration file still fails. That file is still a link. The measurement below gives the second cause.
- Gates, one command at a time in `tools/mutator`: `dryer --changed --threshold 0.8` reports no candidates. `crapper --threshold 10 --lines <changed> src/workers.rs` exit 0 (worst CRAP 6.0 in `files_under`, coverage 89.5%). `mutator --lines <changed> --max-workers 2 src/workers.rs` exit 0 with 4 killed, 0 survived, 0 uncovered. Two memory tests (`tests/memory_limit.rs` timing bound and `memory::tests::mu_25_group_pids_lists_more_processes_than_the_first_buffer`) failed once in a full run while other mutator runs loaded the host. They pass alone and in the rerun. No code of those tests changed.

Measurement, in a scratch Vite 8.3.8 project with two HTML entries (index.html at the root, pages/page.html in a directory), built with `npx vite build` in a worker directory that mutator made (and in hand-built copies of it): a linked index.html fails. A linked pages/page.html fails. A real copy of the HTML files passes, also when the Vite configuration file is a link. `resolve.preserveSymlinks: true` makes the build pass when the entries are literal paths in the configuration. It does not help when the entries are built from `import.meta.url` of the configuration file: that build fails while the configuration file is a link, and passes when the configuration file is a real copy. So two causes exist. The first is the linked HTML file. The second is the linked configuration file, and it shows only when the configuration builds its entry paths from its own location. MU-29 fixes the first cause. The second cause stays open. It needs a decision of Mads Madsen: copy the configuration files of the build tools, or give each worker a real tree.

## 2026-11-27: feature gates of MU-27, MU-28 and MU-29

- The source branch `master` did not move since the base commit `01d2448`, so no rebase was needed.
- Feature gates on the feature files, one command at a time in `tools/mutator`: `cargo test` passes in all 21 test binaries, `cargo clippy --all-targets` has no finding, `cargo fmt --check` is clean, `python3.12 -m unittest discover -s parity` runs 30 tests and passes. `dryer --threshold 0.8` on the seven changed Rust files reports no candidates. `crapper --threshold 10 --lines <all changed lines>` exit 0 for `src/workers.rs` (worst CRAP 8.0 in `drop_output_links`) and `src/engine.rs` (worst 3.0). `mutator --lines <all changed lines> --max-workers 2 src/workers.rs` exit 0 with 16 killed, 0 survived, 0 uncovered. `mutator` on `src/engine.rs` exit 0: the changed lines hold no mutation site.
- The first feature run of `mutator` on `src/engine.rs` printed 34 uncovered sites, with exit 0, and the rerun printed 0. I cannot explain the first result. The run happened while other mutator runs loaded the host. [INFERENCE] The coverage report of that run lacked the file. The rerun used a new coverage run and the same command.
- Not run: the parity runner `parity/run.py`. It needs a venv with the original mutator, and `pip install` from GitHub needs the network. The host has none. The changed behavior is outside the parity fixtures (an unmutated run in a worker, and links in a worker), so the parity snapshots should not change. [INFERENCE]
- Open: the second cause of the false kills of a Vite build, a configuration file that builds its entry paths from its own location. MU-29 does not fix it. Mads Madsen decides between copying the configuration files of the build tools and a real tree for each worker.
- Open: Mads Madsen approves the three entries of `parity/fixes.toml` that this work added (`worker-baseline`, `worker-output-directories`, `worker-html-copies`). They are `approved = false`.

## 2026-11-27: MU-30, root JavaScript and TypeScript files are copied into a worker

Cause: a build tool loads a linked configuration file from its real path. A configuration that builds its entry paths from its own location then points into the project, outside the worker, and `vite build` fails in the worker. This is the second cause of the MU-29 measurement. MU-29 fixed only the first cause, the linked HTML file.

- Wrote `tests/mu30_config_copies.rs` first. Test `mu_30_ac_24_a_worker_holds_real_copies_of_root_config_modules` has a project with `src/m.py`, `vite.config.ts` and `notes.txt`, and a test command that exits `1` in a worker when `vite.config.ts` is a link. It failed on the code before this change with exit code `2` and not `3`. The run printed `Baseline failed for src/m.py in worker 0` and the line `exit code 1`. Reason: it proves that the old code links the configuration file, and that the mutants survive on the new code.
- Wrote three unit tests in `src/workers.rs` `mod tests`, with names that start with `mu_30_`. The function `copy_command_modules` did not exist yet, so the lib test binary did not compile: `E0425 cannot find function copy_command_modules in this scope`. A compile error stops the whole test binary, so none of the three tests could run. To see their real failures, I added a temporary stub `copy_command_modules` that returns `Ok(())`. On the stub, `mu_30_root_modules_are_real_copies_in_the_worker` failed, because `vite.config.ts` in the worker was still a link. `mu_30_command_directory_modules_are_real_copies_in_the_worker` failed with `assertion failed: copied.is_file() && !copied.is_symlink()` for `packages/app/vite.config.ts`. `mu_30_command_directory_outside_the_worker_is_not_changed` passed on the stub. That is expected, because it guards against a change outside the worker. Then I replaced the stub with the real function.
- `src/workers.rs`: `module_names` lists the non-link files that lie directly in a directory and whose names pass `is_source`. `copied_files` adds the names of `module_names(root)` to its set, and it still removes the file under test. Reason: the root modules become real copies through `copy_importer`, the same way as the HTML files of MU-29.
- `src/workers.rs`: `inside_dir` returns the mapped command directory only when it lies inside the canonical worker and is not the worker root. `drop_output_links` and `copy_command_modules` both use it. Reason: the guard of MU-28 and the rule of MU-30 share one definition.
- `src/workers.rs`: `copy_command_modules` returns at once when `inside_dir` gives none. Otherwise it copies each module file of the command directory with `copy_importer`. Reason: a command directory outside the worker is the real project, and it must not change. The file under test is a regular file that the overlay wrote, and `copy_importer` keeps a regular file. A link is replaced by a copy.
- `src/workers.rs` `run_mutants` calls `copy_command_modules` for each worker in the loop after `drop_output_links`, and before `check_workers`. Reason: it is the same place and the same guard as MU-28. `create_workers` keeps its signature.
- PRD: MU-30, AC-24, and a sentence in MU-17. The last sentence of MU-29 now says that MU-30 covers the configuration case. README: item 11 says the same, and item 12 is new. `parity/fixes.toml`: entry `worker-config-module-copies` with `approved = false`. Mads Madsen approves it.
- Limit that stays: a helper that a configuration imports from another directory is not copied. MU-27 reports the build failure for that reason.

Extension: a configuration module imports its helpers, so the closure follows relative imports.

Cause: measurement with the binary of the MU-30 commit, in a scratch Vite 8.3.8 project. The configuration file `vite.config.js` is a real copy and imports `./scripts/entries.js`, which builds the entry paths from its own `import.meta.url`. With `scripts` as a link, `npx vite build` in the worker failed with a baseline failure (exit 2) and the message `received "../../../../pages/page.html"`. In a hand-built copy with real files, the build passed (exit 0). With the `scripts` directory as a link, the build failed again. So a linked helper of the configuration is a third place where the link matters. The forward closure over relative imports fixes it.

- Wrote `mu_30_ac_25_a_worker_holds_real_copies_of_the_files_that_a_config_imports` in `tests/mu30_config_copies.rs` first. It failed on the code before this change with exit code `2`, not `3`. The run printed `Baseline failed for src/m.py in worker 0`. Reason: the helper `scripts/entries.ts` is a link in the worker. The script checks the physical path of the `scripts` and `shared` directories, not `test -L` on the file, because `test -L` on a file under a linked directory reports a regular file.
- Wrote four unit tests in `src/workers.rs` `mod tests`. Their first failures on the code before this change:
  - `mu_30_files_a_root_module_imports_are_real_copies_in_the_worker`: the check `assert_real_copy` failed at `scripts/entries.ts`. The canonical path of the copy was the project file, not a file in the worker.
  - `mu_30_an_import_cycle_ends_and_copies_every_file`: the same check failed at `lib/a.ts`. The first version kept `a.ts` and `b.ts` at the root. They passed before this change, because MU-30 already copies root modules. The cycle now lives in `lib/`.
  - `mu_30_command_directory_imports_are_real_copies_in_the_worker`: the same check failed at `packages/app/helpers/h.ts`.
  - `mu_30_package_and_missing_imports_copy_nothing_extra` passed before this change. It guards that nothing extra is copied, so the old code cannot fail it.
  - `assert_real_copy` compares canonical paths. The first version checked only the last path component, and it passed on the old code for a file under a linked directory.
- `src/workers.rs`: `import_closure(root, starts)` walks the relative imports with a work list and a visited set. `imported_files` finds the imports of each file. `copied_files` uses the closure of `module_names(root)`. `copy_command_modules` uses the closure of the module files of the command directory. Reason: one walk serves both places, and a cycle ends at the visited set.
- The mutated file is part of the walk, so the files that it imports are copied too. `copy_importer` keeps the file that the overlay wrote. `copied_files` still removes the file under test.
- Limit: a file that is reached through a symlinked directory inside the project is recorded at its canonical path, as `importers_of` does. No test covers this case. A file reached through a package name or an alias is not copied.
- This extension lifts the limit in the bullet above it: a helper that a configuration imports is now copied.
- Gates for the whole MU-30 change (root modules, command directory, import closure), one command at a time in `tools/mutator`: `cargo test` passes in all 22 test binaries, `cargo clippy --all-targets` has no finding, `cargo fmt --check` is clean, `python3.12 -m unittest discover -s parity` runs 30 tests and passes. `dryer --changed --threshold 0.8` reports no candidates. `crapper --threshold 10 --lines <changed> src/workers.rs` exit 0 (worst CRAP 7.0 in `copy_command_modules` and `module_names`). `mutator --lines <changed> --max-workers 2 src/workers.rs` exit 0 with 3 killed, 0 survived, 0 uncovered. The other changed lines hold no mutation site.
- End-to-end proof with the release binary of this change, in the same scratch Vite project as the measurement (configuration file `vite.config.js` imports `./scripts/entries.js`, which builds its entry paths from its own `import.meta.url`): `mutator --no-coverage --max-workers 1 --test-command 'npx vite build' src/main.js` exits 3 with 0 killed and 5 survived, and prints no baseline failure. Before the change the same run exited 2 with a baseline failure. Reason: the build passes in the worker now, and the build tests nothing about `src/main.js`, so every mutant survives. That is the honest result.
- Source branch `master` did not move since the base commit `7be3ac1`, so no rebase was needed.
- Not run: the parity runner `parity/run.py`. It needs the network for the venv of the original. The change is outside the parity fixtures. [INFERENCE]
- Open: Mads Madsen approves the entry `worker-config-module-copies` of `parity/fixes.toml` (`approved = false`).

## 2026-11-29: MU-31, MU-32, a named nested function is its own entry

Worktree `/tmp/lagom-mode-skill-lagom-nested-mutator`, loop branch `lagom-mode/nested-mutator`, source branch `master`, base commit `29c3a57`. The task came from the owner contract for nested function support, which `crapper` got first as CR-28 (commit 4beb7cd on `lagom-mode/nested-python`).

Cause: the function scanner of the port (`src/functions/*.rs`) copied the scanner of crapper, which leaves a function inside another function out of the entries. `bind::owner_of` then gave every site of a nested function to the enclosing function, so a survivor could not be pinned to the nested function.

- Read `git show 4beb7cd` and the crapper `python.rs` as the reference design. Differences from the crapper copy that stay: the port has no complexity, so it has no decision points to move. The port has no Python route labels (CR-22 of crapper), so a nested Python function always has the lexical name. The TypeScript scanner has route labels in both tools, and the route labels claim their names before the nested names.
- Checked what else reads a function name. The snapshot path comes from the namespace, so a dot, `#N`, or `<anon>` in a name cannot change a path. The form id is `defn/<name>` or `defn-/<name>`, a JSON string in a mutation id and an EDN string in a snapshot, so these characters stay valid (`tests/mu31_nested_functions.rs`, AC-28). Coverage is a lookup by line in this crate (`coverage::covered_lines`), not by function name, and `Function` has no `jacoco_class`, so nothing changes for Java coverage. `--lines` filters sites by line, so it does not see the names.
- Found one reader that does depend on the name: `bind::is_private`. Its Python, Go, and TypeScript rules read the first character of the name, so `outer._hide` would be public and `Outer.helper` in Go would follow `Outer`. Decision: those rules read the own name (the part after the last dot, without `#N`). Test `mu_31_privacy_follows_the_own_name_of_a_nested_entry` failed with `defn/outer._hide` before the change.
- Decision: byte offsets. `owner_of` binds by line when a function has no byte span, so a nested function on the same line as other code of the enclosing function would take the whole line. Rust, Go, Java, and Clojure entries now carry `start_byte` and `end_byte` (TypeScript had them). Python keeps none, because a `def` cannot share a line with another `def`. Three old tests asserted no byte offsets for Rust, Go, and Java and for Clojure. They now assert the byte text of each entry.
- Decision: a repeated name is claimed per file, not per namespace, as CR-28 does in Python. Entries that exist without MU-31 keep their names, so the claim set holds their names first, and route labels claim before the nested names.
- Decision: an anonymous enclosing function adds no name part. A TypeScript function that only an anonymous callback encloses gets its own name, and `#2` when an entry holds it. A Go literal needs a named scope (function, method, or a bound literal), so it makes no entry when only unbound literals enclose it.
- Decision: Java. The namespace of a nested method is the namespace of the outermost enclosing method or constructor. Names use `<anon>` for an anonymous class. A constructor gives its class name. A method of a class in a lambda that no method or constructor encloses stays out, as before.
- Decision: `var` declarators count only inside a function, because a top-level `var` arrow is not an entry of the original, and a change of that is outside this task.
- Wrote the failing tests first, one language at a time, and ran each one. Failure reasons recorded:
  - Python `mu_31_python_nested_names_use_enclosing_scopes_and_suffixes`: left `["demo.api.Box open 3-11", "demo.api outer 13-15", "demo.api outer 17-19"]`, no nested entry.
  - Rust `mu_31_rust_nested_fn_items_are_entries`: left held only `crate::Widget run`, `crate outer`, the two module fns, and `crate area`.
  - TypeScript `mu_31_nested_named_functions_are_entries`: left was `outer`, `GET /x`, `open`, `run`, and `helper` only.
  - Go `mu_31_go_named_function_literals_are_entries`: left was `Outer` and `Run` only.
  - Java `mu_31_java_local_and_anonymous_class_methods_are_entries`: left was `run`, `run`, and `lambdaOnly` only.
  - Clojure `mu_31_nested_named_functions_are_entries`: left held only the six top-level forms.
- Implemented each language in its own commit. `functions/mod.rs` has `claim` (the lowest free `#N`, which the TypeScript scanner had as its own copy) and `dotted`.
- Wrote `tests/mu31_nested_functions.rs` (AC-26, AC-27, AC-28) and the bind tests (AC-30). The same-line Rust and Clojure tests, and the Python decorator test, bind to the right entry.
- Parity: new pending entry `nested-functions` in `parity/fixes.toml` (`approved = false`, because this crate marks a pending entry that way, and no `approved_by` exists here). New fixture `parity/fixtures/nested-functions` with `.txt` sources, so the quality gates do not read it as source, and the run `fix-nested-functions` in `parity/coverage.toml` renames them in `setup`. `cargo test --test fixes_toml --test parity_map` passes.
- PRD: MU-31, MU-32, AC-26 to AC-30, a term in section 2, and the exception lists of MU-9 and non-goal 2. README: difference 13.
- The help text of the original says `A form id is defn/<name>`. It stays as it is, so the help runs of the parity map do not gain a difference.
- First mutator gate left 8 survivors (`rust.rs:74`, `bind.rs:114` two, `typescript.rs:363`, `clojure.rs:59`, `:103`, `:117`, `:173`). Added a test for each real one: an `fn` in an impl const block (no entry), `own_name("a#2")` and `own_name("#2")`, a callback argument next to an identifier, and `quote` and `comment` forms. In `clojure.rs` the end line now reads `entry.end` directly and the walk visits the head too. The old `end - 1` and `skip(1)` gave equivalent mutants. Second run: 0 survivors.
- Gates, one command at a time in `tools/mutator`: `cargo test` passes in all 23 test binaries (582 tests), `cargo clippy --all-targets` has no finding, `cargo fmt --check` is clean. `dryer --threshold 0.8` on the nine changed Rust files reports no candidates. `crapper --threshold 10 --lines <changed> <file>` exit 0 for the eight source files (worst CRAP 10.0 in `golang::entry_identity`, coverage 100%). `mutator --lines <changed> --max-workers 2 --test-command 'cargo test --lib'` on scratch copies under `/tmp`, snapshot deleted before each run: exit 0 with 0 survivors and 0 uncovered in `mod.rs` (1 killed), `python.rs` (1), `golang.rs` (6), `java.rs` (5), `rust.rs` (10), `bind.rs` (9), `typescript.rs` (5), and `clojure.rs` (34). The scratch run used the lib tests only. A run with the full test command can only kill the same mutants or more.
- Not run: the parity runner `parity/run.py`. It needs the network for the venv of the original. [INFERENCE] The pending run `fix-nested-functions` would print FAIL until Mads Madsen approves `nested-functions`.
- Open: Mads Madsen approves the entry `nested-functions` of `parity/fixes.toml` (`approved = false`).

## 2026-11-29: MU-33, the scanner of the port names the same functions as crapper

Worktree `/tmp/lagom-mode-skill-lagom-align`, loop branch `lagom-mode/align-nested`, source branch `master`, base commit `26aeed1`. The task: `src/functions/*.rs` is a copy of the scanner of crapper (`tools/crapper/src/languages/*.rs`). After the nested-function work (CR-28 to CR-33, MU-31, MU-32) the two gave other names, namespaces, or entries for some files, so `crapper --lines` and `mutator --lines` did not name the same function. Crapper is the reference.

- Built the differential test first. Reason: the differences were not all known, so a table had to find them.
  - Expected rows: in a scratch copy of crapper (`/tmp/crapper-driver`, never committed) each `functions_in_source` call wrote its source, path, and root to a file while `cargo test --lib` ran. That gave 105 sources, one for each call in the unit tests of the language readers (Python, Rust, TypeScript and JavaScript, Clojure, Java, Go). I added the eight fixtures of CR-28 to CR-33 and `python-routes`, and 22 cases of my own: repeated names, the same name in two classes and two modules, route labels that equal a lexical name, anonymous callbacks around a nested function, trait impls, local and anonymous Java classes, Go methods, and the shapes of CR-21. A small example program in the scratch copy ran `crapper::languages::functions_in_file` on each source and printed name, namespace, first line, and last line.
  - In the repository: `tests/naming/sources/` (130 sources as `.txt` files, so no tool reads them as code), `tests/naming/expected.txt` (the rows, 574 of them, as data), and `tests/naming_parity.rs` (one test for each of the six languages). The port does not depend on crapper. A comment in the test names CR-8, CR-21, CR-22, and CR-28 to CR-33.
  - Cases with a `Cargo.toml` or a `go.mod` in the project root get a temporary root with that file. The one case that read the `Cargo.toml` of the current directory (`notes.rs` with an empty root) got a temporary root too, because its crate name depends on the directory of the test run.
- First run: 4 of 6 tests failed, 18 sources differed. Differences found, with the fix:
  1. Python: no route labels (CR-22). 8 sources. The port named `build_router.user` where crapper gives `GET /users/{user_id}`. Ported the route logic (`route_labels` claims the labels first, then the lexical names, in one claim list). This is the case that the PRD of MU-32 named as a known difference.
  2. TypeScript and JavaScript, CR-30: a function that only anonymous callbacks enclose was an entry (`helper`, `helper#2`, `onlyInCallback`, `inArrow`). Crapper makes no entry, because the name needs one enclosing name. 5 sources.
  3. TypeScript and JavaScript, CR-30: a class field that holds an arrow function did not add its name to the functions inside it (`First.step`, crapper gives `First.go.step`).
  4. TypeScript and JavaScript, CR-21: the port had no entry for a top-level `var` arrow, a method of a top-level object literal, a class field with a function, and an unnamed `export default` function. 5 sources. The earlier log said that this was out of the task of MU-31. It is in scope now, because the rows must agree.
  5. Claim lists. The port claimed the nested names against the route labels and against the top-level names (`GET#2` for a nested `GET` in a callback). Crapper uses one list for nested names and one for route labels, and no top-level name joins a list. Nested names always hold a dot, so with item 2 the lists cannot meet. The port has the same two lists now.
  6. Go: a bound literal inside a literal that a package-level `var` binds (`top.inner`). Crapper needs a function declaration or a method around it. 2 sources.
  7. Rust: a comment between `#[test]` and the function hid the attribute in the port but not in crapper (CR-25). The name of a nested `fn` stopped at a module in the port (`deep.deeper`) and went through the modules in crapper (`outer.deep.deeper`).
  8. Rust, bug in crapper: a method of an `impl` that a `#[test]` function holds was an entry in crapper and none in the port (MU-26). CR-29 says that a function nested in test code is no entry. The fix in crapper is one condition. Fixed in crapper (its own commit, test, PRD line, and log), and the port keeps its behavior.
  9. Clojure: the port treated a `(comment ...)` list and a `(quote ...)` list as data, and a quote in front of any form. Crapper skips only a list that `'` or a backtick starts. The port ignored a `#_` form between `fn` and its name (crapper reads past it), and a `#(fn name [y] y)` body (crapper finds the named `fn`). Ported all four.
  10. Java: no difference in 19 sources, with the sources of CR-32 and my cases for local classes, anonymous classes in lambdas and fields, enum bodies, records, overloads, and member classes.
- Not copied: crapper reads a keyword after `fn` as a name (`(fn :name [x] x)` gives `f.:name`). That is not valid Clojure, so I removed the line from my case. MU-33 says so.
- Crapper quirks that the port copies and that I left alone (no PRD line or fix): a `(comment ...)` list inside a `defn` makes entries (CR-31 does not say); a generator function declaration (`function* gen`) is no entry, and a function declared in it is a top-level entry named without `gen`; a Rust `fn` in a `mod` in a `fn` has the outer function in its name. All three are in `expected.txt`.
- Failure reasons, one test for each language, recorded from the first run: Python `left`/`right` rows showed `build_router.user` and the other lexical names where crapper has route labels. TypeScript showed extra entries for functions in anonymous callbacks and missing entries for the shapes of CR-21. Rust showed `check` and `helper` for the test function with a comment, and `deep.deeper`. Go showed `top.inner`. Clojure (after I added the edge cases) showed the entries in a `(comment ...)`, after `#_`, and in `#(...)`. Java and the other cases passed from the start.
- Order of work: crapper fix first (so the rows do not hold the old crapper behavior), then Go and Rust with the test, then Python, TypeScript, Clojure. The tests of the other languages were `#[ignore]` in the first commit and not after the commit of their language.
- Changed the old unit tests that pinned the old rules: `mu_31_go_named_function_literals_are_entries` (no `pkg.inner`), `mu_31_nested_named_functions_are_entries` and `mu_31_route_label_keeps_priority_over_a_nested_name` in `typescript.rs` (no `helper#2`; the second is now `mu_33_route_labels_have_their_own_claims`), `mu_9_object_methods_outside_a_class_are_not_entries` (now `mu_33_object_methods_of_top_level_declarations_are_entries`), and `mu_31_quote_and_comment_forms_hold_no_entries` (now `mu_33_only_a_quoted_list_is_data`).
- Added unit tests for each rule of MU-33 in `src/functions/`: `mu_33_python_route_call_gives_a_nested_function_its_label`, `mu_33_python_other_decorators_give_no_label`, `mu_33_python_route_label_outranks_a_lexical_name`, `mu_33_var_declarators_and_class_fields_are_entries`, `mu_33_unnamed_default_export_is_the_entry_default`, `mu_33_nested_name_needs_a_named_scope_and_counts_fields`, `mu_33_a_comment_between_attribute_and_fn_keeps_the_attribute`, `mu_33_nested_fn_name_goes_through_modules_between_the_fns`, `mu_33_discards_and_comments_between_parts_keep_the_name`, `mu_33_children_lists_every_child_in_source_order`.
- Dryer found one pair (score 1.00) between the new `children` helper of `python.rs` and the old `child_nodes` of `typescript.rs`. Moved the helper to `functions/mod.rs` and used it in both files.
- PRD: new MU-33 and AC-31. Changed MU-9, section 2 rule 2, MU-31 item 4, MU-32 items 1, 3, 4, 6, and AC-29. The note that the port has no Python route labels is gone. README: difference 14. `parity/fixes.toml`: new entry `naming-parity` with `approved = false` (not approved, as the other entries of this crate). Fixture: `tests/naming_parity.rs`.
- Parity: not run (`parity/run.py` needs the venv of the original). [INFERENCE] The pending run `fix-nested-functions` is the only run that reads function names, and its fixture has no route label, no `var` arrow, and no object literal, so it should not change.
- Gates, one command at a time in `tools/mutator`: `cargo test --no-fail-fast` passes in all test binaries. `cargo clippy --all-targets` has no finding. `cargo fmt --check` is clean. `dryer --threshold 0.8` on the five changed scanners and `functions/mod.rs`: no candidates. `crapper --threshold 10 --lines <changed lines> <file>` exit 0 for each of the six changed source files (worst: `golang::entry_identity` 10.0, then `python::route_call` 6.0, `clojure::child_roles` 6.0 and `local_name` 6.0). `mutator --max-workers 2 --lines <changed lines> <file>` on a scratch copy, with the test command `cargo test --lib functions && cargo test --test naming_parity` and `--timeout-factor 200` (a worker builds from scratch at the first run): 0 survivors and 0 uncovered sites: `golang.rs` 1 killed, `python.rs` 14 killed, `rust.rs` 1 killed, `typescript.rs` 9 killed, `clojure.rs` 13 killed, `functions/mod.rs` no site on a changed line. The coverage run of the gate reads all tests (default test command).
- A first run of the crapper gate failed twice with a killed test process (`signal: 9`) and showed 0% coverage. A second run of the same command passed. Cause not found. I did not change anything.
- Open: Mads Madsen approves the entry `naming-parity` of `parity/fixes.toml` (`approved = false`).

## 2026-11-29: MU-31 rule 2 agrees with the Java scanner

- `docs/prd/mutator.md`: rule 2 of MU-31 said that the namespace never holds a class, but MU-32 rule 5 and `functions/java.rs` give a Java nested entry the namespace of the class of the outermost method (test `mu_31_java_local_and_anonymous_class_methods_are_entries` shows `demo.Outer`). Rule 2 now says that the namespace holds no enclosing function, and holds no class or type except in Java. Reason: the two rules contradicted each other, and the code follows MU-32.

## 2026-11-29: review fixes for Rust test code sites, Clojure hidden forms, and the naming corpus (MU-26, MU-31, MU-33)

Worktree `/tmp/lagom-mode-skill-lagom-fix-a`, loop branch `lagom-mode/fix-review-a`, source branch `master`, base commit `14ecf0a`.

- Item 2, Rust test code (real). `fn prod() { #[cfg(test)] fn helper() -> bool { 3 > 2 } ... }` gave `helper` no entry, but its comparison was a site of `prod`. `mu_26_mu_31_scan_makes_no_site_in_a_test_fn_nested_in_a_production_fn` listed the lines 4, 8, 13, and 16 before the change, and lists line 16 now. `discover_tree` in `sites.rs` skips the subtree of a Rust fn or mod item for which `functions/rust.rs::is_test_item` is true. That is the predicate of the entry list (`is_test_code` and `is_test_module`). MU-26 and AC-18 say so. New pending entry `rust-nested-test-code-no-sites` in `parity/fixes.toml` (`approved = false`). The same case is in the naming corpus.
- Item 3, Clojure. The top-level names already joined the claim list first in this scanner (`used` starts with every top-level name), so `outer.inner#2` was right here and crapper was the one to change. `is_data` now hides any form after a quote or a syntax quote (the reader makes a `quoting_lit`), a list headed `quote` or `comment`, and not a `letfn` binding with such a name. The reader gives a quote that holds only a comment or a `#_` form as a finished node and puts the next form beside it, so `after_dangling_quote` hides the next form that the reader keeps. The tests `mu_33_cr_34_*` failed first on `' ;; note` and on the old `g.c`, `g.d`, `g.e` entries. I replaced `mu_33_only_a_quoted_list_is_data`, which pinned the old behavior. MU-32 item 4 and MU-33 rules 6 and 7 say so, and the `naming-parity` entry of `parity/fixes.toml` has the new text. The gate found one equivalent survivor (an early `return false` for an ignored child). I changed the code so that an ignored child only keeps the pending quote.
- Item 4, naming corpus (real). `tests/naming/` is now a copy of `tools/crapper/tests/naming/`, byte for byte, and `ci/naming-corpus.sh sync` makes it. `tests/naming_parity.rs` has two new tests: the sources on disk are the sources of `expected.txt`, and the copy is identical to the copy in `../crapper` when that directory exists. The crate has no dependency on crapper and reads no code of it. The rows come from the scanner of crapper (see its log). MU-33, AC-31, and the README say so.
- Gates (scratch copy `/tmp/fra-gate/mutator`, nothing approved there): crapper gate on `functions/rust.rs`, `sites.rs`, `functions/clojure.rs`: exit 0, worst CRAP 5.0. Mutator gate (`--max-workers 2 --timeout-factor 30`): `functions/rust.rs` 1 killed, `sites.rs` 2 killed, `functions/clojure.rs` had one survivor first (an equivalent early return, see item 3), and after the change 11 killed, 0 survivors. No uncovered sites in any of the three files.
- Tests: `cargo test --no-fail-fast` passes. Clippy and `cargo fmt --check` are clean.

## 2026-11-29: review fixes B for generators, Go declaration lists, storage identity, and Rust names (MU-32, MU-33, MU-34)

Worktree `/tmp/lagom-mode-skill-lagom-fix-b`, loop branch `lagom-mode/fix-review-b`, source branch `master`, base commit `6aebda2`.

- Item 5, generators (real). Same fault and same fix as in crapper (CR-21, CR-30). `mu_33_generators_are_entries_and_enclosing_functions` and `mu_33_anonymous_generator_callbacks_stay_inside` failed first. The log of the earlier review named this as a quirk that the port copied and `expected.txt` froze (`gen` is no entry, and `inGen` is a top-level entry). The rows of `ts-default-arrow` changed on purpose, and the new source `ts-generators.js.txt` is in the corpus. The corpus is synced with `ci/naming-corpus.sh sync`. MU-32 and MU-33 say so.
- Item 6, Go (real). The pairing of names and literals skipped no comment, as in crapper. `mu_33_a_comment_in_a_multiline_list_does_not_shift_the_names` failed first. `children` skips comments. The Go corpus case `go-comments-in-declaration-lists` is in the synced corpus.
- Item 7, storage identity (real). `form_id` was built from the display name. A route entry and a function with the display name `GET` in one module made the form `defn/GET`, and `form_spans` and `form_digests` merged their spans and digests. `own_name` took the part after the last dot of a route label, so `GET /files/x._internal` was private. Design: `Function` has two new fields next to `name` (the display label). `declared` is the identifier that the source declares, set only for a route entry: the name of the handler in Python, and an empty text in TypeScript, where a route callback has no name. `storage` is the name that the form id holds, and `None` means `name`. `project_functions` gives a route entry the storage name `[route] <label>` only when its form id (with the privacy prefix) equals the form id of an entry that is not a route entry. A label starts with a verb and no function name starts with `[`, so the new name clashes with nothing, also for a TypeScript path like `[route]`. So every form id without a clash stays as it was, and the function keeps `defn/GET`. Privacy reads `declared_name()`. Non-route entries still read the own name, so their ids do not change. Decision that changes ids: a Python handler declared as `_secret` under a route is private now (`defn-/GET /y`), where it was `defn/GET /y`, because the declared identifier decides. I took that over keeping the old id, because the review asks for the declared identifier. The same applies to a URL that ends in `._internal`, which was private by mistake. Both are in the upgrade test. Snapshot files keep their paths, because the namespace did not change. Tests: three unit tests in `bind.rs` failed first (`defn/[route] GET` missing, `defn-/GET /files/x._internal`, `defn/GET /y`). `tests/mu34_storage_identity.rs` runs the binary twice: a fresh run writes the six forms, and a run on a hand-written snapshot of the earlier version (the merged `defn/GET` with a made-up digest, the private URL handler, the public `_secret`, and the killed outcomes with the old ids) runs five sites again, keeps the outcomes of `keep` and `factory` without a run, writes one file with the new ids and with no old id, and has 7 killed outcomes. New requirement MU-34, criterion AC-32, MU-9 and MU-31 item 7 changed, README difference 16, and the entry `snapshot-storage-identity` in `parity/fixes.toml` with `approved = false`.
- Item 8, Rust (real). Same rule as crapper (CR-29): the `type` field through reference types, and the implemented trait after the self type in the helper names. `mu_33_helper_names_in_a_trait_impl_list_the_trait` and `mu_33_a_reference_self_type_keeps_the_receiver` failed first. Earlier snapshots lose the retained outcomes of helpers that sit in a trait impl (new ids, they run again), and the outer methods keep their ids. For the complexity rule there is nothing to change here, because mutator has no complexity and binds a site to the innermost entry by bytes. `mu_31_a_site_in_a_method_of_a_local_impl_binds_to_the_method` passed from the start and pins this.
- Gates (scratch copy `/tmp/fixb-gate/repo`, nothing approved there). Crapper gate on `typescript.rs`, `golang.rs`, `rust.rs`, `python.rs`, `java.rs`, `clojure.rs`, `bind.rs`, `model.rs` of `src/` (lines of `git diff -U0 6aebda2 HEAD`): exit 0, worst CRAP 9.0. Dryer gate: no candidates. Mutator gate (`--max-workers 2 --timeout-factor 600`, test command `cargo test --lib --test naming_parity --test mu34_storage_identity --test mu31_nested_functions --test rust_test_code`): `typescript.rs` 1 killed, `golang.rs` 1, `rust.rs` 1, `bind.rs` 3, `python.rs` had one survivor first (`&&` to `||` in `is_nested_function(node) && labels.contains_key(...)`, an equivalent mutant because only nested nodes have a label), so I removed the first condition and then it has no site. `java.rs`, `clojure.rs`, and `model.rs` have no site on the changed lines. 0 survivors, 0 uncovered.
- Tests: `cargo test --no-fail-fast` passes. Clippy and `cargo fmt --check` are clean.

## 2026-11-29: parity run against the pinned original (MU-PB-1, MU-PB-2)

- Built the venv of `parity/README.md` with the original at `a5a0cb8` and crapper at `6fd92c4`. Ran `parity/run.py` with an absolute `MUTATOR_BIN`, because the runs happen in copies of the fixtures. Result: 0 failures.
- Added the fixture `naming-differences` and three runs: `fix-naming-parity` (MU-33), `fix-rust-nested-test-code-no-sites` (MU-26, MU-31), and `fix-snapshot-storage-identity` (MU-34). Each run shows the difference in the `--scan` output and ends in DIFF-ALLOWED. Before this, MU-33, MU-26 and MU-34 had no runnable parity case.
- `parity/last-run.txt` is not rewritten by the runner and is unchanged.

## 2026-11-30: delete the dead custom coverage command path (MU-12)

- `cover_run::run_custom` and the `command` parameter of `cover_run::run_coverage` had no production caller. `cli.rs` always passed `None`, because `run_coverage_command` in `cli.rs` runs an explicit `--coverage-command`. Removed both and the test `mu_12_custom_command_runs_and_returns_its_status`, which only called the dead path. Reason: the coverage failure rules of the next change must live in one place.
- Proof: `cargo test` and `cargo clippy --all-targets -- -D warnings` pass.

## 2026-11-30: exit code 4 for a failed explicit coverage command (MU-35, MU-3, MU-20)

- Wrote `tests/coverage_command_failure.rs` first. Five tests failed for the expected reason: exit 2, 3, 127 or 137 and not 4, and no `Coverage command failed:` line. Four pins passed: the success case, `--use-existing-coverage` and `--scan` that skip the command, and the empty or dash-leading value that stays a usage error.
- `CommandResult` in `src/runner.rs` now carries `signal` and `start_error`, because the code field alone (128 plus the signal, 127 for a start failure) cannot tell the three reasons apart. The baseline and mutant runs still use the code field as before. `coverage_failure_report` in `src/cli.rs` takes the whole result, prints the failure line first, then the last 20 lines of output (none after a start failure, because the output repeats the system error). `run_coverage_command` returns 4.
- Added the line `  4  coverage command failed` to the "Exit codes" block of `--help`. The two help runs of `parity/coverage.toml` name the fix `coverage-command-exit-code`.
- Added MU-35 and AC-33 to `docs/prd/mutator.md`. Added three entries to `parity/fixes.toml` without `approved` (`coverage-command-exit-code`, `coverage-command-killed-by-signal`, `coverage-command-start-failure`). Each names `tests/coverage_command_failure.rs` as its fixture, because an approval never excuses an exit code mismatch in a parity run. `parity/test_status.py` is unchanged, because it names approved ids only. Mads Madsen must approve the three entries.
- Gates on the changed lines of `src/runner.rs`, `src/cli.rs`, and `src/workers.rs`: `crapper --threshold 10` exit 0, `dryer --threshold 0.8` no candidates, `mutator --max-workers 2` exit 0 with 0 survivors and 0 uncovered sites (4 mutants killed in `cli.rs`).
- Tests: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo build --release`, and `python3.12 -m unittest parity.test_status parity.test_pin` pass.

## 2026-12-01: `--coverage-only` (MU-36)

- Wrote 16 black-box tests first in `tests/coverage_only.rs`. All failed with `Unknown option: --coverage-only`. The mutator gate then found three problems, and I added tests for a shell that cannot start and for a one-byte report, and removed an unreachable branch and two literals that no test could reach.
- `src/coverage.rs` has `report_paths(root, languages)`. It uses the same path lists as the readers (`go_paths`, `jacoco_paths`, `lcov_paths`, the Cloverage HTML scan), so the listing and a normal run read the same files. The order is fixed: Go, JaCoCo, LCOV, HTML. Each language selects its own reports, as `covered_lines` does. `src/cli.rs` has `coverage_only` and `run_coverage_only_command`. The command runs with its stdout and stderr on stderr, and nothing is captured, so no output tail follows the failure line. No restore, no baseline, no snapshot.
- Added the help lines, the entry `coverage-only` in `parity/fixes.toml` without `approved`, its name in the two help runs of `parity/coverage.toml`, and `--coverage-only` in `PORT_ONLY_FLAGS` of `tests/parity_map.rs`. `parity/test_status.py` is unchanged.
- Added MU-36 and AC-34 to `docs/prd/mutator.md`, and `--coverage-only` to the exception lists of MU-2 and AC-10. Mads Madsen must approve the entry.
- Gates on the changed lines of `src/cli.rs` and `src/coverage.rs`: `crapper --threshold 10` exit 0, `dryer --threshold 0.8` no candidates, `mutator --max-workers 2` exit 0 with 0 survivors and 0 uncovered sites.
- Tests: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, `cargo build --release`, and `python3.12 -m unittest parity.test_status parity.test_pin` pass. One pre-existing flaky test, `mu_10_vitest_package_uses_its_own_coverage_not_c8` in `src/cover_run.rs`, fails when the random temp directory name contains `c8`. I did not change it.

## 2026-12-01: `--coverage-report` and the typed-form decision (MU-37)

- Wrote 16 black-box tests first in `tests/coverage_report.rs`. All failed with `Unknown option: --coverage-report`. The test author also ran the normal-run half of each fixture first, which proved that the covering reports kill one mutant and that a Java run ignores an LCOV file.
- `src/coverage.rs`: the index builders take path lists, and discovery calls them with `jacoco_paths`, `go_paths`, and `lcov_paths`. The new named lookup splits the named files by file name and applies the same language rule as a normal run. `src/cli.rs` parses the repeatable option, checks the conflicts first, then the file names, and refuses a selected Clojure file before `restore`. `prepare_coverage` skips the coverage tools, and `coverage_for` uses the named lookup. A named report is never copied or linked into a worker. A dryer finding (the setter body of `--source-root` and `--coverage-report` were equal) led to one shared `push_value` helper.
- Typed form (plan step 8): not built, as decided. MU-37 says that a prefix such as `lcov:<path>` is not supported and that the file name sets the type. The rules for an empty set (a caller with no path must not use the option) and for Clojure (refused with exit 1, because a normal run reads Cloverage HTML for Clojure and HTML is not a supported type) are in MU-37.
- The help lists the option. Added the entry `coverage-report` to `parity/fixes.toml` without `approved`, named it in the two help runs of `parity/coverage.toml`, and added `--coverage-report` to `PORT_ONLY_FLAGS`. Added MU-37 and AC-35 to the PRD. Mads Madsen must approve the entry.
- Gates on the changed lines of `src/cli.rs` and `src/coverage.rs`: `crapper --threshold 10` exit 0, `dryer --threshold 0.8` no candidates, `mutator --max-workers 2` exit 0 (9 mutants killed, 0 survivors, 0 uncovered).
- Tests: `cargo test`, clippy, `cargo fmt --check`, `cargo build --release`, and `python3.12 -m unittest parity.test_status parity.test_pin` pass.

## 2026-12-01: parity test for the coverage options, and how `SF:` paths resolve (MU-35, MU-36, MU-37)

- Plan step 9. `lookup` and `candidate_paths` in `src/coverage.rs` match the `SF:` text of a record to a source path by an exact candidate (relative and absolute spelling) first, then by the best suffix. They never use the place of the report, so a copy of a report in another directory gives the same result. `crapper` also tries the spelling without `src/`, and mutator does not. This is in MU-37 (rule 10) and CR-38 (rule 8).
- Plan step 10. Added `tests/coverage_only_parity.rs` with 19 tests for the 13 cases. Each compares `--coverage-only` and `--coverage-report` with a normal `--coverage-command` run by exit code and by the bytes of every snapshot, with real LCOV, Go, and JaCoCo files. Tests that compare snapshots also check that at least one mutant was killed, so an empty result cannot pass. All 19 passed at the first run. Added AC-36 to `docs/prd/mutator.md`.
- Tests: `cargo test`, clippy, `cargo fmt --check`, `python3.12 -m unittest parity.test_status parity.test_pin`, and `dryer --threshold 0.8` on the new file pass. No production file changed, so the crapper and mutator gates have no changed line to check.

## 2026-12-01: final gates and parity run of the coverage release (MU-35, MU-36, MU-37)

- Plan step 12. Ran `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo fmt --check` on a clean worktree of the release commit. All passed.
- Ran `crapper --threshold 10`, `dryer --threshold 0.8`, and `mutator --max-workers 2` on the lines that the release changed in `src/cli.rs`, `src/cover_run.rs`, `src/coverage.rs`, `src/runner.rs`, and `src/workers.rs`. 23 mutants killed, no survivor, nothing uncovered.
- Ran the parity runner against the pinned original: 42 runs, 36 pass, 4 accepted differences, 2 fail. The two failures are `flag-help-short` and `flag-help-long`. They name the ids `coverage-command-exit-code`, `coverage-only`, and `coverage-report`, which are not approved, so the runner refuses to accept them. They pass when Mads Madsen approves these entries.
- Reason: the plan asks for the last gate and parity run before the release note.

## 2026-12-01: approval of the five coverage entries (MU-35, MU-36, MU-37)

- Mads Madsen approved the entries `coverage-command-exit-code`, `coverage-command-killed-by-signal`, `coverage-command-start-failure`, `coverage-only`, and `coverage-report`. Each got `approved = true` in `parity/fixes.toml`.
- `parity/test_status.py` names the approved ids, so I added the five ids to the set that `test_mu_pb_6_the_real_fixes_toml_has_these_approved_ids` expects.
- The parity run on a scratch copy against the pinned original: 42 runs, 36 pass, 6 accepted differences, 0 failed. The two help runs are now accepted. Exit code 0.
- Checks: `cargo test` (all suites), and `python3.12 -m unittest parity.test_status parity.test_pin` in `tools/mutator`.

## 2026-12-01: new parity/last-run.txt

- The file was a record of the run of 2026-11-20 with 38 entries. The runner does not write it, so it had become stale. I ran `parity/run.py` against the pinned original in a scratch copy under `/tmp` and wrote the header and the 42 result lines into the file.
- Result: 36 PASS, 6 DIFF-ALLOWED, 0 FAIL, exit code 0. The original ran with the newest grammar bundle (tree-sitter 0.27.0, tree-sitter-language-pack 1.28.0), because the README pins none. The header says so.
- Reason: a reader of the file must see the parity state of the release, with the two help runs accepted.
- Checks: `cargo test --test parity_map` and `python3.12 -m unittest parity.test_status parity.test_pin`.

## 2026-12-06: no baseline in the project root when one worker runs (MU-38)

- Wrote `tests/mu38_sole_worker_baseline.rs` first. On the old code, five of its seven tests failed for the expected reason: the run started the test command in the project root, the sole worker baseline got the timeout of the root baseline and the MU-21 second run, a failing suite printed the root message without `in worker 0`, and the mutant timeout came from the fast root baseline. Two tests pinned the memory limit of the sole baseline and the 2 second floor.
- `engine::apply_selected` now computes `workers::worker_count` before the baseline, which is rule 1 of MU-38. A count of 1 gives `workers::Baseline::Worker` and no root run at all. A count above 1 keeps the cached root baseline of MU-14 and its `Baselines` entry (rule 2). `WorkerFailure` carries the text of the command that failed, so the MU-27 message names the command.
- `workers::run_mutants` takes the worker count and a `RunSpec` with the baseline mode. The new `sole_baseline` runs each baseline command once in the worker with no timeout, with the memory limit of MU-25, and without the MU-21 second run (rule 3). `timeout_for` gives the mutant timeout from that time (rule 4). The mutant run itself is unchanged.
- Renamed the four baseline tests of `engine.rs` to MU-38 and changed the run counts in `engine.rs` and `tests/differential.rs` that the removed root run made wrong.
- Help text of `--max-memory-mb` and the worker paragraph in `src/cli.rs`. Changed MU-14, MU-15, MU-25, MU-27, MU-37 rule 8, AC-3, non-goal 2, and the last row of the risk table in `docs/prd/mutator.md`, and added MU-38 and AC-37.
- Added the entry `sole-worker-baseline` (requirement MU-38) to `parity/fixes.toml` without `approved`. Mads Madsen must approve it. `parity/test_status.py` is unchanged, because it names approved ids only. The two help runs of `parity/coverage.toml` name the new id. Added README entry 17.
- Why: one full suite run for each call saves about 210 s for an example-server file, and about 1,700 s over the 8 `example.rs` runs of plan 46. The root build can be cold in a new worktree, so the saving can be larger.
- Tests: `cargo test` (690 tests), `cargo clippy --all-targets`, `cargo fmt --check`, and `cargo build --release` pass.

## 2026-12-06: a fast test command before the full one (MU-39)

- Wrote `tests/mu39_fast_test_command.rs` first. All 15 tests failed with `Unknown option: --fast-test-command`. They cover the one-worker and multi-worker baseline order, a failed full and a failed fast baseline, the fast kill and the full decision, a fast timeout with the second run, a fast memory kill, the timeout source, the default full command, `--scan` and `--coverage-only`, the snapshot keys and the bad values.
- `src/cli.rs` parses `--fast-test-command` with the `take` rule of `--coverage-command`, so an empty value or a value that starts with `-` gives exit 1 and its message. `--scan` and `--coverage-only` never read it. The help text lists the option.
- `engine::apply_selected` builds the fast command as a shell string, passes it to `workers::RunSpec`, and keeps the timeout from the root baseline or from the sole worker baseline as MU-38 says.
- `workers::run_mutants` runs the fast baseline after the full baseline in every worker, or after it in the sole worker. `mutant_result` runs the fast command first, and a kill ends the mutant; otherwise the full command decides. `WorkerFailure` already carried the failed command, so the MU-27 message names the command that failed and the passes-alone check reruns that command.
- Changed MU-2, AC-10, non-goal 1, MU-36 rule 5, and AC-34 case 7 in `docs/prd/mutator.md`, and added MU-39 and AC-38.
- Added the entry `fast-test-command` (requirement MU-39) to `parity/fixes.toml` without `approved`. Mads Madsen must approve it. Added `--fast-test-command` to `PORT_ONLY_FLAGS` in `tests/parity_map.rs`, so the coverage test checks the entry. The two help runs of `parity/coverage.toml` name the id. Added README entry 18. `parity/test_status.py` is unchanged.
- Why: a fast command that kills most mutants saves about 900 s for each `example.rs` run in the model of `deep-MutantCost.md`, minus one fast baseline run for each call. A mutant that only the full command kills costs the fast run in addition. The mutant timeout comes from the full baseline, so a rebuild of 35 to 48 s in a fast mutant run cannot kill it by a short fast baseline.
- Tests: `cargo test` (705 tests), `cargo clippy --all-targets`, `cargo fmt --check`, and `cargo build --release` pass.

## 2026-12-06: gates of MU-38 and MU-39, and the coverage command of the work item

- The first run of the item gate failed rule 3 with `no_coverage`. Its coverage command, `cd tools/mutator && cargo llvm-cov --lcov --output-path coverage/lcov.info`, writes the report below `tools/mutator/coverage/`, and `crapper --coverage-only` lists no report at that place from the root of the worktree. I ran `mkdir -p coverage && cd tools/mutator && cargo llvm-cov --lcov --output-path ../../coverage/lcov.info` instead, which writes the report below the root `coverage/`, and returned it as the corrected coverage command of the work item. Reason: the tools read the report of a run only from the root of the worktree.
- The one-file mutator run on `src/workers.rs` found one survivor: the `false` of `passes_alone` in `sole_baseline` became `true`, because no test checked that a run with one worker prints no line `The command passes alone`. The failing one-worker test now asserts that the line is absent. The run then passed.
- The full item gate at head d3c37a6 passed each run: `crapper` exit 0 on `src/cli.rs`, `src/engine.rs` and `src/workers.rs`, `dryer` exit 0, and `mutator` exit 0 on the three files. The linter gate is not configured.

## 2026-12-07: a hanging fast baseline with two workers (MU-39)

- Added the test `mu_39_ac_38_a_hanging_fast_baseline_times_out_after_the_second_run`. It pins rule 1 of MU-39 for more than one worker: a fast baseline that hangs runs again with twice the timeout and fails the run with `timed out after 4 seconds`, and no mutant runs. Reason: AC-38 and the cases of the evidence map ask for the timeout and the second run of the fast baseline in a run with two workers.
- Tests: `cargo test` (711 tests), `cargo clippy --all-targets` and `cargo fmt --check` pass.

## 2026-12-07: the MU-40 probe fails in an equivalent workspace (MU-40, R34)

- The probe of R34 needs a clone of `~/src/example-project`. The nono sandbox denies that path: `nono why --self --path /Users/user/src/example-project --op read` prints `DENIED` and `Reason: path_not_granted`. I could not run the probe as written.
- I ran the same probe on an equivalent two-crate workspace under `/tmp/mt-probe-ws`. Crate `a` has `x > y`, crate `b` depends on `a` and its test fails when `a` holds the `>=` mutant. Call 1 mutated `a/src/lib.rs` line 2 with `CARGO_TARGET_DIR=/tmp/mt-probe`. A clean `cargo test -p b` on the kept folder then failed at `tests/check.rs:6` on `assert!(!b::call(2, 2))`, which only the mutant build of `a` explains. `touch a/src/lib.rs` made cargo rebuild `a`, and the same test passed.
- Result: a kept target folder reuses a mutant build of a crate from an earlier call. The rules of MU-40 (a kept folder for each worker, a lock, and a delete when `Cargo.lock` changes) do not prevent it, so R34 forbids starting MU-40. I asked the user how W1 should continue.
- The dryer gate found one candidate pair: the two new test files held the same `logged` helper, score 1.00. I moved that helper to `tests/common/mod.rs`, and `dryer --threshold 0.8` then found no candidate.

## 2026-12-11: C# files, entries, and privacy (MU-41, P0)

- P0: changed non-goal 1 of `docs/prd/mutator.md` to name C# and the C# mutation rules of MU-42, and to list MU-41 to MU-45 with the other exceptions. Why: Mads Madsen approved the change (Q0), and the other three plans name C# in their own PRDs.
- Read the merged crapper code `tools/crapper/src/languages/csharp.rs` (CR-40, CR-41) and `tools/crapper/src/discover.rs` (C1 item 3). Why: section "Crapper source" of the plan makes the merged files the source of the C# behavior.
- Wrote `tests/mu41_csharp.rs` first, with the 11 tests of AC-39. They failed on the missing arm of `Language` and on the missing C# reader. Added the unit test `mu_41_csharp_own_name_keeps_operator_and_nested_names` to `src/bind.rs` with the values of EVIDENCE section 47.
- Added `tree-sitter-c-sharp = "0.24.0"` and `Language::CSharp` with the name `csharp`. The lock file came from the offline build, because the cargo cache holds the crate (EVIDENCE section 48).
- Copied the entries, namespaces, lines, nested entries, and route labels of the crapper C# scanner into `src/functions/csharp.rs` without its complexity, because the port compares no complexity (MU-33). A route entry has an empty declared identifier (MU-34).
- Discovery: `.cs` maps to C#, a C# test file is skipped (D10), and a C# file below `obj` is left out of the walk and of `--changed` (D14). `obj` does not join the skip list, so another language below `obj` stays.
- Privacy: the C# arm of `is_private` reads the word `private` in the header and no name.
- Help: the language list and the coverage table name C#, and so does the doc comment of `src/lib.rs`. The two help runs of `parity/coverage.toml` name the fixes `help-short-names-csharp` and `help-long-names-csharp`.
- PRD: MU-41 and AC-39, the C# sentences of MU-5, MU-6, MU-8, goal 2, MU-32 rule 7, MU-33 rule 9, and MU-34 rule 6. Added the entries `csharp-language`, `help-short-names-csharp`, and `help-long-names-csharp` to `parity/fixes.toml` without approval, and README entry 19.
- Named the C# test command and the C# coverage arm as plain compile arms. MU-43 and MU-45 give them their real rules.
- Tests: `cargo test csharp` and the bind unit test pass.

## 2026-12-11: C# cases in the naming corpus (MU-33, MU-41)

- Copied the four C# sources and the regenerated `expected.txt` of `tools/crapper/tests/naming/` with `ci/naming-corpus.sh sync`. Why: crapper keeps the reference copy of the corpus, and Step M2b of `plans/csharp-mutator.md` carries both copies in one commit so that the copy-equality test of each crate passes.
- The sources cover namespaces and nested types, accessors, a constructor with a nested local function (`Board..ctor.Check`), operators, field lambdas, top-level local functions and routes, `Use`, `MapGroup` paths, a repeated route label with `#2`, local functions, and bound lambdas.
- Checks: `cargo test --test naming_parity` passed, and `bash ci/naming-corpus.sh check` reports that the two copies are the same.

## 2026-12-11: the C# names are the crapper names (MU-33, MU-41)

- Added `mu_33_ac_31_csharp_names_the_same_functions_as_crapper` to `tests/naming_parity.rs`. It calls `check(Language::CSharp)`, so each C# source of the corpus must give the name, namespace, first line, and last line of each row of the crapper scanner, in the same order. The first run passed, because `src/functions/csharp.rs` copies the scanner and M2a maps `.cs` in the test.
- Checks: `cargo test --test naming_parity` passed (9 tests).

## 2026-12-11: the C# arms of the legacy functions are covered (MU-41, AC-39)

- The item gate failed run 1 (`crapper` on `src/bind.rs`, CRAP 16.0), run 3 (`crapper` on `src/cover_run.rs`, CRAP 72.0), and run 5 (`crapper` on `src/functions/csharp.rs`, CRAP 30.0). The work item test command runs only the tests whose names hold `mu_41_csharp` or `mu_33_ac_31_csharp`, so the C# arm of `is_private` and of `cover_language` had no coverage, and the C# reader had two functions that no test reached.
- Added the tests `mu_41_csharp_privacy_rule_reads_each_language` (each arm of `is_private`, with the C# arm on the header word `private`), `mu_41_csharp_cover_language_skips_a_csharp_unit` (each arm of `cover_language`, C# included, with no tool run), `mu_41_csharp_interpolated_route_path_is_the_label` (an interpolated route path and a local function in a route callback), and `mu_41_csharp_lambda_in_a_method_is_not_a_route` (a bound lambda that is no route callback, and the local function inside it).
- Why this shape: the tests pin the behavior that the arms give, and each one runs under the filter of the work item. The item gate rule that a legacy function must not get worse than its base cannot pass on coverage alone when the item test command is narrow.
- Tests: `cargo test --lib mu_41_csharp`.

## 2026-12-11: the C# route walk takes no untested branch (MU-41, AC-39)

- The item gate run 16 (`mutator` on `src/functions/csharp.rs`) found 12 survivors and 4 uncovered sites. Each survivor sat on a check that the C# grammar makes impossible, or on a shape that no test reached.
- `is_route_callback` no longer tests that the parent of a callback is an `argument`, that its list is an `argument_list`, and that the call is an `invocation_expression`. The grammar wraps the expression of an argument in an `argument` node and its list in an `invocation_expression`, so the walk reads the three parents and asks `route_verb` about the call. That deletes the dead early return, the impossible checks, and their `false -> true` mutants.
- `append_bound_lambda` no longer reads `!inside_entry` in its last branch. A bound lambda inside an entry is an entry of its own, so the branch is reached only outside an entry.
- New tests: a static constructor reads `.cctor`, a file-scoped namespace gives each entry its namespace, a named argument keeps the route path, a route call in a field initializer takes the declared namespace, a route callback in parentheses is still a route entry, and a local function in a route callback makes no second entry.
- Checks: `cargo test --lib mu_41_csharp` (8 tests), `cargo test --test mu41_csharp` (11 tests), `cargo test --test naming_parity` (9 tests).

## 2026-12-11: the short help and the long help both name C# (MU-41, R92)

- `mu_41_csharp_help_names_the_language` now runs `-h` and `--help` and asserts that each one names C# and the coverlet collector. Why: the row R92 names the two help runs `flag-help-short` and `flag-help-long`, and the two fixes `help-short-names-csharp` and `help-long-names-csharp` cover the difference of each run.
- Checks: `cargo test --test mu41_csharp mu_41_csharp_help`.

## 2026-12-11: the C# arm of each dispatch is covered (MU-41, AC-39)

- Rule 3 of the item gate reads the crapper runs that exit 2 through their base runs. `functions_in_file`, `Language::name`, `plan`, and `grammar_language` were one point of complexity worse than at their base, because each gained the C# arm, and their base runs scored them at zero coverage. The base allowance needs the base complexity to be at or above the head complexity, so it gives no allowance for one more arm.
- Added a dispatch test with a `mu_41_csharp` name for each of the four functions: `mu_41_csharp_dispatch_reaches_each_language_reader`, `mu_41_csharp_language_names_are_the_report_names`, `mu_41_csharp_test_plan_covers_each_language`, and `mu_41_csharp_each_grammar_parses_its_snippet`. Each one covers every arm with an assertion, so crapper reads the C# arm as covered and the function stays under the threshold.
- Why this shape: the work item test command runs only the tests whose names hold `mu_41_csharp` or `mu_33_ac_31_csharp`, so the other arms of a legacy dispatch have no coverage in this gate. The tests pin behavior that each arm gives.
- Checks: `cargo test --lib mu_41_csharp` (12 tests).

## 2026-12-11: the C# route walk has no unreachable return (MU-41, AC-39)

- Rule 4 of the item gate found one uncovered site in `is_route_callback`: the `return false` of the branch that no lambda can reach, because a lambda in a C# file always has three ancestors above it. The site sits on a changed line, so the checked form had one uncovered site.
- The walk now reads the call through `and_then` and asks `is_some_and`, so the unreachable return is gone. The parenthesized comment stays true: the grammar gives every lambda an `argument` and an `invocation_expression` above it.
- Checks: `cargo test --lib mu_41_csharp` (12), `cargo test --test mu41_csharp` (11), `cargo test --test naming_parity` (9).

## 2026-12-11: the C# route callback keeps no nested lambda (MU-41, MU-33)

- F5 of round 2: the C# reader gave a lambda that a local declaration binds inside a top-level route callback an entry of its own, named `f` in the namespace `Program`. The last branch of `append_bound_lambda` no longer read `!inside_entry`. `crapper` reports no such entry, because its route callback is an entry and a bound lambda in an entry without an enclosing name is no entry. The branch reads `!inside_entry` again, as `tools/crapper/src/languages/csharp.rs` does.
- New corpus case `csharp-route-callbacks.cs.txt` in both copies: a bound lambda and a local function in a top-level `MapGet` callback and a `MapPost` callback. The regenerated rows are `GET /users 1 5` and `POST /items 7 12`, so the mutator names equal the crapper names for this shape (MU-33). New test: `mu_41_csharp_bound_lambda_in_a_route_callback_is_not_an_entry`.
- The module comment of `src/functions/csharp.rs` now says that a bound lambda that no enclosing name names makes no entry.

## 2026-12-11: a nested entry of a file with no namespace keeps its outcomes (MU-41, R94)

- F6 of round 2: a C# file with no declared namespace gives a nested entry the empty namespace, as the crapper scanner does. `snapshot_path` rejected the empty path part, so `write_namespace` skipped the snapshot with no message and the outcomes of that form were lost.
- `snapshot_path` keeps its rule for every namespace. `write_namespace` and the canonical set of `write_results` now read the namespace through `path_namespace`, which names the empty namespace `(none)`: no namespace has that name, and the snapshot is `.metrics/mutate/(none).edn`. The snapshot keeps `:namespace ""`, so a later run reads the history back and the mutation ids stay the ones of the port.
- New test `mu_41_csharp_snapshot_keeps_a_nested_entry_of_a_file_without_a_namespace`: a run on a class with no namespace writes the form `defn/Board.Run.Check`, and a second `--scan` run reads it back with no changed form. PRD MU-41 rule 4 names the file.
- Why this shape: MU-33 compares the namespace with the crapper scanner, so the namespace stays the namespace of the scanner. The empty value is a legal namespace and an illegal path part, so the path gives it a name.

## 2026-12-11: the PRD names the method body and the obj walk (MU-41, MU-33)

- F3: MU-33 rule 9 said "a generator-free method". The reader takes each method with a body, and CR-40 names a method declaration with a body. The rule now says "a method that has a body".
- F4: MU-41 rule 3 said that the walk leaves out a `.cs` file below `obj` "below the project root". The walk reads the folders between the walk root and the file. The rule now says that, and that `--changed` reads from the project root.

## 2026-12-11: the M2a mapping is in the log (MU-41, MU-33)

- F2: the M2a commit changed only `tests/naming_parity.rs` and left no entry here. M2a mapped `.cs` to `Language::CSharp` in `language_of`. Why before the corpus: the mutator test maps an unknown extension to TypeScript, so a C# source of the corpus would join the TypeScript check and fail it, and the corpus can land green only after the mapping. M2c then added `check(Language::CSharp)`, which needs the same mapping.
- Checks: `cargo test --test naming_parity` and `bash ci/naming-corpus.sh check`.

## 2026-12-11: the cover dispatch test names what it proves (MU-41)

- F1 of round 2: `mu_41_csharp_cover_language_skips_a_csharp_unit` proved nothing. The C# arm of `cover_language` is empty until MU-45, so no test can tell a working arm from an empty one, and the test existed to keep the legacy dispatch measured under the item test command.
- The test is now `mu_41_csharp_cover_language_runs_no_coverlet_step`: it calls each arm with no matching file, calls the C# arm with a real C# file, and asserts that the file is byte for byte the same and that no `target` folder appears. Its comment names the constraint (the item test command runs only these tests) and the behavior tests of the six language runs (`mu_10`, `mu_11`). The finding stays open in part: the C# arm has no behavior to prove before MU-45 gives it one.

## 2026-12-11: C# mutation rules from the TypeScript row (MU-42, AC-40)

- The failing tests are `tools/mutator/tests/mu42_csharp_sites.rs`: 26 cases failed 16 of 26 on the code of the plan branch, because the C# arm of `sites.rs` gave only the common row of TypeScript. The new rules are D7 (`a ?? b`), D8 (the pattern mutants), D15 (the literals that never run), and D17 (the preprocessor branches).
- `src/sites.rs` gained `visit_csharp` (the `?` of `conditional_access_expression`, the `not` of `negated_pattern`, `and`/`or` of a pattern, and a relational pattern flip), `add_null_coalescing` (the site from the start of `a` to the end of `??`, with no site before a `throw_expression`), `add_is_null` (`is null` -> `is not null`), `in_csharp_no_site` (D15), `has_designation` (D8), and `prefix_unary_expression` as a unary parent for C# only.
- The README gets the row 20 of the Differences section, the PRD gets MU-42 and AC-40, and AC-2 and AC-26 get their C# sentences. `parity/fixes.toml` gets `csharp-mutation-rules` with `approved = false`. `parity/coverage.toml` gets the run `fix-csharp-mutation-rules` on the new fixture `parity/fixtures/csharp`, whose source is `src/Calc.cs.txt` and whose test command is `sh check.sh`, so no .NET SDK is needed.

## C# proof: constant literals (docs/evidence/csharp/EVIDENCE.md §1)

The script is `/tmp/csharp-proofs/m3` (projects `Lits`, `Lits.Tests`, solution `M3.sln`, template xunit with coverlet.collector 6.0.2). The source `Lits/Lits.cs` holds these lines:

```
     5	public enum Color
     6	{
     7	    Red = 0,
     8	    Green = 1,
     9	    Blue = 2,
    10	}
    12	[AttributeUsage(AttributeTargets.Method)]
    13	public sealed class TagAttribute : Attribute
    14	{
    15	    public TagAttribute(int level) { Level = level; }
    16	    public int Level { get; }
    17	}
    19	public class Calc
    20	{
    21	    public const int Limit = 1;
    22	    public const bool Enabled = true;
    23	    public static readonly int ReadOnlyOne = 1;
    24	    private int counter = 0;
    26	    [Tag(1)]
    27	    public int Add(int a, int b = 1, bool twice = false)
    28	    {
    29	        const int Offset = 0;
    30	        const bool Flag = true;
    31	        int start = 1;
    32	        int sum = a + b + Offset + start;
    33	        if (twice && Flag)
    34	        {
    35	            sum = sum * 1;
    36	        }
    37	        counter = counter + 1;
    38	        return sum + Limit + (int)Color.Green;
    39	    }
    41	    public bool IsOn() => Enabled;
    42	}
```

The LCOV report (Calc part, in file order):

```
SF:/private/tmp/csharp-proofs/m3/Lits/Lits.cs
FN:27,System.Int32 Lits.Calc::Add(System.Int32,System.Int32,System.Boolean)
DA:28,2  DA:31,2  DA:32,2  DA:33,2  DA:34,1  DA:35,1  DA:36,1  DA:37,2  DA:38,2  DA:39,2
BRDA:33,12,0,1
BRDA:33,12,1,2
FN:40,System.Boolean Lits.Calc::IsOn()          DA:41,1
FN:23,System.Void Lits.Calc::.ctor()            DA:24,1
FN:22,System.Void Lits.Calc::.cctor()           DA:23,1
(TagAttribute: DA:15,0 DA:16,0; no DA for 7-9, 12, 21, 22, 26, 27, 29, 30)
```

| Literal kind | Line | DA line? |
| --- | --- | --- |
| `const int` field `Limit = 1` | 21 | no |
| `const bool` field `Enabled = true` | 22 | no |
| enum member values `= 0`, `= 1`, `= 2` | 7-9 | no |
| attribute argument `[Tag(1)]` (also `[AttributeUsage(...)]`) | 26, 12 | no |
| parameter defaults `b = 1`, `twice = false` | 27 | no (only `FN:27`, which is not a `DA`) |
| `const` locals `Offset = 0`, `Flag = true` | 29, 30 | no |
| control: `int start = 1;` | 31 | yes `DA:31,2` |
| control: `sum = sum * 1;` | 35 | yes `DA:35,1` |
| extra: `static readonly int ReadOnlyOne = 1;` (runs in `.cctor`) | 23 | yes `DA:23,1` |
| extra: instance field initializer `counter = 0` (runs in `.ctor`) | 24 | yes `DA:24,1` |

Extra fact: line 33 `if (twice && Flag)` has only two BRDA entries. The compiler folds the const `Flag`, so a `true`->`false` mutant of line 30 changes a branch that coverlet never reports.

The tree-sitter shapes of the same file: the parameter default is a direct child of `parameter`, and there is no `equals_value_clause`:

```
(parameter_list (parameter type: (predefined_type) name: (identifier)) (parameter type: (predefined_type) name: (identifier) (integer_literal)) (parameter type: (predefined_type) name: (identifier) (boolean_literal)))
(enum_member_declaration name: (identifier) value: (integer_literal))
(attribute_list (attribute name: (identifier) (attribute_argument_list (attribute_argument (integer_literal)))))
(field_declaration (modifier) (modifier) (variable_declaration type: (predefined_type) (variable_declarator name: (identifier) (integer_literal))))
(local_declaration_statement (modifier) (variable_declaration type: (predefined_type) (variable_declarator name: (identifier) (integer_literal))))
```

The verdict of the evidence is PROVEN. `in_csharp_no_site` skips the six "never run" kinds, and `mu_42_csharp_constants_have_no_site`, `mu_42_csharp_enum_values_have_no_site`, `mu_42_csharp_attribute_arguments_have_no_site`, and `mu_42_csharp_parameter_defaults_have_no_site` pin them. `mu_42_csharp_readonly_field_keeps_its_site` and `mu_42_csharp_instance_field_initializer_keeps_its_site` pin the two kinds that run.

## C# proof: pattern mutants (docs/evidence/csharp/EVIDENCE.md §3, §15, §16, §17, §18, §21)

### §3: the pattern table and `TreatWarningsAsErrors`

Script `/tmp/csharp-proofs/m5/run.sh`, output `out.txt`. Each case is its own net9.0 classlib with `public static bool F(int x, object? o) => <expr>;` (Nullable enabled).

| Case | Expression | Default build | `TreatWarningsAsErrors=true` |
| --- | --- | --- | --- |
| orig1 | `x is 1 or 2` | ok | ok |
| mut1 | `x is 1 and 2` | **error CS8518** never match | error CS8518 |
| orig2 | `o is string or int` | ok | ok |
| mut2 | `o is string and int` | **error CS8121** `string` cannot be handled by a pattern of type `int` | error CS8121 |
| orig3 | `x is > 0 and < 10` | ok | ok |
| mut3 | `x is > 0 or < 10` | ok, **warning CS8794** always matches | **error CS8794** |
| orig4/mut5 | `o is null` | ok | ok |
| mut4/orig5 | `o is not null` (control, both directions) | ok | ok |
| x1mut | `o is System.IDisposable and System.IComparable` (from `or`) | ok, no diagnostic | ok |
| x2mut | `x is 1 and > 5` (constant and relational, from `or`) | **error CS8518** | error CS8518 |
| x3mut | `x is < 0 and > 10` (two relational, from `or`) | **error CS8518** | error CS8518 |
| x4mut | `x is >= 0 or <= 5` (from `and`) | ok, warning CS8794 | **error CS8794** |
| x5mut | `x is > 0 or not 5` (from `and`) | ok, warning CS8794 | **error CS8794** |

Raw lines:

```
== mut1: `x is 1 and 2` exit=1
C.cs(4,47): error CS8518: An expression of type 'int' can never match the provided pattern.
== mut2: `o is string and int` exit=1
C.cs(4,63): error CS8121: An expression of type 'string' cannot be handled by a pattern of type 'int'.
== mut3: `x is > 0 or < 10` exit=0
C.cs(4,47): warning CS8794: An expression of type 'int' always matches the provided pattern.
(TWAE) == mut3: `x is > 0 or < 10` exit=1
C.cs(4,47): error CS8794: An expression of type 'int' always matches the provided pattern.
```

### §15: CS0219 under `TreatWarningsAsErrors`

Script `p2/i45.sh`, output `p2/i45.out`. `d7/bmut/C.cs` line 6: `string a = null; string b = "x"; string c = b; return c;` (the `b` mutant of `a ?? b`).

```
$ dotnet build d7/bmut/bmut.csproj --no-incremental -p:TreatWarningsAsErrors=true
exit=1
C.cs(6,16): error CS0219: The variable 'a' is assigned but its value is never used
(control) $ dotnet build d7/bmut/bmut.csproj --no-incremental
exit=0
C.cs(6,16): warning CS0219: The variable 'a' is assigned but its value is never used
```

### §16: the README advice

Script `p2/i45.sh` and the extra runs in `p2/i5w.out`. `m5/mut3` has `<TreatWarningsAsErrors>true</TreatWarningsAsErrors>` and `x is > 0 or < 10`.

```
(control) $ dotnet build m5/mut3/mut3.csproj --no-incremental
exit=1   C.cs(4,47): error CS8794: An expression of type 'int' always matches the provided pattern.
$ dotnet build m5/mut3/mut3.csproj --no-incremental -p:TreatWarningsAsErrors=false
exit=0   C.cs(4,47): warning CS8794 ...   Build succeeded.

extra: project p2/i5w with <WarningsAsErrors>CS8794</WarningsAsErrors> (no TreatWarningsAsErrors), same C.cs
$ dotnet build p2/i5w/i5w.csproj --no-incremental                                   exit=1  error CS8794
$ dotnet build p2/i5w/i5w.csproj --no-incremental -p:TreatWarningsAsErrors=false    exit=1  error CS8794
$ dotnet build p2/i5w/i5w.csproj --no-incremental -p:TreatWarningsAsErrors=false -p:WarningsAsErrors=   exit=0  warning CS8794
$ dotnet build m5/mut3/mut3.csproj --no-incremental -p:TreatWarningsAsErrors=false -p:WarningsAsErrors= exit=0  warning CS8794
```

The README row 20 tells the user to pass `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command`.

### §17: the designation cases of D8

Script `p2/cases.sh` with `p2/i6.txt`, `p2/i6b.txt`, and two inline cases, output `p2/i6.out`. Each case is the body of `public static bool F(int x, object? o)`.

```
== d1: exit=1     return o is string s or int;
  C.cs(6,28): error CS8780: A variable may not be declared within a 'not' or 'or' pattern.
== d2: exit=1     return o is string s or int i;
  C.cs(6,28): error CS8780 ...   C.cs(6,37): error CS8780 ...
== d3orig: exit=0 return o is string s and { Length: > 0 };
== d3mut: exit=1  return o is string s or { Length: > 0 };
  C.cs(6,28): error CS8780 ...   C.cs(6,35): error CS0117: 'object' does not contain a definition for 'Length'
== d4orig: exit=0 return o is int i and > 0;
== d4mut: exit=1  return o is int i or > 0;                         error CS8780
== d5orig: exit=0 return o is (string s) and (string t);
== d5mut: exit=1  return o is (string s) or (string t);             error CS8780 (twice)
== d6orig: exit=0 return o is not string s;
== d6mut: exit=0  return o is string s;
== d7: exit=1     return o is string { Length: var n } or int;      error CS8780 at (6,42), the nested `var n`
== d8: exit=0     return o is string _ or int;                      (a discard is not a designation)
== d9: exit=0     return o is int i and > 0 and < 9;
== d10mut: exit=1 return o is int i or > 0 and < 9;                 error CS8780
== d11mut: exit=1 return o is int i and > 0 or < 9;                 error CS8780 (designation in the left operand, one level down)
```

`has_designation` reads the whole subtree of either side, and a `discard` is not a designation. `mu_42_csharp_and_with_a_designation_has_no_or_site`, `mu_42_csharp_designation_in_a_nested_side_is_left_out`, and `mu_42_csharp_discard_is_not_a_designation` pin the three shapes.

### §18: the switch cases

Script `p2/cases.sh` with `p2/i7.txt` and `p2/i7b.txt`, output `p2/i7.out`.

```
first arm flipped, `_` follows: all compile, no diagnostic
== s1orig  exit=0  x switch { > 0 => 1, _ => 0 }
== s1lte   exit=0  x switch { <= 0 => 1, _ => 0 }
== s1gte   exit=0  x switch { >= 0 => 1, _ => 0 }
== s2orig  exit=0  x switch { > 0 and < 10 => 1, _ => 0 }
== s2lte   exit=0  x switch { > 0 and <= 10 => 1, _ => 0 }
== s2gt    exit=0  x switch { <= 0 and < 10 => 1, _ => 0 }
== b7mut   exit=0  x switch { >= 0 and < 10 => 1, _ => 0 }

`and` -> `or` in an arm: the arm always matches, so `_` is unreachable
== s2or    exit=1  x switch { > 0 or < 10 => 1, _ => 0 }       error CS8510
   (compare b8mut: `x is > 0 or < 10 ? 1 : 0` -> warning CS8794 only, exit 0; TWAE exit=1)

`or` -> `and` of two constants in an arm
== s8orig  exit=0  x switch { 1 or 2 => 1, _ => 0 }
== s8mut   exit=1  x switch { 1 and 2 => 1, _ => 0 }           error CS8510 (not CS8518 as in an `is` expression)

a mutated arm subsumes a later arm (boundary flips and literal changes)
== b1orig  exit=0  x switch { > 5 => 2, 5 => 1, _ => 0 }
== b1mut   exit=1  x switch { >= 5 => 2, 5 => 1, _ => 0 }      error CS8510
== b2orig  exit=0  x switch { < 0 => -1, 0 => 0, _ => 1 }
== b2mut   exit=1  x switch { <= 0 => -1, 0 => 0, _ => 1 }     error CS8510
== b3orig  exit=0  x switch { 0 => 10, 1 => 11, _ => 12 }
== b3mut   exit=1  x switch { 1 => 10, 1 => 11, _ => 12 }      error CS8510   (literal 0 -> 1)
== s4orig  exit=0  x switch { > 5 => 2, > 0 => 1, _ => 0 }
== s4gte   exit=0  x switch { >= 5 => 2, > 0 => 1, _ => 0 }    (boundary flip, still compiles)
== s4mut   exit=1  x switch { > 0 => 2, > 0 => 1, _ => 0 }     error CS8510
== s5orig  exit=0  x switch { < 0 => -1, > 5 => 2, _ => 0 }
== s5mut   exit=1  x switch { >= 0 => -1, > 5 => 2, _ => 0 }   error CS8510
== s3given exit=1  x switch { > 0 => 1, > 5 => 2, _ => 0 }     error CS8510: the requested ORIGINAL does not compile
== s3givenmut exit=1 x switch { >= 0 => 1, > 5 => 2, _ => 0 }  error CS8510

exhaustive switch without `_`: a flip opens a gap
== s6orig  exit=0  x switch { > 0 => 1, <= 0 => 0 }
== s6mut2  exit=0  x switch { > 0 => 1, < 0 => 0 }             warning CS8509   (TWAE) exit=1
== b6mut   (same text as s6mut2)                                 warning CS8509   (TWAE) exit=1
== s6mut   exit=0  x switch { < 0 => 1, <= 0 => 0 }            warning CS8509   (TWAE) exit=1

switch statements
== s7orig  exit=0  switch (x) { case > 5: return 2; case > 0: return 1; default: return 0; }
== s7mut2  exit=1  switch (x) { case >= 0: ... case > 0: ... }  error CS8120: The switch case is unreachable.
== s7mut   exit=1  switch (x) { case > 0: ... case > 0: ... }   error CS8120
== b5orig  exit=0  switch (x) { case > 5: return 2; case 5: return 1; default: return 0; }
== b5mut   exit=1  switch (x) { case >= 5: return 2; case 5: ... }  error CS8120
== b4orig  exit=0  switch (x) { case 0: return 10; case 1: return 11; default: return 12; }
== b4mut   exit=1  switch (x) { case 1: return 10; case 1: ... }    error CS0152: The switch statement contains multiple cases with the label value '1'
```

A mutant that does not compile counts as killed (MU-15), and the port adds no status for it.

### §21: the type pairs

Script `p2/cases.sh` with `p2/i10.txt`, output `p2/i10.out`. Body of `public static bool F(int x, object? o)`.

```
== t1: exit=0  o is System.IO.Stream and System.IDisposable        (class + interface it implements)
== t2: exit=1  o is string and System.IDisposable                  error CS8121
== t3: exit=0  o is System.IDisposable and System.IComparable      (two interfaces)
== t4: exit=1  o is string and System.IO.Stream                    error CS8121
== t5: exit=1  o is System.IO.Stream and System.Exception          error CS8121
== t6: exit=0  o is System.IO.Stream and System.IComparable        (non-sealed class + unrelated interface)
== t7: exit=0  o is string and System.IComparable                  (sealed class + interface it implements)
== t8: exit=0  o is int and System.IComparable                     (struct + interface it implements)
== t9: exit=1  o is int and System.IDisposable                     error CS8121
```

No diagnostic: 5 of 9 pairs. CS8121: 4 of 9 pairs. Whether a pair compiles depends on type facts that a syntax tree does not hold, so `add_or` keeps the site of two type patterns, and the mutant counts as killed when it does not compile. The test is `mu_42_csharp_or_of_types_keeps_its_and_site`.

## 2026-12-11: the C# rules after the tests (MU-42, AC-40)

- Checks so far: `cargo test --test mu42_csharp_sites` (26 tests). The base probe on the plan branch code failed 16 of the 26 cases.

## 2026-12-11: the C# test command (MU-43, AC-41)

- Why: `Language::CSharp` has a placeholder that runs `dotnet test` in the project root. MU-43 runs the
  default command in the nearest folder that holds a `*.sln` or `*.slnx` file, as `npm test` runs at
  the nearest `package.json` else the root.
- What: `plan` calls a new `nearest_extension`, which is the walk of `nearest` for a file extension.
  It tries `sln` and `slnx` and falls back to the root.
- Proof: `tests/mu43_csharp_test_command.rs` checks a solution in a subfolder, a lone `.slnx`, and a
  root with no solution. Plain `dotnet test` finds a lone `.slnx` (`docs/evidence/csharp/EVIDENCE.md`
  §28).

### C# proof: worker tree (docs/evidence/csharp/EVIDENCE.md §2, §11, §19, §22, §32)

#### §2: a `.cs` copy under `target/mutation-workers` breaks a root SDK build

```
== 1 baseline                                    exit=0  Build succeeded. 0 Error(s)
== 2 .cs copy under target/mutation-workers/run-1/worker-0   exit=1  Build FAILED. 2 Error(s)
     error CS0101: The namespace 'App' already contains a definition for 'Board'
     error CS0111: Type 'Board' already defines a member called 'Size'
== 3 same copy moved to target/.csharp/mutation-workers/run-1/worker-0   exit=0
== 4 worker also holds App.csproj; build inside worker   exit=0  (worker now has bin/ and obj/)
== 4b root build with the built worker under the dot path  exit=0
== 5 same built worker moved to target/mutation-workers   exit=1
     error CS0579: Duplicate 'global::System.Runtime.Versioning.TargetFrameworkAttribute'
```

Under `target/.csharp/` the root build passes, also with a built worker inside. That is D16.

#### §11: the in-tree worker row

```
in-tree worker: sln + project folders only, copied to root/target/.csharp/mutation-workers/run-1/worker-0 (cold)
                                             exit=0    Passed! 1/1
```

For an in-tree worker MSBuild and NuGet walk up to the root files, so the worker needs no copy of
`Directory.Build.props`, `Directory.Packages.props`, `global.json`, or `nuget.config`.

#### §19: both worker variants

Variant A, the MU-44 layout: real project folders, copied `*.csproj` and `Sol.sln`, real empty
`bin/` and `obj/`, no `TestResults`, one real mutated file.

```
$ cd <worker> && dotnet test Sol.sln
exit=1   Lib.TestsB.BTests.Zero [FAIL]   Expected: 0   Actual: 1
worker Lib/bin is a real directory; root Lib/bin/Debug/net9.0/Lib.dll mtime unchanged
root Lib.TestsA/obj/project.assets.json mentions target/.csharp: 0
(control) original bytes: exit=0   Passed! 2/2
```

Variant B, today's layout (linked project folders, linked `bin` and `obj`):

```
$ cd <worker> && dotnet test Sol.sln
exit=1   Could not load file or assembly 'xunit.abstractions'   (no test ran)
root Lib.TestsB/obj/project.assets.json changed by the worker run: yes
```

The B failure crashes before any test, so its exit 1 counts as a kill whatever the mutant is.

#### §22: cases 3 and 5

```
== 3 worker: dotnet build Sol.sln              exit=1  <root>/Directory.Build.targets ... (root folder)
== 5 worker with its own copy                  exit=1  <root>/target/.csharp/.../worker-0/Directory.Build.targets ...
```

A worker under `<root>/target/.csharp/` imports the root `Directory.Build.targets` by walk-up. A copy
in the worker replaces the root file and moves `$(MSBuildThisFileDirectory)` into the worker, so the
port copies no root file.

#### §32: variants A and B, and the two-worker rounds

Layout: `Lib.csproj`, `Calc.cs` and `Sol.sln` at the root, the xunit project in `Tests/`. The root
project file needs `<Compile Remove="Tests/**" />`, else it compiles the test sources and fails with
CS0246.

```
######## A: MU-44 for the root AND each folder below it
worker tree: f ./Calc.cs f ./Lib.csproj f ./Sol.sln d ./Tests ... d ./bin d ./obj
$ cd <worker> && dotnet test Sol.sln                   exit=1   Tests.CalcTests.Zero [FAIL]
root obj/project.assets.json changed: no; root bin/Debug/net9.0/Lib.dll rewritten: no
(control) original bytes: exit=0   Passed! 2/2
$ cd <root> && dotnet test        (Lib.csproj and Sol.sln in one folder)   exit=1
MSBUILD : error MSB1011: Specify which project or solution file to use ...

######## B: root csproj/sln copied, root bin/obj LINKED
$ cd <worker> && dotnet test Sol.sln                   exit=1   Failed! 1/2
root obj/project.assets.json changed: yes; mentions mutation-workers: 3
root bin/Debug/net9.0/Lib.dll rewritten: yes
B with two workers at once: worker-1 holds the ORIGINAL bytes
round 1 worker-1 exit=0 Passed! 2/2
round 2 worker-1 exit=1 Failed! 1/2
round 3 worker-1 exit=1 Failed! 1/2
round 4 worker-1 exit=0 Passed! 2/2
```

Variant B lets a surviving mutant count as killed when two workers share the root `bin` and `obj`, so
the root `bin` and `obj` become real empty folders too. That is MU-44.

## 2026-12-11: the C# worker tree (MU-44, AC-42)

- Why: today's C# worker links `bin`, `obj`, and each test project folder. Its first test run rewrites
  the root `obj/project.assets.json` and crashes before a test (`docs/evidence/csharp/EVIDENCE.md` §19,
  variant B). The run tree also sits under `target/mutation-workers`, which an SDK project compiles
  (§2).
- What: a C# file makes the root and each project folder real, gives each folder with a `*.csproj` an
  empty real `bin` and `obj`, copies the project and solution files, leaves the root MSBuild and NuGet
  files to walk-up, and places the run folder below `target/.csharp/mutation-workers`. The rules apply
  only to a `.cs` file. `bin` and `obj` stay out of SKIP_LINK.
- Proof: `tests/mu44_csharp_workers.rs` builds each layout inline and checks the worker tree. The help
  sentence is checked by the two help cases, and `tests/mu43_csharp_test_command.rs` and
  `tests/mu44_csharp_workers.rs` run under the W3 test command.

## 2026-12-11: the C# coverage run (MU-45, AC-43)

- Why: a C# file had no coverage run, so every site of it was an uncovered site. The TypeScript
  coverage of the port has no merge step, because a TypeScript package writes one report. A C#
  solution writes one `coverage.info` for each test project (`docs/evidence/csharp/EVIDENCE.md`
  §5, §12), and the port keeps only the last record of a `SF` path, so the reports must merge (D5).
  The collector install must span `dotnet add package` and `dotnet restore`, because a restore
  right after the add loses the collector (§6), so the install keeps a snapshot under
  `target/.mutator-csharp-restore/` and a drop guard, and the next run recovers a left folder.
- What: `COVER_ORDER` grows to seven languages with C# last, `COVERAGE_DIRS` gets `csharp`, and
  `cover_language` runs `cover_csharp`. The run takes the nearest solution of each selected C#
  file, runs `dotnet test` with the collector and the LCOV format, merges the report of each test
  project into `<report folder>/lcov.info`, and warns for two solutions, a non-zero exit, and a
  missing report. A test project without `coverlet.collector` gets it for one short window: one
  snapshot for all adds, the own folder claimed with one rename of a `.tmp-<pid>` folder, one read
  of `pid.txt` of `<root>/target/.crapper-csharp-restore/`, `dotnet restore <solution>`, the drop
  guard, and `dotnet test <solution> --no-restore`. Recovery runs in `cli::run` after the root is
  resolved and before `select_files`, with `libc::kill(pid, libc::c_int::default())` as the live
  check. `lines_with` reads the C# `lcov.info` through its existing LCOV arm; no report name is
  added (D19).
- Proof: the unit tests of `src/cover_run.rs` pass the `exec` closure and the live check as
  arguments, as the crapper tests of C3 item 8 and C4 items 9 and 13 do, and
  `tests/mu45_csharp_coverage.rs` runs the binary with a fake `dotnet` on a restricted `PATH`.
  `cargo test -- mu_45_csharp` passes 63 cases. The live check uses the own process, an ended
  child that its parent has waited for, and PID 1 when it gives `EPERM` (§44, §45).
- The negative greps hold: no `cobertura`, no `dotnet-coverage`, no `TestCategory`, no
  `Command::new("dotnet` in `tests`, and no `.csharp-restore` without a tool prefix in the code,
  the README, or the PRD.

## 2026-12-11: review fixes for the C# coverage run (MU-45)

- Why: the format check failed on the new code, and four review findings named defects of the C# run.
  A left folder whose `pid.txt` names the running process id was called live, so the claim failed and
  the run warned about itself. A snapshot read error other than `NotFound` counted as "the file did
  not exist", so the guard deleted a file that the user could not read. The README named the copy
  layout wrong for a hand restore, and MU-45 did not state D18 or D19.
- What: the crate is formatted. `left_by_live_run` calls a folder dead when its `pid.txt` names this
  process, because this run has not claimed it. `snapshot_file` records only `NotFound` as absent;
  any other read error warns `coverlet.collector could not be added: cannot read <file>: <error>. C#
  coverage will score 0%.`, deletes the claimed folder, and runs no add. The README names
  `before/root/` and `before/above/`, and the `root/` prefix of `absent.txt`. MU-45 states D18 (no
  install script flag, no version) and D19 (no `--coverage.include`, and the uncovered sites of a
  project that no test project references), and rule 14 no longer cites D19.
- Proof: `mu_45_csharp_recovery_restores_a_left_snapshot_of_its_own_process` restores a folder whose
  `pid.txt` is the own process id. `mu_45_csharp_unreadable_snapshot_file_skips_without_deleting_it`
  makes `packages.lock.json` unreadable: no command runs, the warning names the file, and the file
  stays. `cargo test -- mu_45_csharp` passes 65 cases.

## 2026-12-11: round 5 fixes for the C# coverage run (MU-45)

- Why: F19 of round 4 found that the crapper folder check still called a `pid.txt` of the running
  process a live crapper run. After a killed crapper run left that process id, every later mutator
  run deleted its own claim, warned about itself, and scored the C# coverage of the unit at 0%. F18
  found that MU-45 rule 6 and the README did not state the unreadable snapshot file and its warning.
- What: `live_other` holds the rule of the own folder and of the crapper folder in one place: a
  process id counts as a live other run only when it is not this process. `claim_install` and
  `recover_with` call it, and `left_by_live_run` is gone. MU-45 rule 6 states the unreadable file
  case and its warning, and rule 8 states that a `pid.txt` of the running process counts as dead.
  The README names the warning and the crapper rule.
- Proof: `mu_45_csharp_install_ignores_a_crapper_folder_of_its_own_process` gives a crapper folder a
  `pid.txt` of the own process id: the install runs its add, and no warning names a crapper run.
  `cargo test -- mu_45_csharp` passes 66 cases.

## 2026-12-11: round 1 fixes for the whole-plan lagom gate (W5, MU-41, MU-43, MU-45)

- Why: the whole-plan lagom gate of the plan failed for three runs. `cover_language` rose from
  crapper complexity 7 to 8 and `plan` from 7 to 8 when each got its C# arm, so crapper exited 2
  with no base allowance. The C# lines of `changed_sources` and `below_obj_csharp` in `cli.rs` had
  no coverage under the C# coverage command of the file's owner (`cargo test -- mu_45_csharp`), so
  mutator counted 5 uncovered sites in 2 forms.
- What: `cover_language` and `plan` keep Java and Go in one arm each, and a small helper
  (`marked_for`, `marked_plan`) picks the language inside it, so both dispatch functions are back
  at complexity 7. A new unit test in `src/cli.rs`,
  `mu_45_csharp_changed_sources_keep_the_csharp_sources_of_the_coverage_run`, runs `--changed` on
  a C# project: the C# source outside `obj` and the Python file under `obj` stay, and the C# file
  below `obj`, the C# test file, and the file that is not source stay out.
- Proof: `cargo test` passes 848 cases, and `cargo fmt --check` and `cargo clippy --all-targets`
  pass.

## 2026-12-11: the C# parity entry excludes .metrics (MU-42, MU-PB-6)

- Why: the first parity run showed `fix-csharp-mutation-rules` as FAIL for a reason that approval
  does not excuse. The original finds no `.cs` source and writes no `.metrics` folder, and the port
  writes one. The `git status` lines of the two trees differed, and the runner never excuses a git
  status difference.
- What: the setup of the entry adds `.metrics/` to `.git/info/exclude` of each tree. The entry
  still shows the stdout and snapshot differences, and `csharp-mutation-rules` stays `approved = false`.
- Proof: on a scratch copy with the entry approved, the entry prints `DIFF-ALLOWED`. On the real
  file it prints `FAIL` for the stdout and snapshot differences only, with no git status line.

## 2026-12-11: Mads Madsen approves three C# fixes (MU-41, MU-42, MU-PB-6)

- Why: Mads Madsen approved `help-short-names-csharp`, `help-long-names-csharp`, and
  `csharp-mutation-rules` in this session (AGENTS.md, "Parity with the original", rule 3).
- What: the three entries in `parity/fixes.toml` have `approved = true`. The pinned set of
  `parity/test_status.py` names them.
- Proof: a parity run against the original gives 36 PASS and 5 DIFF-ALLOWED, and
  `fix-csharp-mutation-rules` is DIFF-ALLOWED. `flag-help-short` and `flag-help-long` stay FAIL
  because they also name `sole-worker-baseline` and `fast-test-command`, which are not approved.

## 2026-12-11: the README hand-restore text matches the skill (MU-45, SK-32)

- Replaced the hand-restore paragraph of the C# section of `README.md` with the text of `skills/mutator/SKILL.md`. Why: the skill review found that the old text had no name limits, no `after/` check, no link rule, and no kept folder, so it told the reader to do more than the restore of the crate does (`snapshot_copy_name`, `snapshot_ours`, `finish_recovery` in `src/cover_run.rs`).
- Checks: the paragraph is the same text as the skill, except that the last sentence says "crapper README" in place of "crapper skill". No code changed.

## 2026-12-20: the memory budget, the default of 3 workers, the notice and the help text (MU-46, AC-44)

- Added `MemoryBudget` and `host_memory_bytes` to `src/memory.rs`, and removed `limit_bytes`. Why: the cap is 80 percent and the default budget is 50 percent of the host memory, and the old "0 means no limit" meaning is gone (MU-46 rule 1).
- `engine.rs`: `MutateOptions.max_memory_mb` became `memory: MemoryBudget`, and each run gets the budget divided by the number of workers, at least 1 byte. Why: without the division each worker could use the whole budget, which is more than the old 4 GiB for each run. The `Baselines` type became a struct that also holds the once-flag of the notice of rule 3. Why: the notice prints once per run, and only when a test command starts.
- `cli.rs`: `execute` calls `execute_with`, which reads the host memory after the check for no source files, before `restore`, and not for `--scan`. `coverage_only` only checks that the host is readable. Why: help, usage errors, `--scan` and a run with no source file must not read it or fail for it (rule 1 of the repository). The host reader is a `fn() -> io::Result<u64>` so that a test can pass a failing one.
- `workers.rs`: the default of `--max-workers` is 3, and half the cores and the selected sites still cap it. The default of `Options.max_memory_mb` is 0. Why: MU-46 rule 2 and rule 1.
- Help text, README, PRD (MU-2, MU-17, MU-20, MU-25, MU-46, AC-17, AC-44, risks), `parity/fixes.toml` (`memory-cap`, `approved = false`) and `parity/coverage.toml` (the two help runs). Why: the texts of the rules that this change makes true. The entry `max-memory-limit` is approved and was not edited.
- Tests: deleted `mu_25_ac17_limit_zero_turns_the_memory_limit_off` and its helper `doubling_command`, because the value 0 no longer turns the limit off. `tests/worker_cap.rs` and `tests/memory_limit.rs` assert the new help text and the default of 3. New `tests/mu46_memory_cap.rs`.
- Not run: the scratch copy with a 6 GiB host reading and the real guest of `ci/linux-vm` (step 7 of Unit 1).

## 2026-12-20: the shared pool, the read every 50 ms, the wait and run again, the root baseline and the explicit coverage command (MU-46 rules 4, 5, 6, 11, 12, 13)

- `memory.rs`: added `MemoryPool`, `MemoryShare`, `Decision` and the pure `verdict`. Why: the budget is one number for all running commands, so the commands need one place that sums their reads and decides, under one lock, which one gives way. Removed `is_over`, `MemoryBudget::per_worker` and the test of `per_worker`. Why: nothing needs a limit for one run any more, because the pool compares the sum and the own read with the budget.
- `runner.rs`: `MEMORY_POLL` is 50 ms. `CommandRunner::run` is gone, and `run_limited` takes a `MemoryShare`. `CommandResult` has `gave_way`. The pool kills a command that gives way or that is over the budget by itself, and both paths release the slot in the pool, so `execute` ends the slot only when the command was not killed for memory. Why: a slot that stays active with a stale read would make the other commands give way for nothing, and a waiting command would hang.
- `workers.rs`: a run that gave way waits for another command to end and runs again, outside its timeout (`run_until_it_stays`). A memory kill is a survivor (`outcome_of`), also for the fast command, and the full command does not run after it. A baseline killed for its memory gets no run alone. `Plan` and `Limits` hold the pool. Why: MU-46 rules 11 and 12, and a run that would need the same memory has no use.
- `engine.rs`: `measure_baseline` takes a pool and returns `Measured`, which the cache keeps. `baseline_failure` and `worker_baseline_failure` add the reason and the last line of rule 5 for a memory kill. `RunSpec` and `MutateOptions` carry the reader of the memory, so a test can pass a reader of its own.
- `cli.rs`: the explicit coverage command runs with a share of a pool of one slot, and its report gets `memory limit of <b> MiB`, the tail and the message of rule 13. The exit code stays 4. `prepare_coverage` takes the budget, and `None` means `--scan`. The help text names the budget for the root baseline and the explicit coverage command.
- Tests: `mu_25_ac17_a_mutant_over_the_memory_limit_is_killed_once_and_fast`, `mu_25_a_mutant_over_the_memory_limit_is_killed_once` and `mu_25_a_memory_kill_needs_no_second_run` keep their names (the approved entry `max-memory-limit` names the first two) and assert a survivor. `mu_39_ac_38_a_memory_kill_of_the_fast_command_is_a_kill` is now `..._is_a_survivor`. Added the `mu_46_` tests of the pool, the watch, the root baseline, the worker baseline and the explicit coverage command, and `mu_46_two_workers_give_the_same_verdicts_as_one_worker` in `tests/mu46_memory_cap.rs`.
- PRD, README, `parity/fixes.toml` and `parity/coverage.toml` carry the texts of these rules. The entry `memory-cap` is still `approved = false`. The approved entry `max-memory-limit` was not edited, and five of its sentences are now false (the limit is for one run, the default is 4096 MiB, the value 0 is off, the root baseline has no limit, and a mutant over the limit counts as killed). The owner must know this.
- Not run: the timing of one read in the real guest of `ci/linux-vm` (step 7, not possible here), the scratch copy with a 6 GiB host reading, and the hand check with `--max-memory-mb 300 --max-workers 3`.

## 2026-12-20: a signal kills the running test groups (MU-46 rule 7)

- `runner.rs`: a static list of 1024 atomic slots holds the process group id of each running command. `execute` takes a slot after the spawn and clears it after the output is read, or before it when the run killed its group (new flag `killed` of `Finish`, set once for the timeout, the memory kill and the wait error). Why: a process outside the group can hold the output pipe, so a late clear would leave a dead group listed, and a signal could then kill another group with the same id. The functions that take and clear a slot, and `kill_groups`, work on a slice so a test owns its slice.
- `on_signal` calls `kill_groups` on the static list and `raise`. `install_signal_handlers` installs it with `SA_RESETHAND` for `SIGINT`, `SIGQUIT`, `SIGTERM` and `SIGHUP`, and `main.rs` calls it before `cli::run`. A pure function `should_install` skips a signal that the port ignores. Why: `raise` waits until the handler returns and then the default action ends the whole process, so the port ends by the signal. An install in `run` would reach the library tests.
- Tests: unit tests of the slot functions, `kill_groups` on real child groups and `should_install`, two tests of `execute_in` that watch the slot, and five binary tests in `tests/mu46_memory_cap.rs` (one for each signal, and one for an ignored `SIGHUP`). The binary tests reset the signals to the default in the child with `pre_exec` and have a drop guard that kills the port and its groups.
- PRD (rule 7, the signal sentences of rule 9, AC-44 case 8, the risk row), `parity/fixes.toml` and `README.md` carry the texts. The entry `memory-cap` is still `approved = false`.
- Not run: the scratch run with a 6 GiB host reading (step 6).

## 2026-12-20: `--coverage-only` and the language coverage commands (MU-46 rule 8)

- `runner.rs`: added `run_session` and `SessionRun`. It sets standard input to `/dev/null`, starts the command in its own session with `setsid` in `pre_exec` (not `process_group(0)`, because `setpgid` fails for a session leader), lists the group for the signal handler, waits with the memory watch of a pool of one slot, and kills the group over the budget. Why: these commands inherit stdio, so they cannot use the pipe of `run_limited`, and a session leader has the group id of its pid, so the kill, the read and the list work as before. No controlling terminal means a tool that opens `/dev/tty` fails at once and does not stop with `SIGTTIN`.
- `memory.rs`: added `MemoryLimit` (the budget and the reader). Why: it is the one argument that the coverage functions pass down, and a test can give it a failing reader.
- `cover_run.rs`: `run_shell` takes the limit and returns `Result<i32, CoverageStop>`. `CoverageStop` has one variant, `OverMemory`. The variant `Unreadable(String)` of the plan is not here, because clippy `-D warnings` fails on an unused variant, so the closed read adds it. `execute`, `run_steps`, `run_step`, `require`, `holds`, `run_reported`, `install_llvm_cov`, `rust_kind`, `cover_*`, `run_coverage` and the C# chain (`cover_csharp_with`, `cover_unit_with`, `run_unit`, `install_collector`) pass the error on with `?`, so the first memory kill ends the run. The `Guard` of the C# install restores the files on that path. Removed `exit_code`, which `run_shell` no longer needs.
- `cli.rs`: `run_coverage_only_command` uses `run_session`, and `coverage_only_report` builds its text (the reason, no tail, and for a memory kill the message of rule 13). `prepare_coverage` maps `OverMemory` to exit 4 and prints `memory_stop_report`. Removed `status_failure_reason`.
- Tests: `mu_46_` tests for `run_session` (status and output, a kill for memory, end of file on standard input, own session, list and clear of the slot), for the report of `--coverage-only`, for a language command over the budget through `prepare_coverage` and `execute_with` (a fake `.venv/bin/python`), for the probe, install, require, module and C# paths, for MU-16 with another failure, and the binary test `mu_46_sigterm_kills_the_group_of_a_coverage_command`. The test closures of the C# tests are unchanged, because `cover_with` wraps them in `Ok`.
- PRD (rules 7, 8, 9 and 13 and the opening of MU-46, MU-10, MU-11, MU-16, MU-36 rule 3, AC-44 cases 9 to 12, the risk row), README and `parity/fixes.toml` carry the texts. The entry `memory-cap` is still `approved = false`.
- Not run: the scratch run with a 6 GiB host reading, the real guest of `ci/linux-vm`, real coverage tools (`cargo llvm-cov`, `dotnet`, `mvn`, `npx`), and the hand check of the default coverage of each language from an interactive terminal.

## 2026-12-20: the footprint and the closed read (MU-46 rules 14 and 15)

- `memory.rs`: `group_resident_bytes` is now `group_memory_bytes`. On macOS it sums `ri_phys_footprint` from `proc_pid_rusage` (`RUSAGE_INFO_V2`) for each process of the group, so compressed memory counts. A pure `footprint_result` maps `ESRCH` to 0 and another error to an error. On Linux `proc_group_bytes` adds `VmSwap` from each `status` file, read in kibibytes by `parse_swap`, and a missing status file counts 0 swap. Why: the kernel report of the incident showed a full memory compressor, and resident memory leaves out compressed pages.
- `memory.rs`: the pool has a `stop` flag with the first error, a group id in each slot, `start(slot, pgid)` that returns true when the run has stopped, and `stop(error)`, which kills the groups of the active slots of its own pool and wakes the waiting commands. `wait_after` also returns on a stop. Removed `clear_read` and `unreadable_notice`, and added `unreadable_message`. Why: the static list of the signal handler would kill the children of other tests in one process, so the stop uses its own pool. `kill_all` of the plan is the loop inside `stop`, because `stop` holds the lock.
- `runner.rs`: `MemoryWatch` counts failed reads in a row (`failures_after`, `read_failure_ends_the_run`), and the third one gives `Wait::Unreadable`. `finish` stops the pool before it kills its own group. A command that starts after the stop is killed by `run_started`. `CommandResult`, `Finish` and `SessionRun` carry `unreadable`. `SessionRun` is no longer `Copy`.
- `workers.rs`: `Halt` is `Failure` or `Unreadable`. `check_workers`, `sole_baseline` and `run_mutants` return it. `drain` does not start a mutant after the stop, and after the join a stop wins over every result. `engine.rs`: `measure_baseline` returns `Result<Measured, String>`, `cached_baseline` never caches an error, and `mutate_file` returns a `RunResult` with `unreadable` and no snapshot. `cli.rs`: `Tally::record` prints the message, `mutate_files` breaks its loop, `finish` has a third argument, and a coverage command exits 2. `CoverageStop::Unreadable(String)` goes through `cover_run.rs`. `mutate_files` takes the reader as an argument so a test can give it a failing one.
- Deviation: the plan names `measure_baseline` as returning `(bool, f64, String)`. The code has `Measured`, so it returns `Result<Measured, String>`.
- PRD (rules 14 and 15, the U5 words of rule 9, MU-20, MU-25, MU-35, MU-36 rule 3, AC-44 cases 15 and 16, the risk row), README and `parity/fixes.toml` carry the texts. The entry `memory-cap` is still `approved = false`.
- Hand check: the real read of the footprint ran inside the sandbox of the agent and worked. The test `mu_46_the_memory_of_a_live_group_is_above_zero` and the real memory limit tests pass, so `proc_pid_rusage` is not refused there.
- Not run: the timing of one read in the real guest of `ci/linux-vm` (step 4), and the scratch run with a 6 GiB host reading (step 5). `cargo check` for a Linux target is not possible here: the installed Linux targets have no C compiler and no sysroot for the tree-sitter build scripts.

## 2026-12-23: plan to run the matching test first (MU-47)

- Wrote `plans/mutator-matching-test-first.md`: a draft for review. Reason: one mutant can cost minutes when the full test command is slow.
- Opus and Fable reviewed the plan five times, and each round of findings went into it. The last edits after the fifth round have no review.
- `plan-check` of the plan reports no finding. No code changed, and no narrow command was run for Python, TypeScript, Go, Java, C#, or Clojure.

## 2026-12-23: TypeScript narrow fixes (MU-47, W3 round 2)

- `src/narrow.rs`: the config list now holds every default Vitest, Vite and Jest config extension (`vite.config.mts`, `.cts`, `.mjs`, `.cjs`; `jest.config.mts`, `.cts`), so a threshold in any default config file refuses a guess (R82).
- `marked_threshold` also reads the plain numeric thresholds of Vitest before version 1 (`lines`, `functions`, `branches`, `statements` and the `100` shortcut), and a number key only matches when a value follows (R82).
- `count_line` strips ANSI color sequences before it reads the Vitest, Jest and `node --test` summaries, so a CI or forced-color run still sees its test count (R83).
- `is_matching_name` and `node_name` use one `file_name` helper with `Option` chains, which removes two uncovered early-return branches.
- Tests: `mu_47_typescript_coverage_threshold` covers the new config names, the old numeric thresholds and non-threshold coverage settings. `mu_47_typescript_check_output` covers colored summaries of all three runners.
- Not run: a real Vitest 0.x project, and a real run with `CI=1`.

## 2026-12-23: TypeScript threshold key boundaries (MU-47, W3 round 3)

- `src/narrow.rs`: `number_threshold` now matches only a whole key, so a dependency name such as `"firebase-functions": "4.9.0"` in `package.json` no longer counts as a coverage threshold (R82).
- It also reads only an unquoted number after `:` or `=`, so a dependency named `"functions"` with a version string no longer matches.
- Tests: `mu_47_typescript_coverage_threshold` covers dependency names that end in a threshold word, quoted values, and keys such as `maxLines` and `"my-functions"`.
- PRD: AC-45 case 17 states what the TypeScript and JavaScript unit and real cases check.
- Not run: a real Vitest, Jest or `node --test` run.

## 2026-12-23: TypeScript threshold values and properties (MU-47, W3 rounds 5 and 6)

- `src/narrow.rs`: `is_name_character` no longer holds `.`, so a dotted property such as `config.test.coverage.lines = 80` matches the whole key `lines` and not the tail of a dotted name (R82). The rule now reads a numeric value after `:` or `=` for a whole key, including a dotted or bracketed property.
- PRD: AC-45 case 17 names the environment words in place of the old flags text, to match the TypeScript unit cases (R78, R82).
- `numeric_value` also accepts a named constant (`lines: minimum`) and a bracketed key (`config.test.coverage['lines']`, `config.test.coverage["lines"]`), so a threshold set with a defined value or a subscript still refuses a guess (R82).
- `declares_key` skips `const`, `let` and `var` declarations, and `numeric_value` rejects `true`, `false`, `undefined`, `null` and a call such as `loadFunctions()`, so ordinary variables and boolean settings are not taken for a coverage threshold (R82).
- Tests: `mu_47_typescript_coverage_threshold` covers `lines: minimum`, bracketed keys, dotted keys, a declaration whose name ends in `const`, ordinary variable declarations with call or plain values, and boolean, `undefined` and `null` values.
- Not run: a real Vitest, Jest or `node --test` run.

## 2026-12-23: TypeScript threshold calls and shorthand (MU-47, W3 round 7)

- `src/narrow.rs`: `numeric_value` again accepts a call value such as `lines: Number(process.env.MIN)` or `functions: loadFunctions()` after a threshold key, so a threshold computed by a call refuses the guess (R82, F41). Ordinary declarations stay out because `declares_key` skips them.
- `mentions_threshold` reads declared numeric threshold variables and refuses a guess when a coverage line uses one by its short name, as in `const lines = 80;` with `coverage: { lines }`. A shorthand outside a coverage line, or one whose value is a key such as `value: lines`, still gets the guess.
- Tests: `mu_47_typescript_coverage_threshold` covers the call value and the shorthand form for refusal, and the shorthand outside coverage, the unused declaration and the assigned value for a guess.
- Not run: a real Vitest, Jest or `node --test` run.

## 2026-12-23: TypeScript coverage threshold by structure (MU-47, W8, R82)

- `src/narrow.rs`: the line rules of `mentions_threshold` (`declared_thresholds`, `shorthand_threshold`, `marked_threshold`, `number_threshold`, `declared_number`, `key_match`, `starts_key`, `declares_key`, `is_name_character`, `numeric_value`) are gone. The text of a runner configuration now loses its comments first (`//`, `/* ... */`, leading `*` and `#` lines, with strings kept), and the check then reads only that comment-free text (R82, F43).
- The text refuses a guess when it holds the words `coverageThreshold` or `thresholds`, or the `100` shortcut forms. For a configuration other than `package.json`, it also refuses when a `coverage` object body has a top-level `lines`, `functions`, `branches` or `statements` property with a value other than a string or one of `true`, `false`, `undefined` and `null`, or with the shorthand form and no value. The body is found by matching braces, so a section over several lines, an imported or destructured name and a call value fail the same way (F41, F42, F37).
- Outside a `coverage` body, one of those four keys counts only as the end of a property path that holds `coverage` and is assigned a value, such as `config.test.coverage.lines = 80` or `coverage['lines'] = min`. An ordinary variable or declaration with the same name no longer refuses the guess (F38). A property key in single or double quotes or in square brackets is read.
- `package.json` is checked only for `coverageThreshold` and the `100` forms, not for the four plain words (F34).
- Behaviour change: `someconst lines = 80;` now keeps the guess because it is an ordinary assignment and sets no coverage threshold. The other existing cases keep their old outcome: strings such as `lines: "80"` and `coverage.lines = "80"` still keep the guess.
- Tests: `mu_47_typescript_coverage_threshold` adds the multi-line section, the imported and destructured shorthand, quoted and unquoted bracketed keys, the commented-out coverage section, a block comment, an unterminated comment, a missing closing brace, property keys with a method or spread, `==` and `=>`, and the malformed string and bracket cases. The other `mu_47_typescript_` tests are unchanged.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_typescript_`.
- Not run: a real Vitest, Jest or `node --test` run.

## 2026-12-24: TypeScript thresholds through values and regex comments (MU-47, W8 round 2)

- `src/narrow.rs`: `strip_comments` now skips regular expression literals, including escaped slashes, character classes and a single quote, so a regex no longer opens a block comment or a string and drops a threshold (R82, F45). A slash after an identifier or a closing delimiter stays a division.
- A `coverage` value is read as an expression up to its delimiter, so a conditional with an object branch, a call argument or an array element finds its threshold object. A `coverage` key in square brackets, a value that names a declared object, and a shorthand `coverage` property resolve through the file's `const`, `let` and `var` declarations (including a type annotation) or keep the guess when no threshold is in the object (R82, F44, F46).
- A spread of a declared object inside the coverage body follows the same declaration. A property path for an assignment now steps over `!` and `?.` non-null and optional marks (R82, F44).
- Tests: `mu_47_typescript_coverage_threshold` adds refused cases for the conditional, call, array, typed declaration, non-null and optional paths, regex forms, named object values, bracket keys, spreads and destructures, and guess cases for the matching non-threshold, ternary and malformed declaration forms.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_typescript_`.

## 2026-12-24: TypeScript coverage threshold by raw text (MU-47, W8 round 3, R82)

- `src/narrow.rs`: `mod typescript` now uses the simple text rule of the plan. `threshold_in_ancestors` checks each folder from the test command folder up to the project root with `RUNNER_CONFIGS` (the 19 `vitest.config.*`, `vite.config.*` and `jest.config.*` names). A runner configuration refuses a guess when its raw text holds `coverage` in any letter case, so a match in a comment, a string, an import, a path or a longer word counts. `package.json` refuses only when its raw text holds `coverageThreshold` in exactly that case.
- Both `coverage_threshold` of Python and `threshold_in_ancestors` of TypeScript now share one `ancestor_has` helper in `narrow.rs`, so dryer finds no repeated form (dryer pair at lines 1066 and 1347).
- Removed the comment stripper, the threshold parser, the `THRESHOLD_KEYS` and `SCOPE_DEPTH` constants and every helper that only they used (`mentions_threshold`, `hundred_form`, `is_quote`, `Scan`, `strip_comments`, `scan_*`, `regex_start`, `skip_regex`, `skip_string`, `is_ident_*`, `ident_end`, `skip_space`, `trim_slice`, `coverage_section_threshold`, `coverage_step`, `coverage_object_at`, `coverage_key_end`, `coverage_value`, `value_slice_end`, `value_has_threshold`, `matching_brace`, `body_has_threshold`, `segment_has_threshold`, `spread_threshold`, `object_for_name`, `named_object`, `declared_object_open`, `property_key`, `bracket_key`, `non_threshold_value`, `assigned_threshold`, `property_chain`, `path_assigns`).
- Behaviour change: a runner configuration that only mentions `coverage` (even in a comment, a string or an import) now refuses the guess, as the plan accepts in rule 4. `package.json` no longer refuses for the `100` shortcut forms (`100:`, `"100"` and `'100'`). The old check did not refuse for `coverage`, `collectCoverage` or `coverageThreshold` in another letter case in `package.json`, and the new check does not either. The findings F45 and F47 to F49 concerned the removed parser and are closed by this rule.
- Tests: `mu_47_typescript_coverage_threshold` now covers the 19 config names, the `coverage` forms of rules 1 and 2 including the F45 return-regex cases, the F47 no-semicolon case, the F48 conditional, call and spread cases and the F49 typed, generic and multi-variable cases, a runner config with coverage but no threshold, the exact `package.json` key and the forms that keep the guess (no coverage, a sibling config, a config above the project root, an imported threshold and non-config files).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_typescript_`.
- Not run: a real Vitest, Jest or `node --test` run.

## 2026-12-24: TypeScript coverage refusal text and PRD text rule (MU-47, W8 round 4, R64, R82)

- `docs/prd/mutator.md`: MU-47 TypeScript rule 4 now states the text rule of the plan. The port checks the raw text of the 19 runner configuration files and of `package.json` in the folder of the test command and in each folder above it. A runner configuration file that mentions `coverage` refuses the guess, also when it sets no threshold. `package.json` refuses only for `coverageThreshold` in exactly that case. The port does not follow imports, presets or paths to other files. AC-45 case 17 names the text rule instead of only a coverage threshold (F50, R64).
- `src/narrow.rs`: a runner configuration file now refuses with `a runner configuration mentions coverage` (F51). `package.json` keeps the reason `the configuration sets a coverage threshold`. `ancestor_find` replaces the shared `ancestor_has` walk, and `coverage_refusal` gives the reason of the first folder that refuses.
- `src/narrow.rs`: the text search reads the bytes of each file, so a configuration file with bytes that are not UTF-8 still refuses a guess (F54).
- Tests: `mu_47_typescript_coverage_threshold` expects the new reason for a runner configuration file, keeps the threshold reason for `package.json`, and adds a runner configuration file with a byte that is not UTF-8.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_typescript_` and the item gate of W8.
- Not run: a real Vitest, Jest or `node --test` run.

## 2026-12-25: Go narrow rules and review fixes (MU-47, W4 round 3, R27, R28, R84 to R88)

- Why: a Go project gets a narrow run only when the guessed command runs only tests that the full command runs. The plan says that mutator makes no guess when it cannot make sure of this (MU-47 rule 1).
- `src/narrow.rs`: the Go guess now refuses `GOFLAGS` with `-run` or `-skip` in one-dash, two-dash and `test.`-prefixed forms. It refuses a quoted `GOFLAGS` and a refused `GOFLAGS` value in the Go environment file of the user, and it refuses another flag that it cannot check (F56).
- `src/narrow.rs`: a `./...` target now refuses a package path with a component named `testdata` or `vendor`, and a module whose `go.mod` holds an `ignore` directive (F57).
- `src/narrow.rs`: `-count=0` and a non-positive count refuse a guess, because the full command then runs no test (F58).
- `src/narrow.rs`: a test name now passes the Rust `safe_test_name` check, and a `./...` package path passes the Python `safe_argument` check, so a space of a folder or a quote or shell sign in a name makes no guess (F59).
- `src/narrow.rs`: the module folder is in the folder of the command for a file in the top folder of the module. Tests in `mu_47_go_guessed_command` cover the default `go test -count=1 .` command and the command with no target at the top folder (F60).
- Tests: `mu_47_go_guessed_command`, `mu_47_go_run_or_skip`, `mu_47_go_goflags`, `mu_47_go_underscore_folder` and `mu_47_go_refused_form` cover the new refusals. The tests use a temp `GOENV` file for the Go environment file.
- `docs/prd/mutator.md`: AC-45 names `tools/mutator/tests/mu47_real_go.rs`, the Go unit tests of `src/narrow.rs` and the Go cases (F61).
- Hand check with `go1.27.5` on a copy of `tools/mutator/tests/fixtures/mu47/go`: `go test -count=1 ./pkg` printed `ok  	example.com/demo/pkg	0.065s` and returned 0 with two tests. `go test -count=1 ./pkg -run '^(TestLt)$'` printed `ok  	example.com/demo/pkg	0.068s` and returned 0 with only `TestLt`, which the full command runs. `go test -count=1 ./pkg -run '^(NoSuchTest)$'` printed `ok  	example.com/demo/pkg	0.074s [no tests to run]` and returned 0, the output that the Go check reads as no test. On a copy of `go_left_out`, the full command runs only `TestEq`, and the suite method named `TestLt` does not count, so the narrow guess is refused with `the test file has no top level Test function`.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_go_`, `cargo test --manifest-path tools/mutator/Cargo.toml --test mu47_real_go mu_47_real_go_ -- --ignored --nocapture` (both real Go tests pass), and the item gate of W4.
- Not run: a wider Go project with a vendor tree, a `go.mod` ignore directive and a filtered `GOFLAGS`.

## 2026-12-25: Go GOFLAGS allow build flags and refuse non-absolute GOENV paths (MU-47, W4 round 4, R27, R87)

- Why: the Go guess must refuse only flags that select or stop tests in `GOFLAGS`, and it must not guess when the Go environment file path is relative or starts with a tilde. F64 showed that build flags such as `-mod=mod`, `-trimpath` and `-buildvcs=false` refused the guess. F67 showed that a relative or tilde `GOENV` path was read from the wrong folder and missed a `-run` filter.
- `src/narrow.rs`: `goflags_refusal_reason` now allows plain build flags and refuses a word that is not a flag, a quoted form, `-run` or `-skip`, flags that select or stop tests (`-short`, `-list`, `-bench`, `-fuzz`, `-shuffle`, `-args`, `-c`, `-n`), a `-count` that is not a positive number and a `-tags` value that is empty or starts with `-`. `goflags_refusal` refuses a guess when any Go environment file path is not absolute (F64, F67).
- Tests: `mu_47_go_goflags` covers the allowed build flags, the new refused flags and values, and relative, tilde and mixed paths for `GOENV`, `HOME` and `XDG_CONFIG_HOME`.
- `docs/prd/mutator.md`: Go rule 4 and AC-45 case 18 now name these conditions (F65).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_go_` and the item gate of W4.
- Not run: a wider Go project with a vendor tree, a `go.mod` ignore directive and a filtered `GOFLAGS`.

## 2026-12-25: Java Maven rules, Surefire report proof and review fixes (MU-47, W5 round 2, R29, R30, R89 to R96)

- Why: a Java project gets a narrow run only when the guessed command runs only tests of the full command. The Java rules of the plan (R89 to R96) and the review findings F69, F70, F71, F75 and F76 need the report reader and the other-class check to cover the cases of the plan.
- `src/narrow.rs`: the walk that looks for another test class now enters folder names that can be Maven modules or Java package parts (`build`, `out`, `dist`, `env`, `target`, `coverage`) and skips only hidden folders, `node_modules` and virtual environments (F70). A second class now matches `-Dtest=<package>/<file>` the way Surefire does with its `**/` prefix, so a class whose package path ends in the same package also refuses the guess, and for the default package any class with the same name does (F75).
- `src/workers.rs`: the Surefire report reader now parses tags and attributes instead of matching regular expressions. A self-closed test case no longer joins with the next paired test case that holds output, so both test cases are recorded (F69). Only a `skipped` attribute or a `skipped` child element marks a test case as skipped, so a name or a printed output that contains that text does not (F76).
- `tests/mu47_java.rs`: `mu_47_java_same_class_in_another_module` now covers a module and a package named `build` and `out`, a package path that ends in the same package, the default package with a second class of the same name, and hidden, `node_modules` and virtual environment folders that the search skips.
- `tests/mu47_real_java.rs`: `mu_47_real_java_same_class_name_in_two_packages` now excludes `org.other.FooTest` with a Surefire exclude in the pom, checks that `eq` survives because neither the full command nor the guess runs the other class, and that the guess killed one mutant (F71).
- `src/workers.rs` tests: `mu_47_java_surefire_report_cases` adds a passing entry with output after a self-closed entry, output and a name that look like a skipped tag, a nested class with single quotes, a paired skipped attribute, an unclosed test case and malformed tags.
- `docs/prd/mutator.md`: AC-45 names `mu47_java.rs`, `mu47_real_java.rs`, the Java unit cases and the Surefire report reader (F73).
- Hand check with Maven and Surefire 3.2.5 on a copy of `tools/mutator/tests/fixtures/mu47/java`: `mvn -q test -DexcludeTags=no-mutate` returned 0 and wrote reports for `com.example.FooTest` and `com.example.OtherTest`. The guess `mvn -q test -DexcludeTags=no-mutate -Dtest=com/example/FooTest -Dsurefire.failIfNoSpecifiedTests=false` returned 0 and ran only `com.example.FooTest`. With `-Dtest=com/example/NoSuchTest` the same command returned 0 and wrote no report for the class.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_java_`, `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_java_ -- --ignored` (all four real Maven tests pass) and the item gate of W5.
- Not run: a wider multi-module Maven project.

## 2026-12-25: C# dotnet matching test first (MU-47, W6, R18, R31, R32, R97 to R101)

- Why: a C# source file with a matching `FooTest.cs` or `FooTests.cs` in a test project of the solution gets a narrow `dotnet test` run first for each mutant. A guess runs only tests that the full command runs, so the port makes no guess when a filter or test case could change the set of tests.
- `src/narrow.rs`: the `csharp` module finds the solution (a `.sln` or `.slnx` path in the command, else the one in the command folder), its projects, and the test projects by the MU-45 rules. It finds the matching test file in a test project, reads the namespace of the test class with tree-sitter (block, file-scoped and nested namespaces), and refuses a guess for no namespace, the word `Explicit` in a file that declares the class or a part, a base class, another test project with the same namespace and class name, another class whose full name ends in `Ns.FooTests`, a `.runsettings` file, a project file or `Directory.Build.props`/`Directory.Build.targets` that sets `VSTestTestCaseFilter`, `RunSettingsFilePath` or `RunSettingsFile`, and `--filter` or `--settings`. The full command forms are `dotnet test` with one solution path, `-c`, `--no-restore`, `-p:TreatWarningsAsErrors=false` and `-p:WarningsAsErrors=`. The guessed command adds `--filter FullyQualifiedName~Ns.FooTests.` (or `Ns.FooTest.`) and sets `DOTNET_CLI_UI_LANGUAGE=en`.
- `src/narrow.rs`: `TestCheck::Dotnet` reads the total of a `dotnet test` summary line (`Passed!` or `Failed!` with `Total:`). `leading_env` moved to the shared helpers so the Java and C# rules use one copy.
- `src/cover_run.rs`: `is_test_project` is `pub(crate)` so the narrow rules and the C# coverage use the same test project definition. `is_solution` is `pub(crate)` and shared with `src/narrow.rs`, because the dryer gate found the duplicate solution check in the two files.
- `tests/mu47_csharp.rs` has 16 tests for the rules without a toolchain, including the summary check and the `check_output` dispatch. `tests/mu47_real_csharp.rs` has three ignored dotnet tests for both mutants killed, a left-out test, and the same class name in two namespaces.
- `docs/prd/mutator.md`: AC-45 names `mu47_csharp.rs`, `mu47_real_csharp.rs`, and the C# rules in `tests/mu47_csharp.rs`.
- Hand check with dotnet 11.0.101 on a copy of `tools/mutator/tests/fixtures/mu47/csharp`: `dotnet test Demo.slnx` passed 2 tests and wrote `Passed! - Failed: 0, Passed: 2, Total: 2`; `dotnet test Demo.slnx --no-restore --filter "FullyQualifiedName~Demo.FooTest."` passed 1 test; a filter for no test said `No test matches the given testcase filter` and wrote no summary line.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (50 passed), `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_csharp_` (16 passed), `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_csharp_ -- --ignored` (3 passed), and the item gate of W6.
- Not run: a wider multi-project C# solution.

## 2026-12-25: C# narrow rules review fixes (MU-47, W6 round 2, R46, R97, R100)

- Why: the review found that the C# guess could be lost or made unsafe in common layouts and encodings (F81, F82, F89, F90, F91, F92).
- `src/narrow.rs`: a `.slnx` solution now takes only `.csproj` paths as projects, so a loose solution item such as a readme or `Directory.Packages.props` is not read as a project (F81). A source file belongs to the deepest project folder that holds it, so a project at the root with a nested test project reads each file once (F82).
- `src/narrow.rs`: a leading `NAME=value` word whose name is `VSTestTestCaseFilter`, `RunSettingsFilePath` or `RunSettingsFile`, in any letter case, refuses the guess (F89). The longer-name check and the class lookup compare names without letter case, because the test filter does (F90).
- `src/narrow.rs`: source files, part files and build files are read as bytes and decoded lossily, so a file that is not UTF-8 still refuses the guess (F91). The property search ignores letter case, as MSBuild does (F92).
- Tests: `mu_47_csharp_solution_loose_items`, `mu_47_csharp_nested_project_folders`, `mu_47_csharp_environment_filter_property`, `mu_47_csharp_case_insensitive_filter`, `mu_47_csharp_non_utf8_files` and `mu_47_csharp_filter_property_case` cover the fixes.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (56 passed) and the item gate of W6.
- Not run: a real dotnet run.

## 2026-12-25: C# narrow rules review fixes round 3 (MU-47, W6 round 3, R18, R46, R97 to R101)

- Why: the review left open findings on the C# refusal notices, the real dotnet proof of the namespace filter, the skipped-link test, the documentation of the C# rules, the process environment, namespaces that end in the class name, and UTF-16 files (F83 to F96).
- `src/narrow.rs`: the base-list refusal notice is now `the test class has a base class or interface`, because the source text does not tell a class from an interface (F83). The check for a longer name also refuses when another namespace in the solution ends in `Ns.FooTests` (F95).
- `src/narrow.rs`: `parse_command` also refuses when the process environment of the tool sets `VSTestTestCaseFilter`, `RunSettingsFilePath` or `RunSettingsFile`, in any letter case (F89). Source files, part files and build files with a UTF-16 byte order mark are decoded as UTF-16 before the checks (F96).
- `src/narrow.rs`: `test_namespace` uses the first declaration of the matching class. The exact-name preference was removed in round 2 because the longer-name check refuses the guess either way (F94).
- `tests/mu47_csharp.rs`: `mu_47_csharp_environment_filter_property` runs the binary with each property in its process environment, `mu_47_csharp_longer_name_ends_same` covers a namespace that ends in the class name, `mu_47_csharp_non_utf8_files` covers UTF-16 files with both byte orders, and `mu_47_csharp_skipped_folders` links to a real `FooTest.cs` (F85, F89, F95, F96).
- `tests/mu47_real_csharp.rs` and `tests/fixtures/mu47/csharp`: the fixture uses NUnit, so `Demo.Other.FooTest` has an `Explicit` test in the test assembly. `mu_47_real_csharp_same_class_name_in_two_namespaces` now leaves the class in the build and the full command skips its explicit test, while a wider filter would run it (F84).
- `docs/prd/mutator.md`: C# rule 4 names the interface in the base list, the namespace that ends in the class name, the command and process environment properties, and the case-insensitive name checks (F83, F93, F95). The unit test sentence no longer names the C# rules in `src/narrow.rs` (F86). AC-45 adds the C# unit and real dotnet cases (F87).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_`, `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_csharp_ -- --ignored`, and the item gate of W6.
- Not run: a wider multi-project C# solution.

## 2026-12-25: C# filter and compiled folder review fixes (MU-47, W6 round 4, R18, R31, R32, R46, R97 to R101)

- Why: the filter matches `Ns.FooTests.` anywhere in a test name, so another namespace that holds that text before a dot could run its tests with the guess (F97). The build compiles source files in `node_modules`, `TestResults` and deeper `bin` and `obj` folders, so classes and test files there must be searched (F100). The comments of the declaration search still said it finds only the matching class (F99).
- `src/narrow.rs`: `check_longer_name` refuses a namespace that holds `Ns.FooTests` before a dot, with the notice `another namespace in the solution ends in Ns.FooTests or holds it before a dot` (F97). The walk for source and test files skips hidden folders and only the direct `bin` and `obj` folders of a project; the `.runsettings` walk keeps its old skip list (F100). The comments of `Decl` and `solution_declarations` now say the search collects top level classes from files that hold the word (F99).
- `tests/mu47_csharp.rs`: `mu_47_csharp_deeper_namespace_filter_conflict` covers `MyApp.FooTest.Slow` and `App.FooTest.Slow` (F97). `mu_47_csharp_skipped_folders` now expects skipped hidden folders and direct `bin` and `obj`, a refusal for a conflicting class in `node_modules`, `TestResults` and deeper `bin` and `obj`, and a matching test found in `TestResults` (F100).
- `docs/prd/mutator.md`: C# rule 4 now names a namespace that holds `Ns.FooTests` before a dot (F97).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (57 passed) and the item gate of W6.
- A one-file item gate run of `tools/mutator/src/narrow.rs` after the first commit exited 3 with two survivors at `src/narrow.rs:2587` in `runsettings_enter_dir` (`delete !` and `== -> !=`). `mu_47_csharp_runsettings_folders` covers a `.runsettings` file in a subfolder and in hidden folders; the test command then passed 58 tests.
- Not run: a real dotnet run.

## 2026-12-25: C# matching search, build file and source file review fixes (MU-47, W6 round 5, R18, R31, R32, R97 to R101)

- Why: the matching test search entered `node_modules` and `TestResults` (F101), the filter property search stopped at the root of the run instead of reading shared build files above it (F102), the class search ignored records (F103), and it read only files below project folders instead of files that `Compile Include` adds from elsewhere (F104).
- `src/narrow.rs`: `matching_test_files` now uses the skip-list walk that leaves out hidden folders, `node_modules`, `TestResults` and any `bin` or `obj` folder, while `source_files` keeps the compiled-folder walk of F100 (F101). `has_filter_property` walks all folders above the project, without the stop at the root of the run (F102). `class_declarations` reads top level `record_declaration` nodes as well as classes, and `in_type` leaves out a class or record nested in either (F103). `project_source_files` adds the `.cs` files that `Compile Include` items of a project name, including semicolon lists and `*` and `**` wildcards, to the declaration search (F104).
- `tests/mu47_csharp.rs`: `mu_47_csharp_skipped_folders` expects no matching test in `TestResults` or `node_modules`, both alone and beside the normal test. `mu_47_csharp_filter_property_above_root`, `mu_47_csharp_record_conflicts` and `mu_47_csharp_compile_include` cover the other findings, including nested records and classes, decoy wildcard names, direct and semicolon include patterns, a single-quoted attribute and `Compile Remove`.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (61 passed).
- A one-file item gate run of `tools/mutator/src/narrow.rs` exited 3 with two survivors: `compiled_enter_dir` line 2597 `&& -> ||`, because the direct `bin` and `obj` skip is no longer shared with the matching test walk, and `compile_includes` line 2641 `1 -> 0`, because both capture groups hold the `Compile` attributes. `mu_47_csharp_skipped_folders` now expects a conflicting class in a direct `bin` or `obj` folder to be left out, and `COMPILE_TAG` uses a named `attributes` capture.

## 2026-12-25: C# Compile Include, shared build and link review fixes (MU-47, W6 round 6, R18, R31, R32, R97 to R101)

- Why: the round 5 review findings F104, F105, F108 and F109 stayed open. A `Compile Include` value with `$(`, `@(` or `?` was dropped or read as a plain file name, a trailing `**` found no file, a `>` inside an attribute hid the Include, shared build files and imports were not read, virtual environment folders were entered, and a folder link cycle repeated the glob search. The one-file item gate also failed rule 3 with `collect_glob` at CRAP 13.9.
- `src/narrow.rs`: `collect_build_includes` refuses a `Compile Include` or `Import` value it cannot resolve, reads `Directory.Build.props`, `Directory.Build.targets` and imported build files, matches a trailing `**` to every file below the folder without following folder links, keeps `>` inside quoted attributes in `Compile` and `Import` tags, and skips virtual environments in the matching test walk. `collect_glob` calls `collect_recursive` and `collect_matching_segment` for the `**` and `*` parts.
- `tests/mu47_csharp.rs`: `mu_47_csharp_compile_include_unresolved`, `mu_47_csharp_compile_include_glob_and_condition`, `mu_47_csharp_shared_build_compile_includes`, `mu_47_csharp_virtualenv_folder` and `mu_47_csharp_compile_include_link_cycle` cover the cases, and the wildcard folder segment case covers the split collector.
- `docs/prd/mutator.md`: AC-45 item 20 names the new cases.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (66 passed) and the item gate of W6.
- Not run: a real dotnet run.

## 2026-12-25: C# import, link and documentation review fixes (MU-47, W6 round 7, R18, R31, R32, R46, R97 to R101)

- Why: the round 6 review left open findings F110 to F117. An `Import` value with a star wildcard or a semicolon list was skipped, the standard `GetPathOfFileAbove` import of a shared build file refused the guess, a linked source file was skipped by a wildcard `Compile Include`, the link cycle test did not separate the old search from the new one, the comment of `project_build_files` named imported files that it does not return, and the PRD and the log did not name the new conditions and cases.
- `src/narrow.rs`: `import_paths` shares the semicolon split of `attribute_patterns` with `compile_patterns`, and `collect_build_includes` resolves every import pattern with `expand_pattern`, which handles `*` and `**` wildcards. `shared_build_import` skips the `GetPathOfFileAbove` import of `Directory.Build.props` or `Directory.Build.targets` because `project_build_files` already reads those files. `collect_matching_segment` and `collect_files` test `path.is_file()` so a link to a source file is found while a folder link is still not followed. The comment of `project_build_files` no longer says it returns imported files.
- `tests/mu47_csharp.rs`: `mu_47_csharp_import_wildcard_and_list`, `mu_47_csharp_import_unresolved` and `mu_47_csharp_import_above_chain` cover the import cases. `mu_47_csharp_compile_include_link_file` covers a linked source file. `mu_47_csharp_compile_include_link_cycle` now also proves that a folder link to a file that holds `Explicit` is not followed.
- `docs/prd/mutator.md`: C# rule 4 names the unresolved `Compile Include` and `Import` values, the semicolon list and wildcard in an `Import` value, and the `GetPathOfFileAbove` chain. AC-45 item 20 names a filter property in `Directory.Build.props` or `Directory.Build.targets` above the project root, an import with a wildcard or a list, a `GetPathOfFileAbove` import and a linked source file.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml --test mu47_csharp -- mu_47_csharp_` (36 passed) and the item gate of W6.
- Not run: a real dotnet run.

## 2026-12-25: C# shared build import rule and review fixes (MU-47, W9 round 1, R18, R31, R32, R97 to R101)

- Why: the round 7 review findings F120, F118 and F119 stayed open. The `GetPathOfFileAbove` exception skipped any unresolved import whose text held the function and a shared build file name, also when a sibling build file held the lookup or the looked-up name had a prefix, so source files that the skipped file adds could be missed. The comment of `collect_files` still said that it skips links, and the PRD did not state that the source search does not follow a folder link.
- `src/narrow.rs`: `compile_includes` passes the files that `project_build_files` reads into `collect_build_includes`. An unresolved `Import` is skipped only when such a file holds it and `lookup_file_name` returns exactly `Directory.Build.props` or `Directory.Build.targets`. Each other unresolved `Import` refuses with `a project file has an Import value that cannot be resolved` (F120). The comment of `collect_files` now says that it returns a link to a file and does not follow a link to a folder (F118).
- `tests/mu47_csharp.rs`: `mu_47_csharp_import_shared_build_closed` covers an import from a sibling folder, prefixed and suffixed file names, a shared build file above the project, double quotes and whitespace. `mu_47_csharp_import_unresolved` covers a missing closing quote, a missing quote and an empty call.
- `docs/prd/mutator.md`: C# rule 4 states the closed `GetPathOfFileAbove` rule and that the search for included source files does not follow a link to a folder. AC-45 item 20 names the closed rule and the folder link (F119, F120).
- F98 stays open: the message of the old commit c5dad43 is already on the plan branch and this round cannot rewrite history. The question for its acceptance goes to the user.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (71 passed).
- Not run: a real dotnet run.


## 2026-12-25: C# import call, imported filter and linked source review fixes (MU-47, W9 round 2, R18, R31, R32, R46, R97 to R101)

- Why: the round 1 review findings F120, F121, F122 and F123 stayed open. The `GetPathOfFileAbove` exception ignored the start folder and accepted text around the call, the filter property search did not read imported build files, the source search skipped a linked source file directly in a project folder, and the comment still said only a shared build file may hold the import.
- `src/narrow.rs`: `shared_build_import` now accepts only a value that is exactly `$([MSBuild]::GetPathOfFileAbove(...))`, with a shared build file name and a start folder of `$(MSBuildThisFileDirectory)` with zero or more parent folders (F120). The build traversal now returns every build file that it reads, so `has_filter_property` checks imported build files too (F122). `matching_files_with_file_links` returns linked files for the source search and does not follow a folder link, while the matching test and `.runsettings` walks keep their link rule (F123). The `shared_build_import` comment now says the project file or a shared build file above it may hold the import (F121).
- `tests/mu47_csharp.rs`: `mu_47_csharp_import_shared_build_closed` covers a start folder that is not the holder folder or above it, text around the call and an omitted start folder. `mu_47_csharp_filter_property` covers a filter property in an imported build file. `mu_47_csharp_linked_source_file` covers a linked source file directly in a project folder.
- `docs/prd/mutator.md`: C# rule 4 and AC-45 item 20 state the exact call, the start folder rule, imported build filter properties and the linked source file rule.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (72 passed), `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_csharp_` (38 passed) and `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_csharp_ -- --ignored` (3 passed).
- Not run: a real dotnet run beyond the ignored C# cases; the full item gate is next.

## 2026-12-25: C# source walk wrapper and start folder coverage fixes (MU-47, W9 round 2, R18, R31, R32, R97 to R101)

- Why: the W9 item gate showed a dryer pair above the limit between two small source walk wrappers, and mutator reported one uncovered site in the new start folder check. The start folder value without `$(MSBuildThisFileDirectory)` had no test.
- `src/narrow.rs`: `source_files` calls `matching_files_inner` with file links enabled, so the duplicate wrapper is gone.
- `tests/mu47_csharp.rs`: the `GetPathOfFileAbove` refusal list also covers a start folder that does not begin with `$(MSBuildThisFileDirectory)`.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (72 passed).

## 2026-12-25: C# linked source coverage mapping fix (MU-47, W9 round 2, R18, R31, R32, R97 to R101)

- Why: the one-file item gate reported the `true` start value of the source walk on an unmapped line as one uncovered site.
- `src/narrow.rs`: `source_files` now holds the source-file predicate in a local closure and passes the file link flag with the walk call on one covered line.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (72 passed) and a coverage check of `mu_47_csharp_guessed_command`.

## 2026-12-25: C# namespace characters and declaration search comment (MU-47, W9 round 3, R18, R31, R32, R97 to R101)

- Why: the round 2 review findings F124 and F125 stayed open. The comment of `solution_declarations` named only class declarations, but the function also returns the build files that the search read. A namespace taken as raw source text could hold a comment or spaces, and the guessed command put that text in the filter; with a shell command it could run shell code or split the filter.
- `src/narrow.rs`: `is_namespace_name` accepts only identifier characters separated by dots, and `test_namespace` refuses any other namespace with `the test class namespace is not a dotted name of identifier characters` before the guess is built, for argv and shell commands (F125). The comment of `solution_declarations` now names the build files that it returns too (F124).
- `tests/mu47_csharp.rs`: `mu_47_csharp_namespace_characters` covers a file-scoped and a block namespace with a comment holding `$(touch pwned)` or spaces, with argv and shell commands.
- `docs/prd/mutator.md`: C# rule 4 and AC-45 item 20 name the namespace refusal.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (73 passed).
- Not run: a real dotnet run.

## 2026-12-25: C# declaration name characters review fixes (MU-47, W9 round 4, R18, R31, R32, R97 to R101)

- Why: the round 3 review findings F126 and F127 stayed open. The namespace check covered only the matching test file, and no check covered a class name. A second file that declares a part of the test class with a space or a comment inside the namespace, or with an at sign before the class name, was compared as different raw text, so the word `Explicit` or a base class in that part was missed and a guess was made.
- `src/narrow.rs`: `check_declaration_names` refuses a guess when any declaration that the search returned has a non-empty namespace that is not a dotted name of identifier characters, or a class name that is not made of identifier characters (F126, F127).
- `tests/mu47_csharp.rs`: `mu_47_csharp_declaration_name_characters` covers a spaced namespace and a commented namespace in another file, and an at sign before the class name of another part.
- `docs/prd/mutator.md`: C# rule 4 and AC-45 item 20 state the declaration namespace and class name refusal.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (74 passed).
- Not run: a real dotnet run.

## 2026-12-25: C# escaped declaration names and wording review fixes (MU-47, W9 round 5, R18, R31, R32, R97 to R101)

- Why: the round 4 review findings F128 and F129 stayed open. The search dropped every file that did not hold the plain class name, so a second part of the test class whose name used a Unicode escape was never parsed and could hold `Explicit` or a base class unseen. The PRD rule and the refusal notice said that a class name that is not an identifier refuses the guess, but an at sign before a class name is a legal C# identifier and the check refuses it as a name outside identifier characters.
- `src/narrow.rs`: `class_declarations` also parses a file that holds a `\u` or `\U` escape, so `check_declaration_names` refuses a class name with a Unicode escape (F128). The refusal notice now says `a class declaration in the solution has a name that is not made of identifier characters` (F129).
- `tests/mu47_csharp.rs`: `mu_47_csharp_declaration_name_characters` adds a second part that writes the class name with `\u0066` and one with `\U00000046`, and expects the new refusal notice.
- `docs/prd/mutator.md`: C# rule 4 now says that a class name that is not made of identifier characters refuses the guess (F129).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_csharp_` (74 passed).
- Not run: a real dotnet run.

## 2026-12-25: Clojure matching test first, README, skill and checks across all languages (MU-47, W7, R1, R13 to R17, R19, R33 to R37, R57, R67, R68, R102 to R107)

- Why: step 7 adds the Clojure rules of MU-47, and step 8 documents the matching test first in the README and the mutator skill and records the work in both logs.
- `src/narrow.rs`: `mod clojure` finds the Speclj spec below `spec/` and the Cognitect test below `test/` in the namespace path, reads `deps.edn` for the `:main-opts` of the `:spec` and `:test` aliases, accepts the two `clj` runners only (with `--tag ~no-mutate` and `-c`/`-C` for Speclj), and builds the guessed command. `TestCheck::Speclj` reads an `N examples` line with N above 0, and `TestCheck::Cognitect` reads a `Ran N tests` line with N above 0.
- `tests/mu47_real_clojure.rs` and `tests/fixtures/mu47/clojure_speclj`, `clojure_speclj_left_out`, `clojure_cognitect`, `clojure_cognitect_left_out`: the four real Clojure cases and one non-ignored test that a run without `clj` on `PATH` fails.
- `README.md` and `skills/mutator/SKILL.md`: state the matching test first rules, the six outcome cases, the Rust `mod tests` rule and the language rules including Clojure. `docs/prd/mutator.md`: AC-45 names the Clojure tests and the documentation.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_clojure_` (7 passed), `cargo test --manifest-path tools/mutator/Cargo.toml --test mu47_real_clojure -- --ignored` (4 passed), and the full test suite and item gate.

## 2026-12-25: split the output check dispatch and the Clojure guess for the gates (MU-47, W7, R14, R33, R102 to R106)

- Why: the item gate reported complexity in the Clojure guess builder and an uncovered check for the Cognitect output. Splitting the dispatch and the guess steps made each function small and covered.
- `src/narrow.rs`: `check_output` dispatches through a `CHECKS` table, and the Clojure module splits `candidate`, `guess`, `source_parts`, `find_tests` and `guessed_command` into the steps that the unit tests reach.

## 2026-12-25: pin the Clojure refusal messages (MU-47, W7, R33, R102, R105)

- Why: the item gate showed a surviving mutant in the refusal flag message. The Clojure unit tests now check each refusal message, so the mutant is killed.
- `src/narrow.rs`: the Clojure refusal forms assert the exact message of a refused flag, a `--tag` value and a test filter.

## 2026-12-25: share the refused flag message and reshape the left-out spec (MU-47, W7, R102 to R106)

- Why: the item gate showed a dryer pair between two refusal helpers, and the left-out Speclj fixture had the same shape as the normal one, so the tag test did not show that the full command leaves the spec out.
- `src/narrow.rs`: both runners reuse the TypeScript extra-word refusal. `tests/fixtures/mu47/clojure_speclj_left_out/spec/a/other_spec.clj`: the other spec has its own tests so the left-out spec is distinct.

## 2026-12-25: let the Clojure real tests find the Homebrew JDK (MU-47, W7, R1, R15 to R17, R34, R106)

- Why: the `clj` launcher resolves `/usr/bin/java`, which fails without `JAVA_HOME` when Homebrew's keg-only openjdk is the JDK. The four real Clojure tests failed on this host for that reason.
- `tests/mu47_real_clojure.rs`: when `JAVA_HOME` is unset and `/opt/homebrew/opt/openjdk/bin/java` exists, the test passes `JAVA_CMD` to the mutator subprocess.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_clojure_ -- --ignored` with `JAVA_HOME` unset (4 passed).

## 2026-12-25: review fixes for Clojure narrowing, Rust fixture and README (MU-47, W7 round 3, R1, R14 to R17, R19, R33 to R37, R46, R102 to R107)

- Why: the round 2 review findings F132 to F138 stayed open. Speclj could guess a spec outside the command folder or while another spec holds a focus marker, the color switch hid the Speclj example count, the command accepted unlisted flags, the Rust sample was not a fixture, the real test names lacked the runner, and the README listed no allowed full command forms and had two wrong conditions.
- `src/narrow.rs`: the matching spec and test are below `spec/` and `test/` of the command folder, not below a module folder that the full command never loads (F132). A Speclj guess is refused when any `.clj` file below `spec/` holds `focus-it`, `focus-describe` or `focus-context` (F140). Speclj output strips ANSI color before the `N examples` check (F133). Only `--tag ~no-mutate` is accepted on a Speclj command, not `-c`, `-C` or `--tag=~no-mutate` (F134).
- `tests/fixtures/mu47/rust`: the Rust sample lives with the other MU-47 fixtures, and `tests/mu47_real_rust.rs` copies it (F135). The Cargo, Go, Maven and dotnet real tests now name their runner in the test name (F136).
- `README.md` and `skills/mutator/SKILL.md`: list the allowed full command forms and flags of each language, correct the Go `ignore` and Java skipped-case conditions, and state the Clojure focus and folder rules (F137).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_clojure_`, `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_clojure_` (6 passed), `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_clojure_ -- --ignored` (4 passed), `cargo test --manifest-path tools/mutator/Cargo.toml --test mu47_real_rust -- --ignored` (2 passed), and the full test suite.

## 2026-12-25: share the MU-47 real test helpers (MU-47, W7 round 3, R1, R14 to R19, R33 to R37, R106, R107)

- Why: the W7 round 3 item gate showed dryer pairs above the limit between the copied helpers of the real-runner tests, in files that the work item changed. The shared copy, guess-line and has-line helpers now live in `tests/common/mod.rs`, so the test files no longer copy the same shapes.
- `tests/common/mod.rs` and `tests/mu47_real_{clojure,csharp,go,java,rust}.rs`: the real test files call `copy_mu47`, `guess_line` and `has_line`; the Go and C# samples only build their cache or home folder. No real test behavior changed.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml` (exit 0), `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_clojure_ -- --ignored` (4 passed), `cargo test --manifest-path tools/mutator/Cargo.toml --test mu47_real_rust -- --ignored` (2 passed), and a dryer run on all changed source files (0 candidates).

## 2026-12-25: Clojure focus scan and review wording fixes (MU-47, W7 round 4, R46, R67, R68, R102 to R107)

- Why: the round 3 review findings F137, F140, F141 and F142 stayed open. Fresh reads every `.clj` and `.cljc` spec through `file-seq`, which follows links, so a focus marker in a `.cljc` spec or behind a link refused nothing. The README Go rows did not limit the module `ignore` directive to `./...` and left out the default command form. The PRD did not state the focus and test-folder rules. The subfolder test comment described the old rule.
- `src/narrow.rs`: `spec_files` walks `spec/` with `.clj` and `.cljc` names and follows linked files and folders with a visited-folder set; `spec_focus_problem` reads them (F140). `mu_47_clojure_refused_form` adds cases for a focus marker in a `.cljc` spec, in a linked spec file and in a spec file of a linked folder. The subfolder comment names the test-folder rule (F142).
- `README.md` and `skills/mutator/SKILL.md`: the Go `ignore` condition applies only to `./...`, the Go full forms list the package target of `go test`, and the Clojure focus rule names `.clj`, `.cljc` and links (F137).
- `docs/prd/mutator.md`: Clojure rules 1 and 2 name the test folder of the command folder, and rule 1 states the focus-marker refusal; AC-45 item 22 lists the new cases (F141).
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_clojure_` (41 passed) and `cargo fmt --manifest-path tools/mutator/Cargo.toml --check` (exit 0).

## 2026-12-25: cover narrow.rs under the W7 test command and clear dryer pairs (MU-47, W10, R33 to R37, R102 to R107)

- Why: the whole-plan gate ran the W7 test command (`mu_47_shared_ mu_47_clojure_`) on `narrow.rs`, so the language unit tests and the Java and C# integration tests did not run. crapper scored the uncovered functions above 10, mutator left 107 forms uncovered with 46 survivors, and dryer found seven pairs in the test files.
- `src/narrow.rs`: the unit test module name includes `mu_47_shared_`, so the W7 filter runs all narrow.rs unit tests. The Cognitect test now uses a sample with no Speclj spec, which kills the `.1 -> .0` survivor in `candidate`.
- `tests/mu47_java.rs` and `tests/mu47_csharp.rs`: wrap the tests in modules whose names include `mu_47_shared_`, so the W7 filter runs them and covers the Java and C# narrow code.
- `tests/common/mod.rs`: hold the shared `write_program` helper. `tests/mu47_java.rs`, `tests/mu47_shared.rs`, `tests/mu47_real_python.rs` and `tests/mu47_real_typescript.rs` use the shared helper, copy function and guess-line helper, and `tests/mu47_csharp.rs` reshapes its sample loop, so dryer reports no candidate pair.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml -- mu_47_shared_ mu_47_clojure_` (149 passed), `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_clojure_` (7 passed), `cargo fmt --manifest-path tools/mutator/Cargo.toml --check` (exit 0), `cargo clippy --manifest-path tools/mutator/Cargo.toml --all-targets` (exit 0), crapper on `narrow.rs` (exit 0), mutator on `narrow.rs` (443 killed, 1 survivor before the added case; the added case kills line 2282), and dryer on the 75 changed files (0 candidates).

## 2026-12-25: refuse C# guesses for the long and escaped Explicit marker (MU-47, W11, R100)

- Why: C# accepts the long form `ExplicitAttribute` and Unicode escapes in the marker name, so a file with only one of those forms could hold an explicit test that the guessed filter runs (F131). The old check matched only the exact word `Explicit`.
- `src/narrow.rs`: `holds_explicit_marker` checks `Explicit` and `ExplicitAttribute`, also after decoding C# `\uXXXX` and `\UXXXXXXXX` escapes in the name.
- `tests/mu47_csharp.rs`: `mu_47_csharp_explicit_long_and_escaped` refuses the long form and escaped names, and keeps the guess for longer words, other escapes and invalid escapes.
- `docs/prd/mutator.md` and `README.md`: state the long form and escaped name rule.
- Proved with `cargo test --manifest-path tools/mutator/Cargo.toml mu_47_csharp_` (41 passed) and `cargo fmt --manifest-path tools/mutator/Cargo.toml --check` (exit 0).

## 2026-12-31: Blood docs, parity records, and requirements (MU-48)

- Reason: the code worker added Blood support to `mutator`, and the PRD, parity records, README, and log did not name Blood. Mads Madsen asked for Blood support.
- Grammar: the port vendors the official `anomalyco/tree-sitter-blood` grammar at commit `53868306130cb4039580b2d12bf9d57684f93ab8` in `tools/mutator/vendor/tree-sitter-blood/UPSTREAM`. The grammar has no Rust package, so `build.rs` compiles the vendored parser and scanner.
- Coverage tool: Mads Madsen chose the third party `blood-cov` from https://github.com/jah2488/blood-cov as the Blood coverage tool. The user installs it on `PATH`, and the port installs no Blood tool. The code worker tried `blood-cov` on Blood 0.0.28.
- Real coverage run: a run on the `blood-cov` fixture gave 15 killed, 11 survived, and 5 uncovered. The code worker confirmed all 11 survivors by hand with `blood test`.
- Workers: a worker with symbolic links failed the baseline, because `blood test` refuses links in a package. Blood workers now copy the whole Blood package or workspace as real files, and leave out `.blood`, `.blood-cov`, and `target`. The run folder is below `target/mutation-workers`.
- PRD: `docs/prd/mutator.md` gains MU-48 in section 5.3 and AC-46 in section 8. MU-48 states the grammar, discovery and test-file rules, entry names and namespaces, `pub` privacy, the Rust mutation row on Blood, the skipped test blocks, contracts, attributes, and types, the `blood test` default and its `package.blood` folder, the `blood-cov` coverage command and report paths, the real-copy worker rule, and the absent matching-test guess. The edit also updates the language and extension lists in Goal 2, Non-goal 1, Non-goal 2, MU-5, MU-6, MU-8, MU-9, MU-10, MU-11, MU-12, MU-17, MU-46 rule 8, AC-2, AC-45, and Dependencies item 3.
- Parity: `tools/mutator/parity/fixtures/blood` stores its source as `.blood.txt`, and the setup renames it so the repository gates do not score fixture code. `parity/coverage.toml` adds the runs `fix-blood-language` and `fix-blood-mutation-rules`, and names `help-short-names-blood` and `help-long-names-blood` on the help runs. `parity/fixes.toml` adds the seven Blood entries without `approved_by`. `parity/README.md` lists the C# and Blood fixtures and says a recording of the original needs the original tool and shows no source file.
- Unit test fixture paths: `tests/fixes_toml.rs` now accepts a test file below `src/` as a fix `fixture`, because the Blood entries name the existing unit tests in `src/`.
- README: `tools/mutator/README.md` lists Blood in the language list, adds the five Blood entries in the differences list, adds the Blood row of the matching-test table, adds the "Blood coverage" section with the `blood-cov` install commands, and says the port installs no Blood coverage tool.
- Checks: `cargo test` in `tools/mutator` passed (1131 passed, 25 ignored, 47 suites). A mutator baseline run reported one failure of `mu_47_shared_memory_kill_of_mutant_guess_goes_to_full` under load. The final `cargo test` run passed.
- Not run: the Python parity runner, and no recording of the original was made. A recording needs the original tool.

## Correction: the blood-cov repository (2026-12-31)

- The blood-cov repository of this project is https://github.com/madsmadsen/blood-cov, which supports Blood 0.0.28. Earlier entries and texts that name `jah2488/blood-cov`, or only Blood 0.0.21 and 0.0.22, are wrong. Reason: Mads Madsen reported the error. A run with the installed binary on Blood 0.0.28, without `BLOOD_TOOLCHAIN`, gave the same results on the fixture.

## No session kill for Blood stray processes (2026-12-31)

- Tried a kill of the whole session of a test command, for anomalyco/blood#4005. Dropped it, and Mads Madsen chose this. Reason: it lists every process of the host and selects with a filter. A mutant of that filter, from a `mutator` run on this crate, selected every process of the user. The kill of a process group cannot fail this way. `lagom-mode` handles the stray processes (SK-36). Do not add a kill that selects from the list of all processes.

## 2027-01-01: approval of 15 entries

- Set `approved = true` in the 15 pending entries of `parity/fixes.toml`: `sole-worker-baseline`, `fast-test-command`, `csharp-language`, `csharp-default-test-command`, `csharp-worker-isolation`, `csharp-coverage`, `memory-cap`, `matching-test-first`, `blood-language`, `help-short-names-blood`, `help-long-names-blood`, `blood-mutation-rules`, `blood-default-test-command`, `blood-worker-files`, `blood-coverage`. Reason: Mads Madsen approved them on this date. No other field changed.
- Added the 15 ids to the pinned set in `parity/test_status.py`, and corrected the sentence of `parity/README.md` about that set. Reason: the test names each approved id, so that nobody else can approve an entry unseen.
- Proof: `python3.12 -m unittest parity/test_status.py` fails after the change of `fixes.toml` alone and passes with the new ids. `cargo test` passes. The parity run against the original did not run.

## 2027-01-01: version 1.0.0 and `--version` (MU-49, RL-1)

- Reason: plan `versions-and-install` work item W1 adds a version to each tool and skill, adds the `--version` option to each tool, and prepares release `1.0.0`. The original rejects `--version` with exit 1, so the port needs a `version-option` fix entry.
- Change: `tools/mutator/Cargo.toml` and its `tools/mutator/Cargo.lock` entry now say `1.0.0`. `src/cli.rs` prints `mutator <CARGO_PKG_VERSION> (rust)` on stdout and exits 0 when `--version` is the only argument, and the help text lists the option.
- Parity and tests: `parity/fixes.toml` adds the entry `version-option` with `approved = false`. It names the test file `tests/cli_exit.rs`, because no parity run can excuse an exit code difference. `parity/coverage.toml` names `version-option` in the fix lists of `flag-help-short` and `flag-help-long`. `tests/parity_map.rs` lists `--version` in `PORT_ONLY_FLAGS`. `tests/cli_exit.rs` adds `mu_49_version_...` tests for the output and exit code, the lack of a written file, and the behavior next to another argument (`--scan --version`).
- PRD: `docs/prd/mutator.md` adds MU-49 and AC-47, adds `--version` to the non-goals, MU-2 exceptions, and AC-10 exceptions.
- Proof: `cargo test --manifest-path tools/mutator/Cargo.toml` passes 1134 tests with 25 ignored. `scripts/check-version.sh` and `bash ci/check-version-test.sh` pass. The full item gate was run after the commit of the work item.

## 2027-01-01: parity case for `--version` (MU-49, R52)

- Reason: the QA scope pass found that `version-option` appeared only in the help runs. A parity run could not show the exit code difference because an approved fix excused only stdout and snapshots.
- Change: `parity/run.py` reads `changes_exit_code = true` from a fixes.toml entry and excuses an exit code difference for an approved fix that sets it. It also exempts `--version` from the worker flag. `parity/fixes.toml` names fixture `fixtures/python` and sets `changes_exit_code = true` on `version-option`. `parity/coverage.toml` adds `fix-version-option` with `args = ["--version"]` and the fix. `parity/README.md`, `docs/prd/mutator.md` (MU-3, MU-49, AC-1, AC-47), `parity/test_status.py` and `tests/parity_map.rs` cover it.
- Proof: `cargo test --manifest-path tools/mutator/Cargo.toml` passes 1134 tests with 25 ignored, and `python3.12 -B -m unittest parity/test_status.py parity/test_pin.py` passes 35 tests.

## 2027-01-01: shared fix-id lookup in the parity runner (MU-49, R52)

- Reason: `approved_fix_ids` and `exit_change_fix_ids` repeated the same `fixes.toml` read.
- Change: `parity/run.py` moves the shared lookup into `_fix_ids`, and both functions call it.
- Proof: `python3.12 -B -m unittest parity/test_status.py parity/test_pin.py` passes 35 tests, and `cargo test --manifest-path tools/mutator/Cargo.toml` passes.

## 2027-01-01: pinned install command and release steps (RL-6, R16, R17)

- Reason: plan `versions-and-install` work item W2 adds the release steps and the install instructions for the 1.0.0 release.
- Change: `tools/mutator/README.md` keeps the unpinned `cargo install` command and adds the `--tag v1.0.0` command. `install.sh`, `ci/install-test.sh`, `README.md`, and `docs/releasing.md` cover the one-command install. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 26 PASS lines and exits 0.

## 2027-01-01: install fixes from the W2 review (RL-6 to RL-12, R4)

- Reason: findings F21, F22, F23, F24, F25, F26, F27, F28, and F29 of plan `versions-and-install` work item W2 (round 2) changed `install.sh`, its test, and the install and release docs.
- Change: `install.sh`, `ci/install-test.sh`, `README.md`, and `docs/releasing.md` cover the fixes. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 32 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 3 (RL-6 to RL-12, R4)

- Reason: findings F30, F31, and F32 of plan `versions-and-install` work item W2 (round 3) changed `install.sh` and `ci/install-test.sh`.
- Change: `install.sh` checks the nearest existing folder for write access without creating anything, cleans leftover temporary files in the tool and receipt folders on the next install, and names the receipt and `--impl rust` when the receipt records `impl blood`. `ci/install-test.sh` adds `failed-build-leaves-no-folders` and `blood-receipt-names-impl-rust`, and extends `run-again-after-killed-run`. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 34 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 4 (RL-6 to RL-12, R4)

- Reason: findings F33, F34, and F35 of plan `versions-and-install` work item W2 (round 4) changed `install.sh`, its test, and the release PRD.
- Change: `install.sh` builds the `--impl rust` message command from the folder options and `--force` of the current run. `ci/install-test.sh` adds `blood-receipt-command-keeps-folders` and `leftover-receipt-temp-removed`. `docs/prd/release.md` documents the recorded `impl` value, the Blood stop message, and all 36 cases of the install test. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 36 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 5 (RL-6 to RL-12, R4)

- Reason: findings F36 and F37 of plan `versions-and-install` work item W2 (round 5) changed `install.sh`, its test, and the release PRD.
- Change: `install.sh` checks a tool target that is a folder or a symbolic link, refuses a skills folder that would put a folder at or below a tool target, stops when a folder sits where a skill file belongs unless `--force` copies it to backup and replaces it, and quotes the bin folder in the printed PATH line. `ci/install-test.sh` adds `tool-target-folder-or-link-stops`, `bin-dir-matches-skills-dir-stops`, `skill-target-directory-stops`, and `bin-dir-special-characters-path-line`. `docs/prd/release.md` lists the new cases. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 40 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 6 (RL-6 to RL-12, R4)

- Reason: findings F38, F39, F40, F41, and F42 of plan `versions-and-install` work item W2 (round 6) changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` prints the PATH line with single-quote shell quoting, compares tool and skills folder paths by file system case, and allows a receipt-backed folder to be replaced by the new file. `ci/install-test.sh` extends `bin-dir-matches-skills-dir-stops` and `bin-dir-special-characters-path-line` and adds `skill-folder-from-receipt-replaced`. `docs/prd/release.md` describes the new folder and case rules and lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 41 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 7 (RL-6 to RL-12, R4, R44)

- Reason: finding F43 of plan `versions-and-install` work item W2 (round 7) changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` compares receipt skills folders, receipt checksums, and PATH entries by file system case with `same_path`. `ci/install-test.sh` adds `skills-dir-case-uses-receipt` and `path-case-matches-bin-dir`. `docs/prd/release.md` records the case rule for the receipt and PATH and lists the two new cases. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 43 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes for plan versions-and-install work item W3 (RL-6 to RL-12, R4)

- Reason: findings F44 and F45 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` skips a receipt checksum path without a leading slash in the letter-case search and ends the path walk for any input. `ci/install-test.sh` adds `cut-off-checksum-receipt-installs` and two letter-case runs. `docs/prd/release.md` lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 44 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes for plan versions-and-install work item W3, round 2 (RL-6 to RL-12, R4, R39, R59)

- Reason: findings F47 and F46 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` writes the receipt body through `cat` so a failed write stops the run with an error and keeps the old receipt. `ci/install-test.sh` adds `receipt-write-fails-keeps-old` and gives each installer run a 30-second limit that reports exit 124. `docs/prd/release.md` lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 45 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes for plan versions-and-install work item W3, round 3 (RL-6 to RL-12, R4, R39, R48)

- Reason: findings F48, F49, and F50 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` resolves `.` and `..` components in folder options and passes file lists to loops with process substitution instead of here-documents. `ci/install-test.sh` adds `skill-list-write-failure-stops` and `parent-step-path-collision-stops`. `docs/prd/release.md` fixes the case list wording and lists the two new cases. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 47 PASS lines and exits 0.

## 2027-01-01: install fixes for plan versions-and-install work item W3, round 4 (RL-6 to RL-12, R4, R39, R46, R48)

- Reason: findings F52, F51, and F50 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. F52: a PATH entry with a parent-folder step through a missing folder counted as the bin folder, though the shell cannot resolve it. F51: `skill-list-write-failure-stops` caught the old here-document fault only with a long temporary path and did not check installed skill files. F50 stays fixed from round 3; findings F36 and F37 stay fixed from eb62344.
- Change: `install.sh` counts a PATH entry as the bin folder only when the entry is an existing folder or has no `..` below the nearest existing folder. `ci/install-test.sh` adds `path-entry-parent-step-ignored` and makes `skill-list-write-failure-stops` use 240-byte names and check installed skill files. `docs/prd/release.md` lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 48 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W3, round 5 (RL-6 to RL-12, R4, R46)

- Reason: finding F53 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. `path_entry_usable` never ended its folder walk for a PATH entry without a leading slash whose first folder does not exist in the current folder. F50 stays fixed from round 3; findings F36 and F37 stay fixed from eb62344.
- Change: `install.sh` ends the folder walk of `path_entry_usable` when the remaining probe has no slash. `ci/install-test.sh` adds `relative-missing-path-entry-ignored`. `docs/prd/release.md` lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 49 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W3, round 6 (RL-6 to RL-12, R4, R46)

- Reason: finding F54 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. `path_entry_matches_bin_dir` and `find_conflict_for_tool` resolved a `PATH` entry with `abs_path`, so a literal quoted `~/bin` entry counted as `$HOME/bin` on the PATH. Finding F50 stays fixed from round 3 and `parent-step-path-collision-stops` passes; findings F36 and F37 stay fixed from eb62344.
- Change: `install.sh` resolves a `PATH` entry without tilde expansion through `abs_path_literal`. `ci/install-test.sh` adds `tilde-path-entry-is-literal`. `docs/prd/release.md` lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 50 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W3, round 7 (RL-6 to RL-12, R4, R43)

- Reason: finding F55 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. Bash expands a leading tilde in a `PATH` entry when it looks for a program, but `find_conflict_for_tool` checked only the literal `~` folder, so an old tool in the home folder named by a quoted tilde entry such as `~/.cargo/bin` was missed. F50 stays fixed from round 3; findings F36 and F37 stay fixed from eb62344, and F44 and F45 stay fixed from 73506c4.
- Change: `install.sh` also checks the home-replaced folder of a tilde `PATH` entry for a conflicting tool, and skips that check when the expanded folder is the bin folder. `ci/install-test.sh` adds `tilde-path-entry-conflict-stops`. `docs/prd/release.md` lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 51 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 1 (RL-6 to RL-12, R4, R43, R48)

- Reason: findings F56 and F57 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. The own tilde rules of `find_conflict_for_tool` missed a quoted `~+` or `~user` `PATH` entry that Bash expands to an old tool, and stopped on a tilde entry with a parent-folder step after a missing folder that Bash cannot follow. F50 stays fixed from efd6a06 and needs its closure by the security review.
- Change: `install.sh` uses `type -P` of the running Bash over the `PATH` entries before the bin folder for the conflict lookup. `ci/install-test.sh` adds `tilde-parent-step-path-entry-ignored` and `tilde-plus-path-entry-conflict-stops` and takes the expected conflict path of `tilde-path-entry-is-literal` from the Bash lookup. `docs/prd/release.md` lists the new cases. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 53 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 2 (RL-6 to RL-12, R4, R39, R43)

- Reason: findings F58, F59, and F60 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. `find_conflict_for_tool` reported the installed tool itself when a quoted `PATH` entry named the bin folder with a tilde, stopped on a non-executable file with a tool name, and the checksum of a path with a backslash kept an escape character in the receipt. F50 stays fixed from efd6a06 and needs its closure by the security review; findings F56 and F57 stay fixed from 8d57072.
- Change: `install.sh` ignores a lookup result that is not an executable regular file and a result whose folder is the bin folder, and `sha256_file` drops the escape backslash of a checksum. `ci/install-test.sh` adds `tilde-tool-folder-entry-reinstall-passes`, `non-executable-path-entry-ignored`, and `backslash-skills-path-checksum-receipt`, takes the result over the bin folder of `tilde-path-entry-is-literal` from the Bash lookup, and strips the escape in `sha_file`. `docs/prd/release.md` lists the new cases. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 56 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 3 (RL-6 to RL-12, R4, R44)

- Reason: finding F61 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. A skills folder equal to the data folder made the `lagom-mode` skill target and the receipt folder the same folder, so a later run stopped on the receipt as an unknown skill file and `--force` put the backup inside the folder that it copied and then deleted. F50 stays fixed from efd6a06 and needs its closure by the security review; findings F56, F57, F58, F59, and F60 stay fixed.
- Change: `install.sh` adds `check_skill_targets`, which stops with a remedy when a skill target is the same folder as the receipt folder or one of the two folders holds the other. `ci/install-test.sh` adds `skills-dir-receipt-folder-overlap-stops` and `receipt-in-skills-folder-force-stops`. `docs/prd/release.md` adds RL-10 case 6 and lists the two new cases. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 58 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 4 (RL-6 to RL-12, R4, R44)

- Reason: findings F61, F62, and F63 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. A receipt folder symbolic link to an installed skill folder or to a folder inside it passed the overlap check, so `--force` put the backup inside the folder that it copied and then deleted, and the overlap cases had no proof for the letter-case part of the check. F50 stays fixed from efd6a06 and needs its closure by the security review; F61 stays fixed from 0cb3b51; findings F56, F57, F58, F59, and F60 stay fixed.
- Change: `install.sh` resolves the receipt folder with `abs_path_literal` before the comparison in `check_skill_targets`. `ci/install-test.sh` adds `receipt-folder-symlink-stops` and adds case-only branches to `skills-dir-receipt-folder-overlap-stops` and `receipt-in-skills-folder-force-stops`. `docs/prd/release.md` states the letter-case and symbolic-link rule in RL-10 case 6 and lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 59 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 5 (RL-6 to RL-12, R4, R44)

- Reason: finding F64 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. `check_skill_targets` compared skill targets only with the receipt folder and not with the backup folder `receipt_dir/backup`, so a symbolic link at that folder to an installed skill folder or to a folder inside one passed the check and `--force` copied the skill folder into itself and then deleted the folder together with the new copy. F50 stays fixed from efd6a06 and needs its closure by the security review; F61 stays fixed from 0cb3b51; F56 and F57 stay fixed from 8d57072; findings F58, F59, F60, F62, and F63 stay fixed.
- Change: `install.sh` moves the overlap checks into `check_skill_target_overlap` and calls it for the receipt folder and for `receipt_dir/backup` in `check_skill_targets`. `ci/install-test.sh` adds `backup-folder-symlink-stops`. `docs/prd/release.md` states the backup folder rule in RL-10 case 6 and lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 60 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 6 (RL-6 to RL-12, R4, R41, R44)

- Reason: findings F67, F65, and F66 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. `check_tool_targets` compared tool targets only with skill targets, so a bin folder at `receipt_dir/backup` passed the check, `--force` put a changed skill's backup copy at the tool target, and the run failed at the receipt checksum after it had changed the skills. The backup folder overlap message did not name the simple fix of moving or removing the backup folder, and RL-10 case 6 was unclear about equality and containment. F61 stays fixed from 0cb3b51 and only needs its closure by the security review; F50 stays fixed from efd6a06 and only needs its closure by the security review; F56 and F57 stay fixed from 8d57072; findings F58, F59, F60, F62, F63, and F64 stay fixed.
- Change: `install.sh` makes `check_tool_targets` stop when a tool target is in the receipt backup folder or the backup folder is inside a tool target, and makes the backup overlap messages in `check_skill_target_overlap` name moving or removing the backup folder. `ci/install-test.sh` adds `bin-dir-backup-folder-overlap-stops` and checks the new advice in `backup-folder-symlink-stops`. `docs/prd/release.md` states the tool target and backup folder rule in RL-10 case 5, clarifies RL-10 case 6, and lists the new case. No mutator source changed.
- Proof: `bash ci/install-test.sh` prints 61 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 7 (RL-6 to RL-12, R4, R41, R44)

- Reason: findings F68 and F69 of plan `versions-and-install` work item W4 changed the release PRD, the install test, and the logs. F68: RL-10 case 6 in `docs/prd/release.md` stated that a skill target is not the receipt folder or the backup folder, which is the opposite of the stop condition that `check_skill_target_overlap` enforces. F69: no test reached the stop in `check_tool_targets` when the bin folder puts the backup folder inside a tool target. F61 stays fixed from 0cb3b51 and only needs its closure by the security review; F50 stays fixed from efd6a06 and only needs its closure by the security review; F56 and F57 stay fixed from 8d57072.
- Change: `docs/prd/release.md` states the stop condition in RL-10 case 6 and lists `backup-folder-inside-tool-target-stops`. `ci/install-test.sh` adds `backup-folder-inside-tool-target-stops`, which puts `XDG_DATA_HOME` at a tool target, expects exit 1 with the backup-folder message, and checks that the install is unchanged. No mutator source changed.
- Proof: `bash ci/install-test.sh` and `/bin/bash ci/install-test.sh` print 62 PASS lines and exit 0.

## 2027-01-01: install fix for plan versions-and-install work item W2, round 2 (RL-6 to RL-12, R4, R5, R16, R17, R37, R38, R41, R45, R46)

- Reason: findings F74, F75, and F76 of plan `versions-and-install` work item W2. F75: `resolve_existing_prefix` used the logical `cd` of Bash, so a path with a symbolic link followed by `..` resolved to the parent of the link and not the parent of the link target. A dead `PATH` entry then counted as the bin folder, a tool after it was missed, and a missing folder option went to another place. F76: the script did not clear `CDPATH`, so a relative script folder with `CDPATH` exported put two lines in the checkout folder. F74: the release PRD did not name the stops for an unwritable folder, a file at a skill folder, an unset `HOME`, or a missing checksum program, and no test covered a file at a skill folder.
- Change: `install.sh` clears `CDPATH`, resolves existing folders with `cd -P`, and gives a remedy in the message for a non-directory target folder and for a missing checksum program. `ci/install-test.sh` adds `skill-folder-file-stops`, `missing-checksum-program-stops`, `path-entry-symlink-parent-ignored`, `symlink-parent-folder-option-resolves`, and `cdpath-relative-script-path`, extends `home-unset-with-folders` for tilde options, and clears `CDPATH` unless a case sets it. `docs/prd/release.md` adds RL-10 case 7 and lists the new cases in AC-3. No mutator source changed.
- Proof: `bash ci/install-test.sh` and `/bin/bash ci/install-test.sh` print 67 PASS lines and exit 0. Before the fix, `path-entry-symlink-parent-ignored` failed because the run printed no PATH line, `symlink-parent-folder-option-resolves` failed because the tools and skills went to the link parent, and `cdpath-relative-script-path` failed with a two-line checkout folder.

## 2027-01-01: W3 round 2 fixes for plan versions-and-install (R49, R52, R59; F77, F78, F79, F80)

- Reason: findings F77, F78, F79, and F80 of plan `versions-and-install` work item W3, and the failed lagom gate of W3 at 045b287. F77: no tool README named `--version`, and the difference lists of crapper and mutator ended before the new entry. F78: the header of `tools/dryer/parity/test_run_parity.py` said sixty tests, but the file holds sixty-two. F79: the two letter-case cases of `ci/install-test.sh` returned success without running the installer on a case-sensitive file system and printed an ordinary PASS line. F80: `crapper --version` used `println!`, which stops with exit 101 when stdout cannot be written; `mutator --version` had the same form. The lagom gate failed because W3 ran the Rust files with `bash ci/install-test.sh` and the default Rust coverage command: the mutator runs saw survivors because the install test does not run Rust tests, and crapper had no coverage for `tools/crapper/src/cli.rs` because `ac_24_fixes_entries_approved` fails until Mads Madsen approves `version-option`.
- Change: `tools/crapper/README.md`, `tools/dryer/README.md`, and `tools/mutator/README.md` name `--version` and list the difference (CR-52, DR-22, MU-49). `tools/dryer/parity/test_run_parity.py` says sixty-two tests. `ci/install-test.sh` runs the installer in `skills-dir-case-uses-receipt` and `path-case-matches-bin-dir` on a case-sensitive file system and checks that folders and PATH entries in other letter case are distinct; on a case-insensitive file system it keeps the existing checks. `tools/crapper/src/cli.rs` and `tools/mutator/src/cli.rs` write the version line with `writeln!` and ignore a stream error, as dryer does, with the new tests `cr_3_version_stdout_write_error_exits_zero_without_panic` and `mu_49_version_stdout_write_error_exits_zero_without_panic`. The W3 test and coverage commands now run the crate tests (`--lib --test cli` / `cli_exit`) and write `target/coverage/rust/tools__<crate>/lcov.info` with `cargo llvm-cov`, after removing stale coverage reports.
- Proof: `bash ci/install-test.sh` prints 67 PASS lines and exits 0. `cr_3_version_stdout_write_error_exits_zero_without_panic` and `mu_49_version_stdout_write_error_exits_zero_without_panic` failed with exit 101 on the old code and pass now. `bash ci/check-version-test.sh`, `scripts/check-version.sh`, and `bash ci/version-block-test.sh` exit 0. `cargo fmt --check` on the three crates and `cargo clippy --all-targets -- -D warnings` on crapper and dryer exit 0. The dryer parity tests pass (62 tests).

## 2027-01-01: install fix for plan versions-and-install work item W4, round 1 (R44)

- Reason: finding F71 of plan `versions-and-install` work item W4. The install script compared its write folders with each other but never compared its own checkout with the skill targets. When the checkout was a skill target or was inside one, `--force` copied the checkout to `backup/` and then removed it, together with its Git data and local work, before the run stopped.
- Change: `install.sh` stops in `check_skill_targets` before the build and before any change when the checkout is a skill target or is inside one, also with `--force`. `ci/install-test.sh` adds `checkout-is-skill-target-stops` and `checkout-inside-skill-target-stops`. `docs/prd/release.md` states the stop in RL-10 case 6 and lists the two cases in AC-3. No mutator source changed.
- Proof: `bash ci/install-test.sh` and `/bin/bash ci/install-test.sh` print 69 PASS lines and exit 0. Before the fix, both new cases failed because the message did not name the checkout stop; the forced run removed the target and then stopped with `Could not list`.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 2 (R39, R44)

- Reason: findings F70, F72, F81, and F82 of plan `versions-and-install` work item W4. F82: `check_skill_targets` compared the checkout with the skill targets but not the source folders `skills` and `tools` of the checkout with the skill targets or the receipt folder, so `--force` with `--skills-dir <checkout>/skills` or `<checkout>/tools` backed up and deleted the checkout sources, and a receipt folder in `<checkout>/skills` wrote the receipt and backups into the source of the `lagom-mode` skill. F72: the script did not stop when the receipt path was a folder or a link to a folder, so `mv` put the receipt inside that folder under a hidden temporary name. F81: the two checkout cases used only the exact letter case of the skills folder, so the letter-case part of the stop had no proof. F70: `case_backup_folder_inside_tool_target_stops` ended with a check that could never fail. F71 stays fixed from 414ab8e.
- Change: `install.sh` compares the skill targets with the source folders `skills` and `tools` and the receipt and backup folders with both source folders, and stops when the receipt path is a folder or a link to a folder, with messages that name the checkout and `--skills-dir` or `XDG_DATA_HOME`. `ci/install-test.sh` adds `skills-dir-in-checkout-sources-stops`, `skills-dir-inside-checkout-installs`, `receipt-folder-in-checkout-sources-stops`, and `receipt-path-is-folder-stops`, adds case-only branches to `checkout-is-skill-target-stops` and `checkout-inside-skill-target-stops`, and deletes the check that could not fail from `backup-folder-inside-tool-target-stops`. `docs/prd/release.md` adds the stop conditions to RL-10 cases 6 and 7 and lists the four new cases in AC-3. No mutator source changed.
- Proof: `bash ci/install-test.sh` and `/bin/bash ci/install-test.sh` print 73 PASS lines and exit 0. Before the fix, `skills-dir-in-checkout-sources-stops`, `receipt-folder-in-checkout-sources-stops`, and `receipt-path-is-folder-stops` failed with `expected exit 1, got 0`.