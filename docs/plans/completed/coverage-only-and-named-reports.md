# Plan: reserved coverage exit code, coverage-only mode, named reports

Source: `/tmp/lagom-mode-coverage-requirements.md`, written at commit `08b3f95c7a37941493d7aa8617aaf079c04a207e`. The request asks for three changes in one release: T1 (one reserved exit code), T2 (`--coverage-only`), and T3 (`--coverage-report`). T1 to T3 apply to `crapper` and `mutator`. `dryer` gets no new feature. Its binary ships in the release, and six dryer commits since the installed build change its behavior (`d342bbf`, `56d6d16`, `f7fc275`, `cd6cc63`, `5a90c76`, `47ad6a8`). Two more dryer commits, `63b0b9c` and `2c74402`, look like docs and fixtures [INFERENCE from the subjects]. Step 1.3 checks them. The changelog must cover all of them.

## What changes for callers

1. T1 changes behavior and breaks callers. crapper exits 0 today after a failed `--coverage-command` (or 2 with `--threshold`). It will exit with the reserved code. mutator exits today with the code of the command, or 128 plus the signal. It will exit with the reserved code.
2. T2 and T3 add flags. They also change the `--help` text, and every usage error prints that text. crapper pins the help of the original in `tools/crapper/parity/recorded/help-long/stdout.txt` and `help-short/stdout.txt`. Those files are a record of the original and must not change. Step 2.7 and step 4.11 add the new help lines to the port-only line filter instead (`LINES_HELP` in `tools/crapper/parity/run.py` near line 319 and in `tools/crapper/tests/recorded.rs` near line 171). The filter is one exact byte block today, so it becomes several blocks: two option lines and the "Exit codes" block. `tools/crapper/parity/test_normalize.py` (near line 54) also reads it and must change too.
3. The tool commits since `9130296` change behavior for the caller by themselves. `git rev-list --count 9130296..HEAD -- tools` gives 63 at `08b3f95`. A `git log` call can cap its output at 50 lines, so step 1 uses `git rev-list`. Some of the commits change function names, form ids, or Rust naming. A mutant waiver that matches on `:id` and `:hash` can stop matching, and the tools give no warning. The waiver matching itself lives in the caller.

## Rules that bind this plan

1. Follow `AGENTS.md` and the `lagom-mode` skill for each step. Write the failing test first.
2. Each change from the original needs a PRD requirement, a `fixes.toml` entry, and a test that fails on the original behavior. A new flag that the original lacks follows the same rule.
3. Only Mads Madsen approves a `fixes.toml` entry. The key is `approved_by = "Mads Madsen"` in crapper and dryer, and `approved = true` in mutator. Do not add either key yourself.
4. A crapper entry without `approved_by` makes `ac_24_fixes_entries_approved` (`tools/crapper/tests/meta.rs`) and the parity runner fail. Thus no commit may add a crapper `[[fix]]` entry before the approval. Step 12 gives the order: draft the crapper entries in the handoff, get the approval, and land each entry together with its key, its fixture, its `fix-<id>` recording, and its test in one commit. mutator differs. Its tests need an entry for each new flag in `PORT_ONLY_FLAGS` and for each fix id that `parity/coverage.toml` names (`tests/parity_map.rs` near lines 219-225 and `parity/test_status.py` near lines 160-167). `tests/fixes_toml.rs` asks for the keys and does not ask for an approval. So land each mutator entry without `approved` in the commit of its own step (2, 4, and 7), and AGENTS.md rule 3 holds. Mads Madsen then sets `approved = true` in step 12.4.
5. Write PRD text in plain English: short sentences, active voice, no contractions, no semicolons, no em-dashes.
6. Name the requirement ID in each test and in each commit message.
7. Run at most one cargo command at a time for each crate. Run `mutator` with `--max-workers 2`, on a copy under `/tmp`.

## Decisions that Mads Madsen must make first

A PRD cannot hold an open assumption. Step 0 asks Mads Madsen and records each answer in the PRDs. The plan assumes the default below. If an answer differs, change only the step in the last column.

| Question | Default in this plan | Step |
|---|---|---|
| 1. Reserved code, and moving the Git passthrough codes | Code 4. Git codes stay as they are. Code 4 is free in both tools. | 2 |
| 2. Typed form `lcov:<path>` | No. The file name rule only. | 8 |
| 3. `--coverage-only` with `--use-existing-coverage` | No. It is a conflict (exit 1). | 5 |
| 4. Second `run_custom` in `tools/mutator/src/cover_run.rs` | Dead in production. Delete it and the `command` parameter of `cover_run::run_coverage`. | 3 |
| 5. Malformed Go or JaCoCo report | Each tool stays as it is. The parity test pins this. | 10 |
| 6. Empty `--coverage-command ''` | Keep the usage error (next paragraph). | 6 |
| 7. Position of the failure line | The failure line is the first line that the tool prints after the command ends. The `+` echo and the live output of the command come before it. The 20-line tail of mutator comes after it. | 2 |
| 8. `--use-existing-coverage` or `--scan` with `--coverage-command` in a normal run | Keep today's behavior. The command does not run. A test pins this, and the PRD and the skills say it. | 2 |
| 9. No source files | The tool exits 0 before the command runs. T2 prints nothing on stdout and a note on stderr. | 4 |
| 10. Time limit for the coverage command | None. The caller owns the time limit. Document that a hung command hangs T2. | 4 |
| 11. An empty report set for T3 | No flag form. A caller with no report path does not call T3. It records the empty set and skips the tool. A normal run with no reports writes a snapshot and a skipped tool writes none, so tell Mads Madsen this when he decides. | 7 |
| 12. T3 for Clojure in mutator | Refused with exit 1 and a message, because a normal run reads Cloverage HTML for Clojure. The caller falls back. The rule is stricter than needed, because a normal run falls back to LCOV when no HTML matches (`tools/mutator/src/coverage.rs` near lines 60-63). It is safe. Mads Madsen can relax it. | 7 |

Question 6 rests on a wrong premise in the request. Both tools reject an empty value for `--coverage-command`. The function `take` in `tools/crapper/src/cli.rs` (near line 203) and in `tools/mutator/src/cli.rs` (near line 324) returns a usage error, and the tool exits 1 with `--coverage-command requires a value`. A value that starts with `-` fails the same way. The default is to keep this usage error and to pin it in the parity test. If Mads Madsen wants an empty command to run, that is a new difference from the original and needs its own requirement and `fixes.toml` entry.

The request contradicts itself in T2 item 9. It makes `--use-existing-coverage` a conflict, and then says it is no conflict if question 3 is accepted. The plan follows the default of question 3 (conflict).

## Steps

### 0. Settle the decisions

1. Ask Mads Madsen the twelve questions above.
2. Write each answer into `docs/prd/crapper.md` (section 11) and `docs/prd/mutator.md` as a decided requirement. Delete the question.

### 1. Find the base of the installed build and list the commits

1. Check the claim that the installed build is at `9130296`. The commit is dated 2026-11-28 00:26:41, and the installed binaries are dated 00:29. Ask the caller for the binary hash. If the caller has none, record the base as an inference. If the base changes, change the hash in the criteria of this plan too.
2. Run `git rev-list --count 9130296..HEAD -- tools` and `git rev-list --no-commit-header --format='%h %ci %s' 9130296..HEAD -- tools > /tmp/tool-commits.txt`. Do not use `git log` for the list, because it can leave out merges and cap its output. At `08b3f95` the count is 63. Check that the file has the same number of lines as the count.
3. Read the diff of each commit. Do not rely on the subject line. Many commits are logs, pins, or approvals. Mark each commit that changes function names, form ids, waiver matching, or dryer output.
   - Name or id changes already known: `cddf4fa` (the form id holds a storage name, and only a clash changes an id), `2b7b3e1` (`Widget.fmt.helper` becomes `Widget.Display.fmt.helper`), `627cb0c`, `036149f`, `ce941bc`, `9f5f263`.
   - Nested functions become their own forms. mutator: `c88e264`, `4343ebd`, `94c338d`, and the rest of that series. crapper: `7f977c0`, `5982659`, `08b0ce5`, `43fc6c5`, `6cd89f5`, `4beb7cd`.
   - Also mutator `2ed651a`. Check also `a4bd9b6`, `5048a50`, `65bd32d`, `2ecd09b`, `f2e2f32`, `6df2538`, `b88461b`, `c47239e`, `be8e877`, `be0e6ec`.
   - dryer: the six commits in the intro. `5a90c76` makes each nested function its own form. `47ad6a8` stops pairing a form with its holder. Check also `63b0b9c` and `2c74402`.
   - Two commits of the 63 are merges: `26aeed1` (`lagom-mode/nested-mutator`) and `d8b17e0` (`lagom-mode/nested-dryer`). They carry no change of their own. The changelog still needs one line for each, with the prefix `merge`.
4. Write the changelog to `docs/handoffs/coverage-release.md` last, after the final tool commit of the release. No commit under `tools/` may follow it. The release commits are tool commits too, so the changelog lists them. One line for each commit in the form `- <7-character hash> <crate or merge>: <subject> [names|ids|waivers|dryer|none]`. Add a warning that an existing waiver can stop matching.

### 2. T1: the reserved code (crapper and mutator)

1. Check that code 4 is free. A narrow search found no literal exit 4 in either `cli.rs` or `main.rs`. Read `threshold_status` and `GitError` in `tools/crapper/src/cli.rs`, and `finish` and the Git passthrough in `tools/mutator/src/cli.rs` again before you write it into the PRD. The runner codes 124 and 127 do not apply to the coverage command, which runs with no time limit.
2. Update the PRDs: `docs/prd/crapper.md` CR-3 and CR-13, `docs/prd/mutator.md` MU-3 and MU-20. Add AC rows next to crapper AC-5 and mutator AC-1. State the code, the line `Coverage command failed: <reason>`, and the three reasons (`exited with code N`, `killed by signal N`, `could not start: <system error>`). State the rule of decision 8: a normal run with `--use-existing-coverage` (both tools) or `--scan` (mutator) does not run the command, so a failing command gives no failure.
3. Write failing tests first.
   - crapper: a command that exits 0 with no output, then one that exits 1. The original exits 0 for the second. Also a case with `--threshold`, where the original can exit 2 on the empty bundle.
   - mutator: a command that exits 2, then one that exits 3. The original returns 2 and 3.
   - Both: a command that sends `SIGKILL` to its own `sh` (`kill -9 $$`). If only a child of the command dies, `sh` exits 137 and the line reads `exited with code 137`. Document this for callers in the skills.
   - Both: a test that pins decision 8. With `--use-existing-coverage` and a failing `--coverage-command`, the command does not run and the exit is the normal code. mutator also has a test with `--scan`.
4. Start failure. Both tools hard-code `sh` (`tools/crapper/src/runners/mod.rs` near line 101 and `tools/mutator/src/runner.rs` near line 190). A missing program gives `exited with code 127`. A `SHELL` change does nothing. A bad `--root` selects no files and exits 0 first. Use this fixture: run the tool with `PATH` set to a directory that has no `sh`. An unset `PATH` falls back to a system default and finds `sh`. The run must name a source file, because `--changed` calls `git`, which fails first. The crapper parity runner can set `PATH` for one run (`run.py` near lines 357-365 and `run_env` in `tests/recorded.rs`). Check that the tool then prints `could not start:`. [INFERENCE] The review did not run it. If it does not work, test the function that builds the reason text and say so in the PRD.
5. crapper change. Add a new helper for the explicit coverage command and change `run_custom` and `coverage_bundle` in `tools/crapper/src` to use it. Do not change `run_shell` and `exit_code` for the Clojure, Java, and Go runners (`runners/mod.rs` near 281-370), because the request does not ask for it. The helper prints the `+` echo as today, lets the command run, and then prints the failure line (decision 7). crapper writes no table and no snapshot on a failure. In a normal run that fails, the command still passes its stdout through, as today. State this in the PRD.
6. mutator change. The runner turns a signal into 128 plus the signal, and a start failure into 127 with the error text in `output` (`tools/mutator/src/runner.rs` near 158-166 and 324-328). It cannot tell the three reasons apart. Carry the signal number and the start error in `CommandResult` (near `runner.rs:36-43`). Then change `run_coverage_command` and `execute` in `tools/mutator/src/cli.rs`. Do not change the baseline and mutant runs, which still use the 128-plus-signal code. mutator prints the `+` echo only with `--verbose`, and captures the output. The failure line comes after the echo and before the 20-line tail of the captured output (decision 7). mutator leaves the snapshots as they are. State in the PRD that a normal run drops the command output on success.
7. Rewrite these tests. Do not delete them.
   - crapper: `cr_13_custom_exit_warning_is_only_for_a_nonzero_exit` and `cr_13_signal_death_is_the_negated_signal_number` in `tools/crapper/src/runners/mod.rs`.
   - crapper: `cr_13_cr_3_failed_coverage_command_status_3_reads_no_reports` and the matching status 1 test in `tools/crapper/tests/cli.rs` (near lines 516 and 530). They assert exit 0 today.
   - mutator: `mu_3_coverage_failure_report_names_code_and_tail`. Add `mu_3_coverage_failure_without_output_has_no_tail`. mutator can keep the last 20 lines of output after the failure line.
   - Do not edit the recorded help files of the original. Add the new help lines to `LINES_HELP` in `parity/run.py`, in `tests/recorded.rs`, and in `parity/test_normalize.py`, as the port-only blocks (see "What changes for callers", item 2).
8. Add the code to the "Exit codes" block of the mutator `--help`. Add the same block to the crapper usage text, in the same layout (`  4  coverage command failed`), so that a line starts with spaces and `4`. The help runs in `tools/mutator/parity/coverage.toml` must also name a T1 fix id, because the code 4 line changes the help.
9. Entries for `fixes.toml`, one fixture each, for exit 3, signal death, and start failure.
   - crapper: do not add them to the file yet (rule 4). Write the drafts to `docs/handoffs/coverage-release-fixes-draft.md`, with every key that step 12.3 lists.
   - mutator: add them now, without `approved` (rule 4). An approval never excuses a mismatch of the exit code (`tools/mutator/parity/README.md` near lines 80-83). Thus each mutator T1 entry names a test file as its `fixture` and not a parity run.

### 3. Second `run_custom` in mutator

`run_custom` in `tools/mutator/src/cover_run.rs` is dead in production. `cli.rs` near line 621 always passes `None` to `cover_run::run_coverage`. Only a test near line 2150 calls it. `run_coverage` still takes a `command` parameter and calls `run_custom` near lines 139-141.

1. Use `lsp` references to confirm that nothing else calls it.
2. Delete `run_custom`, its test, and the `command` parameter of `run_coverage`, and update the caller. Log the reason in `tools/mutator/LOG.md`.

### 4. T2: `--coverage-only`

1. Update the PRDs with one new requirement for each crate. Cover items 1 to 10 of the request and decisions 7 to 10. Add AC rows.
2. Write failing tests first for each rule below, in each crate.
3. Add the flag to the argument parser of each tool.
   - It needs `--coverage-command`. Without it, exit 1 with a usage message.
   - It conflicts with `--no-coverage`, `--use-existing-coverage`, `--coverage-report`, and (mutator) `--scan`. Exit 1 with a usage message.
   - `--lines`, `--threshold` (crapper), `--test-command` and `--max-workers` (mutator) have no effect.
   - `--changed` selects the source files, so it does have an effect in the two cases of this mode: it can leave no source files (step 4.8), and in mutator it can change the languages of the selected files (step 4.6). The request says it has no effect. State the real rule in the PRD.
4. Run the command once from the project root with a new helper that has the stdout of the command go to stderr. The normal runner cannot be used as it is: crapper's `run_shell` inherits stdout, and mutator captures the output. Name the helper in the PRD. The failure rules of T1 apply to it. Both tools write the same stdout in this mode: only report paths.
5. On a non-zero result, exit with the T1 code and write the T1 line.
6. On success, print one absolute path per line on stdout, and write nothing else. Print only files that exist and are not empty. Print each real file once, with the first path winning. Use the same order as the normal run.
   - crapper: Go, JaCoCo, LCOV, then Cloverage form HTML (the order of `load_bundle`).
   - mutator: the union over the languages of the selected files, in the same fixed order, with HTML last.
7. Write no snapshot. mutator runs no baseline, no worker, and no `restore`.
8. With no source files, both tools exit 0 before the command runs (decision 9). Print nothing on stdout. Write one note on stderr, for example `No source files. The coverage command did not run.` A caller can then tell this case from an empty report set. A failing command gives no failure in this case.
9. The coverage command has no time limit (decision 10). Document that a hung command hangs the tool.
10. Share the path-listing code between the two readers (`merge_texts` in crapper, `unique_texts` in mutator) only inside a crate. A crate must not depend on another crate.
11. Add the flag to the "Options" block of `--help`, with one line of text. Add the new help line to `LINES_HELP` (see step 2.7). Add `--coverage-only` and `--coverage-report` to `PORT_ONLY_FLAGS` in `tools/mutator/tests/parity_map.rs` (near line 210), and name the fix ids in the help runs of `tools/mutator/parity/coverage.toml` (near lines 28 and 37).
12. crapper: draft the `fixes.toml` entry in the draft file of step 2.9. mutator: add the entry now, without `approved` (rule 4).

### 5. Conflicts for `--coverage-only`

Cover them with the tests of step 4: `--no-coverage`, `--use-existing-coverage`, and `--scan` each exit 1, print a usage message, and write no snapshot. `--lines` and `--threshold` have no effect and do not change the output.

### 6. Empty command

Pin the behavior in both tools: `--coverage-command ''` exits 1 with `--coverage-command requires a value` and a usage message, and a value that starts with `-` does the same. Do not change `take`. The test names the requirement ID. This also holds in `--coverage-only` mode.

### 7. T3: `--coverage-report <path>`

1. Update the PRDs with one new requirement for each crate. Add AC rows.
2. Write failing tests first.
3. Add the repeatable flag. The tool reads only the named files, in the given order, and does not sort them. mutator keeps the caller's order even though `files_under` sorts discovered paths.
4. Take the type from the file name: `lcov.info`, `coverage.out`, `jacoco.xml`. Any other name, and any path ending in `.html`, exits 1 with a message that says the report type is not supported. No snapshot appears.
5. Read a named file even outside `coverage/` and `target/coverage/`. The discovery rules CR-12 and MU-10 do not apply.
6. Make the flag conflict with `--coverage-command`, `--use-existing-coverage`, `--no-coverage`, `--coverage-only`, and (mutator) `--scan`. Model the check on `tools/mutator/tests/cli_exit.rs` near line 55.
7. Keep the current handling of a missing, empty, or malformed file in each tool (crapper exits 1 for Go and JaCoCo, mutator skips a bad Go profile).
8. The empty set (decision 11). The flag has no form for it. State in the PRD and the skills that a caller with zero paths must not call T3, because a run with zero `--coverage-report` flags is a normal run that starts the default coverage tools.
9. mutator language rule. A normal run reads JaCoCo for Java, the Go profile for Go, and LCOV for the other languages (`covered_lines` in `tools/mutator/src/coverage.rs` near lines 55-66). Apply the same rule to the named files, by the language of each selected source file. A named file of a type that the language does not read is ignored, as a discovered file would be. For Clojure a normal run reads Cloverage HTML first, so parity cannot hold. Refuse T3 when a selected file is Clojure, with exit 1 and a message (decision 12).
10. In mutator, change only the source of the coverage data. Keep `restore`, the baseline in the checkout, the workers, exit codes 2 and 3, and the snapshot write. Do not copy or link a named report into a worker (`SKIP_LINK` in `tools/mutator/src/workers.rs`).
11. Add the flag to the "Options" block of `--help`, with one line of text. Do not add a version flag. Update `LINES_HELP`, `PORT_ONLY_FLAGS`, and `coverage.toml` as in step 4.11.
12. crapper: draft the `fixes.toml` entry in the draft file of step 2.9. mutator: add the entry now, without `approved` (rule 4).

### 8. Typed form

Not built. If Mads Madsen answers yes to question 2, add `lcov:<path>`, `go:<path>`, and `jacoco:<path>` to step 7 with tests.

### 9. Check how `SF:` paths resolve

1. mutator resolves an `SF:` path by exact candidate first, and then by best suffix (`lookup` in `tools/mutator/src/coverage.rs`). It does not use the place of the report. Case 8 of step 10 should hold for mutator.
2. Read the same rule for crapper (`tools/crapper/src/coverage/`). The review did not read it.
3. Write the answer into the PRD, the release notes, and the skills. If a tool resolves against the report location, state what the caller must do to get the same result.

### 10. Parity test (acceptance tests 1 to 11 of the request, split into 13 cases)

Add one test file for each crate: `tools/crapper/tests/coverage_only_parity.rs` and `tools/mutator/tests/coverage_only_parity.rs`. Cases 1, 7, 8, 10, and 11 compare T2 plus T3 with a normal `--coverage-command` run. They compare the `.metrics` snapshot and the exit code. The other cases check the stated output of one tool run. Each test uses real report files for LCOV, Go, and JaCoCo, and no mock. There are 13 cases and thus at least 13 tests in each file.

1. A command that writes three reports (LCOV, Go, JaCoCo), and a second form with three LCOV files in different directories. T2 prints three paths in the order of the normal run. T3 gives the same snapshot and exit code.
2. A command that exits 1, one that exits 2, and one that exits 3. Both tools use the reserved code and print the identical failure line.
3. A command that kills its own `sh` with `SIGKILL`. Both print `killed by signal 9`.
4. A command that cannot start. Under `sh -c` a missing program gives `exited with code 127`. A run with an empty `PATH` gives `could not start:` (step 2.4).
5. `--coverage-command ''`. Both tools exit 1 with the usage error (step 6).
6. A command that exits 0 and writes no report. T2 prints nothing and exits 0.
7. A stale `lcov.info` under `target/coverage/`. T2 lists it and T3 reads it, as the normal run does.
8. A copy of the printed files in a directory outside the checkout, keeping the names, with a different directory for each file. T3 gives the same snapshot and exit code as with the originals.
9. A request that names an `.html` report. Both exit 1 and write no snapshot.
10. Two files with overlapping `SF:` records at different paths. The result is the same on every run and equals the normal run.
11. Two paths that point at one real file. T2 prints it once, with the first path. T3 gives the same snapshot as with one path.
12. The edge cases of T2: no source files (the command does not run, nothing prints on stdout, the note is on stderr, exit 0), `--lines`, `--threshold`, `--scan`, `--use-existing-coverage`, `--no-coverage`.
13. The malformed Go or JaCoCo report of question 5, in each tool, as the answer pins it. Add a mutator case for a Java and a Go source file (step 7.9), and a Clojure source file that T3 refuses.

### 11. Skills and handoff

1. Update the exit-code tables and gate rules: `skills/mutator/SKILL.md` ("other code" row and the note on exit 0), `skills/crapper/SKILL.md` (rows "1 or any other code" and code 2), `skills/lagom-mode/SKILL.md` (gate rules), and `docs/prd/skills.md` section 5 with its SK-* requirements. Quote the line `Coverage command failed:` and code 4 in both tool skills and in both tool PRDs. Add the rules of decisions 8, 9, 10, and 11, the `kill -9 $$` note of step 2.3, and the Clojure refusal of step 7.9.
2. Add the two flags to the tool skills, with the probe: `crapper --help` and `mutator --help` list `--coverage-only` and `--coverage-report`.
3. Write `docs/handoffs/coverage-release.md` with the seven items of "What to return" in the request: release id and the full 40-character commit, install instructions for `~/.omp/agent/lagom-mode` and `~/.cargo/bin`, the SHA-256 of `crapper`, `mutator`, and `dryer`, the reserved code, the failure line and the flag names, the full `--help` text of both tools, the changelog from step 1, and the approval statement. Add a section "Gates" with the result of each gate command of step 12.2.

### 12. Gates, approval, and order of the last commits

1. In each crate, run `cargo build --release`, `cargo test`, `cargo clippy --all-targets`, and `cargo fmt`, one at a time. Do this for `dryer` too, because its binary ships. The crapper `cargo test` is green only without the new `[[fix]]` entries, because of rule 4.
2. Run `crapper --threshold 10`, `dryer --threshold 0.8`, and `mutator --max-workers 2` on the changed files. The result must show no function above 10, no pair at 0.8 or more, no survivor, and no uncovered site. Write the exact commands, with the file list, in the "Gates" section of the handoff, and add each one as an exit criterion of this plan.
3. Give Mads Madsen the draft file of step 2.9 for the crapper entries, and point him at the mutator entries that are already in the file. Each entry has these keys.
   - crapper: `id`, `description`, `behavior`, `fixture` (an existing fixture directory under `parity/fixtures/`, see `meta.rs` near lines 179-192), and a test named by the id in `tests/fixes.rs` with a `fix-<id>` run (`meta.rs` near 264-275, `tests/fixes.rs` near 9-12), which needs the recorded output of the original. After the approval, add `approved_by`.
   - mutator: seven keys: `id`, `requirement`, `description`, `changed_behavior`, `fixture`, `test = FILE::FN`, and `changes_snapshot_keys_or_shape`, as in `tools/mutator/parity/fixes.toml`. After the approval, `approved = true`.
4. After Mads Madsen approves, land the crapper entries. One commit holds the entries with `approved_by`, the fixtures, the `fix-<id>` recordings under `parity/recorded/`, and the tests in `tests/fixes.rs`. Mads Madsen sets `approved = true` on the mutator entries. In mutator, also change `parity/test_status.py` to name the approved ids (`parity/README.md` near lines 86-93). Do not delete that test.
5. Run the parity runners. They need the original installed, which can need network access. The crapper runner writes `tools/crapper/parity/last-run.toml` on a full run. Commit that file, if it changed, before the changelog.
   - crapper: `python3.12 tools/crapper/parity/run.py`.
   - dryer: `python3 tools/dryer/parity/run_parity.py`. It needs no approval, because the plan adds no dryer entry.
   - mutator: from `tools/mutator`, `ORIGINAL_PYTHON=/tmp/mutator-orig/bin/python MUTATOR_BIN=target/release/mutator /tmp/mutator-orig/bin/python parity/run.py`. Build the venv as `tools/mutator/parity/README.md` says. Keep it until step 12.8.
6. Log each action and reason in `tools/crapper/LOG.md` and `tools/mutator/LOG.md`, and commit them.
7. Write the changelog (step 1.4) as the last step that adds a commit. Build release binaries from the final commit, compute the SHA-256 of each, and fill in the handoff. The handoff is outside `tools/`, so it does not change the count of criterion 35.
8. Run the exit criteria. Then remove the venv and the clone of the original, and stop each test binary and tool process that you started.

## Risks

1. A changed exit code breaks every caller that reads code 2 as "baseline failed". Step 11 updates the skills, and the handoff tells the caller.
2. The 63 commits since the base can end existing waivers. The changelog in step 1 is the only warning, so it must be complete and based on the diffs.
3. The release cannot ship before Mads Madsen approves each `fixes.toml` entry. Criteria 1, 18, 20, 36, and 37 pass only after the approval.
4. Code 4 is free today in both tools. If another tool change adds a code 4 before the release, step 2.1 must run again.
5. A start failure is hard to test with `sh -c` (step 2.4). The empty `PATH` fixture is an inference.
6. A hung coverage command hangs `--coverage-only` (decision 10).
7. T3 cannot give parity for Clojure in mutator (step 7.9).
8. The parity runners can need network access to install the original.

## Exit Criteria

Criteria 1, 18, 20, 36, and 37 pass only after the approval of Mads Madsen (rule 4). Criterion 1 needs the crapper entries with their keys in place, and criterion 36 needs those entries to exist. Criterion 20 needs the approved mutator ids. Criterion 19 (dryer) and criterion 21 need no approval. The release is not complete before all criteria pass.

1. `cargo test --manifest-path tools/crapper/Cargo.toml` exits 0.
2. `cargo test --manifest-path tools/mutator/Cargo.toml` exits 0.
3. `cargo test --manifest-path tools/dryer/Cargo.toml` exits 0.
4. `cargo clippy --manifest-path tools/crapper/Cargo.toml --all-targets -- -D warnings` exits 0.
5. `cargo clippy --manifest-path tools/mutator/Cargo.toml --all-targets -- -D warnings` exits 0.
6. `cargo clippy --manifest-path tools/dryer/Cargo.toml --all-targets -- -D warnings` exits 0.
7. `cargo fmt --manifest-path tools/crapper/Cargo.toml --check` exits 0.
8. `cargo fmt --manifest-path tools/mutator/Cargo.toml --check` exits 0.
9. `cargo fmt --manifest-path tools/dryer/Cargo.toml --check` exits 0.
10. `bash -c 'test "$(grep -c "#\[test\]" tools/crapper/tests/coverage_only_parity.rs)" -ge 13'` exits 0.
11. `bash -c 'test "$(grep -c "#\[test\]" tools/mutator/tests/coverage_only_parity.rs)" -ge 13'` exits 0.
12. `cargo test --manifest-path tools/crapper/Cargo.toml --test coverage_only_parity` exits 0.
13. `cargo test --manifest-path tools/mutator/Cargo.toml --test coverage_only_parity` exits 0.
14. `bash -c 'cargo run --quiet --release --manifest-path tools/crapper/Cargo.toml -- --help 2>&1 | grep -qF -- --coverage-only'` exits 0.
15. `bash -c 'cargo run --quiet --release --manifest-path tools/crapper/Cargo.toml -- --help 2>&1 | grep -qF -- --coverage-report'` exits 0.
16. `bash -c 'cargo run --quiet --release --manifest-path tools/mutator/Cargo.toml -- --help 2>&1 | grep -qF -- --coverage-only'` exits 0.
17. `bash -c 'cargo run --quiet --release --manifest-path tools/mutator/Cargo.toml -- --help 2>&1 | grep -qF -- --coverage-report'` exits 0.
18. `bash -c 'python3.12 tools/crapper/parity/run.py'` exits 0.
19. `bash -c 'DRYER_ORIGINAL_PYTHON=/tmp/dryer-orig-venv/bin/python python3.12 tools/dryer/parity/run_parity.py --port "$PWD/tools/dryer/target/release/dryer" --original /tmp/dryer-orig'` exits 0. The original is at the pinned commit in `/tmp/dryer-orig`, and its venv at `/tmp/dryer-orig-venv` has `tree-sitter==0.26.1` and `tree-sitter-language-pack==1.25.0`.
20. `bash -c 'cd tools/mutator && ORIGINAL_PYTHON=/tmp/mutator-orig/bin/python MUTATOR_BIN="$PWD/target/release/mutator" /tmp/mutator-orig/bin/python parity/run.py'` exits 0. The binary path is absolute, because the runs happen in copies of the fixtures.
21. `bash -c 'cd tools/mutator && python3.12 -m unittest parity.test_status'` exits 0.
22. `bash -c 'cargo run --quiet --release --manifest-path tools/mutator/Cargo.toml -- --help 2>&1 | grep -qE "^ +4 "'` exits 0.
23. `bash -c 'cargo run --quiet --release --manifest-path tools/crapper/Cargo.toml -- --help 2>&1 | grep -qE "^ +4 "'` exits 0.
24. `grep -rqF 'Coverage command failed:' tools/crapper/src` exits 0.
25. `grep -rqF 'Coverage command failed:' tools/mutator/src` exits 0.
26. `bash -c 'test "$(git diff --name-only --diff-filter=MD 08b3f95 -- tools/crapper/parity/recorded | wc -l)" -eq 0'` exits 0.
27. `grep -qF -- '--coverage-only' skills/crapper/SKILL.md` exits 0.
28. `grep -qF -- '--coverage-only' skills/mutator/SKILL.md` exits 0.
29. `grep -qF -- '--coverage-only' skills/lagom-mode/SKILL.md` exits 0.
30. `grep -qF -- '--coverage-report' docs/prd/skills.md` exits 0.
31. `grep -qF 'Coverage command failed:' skills/crapper/SKILL.md` exits 0.
32. `grep -qF 'Coverage command failed:' skills/mutator/SKILL.md` exits 0.
33. `grep -qF 'Coverage command failed:' docs/prd/crapper.md` exits 0.
34. `grep -qF 'Coverage command failed:' docs/prd/mutator.md` exits 0.
35. `bash -c 'test "$(grep -cE "^- [0-9a-f]{7} " docs/handoffs/coverage-release.md)" -eq "$(git rev-list --count 9130296..HEAD -- tools)"'` exits 0.
36. `bash -c 'test "$(grep -c "^\[\[fix\]\]" tools/crapper/parity/fixes.toml)" -ge 22'` exits 0.
37. `bash -c 'test "$(grep -c "^\[\[fix\]\]" tools/mutator/parity/fixes.toml)" -ge 21'` exits 0.
38. `cargo build --release --manifest-path tools/dryer/Cargo.toml` exits 0.
39. `grep -qwE '[0-9a-f]{40}' docs/handoffs/coverage-release.md` exits 0.
40. `bash -c 'test "$(grep -cwE "[0-9a-f]{64}" docs/handoffs/coverage-release.md)" -ge 3'` exits 0.
41. `grep -qF 'Mads Madsen approved' docs/handoffs/coverage-release.md` exits 0.
42. `grep -qF '## Gates' docs/handoffs/coverage-release.md` exits 0.
43. `test -f docs/handoffs/coverage-release-fixes-draft.md` exits 0.

Step 12.2 adds one criterion for each gate command, with the exact file list, because the file list is known only after the code is written. Each added command must follow the rules of the `plan-exit-criteria` skill, and `review.ts extract` must record it.
