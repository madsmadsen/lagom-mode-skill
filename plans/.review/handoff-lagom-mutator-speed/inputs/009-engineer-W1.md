# Inputs of engineer, work item W1

## PLAN

/Users/mm/src/lagom-mode-skill/plans/handoff-lagom-mutator-speed.md

## PLAN_BASENAME

handoff-lagom-mutator-speed

## LEDGER

/Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed.json

## CONVENTION_FILES

- /Users/mm/src/lagom-mode-skill/AGENTS.md

## WORK_ITEM

W1: Mutator speed: MU-38 (no root baseline with one worker), MU-39 (--fast-test-command), then MU-40 (kept per-worker cargo target folder, only after its probe passes). One commit per MU change, with its PRD text, fixes.toml entry (approved = false), test and code

## REQUIREMENTS

- R1: Each change needs a new MU requirement and an AC in `docs/prd/mutator.md`, an entry in `tools/mutator/parity/fixes.toml` with `approved = false`, and a test that fails on the behavior of the original.
- R2: Do not approve an entry, and do not change the pin in `tools/mutator/parity/test_status.py`.
- R3: Do not change the text of an approved `fixes.toml` entry.
- R4: The new entry names the sentence that it replaces.
- R5: Write the PRD text, the `fixes.toml` entry, the test and the code of one change in one commit, as commit `4023e5a` (MU-36) did.
- R6: Name the MU id in each test and in each commit message.
- R7: Add each action and its reason to `tools/mutator/LOG.md`.
- R8: The new ids are MU-38 to MU-40 and AC-37 on.
- R9: The port computes the number of workers of MU-17 before the baseline.
- R10: When more than one worker runs, nothing changes: the root baseline of MU-14 runs, and the worker baselines of MU-27 run with the timeout of MU-15 and the second run of MU-21.
- R11: When one worker runs, the port does not run the test command in the project root.
- R12: The baseline of MU-27 in that worker runs with no timeout and with the memory limit of MU-25. It gets no second run of MU-21.
- R13: In the case of rule 3, the timeout of MU-15 is the time of the worker baseline multiplied by `--timeout-factor`, with a minimum of 2 seconds.
- R14: Change these texts in `docs/prd/mutator.md`: MU-14, MU-15, MU-25 (the sentence "The baseline run in the project root has no memory limit"), MU-27, MU-37 rule 8, AC-3, non-goal 2 (line 36), and the last row of the risk table in section 9.
- R15: `tools/mutator/src/cli.rs` line 77: the help text "The baseline run has no limit." is no longer true for one worker.
- R16: Add the new fix id to both `fix` lists and to their comments.
- R17: `tools/mutator/README.md`: add a numbered entry for the fix next to the entry of line 112
- R18: With one worker, a failing suite prints `Baseline failed for <file> in worker 0:` and no longer `Baseline failed for <file>:`.
- R19: The `Baselines` cache of `engine.rs` stays, because rule 2 still uses it.
- R20: Rename them to MU-38. The new test counts the runs of the test command with one worker and fails on a root run.
- R21: A new option `--fast-test-command <command>`.
- R22: With one worker (MU-38 rule 3), the worker runs the full command first. When it passes, the worker runs the fast command. Both runs have no timeout and no second run of MU-21, and both have the memory limit of MU-25.
- R23: With more than one worker (MU-38 rule 2), the root baseline runs the full command only. Each worker then runs the full command, and when the full command passed in every worker, each worker runs the fast command. These worker runs use the timeout of MU-15 and get the second run of MU-21.
- R24: A failed baseline of either command gives exit 2. The message of MU-27 holds the command that failed. The run that checks whether the command passes alone uses the command that failed.
- R25: Each mutant run of either command uses the timeout of MU-15, which comes from the full baseline only (the root baseline, or MU-38 rule 4). MU-21 applies to each mutant run.
- R26: For each mutant the port runs the fast command first. An exit code that is not 0 of the fast command counts as killed. A timeout of the fast command after the second run of MU-21, and a memory kill of the fast command, count as killed, as MU-15 and MU-25 say. When the fast command passes, the port runs the full command, and its result decides.
- R27: The snapshot keys and the exit codes 0, 2 and 3 do not change.
- R28: An empty value, or a value that starts with `-`, gives exit 1 and `--fast-test-command requires a value` (`take`, `cli.rs` lines 345 to 349).
- R29: The option has no effect with `--scan` and with `--coverage-only`.
- R30: `--fast-test-command` without `--test-command` uses the default test command of the language as the full command.
- R31: PRD texts to change: MU-2 (its list of exceptions, line 44), AC-10 (line 200), non-goal 1 (line 35), MU-36 rule 5, AC-34 case 7, and the help text in `cli.rs`.
- R32: the test `mu_ac_1_coverage_toml_covers_every_flag_and_table_row` fails until `PORT_ONLY_FLAGS` (line 210) holds `("--fast-test-command", "<fix id>")`.
- R33: `tools/mutator/parity/coverage.toml` lines 27 and 36, and `tools/mutator/README.md`, as for MU-38.
- R34: Do not start MU-40 before this probe passes.
- R35: For a Rust file, each worker runs the test command with `CARGO_TARGET_DIR=<root>/target/mutation-target/worker-<i>`, where `<i>` is the number of the worker. The folder stays after the call.
- R36: When `CARGO_TARGET_DIR` is already set in the environment of mutator, the port leaves it alone.
- R37: A call takes a lock file for each kept folder for the whole call. When the lock is held, the port does not set the variable for that worker, and the worker builds inside its run folder, as today.
- R38: The port deletes a kept folder when `Cargo.lock` of the root changed since the folder was made.
- R39: The worker path keeps its run number.
- R40: An AC proves that a later call never runs a binary that holds a mutant of an earlier call.

## CRITERIA

- X1, cwd `.`, expected exit 0:

```sh
cd tools/mutator && cargo build --release
```

- X2, cwd `.`, expected exit 0:

```sh
cd tools/mutator && cargo test
```

- X3, cwd `.`, expected exit 0:

```sh
cd tools/mutator && cargo clippy --all-targets
```

- X4, cwd `.`, expected exit 0:

```sh
cd tools/mutator && cargo fmt --check
```

## FINAL_CHECK

none

## EVIDENCE_ROWS

```json
[
  {
    "id": "R9",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, on a temporary fixture project with a shell test command",
    "scenario_description": "Worker count before baseline: case 'max-workers-1' runs the test command zero times in the project root before the worker baseline; case 'max-workers-2' still runs the root baseline first.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu38_sole_worker_baseline.rs:25-58",
    "cases": [
      {
        "case": "mu_38_ac_37_one_worker_runs_no_baseline_in_the_project_root",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:25-58"
      },
      {
        "case": "mu_38_ac_37_two_workers_keep_the_root_baseline_and_its_timeout",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:273-334"
      }
    ]
  },
  {
    "id": "R10",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "More than one worker: case 'root-baseline-runs' counts one root run plus one run per worker; case 'worker-timeout-from-root' a worker baseline that sleeps beyond factor x root time times out after the MU-21 second run and gives exit 2 with the --max-workers 1 hint.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu38_sole_worker_baseline.rs:273-334",
    "cases": [
      {
        "case": "mu_38_ac_37_two_workers_keep_the_root_baseline_and_its_timeout",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:273-334"
      }
    ]
  },
  {
    "id": "R11",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "One worker: case 'no-root-run' a test command that appends its cwd to a log file shows no entry for the project root, only the worker run folder; the test fails on the original behavior (root run).",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu38_sole_worker_baseline.rs:25-58",
    "cases": [
      {
        "case": "mu_38_ac_37_one_worker_runs_no_baseline_in_the_project_root",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:25-58"
      }
    ]
  },
  {
    "id": "R12",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "One worker baseline: case 'no-timeout' a slow baseline completes and is not killed; case 'memory-limit' a baseline over --max-memory-mb is killed with the MU-25 message; case 'no-second-run' a failing baseline runs once only.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu38_sole_worker_baseline.rs:63-102",
    "cases": [
      {
        "case": "mu_38_ac_37_the_sole_worker_baseline_has_no_timeout_and_no_second_run",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:63-102"
      },
      {
        "case": "mu_38_ac_37_the_sole_worker_baseline_has_the_memory_limit_of_mu_25",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:146-188"
      },
      {
        "case": "mu_38_ac_37_a_failing_sole_worker_baseline_names_worker_zero",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:107-141"
      }
    ]
  },
  {
    "id": "R13",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "One worker mutant timeout: case 'factor-of-worker-baseline' a mutant that sleeps longer than factor x worker baseline time counts as timed out; case 'minimum-2s' a near-instant baseline gives a 2 second floor.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu38_sole_worker_baseline.rs:194-228",
    "cases": [
      {
        "case": "mu_38_ac_37_the_mutant_timeout_is_the_worker_baseline_times_the_factor",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:194-228"
      },
      {
        "case": "mu_38_ac_37_the_mutant_timeout_has_the_two_second_minimum",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:233-267"
      }
    ]
  },
  {
    "id": "R18",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "One worker failing suite: case 'worker-0-message' stderr starts with 'Baseline failed for <file> in worker 0:' and exit is 2; existing engine.rs tests renamed to MU-38 still assert starts_with/contains/ends_with.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu38_sole_worker_baseline.rs:107-141",
    "cases": [
      {
        "case": "mu_38_ac_37_a_failing_sole_worker_baseline_names_worker_zero",
        "anchor": "tools/mutator/tests/mu38_sole_worker_baseline.rs:107-141"
      },
      {
        "case": "mu_38_failed_baseline_is_flagged_for_exit_two",
        "anchor": "tools/mutator/src/engine.rs:669-678"
      }
    ]
  },
  {
    "id": "R21",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host",
    "scenario_description": "CLI accepts --fast-test-command: case 'help-lists-flag' --help lists the option; case 'accepted' a run with the option parses and runs.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:25-34",
    "cases": [
      {
        "case": "mu_39_ac_38_help_lists_the_fast_test_command",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:25-34"
      },
      {
        "case": "mu_39_ac_38_one_worker_runs_the_full_baseline_then_the_fast_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:39-69"
      }
    ]
  },
  {
    "id": "R22",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "One worker with fast command: case 'order' log shows full then fast baseline in worker 0, no root run; case 'full-fails' fast baseline does not run; case 'no-timeout-no-second-run' slow fast baseline completes, failing one runs once.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:39-69",
    "cases": [
      {
        "case": "mu_39_ac_38_one_worker_runs_the_full_baseline_then_the_fast_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:39-69"
      },
      {
        "case": "mu_39_ac_38_a_failed_full_baseline_runs_no_fast_command",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:74-115"
      },
      {
        "case": "mu_39_ac_38_a_slow_fast_baseline_has_no_timeout_and_no_second_run",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:493-529"
      }
    ]
  },
  {
    "id": "R23",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "Two workers with fast command: case 'root-full-only' root runs only the full command; case 'fast-after-all-full' each worker runs fast only after the full command passed in every worker; case 'timeout-and-second-run' a hanging fast baseline in a worker times out after the MU-21 second run.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:158-210",
    "cases": [
      {
        "case": "mu_39_ac_38_two_workers_run_the_fast_baseline_after_every_full_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:158-210"
      },
      {
        "case": "mu_39_ac_38_a_hanging_fast_baseline_times_out_after_the_second_run",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:443-489"
      }
    ]
  },
  {
    "id": "R24",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "Fast baseline failure: case 'fast-fails' exit 2 and the MU-27 message names the fast command; case 'alone-check' the passes-alone check reruns the failed (fast) command.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:120-152",
    "cases": [
      {
        "case": "mu_39_ac_38_a_failed_fast_baseline_names_the_fast_command_and_runs_once",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:120-152"
      },
      {
        "case": "mu_39_ac_38_two_workers_run_the_fast_baseline_after_every_full_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:158-210"
      }
    ]
  },
  {
    "id": "R25",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "Mutant timeout source: case 'fast-not-timed-from-fast-baseline' a fast mutant run longer than 10x a short fast baseline but under 10x the full baseline is not killed; case 'second-run' a timing-out mutant run gets the MU-21 second run.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:397-438",
    "cases": [
      {
        "case": "mu_39_ac_38_the_mutant_timeout_comes_from_the_full_baseline_only",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:397-438"
      },
      {
        "case": "mu_39_ac_38_a_timeout_of_the_fast_command_is_a_kill_after_the_second_run",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:310-347"
      }
    ]
  },
  {
    "id": "R26",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "Per-mutant order: case 'fast-kills' a non-zero fast exit counts killed and the full command does not run; case 'fast-timeout' and 'fast-memory' count killed; case 'fast-passes-full-decides' full command result decides survived or killed.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:215-255",
    "cases": [
      {
        "case": "mu_39_ac_38_a_failed_fast_mutant_run_kills_before_the_full_command",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:215-255"
      },
      {
        "case": "mu_39_ac_38_a_timeout_of_the_fast_command_is_a_kill_after_the_second_run",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:310-347"
      },
      {
        "case": "mu_39_ac_38_a_memory_kill_of_the_fast_command_is_a_kill",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:352-391"
      },
      {
        "case": "mu_39_ac_38_the_full_command_decides_a_mutant_that_passes_the_fast_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:259-305"
      }
    ]
  },
  {
    "id": "R27",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "Stability: case 'snapshot-keys' the .metrics/mutate snapshot with and without the option has the same keys; case 'exit-codes' all killed gives 0, failed baseline gives 2, survivors give 3.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:622-655",
    "cases": [
      {
        "case": "mu_39_ac_38_the_snapshot_keys_and_exit_codes_do_not_change",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:622-655"
      },
      {
        "case": "mu_39_ac_38_a_failed_full_baseline_runs_no_fast_command",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:74-115"
      },
      {
        "case": "mu_39_ac_38_the_full_command_decides_a_mutant_that_passes_the_fast_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:259-305"
      }
    ]
  },
  {
    "id": "R28",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host",
    "scenario_description": "CLI value check: case 'empty' and case 'dash-value' exit 1 with '--fast-test-command requires a value'.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:660-676",
    "cases": [
      {
        "case": "mu_39_ac_38_an_empty_or_dash_value_exits_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:660-676"
      }
    ]
  },
  {
    "id": "R29",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "No effect: case 'scan' and case 'coverage-only' give the same output and exit with and without the option and never run the fast command.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:533-569",
    "cases": [
      {
        "case": "mu_39_ac_38_scan_and_coverage_only_ignore_the_fast_command",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:533-569"
      }
    ]
  },
  {
    "id": "R30",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary fixture project",
    "scenario_description": "Default full command: case 'no-test-command' the language default test command runs as the full command alongside the fast command.",
    "criterion": "X2",
    "scenario": "tools/mutator/tests/mu39_fast_test_command.rs:574-617",
    "cases": [
      {
        "case": "mu_39_ac_38_without_test_command_the_default_command_is_the_full_one",
        "anchor": "tools/mutator/tests/mu39_fast_test_command.rs:574-617"
      }
    ]
  },
  {
    "id": "R34",
    "runtime": true,
    "environment": "scratch clone of revoly-review-repository under /tmp with cargo, released mutator binary",
    "scenario_description": "MU-40 probe: call 1 on an rr-domain file, call 2 on an rr-store file with a shared CARGO_TARGET_DIR; probe passes when /tmp/mt-probe-2.log has 'Compiling rr-domain' with a worker-0 path. No ledger criterion runs this.",
    "criterion": null
  },
  {
    "id": "R35",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary Rust fixture project with cargo",
    "scenario_description": "Kept target folder: case 'env-set' the worker test command sees CARGO_TARGET_DIR=<root>/target/mutation-target/worker-0; case 'kept' the folder exists after the call; case 'non-rust' a Python file gets no variable.",
    "criterion": "X2"
  },
  {
    "id": "R36",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary Rust fixture project",
    "scenario_description": "Preset variable: case 'preset' with CARGO_TARGET_DIR set in mutator's environment the worker sees the preset value unchanged.",
    "criterion": "X2"
  },
  {
    "id": "R37",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary Rust fixture project",
    "scenario_description": "Lock: case 'lock-held' with the worker folder lock held by another process the worker gets no CARGO_TARGET_DIR and builds in its run folder; case 'lock-free' the variable is set.",
    "criterion": "X2"
  },
  {
    "id": "R38",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary Rust fixture project",
    "scenario_description": "Cargo.lock change: case 'lock-changed' a kept folder made before a Cargo.lock change is deleted before the call; case 'lock-same' it stays.",
    "criterion": "X2"
  },
  {
    "id": "R39",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary Python fixture project",
    "scenario_description": "Worker path: case 'run-parent' the worker path keeps target/mutation-workers/run-<pid>-<n> and a Python worker still gets PYTHONPATH.",
    "criterion": "X2"
  },
  {
    "id": "R40",
    "runtime": true,
    "environment": "mutator binary run by the crate's integration tests on the host, temporary two-crate Rust fixture workspace with cargo",
    "scenario_description": "No stale mutant: case 'two-calls' call 1 mutates crate a, call 2 mutates crate b that depends on a; call 2's test run never executes a binary built from a mutant of call 1 (its result matches a clean build).",
    "criterion": "X2"
  }
]
```

## PLAN_BRANCH

impl/handoff-lagom-mutator-speed

## WORKTREE

/Users/mm/src/lagom-mode-skill/.git/lagom/handoff-lagom-mutator-speed-W1-r2

## LOOP_BRANCH

lagom-mode/handoff-lagom-mutator-speed-W1-r2

## ROUND

2

## ITEM_COMMITS

- 180a31cb26da96da70758422003847e5b8cbe1d8
- d13ab17b387e5bffa2382b446f8f251d6a9f7f8c
- d3c37a6914059b36ff215c850affc173e4aee83d
- 6c8190ff0b1b5f49c03fe163a4a798063deef871
- 1b834cf4f47527b005c5a05cd7950656deca4977
- b08e6c26cc7649156e96de5c96c2fbd5c249089e

## ROUND_HEAD

b08e6c26cc7649156e96de5c96c2fbd5c249089e

## ITEM_GATE

Script: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/inputs/008-item-gate-W1.sh

Run `bash /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/inputs/008-item-gate-W1.sh` at the root of your worktree, with each change committed. Give the run no time limit: call the `bash` tool with `timeout: 0`, or run the script as a background job and wait for its end. A full run can take more than an hour. The item gate ran only when the script printed its last line `item gate of W1: done, logs <dir>`. Without that line, the item gate did not run, and you must not return `merged`, except in a round with no commit (the next paragraph).

A round with no commit: when your round makes no commit, and there is no `LAST_ROUND` or its failed checks do not include `lagom`, do not run the script. Return `merged` with the line `no commit in this round: the item gate did not run` in the lagom log. The code head did not change, and step-check reuses the passing lagom result of that head, or runs the gate itself. When the failed checks of `LAST_ROUND` include `lagom`, a failed result is never reused, so run the script as in each other round.

The script writes its PID to the file `pid` in the logs directory `<dir>` of its first line. To stop a run before its end, run `kill $(cat <dir>/pid)`, with no signal option. The script then stops its current tool run, removes the file `pid`, prints `item gate of W1: stopped, logs <dir>` and exits with status 143. A stopped run is not a run of the item gate. Do not change a file of the worktree while the script runs. `mutator` writes each mutant into the file and then restores the file from its backup, so a change during the run can be lost. When a run fails a rule that the script does not stop for (rules 2, 3 and 4), stop the script with `kill $(cat <dir>/pid)`, then change the file. Do not stop the script or its tools with `pkill`, `killall`, `kill -9` or a `kill` of the output of `pgrep`. Another `/implement` run on this machine can have processes with the same names. The gate blocks these commands. The script runs crapper, dryer, mutator and the linter as `review.ts lagom --lint --item W1` runs them in flow step 7 of /implement: on the files that the commits of the work item change and that exist at HEAD, also the files of earlier rounds and of a work item that it replaces, with the same arguments, in the same order. When two or more runs of one tool have the same coverage command, or one run of crapper has a coverage command that a run of mutator also has and each file of mutator with that command has one of the extensions .rs, and the `--help` of the tool lists `--coverage-only` and `--coverage-report`, the script runs the tool one time with `--coverage-only` and that command before the first of these runs. Its line in `runs.tsv` has the tool `crapper-coverage` or `mutator-coverage`. The script copies each report that it lists below `<dir>/coverage-share/`, and each of these runs gets one `--coverage-report <copy>` pair for each copy of a report that the coverage command wrote in that run, in place of `--coverage-command`. A group whose producer wrote no report closes, and its runs use `--coverage-command`. A run `-base` does the same in its base worktree, with the tool `crapper-base-coverage` or `mutator-base-coverage`. The file `coverage-groups.tsv` lists each group of the head runs: the tool, the group number, the command, and the reason when the group closed. A group that closes after a run read its copies gets a second line with the same tool and group number and the reason. The command is written as it is, so a command with a tab or a newline takes more fields or more lines, as in `commands.tsv`. The eighth field of a line of `commands.tsv` is the group number of a run that reads copies. A run of mutator reads the copies of crapper, and no run `mutator-coverage` runs for its command, when each copy is an `lcov.info` and each file of mutator with that command has one of the extensions .rs. The eighth field of its line in `commands.tsv` is then the group number of crapper. When such a run exits 1, its line in `runs.tsv` has the tool `crapper-consumer`, `mutator-consumer`, `crapper-base-consumer` or `mutator-base-consumer`, a log whose name ends in `-consumer.log` and a snapshot whose name ends in `-consumer.metrics`. The next line runs the same file with `--coverage-command` under the same number `<n>`. Rules 3 and 4 read only the snapshot without `-consumer` in its name. The file `commits` of the logs directory lists the commits of the work item: each commit of ITEM_COMMITS, and each commit of HEAD after ROUND_HEAD on the first-parent chain that is not a merge commit and is not on the parent branch `refs/heads/master`. It removes `.metrics/` before each run, keeps the output and the `.metrics/` of each run in a new directory, and prints that directory and one line for each run: the tool, the file (`-` for dryer and the linter), the exit code and the log. The file `runs.tsv` of that directory has the same lines. The file `changed-lines.tsv` of that directory has one line for each file of dryer: the file, a tab, and its changed lines joined with commas (empty when it has none). After the run `<n>` of crapper, the file `<n>-crapper.sf` has each line `SF:` of each `lcov.info` below `coverage/` or `target/coverage/` that the run wrote, or, for a run that reads copies, of each copy of an `lcov.info` that was fresh when the script copied it, as `<report path>:SF:<path>`. It judges nothing. It exits 2 with no run when the working directory is not the root of a worktree below /Users/mm/src/lagom-mode-skill/.git/lagom/, or when a change is not committed. If you give `command_fix`, set only the variable of each key that you give before `bash /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/inputs/008-item-gate-W1.sh`: `ITEM_GATE_COVERAGE_COMMAND='<coverage command>'` for `coverage_command`, and `ITEM_GATE_TEST_COMMAND='<test command>'` for `test_command`. A variable that is set to an empty value means no command, so do not set the variable of a key that you do not give.

While you work, you can check a file with `bash /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/inputs/008-item-gate-W1.sh <file>`, the one-file mode. Use it for a file that failed a rule, or whose legacy function you changed. Commit each change first, as for a full run: else the script prints `item gate: commit each change first` and exits with status 2. Run one run of the script at a time, in either mode. The one-file mode runs only the runs of that file: crapper, mutator, and dryer on that file alone when dryer gets it, each with its run `-base` and the base cache, and no linter. dryer on one file cannot see a pair with another file: such a pair shows only in the full run. The one-file mode stops as the full run stops, with the line `item gate of W1, one file <file>: failed at run <n> (<tool> <file>: exit <code>), logs <dir>`. After a crapper run, it judges rule 3 and prints `item gate: rule 3 of <file>: <result>`. When rule 3 fails, it prints `item gate of W1, one file <file>: failed rule 3: <reason>, logs <dir>` and exits with status 1. Else its last line is `item gate of W1, one file <file>: no stop, logs <dir>`. Apply rules 2 and 4 to its runs yourself. A run with a file is not a run of the item gate: it writes no `manifest` and no done line, its first line does not go into the lagom log, and it uses no try of the feature gates. Run the script without a file one time, at the end of your work, when no one-file run of your last changes fails. The script stops at the first run that no rule can pass: a crapper run that exits with a code other than 0 and 2, a crapper run that exits 2 when its run `-base` did not run, cannot be measured or exited with a code other than 0 and 2, a mutator run that exits with a code other than 0 and 3, a mutator run that exits 3, and a dryer run that does not exit 0. A crapper exit 2 or a mutator exit 3 of a file that rule 8 or rule 10 names does not stop the script. At a stop, the script prints `item gate of W1: failed at run <n> (<tool> <file>: exit <code>), logs <dir>`, removes the file `pid` and exits with status 1. That run failed, and the item gate did not run. Fix the failure, check the file with the one-file mode, and run the script again. At its end, the script makes sure that HEAD is the head of its first line and that no tracked file changed. Else it prints `item gate of W1: the worktree changed during the run, no manifest`, writes no file `manifest`, and still prints its last line. step-check then runs each run of that gate again. Before its last line, it writes the file `manifest` with the sha256 of each file of the logs directory. When you return `merged` with the first line of the script in the lagom log, step-check reuses each crapper and mutator run of that directory that passed on its own, at the same head and with the same commands and changed lines. A run that also read a report from before the run prints `item gate: run <n> also read reports from before the run: <paths>`, and step-check runs it again. Remove such reports below `coverage/` and `target/coverage/` of your worktree before the full run. A run `-base` whose result is in the base cache of the work item does not run: the script copies its log, its `.metrics` and its `.sf` from the cache and prints `item gate: base run of <tool> <file> from the cache`. A base key whose coverage is in the cache runs no producer and prints `item gate: base coverage of <tool> at <12 hex> from the cache`. step-finish removes the cache.

The gate of step 7 applies these rules. Apply them to each run of the script:

1. The changed lines of a file are the lines of HEAD that `git blame --ignore-revs-file '' --porcelain HEAD -- <file>` gives to a commit of the file `commits`, and that are in a `+` hunk of `git diff -U0 <file base> HEAD -- <file>`. Each blame header line `<commit> <line in the commit> <line at HEAD>` gives one line of HEAD. The file base is the first parent of the first commit of the file `commits` that changes the file. A file whose first such commit has no parent has no file base, and keeps each line of `git blame`. A line that another work item, the parent branch or a merge commit changed last is not a changed line. A line that a commit of the work item changed back to its text at the file base is not a changed line. A file whose commits only delete lines has no changed line. For the files of dryer, `changed-lines.tsv` gives these lines.
2. dryer gets each changed file with one of these extensions, test files included: .clj, .cljc, .cljs, .bb, .java, .go, .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs, .rs, .py, .cljd. It passes when it exits 0, its `.metrics/dry.edn` exists and has the key `:candidates`, and no pair of `:candidates` counts. A pair counts when the `:start-line` to `:end-line` of one of its sides holds a changed line of the `:file` of that side, or when a side has no `:file`, `:start-line` or `:end-line`. Read the changed lines of each side in `changed-lines.tsv`. A file that is not in that list has no changed line.
3. crapper gets one run for each changed file with one of these extensions that is not a test file and has a changed line: .clj, .cljc, .cljs, .bb, .java, .go, .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs, .rs, .py. It passes when it exits 0. For a file with one of the extensions .rs, .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs, .py, when `.metrics/crap.edn` of the run has an entry, the file `<n>-crapper.sf` of the run must have a line whose `SF:` path is the path of the file, relative to the root of the worktree or absolute in the worktree. Else the run fails with `no_coverage`, also after exit 0 or 2. Each run uses the commands of its line in `commands.tsv`: the rule of `<plans>/.review/config.json` for the file, else the commands of the work item. When a run exits 2, the run `<n>-crapper-base` scores the same file at its base. The run passes when `<n>-crapper.metrics/crap.edn` has at least one entry with `:crap` above 10, and each such entry has a `:complexity` and exactly one entry of `<n>-crapper-base.metrics/crap.edn` with the same `:namespace` and `:name`, a `:crap` at or above it and a `:complexity` at or above it, and the base run exited 0 or 2 and its file `<n>-crapper-base.sf` has the `SF:` line of the file. The old code is then not worse than at its base. A head entry without `:crap` gives no allowance. A base run that does not meet this, or a line `cannot be measured`, gives no allowance: the run keeps its failure. Do not fix the base.
4. mutator gets one run for each changed file with one of these extensions that is not a test file and has a changed line: .clj, .cljc, .cljs, .bb, .java, .go, .ts, .tsx, .mts, .cts, .js, .jsx, .mjs, .cjs, .rs, .py, .cljd. It passes when it exits 0, and no checked form has `:uncovered` above 0. A checked form is a form of a snapshot below `.metrics/mutate/` whose `:file` is the file and whose `:line` to `:end-line` holds a changed line. A line of its output that starts with `No coverage data for` fails the run, except when a snapshot below `.metrics/mutate/` has a form of the file and each checked form has `:sites` equal to 0 (a form without `:sites` counts the line). An exit 3 (survivors) passes only when rule 10 waives each survivor: then the rules of an exit 0 apply. When a checked form has `:uncovered` above 0, the run `<n>-mutator-base` gives the forms at the base. The run passes when each such form has exactly one form in `<n>-mutator-base.metrics` with the same snapshot path below `mutate/`, the same `:file` and the same `:id`, and an `:uncovered` at or above it, and the base run exited 0 or 3 and its log has no line `No coverage data for` that counts. A base run with another exit, or a line `cannot be measured`, gives no allowance: the run keeps its failure. Do not fix the base. An exit 2 is a setup failure. Its log has the message of mutator from the line that starts with `Baseline failed for`. If that line has `in worker`, the command passes in the checkout and fails in a worker: fix the setup, not the code. You can fix the output directories, the imports of the configuration of the test runner, and the test command of the work item (`command_fix`). For the rule or `max_workers`, return a question, because the user owns `<plans>/.review/config.json`. If the message has `memory limit of`, the test run of a worker used more memory than `mutator` allows. Do not change the code for it. If no rule matches the file (the rule field of its line in `commands.tsv` is empty) and a narrower test command covers the file, give it in `command_fix`. Else, and in a fix work item with `LAGOM_FAILURES`, return a question, so that the user adds `max_memory_mb` or a narrower test command in a rule. If the line has no `in worker`, run the test command alone in your worktree. If it fails, fix the test, the code, or the command (`command_fix`). If it passes, it is a setup failure. Copy the message into the lagom log.
5. The linter gate is not configured.
6. A tool that gets no file does not run, and it passes.
7. A test file has a directory named __tests__, spec, specs, test, testdata, tests in its path, or a name that matches the regular expression `(_test\.(go|clj|cljc|cljs|bb|py)|\.(test|spec)\.(ts|tsx|mts|cts|js|jsx|mjs|cjs)|_tests\.rs)$|^test_[^/]*\.py$|^conftest\.py$`, or the name `tests.rs` and a directory named `src` in its path.
8. These runs pass by an exception of the user when they fail rule 3 by a score or by missing coverage, or rule 4 by missing coverage, uncovered sites or survivors: none. Each other failure of these runs stays a failure.
9. A run `-base` is not a run of the gate. Only rules 3 and 4 read it. A run `-coverage`, `-base-coverage`, `-consumer` or `-base-consumer` is not a run of the gate either, and no rule reads it.
10. The user waived these mutants as equivalent: none. A survivor of a run is waived when a waiver has its file, its form `:id`, a `form_hash` equal to the `:hash` of that form in the snapshot of the survivor (exactly one form there with that `:id` and `:file`), and its old and new text (the sixth and seventh values of the key). The offsets in the key do not count. When one form has more survivors with the same old and new text than waivers with them, none of them is waived. A changed form ends the waiver.

11. A run of crapper or mutator that exits 4 and has a line with `Coverage command failed:` in its log has a failed coverage command. The run fails, and the reason is that line. It is not a setup failure, and it has no survivors. The script makes no run `-base` for it, and no exception of rule 8 and no allowance of rules 3 and 4 passes it. Fix the coverage command of the run (`command_fix`), or the code that it builds, and run the script again. Copy the line into the lagom log. An exit 4 without that line fails rules 3 and 4 like each other exit that is not 0.

## TEST_COMMAND

```sh
cd tools/mutator && cargo test
```

## COVERAGE_COMMAND

```sh
mkdir -p coverage && cd tools/mutator && cargo llvm-cov --lcov --output-path ../../coverage/lcov.info
```

## LINT

none

## MUTATE_RULES

none

## KEPT_WORKTREE

no

## LAST_ROUND

Failed checks of the last qa result:

```json
[
  {
    "check": "precheck",
    "detail": "R35: runtime row has no scenario; R35: runtime row has no cases; R36: runtime row has no scenario; R36: runtime row has no cases; R37: runtime row has no scenario; R37: runtime row has no cases; R38: runtime row has no scenario; R38: runtime row has no cases; R39: runtime row has no scenario; R39: runtime row has no cases; R40: runtime row has no scenario; R40: runtime row has no cases",
    "logs": []
  }
]
```

The newest check files:

- lagom: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/006-lagom-W1.json
  - logs: /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/b08e6c26cc76/lagom-dryer-1796624674271-1.log
- run: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/007-run-W1.json
  - logs: /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/b08e6c26cc76/X1-orchestrator-1796624674399-1.log, /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/b08e6c26cc76/X2-orchestrator-1796624683301-1.log, /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/b08e6c26cc76/X3-orchestrator-1796624762142-1.log, /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/b08e6c26cc76/X4-orchestrator-1796624764746-1.log
- precheck: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/008-precheck-W1.json

Open findings (latest: the newest text, newest first; first: the text of the round that raised the finding):

```json
[]
```

## ANSWERS

```json
[
  {
    "at": "2026-12-07T06:11:01.802Z",
    "question_id": "W1-Q1",
    "question": "The MU-40 probe fails, so R34 forbids MU-40. How should W1 continue?",
    "by": "user",
    "choices": [
      {
        "label": "Leave MU-40 out",
        "description": "The user changes the plan to drop MU-40: R34-R40 leave W1, and W1 finishes with MU-38 and MU-39, which are committed and pass the item gate.",
        "action": {
          "instruct": true
        }
      }
    ],
    "other": null
  }
]
```

## EXCEPTIONS

none
