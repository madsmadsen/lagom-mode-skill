---
name: mutator
description: >
  Run mutation tests: change the code in small ways and check that a test
  fails. Cover uncovered sites, kill survivors, delete dead code. Use inside
  lagom-mode at the unit gates and the feature gates, or when the user asks
  whether the tests really check the code.
metadata:
  version: 1.0.0
  min-tool-version: 1.0.0
---

# mutator

mutator makes one small change (a mutant) to the code, then runs the tests. If a test fails, the mutant is killed. If all tests pass, the mutant survived. A survivor means that no test checks that piece of code.

mutator works on Clojure, Java, Go, TypeScript, JavaScript, Rust, Python, C#, and Blood (`.blood`). It reads a `.js`, `.jsx`, `.mjs`, or `.cjs` file as TypeScript. For these files the default test command is `npm test`. A `.cs` file below a folder named `obj` is skipped. For a C# file the default test command is `dotnet test`, and it runs in the nearest folder above the source file that holds a `*.sln` or `*.slnx` file, else in the project root.

## Install

The install instructions are in the README of the Rust port of mutator, `tools/mutator/README.md`. Run `mutator --version` to make sure that the command is on the `PATH` and that the build is current.

## Side effects

Before it judges anything, mutator changes the host in two ways that you must know about:

1. If a coverage tool is missing, mutator installs it from the network (MU-11). It prints the install on stderr before it starts. A run can therefore install packages in the project, or on the host.
2. Before each run that is not a scan run, mutator restores every file under `target/mutator-backup/` (MU-18). The restore overwrites later edits to the source files. Delete that directory when it holds no copy that you need, or keep your edits out of the restored files until the run ends.

## Run

Run `mutator` from the project root. It writes `.metrics/mutate/` below the root.

Run `mutator` once for each changed file that is not a test file. Give the changed lines of that file in `--lines`. `mutator` then runs only the mutations on those lines. `--lines` applies one set of lines to every file in a run, so name only one file in each run. Skip a file that has no changed line, and a file that no longer exists.

```bash
mutator --lines <n,n,...> <file>
```

To run on a list of files, name each one as an argument: `mutator <file>...`. `--lines` applies to every file, so pass `--lines` with one file only.

On a loaded host, pass `--max-workers 2`. Never use `--changed` for the gates.

On uncommitted changes (the unit gates), get the lines from `git diff -U0 HEAD -- <file>`. For a new file that git does not track yet, use all its lines.

On the feature files (the feature gates), get the lines from `git diff -U0 <base-commit> HEAD -- <file>`.

Get the changed lines from the hunk headers of the diff. A hunk header looks like `@@ -a,b +c,d @@`. The changed lines are `c` to `c+d-1`. If `,d` is missing, `d` is 1. If `d` is 0, the hunk only deletes lines. Use line `c` for it, unless `c` is 0. A hunk with `c` of 0 and `d` of 0 gives no line. Join the lines of all hunks of the file with commas.

## Delete the file's snapshot first

Before each run on a file, delete each snapshot under `.metrics/mutate/` that holds a form of that file. A snapshot that stays keeps the outcomes of earlier runs, and mutator carries an outcome forward for a covered site of a form that did not change. That site lies outside the lines of this run, so an exit 3 can come from a line that this run did not change.

The snapshot path follows the namespace: `.metrics/mutate/<namespace>.edn`, and the parts of the namespace become the directories (MU-4). `::` becomes `/`. A form of `<crate-name>::foo::Bar` is in `.metrics/mutate/<crate-name>/foo/Bar.edn`, and a Go form of `example.com/demo.Widget` is in `.metrics/mutate/example.com/demo.Widget.edn`.

A snapshot holds the forms of one namespace, and those forms can come from more than one file. Read each `.edn` file under `.metrics/mutate/` and look at its `:forms`. Each form has `:file`, the path of its source file relative to the project root. Delete each snapshot in which a form has `:file` equal to the path of your file. A form without `:file` in an old snapshot takes the `:source` of that snapshot, so delete a snapshot whose `:source` is that path too.

mutator writes the snapshot again on the next run. The delete is safe: mutator reads the snapshots when it starts and creates the directory when it writes, so a missing file only means that it starts with no earlier outcome for that file. A run that exits `2` does not change the snapshots, so a deleted one stays absent until a later run. That later run treats each site in `--lines` as changed and runs it again instead of trusting an old outcome. The run takes longer and is still correct.

Two checked files can share one snapshot. Delete it once, then give each file that shares it its run after the delete, and read the gate result of each file right after its own run. A retry of one of those files repeats the delete, so it repeats the run of every checked file that shares the snapshot. The first run writes its own forms, and the second run keeps them and adds its own.

With a fresh snapshot, a survivor comes only from a changed line.

A named function inside another function is its own form, named `outer.inner`. Its sites belong to it and not to the outer function. A changed line in it also puts the outer form among the checked forms, because the line range of the outer form holds the line.

To list the sites without a test run, use `mutator --scan <path>`. A scan does not run mutants, so it needs no delete.

## Matching test first

MU-47: for each source file, mutator looks for one matching test file below the folder of the test
command. If it finds one and the conditions of its language hold, mutator builds a guessed command
from the full command with narrowing arguments and runs that test first for each mutant. A mutant
that the guess kills does not run the full command. A mutant that the guess does not kill runs the
full command as before.

Before any mutant runs, each worker proves the guess on unchanged code in the order guess, guess,
full, guess. A guessed run that fails, times out, goes over the memory limit, shows no test, or
prints output that mutator cannot read drops the guess for the file. If the full run of the proof
fails, mutator makes new worker folders and runs the baseline again; a second failing baseline
exits `2`. A guessed mutant run that the memory limit kills goes on to the full command.

stderr names what happened. It prints `Matching test first: <command>` for a guess,
`No matching test first: <reason>` when a matching file exists and the language conditions refuse
a guess, and `Matching test dropped: <reason>` when the proof drops a guess. Its last line gives
the number of mutants that the guess killed. stdout, exit codes, and snapshots do not change.
`--fast-test-command <command>` replaces the guess, and `--fast-test-command true` turns the
guess off. A custom `--test-command` gets a guess only for an allowed runner form and flags;
the README lists the allowed forms and flags of each language.

A Rust source file with its tests inside it, in `mod tests`, has no matching test file, so it gets
no guess. For Clojure, mutator gets a guess for `clj -M:spec` (Speclj) and `clj -M:test`
(Cognitect) only. `bb test` and `bb spec` run a project task, so they get no guess. Speclj
matches `foo_spec.clj` below `spec/` of the test command folder in the same namespace path and
runs `clj -M:spec <path>` with the `--tag ~no-mutate` of the full command when it has one.
Cognitect matches `foo_test.clj` below `test/` of the test command folder in the same namespace
path and runs `clj -M:test -n a.foo-test`. A guess is refused when the `:main-opts` of the alias
is not `-m speclj.main` (with or without `-c` and `-C`) or not `-m cognitect.test-runner`, or
when a `.clj` or `.cljc` file below `spec/`, also through a link, holds a focus marker
(`focus-it`, `focus-describe`, or `focus-context`). Speclj shows a test from an `N examples` line
with N above `0`, and Cognitect from a `Ran N tests` line with N above `0`.

Tests can share state, so a test can fail alone on a mutant although it passes inside the full
run, and that kill is one the full command does not give. A test that fails at random gets more
weight, because it runs for each mutant. A mutant near a limit can get another outcome when the
full run is killed for memory where the guess fails. A guess can leave state only when a mutant
runs, and the proof on unchanged code cannot find this. A full command that passes only because a
guessed run came first is not found. With one worker, a guessed command that hangs on unchanged
code hangs the run. The README states these cases.

## Read the output

mutator writes one snapshot for each namespace: `.metrics/mutate/<namespace>.edn`. Each form in `:forms` has two counts:

* `:uncovered`: sites that no test runs.
* `:survived`: mutants that no test killed.

The key `:outcomes` maps each mutation to `:killed` or `:survived`.

A checked form is a form whose `:file` is that changed file and whose `:line` to `:end-line` contain a changed line. The gate passes only if the exit code is 0 and every checked form has `:uncovered` 0. `:uncovered` counts every uncovered site of the form, not only the sites on the changed lines. A form whose lines have no changed line is not checked.

## Exit codes

| Code | Meaning | What you do |
| --- | --- | --- |
| 0 | Every executed mutant was killed, or nothing ran. | Read the snapshots. The gate passes only if `:uncovered` is 0 in every checked form. An exit 0 with a notice on stderr that no coverage data was found is a fail: no report was found, so no site was covered. An exit 0 with a warning on stderr that the default coverage tool failed is also a fail: every site scores 0%. Fix the coverage run in both cases. Do not pass `--no-coverage`: it sets `:uncovered` to 0, so the snapshot check proves nothing. It also edits a gate command (SK-9). |
| 1 | Usage error. | Fix the command. |
| 2 | The baseline tests failed. | Fix the failing tests first. mutator cannot judge the tests until they pass. |
| 3 | At least one mutant survived. | Find the survivors in `:outcomes` and kill them, as below. You deleted the snapshot of the file before the run, so each survivor comes from a changed line. |
| 4 | The explicit `--coverage-command` failed. | Read the first line on stderr after the command ends: `Coverage command failed: <reason>`. Then read the last 20 lines of its output, unless the reason is `could not start:`. Fix the coverage command. No baseline, no mutant, and no snapshot change happened. |

mutator reads the coverage report `lcov.info` in the same two places as crapper: below `coverage/` and below `target/coverage/` of the project root, at any depth. It reads no report at another path. With no report that it reads, mutator finds no coverage data for each file, prints a notice on stderr, counts every site as uncovered, and still exits 0. The row for code 0 makes that run a fail. Fix the output path of the coverage command. A custom coverage command does not always create the output directory, so create it before the run. With no coverage command, mutator runs the default command of each language and creates the directory itself. The default Rust run writes its report to `target/coverage/rust/lcov.info`, and mutator reads it.

An explicit `--coverage-command` that fails exits 4, not the code of the command. Code 4 belongs to no mutator check, so a failed command cannot look like a usage error or a baseline failure. The line `Coverage command failed:` on stderr names the reason.

## C# coverage

A C# file gets its coverage from `dotnet test <solution> --collect "XPlat Code Coverage"` with the coverlet collector. mutator runs it once for each nearest folder of the file up to the project root that holds one `.sln` or `.slnx` file. It merges the report of each test project into `target/coverage/csharp/lcov.info`, which it reads as an `lcov.info`. A folder with no solution file, or with two or more, gets no default C# coverage, so pass `--coverage-command` for it. A solution below the root writes its report to `target/coverage/csharp/<slug>/lcov.info`.

The default `dotnet test` finds a lone `.slnx` file. A folder with two solution files gives MSB1011 and exit 1, and a folder with no project or solution file gives MSB1003 and exit 1, before any test runs. For such a project, pass `--test-command "dotnet test <path>.sln"` with the real path of the solution.

Add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command` for a C# project that sets `TreatWarningsAsErrors` or lists codes in `WarningsAsErrors`. Without it, a warning that a mutant turns into an error fails the test run, and the mutant counts as killed, so the kill proves nothing (EVIDENCE §16). The two properties fix both cases in the `dotnet test` form (EVIDENCE §26).

When a test project lacks the collector, mutator adds it for one short window. It copies the project file, `packages.lock.json`, and the central package files, runs `dotnet add <project> package coverlet.collector` and `dotnet restore <solution>` with the edit in place, puts the files back byte for byte, and runs `dotnet test <solution> --no-restore`. An add that fails, for example in locked mode, warns `coverlet.collector could not be added to <project> (dotnet add package exit <code>). C# coverage will score 0%.` and skips the unit. The window spans a network restore, so it holds its copies in `<root>/target/.mutator-csharp-restore/`, with `pid.txt` and a `before/` and an `after/` copy of each file that the add changes.

If the warning "Another mutator run (process <pid>) is changing the C# project files" repeats and no other mutator run is active, first run `ps -p <pid>` with the process ID from the warning. Restore the files by hand only when that command prints no process. When it prints a process that is not mutator, the process ID now belongs to another program: wait until that process ends, and the next mutator run restores the files. To restore by hand, restore only the names that the install itself writes: `root/<path>`, where `<path>` has no `..` part and its last part is `*.csproj`, `packages.lock.json`, or `Directory.Packages.props`, and `above/<path>`, where `<path>` has no `..` part and is the absolute path of the nearest `Directory.Packages.props` above `<root>` that exists, without the leading `/`. A name of `before/absent.txt` counts only when it starts with `root/`. Ignore every other name, and read only a saved copy that is a plain file: skip a copy that is a symbolic link, or that lies below a symbolic link, because the copy would hold the bytes of another file. A file needs no work when it still equals its copy from before the run, or when it is absent and `before/absent.txt` lists it. The killed run wrote a file below `<root>` when the folder has no `after/`, or when the file still equals its `after/` copy (a name in `after/absent.txt` counts only when the file is absent). It wrote a file above `<root>` only when `after/` holds its copy and the file still equals it. Copy each file in `<root>/target/.mutator-csharp-restore/before/root/` back to the same path below `<root>` only when the killed run wrote it. Copy each file in `<root>/target/.mutator-csharp-restore/before/above/` back to the absolute path that the rest of the name gives only when the killed run wrote it. Delete each file that `before/absent.txt` lists with `<root>` in place of the `root/` prefix only when the killed run wrote it. Leave each file that the killed run did not write as it is, because a file that differs from its `after/` copy is not its work. Skip a destination whose last part is a symbolic link, or whose folder below `<root>` is one, because the write would leave `<root>`, and leave that file as it is too. When you leave no file as it is, delete `<root>/target/.mutator-csharp-restore/`. When you leave a file as it is, rename the folder to `<root>/target/.mutator-csharp-restore-kept-<seconds>`, with the whole number of seconds that keeps the name free, because the bytes of each left file from before the killed run are only there, and name each left file with that folder. The kept folder stays until you remove it. If the folder has no `before/`, no file changed, so delete only the folder. If the warning "A crapper run (process <pid>) is changing the C# project files" repeats, follow the C# section of the crapper skill for `<root>/target/.crapper-csharp-restore/`.

Only the next mutator run restores a folder that a killed mutator run left.

## Blood coverage and tests

Blood coverage comes from `blood-cov`, a third party tool (https://github.com/madsmadsen/blood-cov). The tool does not install it. Before the first gate on a `.blood` file, make sure that `command -v blood-cov` prints a path. If it prints no path, ask the user to install `blood-cov`. Without it, every Blood function has 0% coverage.

mutator runs `blood-cov --lcov <report> test` in each folder that holds a `package.blood` file above a selected file. The default test command is `blood test`, in the nearest such folder, else in the project root. mutator makes no matching test guess for Blood, so each mutant runs the full test command. A Blood worker holds real copies of the package files, because Blood refuses symbolic links. The copy leaves out `.blood`, `.blood-cov`, and `target`.

## Run the coverage once, or name the reports

Use `--coverage-only` and `--coverage-report` only when the user or the project instructions name them. Never use them to make a gate pass. A gate command is not edited, see the `lagom-mode` skill.

`--coverage-only` runs one explicit `--coverage-command` and lists the report files of the selected source files. The file selection is the one of a normal run.

* The command runs once in the project root. Its stdout goes to stderr.
* stdout holds one absolute path per line for each report file that exists and is not empty. Each real file appears once, and the first path wins. No other text goes to stdout. The order is Go profile, JaCoCo, LCOV, Cloverage HTML.
* mutator lists only the reports that match the languages of the selected files. Java files get JaCoCo. Go files get Go profiles. Clojure files get LCOV and Cloverage HTML. Other files get LCOV.
* The option runs no restore, no baseline, and no mutant. It writes no snapshot.
* If no source file is selected, the command does not run. stdout is empty, stderr has `No source files. The coverage command did not run.`, and the exit is 0. An empty stdout without the note means the command wrote no report.
* The command has no time limit. A hung command hangs mutator. Set the time limit outside the tool.
* The option needs `--coverage-command`. It cannot be combined with `--no-coverage`, `--use-existing-coverage`, or `--scan`. Such a combination exits 1.
* `--lines`, `--max-workers`, and `--test-command` have no effect.

`--coverage-report <path>` reads the report files that you name, then goes on as a normal run: restore, baseline, mutants, snapshots, and the exit codes 0, 2, and 3. It runs no coverage tool and no coverage command.

* Repeat the option to name more than one file. A relative path is relative to the project root, and an absolute path stays.
* The file name sets the type: `lcov.info`, `coverage.out` (Go), or `jacoco.xml`. Another name, or a path that ends in `.html`, exits 1 with `Report type is not supported: <path>`. There is no `lcov:<path>` form. Pass the path alone.
* mutator reads only the named files, in the given order, each real file once. A missing or empty file gives no coverage and no error.
* mutator reads a named file only when its type matches the selected files. Java files read only JaCoCo files. Go files read only Go profiles. Other files read only LCOV files.
* A selected Clojure file is refused: exit 1 with `--coverage-report is not supported for Clojure files`. Use another way to get coverage for Clojure.
* The option cannot be combined with `--coverage-command`, `--use-existing-coverage`, `--no-coverage`, `--coverage-only`, or `--scan`. Such a combination exits 1.
* A caller that has no report path must not use `--coverage-report`. Zero options is a normal run that starts the default coverage tools.

A typical use runs `mutator --coverage-only --coverage-command '<command>'` once, then passes each printed path to later runs as `--coverage-report`, or to crapper.

mutator resolves each `SF:` path in an LCOV report by exact spelling first, then by best suffix. It does not use the place of the report file, and it does not resolve a relative path against the directory of the report. A copy of the report in another directory with the same name gives the same result. You do not have to do anything. Two equally good keys give no coverage for the file.

If the explicit command fails, mutator exits 4. The first line on stderr after the command ends is `Coverage command failed: <reason>`. The reason is `exited with code N`, `killed by signal N`, or `could not start: <system error>`. The next lines are the last 20 lines of the output, except after `could not start:`. A child of the command that a signal kills makes `sh` end with code 128 plus the signal. The line then reads `exited with code 137`. The line reads `killed by signal 9` only when the `sh` process itself is killed, for example `kill -9 $$`. An empty value, or a value that starts with `-`, is a usage error: exit 1 with `--coverage-command requires a value`.

`--use-existing-coverage` and `--scan` do not run the command. A failed command gives no failure there.

Run `mutator --version` to find an older build. A build that does not know `--version`, has another major number than the minimum in `metadata.min-tool-version`, or is older than that minimum is too old. Install the release before you use `--coverage-only` and `--coverage-report`, see `docs/handoffs/coverage-release.md`. `mutator --help` lists the two options.

## Act on an outcome

1. Uncovered site: write a test that runs the site and checks its result. Do not add a test that only runs the code.
2. Survivor: read the mutation in `:outcomes`. Write a test that fails when the code has that change. Run the gate again. The snapshot of the file was deleted before the run, so a survivor cannot come from a line that you did not change. If one does, a snapshot of the file was still in place: delete it and run again.
3. Survivor that no test can kill: the code does not change any result that a user can see. It is dead code. Delete it.

Run the mutator gate last. It is slow, and the changes for crapper and dryer change the code that it checks.
