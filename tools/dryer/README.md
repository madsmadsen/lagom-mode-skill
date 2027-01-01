# dryer

dryer finds code that repeats in a similar shape. It compares each function or method with the others in the same language. It prints a report of the pairs that score at or above a threshold. It also writes a snapshot to `.metrics/dry.edn`. This crate is a Rust port of [dryer](https://github.com/unclebob/dryer) by Robert C. Martin. The port uses the MIT License. The port copies the original at commit `66ff6d21a42c04afcad89c78a80066176d1294b0` (see `parity/upstream.toml`). The port needs no Python at run time.

## Install

```sh
cargo install --locked --git https://github.com/madsmadsen/lagom-mode-skill dryer
```

To install the 1.0.0 release, use its tag:

```sh
cargo install --locked --git https://github.com/madsmadsen/lagom-mode-skill --tag v1.0.0 dryer
```

`--locked` uses the versions in `Cargo.lock`. Without it, Cargo may take a newer grammar, and the scores can change.

You must have:

- The Rust stable toolchain and Cargo.
- Git 2.30 or later, for `--changed`.
- Network access during the build. The build fetches the Python grammar from Git. The crate pins `tree-sitter-python` to commit `26855eabccb19c6abf499fbc5b8dc7cc9ab8bc64`. The original's grammar bundle (`tree-sitter-language-pack` 1.25.0) uses this grammar shape (checked on 35 snippets and six real projects). The crates.io release 0.25.0 gives a different parse tree.

A checkout below a directory named `test`, `tests`, or `spec` gives the report `No source files to analyze.`. dryer skips those directory names at every level of the path, not only inside the project. Put the checkout in a directory with another name.

## Run

```sh
dryer
```

With no paths, dryer compares the source files under the project root. It prints the report. It writes `.metrics/dry.edn` under the project root.

Usage:

```text
dryer [options] [path-or-filter ...]
```

Options:

| Flag | Meaning |
| --- | --- |
| `-h`, `--help` | Print the help and exit. |
| `--version` | Print the version and exit. |
| `--root <path>` | Set the project root. dryer writes the metrics here. Default: the current directory. |
| `-s`, `--source-root <path>` | Walk this tree instead of the project root. You can repeat this flag. |
| `--changed` | Compare the added and modified source files from `git status`. |
| `--threshold N` | Set the minimum similarity score. Default: 0.82. |
| `--min-lines N` | Set the minimum source lines in a compared form. Default: 4. |
| `--min-nodes N` | Set the minimum normalized syntax nodes in a compared form. Default: 20. |
| `--format F` | Set the output format: `text` or `edn`. Default: `text`. |
| `--edn` | Same as `--format edn`. |
| `--text` | Same as `--format text`. |

Arguments:

- `path`: A file or directory to compare. A test file that you name stays in the scan. A test directory that you name yields no file.
- `filter`: When the argument is not a path, dryer compares only the source files whose path contains this text.

Languages: Clojure (`.clj .cljc .cljs .cljd .bb`), Java (`.java`), Go (`.go`), TypeScript (`.ts .tsx .mts .cts`), JavaScript (`.js .jsx .mjs .cjs`), Rust (`.rs`), Python (`.py`), C# (`.cs`), and Blood (`.blood`). Dryer reads JavaScript files as language `typescript`. Clojure compares every top-level form except `ns`. The other languages compare functions and methods. A named function inside another function is its own form (DR-17). Clojure does this inside a top-level `defn` or `defn-`. A form compares only with forms in the same language. A form never pairs with a form of the same file that holds it (DR-18).

C# compares methods, constructors, finalizers, operators, conversion operators, and accessors with a block or an expression body, and expression-bodied properties and indexers (DR-20). A local function with a body, and a lambda or anonymous method that a name binds, is its own form. A `.cs` file below a folder named `obj` is left out, and a `.cs` file is a test file when its name ends in `Tests.cs` or `Test.cs`, or when a path part ends in `.Tests` or `.Test` (DR-6).

Blood compares each `fn` with a body at any depth (DR-21). A closure is not a form. A `test` block is not a form, and a `fn` inside a `test` block is not a form. A `.blood` file below a folder named `.blood` or `.blood-cov` is left out. A `.blood` file is a test file when its name is `tests.blood` or ends in `_tests.blood` or `_spec.blood` (DR-6).

Exit codes:

| Code | Meaning |
| --- | --- |
| 0 | dryer wrote the report. |
| 1 | Usage error, or the snapshot could not be written. |
| 2 | Unknown output format. |
| 70 | The worker thread did not start, or it panicked. |
| Git code | With `--changed`, a Git command failed. |

A Git command that cannot start gives `1`. A Git process that a signal kills gives `256` minus the signal number, as the original does. A file that dryer cannot read gives a warning on standard error, and the run goes on (DR-16).

The snapshot is `.metrics/dry.edn`. It uses EDN, the Clojure data format. The same files give the same snapshot on each run.

## Differences from the original and the PRD

- The port needs no Python at run time. Python runs only in the parity runner (see below).
- The port has the option `--version` (DR-22). When it is the only argument, it prints `dryer <version> (rust)` on stdout and exits `0`. The original rejects the option with exit `1`.
- The port runs the scan on a worker thread and exits `70` when that thread does not start or when it panics (DR-13). The original runs on its main thread and never exits `70`. A panic also prints the message of the default Rust panic hook on standard error.
- The port reads C# (`.cs`) files with the TypeScript rules of the port (DR-20). It keeps the operator `??=` for TypeScript and C#, where the original drops it (DR-19).
- The port reads Blood (`.blood`) files with the vendored grammar of `anomalyco/tree-sitter-blood` at commit `53868306130cb4039580b2d12bf9d57684f93ab8` (DR-21). The grammar has no Rust package, so the crate copies its source and compiles it at build time.
- The parity fixtures store Blood, C#, and the nullish-assignment TypeScript sources as `.blood.txt`, `.cs.txt`, and `.ts.txt`. The runner renames them to `.blood`, `.cs`, and `.ts` in the copy, so the repository gates never score fixture code.
- The file `parity/fixes.toml` lists each difference from the original. The port leaves a Rust function out when it is test code (DR-15). A function is test code when an enclosing `mod` is named `tests`, when an enclosing `mod` has `#[cfg(test)]`, or when the function has `#[test]` or `#[cfg(test)]`. The original skips a function only in a `mod` named `tests`.
- When the port cannot read a source file, it prints a warning and goes on (DR-16). The original stops with a Python traceback and exit code `1`.
- The port compares each named function that another function holds as its own form (DR-17). The original leaves it out. These are named functions:
  - Python: a `def` inside a function.
  - Rust: a `fn` item inside a function or a method. A `fn` item in test code stays out (DR-15).
  - TypeScript and JavaScript: a function declaration, a generator declaration, a method, or an arrow function, function expression, or generator expression that a variable declaration or a class field binds to a name. A class field is a form in a JavaScript file too.
  - Java: a method of a local class or of an anonymous class inside a method.
  - Go: a function literal that `:=` or `var` binds to a name other than `_` inside a function or a method, as CR-33 says. Each literal of a declaration of several names is a form. A literal at package level and the literals in it are not.
  - Clojure: a `(fn name ...)`, `(defn name ...)`, or `(defn- name ...)` form, and each `letfn` binding, inside a top-level `defn` or `defn-`.
    A function in a hidden form is not one: the form after a quote or a syntax quote, a `(quote ...)` list, a `(comment ...)` list, and a form that `#_` discards.

  A lambda, a closure, a callback, a goroutine literal, and an anonymous `fn` stay inside their function. The report shows a form only by file and lines, so it gives a nested form no name.
- The port never pairs two forms of one file when the line range of one holds the line range of the other (DR-18). The original pairs a form with the form that it holds.

## Parity

The parity runner compares the port with the pinned original on small fixture projects. The runner needs:

- Python 3.11 or later, with `tree-sitter` and `tree-sitter-language-pack` installed in one environment.
- The original dryer at the pinned commit. Without `--original`, the runner clones it into `parity/.cache/dryer-original`.
- A built `dryer` binary.

Set `DRYER_ORIGINAL_PYTHON` to the Python in the environment that has the original's dependencies:

```sh
DRYER_ORIGINAL_PYTHON=/path/to/venv/bin/python python3 parity/run_parity.py --port /path/to/dryer
```

Options for the runner:

- `--case NAME`: Run only this case. You can repeat this option.
- `--original DIR`: Use this checkout of the original.
- `--port BIN`: Use this `dryer` binary.
- `--check-timing`: Check AC-10 as well. A case fails when the median of the port is not lower than the median of the original. An equal median fails. Run it in the named runner: the Ubuntu 22.04 x86_64 guest of `ci/linux-vm`, run in qemu with TCG (emulated, so only the relation of the two medians is measured, not absolute times). `ci/linux-vm/vm.sh` starts that guest with `VM_MEM=6G` and `VM_CPUS=6` unless you set them. A timing on another host does not prove AC-10.
- `--timing-runs N`: Set the number of runs per side for the median. Default: 5, the count that DR-NFR-2 names. The least value is 3, because a median of 2 samples has no middle sample. `--check-timing` with a smaller value is an error.
- `--record`: Write results to `parity/expected/<case>/`. Without `--case`, this removes the old results first. A case with a `fix` also records the port's own output in `parity/expected/<case>/port/`.

`--record` rewrites `parity/expected/<case>/port/` from the current binary. A regression in a fix case becomes the expected output. The owner must review each `port/` diff before the commit.

The runner runs each side five times and prints the median wall-clock time of each side (DR-NFR-2, AC-10). Run 1 gives the compared result. Runs 2 to 5 reuse the copy only for timing, and the runner removes `.metrics` before each of them. A timing run that exits unlike run 1 stops the runner, so a crashed run cannot lower the median. The error names the case, the side, and the stderr of the failed run. `--record` runs every case before it deletes `parity/expected/`, so a failed case keeps the old recordings.

`--check-timing` checks AC-10. A case fails when the median of the port is not lower than the median of the original, and an equal median fails. `--timing-runs N` sets the count of runs per side. The default is 5, the count that DR-NFR-2 names. The least value is 3, because a median of 2 samples has no middle sample, and `--check-timing` with a smaller value is an error. Run `--check-timing` in the named runner, which is the Ubuntu 22.04 x86_64 guest of `ci/linux-vm` under qemu with TCG. `ci/linux-vm/vm.sh` gives that guest `VM_MEM=6G` and `VM_CPUS=6` by default. The guest is emulated and slows both programs, so the check measures the relation of the two medians and not absolute times. A timing on another host does not prove AC-10.

`parity/test_run_parity.py` tests the runner with fake programs, stubs, and temp tables (DR-NFR-2, AC-10, AC-1, DR-PB-6). It covers the result of run 1, the median of 5 samples, the cleanup of `.metrics`, a side without a snapshot, a side that always exits 1, a timing run that crashes, the error text of that crash, the `--record` delete, a faster port that passes `--check-timing`, a slower port that fails it, a fix case with a slower port that fails it, `--check-timing` with fewer than 3 runs as an error, and the default and set count of runs. It also reads `coverage.toml` and `fixes.toml` for real: the case order, a case that lacks a key, a duplicate name, a selected name that no case has, a fix without an id or a fixture, and a fix table with no entry. The `coverage.toml` read is compared with an independent `tomllib` read of the same file. It reads snapshots, the snapshot diff, the port binary lookup, and the `--changed` setup. Run it from `tools/dryer/`:

```sh
python3 -m unittest discover -s .
```

`cargo test` also runs it, with `python3.12`, in `tests/parity_python.rs`. That test skips with a note on a host that has no `python3.12`.

crapper runs `python3 -m unittest discover -s .` from the crate root. mutator runs `python3 -m unittest discover` there, with no `-s`, which finds the same tests from the top-level directory. `parity/__init__.py` makes the tests visible to both, because discovery descends only into packages.

A case with a `fix` in `coverage.toml` differs from the original on purpose. For such a case the runner compares the port with `parity/expected/<case>/port/`, not with the original. It also fails the case when the port no longer differs from the original. No entry in `parity/fixes.toml` is approved until Mads Madsen adds `approved_by`.

`cargo test` replays the recorded results in `parity/expected/`. It needs no Python. The test is `tests/parity_expected.rs`. It replays every case, and a fix case is checked against its `port/` recording.

## License

dryer uses the MIT License. See [LICENSE](LICENSE). Copyright (C) 2026 Mads Madsen. dryer is based on dryer by Robert C. Martin, which uses the BSD Zero Clause License.
