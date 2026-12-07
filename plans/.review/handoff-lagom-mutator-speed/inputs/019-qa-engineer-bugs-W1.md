# Inputs of qa-engineer, pass bugs, work item W1

## PASS

bugs

## PLAN

/Users/mm/src/lagom-mode-skill/plans/handoff-lagom-mutator-speed.md

## LEDGER

/Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed.json

## CONVENTION_FILES

- /Users/mm/src/lagom-mode-skill/AGENTS.md

## IGNORE_PATHSPECS

none

## WORK_ITEM

W1: Mutator speed: MU-38 (no root baseline with one worker), then MU-39 (--fast-test-command). One commit per MU change with its PRD text, AC, fixes.toml entry (approved = false), README entry, coverage.toml fix ids, test and code; LOG.md entries. Code of both may already exist on the branch (commits 180a31c..b08e6c2); verify against the plan and close gaps

## REQUIREMENTS

- R1: Each change needs a new MU requirement and an AC in `docs/prd/mutator.md`, an entry in `tools/mutator/parity/fixes.toml` with `approved = false`, and a test that fails on the behavior of the original.
- R2: Do not approve an entry, and do not change the pin in `tools/mutator/parity/test_status.py`.
- R3: Do not change the text of an approved `fixes.toml` entry.
- R4: The new entry names the sentence that it replaces.
- R5: Write the PRD text, the `fixes.toml` entry, the test and the code of one change in one commit, as commit `4023e5a` (MU-36) did.
- R6: Name the MU id in each test and in each commit message.
- R7: Add each action and its reason to `tools/mutator/LOG.md`.
- R8: The new ids are MU-38 and MU-39, and AC-37 on.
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

## DONE_REQUIREMENTS

none

## COMMITS

none

## CODE_HEAD

094571f5513b9c68e60b167c3ca89fde6baa6b55

## ITEM_DIFF

/Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/inputs/017-item-diff-W1.patch (the diff of the 0 commit(s) of COMMITS, one `git diff` for each run of consecutive commits)

## CHECK_FILES

- lagom: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/017-lagom-W1.json
- run: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/018-run-W1.json
  - logs: /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/094571f5513b/X1-orchestrator-1796667167877-1.log, /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/094571f5513b/X2-orchestrator-1796667168028-1.log, /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/094571f5513b/X3-orchestrator-1796667234135-1.log, /var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/094571f5513b/X4-orchestrator-1796667234314-1.log
- precheck: /Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/019-precheck-W1.json

## OPEN_FINDINGS

none

## DECIDED_FINDINGS

none

## SCOPE_OUTPUT

/Users/mm/src/lagom-mode-skill/plans/.review/handoff-lagom-mutator-speed/outputs/020-qa-scope-W1.json

```json
{
  "pass": "scope",
  "head": "094571f5513b9c68e60b167c3ca89fde6baa6b55",
  "findings": [
    {
      "requirement": {
        "id": "R5",
        "quote": "Write the PRD text, the `fixes.toml` entry, the test and the code of one change in one commit, as commit `4023e5a` (MU-36) did."
      },
      "intent": "Each change, MU-38 and then MU-39, has its PRD text, fix entry, test and code in its own commit.",
      "behavior": "The MU-38 commit already holds parts that belong to MU-39. Its code comments name MU-39 rules before MU-39 exists in the PRD. It also changes the worker check to take a list of commands, which only the fast command needs. Each change still has its full PRD text, fix entry, test and behavior in its own commit.",
      "impact": "Only the history is less clean. A reader of the MU-38 commit sees links to a requirement that is not defined yet. Behavior is not affected.",
      "evidence_kind": "read",
      "anchor": "tools/mutator/src/workers.rs:676",
      "evidence": "git show 180a31c adds `/// The command that failed, as the message shows it (MU-39 rule 1).` and `/// The commands and limits of one file's mutants (MU-27, MU-39).` and changes `check_workers(..., commands: &[&Command], ...)`. At 180a31c, docs/prd/mutator.md has no MU-39.",
      "proposed_grade": "P3",
      "proposed_reason": "Each change does have its own complete commit. The leak is only forward-reference comments and a small generalization, so this is a style issue with no effect on behavior."
    }
  ],
  "closures": [],
  "checked": [
    "R1",
    "R2",
    "R3",
    "R4",
    "R5",
    "R6",
    "R7",
    "R8",
    "R9",
    "R10",
    "R11",
    "R12",
    "R13",
    "R14",
    "R15",
    "R16",
    "R17",
    "R18",
    "R19",
    "R20",
    "R21",
    "R22",
    "R23",
    "R24",
    "R25",
    "R26",
    "R27",
    "R28",
    "R29",
    "R30",
    "R31",
    "R32",
    "R33"
  ]
}
```

## EXCEPTIONS

```json
[
  {
    "id": "EX1",
    "kind": "precheck",
    "requirements": [
      "R9",
      "R10",
      "R11",
      "R12",
      "R13",
      "R18",
      "R21",
      "R22",
      "R23",
      "R24",
      "R25",
      "R26",
      "R27",
      "R28",
      "R29",
      "R30"
    ],
    "item": "W1",
    "reason": "Record a precheck exception for R9 to R13, R18 and R21 to R30. X2 still runs at the code head, and each case name must appear in its log; only the changed-line anchor check is skipped. The verified code stays as it is.",
    "authorized_by": "user",
    "log_id": "03a94d25-42fb-4ed5-8aed-56426faf0f2f",
    "question_id": "W1-precheck-anchors",
    "at": "2026-12-07T17:58:33.396Z"
  }
]
```
