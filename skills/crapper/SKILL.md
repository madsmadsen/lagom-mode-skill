---
name: crapper
description: >
  Score each function with the CRAP metric (complexity and missing test
  coverage) and act on the result. Use inside lagom-mode at the unit gates
  and the feature gates, or when the user asks for function complexity.
metadata:
  version: 1.0.0
  min-tool-version: 1.0.0
---

# crapper

crapper gives each function a CRAP score. A high score means the function is complex, has weak tests, or both. The gate limit is 10. A function at 10.0 passes, and a function above 10.0 fails.

crapper works on Clojure, Java, Go, TypeScript, JavaScript, Rust, Python, C#, and Blood (`.blood`). It reads a `.js`, `.jsx`, `.mjs`, or `.cjs` file as TypeScript, with the JavaScript grammar. In the table, the `Languages:` line names such a file `javascript`, and it names a C# file `csharp`. A `.cs` file below a folder named `obj` is skipped. The snapshot `.metrics/crap.edn` has no language field.

## Install

The install instructions are in `tools/crapper/README.md`. Run `crapper --version` to make sure that the command is on the `PATH` and that the build is current.

## Run

Run `crapper` once for each changed file that is not a test file. Give the changed lines of that file in `--lines`. `crapper` then scores only the functions that contain one of those lines. Old functions that you did not touch do not count. With `--threshold`, the exit status depends only on the scored functions. The snapshot and the table have only those functions.

```bash
crapper --threshold 10 --lines <n,n,...> <file>
```

Skip a file that has no changed line. Skip a file that no longer exists. Do not use `--changed` for the gates.

On uncommitted changes (the unit gates), get the lines from `git diff -U0 HEAD -- <file>`. For a new file that git does not track yet, use all its lines.

On the feature files (the feature gates), get the lines from `git diff -U0 <base-commit> HEAD -- <file>`.

Get the changed lines from the hunk headers of the diff. A hunk header looks like `@@ -a,b +c,d @@`. The changed lines are `c` to `c+d-1`. If `,d` is missing, `d` is 1. If `d` is 0, the hunk only deletes lines. Use line `c` for it, unless `c` is 0. A hunk with `c` of 0 and `d` of 0 gives no line. Join the lines of all hunks of the file with commas.

Do not run `crapper` on a test file. A function of the file that the coverage report does not mention gets 0% coverage, so each function with a complexity of 3 or more fails the gate. The `lagom-mode` skill lists the test paths.

A normal run starts the coverage command of the project. A failed explicit `--coverage-command` exits 4 and writes no table and no snapshot. A successful run prints a table on stdout with the worst score first. It also writes `.metrics/crap.edn`. Each run overwrites that file. crapper can install a missing coverage tool from the network (CR-14).

## Read the output

Each row of the table has one function with its complexity, its coverage, its CRAP score, and the rule behind the coverage in the last column, `Basis`. Read the rows above 10. If the table has a row and every row is at or below 10, the scored functions pass. A named function inside another function has its own row, named `outer.inner`. Its decision points do not count for the outer function. A changed line in the inner function scores both the inner function and each function around it.

The `Basis` column names the rule behind the Cov% value of the row: `line` or `branch` for an LCOV report, `statement` for Go, `instruction` for JaCoCo, `form` for Cloverage form coverage, and `none` under `--no-coverage` or for a row with no coverage record. `--coverage-basis line|branch|auto` sets the rule for an LCOV row. `auto` is the default: branch coverage applies when the span of the function holds at least one branch record and at least as many branch records as its decision points (complexity minus one), and line coverage applies otherwise. `branch` uses branch coverage when the span holds any branch record. `line` uses line coverage only.

`--explain <function>` is a diagnostic. Run it once, put a function name after it and never an option, and report its output. It prints a block on stderr for each row with that name: the file, the line span, the language, the reports that crapper read with the number of `SF:` records of each, the report keys that matched and the chosen key, the basis with the counted lines or branches, the branch records and decision points, and the lines left out for nested functions. A name that matches no row lists each function that the parser found in the selected files. `--explain` does not change stdout, the snapshot, or the exit code.

Exit code 0 only proves that the scored functions pass. Confirm that each changed function has a row, nested functions included. A run that reports no source file comes from file selection, so check the paths. It prints no table and keeps exit 0. A table with no row gives exit code 6 under `--threshold`. Check each line of the `--lines` value against the notes on stderr, as the exit code 6 rule below says. A note for a line inside a function body means that a changed function has no row.

crapper reads the coverage report `lcov.info` only below `coverage/` and below `target/coverage/` of the project root. It reads each such report in those two trees at any depth. It reads no report at another path. A report at another path gives every function 0% coverage, and crapper prints no warning. A gate that reads the crapper output cannot tell this case from code without tests. Fix the output path of the coverage command. With `--coverage-report`, crapper reads the named file instead.

A custom coverage command does not always create the output directory, so create it before the run. In a normal run with no `--coverage-command`, crapper runs the default command of each language and creates the directory itself. The default Rust run writes its report to `target/coverage/rust/lcov.info`, and crapper reads it. A Rust package below the root writes to `target/coverage/rust/<slug>/lcov.info`, and crapper reads that too.

## C# coverage

A C# file gets its coverage from `dotnet test <solution> --collect "XPlat Code Coverage"` with the coverlet collector. crapper runs it once for each nearest folder up to the root that holds one `.sln` or `.slnx` file. It merges the report of each test project into `target/coverage/csharp/lcov.info`, which it reads as an `lcov.info`. A folder with no solution file, or with two or more, gets no default C# coverage, so pass `--coverage-command` for it.

When a test project lacks the collector, crapper adds it for one short window. It copies the project file, the lock file, and the central package files, runs `dotnet add <project> package coverlet.collector` and `dotnet restore <solution>` with the edit in place, puts the files back byte for byte, and runs `dotnet test <solution> --no-restore`. An add that fails, for example in locked mode with NU1004, prints `coverlet.collector could not be added to <project> (dotnet add package exit <code>). C# coverage will score 0%.`, restores the files, and skips the folder. A failed restore restores the files too and skips the folder. The window spans a network restore, so it holds its copies in `<root>/target/.crapper-csharp-restore/`, with `pid.txt` and a `before/` and an `after/` copy of each file that the add changes.

If the warning "Another crapper run (process <pid>) is changing the C# project files" repeats and no other crapper run is active, first run `ps -p <pid>` with the process ID from the warning. Restore the files by hand only when that command prints no process. When it prints a process that is not crapper, the process ID now belongs to another program: wait until that process ends, and the next crapper run restores the files. To restore by hand, restore only the names that the install itself writes: `root/<path>`, where `<path>` has no `..` part and its last part is `*.csproj`, `packages.lock.json`, or `Directory.Packages.props`, and `above/<path>`, where `<path>` has no `..` part and is the absolute path of the nearest `Directory.Packages.props` above `<root>` that exists, without the leading `/`. A name of `before/absent.txt` counts only when it starts with `root/`. Ignore every other name, and read only a saved copy that is a plain file: skip a copy that is a symbolic link, or that lies below a symbolic link, because the copy would hold the bytes of another file. A file needs no work when it still equals its copy from before the run, or when it is absent and `before/absent.txt` lists it. The killed run wrote a file below `<root>` when the folder has no `after/`, or when the file still equals its `after/` copy (a name in `after/absent.txt` counts only when the file is absent). It wrote a file above `<root>` only when `after/` holds its copy and the file still equals it. Copy each file in `<root>/target/.crapper-csharp-restore/before/root/` back to the same path below `<root>` only when the killed run wrote it. Copy each file in `<root>/target/.crapper-csharp-restore/before/above/` back to the absolute path that the rest of the name gives only when the killed run wrote it. Delete each file that `before/absent.txt` lists with `<root>` in place of the `root/` prefix only when the killed run wrote it. Leave each file that the killed run did not write as it is, because a file that differs from its `after/` copy is not its work. Skip a destination whose last part is a symbolic link, or whose folder below `<root>` is one, because the write would leave `<root>`, and leave that file as it is too. When you leave no file as it is, delete `<root>/target/.crapper-csharp-restore/`. When you leave a file as it is, rename the folder to `<root>/target/.crapper-csharp-restore-kept-<seconds>`, with the whole number of seconds that keeps the name free, because the bytes of each left file from before the killed run are only there, and name each left file with that folder. The kept folder stays until you remove it. If the folder has no `before/`, no file changed, so delete only the folder. If the warning "A mutator run (process <pid>) is changing the C# project files" repeats, follow the C# section of the mutator skill for `<root>/target/.mutator-csharp-restore/`.

Only the next crapper run restores a folder that a killed crapper run left.

## Blood coverage

Blood coverage comes from `blood-cov`, a third party tool (https://github.com/madsmadsen/blood-cov). The tool does not install it. Before the first gate on a `.blood` file, make sure that `command -v blood-cov` prints a path. If it prints no path, ask the user to install `blood-cov`. Without it, every Blood function has 0% coverage.

crapper runs `blood-cov --lcov <report> test` in each folder that holds a `package.blood` file above a selected file. The report is `target/coverage/blood/lcov.info`, or `target/coverage/blood/<slug>/lcov.info` for a package below the root. A file with no `package.blood` above it gets no default coverage.

`blood-cov` writes one branch record for each region that can be skipped, such as the right side of `??` or of `&&`. Under `--coverage-basis auto`, a function whose only region never ran can show 0% coverage although the function ran. Write a test that reaches the region.

## Run the coverage once, or name the reports

Use `--coverage-only` or `--coverage-report` only when the user or the project instructions name them. Do not use them to make a gate pass. A gate command is not edited (see the `lagom-mode` skill).

With `--coverage-command <command>`, `--coverage-only` runs the command once in the project root. The command stdout goes to stderr. It then prints on stdout one absolute path per line for each coverage report file that exists and is not empty. It prints each real file once, and the first path wins. The order is Go profile, JaCoCo, LCOV, Cloverage HTML. It prints nothing else, writes no snapshot, and runs no score. The file selection is the same as a normal run, so `--changed` and a path have an effect. If no source file is selected, the command does not run, stdout is empty, and stderr has the note `No source files. The coverage command did not run.` The exit is 0. A stale report in a discovery place is printed too, because a normal run reads it. The command has no time limit, so a hung command hangs the tool. Set a time limit outside crapper. `--lines` and `--threshold` have no effect. This option conflicts with `--no-coverage`, `--use-existing-coverage`, and `--coverage-report`.

Pass a printed path to a later run with `--coverage-report <path>`. Repeat the option for each file. A relative path is relative to `--root`. The file name sets the type: `lcov.info`, `coverage.out` for Go, and `jacoco.xml`. Any other name and any `.html` path exits 1 with `Report type is not supported: <path>`. crapper reads only the named files, in the given order, each real file once, and runs no coverage tool and no coverage command. It then scores, writes the table and the snapshot, and applies `--threshold` as a normal run does. A missing or empty named file gives no coverage and no error. Two named reports with different records for one source file exit 5 with `Coverage reports conflict for <key>: <path>, <path>` on stderr, and write no table and no snapshot (CR-44). An incomplete named report prints `Coverage report is incomplete: <path>` on stderr and keeps its exit code (CR-45). This option conflicts with `--coverage-command`, `--use-existing-coverage`, `--no-coverage`, and `--coverage-only`. An option conflict exits 1 and prints the help. With no report path, do not use it. A run with no report path starts the default coverage tools.

An `SF:` path in an LCOV report needs no work from you. crapper matches the `SF:` text to the source path by exact spelling first, then by best suffix. The place of the report file does not matter, so a copy in another directory with the same name gives the same result. Two equally good keys give no coverage for the file.

A failed explicit `--coverage-command` exits 4, as the table below says. The reason is `exited with code N`, `killed by signal N`, or `could not start: <system error>`. The line reads `killed by signal N` only when the `sh` process itself dies, for example `kill -9 $$`. If only a child of the command dies from a signal, `sh` exits with 128 plus the signal. The line then reads `exited with code 137`. `--use-existing-coverage` does not run the command, so a failing command gives no failure there. The coverage tools that crapper runs by itself still only warn, and every function gets 0% coverage.

Run `crapper --version` to find an older build. A build that does not know `--version`, has another major number than the minimum in `metadata.min-tool-version`, or is older than that minimum is too old. Install the release before you use `--coverage-only` and `--coverage-report` (see `docs/handoffs/coverage-release.md`). `crapper --help` lists the two options.

## Exit codes

| Code | Meaning | What you do |
| --- | --- | --- |
| 0 | The table has a row and the worst score is 10 or lower. | Confirm that each changed function has a row. Then the crapper part passes under SK-33. |
| 2 | The worst score is higher than 10. | Read stderr for a coverage warning first. A warning comes from a default coverage tool. A failed explicit `--coverage-command` exits 4 instead. If a default coverage tool failed, fix the coverage run, not the code. Otherwise act on each row above 10, as below. Run the gate again. |
| 4 | The explicit `--coverage-command` failed. | Read the line `Coverage command failed: <reason>` on stderr. Fix the coverage command. crapper wrote no table and no snapshot, so a table from an earlier run is stale. Do not read it. |
| 5 | A coverage report is incomplete, or two reports conflict for one source file. | Read the message on stderr first. Follow the exit code 5 rule below. |
| 6 | `--threshold` was given and the table has no row. | Read the note on stderr first. Follow the exit code 6 rule below. |
| Any code other than 0, 2, 4, 5, and 6 | Bad arguments, or a failure to read. | Read stderr. Fix the command or the file. Do not change the threshold. |

Code 1 covers a bad argument, an unreadable file, a bad coverage report, and a metrics write error. A Git error returns its own code. A failed explicit coverage command is code 4.

### Exit code 5

Exit code 5 is always a failed gate that uses one try of the gate, as exit code 4 does. Read the message on stderr first.

For an incomplete report (`Coverage report is incomplete: <path>`), run the gate again. If exit code 5 repeats, fix the coverage command so that it writes a whole report. A report is incomplete when its last non-empty line is not `end_of_record`. crapper prints this note in every run that reads reports. Only a normal run in which every coverage command succeeds, and a `--coverage-only` run whose command succeeds, exits 5 for it. A failed explicit `--coverage-command` exits 4 and prints no such note. A run that reads reports that crapper did not make (`--use-existing-coverage`, `--coverage-report`) prints the note and keeps its exit code. With `--coverage-only`, crapper exits 5 and prints no report path.

For a conflict (`Coverage reports conflict for <key>: <path>, <path>`), find the stale report. It is the one of the two named files with the older modification time, from before the last coverage run. Delete that generated file and run the gate again. If both files are current, the coverage command writes two reports for one file, so fix the coverage command. crapper prints no table and writes no snapshot. The check runs in a normal run, `--use-existing-coverage`, and `--coverage-report`, and it skips a key that no selected source file uses. Two reports with equal records for a key do not conflict. When a run has an incomplete report and a conflict, crapper prints both messages.

If the gate keeps failing, the retry limit of SK-9 ends the loop, and its stop report holds the message of crapper. This rule adds no stop condition. Never use `--coverage-report` or `--coverage-basis` for exit code 5, and never add them to a gate command (SK-28, SK-9). Never change the code or the threshold for exit code 5.

### Exit code 6

Exit code 6 means that `--threshold` was given and the table has no row. Read the note on stderr first. crapper also prints `CRAP threshold cannot be checked: the table has no row`. A run that selects no source file prints no table and keeps exit 0. `--coverage-only` never exits 6.

If the note is `No row: no function holds a line of --lines` or `No row: no source file holds a function`, read each line of the `--lines` value of the gate command. If none of the lines is inside a function body, the crapper gate counts as passed for that file. It uses no try, and you write the file, the note, and the line numbers in your log.

A function body is the body of any function, method, closure, lambda, or arrow function, named or not, also one that crapper gives no row. Code that no such function encloses is outside every function body. Of the code that such a body encloses, these cases also count as outside:

* Rust test code (CR-25): any code in a module named `tests` or in a `#[cfg(test)]` module, and any function with `#[test]` or `#[cfg(test)]`.
* A Java constructor with each lambda in it (CR-8).
* A top-level Clojure form other than `defn` and `defn-`.
* Code in the body of a Rust macro definition or of a Rust macro call, because crapper does not read a macro body.

Such code is not a changed function that needs a row. Every other function with no row is a changed function that needs a row. If a function has no form that crapper scores and is not in this list, the gate stays failed, the retry limit of SK-9 ends the loop, and the stop report names the shape. In every other case, exit code 6 is a failed gate that uses one try.

Run `--explain <function>` once for a function that should hold the lines, and write the output in your log. The `--explain` run is not a gate run and uses no try. Then change the function to a form that crapper scores, for example a named function, method, or class in place of an anonymous one, and run the gate again. If the `--lines` value was wrong, take it again from the diff (SK-8). If the gate keeps failing, the retry limit of SK-9 ends the loop, and its stop report holds the output. Never edit the gate command or lower the threshold (SK-9).

### The notes on exit code 0 or 2

On exit code 0 or 2, read each line of the `--lines` value that no row holds. crapper prints `Line <n> is past the end of <path>` or `Line <n> is in no scored function of <path>` on stderr for each requested line that no function of that file holds. It prints at most 20 such notes for the run and then `and <k> more`, so the notes are not the list: check each line of the `--lines` value against the rows that the table holds.

`Line <n> is past the end of <path>` means that the line list is stale. Take the `--lines` value again from the diff (SK-8).

A note `Line <n> is in no scored function of <path>` for a line outside every function body is information. It does not change the result of a gate that has a row. A note for a line inside a function body means that a changed function has no row. That case, also on exit code 0, is a failed gate that uses one try, with the same remedy as exit code 6. The retry limit of SK-9 ends a loop that keeps failing.

crapper also prints `Source file changed while coverage ran: <path>` when the size or modification time of a selected source file differs after the coverage command. This note means that the coverage report may not match the file. Run the gate again after you make sure that no other process is changing the file.

## Act on a high score

For each function above the limit, do one of these:

1. Split the function into smaller functions, each with one job. This lowers the complexity.
2. Add tests that run the untested branches. This raises the coverage.
3. Do both. With full coverage, the CRAP score equals the complexity. So complexity above 10 cannot pass, even with full coverage. Split first in that case.

Add tests that check behavior. A test that only runs the code to raise the coverage is not a good test. The mutator gate finds it later.

## Case statements

A `match` or `case` has one branch for each arm, so its complexity is high. Split it in these cases:

* An arm holds more than one statement or its own logic. Move the arm body into a named function.
* The score stays above 10 after tests cover every arm. Split the arms into groups with a named function for each group.

If the statement only maps one value to another value, replace it with a lookup table. The table is data and has no branches.

Do not leave a score above 10 in place. The gate has no exception for a `match` or a `case`.
