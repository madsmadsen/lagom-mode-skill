# mutator

Mutation testing for Clojure, Java, Go, TypeScript (and JavaScript), Rust, Python, C#, and Blood. This is a Rust
port of [mutator](https://github.com/unclebob/mutator) by Robert C. Martin. It needs no Python and no
`crapper` checkout. It writes the same `.metrics/mutate/<namespace>.edn` snapshots that
[uml-viewer](https://github.com/unclebob/uml-viewer) reads.

License: MIT License (see `LICENSE`). Copyright (C) 2026 Mads Madsen. mutator is based on
mutator by Robert C. Martin, which uses the BSD Zero Clause License. For the parity checks, each source file
names the file of the original, or of crapper, that it matches.

## Install

```bash
cargo install --locked --git https://github.com/madsmadsen/lagom-mode-skill mutator
```

To install the 1.0.0 release, use its tag:

```bash
cargo install --locked --git https://github.com/madsmadsen/lagom-mode-skill --tag v1.0.0 mutator
```

`--locked` uses the versions in `Cargo.lock`. Without it, Cargo may take a newer grammar, and the
sites can change. The repository is public on GitHub, and the crate is not published to crates.io.

## Run

```bash
mutator                              # every source file under the current directory
mutator src/demo/core.clj            # one file or one directory
mutator --scan src/demo              # list sites, run no tests
mutator --changed                    # added and modified files from git status
mutator --lines 12,40,41 src/demo.rs # only the mutations on these lines
mutator --mutate-all                 # rerun killed mutants too
mutator --no-coverage                # treat every site as covered
mutator --test-command "pytest -q tests/test_demo.py"
mutator --max-workers 3 src/demo/core.clj
mutator --max-memory-mb 1024         # memory of all test commands together (default = 50% of the host memory, 0 = the default, at most 80%)
mutator --version                    # print the version and exit (MU-49)
```

`mutator --help` lists every flag. Flags, arguments, exit codes, and snapshots match the original,
apart from two flags. `--max-memory-mb` is a flag that only the port has (MU-25). `--max-workers`
is a flag that both have, but the port caps it at half the cores and uses 3 as the default
(MU-17 and MU-46):

| Exit code | Meaning |
| --- | --- |
| `0` | Every executed mutant was killed, or nothing ran. |
| `1` | Usage error. |
| `2` | The baseline tests failed. The snapshots keep their bytes. |
| `3` | At least one mutant survived. |
| other | The `--coverage-command` failed and returned its own code. stderr names the code. Also, `--changed` ran and Git failed: the port returns the code of Git, for example `128` outside a Git repository, and prints the message of Git on stderr. When Git cannot start at all, the port exits `1`, and that code is not a code of Git. |

The tool skips 22 directory names, the list of crapper's `discover.py`. The list holds `test`,
`tests`, `spec`, `specs`, `__tests__`, `vendor`, `node_modules`, `target`, and build output
directories such as `dist`, `build`, and `out`. MU-6 gives the whole list.

The port also drops any source file whose full path has a part named `test`, `tests`, `spec`,
`specs`, or `__tests__`. That rule reads the whole absolute path, not only the part below the
project root. So a directory that you name selects no source file when its own name is one of
those test names. A project whose own path holds one of these names selects no file: the run
prints `No source files to mutate.` and exits `0`. Work around it by moving or copying the
project to a path with no such part. A file that you name as the source root, with
`--source-root <file>`, is always taken, even when it is a test file.

## Mutation rules

The port mutates the same tokens as the original (MU-12). This list is the full set of rule
rows that the port applies to each language. A row copies the table "What each language mutates"
of the README of the original, word for word. Where the code of the original applies a rule that
its table leaves out, the row adds that rule and names it after the words of the table:
`min/max` in Clojure, and `delete !` and `delete unary -` in Go. The mutants of the differences
in the next section are not rows of this list, and that section names them.

- `clojure`: `+/-`, `* to /`, `inc/dec`, `comparisons`, `=/not=`, `if/if-not`, `when/when-not`, `and/or`, `seq pairs`, `predicate pairs`, `coercion pairs`, `min/max`, `true/false`, `0/1`
- `java`: `true/false`, `==/!=`, `</<=`, `>/>=`, `+/-`, `*/`, `&&/||`, `delete !`, `delete unary -`, `0/1`
- `go`: `+/-`, `* to /`, `comparisons`, `==/!=`, `true/false`, `&&/||`, `0/1`, `delete !`, `delete unary -`
- `typescript`: `true/false`, `==/!=`, `</<=`, `>/>=`, `+/-`, `*/`, `&&/||`, `delete !`, `delete unary -`, `0/1`, `===/!==`, `?? to ||`, `?. to .`, `call drops ?.`, `index drops ?.`
- `rust`: `true/false`, `==/!=`, `</<=`, `>/>=`, `+/-`, `*/`, `&&/||`, `delete !`, `delete unary -`, `0/1`
- `python`: `True/False`, `==/!=`, `</<=`, `>/>=`, `+/-`, `*/`, `and/or`, `not`, `delete unary -`, `0/1`

Each row has at least one parity run in `parity/coverage.toml`. Every `covers` value of the form
`<language>: <rule>` in that file names a rule of this list, and it sits on a run whose fixture
uses that language. `tests/parity_map.rs` checks both directions. `covers` also holds flags,
exit codes, and requirement ids. Those values name no rule of this list.

## Differences from the original

The only differences are the entries of `parity/fixes.toml`. Each entry names its requirement
and its test. Mads Madsen approves each entry (MU-PB-6).

1. `second-run-near-timeout` (MU-21). A mutant that times out, or runs within 10% of its timeout,
   runs once more with 2 times the timeout. The second result decides.
2. `idempotent-tested-at` (MU-NFR-1). The `:tested-at` line of a snapshot changes only when another
   value in the snapshot changes, so repeated runs give byte-identical files.
3. `worker-cap-half-the-cores` (MU-17). The default worker count is 3, at most half the cores, at
   least one (MU-46), and `--help` says so. The original runs one mutant per core. No run uses more workers than
   half the cores, even when `--max-workers` asks for more.
4. `ts-dot-imports-are-relative` (MU-22, upstream issue 29). A TypeScript or JavaScript test that
   imports its module from `'.'` or `'..'` runs against the mutant. The original reports a killed
   mutant as SURVIVED.
5. `python-more-operators` (MU-23, upstream issue 10). Python files get sites for `is`, `is not`,
   `in`, `not in`, `//`, `%`, `**`, `@`, `+=`, `-=`, `*=`, and `/=`. The file holds more mutants.
6. `python-clause-coverage-line` (MU-24, upstream issue 9). A Python site in an `elif` condition,
   an `except` clause, or a `case` guard takes the first line of that clause. A site on a line
   that no test runs is an uncovered site.
7. `max-memory-limit` (MU-25). The port kills a mutant test run whose process group goes over the
   memory budget, and counts the mutant as survived (MU-46). The flag `--max-memory-mb N` sets the
   budget in MiB. The budget is for all running test commands together. It is 50 percent of the
   host memory by default, and 0 gives the default budget (MU-46). The original has no limit and
   rejects the flag.
8. `rust-test-code-by-attribute` (MU-26). The port leaves out a Rust function in a `#[cfg(test)]`
   module, and a function with `#[test]` or `#[cfg(test)]`. The original leaves out only the
   functions of a `mod` named `tests`.
9. `worker-baseline` (MU-27). The port runs the unmutated test command once in each worker directory,
   at the same time, before the mutants of a file. A failure gives exit code 2 and a message that
   names the lowest failing worker. The check finds a failure that happens on every run. It does not
   find a race, and it does not find a command that reuses a server that another worker started. The
   original runs the baseline test command in the project root only.
10. `worker-output-directories` (MU-28). A worker does not link the directories `test-results` and
   `playwright-report`, at the project root and in the directory where the test command runs. The
   original links them, so a test command that writes Playwright output shares that output between
   the workers. A project-specific output name is not listed here, so a directory with another name
   is still shared.
11. `worker-html-copies` (MU-29). A worker holds a real copy of each `.html` file of the project, and
   the parent directories of such a file are real directories. The other entries of those directories
   stay links. The original links these files, so a bundler resolves a linked HTML entry file to its
   real path, which lies outside the worker, and the build fails. A bundler configuration that builds
   its entry paths from the location of its own configuration file is not helped by this rule. MU-30
   covers that case.
12. `worker-config-module-copies` (MU-30). A worker holds a real copy of each JavaScript and TypeScript
   file that lies directly in the project root, and of each such file in the directory where the test
   command runs, when that directory is inside the worker. The rule also holds for each file that these
   files import through a relative import, directly or through other files. A file that is reached
   through a package name or an alias is not copied. A link in the project stays a link. The original
   links these files, so a build tool loads a linked configuration file from its real path. A
   configuration that builds paths from its own location then points into the project, outside the
   worker, and the build fails. A helper that the configuration imports can build paths from its own
   location too. MU-27 reports such a failure.
13. `nested-functions` (MU-31, MU-32). A named function inside the body of another function is its
   own form, with its own sites and its own line range. Its name lists the enclosing names and ends
   with its own name, joined by dots, for example `Box.open.helper`, `run.<anon>.f`, or
   `Outer.helper`. A repeated name in a file gets `#2`, `#3`. The languages are Python, Rust,
   TypeScript and JavaScript, Clojure, Java (methods of local and anonymous classes), and Go
   (function literals that a name binds). Closures, lambdas, and callbacks stay inside the enclosing
   function. The original gives every site of a nested function to the enclosing function. A change
   in a nested function also changes the digest of the enclosing function, so a differential run
   repeats the sites of both.
14. `naming-parity` (MU-33). The entries of the port are the entries of `crapper` for the same file,
   with the same names, namespaces, and lines, so `crapper --lines` and `mutator --lines` name the
   same function. A Python function in a function that a route call decorates has its route label,
   for example `GET /users/{user_id}`. In TypeScript and JavaScript, a `var` arrow function, a
   method of a top-level object literal, a class field that holds a function, and an unnamed
   `export default` function are entries, and a function that only anonymous callbacks enclose is
   not. In Go, a literal at package level is not an entry. In Rust, a comment between `#[test]`
   and the function keeps the function out as test code. In Clojure, a function in a hidden form
   is not an entry: the form after a quote or a syntax quote, a `(quote ...)` list, a `(comment ...)`
   list, and a form that `#_` discards. A nested Clojure function never takes the name of a top-level
   `defn`. It gets `#2` or the next free number. The original has none of these rules. The
   sources and the expected rows of the test `tests/naming_parity.rs` are the same files in
   `tools/crapper/tests/naming/`. `ci/naming-corpus.sh check` compares the two copies, and
   `ci/naming-corpus.sh sync` copies the corpus from `crapper`.
15. `rust-nested-test-code-no-sites` (MU-26, MU-31). A `#[test]` function, a `#[cfg(test)]`
   function, or a `#[cfg(test)]` module inside a production Rust function gives no site. The
   production function keeps only its own sites. The original gives them to the production
   function.
16. `snapshot-storage-identity` (MU-34). The form id of an entry holds a storage name, and the
   reports show the display name. A route entry and a function that have one display name, such as
   `GET`, are two forms: the route is `defn/[route] GET`. A route entry without such a clash keeps
   its form id. The privacy of a route entry reads the declared identifier of its handler and
   never the route label, so a URL that ends in `._internal` gives a public form. A snapshot of an
   earlier version stays valid. The forms that keep their id and their digest keep their outcomes.
   The original has no route entries.

17. `sole-worker-baseline` (MU-38). A run with one worker runs no baseline in the project root. It
   runs the test command in that worker only, with no timeout, with the memory limit of MU-25, and
   without the second run of MU-21. The time of that baseline sets the mutant timeout. A failing
   suite then prints `Baseline failed for <file> in worker 0:`. A run with more than one worker keeps
   the root baseline and the worker baselines of MU-27. The original always runs the baseline in the
   project root.

18. `fast-test-command` (MU-39). The option `--fast-test-command <command>` runs a cheaper test
   command before the full one. With one worker the full baseline runs first and the fast baseline
   second, both without a timeout and without a second run. With more than one worker the root
   baseline runs the full command only, and the fast baseline follows the full baseline in every
   worker. Each mutant runs the fast command first: a non-zero exit, a timeout after the second run,
   or a memory kill counts as killed. When the fast command passes, the full command decides. The
   mutant timeout comes from the full baseline only. The original rejects the option.

19. `csharp-language` (MU-41). The port reads `.cs` files with the grammar `tree-sitter-c-sharp`
   0.24.0. It gives each entry, namespace, and line as `crapper` gives them, so a constructor is
   `.ctor`, a nested local function in a constructor is `Board..ctor.Check`, and an operator is
   `operator +`. A `.cs` file below a folder named `obj` is left out. A `.cs` file whose name ends
   in `Tests.cs` or `Test.cs`, or that lies below a `*.Tests` or `*.Test` folder, is a test file.
   An entry is private when its header holds the word `private`. The help text names C# in its
   language lists and its coverage table. The original reads no C# file.

20. `csharp-mutation-rules` (MU-42). A C# file gets the rules of the TypeScript row: `true` and
    `false`, `==` and `!=`, the comparisons, `+` and `-`, `*` and `/`, `&&` and `||`, the delete of
    a prefix `!` and of a prefix `-`, and `0` and `1`. These differences of the grammar hold.
    `a ?? b` becomes `b`, and `a ?? throw ...` gives no site. `a?.b` and `a?[i]` lose the `?`.
    `??=` and the other compound assignments give no site. `x is null` gains `not`, a `not`
    pattern loses it, `and` and `or` swap in a pattern except where the mutant would not compile
    (a designation under `or`, or two constant or relational patterns under `and`), and a
    comparison flips in a relational pattern. A literal in a `const` declaration, an enum value,
    an attribute argument, or a parameter default gives no site, because no coverage line holds
    it. A site in every `#if`, `#elif`, and `#else` branch counts, and a branch that the build does
    not compile has uncovered sites. A mutant that does not compile counts as killed, as for every
    language. Add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command` for a
    C# project that sets `TreatWarningsAsErrors` or lists codes in `WarningsAsErrors`, so that a
    warning that a mutant turns into an error does not kill it. The original reads no C# file.

21. `csharp-default-test-command` (MU-43). A C# file without `--test-command` runs `dotnet test`
    as an argument vector, with no filter, in the nearest folder above the source file that holds a
    `*.sln` or `*.slnx` file, else in the project root. Plain `dotnet test` finds a lone `.slnx`
    file. A folder with two solution files fails with `MSB1011` and exit 1, and a folder with no
    project or solution file fails with `MSB1003` and exit 1, before any test runs. A project at
    the root with its tests in a subfolder gives `MSB1011` for a plain `dotnet test` too, because
    the folder holds a project and a solution. For such a project, pass
    `--test-command "dotnet test <path>.sln"` with the real path of the solution. The original
    reads no C# file.

22. `csharp-worker-isolation` (MU-44). A C# run places its workers below
    `target/.csharp/mutation-workers`, so a project at the root does not compile the worker tree.
    Each folder that holds a `*.csproj` file, and the root when it holds one, is a real folder in
    the worker with an empty real `bin` and `obj`, so each worker builds each project into its own
    build output and the root `bin` and `obj` stay untouched. The worker copies the `*.csproj`
    files and the `*.sln` and `*.slnx` files of the root and of the folder where the test command
    runs. The root `global.json`, `Directory.Build.props`, `Directory.Build.targets`,
    `Directory.Packages.props`, and `NuGet.config` are neither linked nor copied, so MSBuild and
    NuGet walk up to the root originals and a `Directory.Build.targets` keeps its paths. A root
    with no `*.csproj` file keeps its links to `bin` and `obj`, so a project that keeps scripts in
    `bin/` still works. A project at the root with its tests in a subfolder needs
    `<Compile Remove="Tests/**" />` in the root project file, with the real folder name. Without
    it the root project also compiles the test sources and fails with `CS0246`. Each worker starts
    with empty `obj` folders, so it restores its own NuGet packages: a worker needs the same feed
    access as a root build. The original reads no C# file.

23. `csharp-coverage` (MU-45). A C# file gets its coverage from `dotnet test` with the coverlet
    collector, in the nearest folder above the file that holds a `*.sln` or `*.slnx` file. A
    folder with two solution files is skipped with a warning, as a project with no solution is.
    Each test project writes its own `coverage.info`, and the port merges them into one
    `lcov.info` for the solution, with the hits of each line and each branch added up. A test
    project without `coverlet.collector` gets it for one short window: the port copies the
    project file, `packages.lock.json`, and each central package file, runs
    `dotnet add <project> package coverlet.collector`, runs `dotnet restore <solution>`, puts the
    files back byte for byte from a drop guard, and runs `dotnet test <solution> --no-restore`.
    A failed add or restore warns and skips the unit. `--coverage-report` accepts a C# `lcov.info`,
    which the port reads as it reads a TypeScript report. The original reads no C# file.
24. `memory-cap` (MU-46). The memory of the mutant runs and the worker baselines of one run is
    capped together. The cap is 80 percent of the host memory, and the default budget is 50
    percent. `--max-memory-mb N` sets the budget, and 0 gives the default. A value above the cap
    gives the cap, and the port prints one line on stderr when that happens. The commands share the
    budget. The port reads the memory of each command every 50 milliseconds or later. When the sum
    is over the budget, the port kills the smallest command and runs it again after another command
    ends. A command whose own memory is over the budget is killed for good. A mutant then counts as
    survived, and a baseline fails with exit 2 and a message that says to fix the tests or to raise
    `--max-memory-mb`. The baseline in the project root and the explicit coverage command have the
    budget as their limit. The `--coverage-only` command and each coverage command that the port
    runs for a language have it too. They run in their own session with no controlling terminal
    and read end of file on standard input, so a tool that needs the terminal fails at once. A
    coverage command over the budget fails the run with exit 4 and a message, and no mutant runs. A `SIGINT`, `SIGQUIT`, `SIGTERM` or `SIGHUP` to the port kills every running test
    group with `SIGKILL`, and the port ends by that signal. A signal that the port ignores stays
    ignored. The port reads the footprint on macOS and the resident plus swapped memory on Linux,
    so compressed and swapped memory count. A group that it cannot read for three reads in a row
    ends the run with exit 2 and a message. The default of `--max-workers` is 3. The port exits 1 when it cannot read the host
    memory. The original has no memory limit.
25. `matching-test-first` (MU-47). The port looks for the test file that matches a source file and
    runs that test first for each mutant. The guessed command is the full command with narrowing
    arguments. Each worker proves the guess on the unchanged code before any mutant runs. A
    guess that fails, times out, goes over the memory limit, shows no test, or prints output
    that the port cannot read is dropped, and the full command decides. The section "Matching
    test first" gives the rules, the outcome cases, and the rules of each language. The original
    runs the full test command for every mutant.
26. `blood-language` (MU-48). The port reads `.blood` files with the vendored grammar
    `anomalyco/tree-sitter-blood` at commit `53868306130cb4039580b2d12bf9d57684f93ab8`, recorded
    in `vendor/tree-sitter-blood/UPSTREAM`. A `.blood` file is a test file when its name is
    `tests.blood`, or ends in `_tests.blood` or `_spec.blood`. A `.blood` file below a folder named
    `.blood` or `.blood-cov` is left out, and no other language reads those two folder rules. An
    entry is each `fn` with a body, at any depth, except inside a `test` block. A trait method
    without a body is not an entry, and a closure is not an entry. A name joins its dotted parts,
    for example `Line.total`, and lists the enclosing functions, layers, impl types, and traits
    first, for example `Greeter.Plain.greet` and `T.d`. The namespace is the latest `namespace a.b`
    item before the function, or the file path relative to the project root without the part through
    `src/` and without `.blood`. An entry is private unless its declaration is `pub`, and the rule
    reads the declaration header. Blood has no matching-test guess. The help text names Blood in
    its language list, its Blood rule paragraph, and its coverage table. The original reads no
    Blood file.
27. `blood-mutation-rules` (MU-48). A Blood file gets the rules of the Rust row: `true/false`,
    `==/!=`, `</<=`, `>/>=`, `+/-`, `*/`, `&&/||`, `delete !`, `delete unary -`, and `0/1`.
    `??`, `mut`, and `move` are not mutated. A `test` block gives no entry and no site. A contract
    clause, an attribute, and a type position give no site. The original reads no Blood file.
28. `blood-default-test-command` (MU-48). A Blood file without `--test-command` runs `blood test`
    as an argument vector, with no filter, in the nearest folder above the source file that holds
    a `package.blood` file, else in the project root. Blood has no matching-test guess, even when
    a matching `_tests.blood` file exists. The original reads no Blood file.
29. `blood-worker-files` (MU-48). A Blood worker holds real copies of the files and folders of its
    Blood package or workspace, because `blood test` refuses symbolic links. The source folder is
    the shallowest folder from the project root to the mutated file that holds a `package.blood`
    or `workspace.blood` file, else the project root. The worker copies each file and folder as
    real files and folders, and leaves out the worker skip list, including `target`, `.blood`,
    and `.blood-cov`. It copies no symbolic link and no special file. Its run folder is below
    `target/mutation-workers`. The original reads no Blood file.
30. `blood-coverage` (MU-48). A Blood file gets coverage from the third party `blood-cov` tool on
    `PATH`, run as `blood-cov --lcov <report> test` in each nearest folder that holds a
    `package.blood` file. A folder below the project root writes its report to
    `target/coverage/blood/<slug>/lcov.info`, and the root folder writes
    `target/coverage/blood/lcov.info`. The port reads the report as `lcov.info`, and
    `--coverage-report` and `--coverage-only` work with it. The original reads no Blood file.
31. `version-option` (MU-49). The option `--version`, when it is the only argument, prints
    `mutator <version> (rust)` on stdout, prints nothing on stderr, writes no file, and exits 0.
    With another argument next to it, the port keeps the behavior of the original. The original
    rejects `--version` with exit 1.

## Matching test first

MU-47: for each source file, mutator looks for one matching test file below the folder of the
test command. If it finds one and the conditions of its language hold, it builds a guessed command
from the full command with narrowing arguments and runs that test first for each mutant.

- The guessed command keeps each word, flag, environment value, and interpreter of the full
  command, and runs in the same folder. A narrowing argument adds a filter or replaces a set of
  targets with a part of that set.
- Before any mutant runs, each worker runs four commands on the unchanged code in this order:
  the guessed command, the guessed command again, the full command, and the guessed command a
  third time. The full run is the worker baseline of MU-27, so a guess costs three extra narrow
  runs for each file.
- A guessed run that fails, times out, goes over the memory limit, shows no test, or prints
  output that mutator cannot read drops the guess for that file. mutator prints one notice and
  runs only the full command.
- If the full run of the proof fails, mutator drops the guess, makes new worker folders, and runs
  the baseline again. A second failing baseline exits 2.
- A mutant whose guessed run is killed for its memory goes on to the full command.
- With one worker, the mutant timeout is the time of the first guessed run plus the full run,
  multiplied by `--timeout-factor`.
- `--fast-test-command` replaces the guess, so `--fast-test-command true` turns the guess off.
- A custom `--test-command` gets a guess only when it is made of optional `NAME=value` words,
  one runner from the rules below, and flags that those rules allow. A shell operator, a quote,
  `--`, or a test target or filter that the rules do not allow gives no guess.
- No matching test file, or more than one, gives no guess.
- stdout, exit codes, and snapshots do not change. stderr gets `Matching test first: <command>`,
  `No matching test first: <reason>`, `Matching test dropped: <reason>`, and a last line with the
  number of mutants that the guess killed.

### Where outcomes can still differ

MU-47 records these cases:

1. Tests can share state. A test can fail alone on a mutant although it passes inside the full
   run, because an earlier test of the full run sets that state. No check of mutator can find
   this. The result is a kill that the full command does not give.
2. A test that fails at random gets more weight, because it runs for each mutant.
3. A mutant near a limit can get another outcome: the full run can be killed for memory where
   the guess fails.
4. A guess can leave state only when a mutant runs, for example after a test that stops in the
   middle. The proof runs on unchanged code and cannot find this.
5. A full command that passes only because a guessed run came first is not found. Each full run
   of a mutant follows a guessed run, so those runs see the same state.
6. With one worker, a guessed command that hangs on the unchanged code hangs the run, as a full
   command that hangs does today.

### Language rules

A Rust source file with its tests inside it, in `mod tests`, has no matching test file, so such a
file gets no guess.

|Language|Matching test|Guessed command|No guess when|
|---|---|---|---|
|Rust|`<package>/tests/foo.rs` for `<package>/src/foo.rs`|the full command with `--test foo`|the file is `lib.rs`, `main.rs`, or in a subfolder of `src`, the target has `test = false`, the command has a target flag or a name filter, the command names another package, or the command has no `-p` and the package is not in the folder of the command|
|Python|`test_foo.py` or `foo_test.py` for pytest; `test_foo.py` for unittest|pytest: the full command with `-x <path>`; unittest: the full command with `discover` and `-p test_foo.py`|the pytest collection check fails, the configuration sets a coverage threshold, or the unittest command has `-p` or `-k`|
|TypeScript and JavaScript|`foo.test.*` or `foo.spec.*` beside the source or in `__tests__` for Vitest and Jest; `foo.test.js`, `foo.test.mjs`, or `foo.test.cjs` for `node --test`|`npm test -- <path>`, escaped for Jest|the `test` script of `package.json` is not `vitest run`, `vitest --run`, `jest`, or `node --test`, a checked configuration file contains `coverage`, `package.json` contains `coverageThreshold`, or the name has `.spec.` with `node --test`|
|Go|`foo_test.go` in the same folder|the full command with `-run '^(TestA\|TestB)$'` and `-count=1`; a `./...` target becomes the package of the file|the file has no top level `func TestX(t *testing.T)`, the command or `GOFLAGS` has `-run` or `-skip`, or the command is `./...` and a folder of the package starts with `_` or `.` or the module has an `ignore` directive|
|Java|`FooTest.java` in the same package below `src/test/java`|the full command with `-Dtest=com/example/FooTest -Dsurefire.failIfNoSpecifiedTests=false`|the class is `FooTests`, the command, environment, or Maven configuration has `-Dtest`, another module holds the same class, or a test case that the guess runs is not in the full run, or the guessed run has no test case that was not skipped|
|C#|`FooTests.cs` or `FooTest.cs` in a test project of the solution|the full command with `--filter "FullyQualifiedName~Ns.FooTests."`|the class has no namespace, a name is not made of identifier characters, a declaration holds `Explicit` or `ExplicitAttribute`, also with Unicode escapes in the name, the class has a base class or interface, the same name is in another test project, a longer name ends in the same text, the project has a `.runsettings` file or a filter property, or the command has `--filter` or `--settings`|
|Blood|none|none|every file, because Blood has no matching-test guess|
|Clojure|Speclj: `foo_spec.clj` below `spec/` in the folder of the test command, in the same namespace path; Cognitect: `foo_test.clj` below `test/` in the folder of the test command, in the same namespace path|Speclj: `clj -M:spec <path>`, with the `--tag ~no-mutate` of the full command when it has one; Cognitect: `clj -M:test -n a.foo-test`|the command is not one of the two `clj` runners (so `bb test` and `bb spec` get no guess), the `:main-opts` of the alias is not `-m speclj.main` (with or without `-c` and `-C`) or not `-m cognitect.test-runner`, or a `.clj` or `.cljc` file below `spec/`, also through a link, holds a focus marker (`focus-it`, `focus-describe`, or `focus-context`)|

The full command of each language accepts only these forms and flags. Any other flag, target, or
filter gives no guess:

|Language|Full command forms and flags|
|---|---|
|Rust|`cargo test`, with `-p` or `--package` once, `--features`, `--all-features`, `--no-default-features`, `--release`, `--locked`, `--offline`, `--frozen`, `-q`, `-j`|
|Python|pytest: `pytest` or `<python> -m pytest`, with `-q`, `-x`; unittest: `<python> -m unittest`, with `discover`, `-q`|
|TypeScript and JavaScript|`npm test`, with the `test` script of `package.json` exactly `vitest run`, `vitest --run`, `jest`, or `node --test`|
|Go|`go test` with the package of the file as its target (no target when the file is in the folder of the command, or `.` or `./<folder>`), or `go test ./...`, with `-count`, `-race`, `-tags`, `-failfast`|
|Java|`mvn test`, with `-q`, `-o`, `-B`, `-DexcludeTags=...`|
|C#|`dotnet test`, with one `.sln` or `.slnx` path, `-c`, `--no-restore`, `-p:TreatWarningsAsErrors=false`, `-p:WarningsAsErrors=`|
|Clojure|Speclj: `clj -M:spec`, with `--tag ~no-mutate`; Cognitect: `clj -M:test`, with no other flags|

mutator sees a Speclj test from an `N examples` line with N above 0, and a Cognitect test from a
`Ran N tests` line with N above 0.

## Blood coverage

MU-48: a Blood run runs the third party `blood-cov` tool from `PATH` once for each nearest folder
above a selected `.blood` file that holds a `package.blood` file, up to the project root. It runs
`blood-cov --lcov <report> test` in that folder. A folder below the project root writes its report
to `target/coverage/blood/<slug>/lcov.info`, and the root folder writes
`target/coverage/blood/lcov.info`. The slug is the relative folder path with each `/` replaced by
`__`. The port deletes a stale report first, and reads the report as `lcov.info`.
`--coverage-report` and `--coverage-only` work with the report.

A project with no `package.blood` gets the warning `No package.blood; skipping Blood coverage.` and
runs nothing. When `blood-cov` is not on `PATH`, the port warns
`blood-cov is not installed. Blood coverage will score 0%.` and runs nothing. A non-zero exit warns
`Blood coverage exited <code> in <module>. Blood coverage will score 0%.` and the port still reads
the reports.

Blood coverage needs the third party `blood-cov` tool on `PATH`. The port does not install it.
Install it from https://github.com/madsmadsen/blood-cov:

```sh
git clone https://github.com/madsmadsen/blood-cov.git
cd blood-cov
blood build --release -o ~/.local/bin/blood-cov
```

Blood workers hold real copies of the package or workspace files, because `blood test` refuses
symbolic links. A Blood file without `--test-command` runs `blood test` in the nearest folder above
it that holds a `package.blood` file, else in the project root. Blood has no matching-test guess.

## C# coverage

MU-45: a C# run runs the coverage of each solution before the mutants, with the coverlet
collector, and reads the merged `lcov.info`. A solution below the project root writes its report
to `target/coverage/csharp/<slug>/lcov.info`, and a solution at the root writes
`target/coverage/csharp/lcov.info`.

The install edits the C# project files for the length of `dotnet add package` and
`dotnet restore`, which can use the network. A drop guard restores the files before the test run,
on a failure, and on a panic. A signal does not run the guard, so the run keeps a copy of each
file under `target/.mutator-csharp-restore/` with its `pid.txt`, and the next mutator run restores
the files from it. The folder holds a `before/` copy of each file, an `after/` copy of the bytes
that the adds left, and an `absent.txt` list of the files that did not exist. A file that still
equals its `after/` copy is restored, a file that equals its `before/` copy counts as restored,
and a file that differs from both keeps the bytes of the user: the folder then gets a name with
`-kept-` in it, and the warning names it. An install that cannot read a file of the snapshot warns
`coverlet.collector could not be added: cannot read <file>: <error>. C# coverage will score 0%.`,
deletes its snapshot folder, and runs no add, so the guard never deletes a file that it could not
read.

A run that sees a live `<root>/target/.mutator-csharp-restore/` folder skips the unit with the
warning "Another mutator run (process <pid>) is changing the C# project files". A run that sees a
live `<root>/target/.crapper-csharp-restore/` folder skips the unit with the warning "A crapper
run (process <pid>) is changing the C# project files". Mutator reads only `pid.txt` of the crapper
folder, and it never changes that folder. The first run of the tool that owns a left folder
recovers it. A left folder whose `pid.txt` names the process ID of the running run is dead,
because that run has not claimed it: the next run restores it. A crapper folder whose `pid.txt`
names the running process counts as dead too, so it does not block the install. If the warning
"Another mutator run (process <pid>) is changing the C# project files" repeats and no other mutator
run is active, first run `ps -p <pid>` with the process ID from the warning. Restore the files by
hand only when that command prints no process. When it prints a process that is not mutator, the
process ID now belongs to another program: wait until that process ends, and the next mutator run
restores the files. To restore by hand, restore only the names that the install itself writes:
`root/<path>`, where `<path>` has no `..` part and its last part is `*.csproj`,
`packages.lock.json`, or `Directory.Packages.props`, and `above/<path>`, where `<path>` has no `..`
part and is the absolute path of the nearest `Directory.Packages.props` above `<root>` that exists,
without the leading `/`. A name of `before/absent.txt` counts only when it starts with `root/`.
Ignore every other name, and read only a saved copy that is a plain file: skip a copy that is a
symbolic link, or that lies below a symbolic link, because the copy would hold the bytes of another
file. A file needs no work when it still equals its copy from before the run, or when it is absent
and `before/absent.txt` lists it. The killed run wrote a file below `<root>` when the folder has no
`after/`, or when the file still equals its `after/` copy (a name in `after/absent.txt` counts only
when the file is absent). It wrote a file above `<root>` only when `after/` holds its copy and the
file still equals it. Copy each file in `<root>/target/.mutator-csharp-restore/before/root/` back
to the same path below `<root>` only when the killed run wrote it. Copy each file in
`<root>/target/.mutator-csharp-restore/before/above/` back to the absolute path that the rest of
the name gives only when the killed run wrote it. Delete each file that `before/absent.txt` lists
with `<root>` in place of the `root/` prefix only when the killed run wrote it. Leave each file
that the killed run did not write as it is, because a file that differs from its `after/` copy is
not its work. Skip a destination whose last part is a symbolic link, or whose folder below `<root>`
is one, because the write would leave `<root>`, and leave that file as it is too. When you leave no
file as it is, delete `<root>/target/.mutator-csharp-restore/`. When you leave a file as it is,
rename the folder to `<root>/target/.mutator-csharp-restore-kept-<seconds>`, with the whole number
of seconds that keeps the name free, because the bytes of each left file from before the killed run
are only there, and name each left file with that folder. The kept folder stays until you remove
it. If the folder has no `before/`, no file changed, so delete only the folder. If the warning "A
crapper run (process <pid>) is changing the C# project files" repeats, follow the C# section of the
crapper README for `<root>/target/.crapper-csharp-restore/`.

Only the next mutator run restores a folder that a killed mutator run left.

## Coverage installs and the network

MU-11: when a coverage tool is missing, the port installs it the same way as the original, and it
prints the install on stderr first. These commands use the network and write outside the project
tree:

| Language | Command | Writes |
| --- | --- | --- |
| Python | `<python> -m pip install --disable-pip-version-check coverage` | Site packages of the project interpreter. |
| Python | `<python> -m pip install --disable-pip-version-check pytest` | Site packages of the project interpreter, only when a pytest config exists and pytest does not import. |
| TypeScript | `npm install --no-save --no-package-lock @vitest/coverage-v8[@<version>]` | `node_modules`. The port restores `package.json` and the lockfile from a copy it takes first. |
| TypeScript | `npx --yes c8 ...` | The npm cache, on the first run. |
| Rust | `rustup component add llvm-tools-preview` | The toolchain, when `rustup` exists. |
| Rust | `cargo install cargo-llvm-cov --locked` | `~/.cargo/bin`. |
| C# | `dotnet add <project> package coverlet.collector` | The test project file, `packages.lock.json`, and each central package file. The port restores them byte for byte from a copy under `target/.mutator-csharp-restore/`. |
| C# | `dotnet restore <solution>` | The NuGet cache and the restore outputs of the solution, with the collector edit in place. The port restores the edited files before the test run. |

The port installs nothing else. In particular it installs no Python package into the project
requirements, and it changes no `Cargo.toml`. It installs no Blood coverage tool. `blood-cov` is
third party software, and the user installs it on `PATH` as the "Blood coverage" section says.

## Restore from the backup

MU-18: before a run that is not a scan run, the port copies every file under
`target/mutator-backup/` back over the source file at the same relative path, and then removes the
backup file. This puts back a source file that an interrupted older run left mutated (MU-NFR-5). A
file under that directory overwrites its source file, so keep it out of Git and check it before a
run if another tool wrote it.

## Parity runner

`parity/run.py` runs the original and the port on one fixture project for each language and compares
the exit codes and the snapshots. See `parity/README.md`.

## Development

```bash
cargo build
cargo test
cargo clippy --all-targets -- -D warnings
cargo fmt
```

`cargo test` also runs `python3.12 -m unittest discover -s . -p 'test_*.py'` for
the parity runner through `tests/parity_map.rs`. Those tests are
`parity/test_status.py` (the approval rule) and `parity/test_pin.py` (the pin check).
That test skips with a note when the host has no `python3.12` and no `python3` with
`tomllib`. It kills the run after 120 s, and it writes no bytecode into the crate. The Linux guests of
`ci/linux-vm/` install `python3.12`, so the parity tests run there. The results
line of `guest-test.sh` names the interpreter path that was found.

