# mutator: run the matching test first

Status: draft for review. Requirement: MU-47 (new). Acceptance criterion: AC-45 (new).

## Problem

mutator runs the full test command for each mutant. In a large test suite, one mutant can cost minutes, although one test file often kills it in seconds.

## What changes

mutator looks for the test file that matches the source file. If it finds one, it runs that test first for each mutant. A mutant that fails there is killed. A mutant that passes there runs the full test command, as today.

The words "guess" and "guessed command" mean this first, narrow run. The words "full command" mean the test command of the file, as today. The user adds no flag and changes no command.

## Rules for every language

1. A guess runs only tests that the full command also runs. If mutator cannot make sure of this, it makes no guess.
2. The guessed command is the full command with narrowing arguments. It keeps each word, flag, environment value and interpreter of the full command. It runs in the same folder. A narrowing argument adds a filter or replaces a set of targets with a part of that set.
3. A guess is proved before any mutant runs. Each worker runs four commands on the unchanged code, in this order: the guessed command, the guessed command again, the full command, and the guessed command a third time. The full run is the worker baseline of today (MU-27), so a guess costs three extra narrow runs for each file. The second guessed run finds a test that fails only because an earlier guessed run left files or other state. The third one finds a test that fails only because the full run left such state, which is the order of the mutant runs.
4. A guessed run that fails, times out, goes over the memory limit, does not show that at least one test ran, or prints output that mutator cannot read drops the guess for that file. mutator prints one notice and runs only the full command. A memory reading that fails still ends the run (MU-46 rule 15).
5. If the full run of rule 3 does not pass, the guess may have left state that breaks the full command. mutator drops the guess, makes new worker folders and runs the baseline of MU-27 again. If that baseline fails too, the run ends with exit 2, as today. This is the one case in which a guess can fail a run: it broke state outside the worker folder, for example in a database.
6. A mutant whose guessed run is killed for its memory goes on to the full command. This differs from MU-39 rule 3 and MU-46 rule 12, because the full command can fail on another test before it reaches the test that uses the memory.
7. With several workers, the timeout comes from the root baseline, as today (MU-15), and the guessed runs of rule 3 use it. With one worker there is no root baseline (MU-38), so the runs of rule 3 have no timeout, as the worker baseline has none today. The third guessed run has no timeout there either. The first guessed run does the build, so the full run alone is faster than the baseline of today. To keep the timeout from getting too short, the baseline time is the time of the first guessed run plus the time of the full run. This also holds when rule 4 drops the guess. MU-21 applies to each mutant run.
8. If the user gives `--fast-test-command`, mutator uses it and makes no guess. So `--fast-test-command true` turns the guess off.
9. A custom `--test-command` gets a guess only when it is made of optional `NAME=value` words, one runner from the tables below, and flags that the tables allow for that runner. A shell operator, a quote, `--`, or a test target or test filter that the tables do not allow means no guess.
10. No matching file, or more than one, means no guess.
11. Snapshot shape, exit codes and stdout do not change. stderr gets these lines. `Matching test first: <command>` names a guess. `No matching test first: <reason>` says that a matching file exists and a condition refuses it. `Matching test dropped: <reason>` says that rule 4 or rule 5 dropped it. A last line gives the number of mutants that the guess killed.

## Where outcomes can still differ

MU-47 records these cases, and the README states them.

1. Tests can share state. A test can fail alone on a mutant although it passes inside the full run, because an earlier test of the full run sets that state. No check of mutator can find this. The result is a kill that the full command does not give.
2. A test that fails at random gets more weight, because it runs for each mutant.
3. Rule 6 and MU-21 can give another outcome for a mutant that is near a limit: the full run can be killed for memory where the guess fails.
4. A guess can leave state only when a mutant runs, for example after a test that stops in the middle. Rule 3 runs on unchanged code and cannot find this.
5. A full command that passes only because a guessed run came first is not found. Each full run of a mutant follows a guessed run, so those runs see the same state.
6. With one worker, a guessed command that hangs on the unchanged code hangs the run, as a full command that hangs does today.

## Rust

A source file with its tests inside it, in `mod tests`, has no matching test file. The README states that such a file gets no guess.

|Part|Rule|
|---|---|
|Matching test|`<package>/tests/foo.rs` for `<package>/src/foo.rs`|
|Guessed command|the full command with `--test foo`|
|Full command forms|`cargo test`, with `-p` or `--package` once, `--features`, `--all-features`, `--no-default-features`, `--release`, `--locked`, `--offline`, `--frozen`, `-q`, `-j`|
|No guess when|the file is `lib.rs`, `main.rs` or in a subfolder of `src`. The target has `test = false`. The command has `--lib`, `--bin`, `--bins`, `--test`, `--tests`, `--doc`, `--examples`, `--benches`, `--workspace` or a name filter. The command names another package. The command has no `-p` and the package of the file is not in the folder of the command.|

## Python

The guess uses the interpreter of the full command, for example the Python of the virtual environment with `-m pytest`.

|Part|pytest|unittest|
|---|---|---|
|Matching test|`test_foo.py` or `foo_test.py`|`test_foo.py`|
|Guessed command|the full command with `-x <path>`|the full command with `discover` if it has none, and with `-p test_foo.py`|
|Full command forms|`pytest` or `<python> -m pytest`, with `-q`, `-x`|`<python> -m unittest`, with `discover`, `-q`|
|No guess when|the collection check fails, or the configuration sets a coverage threshold|the command has `-p` or `-k`|

unittest reads `discover` only directly after `unittest`, so the guess puts it there.

The collection check: a file path on the command line can make pytest run tests that its own discovery leaves out. So mutator runs the full command with `--collect-only --verbosity=-1`, and the guessed command with the same words, once for each file. Each test of the second list must be in the first list. The fixed verbosity makes pytest print test names, also when the command or the configuration holds `-q`.

## TypeScript and JavaScript

The full command is `npm test`. The `test` script of `package.json` must be exactly one of the strings in the table.

|Script|Matching test|Guessed command|
|---|---|---|
|`vitest run` or `vitest --run`|`foo.test.*` or `foo.spec.*`, beside the source or in `__tests__`|`npm test -- <path>`|
|`jest`|the same|`npm test -- <path>`, with the path escaped, because Jest reads it as a regular expression|
|`node --test`|`foo.test.js`, `foo.test.mjs` or `foo.test.cjs` only, because the default patterns of Node hold no `.spec.` name|`npm test -- <path>`|

No guess when the configuration of the runner or `package.json` sets a coverage threshold.

mutator uses a simple text rule for this. It does not parse the files and does not remove comments.

1. The runner configuration files are `vitest.config.*` and `vite.config.*` with the endings `ts`, `mts`, `cts`, `js`, `mjs` and `cjs`, and `jest.config.*` with the same endings or `json`. mutator checks all of them for each runner, in the folder of the test command and in each folder above it, up to and including the project root.
2. mutator makes no guess when the raw text of one of these files contains `coverage`. Upper and lower case count as the same. The text can be a part of a longer word, so `coverageThreshold` and `collectCoverage` match too. A match in a comment, a string, an import or a path also counts.
3. `package.json` has its own rule, in the same folders. mutator makes no guess when its raw text contains `coverageThreshold`, the name of the Jest setting, in exactly this letter case. The word `coverage` alone does not count there, because a dependency such as `@vitest/coverage-v8` or a script can contain it.
4. A runner configuration file that contains `coverage` but sets no threshold also gets no guess. This is accepted. Such a project runs the full command, as today.
5. Limit: mutator does not follow imports, presets or paths to other configuration files. If only such a file sets the threshold, and no checked file contains the text of rule 2 or rule 3, mutator does not see the threshold.

## Go

|Part|Rule|
|---|---|
|Matching test|`foo_test.go` in the same folder|
|Guessed command|the full command with `-run '^(TestA\|TestB)$'` and with `-count=1`, so that Go does not answer a proof run from its cache. A `./...` target becomes the package of the file.|
|Full command forms|the default command, or `go test ./...` when the module of the file is in the folder of the command, with `-count`, `-race`, `-tags`, `-failfast`|
|No guess when|the file has no top level `func TestX(t *testing.T)`. `TestMain` and methods of a test suite do not count. The command or `GOFLAGS` has `-run` or `-skip`. The command is `./...` and a folder of the package starts with `_` or `.`, because `./...` leaves it out.|

## Java

|Part|Rule|
|---|---|
|Matching test|`FooTest.java` in the same package below `src/test/java`. `FooTests` is left out, because Surefire before 2.20 does not run that name by default.|
|Guessed command|the full command with `-Dtest=com/example/FooTest -Dsurefire.failIfNoSpecifiedTests=false`, with the package path of the test|
|Full command forms|`mvn test`, with `-q`, `-o`, `-B`, `-DexcludeTags=...`|
|No guess when|the command, `MAVEN_ARGS`, `MAVEN_OPTS` or `.mvn/maven.config` has `-Dtest`. Another module below the folder of the command holds a test class with the same package and name.|

`-Dtest` replaces the include and exclude lists of Surefire. So the proof is in the reports. The package path keeps a `FooTest` of another package out, and the condition above keeps one of another module out. A `pom.xml` can also leave out single test methods, and `-Dtest` runs them anyway. So mutator deletes the Surefire reports of `FooTest` before each run of rule 3, and compares the test cases by class and method name. The reports of the nested classes of `FooTest` count too. Each test case that a guessed run runs must also run in the full run, and at least one must run. A skipped test case does not count. If not, mutator drops the guess. It deletes only real files inside the worker folder, never a file through a link.

## C#

|Part|Rule|
|---|---|
|Matching test|`FooTests.cs` or `FooTest.cs` in a test project of the solution, with a namespace|
|Guessed command|the full command with `--filter "FullyQualifiedName~Ns.FooTests."`, or `Ns.FooTest.`, where `Ns` is the namespace of the class|
|Full command forms|`dotnet test`, with one `.sln` or `.slnx` path, `-c`, `--no-restore`, `-p:TreatWarningsAsErrors=false`, `-p:WarningsAsErrors=`|
|No guess when|the class has no namespace. A file that declares the class, or a part of it, holds the word `Explicit`, because a filter can run such a test. The test class has a base class, which can hold such a test. Another test project of the solution holds the same namespace and class name. Another class in the solution has a full name that ends in `Ns.FooTests`, for example `MyNs.FooTests`, because the filter matches a part of a name. The project has a `.runsettings` file. A project file, `Directory.Build.props` or `Directory.Build.targets` sets `VSTestTestCaseFilter`, `RunSettingsFilePath` or `RunSettingsFile`. The command has `--filter` or `--settings`.|

## Clojure

mutator gets a guess for the two `clj` runners only. `bb test` and `bb spec` run a task that the project defines, so they get no guess.

|Part|Speclj|Cognitect test runner|
|---|---|---|
|Matching test|`foo_spec.clj` below `spec/`, in the same namespace path|`foo_test.clj` below `test/`, in the same namespace path|
|Guessed command|`clj -M:spec <path>`, with the `--tag ~no-mutate` of the full command when it has one|`clj -M:test -n a.foo-test`|
|No guess when|`:main-opts` of the alias is not exactly `-m speclj.main`, with or without `-c` and `-C`|`:main-opts` of the alias is not exactly `-m cognitect.test-runner`|

## How mutator sees that a test ran

|Runner|Sign of at least one test|
|---|---|
|Cargo|a `running N tests` line with N above 0|
|pytest|a `passed` count above 0|
|unittest|a `Ran N tests` line with N above 0|
|Vitest, Jest, `node --test`|the test count of the summary is above 0|
|Go|the package line has no `[no tests to run]`|
|Maven|a Surefire report of `FooTest` has at least one test case that was not skipped|
|dotnet|the summary has a total above 0. mutator sets `DOTNET_CLI_UI_LANGUAGE=en` for the guess.|
|Speclj|an `N examples` line with N above 0|
|Cognitect|a `Ran N tests` line with N above 0|

## Design

1. A new module `tools/mutator/src/narrow.rs`. From the project root, the folder of the test command, the source file, the language and the test command, it gives the guessed command and the check that a test ran, or nothing. It reads files and runs no process, so unit tests need no toolchain.
2. It searches for the matching test below the folder of the test command. It does not enter hidden folders, virtual environments, `node_modules`, or build output. Paths in the guessed command are relative to that folder.
3. `apply_selected` in `engine.rs` calls it when the user gave no `--fast-test-command`.
4. `workers.rs` gets the fast command as one of two kinds, user or guess. Rules 3 to 7 and the pytest collection check run there.
5. Cost of rule 3: three guessed runs for each file. With several workers, the workers run them at the same time.

## Steps

Each step is one lagom-mode loop with its own commit. Each step leaves mutator working.

1. Shared parts and Rust:
   1. MU-47 and AC-45 in the PRD, with the changes to MU-15, MU-38 rule 4, MU-27, MU-39 rules 1, 2 and 3, MU-46 rule 12 and non-goals 1 and 2.
   2. The `fixes.toml` entry with `approved = false`, and its id in `parity/coverage.toml` for both help runs and for each run whose stderr gets the lines of rule 11.
   3. The help text, `narrow.rs`, and the two kinds of fast command.
   4. Run the parity runner and compare each difference with the new `fixes.toml` entry. An unapproved entry can make the runner report a failure, so this is not an exit criterion.
2. Python. Then stop and measure: run one slow pytest suite with and without the guess, with 1 and with 3 workers, on files with few and with many mutants. Report the times to Mads Madsen, who decides if steps 3 to 7 start.
3. TypeScript and JavaScript.
4. Go.
5. Java.
6. C#.
7. Clojure.
8. README, `skills/mutator/SKILL.md`, both logs.

For each language step:

1. Write a small sample project with one source file and its matching test, and one more where the full command leaves that test out.
2. Run the full command and the guessed command by hand on the real runner. Record that the guess runs only tests of the full command, and what it prints and returns when it matches no test.
3. If a command in the tables does not behave as written, stop and change the plan.
4. Add the tests below.

## Tests

Tests whose names start with `mu_47_real_` run a real runner. They have `#[ignore]`, so a plain `cargo test` needs no other toolchain. When such a test runs and its tool is missing, it fails. It does not skip.

Shared tests, prefix `mu_47_shared_`:

1. A guess that fails on the unchanged code is dropped, and the run passes.
2. A guess that runs no test is dropped.
3. A guess that passes once and fails the second time is dropped.
4. A guess that breaks the full command is dropped by rule 5, and the outcomes are those of the full command.
5. A guessed run of a mutant that goes over the memory limit goes on to the full command.
6. `--fast-test-command` replaces the guess.
7. Two matching files give no guess.
8. With one worker, the mutant timeout is not shorter than the time of the first guessed run plus the full run, multiplied by the timeout factor, also when the guess is dropped.
9. stdout, exit code and snapshot are the same with and without the guess.
10. A guess that fails only after the full run is dropped.

For each language, prefix `mu_47_<language>_`, without a toolchain, one test for each line of this list:

|Language|Tests|Number|
|---|---|---|
|Rust|the guessed command; `lib.rs`, `main.rs` and subfolders; `test = false`; a target flag or filter; another package; no `-p` outside the folder; a refused command form; a subfolder|8|
|Python|the pytest command; the unittest command; the collection check; a coverage threshold; `-p` or `-k`; a refused form; a subfolder|7|
|TypeScript|the Vitest, Jest and Node commands, one test each; another script; a coverage threshold; a `.spec.` name with Node; a refused form; a subfolder|8|
|Go|the guessed command; the `./...` target; no `Test` function; `-run` or `-skip`; `GOFLAGS`; a `_` folder; a refused form; a subfolder|8|
|Java|the guessed command; `FooTests`; no report; a test case that only the guess runs; an excluded test method; the same class in another module; `-Dtest` in the environment; a refused form; a subfolder|9|
|C#|the guessed command; no namespace; `Explicit`; a base class; the same name in another test project; a longer name that ends the same; a `.runsettings` file; a filter property; `--filter` or `--settings`; a refused form; a subfolder|11|
|Clojure|the Speclj command; the Cognitect command; a `bb` task; other `:main-opts`; a refused form; a subfolder|6|

For each runner, prefix `mu_47_real_<language>_<runner>_`, with the real runner, two tests:

1. The matching test kills one mutant, and only another test kills a second one. Both are `KILLED`, stderr names the guessed command, and stderr says that the guess killed at least 1 mutant.
2. The full command leaves out the matching test. stderr holds the `No matching test first:` or `Matching test dropped:` line with the expected reason. The same sample project with the test put back gets a guess.

Maven and dotnet get a third test: two test classes have the same name in two packages or namespaces, the full command leaves one out, and the guess does not run it. Maven gets a fourth test: the `pom.xml` leaves out one method of the matching class, and the guess is dropped.

The runners are Cargo, pytest, unittest, Vitest, Jest, `node --test`, Go, Maven, dotnet, Speclj and Cognitect. The sample projects are below `tools/mutator/tests/fixtures/mu47/`.

## Toolchains

The real-runner tests need `cargo`, `pytest`, `node` with Vitest and Jest, `go`, `mvn` with a JDK, `dotnet` and `clj`. I did not find `pytest` or `dotnet` on this host. I did not run a build with `mvn` or `clj`.

Each test installs the packages of its sample project in a scratch copy: `pip install pytest` into a virtual environment, `npm ci` with a committed lock file, and the downloads of Maven, NuGet and `clj`. So the first run needs the network. Install `dotnet` before step 6 and `python3 -m pip` access before step 2.

## Cost and risk

|Risk|Effect|Answer|
|---|---|---|
|The guess kills few mutants|A survivor of the guess pays for both runs|The count of rule 11 shows the rate. `--fast-test-command true` turns the guess off.|
|A file has very few mutants|The three extra narrow runs can cost more than the guess saves|Accepted. The measurement of step 2 shows the size.|
|Rule 5 fires|One more baseline for that file|It fires at most once for each file.|
|The conditions are strict|Fewer files get a guess|A file with no guess runs as it does today.|
|A project uses other names|No gain|No change from today.|

## Not in this plan

1. Learning which test killed a mutant.
2. Several files with their own lines in one run.
3. A kept build folder, or a full baseline reused between runs. `docs/handoffs/mutator-kept-cargo-target.md` records a problem with a kept Cargo folder.

## Open decisions

1. Is the guess on by default? Recommended: yes, so that no gate command changes. The section "Where outcomes can still differ" is the price.
2. Do you want a flag that turns the guess off? Recommended: no, because of rule 8.

## Exit Criteria

1. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_shared_.*: test$")" -ge 10 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_shared_'` exits 0.
2. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_rust_.*: test$")" -ge 8 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_rust_'` exits 0.
3. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_rust_.*: test$")" -ge 2 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_rust_ -- --ignored'` exits 0.
4. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_python_.*: test$")" -ge 7 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_python_'` exits 0.
5. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_python_.*: test$")" -ge 4 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_python_ -- --ignored'` exits 0.
6. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_typescript_.*: test$")" -ge 8 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_typescript_'` exits 0.
7. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_typescript_.*: test$")" -ge 6 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_typescript_ -- --ignored'` exits 0.
8. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_go_.*: test$")" -ge 8 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_go_'` exits 0.
9. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_go_.*: test$")" -ge 2 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_go_ -- --ignored'` exits 0.
10. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_java_.*: test$")" -ge 9 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_java_'` exits 0.
11. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_java_.*: test$")" -ge 4 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_java_ -- --ignored'` exits 0.
12. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_csharp_.*: test$")" -ge 11 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_csharp_'` exits 0.
13. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_csharp_.*: test$")" -ge 3 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_csharp_ -- --ignored'` exits 0.
14. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_clojure_.*: test$")" -ge 6 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_clojure_'` exits 0.
15. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_47_real_clojure_.*: test$")" -ge 4 && cargo test --manifest-path tools/mutator/Cargo.toml mu_47_real_clojure_ -- --ignored'` exits 0.
16. `cargo test --manifest-path tools/mutator/Cargo.toml` exits 0.
17. `cargo clippy --manifest-path tools/mutator/Cargo.toml --all-targets` exits 0.
18. `cargo fmt --manifest-path tools/mutator/Cargo.toml --check` exits 0.
19. `grep -q 'MU-47' docs/prd/mutator.md` exits 0.
20. `grep -q 'AC-45' docs/prd/mutator.md` exits 0.
21. `grep -q 'requirement = "MU-47"' tools/mutator/parity/fixes.toml` exits 0.
