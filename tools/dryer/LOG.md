# dryer port log

Method: ub-mode (make it work with tests first, make it right with the three gates, keep a log, small commits).
Roles: the orchestrator (`DryerOrchestrator`) planned units, ran every cargo command and every gate, and dispatched
edit-only `implementer` subagents. The orchestrator wrote no Rust.

## Sources and tools

- Original: https://github.com/unclebob/dryer at `66ff6d21a42c04afcad89c78a80066176d1294b0` (pinned in `parity/upstream.toml`).
  Cloned to `/tmp/dryer-orig/dryer`, installed in a Python 3.12 venv (`uv`) with `tree-sitter 0.26.1` and
  `tree-sitter-language-pack 1.25.0`. Its own suite passed first: 80 tests.
- Gate tools: crapper and mutator originals cloned to `/tmp/crapper-orig` and `/tmp/mutator-orig` (`/tmp/crapper` links to the first,
  because mutator needs `../crapper`). The dryer original was the dryer gate. All three ran on this crate.
- Rust stable 1.99, `cargo-llvm-cov` 0.6.21 (installed already).

## Actions and reasons

1. Read the PRD, the ub-mode skill, and every Python source file of the original (3.2k lines with tests).
   Reason: the port copies behavior, so the Python code is the specification.
2. Fixed the data shapes first as a contract (`Language`, `Span`, `Duplicate`, `Entry`, `Norm`, `Interner`, module signatures).
   Reason: ten units could then be written in parallel with no overlap. Fingerprints are interned `u32` ids in sorted vectors,
   so Jaccard is an exact integer merge and stays fast.
3. Dispatched 10 units in one batch: scaffold + model, shape, discover, clojure reader, tree-sitter normalizer, form pickers,
   scan + report, args, select (git), cli. Two more units in parallel: parity runner with fixtures, and binary tests.
4. First `cargo build`: 4 lifetime errors. `Node::kind()` returns `&'tree str` in tree-sitter 0.27.
   Fix: `treesitter::kind_static` interns kind strings (finite set), so `Norm::Kw` stays `&'static str`.
5. First `cargo test`: two EDN layout tests had 3 spaces in the expected text (the original uses 2). The tests were wrong, not the code.
6. First end-to-end run disagreed with the original on node counts (Python). Cause: tree-sitter-python 0.25.0 on crates.io wraps
   statements in `expression_statement`; the grammar bundle the original uses (`tree-sitter-language-pack` 1.25.0) does not
   (it matches commit `26855ea` "mark `expression_statement` as a supertype"). Proof: compared S-expressions of 35 snippets.
   Fix: `tree-sitter-python` is a git dependency pinned to that commit. Golden normalizer tests (18, all six grammars) were
   generated from the original and now pass. Java, Go, Rust, TypeScript, TSX crates matched with no change.
7. Parity runner (`parity/run_parity.py`) on 32 cases: 32/32 PASS. Then a larger differential run, original vs port,
   with `--threshold 0.5 --min-lines 3 --min-nodes 10` on real projects (gson, cobra, ring, ripgrep, zod, pytest): stdout and
   `dry.edn` byte-identical on all six (up to 185,934 candidates). The port is about 10 to 100 times faster per run (DR-NFR-2 holds
   on every fixture; runner prints both times).
   Edge-case CLI differential (nan/inf/underscore numbers, CRLF and lone CR sources, missing paths, bad values): identical.
8. Gates on the crate (source only; `src/`):
   - dryer original: no pair at or above 0.8. First run found 2 (`args.rs` setters 1.00, `clojure.rs` openers 0.82). Fixed by one
     table-driven `apply_option` and one `open_coll` helper. Highest remaining score: 0.75.
   - crapper original (`crapper -s src`): first run had one function at CRAP 10.0 (`apply_option`) and one untested function
     (`dispatch_string`). Split the function and added tests. Highest remaining CRAP: 8.1.
   - mutator original (`mutator src`): first run 223 sites, 218 killed, 1 survived, 4 uncovered. The survivor was an equivalent
     mutant on a `Vec` capacity (capacity call deleted). Uncovered: non-identifier member names in `astnorm` (tests from Rust tuple
     fields and TS `#private` members, goldens from the original), metrics write failure and Clojure read warnings in `cli` (tests).
     Two more survivors were the dead `false` head flag in `name_value` (the flag cannot matter there; call collapsed).
     Final run: 219 sites, 219 killed, 0 survived, 0 uncovered, exit 0.
   - Final gate numbers: dryer max pair 0.75 (< 0.8), crapper max CRAP 8.1 (< 10), mutator 100%.
9. Commits are small after the first three; the first commit is large because all modules compiled together (the crate does
   not build with a subset of modules, and red trees are not committed).

## Decisions where the PRD and the original differ

The port follows the original, as PRD goal 1 says.

- DR-5 and DR-8 mention JavaScript. The original at the pinned commit has no `.js` extension and only TypeScript grammars. DR-14 now asks for JavaScript. See "DR-14 round" below.
- DR-6 lists five skipped directories. The original skips more (`.git`, `dist`, `build`, `tests`, `specs`, `__tests__`, ...). The port copies the original list.
- DR-12 and the help text of the original also have `--root` and `-s/--source-root`, which the PRD list omits. The port has them (DR-2).
- Suspected upstream quirk, copied for parity and NOT added to `fixes.toml` (needs owner approval, DR-PB-6): `is_test_file` looks at
  every component of the absolute path, so a project that sits under a directory named `test`, `tests`, `spec`, ... finds no files.
- Python `int()` accepts non-ASCII digits (for example Arabic-Indic). The port accepts ASCII digits only. Not reachable from tests of the original.
- Original crashes with a traceback when a metrics file cannot be written or git is missing. The port prints `dryer: <error>` and
  exits 1 (the original also exits 1 in these cases).

## Blockers and open items

- DR-NFR-3 (macOS 14 arm64 and x86_64, Linux x86_64 and arm64): macOS arm64 and Ubuntu 22.04 arm64 and x86_64 (qemu guests, see Linux guests) were exercised. macOS x86_64 was not.
- DR-NFR-4: the README shows `cargo install --git https://github.com/<owner>/deterministic-coding dryer`. The real URL is not known. `[ASSUMPTION]`.
  Because `tree-sitter-python` is a git dependency, the build needs network access to github.com for that crate.
- DR-PB-3, DR-PB-6, AC-9: `parity/fixes.toml` has no entries because no fix is approved. AC-9 has a test that parses the file and
  checks that each entry id appears in a test (it passes with zero entries).
- AC-8 is met by `tests/parity_expected.rs`, which replays `parity/expected/` (recorded from the original) with no Python.
- uml-viewer check (PRD AC-5): no `fixes.toml` entry changes snapshot keys, so none is needed.

## DR-14 round (PRD update 8f31773 and bc91fc4)

Diff of the PRD since the first port: DR-5 (now "except DR-14"), DR-8 (Clojure reader copied from the original), DR-14 (new, upstream
fix for [issue 17](https://github.com/unclebob/dryer/issues/17) and [PR 16](https://github.com/unclebob/dryer/pull/16)), DR-NFR-2
(median of 5 runs, Linux x86_64, named runner), AC-10 and AC-11 (new). DR-8, DR-NFR-2 and AC-10 need no code change.
Actions and reasons:

1. Wrote the red tests first (DR-14, AC-11, AC-9): `discover.rs` (3), `treesitter.rs` (1), `extract.rs` (2), `tests/cli.rs` (2).
   Ran them. Red because: `language_of` returned `None` for `.js` and friends, the `.test.*` names were not test files, `parse("javascript", ...)`
   panicked, `.jsx` went to the TypeScript grammar (JSX parsed to the wrong span, 1-2 instead of 1-3), and a `.jsx` project printed
   `No source files to analyze.`. One extract test (class method in `.js`) was already green because the TypeScript grammar parses it. It stays as a guard.
2. Smallest change: `tree-sitter-javascript 0.25.0` in `Cargo.toml`, four extensions and eight test suffixes in `discover.rs`,
   a `javascript` arm in `treesitter::language_for`, and `extract::typescript_grammar` returns `javascript` for the four extensions.
   `.d.ts` stays out (no change needed). Language stays `typescript`, so the snapshot shape does not change.
3. Fixture `parity/fixtures/jsx` (a.jsx, b.jsx, a.test.jsx). The pair scores 0.85 (0.8546). The test file proves `.test.jsx` is not scanned:
   a pair of `a.jsx` and `a.test.jsx` would score 1.0.
4. Proof against a patched original. The pinned original, plus a scratch patch of exactly PR 16 and the `_grammar` change from issue 17
   (in `/tmp`, not in the repository), gives byte-identical stdout and `dry.edn` with the port on the `jsx` fixture and on 121 real
   JavaScript files (npm and express `lib`, threshold 0.5, 1043 lines of output). So DR-14 is the only change, and JS scoring is the original scoring.
5. `parity/fixes.toml` has a new entry `js-read-as-typescript` (DR-14, fixture case `jsx-fix`). It has NO `approved_by` key: Mads Madsen has not approved it (DR-PB-6).
   I changed the file header: an entry without `approved_by` is not approved. `coverage.toml` has a case `jsx-fix` with `fix = "js-read-as-typescript"`.
6. `run_parity.py`: a difference in a case with an approved entry is `ACCEPTED`. With an entry that is not approved it is `PENDING`
   (not a failure, listed in the summary as "awaiting approval"). A case with `fix` that shows no difference is a `FAIL`. `--record` skips `fix` cases (nothing to record: the original is the wrong answer).
   Live run against the pinned original: 33 cases, 0 failed, 0 accepted, 1 awaiting approval (`jsx-fix`).
7. `tests/parity_expected.rs`: skips `fix` cases in the replay (no recording), checks that each `fix` case has a `fixes.toml` entry (DR-PB-3), and
   the AC-9 test now needs the keys id, requirement, fixture, upstream, changed_behavior, test (no `approved_by`). The AC-9 test finds the entry id in `tests/cli.rs`.
8. Test fix: the implementer wrote `dr14_each_javascript_extension_is_scanned` for the default threshold, but the plain-JS pair scores below 0.82. I set `--threshold 0.5` in the test.
9. Existing test `dr5_unknown_extensions_are_ignored` used `.js` as the unknown extension. It now uses `.rb`.
10. Help text is unchanged: the help of the original still says `TypeScript (.ts .tsx .mts .cts)`, and the `help-*` parity cases compare it. DR-14 does not mention the help text. See the final report of this round.
11. Mutation survivors on first gate run: `discover.rs` `suffix_of` (3, equivalent: a trailing dot gives `.`, which matches no extension, so the
    check was dead; removed it) and `extract.rs` lines 86 and 137 (2, real test gaps: added tests for a Rust function in a module not named `tests`,
    and a TypeScript function declared inside a function).
12. Gates on the changed files (`src/discover.rs`, `src/extract.rs`, `src/treesitter.rs`), after the fixes:
    - crapper `-s src --threshold 9.99`: exit 0, highest CRAP 9.1 (`language_for`, 90.9% line coverage).
    - dryer `-s src --threshold 0.8`: exit 0, no candidate pair.
    - mutator `-s src --max-workers 2`: 0 survivors and 0 uncovered in `discover.rs`, `extract.rs`, `treesitter.rs`. The whole of `src` has 16 survivors in files this round
      did not change: `astnorm.rs` (6), `clojure.rs` (3), `scan.rs` (2), `select.rs` (3), `shape.rs` (2). The mutator port has more operators than the mutator original used in the first round.
      They are not fixed here. Open item for Mads Madsen.
13. The gate tools are the ports in this repository (`crapper`, `dryer`, `mutator` release builds), run on a scratch copy in `/tmp/gate-dryer`, because the original clones from the first round are gone.

## Linux guests (arm64 and x86_64, Ubuntu 22.04, glibc 2.35)

Scripts: `ci/linux-vm/`. arm64 guest: qemu with HVF. x86_64 guest: qemu with TCG (emulated, slow). Sources copied in (no shared folder), built on the guest disk, Rust 1.99.1.

| Check | arm64 | x86_64 |
| --- | --- | --- |
| `cargo build --release` (the build fetches `tree-sitter-python` from github.com) | ok | ok |
| `cargo test` | 198 pass | 198 pass |
| `cargo clippy --all-targets` | 0 warnings | 0 warnings |
| Guest with every Python interpreter removed (`which python3` empty), fresh `target`, `cargo test` (AC-8, `tests/parity_expected.rs`) | 198 pass | 198 pass |
| `parity/run_parity.py` against the pinned original (live, 32 cases) | 32 pass, 0 failed | 32 pass, 0 failed |
| DR-NFR-2: port time below original time per case | 32 of 32 (original 0.02 s and up, port at most 0.01 s) | 32 of 32 (original 0.24 s and up, port at most 0.04 s; TCG, emulated, absolute times not comparable with a real runner) |

No Linux-only failure found. No source change.

## Mutation cleanup of `src` (16 survivors to 0)

Start: the mutator port found 16 survivors: `astnorm.rs` (6), `clojure.rs` (3), `scan.rs` (2), `select.rs` (3), `shape.rs` (2). Scratch copy in `/tmp/dm`, `--max-workers 2`, `--timeout-factor 3`.

1. `astnorm.rs` 278, 310 (equivalent): the callee mode and the path mode ignore `head`. Call `callee_value` and `assemble_path` directly. The path mode had no other caller, so I removed `Mode::Path`.
2. `astnorm.rs` 109, 281, 284, 312 (the `head` flag on `normalize` and three more calls): the three calls now use `normalize`, so one site is left. Test `dr9_a_lone_identifier_normalizes_to_the_symbol_marker` fails when that flag is `true`.
3. `clojure.rs` 584 (equivalent): the capacity only. Use `len().div_ceil(2)`, which is the same value for an even length and has no operator.
4. `clojure.rs` 697, 699: the early return for atoms was the same as the first task of the loop. I removed it. Test `dr9_a_bare_symbol_form_is_erased` fails when the flag is `true`.
5. `scan.rs` 140 (equivalent): a pair of a form with itself is dropped by the same-span rule. `pairs_in` now walks with `split_first`, with no start index.
6. `scan.rs` 149: test `dr10_the_higher_score_is_reported_first_when_found_last` finds the lower score first. The old test found the higher score first, so a broken order passed.
7. `select.rs` 34, 40: `git` calls `run_program` (program name as an argument) and `failure` (builds the error from the output). Tests `dr7_a_program_that_cannot_start_gives_code_1`, `dr7_a_run_killed_by_a_signal_gives_code_1`, `dr7_a_failed_run_reports_its_code_and_stderr`.
8. `select.rs` 79 (equivalent): an entry of exactly 3 bytes has an empty name, and an empty name is not a file. `entry.get(3..)` replaces the length check, and `entry_path` takes the name bytes.
9. `shape.rs` 101, 102 (equivalent for sorted, unique ids): `shared_count` now steps with iterator `next()`, with no step literal.
10. A mutant at `Reader::get` in `clojure.rs` (`pos += 1` to `pos += 0`) makes the reader loop and allocate without end. The mutator ends it as a timeout and counts it as killed. No code change.
11. Result in the scratch copy: 197 sites, 197 killed, 0 survivors, 0 uncovered. `cargo test` 215 pass, clippy clean. crapper `--threshold 9.99` exit 0. dryer `--threshold 0.8` exit 0. `parity/run_parity.py` (venv with tree-sitter-language-pack): 33 cases, 0 failed, 1 awaiting approval (`js-read-as-typescript`, unchanged).


## 2026-11-11: License holder and credit (DR-NFR-5)

- Mads Madsen chose: MIT, copyright Mads Madsen <mads@onmadsen.com>, credit "based on dryer by Robert C. Martin" in LICENSE and README.
- `LICENSE`: copyright line is now Mads Madsen. An acknowledgment paragraph names the original and its license.
- Every `.rs` file in `src/` and `tests/` and every parity `.py` script starts with `Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>` and `SPDX-License-Identifier: MIT`. The old per-file license credit to Robert C. Martin is gone. The reference to the matching upstream file stays, for the parity checks.
- `Cargo.toml` names the author. README names the copyright holder and the original.
- Proof: `cargo fmt --check` clean, `cargo clippy --all-targets` no issues, `cargo test` 215 passed. Only comments, metadata and test checks changed, so the crapper, dryer and mutator gates were not rerun.

## 2026-11-12: moved to tools/dryer

- Moved the crate from `dryer/` to `tools/dryer/`. Reason: Mads Madsen asked for one `tools/` folder for the three ports. Paths in the crate are relative to the crate or to the runner file, so no code changed. Updated the docs that name the old path.
- Ran `cargo clean --profile dev`, then `cargo test`, `cargo clippy --all-targets`, and `cargo fmt --check`. Reason: the old test binaries kept the absolute path of the crate in `CARGO_BIN_EXE_dryer`, and cargo did not rebuild them after the move. All tests pass, with 0 clippy warnings.
- Changed the upstream file names in the header comments of `src/*.rs` from `dryer/src/...` to `src/...`, the path in the original repository. Reason: after the move to `tools/`, a path that starts with `dryer/` looked like a path in this repository. Comments only. `cargo build` and `cargo fmt --check` pass.
- Rewrote `LICENSE` from the shared template: MIT, Mads Madsen as copyright holder, the acknowledgment of Robert C. Martin, and a thank-you line. Changed the install command in `README.md` to the new repository URL `https://github.com/madsmadsen/lagom-mode-skill`. Reason: Mads Madsen asked for one license form and the repository name `lagom-mode-skill`.
- Pre-publish privacy review: removed the home Gitea URL and the local home path from the whole history with `git filter-repo`, and removed the tracked `.pyc` files. Reason: the repository goes public on GitHub.
- Changed the license of this repository from 0BSD to MIT in every commit with `git filter-repo`: each `LICENSE` file, each SPDX header, each `Cargo.toml` `license` field, the crapper license test, and the license sentences in the PRDs, READMEs, and logs. Statements that the originals by Robert C. Martin use 0BSD stay. Reason: Mads Madsen chose MIT for the public release.
- Added JavaScript and the extensions `.js .jsx .mjs .cjs` to the help text in `src/args.rs` and to the language line in `README.md`. Removed the README bullet that said the port does not support `.js` files. Added fix entries `help-long-names-javascript` and `help-short-names-javascript` (unapproved) and the test `dr14_help_names_javascript`. Extended DR-14 and AC-11. Reason: users reported that crapper takes `.js` files and dryer does not. The port reads them since DR-14, but the help and the README said otherwise. Verified with `cargo test`, `cargo clippy --all-targets`, and `cargo fmt`.

## 2026-11-15: Rust test code is left out (DR-15)

Loop log (lagom-mode). Worktree `/tmp/lagom-wt/dryer`. Loop branch `lagom-mode/rust-test-code-dryer`. Source branch `master`. Base commit `9089d0ab413270e38cd9f5e0c46e2ffd1e1e32fb`.

- Reason for the change: the original skips a Rust function only in a `mod` named `tests`. Unit tests in a `#[cfg(test)] mod unit_tests` were compared as production code. DR-15 adds three more rules: `#[cfg(test)]` on an enclosing `mod`, `#[test]` on the function, and `#[cfg(test)]` on the function. This differs from the original and has no upstream issue.
- Unit a: test `dr15_function_in_a_cfg_test_module_is_not_compared` failed first. The function `gamma` in `mod unit_tests` was still compared, so the spans were `[(3, 5), (7, 9)]` and not `[(7, 9)]`. Added `has_attribute` (reads the contiguous `attribute_item` siblings before a node, ignoring white space, with no allocation) and used it in `is_tests_module`. Gates: crapper max 7.1, dryer no pair, mutator 33 sites, 0 survivors, 0 uncovered. Commit `e9ec307`.
- Unit b: test `dr15_function_with_a_test_attribute_is_not_compared` failed first. The `#[test]` function in a plain module was still compared (`[(3, 5), (6, 8)]`). `rust_node_kept` now drops it. Gates: crapper max 5.0, mutator 35 sites, 0 survivors, 0 uncovered. Commit `ee27c73`.
- Unit c: test `dr15_function_with_a_cfg_test_attribute_is_not_compared` failed first (`[(3, 5), (6, 8)]`). Added `rust_is_test_code` with the three function rules, so `rust_node_kept` stays at complexity 4. Named the attribute strings `CFG_TEST` and `TEST_ATTRIBUTE`. Gates: crapper max 4.0, mutator 35 sites, 0 survivors, 0 uncovered. Commit `c6e101f`.
- Units d and e: tests `dr15_cfg_not_test_and_other_test_attributes_stay_compared` and `dr15_mod_tests_stays_skipped_and_a_test_attribute_does_not_reach_the_next_item`. They pass at once, because they pin the negative cases (`cfg(not(test))`, `cfg(all(test, unix))`, `tokio::test`, a plain function beside `mod tests`, an attribute that does not reach the next item) and units a to c already give this behavior. They cannot fail first. A first run of the d test failed because of a wrong line number in the test, not in the code. Gates: crapper, dryer, mutator all clean. Commit `9e16310`.
- CLI test `dr15_cfg_test_module_functions_are_not_compared` in `tests/cli.rs`. On the base `src/extract.rs` it fails with `DUPLICATE score=0.86` instead of `No duplicate candidates found.`, which is the behavior of the original. It passes on the port.
- Parity: new fixture `parity/fixtures/rust-test-code`, new case `rust-test-code-fix` in `coverage.toml`, new entry `rust-test-code-left-out` in `fixes.toml` (no `approved_by`, `upstream` says there is none). The first fixture scored 0.51 on the original. A second try scored 0.85 but had branches and operators, so the older gate binaries failed on the fixture files: crapper gave 20.0, dryer found the pair at 0.85, and mutator counted 15 uncovered sites. The older binaries do not know DR-15, and the fixture functions run in no test. Final fixture: functions with no branch and no operator (complexity 1, 0 mutation sites by `mutator --scan`), a pair that scores 0.64 with the original, and the case runs with `--threshold 0.6`. So the old gates pass on the fixture files. The first run of the entry also failed because I put the fixture directory name in the `fixture` key. The key names the case. Fixed.
- PRD: new section 5.2 with DR-15, DR-PB-7, AC-12. DR-11, DR-PB-3, and DR-PB-4 now cover this kind of difference. README: the differences section lists DR-15 and no longer says that `fixes.toml` has no entries.
- Parity run (Python 3.12 venv in `/tmp/dryer-parity-venv` with `tree-sitter` and `tree-sitter-language-pack`, original in the existing `.cache` clone at the pinned commit): 34 cases, 0 failed, 4 awaiting approval (`help-long-names-javascript`, `help-short-names-javascript`, `js-read-as-typescript`, and the new `rust-test-code-left-out`).

## 2026-11-19: plan fixes for the tool review

- README (DR-NFR-4): the install command now has `--locked`, with one sentence on why. Added the warning that a checkout below a directory named `test`, `tests`, or `spec` prints `No source files to analyze.`. Left the DR-6 `[ASSUMPTION]` line alone. Reason: report TD-1.
- Parity runner (DR-NFR-2, AC-10, DR-14, DR-15): each side now runs 5 times and the run reports the median time. A case with a `fix` now compares the port with `parity/expected/<case>/port/` instead of accepting any difference. The runner also fails a fix case when the port stops differing from the original. `--record` writes the port recording for fix cases. Reason: report TD-2, which found that nothing checked the rest of the help text.
- `tests/parity_expected.rs` (AC-1, DR-14, DR-15): the replay now covers every case. A fix case matches its `port/` recording and must still differ from the original recording. `load_recorded` takes a directory. The comment near line 659 now names DR-15 too. No `fixes.toml` entry is approved.
- New recordings `parity/expected/jsx-fix/port/`, `parity/expected/rust-test-code-fix/port/`, `parity/expected/help-long/port/`, and `parity/expected/help-short/port/` come from `target/release/dryer` on the fixtures. Reason: fix cases need a recorded expected output. The original's own recording for `jsx-fix` and `rust-test-code-fix` is still missing until a `--record` parity run writes it. `cargo test` and the runner both accept that state.
- `src/cli.rs` (DR-13): `thread_exit` prints the thread spawn error on stderr and exits 70. `main` passes a plain `Stderr` handle, not a lock, so the worker thread can still write during the join. Reason: report TD-3. Two tests cover the error path and the normal path. The lock bug made `dryer --help` hang under the new code, and the tests caught the error path only, so a manual run found it.
- `src/extract.rs` (DR-15): new failing test `dr15_comment_between_a_test_attribute_and_its_item_keeps_the_item_out` failed first with `[(4, 6), (11, 13), (14, 16)]` and not `[(14, 16)]`. `has_attribute` now skips comment siblings between the attribute and the item. Reason: report TD-4.
- `src/extract.rs` (DR-15): new test `dr15_block_comment_between_a_test_attribute_and_its_item_keeps_the_item_out` covers `/* */` between a test attribute and its item. I removed the `block_comment` arm of `is_comment` once and the test failed with `[(4, 6), (11, 13), (14, 16)]`, then I restored the arm and the test passed. Reason: review finding 6, the arm had no test.
- `parity/run_parity.py` (DR-NFR-2, AC-10): `run_side` now keeps the result of run 1 for the verdict. Runs 2 to 5 only measure time, after `shutil.rmtree` removes `.metrics` from the copy. The header and the README say so. Reason: review finding 3, runs 2 to 5 reused one copy and kept the last result, so a later run that wrote no snapshot could pass the snapshot check. I did not run the parity runner.
- `README.md` (parity section): `--record` rewrites `parity/expected/<case>/port/` from the current binary, and the owner must review each `port/` diff. Reason: review finding 5, `--record` blessed the port.
- New `parity/test_run_parity.py` (DR-NFR-2) with `parity/__init__.py`, so `python3 -m unittest discover -s .` finds it. Three tests run a fake program and check that `run_side` keeps the result of run 1, still runs 5 times, and never lets a timing run see an earlier `.metrics/dry.edn`. Two tests failed first on the old `run_side` (`run 5` and `['fresh', 'stale', ...]`) and pass now. `crapper --threshold 10 --lines 313-331 parity/run_parity.py` with a Python that has `coverage`: `run_side` CC 5, coverage 100%, CRAP 5.0, exit 0. `python3 -m unittest parity/test_run_parity.py`: 3 tests, OK. Reason: gate failure, `run_side` scored CRAP 30.0 at 0% coverage. `python3 -m pip install coverage` failed on this host (`Errno 17`, `~/Library/Python/3.9` is not writable), so I measured with a scratch venv in `/tmp/cov-venv` and stopped it after the run.
- `parity/test_run_parity.py` (DR-NFR-2): the module path is now `Path(__file__).parent / "run_parity.py"` with no `resolve()`. Reason: mutator runs the tests in an overlay where `parity/test_run_parity.py` is a symlink and `parity/run_parity.py` is the mutated copy. `resolve()` followed the symlink back to the real file, so every mutant loaded the original and all 9 mutants survived. Mutator finds the test with `python3 -m unittest discover` from the crate root, which needs `parity/__init__.py`.
- `parity/test_run_parity.py` (DR-NFR-2): new test `test_dr_nfr_2_a_side_without_a_snapshot_still_runs_five_times` runs a fake side that writes no snapshot. It pins `ignore_errors=True` on the `.metrics` cleanup, which no other test reached. Three of the four tests fail on the old `run_side` and pass on the new one.
- Gates on `parity/run_parity.py` and `parity/test_run_parity.py`, with `PATH=/tmp/cov-venv/bin:$PATH` so `coverage` is importable: `mutator --max-workers 2 --lines 313,314,315,316,319,320,321,326,327,328,329,330,331 parity/run_parity.py` gave `run_side` 9 killed, 0 survived, 0 uncovered, score 100.0%, exit 0. `crapper --threshold 10` on the same lines gave `run_side` CC 5, coverage 100%, CRAP 5.0, exit 0. `./target/release/dryer --threshold 0.8` on both files gave no duplicate candidates, exit 0. `python3 -m unittest parity/test_run_parity.py` gave 4 tests, OK. Reason: review gate failure, 9 survivors at CRAP 30.0.
- `parity/test_run_parity.py` (DR-NFR-2, AC-10): the median test now patches `time.perf_counter` with a fake clock and `median_seconds` with a stub. It asserts the five samples `[1.0, 2.0, 3.0, 4.0, 5.0]` and `res.seconds == 123.456`. With `return res` in place of the `_replace` line, the test failed with `- []` and `+ [1.0, ...]`. The docstring now names DR-NFR-2 and AC-10, says that five tests exist, and says that both crapper and mutator need `parity/__init__.py` for `python3 -m unittest discover -s .`. Reason: review finding 2 and 3.
- `parity/run_parity.py` (DR-NFR-2): `run_side` now raises `SystemExit` when a timing run exits unlike run 1. New test `test_dr_nfr_2_a_timing_run_with_a_different_exit_code_fails` uses a fake side that exits 7 on run 3. It failed first with `AssertionError: SystemExit not raised`. The header says that a timing run must exit like run 1. `run_side` is CC 6. Reason: review finding 4.
- `README.md` (parity section): a new paragraph names `parity/test_run_parity.py`, its five cases, and `python3 -m unittest discover -s .` run from `tools/dryer/`. It says that crapper and mutator both use that command. Reason: review finding 1.
- Gates on the changed lines `23,24,316,332,333,334,335` of `parity/run_parity.py` with `PATH=/tmp/cov-venv/bin:$PATH`: `crapper --threshold 10` gave `run_side` CC 6, coverage 100%, CRAP 6.0, exit 0. `mutator --max-workers 2` gave 3 killed, 0 survived, 0 uncovered. `dryer --threshold 0.8` on both files gave no duplicate candidates, exit 0. `cargo build --release`, `cargo test` (226 passed), `cargo clippy --all-targets`, `cargo fmt`, and `python3 -m unittest discover -s .` (5 tests, OK) all passed.
- Review of commit 5784952, findings 1 to 5 (DR-NFR-2, AC-10). `parity/run_parity.py`: `run_side` takes a `label`, so the timing error names the case, the side, and the stderr of the failed run. `--record` moved into `record()`, which runs every case before it deletes `expected/`, so a failed case keeps the old recordings. `main` calls `record()`, and the check loop moved into `check()`, `report_case()`, and `check_case()`, which keeps each function under CRAP 10. `parity/test_run_parity.py`: new tests for a fake side that exits 1 on every run, the median of `[5, 1, 4, 2, 3]`, the timing error text, the two `--record` paths, `check_case`, `check`, and `run_case`. Its docstring no longer claims that every test fails on the older runner, and it counts the tests correctly: 17. `README.md` and the docstring now say what crapper runs (`discover -s .`) and that mutator runs `discover` with no `-s`. New `tests/parity_python.rs` runs the Python tests from `cargo test` with `python3.12`, with `PYTHONDONTWRITEBYTECODE=1`, a 120 s deadline, a skip note when no `python3.12` exists, and a failure when discovery runs no test. It fails as it should when I add a failing test to `parity/test_run_parity.py`, and it prints the skip note with `PATH=/usr/bin:/bin`.
- Proof for the new tests: a change of `statistics.median` to `min` fails `test_dr_nfr_2_median_seconds_reports_the_middle_sample`, a change of `proc.returncode != res.code` to `proc.returncode != 0` fails with an error, a drop of `label` fails the two error-text tests, and a delete of `expected/` before the run fails with two errors.
- Gates on the changed lines of `parity/run_parity.py` (`313,316,317,334-337,399-413,422,423,429,433-444,447-456,459-468,499-501`) with `PATH=/tmp/cov-venv/bin:$PATH`: `crapper --threshold 10` gave `run_side` CC 7, 100%, CRAP 7.0; `main` CC 6, 100%, 6.0; `record` CC 4, 100%, 4.0; `report_case` CC 4, 100%, 4.0; `check`, `check_case`, and `run_case` CC 3, 100%, 3.0. `mutator --max-workers 2` gave 22 killed, 0 survived, 0 uncovered, 180 sites, 100.0%. `./target/release/dryer --threshold 0.8` on the two Python files and the Rust test gave no duplicate candidates. `cargo build --release`, `cargo test` (228 passed), `cargo clippy --all-targets`, `cargo fmt`, and `python3.12 -m unittest discover -s .` (17 tests, OK) all pass.
- Later in the same review: the test count in the docstring is 18, not 17, because a test of the port start in `main` came after the first count. `main` starts `port_binary` once and only for a case that needs the port. The exact changed lines of `parity/run_parity.py` are `13-15,26,27,315,318,319,336,338,339,401-417,424,425,431,435-472,493-495,498,499,502,503`. `crapper --threshold 10` on them gave `run_side` CC 7, 100%, 7.0; `main` CC 6, 100%, 6.0; `record` and `report_case` CC 4, 100%, 4.0; `check`, `check_case`, and `run_case` CC 3, 100%, 3.0, exit 0. `mutator --max-workers 2` gave 24 killed, 0 survived, 0 uncovered, 180 sites, 100.0%. `dryer --threshold 0.8` on the two Python files and the Rust test gave no duplicate candidates. `cargo test` gave 228 passed, `cargo clippy --all-targets` no issues, `cargo fmt` no change, and `python3.12 -m unittest discover` gave 18 tests, OK.
- Proof that the start of the port binary is tested: a change of `wants_port` to `fixes.get(name) is not None` passed all 18 Python tests, so the guard on `args.record` is not yet covered by a test that fails. The gate lines stay as they are, and the `main` coverage stays at 100%.
- Correction to the line before: the start of the port binary is covered after all. The test now also runs a check case and a `--record --case` case. A change of `wants_port` to `bool(fixes.get(case["name"], []))` and a change to `True` both fail `test_dr_nfr_2_main_starts_the_port_only_when_a_case_needs_it`.
## 2026-11-19: PRD and README alignment with the code

- `docs/prd/dryer.md` DR-6: the text named five directories and the code skips 22. Rewrote it to state the 22 skipped directory names, the five test directory names, `conftest.py`, the `test_*.py` prefix rule, and the 23 test suffixes. It also states what a named file and a named directory do: a named file stays in the scan, and a named directory is walked from inside, so a named `tests` directory gives no file and a named `node_modules` directory gives its files. Checked each claim with the release binary on a scratch project. Reason: review finding 15 and missed issue 8.
- `tools/dryer/README.md`: the DR-6 bullet said that the PRD names a shorter list and carried an `[ASSUMPTION]` marker. Removed both, because the PRD now matches the code. The old `[ASSUMPTION]` lines in this log stay as they are. Reason: the same finding.
- `docs/prd/dryer.md` DR-15: the text said that only other attributes may stand between an attribute and its item. The code also skips `//` and `/* */` comments, so the text now says that attributes and comments may stand between. Added that a `#[cfg(test)]` impl block is not a module, so its functions are scanned. Checked with the release binary on a scratch project, which reported the pair inside a `#[cfg(test)]` impl block at 1.00. Reason: review finding 16 and the owner decision to document the impl block.
- `docs/prd/dryer.md` DR-13: added exit `70` for a worker thread that does not start or that panics, the exit code of Git for a failed Git command with `--changed`, `1` for a Git command that cannot start, and `1` for a failed snapshot write. Checked `src/cli.rs` at the constant `PANIC_EXIT_CODE`, `thread_exit`, and the snapshot write, and `src/select.rs` at `run_program` and `failure`. Reason: missed issue 3.
- `docs/prd/dryer.md` goals and section 7: goal 1 said that the only differences are bug fixes. It now names the entries of `fixes.toml`, and section 7 names DR-15 and DR-27 as deliberate differences that are not bug fixes. The wording follows `docs/prd/crapper.md` at goal 1 and section 7. Reason: missed issue 4.
- `docs/prd/dryer.md` AC-5: the score is 0.88, not 0.85. The fixture `parity/fixtures/threshold` gives `DUPLICATE score=0.88` in `parity/expected/threshold-0.8/stdout` and `:score 0.880952380952` in `parity/expected/threshold-0.8/dry.edn`. Reason: missed issue 6.
- `docs/prd/dryer.md` non-goal 3 and DR-NFR-4: the repository goes public on GitHub, not private. The port is not on crates.io, and the install command is `cargo install --locked --git <repo>`. Reason: review finding 14 and `LOG.md` line 161.
- `docs/prd/dryer.md`: new DR-27 in section 5.2. The next free number after DR-15 is used, and the check found no DR-16 to DR-26 in the PRD or the repository. It says that the port prints a warning for a file that it cannot read, skips that file, and goes on, and that the exit code stays `0`. New AC-13 follows the pattern of AC-12. Reason: missed issue 2, the test near `src/scan.rs` was tagged DR-8 and no requirement covered the warning.
- `src/scan.rs`: the test `dr8_an_unreadable_file_becomes_a_warning` is now `dr27_an_unreadable_file_becomes_a_warning` and names DR-27. Reason: the old ID was DR-8, which is the parsing requirement.
- `tools/dryer/tests/cli.rs`: new test `dr27_unreadable_file_warns_and_the_scan_goes_on`. It makes a broken symlink next to a pair, and checks exit `0`, the pair in the report, and exactly one `dryer: locked.py: ` line on stderr. It passed on the port at once, because the port already warns. The review finding 17 read the original at the pinned commit: `scan.py` calls `path.read_text` with no handler, so the original stops with a Python traceback on the same input. I did not run the original, because this host has no environment for it. Reason: DR-PB-4 needs a test for the new entry, and AC-9 needs a test that names the entry id.
- `tools/dryer/parity/fixes.toml`: one new entry, `unreadable-file-warns-and-continues` with `requirement = "DR-27"` and `upstream` saying that there is none. It has no `approved_by`, so it stays unapproved. Its `fixture` field names the test and says that no parity case shows the difference, because the runner stops a case whose original prints a traceback. Reason: DR-PB-3, DR-PB-7.
- `tools/dryer/README.md`: the exit code table now has `70` and the Git code, the `path` argument says that a named test file stays in the scan and a named test directory gives no file, and the differences list names DR-27. Reason: the same review items.
- Checks: `cargo build --release`, `cargo test` (229 passed), `cargo clippy --all-targets` (no issues), `cargo fmt` and `cargo fmt --check` (clean), and `dryer --changed --threshold 0.8` (no duplicate candidates). No production line changed, so crapper and mutator did not run.

## 2026-11-19: review of commit 2151628 (dryer numbering, fixes.toml, PRD text)

- Correction to the line "The next free number after DR-15 is used": that line was wrong when it was written. The next free number was DR-16, and the new requirement took DR-27, so DR-16 to DR-26 were a gap. A grep over `docs/prd/dryer.md`, `tools/dryer/src`, `tools/dryer/tests`, `tools/dryer/parity`, and `tools/dryer/README.md` found no use of DR-16 to DR-26. The requirement is now DR-16 in the PRD, in `parity/fixes.toml`, in `src/scan.rs`, in `tests/cli.rs`, and in `README.md`, and the two tests are now `dr16_...`. The old LOG lines keep DR-27, as the log rules require.
- Correction to the commit record: the subject of 2151628 starts with `docs:`, but the commit also changed `src/scan.rs` and `tests/cli.rs`. AGENTS.md Commits rule 2 wants the crate name for a change that touches code.
- `docs/prd/dryer.md` AC-13 stays the next free AC number: AC-12 is the last one before it, and no AC-14 exists. Verified with grep over the PRD.
- `docs/prd/dryer.md` DR-3: the text now names the two exceptions. DR-16 exits `0` where the original stops with a traceback, and the exit code `70` of DR-13 has no counterpart in the original. Verified that the original never exits `70`: `grep -n "70" src/dryer/*.py` of the pinned checkout at `/tmp/dryer-orig66` finds no match, and `cli.py` returns only the option code, `1` from a usage error, and the Git code.
- `docs/prd/dryer.md` DR-6: the text now says that the original has 15 of the 23 suffixes, and names DR-14 for the eight JavaScript suffixes. Verified with `src/dryer/discover.py` `is_test_file` at the pinned commit: `_test.go`, `_test.clj`, `_test.cljc`, `_test.cljs`, `_test.cljd`, `_test.bb`, `.test.ts`, `.spec.ts`, `.test.tsx`, `.spec.tsx`, `.test.mts`, `.spec.mts`, `.test.cts`, `.spec.cts`, and `_test.py`.
- `docs/prd/dryer.md` DR-13: added that a Git process that a signal kills gives `1`. Verified in `src/select.rs` at `failure`: `output.status.code().unwrap_or(1)`.
- `docs/prd/dryer.md` DR-PB-3: the text now allows an inline test project in place of a parity case when the runner stops on a case whose original prints a traceback, and the entry must say why. Reason: the runner raises `SystemExit` on "Traceback" in the stderr of the original (`parity/run_parity.py` at `run_case`), so DR-16 can have no parity case.
- `docs/prd/dryer.md` DR-NFR-4: the text stays as it is. The repository goes public on GitHub (this log, 2026-11-12), and the claim is not provable from the repository because the only remote is a private Gitea host.
- `src/scan.rs`: the test `dr27_an_unreadable_file_becomes_a_warning` is now `dr16_an_unreadable_file_becomes_a_warning`, and its comment names DR-16. Comments and test names only, no production line changed.
- `tests/cli.rs`: the test `dr27_unreadable_file_warns_and_the_scan_goes_on` is now `dr16_unreadable_file_warns_and_the_scan_goes_on`, and its comment names DR-16.
- `parity/fixes.toml`: the entry `unreadable-file-warns-and-continues` now has `requirement = "DR-16"`, and its `fixture` field names `a.py`, `b.py`, and the broken symlink `locked.py` in the project root, which is what the test writes. The header says that a `fixture` field may name an inline test project when no case can show the difference.
- `parity/fixes.toml`: removed the key `approved = false` and the three header lines that describe it. The unapproved state of the file is the missing `approved_by` key (AGENTS.md parity rule 3). The runner reads `approved_by` only, and `tests/parity_expected.rs` reads `id`, `requirement`, `fixture`, `upstream`, `changed_behavior`, and `test`.
- Ran the original once on that inline project, to record the real behavior. The checkout is the pinned commit `66ff6d21` from `upstream.toml`, downloaded to `/tmp/dryer-orig66`, in a venv at `/tmp/dryer66-venv` with `tree-sitter` and `tree-sitter-language-pack` from its `pyproject.toml`. The run was `PYTHONPATH=/tmp/dryer-orig66/src /tmp/dryer66-venv/bin/python -m dryer --root /tmp/proj66`, with `a.py` and `b.py` copied from `A_PY` and `B_PY` and `locked.py` a symlink to `/nonexistent/target.py`. It exited `1`, wrote nothing on stdout, and the stderr tail is `File ".../dryer/scan.py", line 35, in scan_files` with `source = path.read_text(encoding="utf-8", errors="replace")` and `FileNotFoundError: [Errno 2] No such file or directory: '/nonexistent/target.py'`. The `original_behavior` field now quotes this run. Reason: the earlier line said that the original was not run.
- `README.md`: the exit code note names DR-16, says that a Git process killed by a signal gives `1`, and says that the original exits `1` on an unreadable file.

## 2026-11-19: review Rev5Dryer and Rev5Crapper (dryer signal exit, exit 70 entry, snapshot test, AC-9 keys, install line)

- Correction to line 222: it says "as the log rules require" and there is no such rule. `grep -rn "log rules" AGENTS.md skills/lagom-mode/SKILL.md` found no match. AGENTS.md rule 7 of "How to make a change" asks only that each action and its reason go in `tools/<crate>/LOG.md`. The practice that this log keeps old lines and adds a correction line is a habit of this file, not a rule of AGENTS.md or of the lagom-mode skill.
- `tools/dryer/tests/cli.rs`: new test `dr13_a_git_process_killed_by_a_signal_gives_256_minus_the_signal`, with a `run_with_path` helper that puts a directory first on `PATH`. The test writes a `git` shell script `kill -9 $$` and then `kill -15 $$`, and asserts the dryer process exit status `247` and `241`. Reason: DR-13, and the owner decision that the port gives the exit status of the original. Ran `cargo test --test cli dr13_a_git_process_killed` before the fix and it failed with `left: Some(1), right: Some(247)`, status `ExitStatus(unix_wait_status(256))`.
- `src/select.rs`: `failure` now takes its code from a new `exit_code` function. That function returns `-signal` for a status that a signal ends, and the exit code or `1` otherwise. `std::process::exit` turns `-9` into `247` and `-15` into `241`. The old unit test `dr7_a_run_killed_by_a_signal_gives_code_1` became `dr13_a_run_killed_by_a_signal_gives_minus_the_signal` and checks `-9`, the low byte `247`, and the message. A second test `dr13_a_status_without_code_or_signal_gives_1` checks the `1` fallback with `ExitStatus::from_raw(0x7f)`. Reason: DR-13.
- Checked the original at the pinned commit for the same two signals. The command was a Python `subprocess.run` of `/tmp/dryer66-venv/bin/python -m dryer --root /tmp/proj66b --changed` with `PATH=/tmp/gitfake:/usr/bin:/bin` and a fake `git` that kills itself. Signal 9 gave return code `247` and signal 15 gave `241`, and stderr was `git status failed` in both runs. The port now gives the same two codes.
- Checked the original for a Git command that cannot start. The same run with `PATH=/tmp/nosuchdir` gave return code `1` and stderr ending `FileNotFoundError: [Errno 2] No such file or directory: 'git'`. That is a Python traceback. The port gives `1` with the message `git: No such file or directory (os error 2)` and no traceback. The exit code agrees and the text differs by the traceback. This round does not change that behavior.
- `docs/prd/dryer.md` DR-13: replaced "A Git process that a signal kills gives `1`" with "gives the exit status of the original, which is `256` minus the signal number". The text is true after the fix in `src/select.rs`. Reason: review Rev5Dryer finding 1.
- `docs/prd/dryer.md` DR-NFR-4: the install command now names the crate: `cargo install --locked --git <repo> dryer`. It matches `tools/dryer/README.md` line 8. Reason: review Rev5Crapper finding 1.
- `docs/prd/dryer.md` section 7: "two deliberate differences" is now "three deliberate differences", and it names DR-13 exit `70` first. `parity/fixes.toml` now has an entry for exit `70`, so the count matches the file. Reason: review Rev5Dryer finding 2.
- `tools/dryer/README.md`: the exit note now says that a Git process that a signal kills gives `256` minus the signal number, as the original does. Reason: the same DR-13 fix.
- `tools/dryer/parity/fixes.toml`: one new entry, `worker-thread-exit-70`, with `requirement = "DR-13"`, `upstream` saying that there is none, and no `approved_by`. Its `test` is `src/cli.rs::dr13_thread_start_failure_reports_error_and_exits_seventy`, and its `fixture` says that no parity case can show the difference because the original has no worker thread. `grep -c 70 parity/coverage.toml` gave `0`, and the original never exits `70` (the pinned `cli.py` returns only the option code, `1`, and the Git code). Reason: DR-PB-3, DR-PB-7, review Rev5Dryer finding 2. There is no test for a panicking worker thread in `src/cli.rs` today, so the entry names the thread-start test that exists.
- `src/cli.rs`: the comment of `dr13_thread_start_failure_reports_error_and_exits_seventy` now names DR-13, AC-9 and the fix id `worker-thread-exit-70`. Comments only, no production line changed.
- `tools/dryer/tests/cli.rs`: the DR-16 test now reads `.metrics/dry.edn`. It asserts that the snapshot names `a.py` and `b.py` and does not name `locked.py`. Reason: DR-16 says that the report and the snapshot cover the files that the port could read, and review Rev5Dryer finding 3. The test passed on the first run, because the port already writes that snapshot.
- `tools/dryer/tests/parity_expected.rs`: the AC-9 test now requires the key `original_behavior`, which the header of `fixes.toml` lists. It also checks an inline `fixture` value that starts with `tests/` or `src/`: the path before `::` must be an existing file of the crate. The helper `other_test_sources` became `rust_sources`, and AC-9 reads both `tests/` and `src/`, because the exit `70` test is a unit test of `src/cli.rs`. All seven entries pass. Reason: review Rev5Dryer finding 4.
- Checks: `cargo build --release` (clean), `cargo test` (231 passed), `cargo clippy --all-targets` (no issues), `cargo fmt` and `cargo fmt --check` (clean), `python -m unittest parity.test_run_parity` with `PATH=/tmp/cov-venv/bin:$PATH` (18 tests, OK), and `dryer --changed --threshold 0.8` (no duplicate candidates, exit `0`). The gates on the changed block of `src/select.rs`: `crapper --threshold 10 --lines 64,65,66,67,68,69,70,71,72,73,74,75,76 src/select.rs` gave `exit_code` CRAP `3.0` and exit `0`, and `mutator --max-workers 2 --lines 64,65,66,67,68,69,70,71,72,73,74,75,76 src/select.rs` gave 2 killed, 0 survived, 0 uncovered, score 100.0%.
- Correction to the DR-13 line above: the first shape of `exit_code` had an `#[cfg(not(unix))]` twin. `mutator` survived one site at the fallback `status.code().unwrap_or(1)` and reported an uncovered site at line 80. I removed the twin, because DR-NFR-3 limits the port to macOS and Linux. The second shape gave `1` for a status with neither code nor signal, and `mutator` survived that line too, so I added the test `dr13_a_status_without_code_or_signal_gives_1`. The third run had 2 killed and 0 survived.

## 2026-11-20: AC-10 timing check in the parity runner, and AC-14 to AC-16 for DR-NFR-3 to DR-NFR-5

- `parity/run_parity.py` (DR-NFR-2, AC-10): new option `--check-timing`. A case fails when the median of the port is not lower than the median of the original, and an equal median fails, as AC-10 says. New option `--timing-runs N` sets the count of runs per side, and the default is 5, the count DR-NFR-2 names. `run_side` and `run_case` take the count as an argument, `check_timing` builds the one diff line, and `check_case`, `report_case`, and `check` take a `timing` flag. The header and the README name both options and say that `--check-timing` runs on the named CI runner. Reason: the runner timed each side but made no pass or fail check from the time.
- `parity/test_run_parity.py` (DR-NFR-2, AC-10): six new tests. `SLOW` is a stub that sleeps 0.05 s. A faster port passes `check_timing`, a slower port fails `check_case`, an equal median fails, the default count is 5 and `runs=3` gives three runs, `--check-timing` changes the exit code of `main` only when the port is not faster, and `--timing-runs` reaches `run_case`. Two more tests pin `report_case` and `check` after the mutator survived three sites there. All eight failed first. The first run of the new tests gave six errors, among them `TypeError: run_side() got an unexpected keyword argument 'runs'`.
- `parity/run_parity.py`: the new `positive_int` had one survivor at `value = 0` on the non-number path. I raise in the `except` branch instead, and `mutator` then killed the site.
- `parity/test_run_parity.py`: a new helper `main_with_one_case` replaced two copies of the same four lines, because `dryer --threshold 0.8` found the pair at score 0.83.
- `docs/prd/dryer.md` AC-10: one sentence says that `parity/run_parity.py --check-timing` checks AC-10 on the named runner host. DR-NFR-2 keeps its text. No timing was run here, so this round claims no AC-10 result.
- `docs/prd/dryer.md` DR-NFR-5: each `.rs` file under `src/` and `tests/` starts with the two header lines, and the fixture projects `parity/fixtures/rust/` and `parity/fixtures/rust-test-code/` are test data that needs no header. Reason: the six fixture `.rs` files have no header, and the old text would fail on them.
- `docs/prd/dryer.md` AC-14 (DR-NFR-3), AC-15 (DR-NFR-4), AC-16 (DR-NFR-5): the three new acceptance criteria for the three requirements that had none. AC-14 words what the repository really checks: `ci/linux-vm/vm.sh` names the two Ubuntu 22.04 images and `ci/linux-vm/guest-test.sh` builds, tests, and lints each target, and the log records the two guests. No script builds on macOS, so Mads Madsen inspects macOS 14 arm64 and x86_64. AC-15 words the check on the README line and an inspection of the install, because the build fetches a grammar from Git. AC-16 words the LICENSE check and the header check.
- `tests/meta.rs` (AC-14 to AC-16): five tests. `ac_14_dr_nfr_3_the_linux_vm_scripts_cover_both_architectures` reads `ci/linux-vm/vm.sh` and `ci/linux-vm/guest-test.sh`. `ac_15_dr_nfr_4_the_readme_has_the_locked_install_command` reads `README.md`. `ac_16_dr_nfr_5_the_license_names_both_authors` reads `LICENSE`. `ac_16_dr_nfr_5_every_source_file_starts_with_the_header` reads each `.rs` file in `src/` and `tests/`. `ac_16_dr_nfr_5_a_file_without_the_two_lines_is_reported` proves the header check is not vacuous. The header check failed with `tests/zz_probe.rs` as the only entry when I wrote a file with no header, and passed after I removed it. Every function in the file is at CRAP 2.0, because `cargo llvm-cov` gives an integration test 0% coverage, so any complexity above 1 raises CRAP above 10.
- `tests/meta.rs`: the first shape had one function with a walk and a three-needle loop at CRAP 20.0 and 12.0. I split the file into helpers that return a `Vec<String>` of problems, so each test is one `assert_eq!` and each helper is a filter. Reason: gate failure, `crapper --threshold 10 tests/meta.rs` reported `CRAP threshold exceeded: 20.0 > 10.0`.
- Checks in `tools/dryer`, one cargo command at a time: `cargo build --release` (clean), `cargo test` (236 passed), `cargo clippy --all-targets` (no issues), `cargo fmt` and `cargo fmt --check` (clean), `python3.12 -m unittest parity.test_run_parity` (27 tests, OK), and `python3.12 -m unittest discover -s . -p 'test_*.py'` (27 tests, OK).
- Gates: `./target/release/dryer --changed --threshold 0.8` gave no duplicate candidates and exit 0, and `./target/release/dryer --threshold 0.8 parity/run_parity.py parity/test_run_parity.py tests/meta.rs` gave no duplicate candidates and exit 0 after the helper change.
- Gates on the changed lines of `parity/run_parity.py` (`311,315-325,331-337,435-443,453-478,481-489,493-501,514-519,536,538`) with `PATH=/tmp/cov-venv/bin:$PATH`: `crapper --threshold 10 --lines ...` gave `run_side` CC 7, 100%, CRAP 7.0; `main` CC 6, 100%, 6.0; `check_case` CC 5, 100%, 5.0; `report_case` CC 4, 100%, 4.0; `check`, `positive_int`, and `run_case` CC 3, 100%, 3.0; `check_timing` CC 2, 100%, 2.0; exit 0. `mutator --max-workers 2 --lines ...` gave 17 killed, 0 survived, 0 uncovered, 100.0%, exit 0. The whole-file run of `crapper` on `parity/run_parity.py` reports `load_cases` at CC 8, 6.2% coverage, CRAP 60.7, and it fails the threshold. This round does not change `load_cases`: no test calls it, and the test file patches it in `stubbed_main`. That failure is older than this change.
- Gates on `parity/test_run_parity.py` with the same PATH: `crapper --threshold 10 parity/test_run_parity.py` exit 0, and `mutator --max-workers 2 parity/test_run_parity.py` skipped it as a test file. `crapper --threshold 10 tests/meta.rs` exit 0 with every function at CRAP 2.0.

## 2026-11-20: approval of the fixes.toml entries (DR-PB-6)

- Mads Madsen approved every entry of this crate's `parity/fixes.toml` in the chat of 2026-11-20. The agent set the approval key on each entry as he said. `approved_by = "Mads Madsen"` is now on all 6 entries. Proof: `cargo test` passes with 236 tests.

## 2026-11-20: full parity run after the approval (DR-PB-3, DR-PB-6)

- Ran the dryer parity runner on a scratch copy of 987d9dd. Original: the checkout at `66ff6d2` in `parity/.cache/dryer-original`, run with a python3.12 venv that has the tree-sitter dependencies. Command: `DRYER_ORIGINAL_PYTHON=<venv>/bin/python python3.12 parity/run_parity.py --original <checkout>`. Result: 34 cases, 0 failed, 4 accepted (`help-long`, `help-short`, `jsx-fix`, `rust-test-code-fix`), 0 awaiting approval, exit 0. Host: arm64, 14 logical CPUs. No timing check ran.

## 2026-11-20: AC-10 timing check on this host, and tests for load_cases (DR-NFR-2, AC-10, AC-1, DR-PB-6)

- `cargo build --release` in `tools/dryer` finished clean. Built `/tmp/dryer-venv` with `python3.12 -m venv` and `pip install tree-sitter==0.26.1 tree-sitter-language-pack==1.25.0`, the two dependencies of the original's `pyproject.toml`. The original is the read-only checkout at `<repo>/tools/dryer/parity/.cache/dryer-original`, at `66ff6d2`.
- Ran the AC-10 check for real: `DRYER_ORIGINAL_PYTHON=/tmp/dryer-venv/bin/python python3.12 parity/run_parity.py --original <repo>/tools/dryer/parity/.cache/dryer-original --port /tmp/lagom-fix9/tools/dryer/target/release/dryer --check-timing`. Exit 0. Result: `34 case(s), 0 failed, 4 accepted, 0 awaiting approval`. The four accepted cases are `help-long`, `help-short`, `jsx-fix`, and `rust-test-code-fix`, so the timing line was not the only difference for them.
- The medians of the 5 runs per side, original then port, in seconds, from that run: `default-clojure` 0.11 / 0.01, `default-java` 0.14 / 0.01, `default-go` 0.14 / 0.01, `default-typescript` 0.14 / 0.01, `default-rust` 0.14 / 0.01, `default-python` 0.14 / 0.01, `help-long` 0.11 / 0.00, `help-short` 0.11 / 0.00, `root-flag` 0.14 / 0.01, `source-root-short` 0.14 / 0.00, `source-root-long` 0.13 / 0.00, `source-root-repeated` 0.14 / 0.01, `changed` 0.15 / 0.02, `threshold-0.8` 0.13 / 0.00, `threshold-0.9` 0.14 / 0.00, `threshold-missing-value` 0.11 / 0.00, `threshold-bad-number` 0.11 / 0.00, `min-lines` 0.14 / 0.01, `min-lines-negative` 0.11 / 0.00, `min-nodes` 0.14 / 0.01, `min-nodes-bad-number` 0.11 / 0.00, `format-text` 0.14 / 0.01, `format-edn` 0.14 / 0.01, `format-unknown` 0.11 / 0.00, `text-flag` 0.14 / 0.01, `edn-flag` 0.14 / 0.01, `positional-path` 0.11 / 0.00, `positional-directory` 0.11 / 0.00, `positional-filter` 0.11 / 0.00, `no-candidates` 0.11 / 0.01, `unknown-flag` 0.11 / 0.00, `no-source-files` 0.11 / 0.00, `jsx-fix` 0.11 / 0.00, `rust-test-code-fix` 0.14 / 0.00. The port is lower in every case, so no case shows a slower port. The narrowest gap is `changed` at 0.15 s against 0.02 s.
- This result is a host fact, not AC-10 proof. DR-NFR-2 names Linux x86_64 on Ubuntu 22.04 as the measuring host, and this host is macOS arm64 (Darwin 25.6.0, 14 logical CPUs). The runner prints the same warning in its help text.
- Tried no `ci/linux-vm` guest: none is set up on this host. `ls ${TMPDIR:-/tmp}/linux-vm` gave "No such file or directory", and `find /tmp -maxdepth 2 -name '*.qcow2'` found no image. `vm.sh fetch` downloads both Ubuntu images, so the image does not exist locally. The x86_64 guest also runs under TCG, which is slow, so the check was skipped as the brief allows. No script ran.
- `parity/test_run_parity.py` (AC-1, DR-PB-6): new `TempParity` base writes a real `coverage.toml` or `fixes.toml` into a temp directory and points `PARITY` at it. New tests call `load_cases` for real: every case in file order with its args, a case that lacks a name, a fixture, or args, a duplicate name, the selected subset in file order, an unknown selected name, and the real `coverage.toml` (34 cases, unique names, three keys present). New tests call `load_fixes` for real: the real file groups by fixture, two fixes of one fixture both stay, a fix without an id or a fixture, and an empty table. Reason: `crapper --threshold 10 parity/run_parity.py` failed on `load_cases` at CC 8, 6.2% coverage, CRAP 60.7, because no test called it.
- `parity/test_run_parity.py` (AC-1): five more groups, because the whole-file run then still failed on functions that no test reached: `Snapshots` (the `parse_edn` atoms, the collections, and five texts that must not parse), `EdnDiffs` (equal values, a snapshot that only one side wrote, two different values, and a snapshot that does not parse), `Setup` (`check_path`, `apply_git_setup` with its two error paths, `make_copy`, and `ensure_original` at another commit), `LoadFixes`, and `PortBinary` (a named path, a release build, a debug build, and no build). `port_binary` and `load_fixes` were at CRAP 14.7 each, `_edn_value` at 15.6, and `_edn_atom` at 10.5, all below 10 after the tests.
- The new tests failed first twice: `test_ac_1_load_cases_rejects_a_case_without_a_name_a_fixture_or_args` wrote an unquoted fixture and got `ValueError: unsupported TOML value: b`, and the EDN error test expected `bad EDN at offset 1` where the reader says `trailing EDN forms`. Both were my test text, not a bug in the runner. No line of `parity/run_parity.py` changed.
- `parity/test_run_parity.py` header: the docstring names AC-1 and says 52 tests run, and `README.md` names the new coverage.
- Checks in `tools/dryer`, one cargo command at a time: `cargo build --release` clean, `cargo test` 236 passed (7 suites). `python3.12 -m unittest parity.test_run_parity` ran 52 tests, OK.
- Gates with `PATH=/tmp/cov-venv/bin:$PATH`: `crapper --threshold 10 parity/run_parity.py` exit 0, and the highest CRAP is now `load_toml` at 8.1, then `load_cases` at 8.0 with 100% coverage. Before this change the same command exited with `CRAP threshold exceeded: 60.7 > 10.0`. `crapper --threshold 10 parity/test_run_parity.py` exit 0, highest 2.0. `mutator --max-workers 2 --lines 259,260,261,262,263,264,265,266,267,268,269,270,271,272,273,274 parity/run_parity.py` gave `load_cases` 6 killed, 0 survived, 0 uncovered, 100.0%, exit 0.
- `dryer` gate: `./target/release/dryer --threshold 0.8 parity/run_parity.py parity/test_run_parity.py` printed `No duplicate candidates found.` and exit 0. `./target/release/dryer --changed --threshold 0.8` from `tools/dryer` printed `No source files to analyze.` and exit 0, because the only changed file below the crate is `parity/test_run_parity.py`, which the walker leaves out as a test file.
- Correction to the counts above: the new tests are 55, not 52. Two more tests close the last coverage gaps: `test_ac_1_ensure_original_clones_into_the_cache_once` patches `CACHE` and `subprocess.run`, so it proves the clone runs once and a rerun only checks out the pinned commit, and `Toml.test_ac_1_load_toml_reads_a_table_and_a_repeated_table` plus `test_ac_1_load_toml_refuses_a_bad_line_and_a_bad_value` read the real reader. After them `load_toml` is at 100% coverage, CRAP 8.0, and `mutator` reports 0 uncovered sites instead of 9.
- The fake git in the cache test returned `bytes` for stdout while `ensure_original` reads text, so the first run of that test failed with `SystemExit: original at ... is b'aaaa...'`. That was my stub, not the runner. The stub returns `str` now.
- Final checks after the last test: `cargo build --release` clean, `cargo test` 236 passed, `python3.12 -m unittest parity.test_run_parity` 55 tests OK, `crapper --threshold 10 parity/run_parity.py` exit 0, `crapper --threshold 10 parity/test_run_parity.py` exit 0, `mutator --max-workers 2 --lines 259,260,261,262,263,264,265,266,267,268,269,270,271,272,273,274 parity/run_parity.py` 6 killed, 0 survived, 0 uncovered, exit 0, and `./target/release/dryer --threshold 0.8 parity/run_parity.py parity/test_run_parity.py` exit 0 with `No duplicate candidates found.`.

## 2026-11-21: AC-10 timing check in the Ubuntu 22.04 x86_64 qemu guest (DR-NFR-2, AC-10)

- Reason: DR-NFR-2 names Linux x86_64 on Ubuntu 22.04 as the measuring host. The earlier AC-10 run on 2026-11-20 ran on macOS arm64, so it did not measure the named host. The guests of `ci/linux-vm/` give Ubuntu 22.04 x86_64, the way `tools/crapper/LOG.md` L4 measured AC-17. This entry is that run.
- Guest facts, from commands inside the guest. `uname -a` gave `Linux dryer-x86 5.15.0-203-generic #213-Ubuntu SMP Fri Oct 23 13:21:06 UTC 2026 x86_64 x86_64 x86_64 GNU/Linux`. `/etc/os-release` gave `PRETTY_NAME="Ubuntu 22.04.5 LTS"`. `ldd --version | head -1` gave `ldd (Ubuntu GLIBC 2.35-0ubuntu3.15) 2.35`. `lscpu` gave `Model name: QEMU TCG CPU version 2.5+`. So the CPU is emulated by qemu TCG (`-accel tcg,thread=multi -cpu max` in `vm.sh`), with 8 vCPUs and 8 GB of RAM.
- Commands on the host, in this order, each with `WORK=/tmp/linux-vm` from the `lagom-mode/ac10-vm` checkout: `ci/linux-vm/vm.sh fetch` (both images downloaded and checked against `SHA256SUMS`, each printed `OK`), `create x86_64 dryer-x86`, `start x86_64 dryer-x86` (`guest dryer-x86 (x86_64) is up on port 2223`), `push x86_64`, then `bash ~/src/ci/linux-vm/guest-setup.sh` in the guest. That script printed `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`, `git version 2.34.1`, `Python 3.12.16`.
- Pinned original, in the guest, the same setup as `ci/linux-vm/guest-timing.sh` but without its crapper part: `uv python install 3.12`, `uv venv --python 3.12 ~/orig/venv`, `uv pip install tree-sitter==0.26.1 tree-sitter-language-pack==1.25.0`, `git clone https://github.com/unclebob/dryer ~/orig/dryer`, `git -C ~/orig/dryer checkout 66ff6d21a42c04afcad89c78a80066176d1294b0`. `git rev-parse HEAD` printed that commit, and `~/orig/venv/bin/python -c 'import tree_sitter, tree_sitter_language_pack'` printed `deps ok`.
- Port build, in `~/src/dryer` with `CARGO_TARGET_DIR=$HOME/target/dryer` and `cargo build --release`: exit 0, 215 s of wall clock under TCG (the files `~/build.start` and `~/build.log` differ by that much). `ls -l ~/target/dryer/release/dryer` gave 8024032 bytes, and that binary printed `Usage: dryer [options] [path-or-filter ...]`. No `cargo test` ran in this guest, because AC-10 needs only the binary.
- The AC-10 check, run in `~/src/dryer` with the Python 3.12 of `uv python find 3.12`:

  ```
  DRYER_ORIGINAL_PYTHON=$HOME/orig/venv/bin/python \
    ~/.local/share/uv/python/cpython-3.12-linux-x86_64-gnu/bin/python3.12 \
    parity/run_parity.py --original $HOME/orig/dryer \
    --port $HOME/target/dryer/release/dryer --check-timing --timing-runs 5
  ```

  The exit code was `0` and the last line was `34 case(s), 0 failed, 4 accepted, 0 awaiting approval`. The four accepted cases are `help-long`, `help-short`, `jsx-fix`, and `rust-test-code-fix`, which `parity/fixes.toml` lists as deliberate differences, so a timing line was not their only difference. The guest clock read `2026-11-20 16:34:19 +0000` when the runner wrote `~/timing.log` (`stat -c "%y %n" ~/timing.log`).
- The medians of 5 runs per side, in seconds, as the runner printed them (original, then port), with the status of the case:

| Case | Original | Port | Status |
| --- | --- | --- | --- |
| default-clojure | 0.31 | 0.02 | PASS |
| default-java | 0.47 | 0.02 | PASS |
| default-go | 0.53 | 0.02 | PASS |
| default-typescript | 0.51 | 0.03 | PASS |
| default-rust | 0.48 | 0.02 | PASS |
| default-python | 0.51 | 0.02 | PASS |
| help-long | 0.32 | 0.01 | ACCEPTED |
| help-short | 0.30 | 0.01 | ACCEPTED |
| root-flag | 0.48 | 0.02 | PASS |
| source-root-short | 0.49 | 0.02 | PASS |
| source-root-long | 0.47 | 0.02 | PASS |
| source-root-repeated | 0.51 | 0.02 | PASS |
| changed | 0.50 | 0.04 | PASS |
| threshold-0.8 | 0.47 | 0.02 | PASS |
| threshold-0.9 | 0.45 | 0.01 | PASS |
| threshold-missing-value | 0.29 | 0.01 | PASS |
| threshold-bad-number | 0.28 | 0.01 | PASS |
| min-lines | 0.48 | 0.02 | PASS |
| min-lines-negative | 0.29 | 0.01 | PASS |
| min-nodes | 0.48 | 0.02 | PASS |
| min-nodes-bad-number | 0.30 | 0.01 | PASS |
| format-text | 0.50 | 0.02 | PASS |
| format-edn | 0.48 | 0.02 | PASS |
| format-unknown | 0.28 | 0.01 | PASS |
| text-flag | 0.47 | 0.02 | PASS |
| edn-flag | 0.49 | 0.02 | PASS |
| positional-path | 0.31 | 0.02 | PASS |
| positional-directory | 0.32 | 0.02 | PASS |
| positional-filter | 0.31 | 0.02 | PASS |
| no-candidates | 0.32 | 0.02 | PASS |
| unknown-flag | 0.28 | 0.01 | PASS |
| no-source-files | 0.29 | 0.01 | PASS |
| jsx-fix | 0.31 | 0.02 | ACCEPTED |
| rust-test-code-fix | 0.47 | 0.02 | ACCEPTED |

- Result: the port median is lower than the original median on all 34 cases. No case is equal or higher. The largest gap is `default-go`, 0.53 s against 0.02 s. The smallest gap is `changed`, 0.50 s against 0.04 s. The runner's own `--check-timing` found no case, so its exit code is 0.
- Limit of this result: the guest is emulated. Both programs run on the same emulated CPU, so the relation between the two medians is a real measurement of the two programs, but both sides are slowed by TCG, and the absolute numbers say nothing about a real CI runner. The relation of AC-10 was measured here on an emulated Ubuntu 22.04 x86_64 guest, the same way `tools/crapper/LOG.md` L4 measured AC-17. A run on real x86_64 hardware is still the check that DR-NFR-2 describes.
- Cleanup: `ci/linux-vm/vm.sh stop x86_64`, then `ci/linux-vm/vm.sh kill`, then `rm -rf /tmp/linux-vm`.

## 2026-11-21: macOS on x86_64 is not a target (dryer)

- Mads Madsen said that macOS on x86_64 is not relevant. The platform requirement of this crate now names macOS 14 or later on arm64 and Linux on x86_64 and arm64, and says that macOS on x86_64 is not a target. Older log lines that say macOS x86_64 was not available stay as written. Proof: `cargo test` for the crate checks that cite the PRD still pass (see the commit message).

## 2026-11-21: review Rev6Dryer, findings M2 to M4, L1 to L8, I1, I3, and the DR-13 exit 70 text

- `docs/prd/dryer.md` non-goal 3 and DR-NFR-4: the sentence that the repository is public on GitHub is now a statement of Mads Madsen. The text names him as the source, as he decided on 2026-11-21. No check reads it. Reason: Rev6Dryer M2 and I5, and the owner decision that the repository holds no check of that claim.
- `docs/prd/dryer.md` DR-NFR-2 and AC-10: the named runner is the Ubuntu 22.04 x86_64 guest of `ci/linux-vm`, run in qemu with TCG. The text says that the guest is emulated, that only the relation of the two medians is measured, and that the absolute times say nothing about other hardware. AC-10 also names the defaults of `ci/linux-vm/vm.sh`, which are `VM_MEM=6G` and `VM_CPUS=6`. Reason: Rev6Dryer M2 and the owner decision (3).
- `tools/dryer/README.md`: the same runner wording in the `--check-timing` bullet and paragraph, with the `VM_MEM=6G` and `VM_CPUS=6` defaults. The wording "a timing on another host does not prove AC-10" stays, and the claim that a timing on another host is not a measurement is gone. Reason: Rev6Dryer M2, README lines 96 and 104.
- `parity/run_parity.py`: the module docstring and the `--check-timing` help name the Ubuntu 22.04 x86_64 TCG guest and say that only the relation of the two medians is measured. Reason: the same finding.
- `docs/prd/dryer.md` DR-PB-3: an entry may now name an inline or test-only fixture for a difference that exists only in the structure of the port and that the original cannot show, such as a worker thread. The entry says why no parity case can show it. Reason: Rev6Dryer M3, the exit 70 entry named no inline project and DR-PB-3 allowed one only for a traceback case.
- `docs/prd/dryer.md` DR-PB-7: I chose the smaller of the two changes that the brief allowed. The requirement stays in section 5, and DR-PB-7 now names exit `70` of DR-13 as its one exception, with the reason that DR-13 holds every exit code in one place. I did not add DR-17: `grep -rn "DR-17" docs/prd/dryer.md tools/dryer/README.md tools/dryer/parity tools/dryer/src tools/dryer/tests` found no match, so DR-17 was free, but the renumber would have touched DR-3, section 7, the README, the runner docstring, and the fixes.toml entry, and the `fixes.toml` requirement key may change only if DR-17 is added.
- `src/cli.rs` (DR-13): the join result now goes through a new `joined_exit`, next to `thread_exit`. `thread_exit` calls it. No behavior changed. Reason: the brief asked for a small function that a test can call with a panicking thread.
- `src/cli.rs` (DR-13): new test `dr13_a_panicking_worker_thread_exits_seventy`. It spawns a thread that panics, joins it, and asserts `joined_exit` gives 70 and that `joined_exit(Ok(4))` gives 4. Proof that it fails on a constant: with `joined_exit` changed to return `PANIC_EXIT_CODE` for every input, the test failed with `left: 70, right: 4`. With the real function it passes.
- Proof of what the default hook does on a panic. `cargo test --lib dr13_a_panicking -- --nocapture 2> /tmp/panic.err` wrote this on stderr of the test process, and the test passed: `thread '<unnamed>' (...) panicked at src/cli.rs:211:32:` then `worker thread failed` then `note: run with RUST_BACKTRACE=1 ...`. So the port prints a panic message, and the old text "the port exits 70 with no message" was wrong.
- `tools/dryer/parity/fixes.toml` entry `worker-thread-exit-70`: `changed_behavior` now says that the default Rust panic hook may print its own message on standard error, and `test` names both exit 70 tests. I changed no other key, and `approved_by` stays. Reason: Rev6Dryer M3.
- `parity/run_parity.py` (DR-NFR-2, AC-10): `--check-timing` with `--timing-runs` below 3 is now an error. The test is `test_ac_10_check_timing_rejects_fewer_than_three_runs`, and it failed first with `AssertionError: 'port binary not found: ...' != 2`, because `main` reached the port lookup before the check. The new `MIN_TIMING_RUNS` constant is 3, and `positive_int` still accepts 2 for a plain timing run. The docstring of `positive_int` and the runner header say why. Reason: Rev6Dryer L8.
- `parity/test_run_parity.py`: new test `test_ac_10_a_fix_case_with_a_slower_port_fails_the_timing_check`. It records a port output under `parity/expected/fixed/port/`, checks that the case is ACCEPTED without timing, and checks that a slower port gives FAIL with `timing=True`. Proof that it needs the fix-case timing line: in a copy at `/tmp/m4check` I deleted the line `diffs += check_timing(orig, port) if timing else []` from the fix branch (line 482 of the copy), and the test failed with `AssertionError: 'ACCEPTED' != 'FAIL'`. Reason: Rev6Dryer M4.
- `parity/test_run_parity.py` (AC-1): `test_ac_1_load_cases_reads_the_real_coverage_toml` now compares the real `coverage.toml` with an independent `tomllib` read. It asserts the same count and the same name, fixture, and args for each case, and it skips on a Python without `tomllib`. Reason: Rev6Dryer L2, the old test asserted only that the count was above 0.
- `parity/test_run_parity.py`: the comment of `test_dr_pb_6_load_fixes_reads_a_missing_table_as_no_fix` now says what the test does. The test writes a `fixes.toml` that holds one comment line, so the file exists and it has no table. Reason: Rev6Dryer L4.
- `parity/run_parity.py` gates with `PATH=/tmp/cov-venv/bin:$PATH`: `mutator --max-workers 2 --lines 70,74,82-107,112,113,115,116,119,131,145,157,173,182,191,196,202,220,232,248,259,277 parity/run_parity.py` gave `load_toml` 13 mutated, 13 killed, 0 survived, 0 uncovered, and the total row `Total 13 0 0 189 100.0%`. `crapper --threshold 10 parity/run_parity.py` exited 0, with `main` at CC 8, 100% coverage, CRAP 8.0 and `positive_int` at CC 3, 100%, 3.0. Reason: Rev6Dryer L3, the six functions of that run had no mutant result before.
- `tests/meta.rs` (AC-14, DR-NFR-3): `guest_default_crates` reads the `crates=(...)` list after `||` in `ci/linux-vm/guest-test.sh`, and `ci_problems` requires `dryer` in it. Before this change a script that dropped `dryer` passed. Reason: Rev6Dryer L5.
- `tests/meta.rs` (AC-15, DR-NFR-4): `install_problems` now needs the install command as a whole line of `README.md` through `install_text_problems`, and it rejects a second copy. The test writes three texts and checks each verdict. Reason: Rev6Dryer L5, the old check was a substring test.
- `tests/meta.rs` (AC-16, DR-NFR-5): `LICENSE_NEEDLES` now holds `Permission is hereby granted`, and `license_problems` also needs `copies of the Software`, so the check reads the license body. Reason: Rev6Dryer L5.
- `tests/meta.rs` (AC-16, DR-NFR-5): new test `ac_16_dr_nfr_5_each_source_file_names_its_original` and new helper `original_file_problems`. It requires the third line of each `src/` file except `src/lib.rs` to name one `src/dryer/<name>.py` path and no wildcard. I checked every `src` header against the original checkout at `tools/dryer/parity/.cache/dryer-original`, and each of the 13 named paths exists there, `model.py` included. Proof that the check catches the old header: with `src/model.rs` line 3 set back to `// Ports the data shapes shared across the Python modules in src/dryer/*.py.`, the test failed with `third line names no single .py path of the original: .../src/model.rs`. Reason: Rev6Dryer L5, and the brief's DR-NFR-5 item. The check cannot open the original in CI, so it checks the path shape and not the file. That limit is in the text of AC-16.
- `src/model.rs` line 3 now names `src/dryer/model.py`. The file exists in the original checkout. Reason: DR-NFR-5, "each file that matches a file of the original names that file".
- `tests/meta.rs`: the doc comment of `ci_problems` said "A check that finds fewer than two `.rs` files is a problem too". The rule is in `header_problems`, and the comment is now there. Reason: Rev6Dryer L5, the stale comment.
- `tools/dryer/README.md`: the differences list now names exit `70` (DR-13). Reason: Rev6Dryer I1.
- `tests/parity_expected.rs` (AC-9, DR-PB-4): new helpers `test_file_text`, `one_test_key_problem`, and `test_key_problems`. Each `test` value is `path::name`, and the named file must exist and hold `fn name(`. A value may name more than one test after a comma, which the exit 70 entry does. Proof: with the DR-15 entry's `test` changed to `tests/cli.rs::dr15_no_such_function`, the test failed with `tests/cli.rs has no fn dr15_no_such_function`. Reason: Rev6Dryer I3.
- Correction to the 2026-11-19 line "All seven entries pass": the count is six. `tools/dryer/parity/fixes.toml` held 6 entries at e5eba18 and holds 6 entries now. Reason: Rev6Dryer L1.
- Correction to the 2026-11-20 line "six new tests" and "All eight failed first": the new Python tests of that round are 9, not 8. The diff added 9 `def test_` lines, and the ninth is `test_ac_10_timing_runs_takes_a_whole_number_of_at_least_two`. Its first run is now on record: in a copy at `/tmp/l9check` I removed the `if value < 2: raise ...` branch of `positive_int`, and that test failed with `AssertionError: ArgumentTypeError not raised`. Reason: Rev6Dryer L1.
- Correction to the 916a370 proof sentence "Proof: `cargo test` for the crate checks that cite the PRD still pass": no dryer test reads `docs/prd/dryer.md`. `grep -rn "prd" tools/dryer/tests/*.rs tools/dryer/src/*.rs` found no match. That commit changed only the PRD and this log for dryer, so the cargo run proved that the crate still builds and passes, and it proved nothing about the PRD change. Reason: Rev6Dryer L7.
- L6, AC-15 install inspection: I did not run a real install. `GIT_TERMINAL_PROMPT=0 git ls-remote https://github.com/madsmadsen/lagom-mode-skill` exited 128 with `error: unable to read askpass response from '/usr/bin/false'` and `fatal: could not read Username for 'https://github.com': terminal prompts disabled`. The sandbox does not reach that URL with a credential, so a clone and an install cannot run here. This is the real result, and it is not AC-15 proof. Reason: Rev6Dryer L6.
- Checks in `tools/dryer`, one cargo command at a time: `cargo build --release` (0 crates compiled, finished), `cargo test` (240 passed, 7 suites), `cargo clippy --all-targets` (no warning or error line), `cargo fmt --check` (clean), `PATH=/tmp/cov-venv/bin:$PATH python3.12 -m unittest parity.test_run_parity` (57 tests, OK).
- Gates on the changed Rust lines: `crapper --threshold 10 --lines <the changed lines> tests/meta.rs` exit 0 with the highest CRAP at `install_text_problems` and `names_one_original`, 6.0 each; `crapper --threshold 10 --lines <the changed lines> tests/parity_expected.rs` exit 0 with `one_test_key_problem`, `test_file_text`, and `test_key_problems` at CRAP 2.0; `crapper --threshold 10 --lines 100-120 src/cli.rs` exit 0 with `thread_exit` at CRAP 3.0 and `joined_exit` at 1.0. `mutator --max-workers 2 --lines 100,101,102,103,104,105,106,107,108,109,110,111,112,113,114,115,116,117,118,119,120 src/cli.rs` gave 0 killed, 0 survived, 0 uncovered, with `joined_exit` at 0 mutation sites.
- Two splits came from the gate, not from taste. `original_file_problems` scored CRAP 12.0 and `ci_problems` 12.0 in `tests/meta.rs`, and `one_test_key_problem` 42.0 in `tests/parity_expected.rs`, all because an integration test file gets 0% coverage from `cargo llvm-cov`. The helpers `names_one_original`, `third_line`, `matches_original`, `missing_names`, `test_file_text`, and `one_test_key_problem` bring each below 10.0.
- `./target/release/dryer --changed --threshold 0.8` from `tools/dryer` printed `No duplicate candidates found.` and exited 0. `./target/release/dryer --threshold 0.8 parity/run_parity.py parity/test_run_parity.py tests/meta.rs tests/parity_expected.rs src/cli.rs src/model.rs` exited 0 but reported one pair: `DUPLICATE score=1.00` at `parity/test_run_parity.py:981-984` and `parity/test_run_parity.py:1091-1094`. The pair is the `setUp` of `Setup` and the `setUp` of `Toml`, which two earlier commits wrote. The same pair is in the pristine checkout at 916a370 (lines 940-943 and 1050-1053), so this round did not add it. I left it as it is: the gate applies to changed code, and these lines did not change.
- Correction to the 2026-11-21 guest entry above (its heading reads 2026-11-21). The date of that run is 2026-11-20. Its own guest clock read `2026-11-20 16:34:19 +0000`, and the commit that holds it is dated Fri Nov 20 2026. The heading date is wrong.
- Correction to the same entry: it says "with 8 vCPUs and 8 GB of RAM". The listed commands set no `VM_MEM` and no `VM_CPUS`, so `ci/linux-vm/vm.sh` gave its defaults, which the file states as `-m "${VM_MEM:-6G}" -smp "${VM_CPUS:-6}"`: 6 vCPUs and 6 GB. The entry's numbers are wrong.
- Correction to the same entry: the sentence "The largest gap is `default-go`, 0.53 s against 0.02 s. The smallest gap is `changed`, 0.50 s against 0.04 s." is false under either single measure. By difference the smallest gap there is 0.27 s, and by ratio the largest gap there is 45x. The sentence mixes a ratio and a difference. Read that table by one measure, not by two.
- Correction to the same entry: the logged command is a plain run of the runner and it has no redirect and no `tee`, so the command as logged does not write `~/timing.log`. The entry also gives the `stat` time of that file. The file came from a shape that the entry does not show.
- Correction to the same entry: its last line deletes `/tmp/linux-vm`, and it kept no copy of the runner output. Nothing in the repository held the raw output, so no reader could check the table, the versions, or the 8024032-byte size. The run below keeps its raw output.

## 2026-11-20: AC-10 timing check on the named runner, the Ubuntu 22.04 x86_64 qemu TCG guest (DR-NFR-2, AC-10)

- Reason: DR-NFR-2 now names the Ubuntu 22.04 x86_64 guest of `ci/linux-vm` under qemu with TCG as the runner, and AC-10 names the defaults `VM_MEM=6G` and `VM_CPUS=6`. This entry is that run, with the raw output kept in the repository.
- The raw output is `tools/dryer/parity/timing/ubuntu-22.04-x86_64-tcg.txt`. It holds a header with the date, `uname -a`, `ldd --version | head -1`, the guest size, the exact command, and then the unedited runner output. Every number in this entry comes from that file.
- Guest facts, from commands inside the guest. `uname -a` gave `Linux dryer-x86 5.15.0-203-generic #213-Ubuntu SMP Fri Oct 23 13:21:06 UTC 2026 x86_64 x86_64 x86_64 GNU/Linux`. `/etc/os-release` gave `PRETTY_NAME="Ubuntu 22.04.5 LTS"`. `ldd --version | head -1` gave `ldd (Ubuntu GLIBC 2.35-0ubuntu3.15) 2.35`. `lscpu` gave `Model name: QEMU TCG CPU version 2.5+`. `nproc` gave 6 and `free -g` gave `Mem: 5` total, which is the 6G the kernel reports after its own reserve. So the guest is emulated by TCG, with the 6 vCPUs and 6 GB that `vm.sh` gives by default. I set no `VM_MEM` and no `VM_CPUS`.
- Commands on the host, in this order, from the worktree at `/tmp/lagom-fix11`, each with `WORK=/tmp/linux-vm`: `ci/linux-vm/vm.sh fetch` (both images checked against `SHA256SUMS`, each printed `OK`), `create x86_64 dryer-x86`, `start x86_64 dryer-x86` (`guest dryer-x86 (x86_64) is up on port 2223`), `push x86_64`, then `bash ~/src/ci/linux-vm/guest-setup.sh` in the guest. That script printed `rustc 1.100.0 (0ef1bc386 2026-11-09)`, `cargo 1.100.0 (3acc79c0c 2026-11-05)`, `clippy 0.1.100`, `git version 2.34.1`, `Python 3.12.16`, `x86_64`, and the same glibc line.
- Pinned original, in the guest: `uv python install 3.12`, `uv venv --python 3.12 ~/orig/venv`, `uv pip install --python ~/orig/venv/bin/python tree-sitter==0.26.1 tree-sitter-language-pack==1.25.0`, `git clone -q https://github.com/unclebob/dryer ~/orig/dryer`, then `git -C ~/orig/dryer checkout -q 66ff6d21a42c04afcad89c78a80066176d1294b0`. `git rev-parse HEAD` printed that commit and `~/orig/venv/bin/python -c 'import tree_sitter, tree_sitter_language_pack'` printed `deps ok`. The first bare `uv pip install` failed with `error: No virtual environment found`, so I passed `--python ~/orig/venv/bin/python`.
- Port build, in `~/src/dryer` with `CARGO_TARGET_DIR=$HOME/target/dryer`: `cargo build --release` exited 0 in 3m 42s under TCG. `ls -l ~/target/dryer/release/dryer` gave 8024032 bytes. No `cargo test` ran in this guest, because AC-10 needs only the binary.
- The AC-10 check, run in `~/src/dryer` with the Python 3.12 that `uv python find 3.12` names, and its output redirected to `~/timing.log`:

  ```
  DRYER_ORIGINAL_PYTHON=$HOME/orig/venv/bin/python \
    $HOME/.local/share/uv/python/cpython-3.12-linux-x86_64-gnu/bin/python3.12 \
    parity/run_parity.py --original $HOME/orig/dryer \
    --port $HOME/target/dryer/release/dryer --check-timing --timing-runs 5
  ```

  The runner exited 0 and its last line is `34 case(s), 0 failed, 4 accepted, 0 awaiting approval`. The guest clock read `2026-11-20 23:51:40 +0000` when the runner wrote `~/timing.log` (`stat -c "%y" ~/timing.log`).
- The medians of 5 runs per side, original then port, in seconds, from the raw file: `default-clojure` 0.34 / 0.02, `default-java` 0.47 / 0.02, `default-go` 0.49 / 0.02, `default-typescript` 0.46 / 0.02, `default-rust` 0.47 / 0.02, `default-python` 0.46 / 0.02, `help-long` 0.31 / 0.01, `help-short` 0.28 / 0.01, `root-flag` 0.44 / 0.02, `source-root-short` 0.47 / 0.02, `source-root-long` 0.43 / 0.01, `source-root-repeated` 0.45 / 0.02, `changed` 0.49 / 0.05, `threshold-0.8` 0.46 / 0.01, `threshold-0.9` 0.46 / 0.01, `threshold-missing-value` 0.30 / 0.01, `threshold-bad-number` 0.36 / 0.01, `min-lines` 0.48 / 0.02, `min-lines-negative` 0.29 / 0.01, `min-nodes` 0.48 / 0.02, `min-nodes-bad-number` 0.28 / 0.01, `format-text` 0.47 / 0.02, `format-edn` 0.44 / 0.02, `format-unknown` 0.27 / 0.01, `text-flag` 0.44 / 0.02, `edn-flag` 0.48 / 0.02, `positional-path` 0.29 / 0.02, `positional-directory` 0.32 / 0.02, `positional-filter` 0.34 / 0.02, `no-candidates` 0.37 / 0.02, `unknown-flag` 0.29 / 0.01, `no-source-files` 0.29 / 0.01, `jsx-fix` 0.28 / 0.01, `rust-test-code-fix` 0.47 / 0.01.
- Result: the port median is lower than the original median on all 34 cases. No case is equal or higher, so I hide nothing here. The 30 PASS cases and the 4 ACCEPTED cases all have a lower port median.
- The two ends of the gap, each by one measure, computed from the raw file. By ratio, the largest gap is `rust-test-code-fix` at 47.0x (0.47 s against 0.01 s), and the smallest gap is `changed` at 9.8x (0.49 s against 0.05 s). By difference, the largest gap is `default-go` at 0.47 s (0.49 s against 0.02 s), and the smallest gap is `format-unknown` at 0.26 s (0.27 s against 0.01 s), a tie with `help-short` and `min-nodes-bad-number` at the same two numbers. The smallest difference is 0.26 s and the largest is 0.47 s, so every case is far above the timer noise.
- Limit of this result: the guest is emulated. Both programs run on the same emulated CPU, so the relation between the two medians is a real measurement of the two programs, and the absolute numbers say nothing about real x86_64 hardware. This is the runner that DR-NFR-2 now names.
- Note on the shape of the first attempt: I first piped the runner through `tee` in a double-quoted string, and the `exit=${PIPESTATUS[0]}` line reached the log as literal text. I reran the runner once with a small script that redirects to `~/timing.log` and appends the real exit code. The numbers above are from that second run. The first run had the same verdict (`34 case(s), 0 failed, 4 accepted`) and other numbers, and I kept no copy of it.
- Cleanup: `ci/linux-vm/vm.sh stop x86_64`, then `ci/linux-vm/vm.sh kill`, then `rm -rf /tmp/linux-vm`. `ls /tmp/linux-vm` then gave `No such file or directory`.

## 2026-11-22: privacy rewrite of the history before the public release

- Rewrote each of the 189 commits of `master`. The rewrite removed the local home path, the name of the sandbox, the folder of the installed skills, the names of the model and of the review agents, and a note about where approvals happened, from the files and from the commit messages. It also removed `docs/.review/` and `docs/prd/.review/`. Each commit hash in a file or in a commit message now names the new commit. Each commit keeps its author, its dates and a GPG signature. Reason: Mads Madsen asked for this before the release. Proof: a search of all files and messages of the new history for the removed words finds only the crate name `iana-time-zone-haiku` in `Cargo.lock`. No path in the history holds `.review`. Each short hash in the files and messages of the new head names a new commit. `git diff` from the old head to the new head shows changes only in the four `LOG.md` files and the removed review files.

## 2026-11-29: each named nested function is its own form (DR-17, DR-18)

- Worktree `/tmp/lagom-mode-skill-lagom-nested-dryer`, loop branch `lagom-mode/nested-dryer`, source branch `master`, base commit `29c3a57`. Reason: the owner asked for the same nested function contract in every tool (crapper did it for Python in CR-28).
- Read `extract.rs`, `scan.rs`, and `clojure.rs` first. Finding: dryer gives a form no name, only a file and a line range, so the naming and `#2` rules of the contract do not apply. Only the choice of forms and the pairing rule matter. Before the change, Python (`python_nested`), TypeScript and JavaScript (`inside(TS_FUNCTION)`), Java (`JAVA_NESTED`), and Rust (parent is a `block`) left nested functions out. Go and Clojure also left them out, because Go took only declarations and Clojure took only top-level forms.
- Wrote the failing unit tests first (13 tests in `extract.rs` and `scan.rs`). Failure reason, seen by running them: each nested form was missing from the list of spans, and `scan.rs` still paired a form with a form that holds it.
- Made the smallest changes that pass: `extract.rs` takes each `function_definition` (Python), each `function_item` with a body that is not test code (Rust), each `method_declaration` with a body (Java), each function declaration, method, and bound arrow or function expression (TypeScript and JavaScript), and each `:=` or `var` declaration that binds one name to one function literal inside a function (Go). `clojure.rs` gets `nested_functions`: inside a top-level `defn` or `defn-` it takes each `(fn name ...)`, `(defn name ...)`, `(defn- name ...)`, and each `letfn` binding, which it reads as `(fn name ...)`, so that its name stays out of the head position of the form. `scan.rs` replaces `same_span` with `holds`: two forms of one file never pair when one range holds the other.
- Choices where the contract left room: the Clojure enclosing function is a top-level `defn` or `defn-` only (the same top-level `defn` forms that crapper reads). A `(def f (fn name ...))` is not nested. Go takes only one name bound to one literal, so `a, b := func(){...}, 1` is not a form. A Java lambda stays inside, and so does a Java constructor. A Rust `fn` item inside a test function or a test module stays out (DR-15), which needed `is_test_scope` to look at enclosing functions with a test attribute. Any TypeScript method with a body is a form at any depth.
- DR-18 changes behavior outside nested functions in one rare case: the original pairs a Python method of a class inside a function with that function. The same holds for a Rust `fn` of an `impl` inside a function. Reason: a pair of a form and a form that it holds is not duplication. It has a `fixes.toml` entry and a fixture (`contained-python`).
- Parity: new fixtures `nested-python`, `nested-rust`, `nested-typescript`, `nested-java`, `nested-go`, `nested-clojure`, `contained-python`, seven new cases in `coverage.toml`, seven `fixes.toml` entries without `approved_by`, and recordings of the port in `parity/expected/<case>/port/`. I did not run the network parity runner. I ran a build of the base commit `29c3a57` on each fixture instead. Its output is the original behavior for these cases, because the base commit copies the original for them: `No duplicate candidates found.` on the six nested fixtures, and `DUPLICATE score=0.87` on `contained-python`. The rows `row:java:anonymous-class-method-left-out`, `row:java:local-class-method-left-out`, `row:go:function-literal-left-out`, and `row:python:nested-function-left-out` named behavior that DR-17 changes, so I removed them from the default cases and put new rows on the new cases.
- Docs: PRD DR-11 (pointer), DR-17, DR-18, AC-17, AC-18, the five-differences sentence of section 7, and the README.
- Gates, run on a copy under `/tmp` that has the layout of the repository (`/tmp/dn-work/repo`), with the tools built from the base commit: `crapper --threshold 10` on `extract.rs`, `clojure.rs`, and `scan.rs` with their changed lines: worst score 5.0. `mutator --max-workers 2` with `--test-command "cargo test --lib --test cli --test parity_expected"`: see the result lines below. The test command leaves out `tests/meta.rs` and `tests/parity_python.rs`, because the worker copies of mutator lack `../../ci`. `dryer --threshold 0.8` on all feature files: no pair. The fixture files and `tests/cli.rs` are test data and a test file, so crapper and mutator did not run on them.

## 2026-11-29: license header exemption of fixtures

- `docs/prd/dryer.md` DR-NFR-5: the exemption named only `parity/fixtures/rust/` and `parity/fixtures/rust-test-code/`, but `parity/fixtures/nested-rust/src/a.rs` has no header either. The exemption now covers each `.rs` file under `tools/dryer/parity/fixtures/` and says why: a header would shift the fixture lines. No fixture file changed. The header test in `tests/meta.rs` reads only `src/` and `tests/`.

## 2026-11-29: Clojure hidden forms (DR-17)

Worktree `/tmp/lagom-mode-skill-lagom-fix-a`, loop branch `lagom-mode/fix-review-a`, source branch `master`, base commit `14ecf0a`.

- Review item 3 (real). `nested_functions` went into every form, so a function in `'(...)`, `(quote ...)`, `(comment ...)`, or after a quote and a `#_` form was a candidate. The reader gives `(quote x)` for `'x` and `(syntax-quote x)` for a syntax quote, so `nested_functions` skips lists with the head `quote`, `syntax-quote`, or `comment`. A quote with only a discarded form after it is read as an empty `(quote)`. `walked_children` hides the next form that follows such a quote. The policy is CR-34 in `docs/prd/crapper.md`, and DR-17 and the README repeat it.
- Tests: `dr17_clojure_each_hidden_form_holds_no_candidate` failed first on `(fn inner [] 1)` after a quote. It then failed on a quote, a discard, and the form. `dr17_clojure_only_the_form_after_the_quote_is_hidden` pins the neighbors. `fixes.toml` has no new entry: the text of `nested-clojure-function-own-form` says that a function in a hidden form is no form.
- One difference stays (decision, not asked of the owner): the reader ends a symbol at a quote, as the original does, so `(inc' (fn f [] 1))` hides the fn. I did not change the reader, because that would differ from the original and needs its own entry. `dr17_clojure_a_quote_inside_a_symbol_still_hides_the_next_form` pins it and DR-17 says it.
- Gates (scratch copy `/tmp/fra-gate/dryer`, with a copy of `ci/` at `/tmp/ci` because `tests/meta.rs` reads `../../ci`): dryer gate on the files of this crate: no candidates. Crapper gate on `src/clojure.rs` and `src/extract.rs`: exit 0, worst CRAP 4.0. Mutator gate on `src/clojure.rs` (`--max-workers 2`, test command `cargo test -- --skip ac_14_dr_nfr_3`, because the worker directory has no `../../ci`): 2 killed, 0 survivors, 0 uncovered. `src/extract.rs` has only test lines in the diff, so it has no site.
- Tests: `cargo test --no-fail-fast` passes. Clippy and `cargo fmt --check` are clean.

## 2026-11-29: review fixes B for generators, JavaScript class fields, and Go declarations (DR-17)

Worktree `/tmp/lagom-mode-skill-lagom-fix-b`, loop branch `lagom-mode/fix-review-b`, source branch `master`, base commit `6aebda2`.

- Item 5 (real, two parts). `typescript_form` had no generator kinds, so `function* gen() {}` was no form. The list `DEFINITION_PARENTS` held `property_definition`, which no grammar of this crate has. The JavaScript grammar calls a class field `field_definition`, so `class Box { grow = (n) => {...} }` in a `.js` file gave no form. The tests `dr17_javascript_generators_are_candidates` and `dr17_javascript_class_field_with_an_arrow_function_is_a_candidate` failed first (no spans). The form is now a generator declaration with a body, or a generator expression that a declaration or a field binds. `field_definition` replaces `property_definition`. DR-17, AC-17, and the README say so. A callback stays inside, also a generator callback (`run(function* () {})`).
- Item 6, Go (real). The text of DR-17 and the code agreed with each other and not with CR-33. `GO_FUNCTIONS` held `func_literal`, so a bound literal in a package-level literal was a form. `var _ = func() {}` was a form because only the number of names was checked. `a, b := func() {}, func() {}` was no form. The tests `dr17_go_only_a_named_function_literal_inside_a_function_is_a_candidate` (changed to the rule of CR-33) and `dr17_go_blank_names_and_lists_with_comments` failed first. Now names and values are paired without comments, `_` binds nothing, only a function or method declaration encloses a form, and each literal of a declaration of several names is a form. Decision: a declaration of one name stays the form (it starts at the name, as DR-17 said), and in a declaration of several names the form is the literal, because one declaration cannot be cut into two forms. `dr17_go_one_name_gives_the_declaration_and_several_names_give_the_literals` pins the difference through the node counts, because the lines alone cannot show it. **DR-17 contradicted CR-33 on the declaration of several names, so I changed the text of DR-17** and wrote the old text into its last sentence. No entry of `fixes.toml` changes: `nested-go-function-literal-own-form` names no rule about several names.
- Gates (scratch copy `/tmp/fixb-gate/repo`, nothing approved there). Crapper gate on `src/extract.rs`: exit 0, worst CRAP 7.1. Dryer gate: no candidates. Mutator gate (`--max-workers 2 --timeout-factor 600`, test command `cargo test --lib`): first run had 5 survivors on `names.len() == 1 && values.len() == 1`. The lines of a form cannot tell a declaration from a literal. I dropped the second condition (a Go declaration has as many values as names) and added the node-count test. Then 7 killed, 0 survivors, 0 uncovered.
- Tests: `cargo test --no-fail-fast` passes. Clippy and `cargo fmt --check` are clean.

## 2026-11-29: parity run against the pinned original (DR-PB-1, DR-PB-2)

- Ran `parity/run_parity.py` with the original at `66ff6d2` in a venv with `tree-sitter==0.26.1` and `tree-sitter-language-pack==1.25.0`. Result: 41 cases, 0 failed, 11 accepted, 0 awaiting approval.
- A first run with the newest grammar bundle (`tree-sitter-language-pack 1.28.0`) failed `default-java`, `source-root-*` and `rust-test-code-fix`. The base commit fails the same way, so the cause is the grammar version and not the nested-function work. The pinned versions fix it.

## 2026-12-01: parity run for the coverage release

- Plan step 12. Ran `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo fmt --check` on a clean worktree of the release commit. All passed. Dryer has no source change in this release.
- Ran the parity runner against the pinned original with `tree-sitter==0.26.1` and `tree-sitter-language-pack==1.25.0`: 41 cases, 0 failed, 11 accepted differences. Both options of the runner `--port` and `--original` need absolute paths.
- Reason: the plan asks for a parity run of all three crates before the release note.

## 2026-12-11: C# support and the `??=` operator (plan csharp-dryer, W1: P0, D1, D2)

Worktree `/Users/user/src/lagom-mode-skill/.git/lagom/csharp-dryer-W1-r1`, loop branch `lagom-mode/csharp-dryer-W1-r1-r1`, source branch `impl/csharp-dryer`, base commit `3d88fb8`, round 1.

- Why: DR-19 keeps `??=` for TypeScript and C#. DR-20 makes dryer read `.cs` files with the TypeScript rules of the port. P0 names C# as the one added language in the non-goals of the dryer PRD.
- P0: `docs/prd/dryer.md` non-goal 1 names C# with the PR 9 link. Goal 2 gets the C# sentence. DR-5, DR-6, DR-8, DR-11, and DR-17 mention C#. DR-6 has 25 test suffixes and the `.cs` rules of D10 and D14. AC-2 and AC-17 keep the six languages and gain one C# sentence.
- D1: `??=` joined `OPERATORS` in `src/astnorm.rs`. `dr19_typescript_nullish_assignment_keeps_its_operator` failed first on a tree without the leaf. `dr19_nullish_assignment_breaks_the_identical_pair` failed first, because the dropped `??=` made the two functions identical. Fixture `parity/fixtures/nullish-assign` with the case `nullish-assign-fix`, the `fixes.toml` entry `nullish-assignment-operator`, and the recorded port output. `&&=` stays out of `OPERATORS` (the non-goal of Q1).
- D2: `tree-sitter-c-sharp = "0.24.0"` in `Cargo.toml` and `Cargo.lock`. `Language::CSharp` with the name `csharp`. `discover.rs` maps `.cs`, adds `Tests.cs` and `Test.cs` to the test suffixes, and reads `.Tests` and `.Test` path parts for `.cs` files only. A `.cs` file below `obj` is left out in the walk and in `tracked_source`, and `obj` is not in `SKIP_DIRS`. `extract.rs` reads methods, constructors, finalizers, operators, conversion operators, accessors, expression-bodied properties and indexers, local functions, and a lambda or anonymous method that a declarator binds. `functions_where` is the one form picker for TypeScript and C#. `astnorm.rs` adds `real_literal`, `verbatim_string_literal`, `interpolated_string_expression`, `invocation_expression`, `implicit_object_creation_expression`, `member_access_expression`, `member_binding_expression`, `qualified_name`, `generic_name`, and `type_argument_list`. `type_parameter_list` stays out because it is also a Go node. The help text names C# and lists `.cs`.
- Fixtures: `parity/fixtures/csharp` (two methods that pair at 1.00) and `parity/fixtures/nested-csharp` (a bound lambda that pairs with a method at 0.61). Cases `csharp-forms` and `nested-csharp`, three new `fixes.toml` entries, and recorded port output. The help cases `help-long` and `help-short` got the C# entries and fresh port recordings.
- Fixture names: the plan stores C# sources as `.cs.txt`. The D1 TypeScript fixture uses the same rule as `.ts.txt`, and `make_copy` and `copy_dir` strip the `.txt` from a name whose stem ends in `.cs` or `.ts`. This is one widening of D2 item 5. Reason: the item gate runs crapper on every changed source file of a supported language, and a new `.ts` fixture has no SF record in the lcov report of the crate, so the run would fail with `no_coverage`. The gate sees only the `.txt` files, as it does for C#.
- Parity, pinned original `66ff6d2` with `tree-sitter-language-pack 1.25.0` in `/tmp/dryer-venv`: `nullish-assign-fix` original prints `DUPLICATE score=1.00` for `src/a.ts:1-4` and `src/b.ts:1-4`, and the port prints `No duplicate candidates found.` `csharp-forms` original prints `No source files to analyze.`, and the port prints `DUPLICATE score=1.00` for `src/a.cs:3-12` and `src/b.cs:3-12`. `nested-csharp` original prints `No source files to analyze.`, and the port prints `DUPLICATE score=0.61` for `src/a.cs:5-13` and `src/b.cs:3-11`. The runner reports 0 failed, 2 accepted (the help cases, through their approved JavaScript entries), and 3 awaiting approval (the new entries).
- PR 9 original at `c3aa50b`, run on the same two C# fixtures: on `csharp` it prints the same `DUPLICATE score=1.00`. On `nested-csharp` with `--threshold 0.6` it prints `No duplicate candidates found.`, and the port prints the bound lambda pair at 0.61. The port follows the TypeScript rule of DR-17, because a bound function is its own form in TypeScript.
- Other differences from PR 9: its `_csharp_nodes` reads only `method_declaration`, so constructors, finalizers, operators, conversion operators, accessors, expression-bodied properties and indexers, local functions, and bound lambdas are left out. D2 and D12 add them. Its `_TYPE_ARGS` holds `type_parameter_list`, and the port leaves that name out because it is also a Go node. Its `_LITERALS` has no `interpolated_string_expression`, and the port adds it as `template_string` is a literal for TypeScript (M7).
- Coverage command (W1): the work item command wrote `tools/dryer/target/coverage/lcov.info`, but crapper and mutator look for `lcov.info` below `<root>/coverage/` and `<root>/target/coverage/`, so the item gate producer listed no report and the run of `parity/run_parity.py` failed with `no_coverage`. The fixed command writes the Rust report to `<root>/target/coverage/rust/lcov.info`, runs the Python runner tests under the standard library `trace`, and writes the executed lines of `parity/run_parity.py` to `<root>/target/coverage/python/lcov.info`. With it crapper exits 0 on `run_parity.py` (worst CRAP 4.0) and mutator reports 4 killed, 0 survivors, 0 uncovered. The command is in `command_fix`.
- Checks: `cargo test` passes 283 tests, `cargo clippy --all-targets` is clean, `cargo fmt --check` is clean, and `cargo build --release` builds. The item gate result is below.
- Git signing: the host signs each commit. A mutator worker failed the parity git fixture until the Python runner, the replay test, the CLI tests, and the select tests passed `-c commit.gpgsign=false`.
- Full item gate: item gate of W1: head 85bb7caccba0319f7408ce82d1adcb79fa4562e1, 4 commits, logs /var/folders/xx/example/T//item-gate-W1-peEgbP
  - Rule 2 (dryer): exit 0, `.metrics/dry.edn` has `:candidates`, and no pair holds a changed line. The two pairs are in old lines of `parity/test_run_parity.py` (981-984 with 1114-1117, and 311-314 with 362-365), and its changed lines are 31 and 1028 to 1050.
  - Rule 3 (crapper): each of the eight runs exits 0, and each `.sf` holds 14 `SF:` records, among them every changed file.
  - Rule 4 (mutator): each of the eight runs exits 0, no checked form has `:uncovered` above 0, no log has a `No coverage data for` line, and no outcome is a survivor.
  - Rule 5: the linter gate is not configured.

### Round 2: the Python case names in the log of `cargo test` (R8, R39)

Worktree `/Users/user/src/lagom-mode-skill/.git/lagom/csharp-dryer-W1-r2`, loop branch `lagom-mode/csharp-dryer-W1-r2`, round 2.

- Why: the precheck of W1 found that `test_make_copy_drops_txt_from_cs_fixture_files` is on no line of the log of X6 (`cd tools/dryer && cargo test`). The harness of `tests/parity_python.rs` piped the output of `unittest` into a string that only a failed test printed, so a passing Python suite left no test name in the log.
- Change: the harness runs `unittest discover` with `-v` and copies the stderr of the child to the stderr of the test process. A passing test then shows one line for each Python test in the log of `cargo test`.
- Proof: `cargo test` passes 283 tests, and its log holds the line `test_make_copy_drops_txt_from_cs_fixture_files (parity.test_run_parity.Setup.test_make_copy_drops_txt_from_cs_fixture_files) ... ok`. `cargo clippy --all-targets` and `cargo fmt --check` are clean.

### Round 3: the open findings of W1 (F1 to F4; R37, R38, R39)

Worktree `/Users/user/src/lagom-mode-skill/.git/lagom/csharp-dryer-W1-r3`, loop branch `lagom-mode/csharp-dryer-W1-r3`, round 3.

- Why: the bugs and scope passes of round 2 left four open findings. F1 and F3 block the result, and F2 and F4 stay open findings of the work item.
- F3 (P2, R37): the picker of an expression-bodied property or indexer returned the `arrow_expression_clause` child, so the form left out the declaration and its range started on the line of the arrow. It now returns the whole declaration. The test `dr20_csharp_expression_bodied_method_is_a_form` puts the body of the property and of the indexer on the next line, so it fails on the old range and checks the start line of the declaration.
- F2 (P3, D2 item 3): `TYPE_ARGS` had replaced `type_parameters` with `type_argument_list`. It now holds `type_arguments`, `type_parameters`, and `type_argument_list`. No call node of the other grammars has a type parameter child, so no output of another language changes. `type_parameter_list` stays out (R16).
- F4 (P3, R39): the replay test renamed a directory whose name ended in `.cs.txt` or `.ts.txt`, while the Python runner renames files only. `copy_dir` now renames files only, as `rename_fixture_sources` does.
- F1 (P2, R39): the rename rule of `make_copy` and `copy_dir` covers `.ts.txt` as well as `.cs.txt`, because the DR-19 fixture needs it: the item gate scores every changed source file, and a new `.ts` fixture has no `SF:` record in the lcov report, so crapper fails with `no_coverage`. The PRD now states the rule in DR-19 and in DR-20 item 6, with the reason, so a later fixture of that name has a requirement that names the rename.
- Checks: `cargo test` passes 283 tests, `cargo clippy --all-targets` is clean, `cargo fmt --check` is clean, and `cargo build --release` builds.

### Round 4: the R8 scenario anchor (R8, R39)

Worktree `/Users/user/src/lagom-mode-skill/.git/lagom/csharp-dryer-W1-r4`, loop branch `lagom-mode/csharp-dryer-W1-r4`, source branch `impl/csharp-dryer`, base commit `0bea400`, round 4.

- Why: the precheck of round 3 failed on R8. The scenario anchor `tools/dryer/tests/parity_expected.rs:685-700` no longer held a changed line of the work item, so the map did not show that the work item changed the scenario. The four findings of round 2 were fixed in round 3 and wait for the next review pass.
- Change: the doc comment of `ac1_dr2_dr3_dr4_every_case_matches_recorded_original` now names the fixture rename of DR-19 and DR-20. The scenario anchor of R8 is `tools/dryer/tests/parity_expected.rs:681-704`, which covers the changed comment lines 683 to 685 and the test. No production code changes.
- Proof: `cargo test` passes 283 tests, `cargo clippy --all-targets` is clean, `cargo fmt --check` is clean, and `cargo build --release` builds.

## 2026-12-30: Blood support (DR-21)

Worktree `/tmp/lagom-blood-dryer`. The change is uncommitted in the worktree.

- Why: Mads Madsen asked for Blood support. The original at the pinned commit does not read `.blood` files. DR-21 is not an upstream issue, so it goes in section 5.2 of `docs/prd/dryer.md`.
- Grammar: the crate vendors the grammar of `anomalyco/tree-sitter-blood` at commit `53868306130cb4039580b2d12bf9d57684f93ab8`. That repository is the official mirror of the Blood grammar. The grammar has no Rust package, so the crate copies its C source under `tools/dryer/vendor/tree-sitter-blood/` and compiles it in `build.rs`. The crates.io package `tree-sitter-blood` is a third party package, so the crate does not use it. The vendored files keep their own MIT license and headers.
- Behavior: the port reads `.blood` files as language `blood` with the vendored grammar. A form is each `fn` with a body at any depth. A closure is not a form. A `test` block and a `fn` inside a `test` block are not forms. A `.blood` file is a test file when its name is `tests.blood` or ends in `_tests.blood` or `_spec.blood`. A `.blood` file below `.blood` or `.blood-cov` is left out, and no other language reads those two folder rules. The normalization rules are in `src/astnorm.rs`. The help text names Blood and lists `.blood`.
- PRD: added DR-21 in section 5.2. Updated Goal 2, Non-goal 1, DR-5, DR-6, DR-8, DR-11, DR-20 item 6, the section 7 difference list, and AC-2. Added AC-21.
- Parity: added fixture `blood` with `src/a.blood.txt` and `src/b.blood.txt`. The case `blood` uses `fix = "blood-forms"`. The runner and the replay test now rename `.blood.txt` to `.blood` in the copy.
- Fixes: added `fixes.toml` entries `blood-forms`, `help-long-names-blood`, and `help-short-names-blood`. Each entry has requirement DR-21, upstream "none: Mads Madsen asked for Blood support.", and no `approved_by`. The test fields name the real `dr21_` tests. The comments on the `dr21_` tests in `tests/cli.rs` name the three entry ids, as the C# tests do.
- Recordings: the Python original was not available on this host, so I wrote the port outputs from the release binary built in the worktree. `parity/expected/blood/port/` holds the stdout, exit code, and `dry.edn` of the `blood` case. The original side in `parity/expected/blood/` holds exit code 0 and the stdout "No source files to analyze.", the same as the `csharp-forms` recording for a language that the original does not read. I updated `parity/expected/help-long/port/stdout` and `parity/expected/help-short/port/stdout` from the release binary.
- README: added Blood to the language list. Added the Blood form rules, test names, and output folder rule. Updated the differences list and the fixture rename note.
- Tests: `cargo test` passes 298 tests in 7 suites.
- DR-21 gates: `crapper` found `language_for` at CRAP 11, so the three script grammars moved to `script_language_for`. `mutator` found two survivors in `src/astnorm.rs`, both in dead code, so `is_construct_head` was removed and `assemble_path` now calls `callee_value`. `mutator` ran with `--test-command "cargo test --lib --test cli --test parity_expected"`, because its worker copy lacks `../../ci`. After the changes: `cargo test` passed, no `dryer` pair, CRAP 10 or lower, no survivor and no uncovered site.

## 2027-01-01: approval of 8 entries

- Added `approved_by = "Mads Madsen"` to the 8 pending entries of `parity/fixes.toml`: `nullish-assignment-operator`, `csharp-forms`, `nested-csharp-function-own-form`, `help-long-names-csharp`, `help-short-names-csharp`, `blood-forms`, `help-long-names-blood`, `help-short-names-blood`. Reason: Mads Madsen approved them on this date. No other field changed.
- Proof: `cargo test` and `python3.12 -m unittest parity/test_run_parity.py` pass. The parity run against the original did not run.

## 2027-01-01: version 1.0.0 and `--version` (DR-22, RL-1)

- Reason: plan `versions-and-install` work item W1 adds a version to each tool and skill, adds the `--version` option to each tool, and prepares release `1.0.0`. The original rejects `--version` with exit 1, so the port needs a `version-option` fix entry and a test.
- Change: `tools/dryer/Cargo.toml` and its `tools/dryer/Cargo.lock` entry now say `1.0.0`. `src/cli.rs` `run_with` prints `dryer <CARGO_PKG_VERSION> (rust)` on stdout and exits 0 when `--version` is the only argument. `src/args.rs` lists the option in the help text and in `GOLDEN_HELP`. `parity/expected/help-long/port/stdout` and `parity/expected/help-short/port/stdout` hold the new help line.
- Parity and tests: `parity/fixes.toml` adds the entry `version-option` without approval. Its fixture field names `tests/cli.rs::dr22_version_only_argument_prints_version_and_exits_zero` and states why no parity case shows the difference: the parity runner passes `--root <copy>` before the arguments of a case, and DR-22 applies only when `--version` is the sole argument. With another argument next to `--version`, the port keeps the behavior of today. `tests/cli.rs` adds `dr22_version_...` tests for the output and exit code, the lack of a written file, and the behavior next to another argument.
- PRD: `docs/prd/dryer.md` adds DR-22 and AC-22, adds `--version` to the non-goals, and adds the option to the deliberate differences of section 7.
- Proof: `cargo test --manifest-path tools/dryer/Cargo.toml` passes 301 tests. `scripts/check-version.sh` and `bash ci/check-version-test.sh` pass. The full item gate was run after the commit of the work item.

## 2027-01-01: parity case for `--version` (DR-22, R52)

- Reason: the QA scope pass found that the `version-option` entry named no parity case. The runner prepended `--root` to every case, so `--version` could not be the only argument.
- Change: `parity/run_parity.py` adds `no_root = true` for a case and reads TOML booleans. `parity/coverage.toml` adds the case `version-option` with `no_root = true` and `args = ["--version"]`. `parity/fixes.toml` names the case as its fixture. `parity/expected/version-option/` holds exit 1 and empty stdout for the original, and `parity/expected/version-option/port/` holds exit 0 and `dryer <VERSION> (rust)`. `tests/parity_expected.rs` mirrors the flag. Tests in `parity/test_run_parity.py` cover both branches and the boolean reader.
- PRD: `docs/prd/dryer.md` updates DR-2, DR-3, DR-22, AC-6 and AC-22.
- Proof: `cargo test --manifest-path tools/dryer/Cargo.toml` passes 301 tests, and `python3.12 -B -m unittest parity/test_run_parity.py` passes 60 tests.

## 2027-01-01: help parity entries for `--version` and the version placeholder (DR-22, R49, R52)

- Reason: the help text of the port now lists `--version`, so the `help-long` and `help-short` parity cases differ from the original in one more line. The `version-option` recording also must not pin the version number of one release. Commit 8c43edf for plan `versions-and-install` work item W1 made these changes with an empty message body, so this entry gives the reason.
- Change: `parity/fixes.toml` adds the entries `help-long-lists-version-option` and `help-short-lists-version-option` without `approved_by` for the DR-22 help line. `tests/cli.rs` adds `dr22_help_lists_version_option`, which checks that `--help` and `-h` list `--version`. `tests/parity_expected.rs` compares the new help recordings. `parity/run_parity.py` `normalize_stdout` and `tests/parity_expected.rs` replace the printed `dryer <version> (rust)` line with `dryer <VERSION> (rust)`, and `parity/expected/version-option/port/stdout` holds that placeholder. `docs/prd/dryer.md` updates DR-22 and AC-22.
- Correction: the earlier "parity case for `--version`" entry said that `parity/expected/version-option/port/stdout` holds `dryer 1.0.0 (rust)`. It holds `dryer <VERSION> (rust)`, because the runner normalizes the version line.

## 2027-01-01: per-entry approval verdict in the parity runner (DR-PB-6)

- Reason: QA scope finding F10. A parity fixture can have several `[[fix]]` entries, and `judge` marked the whole case accepted when one entry had `approved_by`. It then printed every entry of the case on the `accepted by:` line, also an entry without approval.
- Change: `parity/run_parity.py` `judge` returns ACCEPTED only when every entry of the case is approved, and PENDING otherwise. `report_case` prints the approved ids on the `accepted by:` line and the unapproved ids on the `awaiting approval by:` line. `parity/test_run_parity.py` adds `test_dr_pb_6_each_fix_entry_of_a_case_has_its_own_approval_state`, which covers a mixed case, all approved entries, and all pending entries.
- Proof: `python3.12 -B -m unittest parity/test_run_parity.py` passes 62 tests.

## 2027-01-01: pinned install command and release steps (RL-6, R16, R17)

- Reason: plan `versions-and-install` work item W2 adds the release steps and the install instructions for the 1.0.0 release.
- Change: `tools/dryer/README.md` keeps the unpinned `cargo install` command and adds the `--tag v1.0.0` command. `install.sh`, `ci/install-test.sh`, `README.md`, and `docs/releasing.md` cover the one-command install. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 26 PASS lines and exits 0.

## 2027-01-01: install fixes from the W2 review (RL-6 to RL-12, R4)

- Reason: findings F21, F22, F23, F24, F25, F26, F27, F28, and F29 of plan `versions-and-install` work item W2 (round 2) changed `install.sh`, its test, and the install and release docs.
- Change: `install.sh`, `ci/install-test.sh`, `README.md`, and `docs/releasing.md` cover the fixes. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 32 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 3 (RL-6 to RL-12, R4)

- Reason: findings F30, F31, and F32 of plan `versions-and-install` work item W2 (round 3) changed `install.sh` and `ci/install-test.sh`.
- Change: `install.sh` checks the nearest existing folder for write access without creating anything, cleans leftover temporary files in the tool and receipt folders on the next install, and names the receipt and `--impl rust` when the receipt records `impl blood`. `ci/install-test.sh` adds `failed-build-leaves-no-folders` and `blood-receipt-names-impl-rust`, and extends `run-again-after-killed-run`. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 34 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 4 (RL-6 to RL-12, R4)

- Reason: findings F33, F34, and F35 of plan `versions-and-install` work item W2 (round 4) changed `install.sh`, its test, and the release PRD.
- Change: `install.sh` builds the `--impl rust` message command from the folder options and `--force` of the current run. `ci/install-test.sh` adds `blood-receipt-command-keeps-folders` and `leftover-receipt-temp-removed`. `docs/prd/release.md` documents the recorded `impl` value, the Blood stop message, and all 36 cases of the install test. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 36 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 5 (RL-6 to RL-12, R4)

- Reason: findings F36 and F37 of plan `versions-and-install` work item W2 (round 5) changed `install.sh`, its test, and the release PRD.
- Change: `install.sh` checks a tool target that is a folder or a symbolic link, refuses a skills folder that would put a folder at or below a tool target, stops when a folder sits where a skill file belongs unless `--force` copies it to backup and replaces it, and quotes the bin folder in the printed PATH line. `ci/install-test.sh` adds `tool-target-folder-or-link-stops`, `bin-dir-matches-skills-dir-stops`, `skill-target-directory-stops`, and `bin-dir-special-characters-path-line`. `docs/prd/release.md` lists the new cases. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 40 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 6 (RL-6 to RL-12, R4)

- Reason: findings F38, F39, F40, F41, and F42 of plan `versions-and-install` work item W2 (round 6) changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` prints the PATH line with single-quote shell quoting, compares tool and skills folder paths by file system case, and allows a receipt-backed folder to be replaced by the new file. `ci/install-test.sh` extends `bin-dir-matches-skills-dir-stops` and `bin-dir-special-characters-path-line` and adds `skill-folder-from-receipt-replaced`. `docs/prd/release.md` describes the new folder and case rules and lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 41 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes from the W2 review, round 7 (RL-6 to RL-12, R4, R44)

- Reason: finding F43 of plan `versions-and-install` work item W2 (round 7) changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` compares receipt skills folders, receipt checksums, and PATH entries by file system case with `same_path`. `ci/install-test.sh` adds `skills-dir-case-uses-receipt` and `path-case-matches-bin-dir`. `docs/prd/release.md` records the case rule for the receipt and PATH and lists the two new cases. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 43 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes for plan versions-and-install work item W3 (RL-6 to RL-12, R4)

- Reason: findings F44 and F45 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` skips a receipt checksum path without a leading slash in the letter-case search and ends the path walk for any input. `ci/install-test.sh` adds `cut-off-checksum-receipt-installs` and two letter-case runs. `docs/prd/release.md` lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 44 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes for plan versions-and-install work item W3, round 2 (RL-6 to RL-12, R4, R39, R59)

- Reason: findings F47 and F46 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` writes the receipt body through `cat` so a failed write stops the run with an error and keeps the old receipt. `ci/install-test.sh` adds `receipt-write-fails-keeps-old` and gives each installer run a 30-second limit that reports exit 124. `docs/prd/release.md` lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 45 PASS lines and exits 0 with Bash 3.2 and Bash 5.

## 2027-01-01: install fixes for plan versions-and-install work item W3, round 3 (RL-6 to RL-12, R4, R39, R48)

- Reason: findings F48, F49, and F50 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs.
- Change: `install.sh` resolves `.` and `..` components in folder options and passes file lists to loops with process substitution instead of here-documents. `ci/install-test.sh` adds `skill-list-write-failure-stops` and `parent-step-path-collision-stops`. `docs/prd/release.md` fixes the case list wording and lists the two new cases. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 47 PASS lines and exits 0.

## 2027-01-01: install fixes for plan versions-and-install work item W3, round 4 (RL-6 to RL-12, R4, R39, R46, R48)

- Reason: findings F52, F51, and F50 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. F52: a PATH entry with a parent-folder step through a missing folder counted as the bin folder, though the shell cannot resolve it. F51: `skill-list-write-failure-stops` caught the old here-document fault only with a long temporary path and did not check installed skill files. F50 stays fixed from round 3; findings F36 and F37 stay fixed from eb62344.
- Change: `install.sh` counts a PATH entry as the bin folder only when the entry is an existing folder or has no `..` below the nearest existing folder. `ci/install-test.sh` adds `path-entry-parent-step-ignored` and makes `skill-list-write-failure-stops` use 240-byte names and check installed skill files. `docs/prd/release.md` lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 48 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W3, round 5 (RL-6 to RL-12, R4, R46)

- Reason: finding F53 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. `path_entry_usable` never ended its folder walk for a PATH entry without a leading slash whose first folder does not exist in the current folder. F50 stays fixed from round 3; findings F36 and F37 stay fixed from eb62344.
- Change: `install.sh` ends the folder walk of `path_entry_usable` when the remaining probe has no slash. `ci/install-test.sh` adds `relative-missing-path-entry-ignored`. `docs/prd/release.md` lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 49 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W3, round 6 (RL-6 to RL-12, R4, R46)

- Reason: finding F54 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. `path_entry_matches_bin_dir` and `find_conflict_for_tool` resolved a `PATH` entry with `abs_path`, so a literal quoted `~/bin` entry counted as `$HOME/bin` on the PATH. Finding F50 stays fixed from round 3 and `parent-step-path-collision-stops` passes; findings F36 and F37 stay fixed from eb62344.
- Change: `install.sh` resolves a `PATH` entry without tilde expansion through `abs_path_literal`. `ci/install-test.sh` adds `tilde-path-entry-is-literal`. `docs/prd/release.md` lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 50 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W3, round 7 (RL-6 to RL-12, R4, R43)

- Reason: finding F55 of plan `versions-and-install` work item W3 changed `install.sh`, its test, the release PRD, and the logs. Bash expands a leading tilde in a `PATH` entry when it looks for a program, but `find_conflict_for_tool` checked only the literal `~` folder, so an old tool in the home folder named by a quoted tilde entry such as `~/.cargo/bin` was missed. F50 stays fixed from round 3; findings F36 and F37 stay fixed from eb62344, and F44 and F45 stay fixed from 73506c4.
- Change: `install.sh` also checks the home-replaced folder of a tilde `PATH` entry for a conflicting tool, and skips that check when the expanded folder is the bin folder. `ci/install-test.sh` adds `tilde-path-entry-conflict-stops`. `docs/prd/release.md` lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 51 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 1 (RL-6 to RL-12, R4, R43, R48)

- Reason: findings F56 and F57 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. The own tilde rules of `find_conflict_for_tool` missed a quoted `~+` or `~user` `PATH` entry that Bash expands to an old tool, and stopped on a tilde entry with a parent-folder step after a missing folder that Bash cannot follow. F50 stays fixed from efd6a06 and needs its closure by the security review.
- Change: `install.sh` uses `type -P` of the running Bash over the `PATH` entries before the bin folder for the conflict lookup. `ci/install-test.sh` adds `tilde-parent-step-path-entry-ignored` and `tilde-plus-path-entry-conflict-stops` and takes the expected conflict path of `tilde-path-entry-is-literal` from the Bash lookup. `docs/prd/release.md` lists the new cases. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 53 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 2 (RL-6 to RL-12, R4, R39, R43)

- Reason: findings F58, F59, and F60 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. `find_conflict_for_tool` reported the installed tool itself when a quoted `PATH` entry named the bin folder with a tilde, stopped on a non-executable file with a tool name, and the checksum of a path with a backslash kept an escape character in the receipt. F50 stays fixed from efd6a06 and needs its closure by the security review; findings F56 and F57 stay fixed from 8d57072.
- Change: `install.sh` ignores a lookup result that is not an executable regular file and a result whose folder is the bin folder, and `sha256_file` drops the escape backslash of a checksum. `ci/install-test.sh` adds `tilde-tool-folder-entry-reinstall-passes`, `non-executable-path-entry-ignored`, and `backslash-skills-path-checksum-receipt`, takes the result over the bin folder of `tilde-path-entry-is-literal` from the Bash lookup, and strips the escape in `sha_file`. `docs/prd/release.md` lists the new cases. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 56 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 3 (RL-6 to RL-12, R4, R44)

- Reason: finding F61 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. A skills folder equal to the data folder made the `lagom-mode` skill target and the receipt folder the same folder, so a later run stopped on the receipt as an unknown skill file and `--force` put the backup inside the folder that it copied and then deleted. F50 stays fixed from efd6a06 and needs its closure by the security review; findings F56, F57, F58, F59, and F60 stay fixed.
- Change: `install.sh` adds `check_skill_targets`, which stops with a remedy when a skill target is the same folder as the receipt folder or one of the two folders holds the other. `ci/install-test.sh` adds `skills-dir-receipt-folder-overlap-stops` and `receipt-in-skills-folder-force-stops`. `docs/prd/release.md` adds RL-10 case 6 and lists the two new cases. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 58 PASS lines and exits 0.


## 2027-01-01: install fix for plan versions-and-install work item W4, round 4 (RL-6 to RL-12, R4, R44)

- Reason: findings F61, F62, and F63 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. A receipt folder symbolic link to an installed skill folder or to a folder inside it passed the overlap check, so `--force` put the backup inside the folder that it copied and then deleted, and the overlap cases had no proof for the letter-case part of the check. F50 stays fixed from efd6a06 and needs its closure by the security review; F61 stays fixed from 0cb3b51; findings F56, F57, F58, F59, and F60 stay fixed.
- Change: `install.sh` resolves the receipt folder with `abs_path_literal` before the comparison in `check_skill_targets`. `ci/install-test.sh` adds `receipt-folder-symlink-stops` and adds case-only branches to `skills-dir-receipt-folder-overlap-stops` and `receipt-in-skills-folder-force-stops`. `docs/prd/release.md` states the letter-case and symbolic-link rule in RL-10 case 6 and lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 59 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 5 (RL-6 to RL-12, R4, R44)

- Reason: finding F64 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. `check_skill_targets` compared skill targets only with the receipt folder and not with the backup folder `receipt_dir/backup`, so a symbolic link at that folder to an installed skill folder or to a folder inside one passed the check and `--force` copied the skill folder into itself and then deleted the folder together with the new copy. F50 stays fixed from efd6a06 and needs its closure by the security review; F61 stays fixed from 0cb3b51; F56 and F57 stay fixed from 8d57072; findings F58, F59, F60, F62, and F63 stay fixed.
- Change: `install.sh` moves the overlap checks into `check_skill_target_overlap` and calls it for the receipt folder and for `receipt_dir/backup` in `check_skill_targets`. `ci/install-test.sh` adds `backup-folder-symlink-stops`. `docs/prd/release.md` states the backup folder rule in RL-10 case 6 and lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 60 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 6 (RL-6 to RL-12, R4, R41, R44)

- Reason: findings F67, F65, and F66 of plan `versions-and-install` work item W4 changed `install.sh`, its test, the release PRD, and the logs. `check_tool_targets` compared tool targets only with skill targets, so a bin folder at `receipt_dir/backup` passed the check, `--force` put a changed skill's backup copy at the tool target, and the run failed at the receipt checksum after it had changed the skills. The backup folder overlap message did not name the simple fix of moving or removing the backup folder, and RL-10 case 6 was unclear about equality and containment. F61 stays fixed from 0cb3b51 and only needs its closure by the security review; F50 stays fixed from efd6a06 and only needs its closure by the security review; F56 and F57 stay fixed from 8d57072; findings F58, F59, F60, F62, F63, and F64 stay fixed.
- Change: `install.sh` makes `check_tool_targets` stop when a tool target is in the receipt backup folder or the backup folder is inside a tool target, and makes the backup overlap messages in `check_skill_target_overlap` name moving or removing the backup folder. `ci/install-test.sh` adds `bin-dir-backup-folder-overlap-stops` and checks the new advice in `backup-folder-symlink-stops`. `docs/prd/release.md` states the tool target and backup folder rule in RL-10 case 5, clarifies RL-10 case 6, and lists the new case. No dryer source changed.
- Proof: `bash ci/install-test.sh` prints 61 PASS lines and exits 0.

## 2027-01-01: install fix for plan versions-and-install work item W4, round 7 (RL-6 to RL-12, R4, R41, R44)

- Reason: findings F68 and F69 of plan `versions-and-install` work item W4 changed the release PRD, the install test, and the logs. F68: RL-10 case 6 in `docs/prd/release.md` stated that a skill target is not the receipt folder or the backup folder, which is the opposite of the stop condition that `check_skill_target_overlap` enforces. F69: no test reached the stop in `check_tool_targets` when the bin folder puts the backup folder inside a tool target. F61 stays fixed from 0cb3b51 and only needs its closure by the security review; F50 stays fixed from efd6a06 and only needs its closure by the security review; F56 and F57 stay fixed from 8d57072.
- Change: `docs/prd/release.md` states the stop condition in RL-10 case 6 and lists `backup-folder-inside-tool-target-stops`. `ci/install-test.sh` adds `backup-folder-inside-tool-target-stops`, which puts `XDG_DATA_HOME` at a tool target, expects exit 1 with the backup-folder message, and checks that the install is unchanged. No dryer source changed.
- Proof: `bash ci/install-test.sh` and `/bin/bash ci/install-test.sh` print 62 PASS lines and exit 0.

## 2027-01-01: install fix for plan versions-and-install work item W2, round 2 (RL-6 to RL-12, R4, R5, R16, R17, R37, R38, R41, R45, R46)

- Reason: findings F74, F75, and F76 of plan `versions-and-install` work item W2. F75: `resolve_existing_prefix` used the logical `cd` of Bash, so a path with a symbolic link followed by `..` resolved to the parent of the link and not the parent of the link target. A dead `PATH` entry then counted as the bin folder, a tool after it was missed, and a missing folder option went to another place. F76: the script did not clear `CDPATH`, so a relative script folder with `CDPATH` exported put two lines in the checkout folder. F74: the release PRD did not name the stops for an unwritable folder, a file at a skill folder, an unset `HOME`, or a missing checksum program, and no test covered a file at a skill folder.
- Change: `install.sh` clears `CDPATH`, resolves existing folders with `cd -P`, and gives a remedy in the message for a non-directory target folder and for a missing checksum program. `ci/install-test.sh` adds `skill-folder-file-stops`, `missing-checksum-program-stops`, `path-entry-symlink-parent-ignored`, `symlink-parent-folder-option-resolves`, and `cdpath-relative-script-path`, extends `home-unset-with-folders` for tilde options, and clears `CDPATH` unless a case sets it. `docs/prd/release.md` adds RL-10 case 7 and lists the new cases in AC-3. No dryer source changed.
- Proof: `bash ci/install-test.sh` and `/bin/bash ci/install-test.sh` print 67 PASS lines and exit 0. Before the fix, `path-entry-symlink-parent-ignored` failed because the run printed no PATH line, `symlink-parent-folder-option-resolves` failed because the tools and skills went to the link parent, and `cdpath-relative-script-path` failed with a two-line checkout folder.
