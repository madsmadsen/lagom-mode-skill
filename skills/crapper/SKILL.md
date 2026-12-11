---
name: crapper
description: >
  Score each function with the CRAP metric (complexity and missing test
  coverage) and act on the result. Use inside lagom-mode at the unit gates
  and the feature gates, or when the user asks for function complexity.
---

# crapper

crapper gives each function a CRAP score. A high score means the function is complex, has weak tests, or both. The gate limit is 10. A function at 10.0 passes, and a function above 10.0 fails.

crapper works on Clojure, Java, Go, TypeScript, JavaScript, Rust, Python, and C#. It reads a `.js`, `.jsx`, `.mjs`, or `.cjs` file as TypeScript, with the JavaScript grammar. In the table, the `Languages:` line names such a file `javascript`, and it names a C# file `csharp`. A `.cs` file below a folder named `obj` is skipped. The snapshot `.metrics/crap.edn` has no language field.

## Install

The install instructions are in `tools/crapper/README.md`. Run `crapper --help` to make sure that the command is on the `PATH`.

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

Each row of the table has one function with its complexity, its coverage, and its CRAP score. Read the rows above 10. If every row is at or below 10, all functions pass. A named function inside another function has its own row, named `outer.inner`. Its decision points do not count for the outer function. A changed line in the inner function scores both the inner function and each function around it.

Exit 0 only proves that the scored functions pass. Confirm that each changed function has a row, nested functions included. A run that reports no source file comes from file selection, so check the paths. An empty table alone does not prove that the line list is wrong, because a change outside any function also gives an empty table. Check that the line list holds the changed lines. A missing function means that the line list is wrong.

crapper reads the coverage report `lcov.info` only below `coverage/` and below `target/coverage/` of the project root. It reads each such report in those two trees at any depth. It reads no report at another path. A report at another path gives every function 0% coverage, and crapper prints no warning. A gate that reads the crapper output cannot tell this case from code without tests. Fix the output path of the coverage command. With `--coverage-report`, crapper reads the named file instead.

A custom coverage command does not always create the output directory, so create it before the run. In a normal run with no `--coverage-command`, crapper runs the default command of each language and creates the directory itself. The default Rust run writes its report to `target/coverage/rust/lcov.info`, and crapper reads it. A Rust package below the root writes to `target/coverage/rust/<slug>/lcov.info`, and crapper reads that too.

## C# coverage

A C# file gets its coverage from `dotnet test <solution> --collect "XPlat Code Coverage"` with the coverlet collector. crapper runs it once for each nearest folder up to the root that holds one `.sln` or `.slnx` file. It merges the report of each test project into `target/coverage/csharp/lcov.info`, which it reads as an `lcov.info`. A folder with no solution file, or with two or more, gets no default C# coverage, so pass `--coverage-command` for it.

When a test project lacks the collector, crapper adds it for one short window. It copies the project file, the lock file, and the central package files, runs `dotnet add <project> package coverlet.collector` and `dotnet restore <solution>` with the edit in place, puts the files back byte for byte, and runs `dotnet test <solution> --no-restore`. An add that fails, for example in locked mode with NU1004, prints `coverlet.collector could not be added to <project> (dotnet add package exit <code>). C# coverage will score 0%.`, restores the files, and skips the folder. A failed restore restores the files too and skips the folder. The window spans a network restore, so it holds its copies in `<root>/target/.crapper-csharp-restore/`, with `pid.txt` and a `before/` and an `after/` copy of each file that the add changes.

If the warning "Another crapper run (process <pid>) is changing the C# project files" repeats and no other crapper run is active, first run `ps -p <pid>` with the process ID from the warning. Restore the files by hand only when that command prints no process. When it prints a process that is not crapper, the process ID now belongs to another program: wait until that process ends, and the next crapper run restores the files. To restore by hand, restore only the names that the install itself writes: `root/<path>`, where `<path>` has no `..` part and its last part is `*.csproj`, `packages.lock.json`, or `Directory.Packages.props`, and `above/<path>`, where `<path>` has no `..` part and is the absolute path of the nearest `Directory.Packages.props` above `<root>` that exists, without the leading `/`. A name of `before/absent.txt` counts only when it starts with `root/`. Ignore every other name, and read only a saved copy that is a plain file: skip a copy that is a symbolic link, or that lies below a symbolic link, because the copy would hold the bytes of another file. A file needs no work when it still equals its copy from before the run, or when it is absent and `before/absent.txt` lists it. The killed run wrote a file below `<root>` when the folder has no `after/`, or when the file still equals its `after/` copy (a name in `after/absent.txt` counts only when the file is absent). It wrote a file above `<root>` only when `after/` holds its copy and the file still equals it. Copy each file in `<root>/target/.crapper-csharp-restore/before/root/` back to the same path below `<root>` only when the killed run wrote it. Copy each file in `<root>/target/.crapper-csharp-restore/before/above/` back to the absolute path that the rest of the name gives only when the killed run wrote it. Delete each file that `before/absent.txt` lists with `<root>` in place of the `root/` prefix only when the killed run wrote it. Leave each file that the killed run did not write as it is, because a file that differs from its `after/` copy is not its work. Skip a destination whose last part is a symbolic link, or whose folder below `<root>` is one, because the write would leave `<root>`, and leave that file as it is too. When you leave no file as it is, delete `<root>/target/.crapper-csharp-restore/`. When you leave a file as it is, rename the folder to `<root>/target/.crapper-csharp-restore-kept-<seconds>`, with the whole number of seconds that keeps the name free, because the bytes of each left file from before the killed run are only there, and name each left file with that folder. The kept folder stays until you remove it. If the folder has no `before/`, no file changed, so delete only the folder. If the warning "A mutator run (process <pid>) is changing the C# project files" repeats, follow the C# section of the mutator skill for `<root>/target/.mutator-csharp-restore/`.

Only the next crapper run restores a folder that a killed crapper run left.

## Run the coverage once, or name the reports

Use `--coverage-only` or `--coverage-report` only when the user or the project instructions name them. Do not use them to make a gate pass. A gate command is not edited (see the `lagom-mode` skill).

With `--coverage-command <command>`, `--coverage-only` runs the command once in the project root. The command stdout goes to stderr. It then prints on stdout one absolute path per line for each coverage report file that exists and is not empty. It prints each real file once, and the first path wins. The order is Go profile, JaCoCo, LCOV, Cloverage HTML. It prints nothing else, writes no snapshot, and runs no score. The file selection is the same as a normal run, so `--changed` and a path have an effect. If no source file is selected, the command does not run, stdout is empty, and stderr has the note `No source files. The coverage command did not run.` The exit is 0. A stale report in a discovery place is printed too, because a normal run reads it. The command has no time limit, so a hung command hangs the tool. Set a time limit outside crapper. `--lines` and `--threshold` have no effect. This option conflicts with `--no-coverage`, `--use-existing-coverage`, and `--coverage-report`.

Pass a printed path to a later run with `--coverage-report <path>`. Repeat the option for each file. A relative path is relative to `--root`. The file name sets the type: `lcov.info`, `coverage.out` for Go, and `jacoco.xml`. Any other name and any `.html` path exits 1 with `Report type is not supported: <path>`. crapper reads only the named files, in the given order, each real file once, and runs no coverage tool and no coverage command. It then scores, writes the table and the snapshot, and applies `--threshold` as a normal run does. A missing or empty named file gives no coverage and no error. This option conflicts with `--coverage-command`, `--use-existing-coverage`, `--no-coverage`, and `--coverage-only`. A conflict exits 1 and prints the help. With no report path, do not use it. A run with no report path starts the default coverage tools.

An `SF:` path in an LCOV report needs no work from you. crapper matches the `SF:` text to the source path by exact spelling first, then by best suffix. The place of the report file does not matter, so a copy in another directory with the same name gives the same result. Two equally good keys give no coverage for the file.

A failed explicit `--coverage-command` exits 4, as the table below says. The reason is `exited with code N`, `killed by signal N`, or `could not start: <system error>`. The line reads `killed by signal N` only when the `sh` process itself dies, for example `kill -9 $$`. If only a child of the command dies from a signal, `sh` exits with 128 plus the signal. The line then reads `exited with code 137`. `--use-existing-coverage` does not run the command, so a failing command gives no failure there. The coverage tools that crapper runs by itself still only warn, and every function gets 0% coverage.

Make sure that `crapper --help` lists `--coverage-only` and `--coverage-report`. An older build lacks them, so install the release (see `docs/handoffs/coverage-release.md`).

## Exit codes

| Code | Meaning | What you do |
| --- | --- | --- |
| 0 | The worst score is 10 or lower. | Confirm that each changed function has a row. Then the crapper gate passes. |
| Any code other than 0, 2, and 4 | Bad arguments, or a failure to read. | Read stderr. Fix the command or the file. Do not change the threshold. |
| 2 | The worst score is higher than 10. | Read stderr for a coverage warning first. A warning comes from a default coverage tool. A failed explicit `--coverage-command` exits 4 instead. If a default coverage tool failed, fix the coverage run, not the code. Otherwise act on each row above 10, as below. Run the gate again. |
| 4 | The explicit `--coverage-command` failed. | Read the line `Coverage command failed: <reason>` on stderr. Fix the coverage command. crapper wrote no table and no snapshot, so a table from an earlier run is stale. Do not read it. |

Code 1 covers a bad argument, an unreadable file, a bad coverage report, and a metrics write error. A Git error returns its own code. A failed explicit coverage command is code 4.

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
