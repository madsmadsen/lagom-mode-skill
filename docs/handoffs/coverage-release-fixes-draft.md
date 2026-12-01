# Draft `fixes.toml` entries for crapper (requirement CR-36)

Status: approved by Mads Madsen on 2026-12-01 and added to `tools/crapper/parity/fixes.toml`. The fixture of the five entries is `coverage-options`, a copy of `python`, because the runner exempts a difference by fixture name. An entry without `approved_by` makes the test `ac_24_fixes_entries_approved` and the parity runner fail. Mads Madsen must approve each entry first. After the approval, one commit adds each entry with `approved_by = "Mads Madsen"`, its fixture, its `fix-<id>` run in `parity/coverage.toml`, its recording under `parity/recorded/`, and its test in `tests/fixes.rs`.

Each entry has a new requirement (CR-36 in `docs/prd/crapper.md`) and a test that fails on the recorded output of the original. The original exits with 0 for each case below, or with 2 when `--threshold` is exceeded and the empty coverage gives a score above the limit.

Mads Madsen also decides these points when he approves:

1. An empty set of reports for a later change (`--coverage-report`) is not part of this draft.
2. The reserved code is 4. The Git exit codes do not change.

## Entry 1: a failed command ends the run

```toml
[[fix]]
id = "coverage-command-exit-code"
description = "Difference from the original, not from an upstream issue (CR-36). When the explicit --coverage-command ends with an exit code that is not 0, the original prints a warning and goes on with an empty coverage bundle."
behavior = "The port prints the line `Coverage command failed: exited with code N` on stderr as the first line after the command ends. It reads no report, prints no table, writes no snapshot, and exits with code 4. The check of --threshold does not run. The original prints `Coverage command exited N. Reports already on disk will not be read.`, scores every function with 0% coverage, writes the snapshot, and exits with 0, or with 2 when --threshold is exceeded."
fixture = "python"
```

Run `fix-coverage-command-exit-code`: `--coverage-command "exit 3"` on the fixture `python`. Test property: the exit code is 4, stdout is empty, and no `.metrics/crap.edn` exists. The recorded output of the original has exit code 0.

## Entry 2: a command that the shell loses to a signal

```toml
[[fix]]
id = "coverage-command-killed-by-signal"
description = "Difference from the original, not from an upstream issue (CR-36). When the sh process of the explicit --coverage-command ends by a signal, the original gives a negative exit code and goes on."
behavior = "The port prints the line `Coverage command failed: killed by signal N` on stderr, writes no table and no snapshot, and exits with code 4. The original prints `Coverage command exited -N.` and goes on with an empty coverage bundle. A child of the command that dies from a signal is a different case: sh then ends with the exit code 128 plus N, and the line reads `exited with code 137` for SIGKILL."
fixture = "python"
```

Run `fix-coverage-command-killed-by-signal`: `--coverage-command "kill -9 $$"`. Test property: the exit code is 4 and stderr has the line `Coverage command failed: killed by signal 9`. The recorded output of the original has exit code 0.

## Entry 3: a command that cannot start

```toml
[[fix]]
id = "coverage-command-start-failure"
description = "Difference from the original, not from an upstream issue (CR-36). When the shell of the explicit --coverage-command cannot start, the original gives exit code 127 and goes on."
behavior = "The port prints the line `Coverage command failed: could not start: <system error>` on stderr, writes no table and no snapshot, and exits with code 4. The original prints a start warning and `Coverage command exited 127.`, and goes on with an empty coverage bundle."
fixture = "python"
```

Run `fix-coverage-command-start-failure`: `PATH` set to a directory with no `sh`, and `--coverage-command true`. The parity fixture format must set `PATH` for the run (`run_env` in `tests/recorded.rs`). Test property: the exit code is 4. The recorded output of the original has exit code 0.

## Entry 4: the option `--coverage-only`

```toml
[[fix]]
id = "coverage-only"
description = "Difference from the original, not from an upstream issue (CR-37). The original has no option that runs the coverage command and stops."
behavior = "The port accepts --coverage-only with --coverage-command. It runs the command once, sends its stdout to stderr, prints the absolute path of each non-empty report that a normal run reads (Go, JaCoCo, LCOV, Cloverage HTML, each real file once), writes no snapshot, and exits with 0. With no source file it does not run the command and writes a note on stderr. A failed command gives exit code 4. The original rejects the option as unknown and exits with 1."
fixture = "python"
```

Run `fix-coverage-only`: `--coverage-only --coverage-command true` on the fixture `python`. Test property: the exit code is 0 and stdout is empty. The recorded output of the original has exit code 1 and the help text on stderr.

## Entry 5: the option `--coverage-report`

```toml
[[fix]]
id = "coverage-report"
description = "Difference from the original, not from an upstream issue (CR-38). The original has no option that names the coverage reports to read."
behavior = "The port accepts --coverage-report <path>, repeated. The file name sets the type (lcov.info, coverage.out, jacoco.xml). Any other name, and any .html path, gives exit code 1 and the message `Report type is not supported: <path>`. The port reads only the named files, in the given order, and runs no coverage tool and no coverage command. It cannot be combined with --coverage-command, --use-existing-coverage, --no-coverage, or --coverage-only. The original rejects the option as unknown and exits with 1."
fixture = "python"
```

Run `fix-coverage-report`: `--coverage-report lcov.info` on the fixture `python` with an LCOV file at that path. Test property: the exit code is 0 and the table is printed. The recorded output of the original has exit code 1 and the help text on stderr.

Decision for Mads Madsen: a caller with no report path must not use the option. A run with zero `--coverage-report` options is a normal run. A normal run with no report writes a snapshot, and a skipped tool writes none.
