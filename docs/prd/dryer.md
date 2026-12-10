# PRD: dryer

Status: Draft 1. Owner and approver: Mads Madsen. Date: 2026-11-07.

This document states the requirements for `dryer`, a Rust port of [dryer](https://github.com/unclebob/dryer) by Robert C. Martin. The port is one Cargo crate in the `tools/dryer/` directory. It does not depend on another crate or tool in this repository.

## 1. Problem

dryer finds pairs of code forms that have the same structure, so that a human or an agent can remove duplicated code. The original is written in Python. A project in another language then needs a working Python setup only to run dryer.

## 2. Definitions

| Term | Meaning |
| --- | --- |
| Original | The Python dryer at the commit pinned in `tools/dryer/parity/upstream.toml`. |
| Port | The Rust dryer that this document specifies. |
| Form | A unit of code that dryer compares, for example a function. |
| Candidate pair | Two forms with a similarity score at or above the threshold. |
| Snapshot | The EDN file `.metrics/dry.edn` that dryer writes. |
| EDN | Extensible Data Notation, the Clojure data format. |
| Parity fixture | A small project in one language that the original and the port both analyze. |

## 3. Goals

1. The port is a drop-in replacement for the original: same command name, same flags, same exit codes, same snapshot. The only differences are the entries in `tools/dryer/parity/fixes.toml` (section 7): bug fixes and the other differences that DR-PB-3 lists.
2. The port supports the six languages of the original: Clojure, Java, Go, TypeScript (with JavaScript), Rust, and Python. The port also reads C# (DR-20).
3. The port needs no Python at run time.

## 4. Non-goals

1. The port does not add metrics or flags that the original does not have. It adds one language, C#, with [PR 9](https://github.com/unclebob/dryer/pull/9). Its rules follow the TypeScript rules of the port (DR-20).
2. The port does not change the scoring or the defaults of the original. A bug fix is not a change of scoring.
3. The port is not published to crates.io. Mads Madsen says that the repository is public on GitHub. The repository holds no check of that statement.

## 5. Functional requirements

- DR-1: The port is a Rust binary named `dryer`.
- DR-2: The port accepts every flag and positional argument of the original, with the same meaning and the same default. It rejects each flag that the original rejects, with the same exit code.
- DR-3: The port returns the same exit code as the original for the same input. Two exceptions follow. DR-16 exits `0` where the original stops with a traceback. The exit code `70` of DR-13 has no counterpart in the original.
- DR-4: The port writes `.metrics/dry.edn` in the same EDN shape and with the same keys as the original.
- DR-5: The port detects the language of each file by its extension, the same as the original, except for the changes in DR-14 and DR-20.
- DR-6: The port skips the same directories as the original. The walk does not enter a directory with one of these 22 names: `.clj-kondo`, `.git`, `.hg`, `.idea`, `.metrics`, `.svn`, `.venv`, `__pycache__`, `__tests__`, `build`, `coverage`, `dist`, `node_modules`, `out`, `spec`, `specs`, `target`, `test`, `testdata`, `tests`, `vendor`, and `venv`. The port leaves out a file when its name is `conftest.py`, when its name starts with `test_` and ends with `.py`, when its name ends with one of these 25 test suffixes, or when a part of its path is one of the five test directory names `test`, `tests`, `spec`, `specs`, and `__tests__`. The 25 test suffixes are `_test.go`, `_test.clj`, `_test.cljc`, `_test.cljs`, `_test.cljd`, `_test.bb`, `.test.ts`, `.spec.ts`, `.test.tsx`, `.spec.tsx`, `.test.mts`, `.spec.mts`, `.test.cts`, `.spec.cts`, `.test.js`, `.spec.js`, `.test.jsx`, `.spec.jsx`, `.test.mjs`, `.spec.mjs`, `.test.cjs`, `.spec.cjs`, `_test.py`, `Tests.cs`, and `Test.cs`. The original has 15 of these suffixes. The eight JavaScript suffixes `.test.js`, `.spec.js`, `.test.jsx`, `.spec.jsx`, `.test.mjs`, `.spec.mjs`, `.test.cjs`, and `.spec.cjs` come from DR-14. A `.cs` file is also a test file when a part of its path ends in `.Tests` or `.Test` (DR-20, D10). A `.cs` file below a folder named `obj` is left out, and `obj` does not join the 22 names (DR-20, D14). A source file that the user names stays in the scan, even when its name is a test name or its path holds a test directory. A directory that the user names is walked, so the 22 names stop the walk only below that directory. Each file below a named directory follows the rules above. A named `tests` directory gives no file, because each path below it holds the name `tests`. A named `node_modules` directory gives its source files, because the walk starts inside it. `--changed` applies the same directory names and the same test rules to each changed file. A file that `--changed` selects still belongs to the project root.
- DR-7: The port supports `--changed` with the same Git selection of files as the original.
- DR-8: The port parses source with tree-sitter grammars for Java, Go, TypeScript, JavaScript, Rust, Python, and C#, as the original does with `tree-sitter-language-pack`. For Clojure, the port copies the Clojure reader of the original (`clojure_read.py`).
- DR-9: The port normalizes each form with the rules of the original. It keeps call names, method names, operators, and tree shape. It drops local names, field names, literals, and keywords.
- DR-10: The port scores each pair with the Jaccard similarity of structural fingerprints. It compares forms only within one language.
- DR-11: The port selects the forms for each language with the table in the README of the original, section "What each language compares". DR-15 changes this for Rust test code. DR-17 and DR-18 change it for nested functions. DR-20 changes it for C#.
- DR-12: The port supports `--threshold` (default 0.82), `--min-lines` (default 4), `--min-nodes` (default 20), `--format`, `--edn`, and `--text`.
- DR-13: The port exits `0` after a report, `1` on a usage error, and `2` on an unknown `--format`. It also exits `70` when the worker thread does not start or when that thread panics. With `--changed`, a Git failure gives the exit code of Git. A Git process that a signal kills gives the exit status of the original, which is `256` minus the signal number. A Git command that cannot start gives `1`. A snapshot that cannot be written gives `1`.

### 5.1 Upstream fixes

Each requirement in this section comes from an open issue or pull request of the original, and differs from the original at the pinned commit. Each one has an entry in `tools/dryer/parity/fixes.toml` (DR-PB-3) and a test (DR-PB-4).

- DR-14: The port reads `.js`, `.jsx`, `.mjs`, and `.cjs` files as language `typescript` ([issue 17](https://github.com/unclebob/dryer/issues/17), [PR 16](https://github.com/unclebob/dryer/pull/16)). It parses these files with the JavaScript grammar, which also parses JSX. It treats a file whose name ends in `.test.js`, `.spec.js`, `.test.jsx`, `.spec.jsx`, `.test.mjs`, `.spec.mjs`, `.test.cjs`, or `.spec.cjs` as a test file and does not scan it. A `.d.ts` file stays out of the scan. The help text of the port names JavaScript and lists these four extensions, so a user can see that dryer reads them.
- DR-19: The port keeps the operator `??=` in the dryer operators for TypeScript and C# ([PR 9](https://github.com/unclebob/dryer/pull/9)). The original drops the token. Two functions that differ only in `??=` and `&&=` therefore normalize the same in the original, and the original prints the pair at score 1.00. The port keeps `??=` and does not add `&&=`, `||=`, or `**=`, because no upstream source names them and C# has none of them.
- DR-20: The port reads `.cs` files as language `csharp` with the grammar `tree-sitter-c-sharp` 0.24.0 ([PR 9](https://github.com/unclebob/dryer/pull/9)). The rules follow the TypeScript rules of the port (DR-11, DR-17):
  1. The port reads one C# extension, `.cs` (DR-5). The test names and the `obj` rule are the rules of DR-6 (D10, D14). A `.cs` file below a folder named `obj` is left out, and no other language reads the `obj` rule. A `.cs` file is a test file when its name ends in `Tests.cs` or `Test.cs`, or when a path part ends in `.Tests` or `.Test`.
  2. A form is a `method_declaration`, `constructor_declaration`, `destructor_declaration`, `operator_declaration`, `conversion_operator_declaration`, or `accessor_declaration` with a block or an `arrow_expression_clause` body. A `property_declaration` or `indexer_declaration` with an `arrow_expression_clause` body is a form (D12). A `local_function_statement` with a body is a form. A `lambda_expression` or `anonymous_method_expression` that a `variable_declarator` binds gives that declarator as the form (DR-17). A form sits at any depth, also in each `#if`, `#elif`, and `#else` branch (D17). A callback stays inside its form.
  3. A finalizer, an operator, and a conversion operator are forms. C# has syntax that TypeScript lacks (D2).
  4. The normalization keeps the node names of the C# grammar. `real_literal`, `verbatim_string_literal`, and `interpolated_string_expression` are literals, as `template_string` is a literal for TypeScript. `invocation_expression` and `implicit_object_creation_expression` are calls. `member_access_expression` and `member_binding_expression` are attributes. `qualified_name` is scoped. `generic_name` is a path. `type_argument_list` is a type argument list. `type_parameter_list` is not a type argument list, because it is also a node of the Go grammar.
  5. The help text names C# and lists the `.cs` extension.
  6. A parity fixture stores each C# source as a `.cs.txt` file. The parity runner and the replay test rename each `.cs.txt` file to `.cs` in the copy. The repository gates then never score fixture code.
  The differences from the original are the added language and the rules of D2, D10, D12, D14, and D17.

### 5.2 Other differences from the original

Each requirement in this section differs from the original at the pinned commit and has no upstream issue or pull request. Each one has an entry in `tools/dryer/parity/fixes.toml` (DR-PB-3, DR-PB-7) and a test (DR-PB-4).

- DR-15: The port leaves a Rust function out of the scan when it is test code. A function is test code when at least one of these four rules holds. Rule 1: an enclosing `mod` is named `tests`. Rule 2: an enclosing `mod` has the attribute `#[cfg(test)]`. Rule 3: the function has the attribute `#[test]`. Rule 4: the function has the attribute `#[cfg(test)]`. An attribute counts only when it is exactly `cfg` with the single argument `test`, or exactly `test`. It must stand before the item with no item between them. Only other attributes and comments may stand between the attribute and the item. A comment includes both `//` and `/* */`. The port does not match `cfg(all(test, ...))`, `cfg(not(test))`, or `tokio::test`. Code with `#[cfg(not(test))]` stays production code. A `#[cfg(test)]` impl block is not a module, so the port scans its functions. The original skips a Rust function only by rule 1.
- DR-16: The port reads each selected source file. When it cannot read a file, it prints a warning on standard error with the file name and the reason, skips that file, and goes on with the other files. The report and the snapshot cover the files that it could read. The exit code stays `0`. The original stops with a Python traceback instead.
- DR-17: The port compares each named function that another function holds as its own form. The nested form has its own line range and its own structure. The form of the outer function keeps its full line range and its full structure. The original leaves a nested function out. The report shows a form only by its file and line range, so the port gives a nested form no name. The same limits `--min-lines` and `--min-nodes` apply to a nested form as to any other form. A form is a named nested function in these cases, at any depth:
  - Python: a `def`. A `lambda` is not a form.
  - Rust: a `fn` item with a body, inside a function or a method. A closure is not a form. DR-15 still holds. A `fn` item inside a function with a test attribute, or inside a test module, is test code and is left out.
  - TypeScript and JavaScript: a `function` declaration, a generator declaration (`function*`, also async), or a method with a body, and an arrow function, a function expression, or a generator expression that a variable declaration or a class field binds to a name. A class field is a form in a JavaScript file too, where the grammar calls it a field definition. The form of a bound function is that declaration. A callback, and any other function that no declaration binds, stays inside its function.
  - Java: a method with a body. This includes a method of a local class and a method of an anonymous class that a method creates. A constructor and a lambda are not forms.
  - Go: a function literal that a `:=` declaration or a `var` declaration binds to a name other than `_`, inside a function or a method. The rule is the rule of CR-33 in `docs/prd/crapper.md`. A declaration of several names, such as `a, b := func() {}, func() {}`, makes one form for each literal that gets a name. A comment inside the list of names or the list of values does not move a literal to another name. When the declaration binds one name to one literal, the form is the declaration after the keyword `var`, so it starts at the name. In a declaration of several names, the form is the literal. A goroutine literal, a callback, a literal that a call runs at once, a literal that a plain assignment takes, a literal bound to `_`, a literal at package level, and a bound literal inside a literal at package level are not forms. An earlier text of this requirement left out a declaration of several names. That text contradicted CR-33, so this text replaces it.
  - Clojure: inside a top-level `defn` or `defn-` form, a `(fn name ...)`, `(defn name ...)`, or `(defn- name ...)` form with a symbol as its name, and each binding of a `letfn` form. The port reads a `letfn` binding `(name [args] ...)` as the form `(fn name [args] ...)`. A `#(...)` form and a `(fn [...])` form without a name stay inside. A hidden form holds no form (CR-34 in `docs/prd/crapper.md`). A hidden form is the form after a quote `'` or a syntax quote `` ` `` (a list, a vector, a map, a set, or any other form, with white space, a comment, a `#_` form, or metadata between the quote and the form), a list that starts with the symbol `quote`, a list that starts with the symbol `comment`, and a form that `#_` discards. Only the one form after a quote is hidden. The reader of `dryer` ends a symbol at a quote, as the reader of the original does (DR-8). A quote inside a symbol, as in `inc'`, therefore still counts as a quote in `dryer`, and the form after it is hidden. This is the only place where `dryer` differs from CR-34.
  - C#: a `local_function_statement` with a body, and a `lambda_expression` or `anonymous_method_expression` that a `variable_declarator` binds, at any depth. A callback stays inside its form (DR-20, D2).
- DR-18: The port never pairs two forms of one file when the line range of one form holds the line range of the other. Two forms with the same range hold each other. The original pairs a form with a form that it holds, for example a Python method of a class inside a function with that function. Two forms of different files, and two forms of one file that overlap in only a part of their lines, still pair.

## 6. Non-functional requirements

- DR-NFR-1: Determinism. Two runs on the same files write byte-identical snapshots.
- DR-NFR-2: Speed. On each parity fixture, the median wall-clock time of 5 runs of the port is lower than the median wall-clock time of 5 runs of the original. Both run on one named runner: the Ubuntu 22.04 x86_64 guest of `ci/linux-vm`, run in qemu with TCG. The guest is emulated, which slows both programs. Only the relation of the two medians is measured there. The absolute times of that guest say nothing about other hardware. The time of the original includes Python start-up and excludes the clone and the install.
- DR-NFR-3: Platforms. The port builds and runs on macOS 14 or later on arm64 and on Linux on x86_64 and arm64. macOS on x86_64 is not a target.
- DR-NFR-4: Install. Mads Madsen says that the repository is public on GitHub. It is not on crates.io. A user installs the port with one `cargo install --locked --git <repo> dryer` command.
- DR-NFR-5: License. The port uses the MIT License. `tools/dryer/LICENSE` names Mads Madsen (`mads@onmadsen.com`) as the copyright holder. It also says that the port is based on dryer by Robert C. Martin, which uses the BSD Zero Clause License. Each `.rs` file under `src/` and `tests/` starts with the lines `// Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>` and `// SPDX-License-Identifier: MIT`. Each file that matches a file of the original names that file. The exception is a fixture project that a test uses as data, which needs no header. A header would shift the fixture lines that tests and parity runs name. The exception covers each `.rs` file under `tools/dryer/parity/fixtures/`, for example the files under `parity/fixtures/rust/`, `parity/fixtures/rust-test-code/`, and `parity/fixtures/nested-rust/`.

## 7. Parity and bug fixes

The port copies the behavior of the original at one pinned commit. A parity runner runs the original and the port on each parity fixture and compares the results. The runner gets the original by a clone at the pinned commit and runs it with Python. The port fixes known bugs of the original and does not copy them. It also has five deliberate differences that are not bug fixes: DR-13 exits `70` when the worker thread does not start or panics, DR-15 leaves out Rust test code, DR-16 prints a warning for a file that it cannot read and goes on, DR-17 compares each named nested function as its own form, and DR-18 never pairs a form with a form that holds it.

- DR-PB-1: `tools/dryer/parity/upstream.toml` records the pinned commit of the original.
- DR-PB-2: A change of the pinned commit needs a new parity run.
- DR-PB-3: Each bug fix, and each other difference from the original, has an entry in `tools/dryer/parity/fixes.toml`. The entry gives the upstream issue or a description, the changed behavior, and the parity fixture that shows the difference. The runner stops a case whose original prints a traceback. In that case the entry may name an inline test project in place of a parity case, and it says why it has no parity case. An entry may also name an inline or test-only fixture for a difference that exists only in the structure of the port and that the original cannot show, such as a worker thread. The entry says why no parity case can show it.
- DR-PB-4: Each bug fix, and each other difference from the original, has a test that fails on the behavior of the original and passes on the port.
- DR-PB-5: A bug that comes from Python only needs no entry if the port cannot have it.
- DR-PB-6: Mads Madsen approves each entry in `tools/dryer/parity/fixes.toml`.
- DR-PB-7: A difference without an upstream issue or pull request, such as DR-15, goes in section 5.2 and not in section 5.1. Its `fixes.toml` entry names no upstream source. Its `upstream` field says that there is none. The exit code `70` of DR-13 is the one exception: its requirement stays in section 5, because DR-13 holds every exit code of the port in one place. Its entry in `fixes.toml` follows the other rules of this requirement.

## 8. Acceptance criteria

1. AC-1 (DR-2, DR-3, DR-4): `tools/dryer/parity/coverage.toml` maps every flag of the original and every row of the README table (DR-11) to at least one fixture run. For each entry, the original and the port give the same exit code and the same snapshot after both are parsed as EDN. A difference that `fixes.toml` lists does not count as a failure.
2. AC-2 (DR-5, DR-8): A parity fixture exists for each of the six languages. C# has its own fixtures, `csharp` and `nested-csharp`, with their sources stored as `.cs.txt` (AC-20).
3. AC-3 (DR-13): `dryer --format xml` exits `2`.
4. AC-4 (DR-7): On a fixture with a modified, a staged, and an untracked source file, the original and the port, both run with `--changed`, select the same files and write the same snapshot.
5. AC-5 (DR-10, DR-12): On a fixture with two forms that score 0.88, `dryer --threshold 0.8` reports the pair and `dryer --threshold 0.9` does not.
6. AC-6 (DR-2): A flag that the original rejects is also rejected by the port, with the same exit code.
7. AC-7 (DR-NFR-1): Two runs on each fixture write byte-identical snapshots.
8. AC-8 (Goal 3): All fixtures pass with the port on a host that has no Python installed. The expected results come from an earlier parity run.
9. AC-9 (DR-PB-4): Each entry in `fixes.toml` has a test that names the entry and passes on the port.
10. AC-10 (DR-NFR-2): On each parity fixture, the median wall-clock time of the port is lower than the median wall-clock time of the original, measured as DR-NFR-2 defines. `parity/run_parity.py --check-timing` checks this, with `--timing-runs` at 3 or more, and it runs in the named runner: the Ubuntu 22.04 x86_64 guest of `ci/linux-vm`. That guest runs in qemu with TCG and the defaults of `ci/linux-vm/vm.sh`, which are `VM_MEM=6G` and `VM_CPUS=6`. The guest is emulated, so the check measures the relation of the two medians and not absolute times.
11. AC-11 (DR-14): On a fixture with only `.jsx` source files and two forms that score 0.85, `dryer --threshold 0.8` reports the pair and does not print "No source files to analyze". A file `src/a.test.jsx` in the same fixture is not scanned. On the TypeScript fixture, the port writes the same snapshot as before the change. The output of `dryer --help` names JavaScript and lists the extensions `.js`, `.jsx`, `.mjs`, and `.cjs`.
12. AC-12 (DR-15): On the fixture `rust-test-code`, the functions sit only in a module with `#[cfg(test)]` that is not named `tests`. The original reports a pair there with `--threshold 0.6`. The port prints "No duplicate candidates found." for the same run. With `--threshold 0.8`, two similar functions in such a module give no pair, and the same two functions outside a test module give a pair. Tests show that the port leaves out a function in each of the four rules of DR-15. They also show that a `#[cfg(not(test))]` module, a `#[cfg(all(test, unix))]` module, a `#[tokio::test]` function, and a plain function next to a module named `tests` stay in the scan.
13. AC-13 (DR-16): With one source file that the port cannot read and two source files that hold a pair, the port exits `0`, prints the pair, and prints one warning that names the unreadable file on standard error. The original stops with a traceback and reports nothing.
14. AC-14 (DR-NFR-3): A check finds both Linux guest targets in the CI scripts. `ci/linux-vm/vm.sh` names the Ubuntu 22.04 images for arm64 and x86_64, and `ci/linux-vm/guest-test.sh` builds, tests, and runs clippy on each target. The default crate list of `ci/linux-vm/guest-test.sh` contains `dryer`. The log records a guest of each target that ran those three commands. No script builds the port on macOS, so Mads Madsen inspects the port on macOS 14 arm64.
15. AC-15 (DR-NFR-4): A check finds the line `cargo install --locked --git https://github.com/madsmadsen/lagom-mode-skill dryer` in `tools/dryer/README.md`. No check runs the install, because the build fetches a grammar from Git. Mads Madsen inspects the install on a clean host and records the command and its result in the log.
16. AC-16 (DR-NFR-5): `tools/dryer/LICENSE` is the MIT License text with the copyright line of Mads Madsen and names Robert C. Martin and the BSD Zero Clause License. The license holds the MIT permission sentence `Permission is hereby granted` and the BSD Zero Clause credit. A check finds the two header lines of DR-NFR-5 at the start of every `.rs` file under `src/` and `tests/`. A check also finds, in the third line of each file under `src/` that matches a file of the original, the path of a `.py` file of the original. The check leaves out the fixture projects under `parity/fixtures/rust/` and `parity/fixtures/rust-test-code/`. The check does not open the original, because the CI run has no checkout of it.
17. AC-17 (DR-17): For each of the six languages, a parity fixture holds one outer function, one named function inside it, one unnamed function inside it that has a similar body, and one other function in a second file. The original prints "No duplicate candidates found." on each fixture with `--threshold 0.6`. The port prints one pair, the named nested function and the other function, and no pair for the unnamed function. Unit tests show each rule of DR-17: a `def` and a `def` two levels deep in Python, a `fn` item in a function and in a method in Rust, a function declaration, a function expression that a name binds, and a method of a class inside a function in JavaScript, an arrow function that a name binds in TypeScript, a generator declaration, an async generator, a generator expression that a name binds, and an arrow function that a class field binds in a JavaScript file, a method of a local class and of an anonymous class in Java, a `:=` literal, a `var` literal, a literal in a declaration of several names, and a list with comments in Go, and a blank name and a package-level literal that are not forms, and a `letfn` binding, a named `fn`, and a nested `defn` in Clojure. They also show that a lambda, a closure, a callback, a goroutine literal, a constructor, a `#(...)` form, and an anonymous `fn` are not forms. A test shows that a `fn` item in a Rust test function and in a test module is left out. For C#, the case `nested-csharp` shows the rule of DR-17 (AC-20).
18. AC-18 (DR-18): On the fixture `contained-python`, the original prints one pair, a method and the function that holds it, with score 0.87 at `--threshold 0.6`. The port prints "No duplicate candidates found." A test shows that no pair forms when one range lies inside the other, when the two ranges share their first line, and when they share their last line. It also shows that a pair forms when the ranges overlap in only a part of their lines, and when the two forms are in different files.
19. AC-19 (DR-19): A test normalizes a TypeScript function that holds the operator ??= and finds a ??= leaf. On the fixture `nullish-assign`, the port prints "No duplicate candidates found.", and the original prints the pair at score 1.00.
20. AC-20 (DR-20): On the fixture `csharp`, the port reports the pair of two C# methods at score 1.00, and the original prints "No source files to analyze." On the fixture `nested-csharp`, with the threshold of its case, the port reports the pair of a bound lambda and a method at score 0.61. Unit tests show each C# file rule, each C# form, the `obj` rule on C# files only, the literal of an interpolated string, the operator ??=, and a form in each preprocessor branch. The help text names C#.

## 9. Risks

| Risk | Effect | Mitigation |
| --- | --- | --- |
| The original changes often. | The port drifts from the original. | Pin one commit (DR-PB-1). Update on purpose only (DR-PB-2). |
| A tree-sitter grammar version in Rust differs from the one in Python. | Different parse trees give different fingerprints. | Pin the grammar versions. AC-1 detects a difference. |
| The Clojure reader in the original is custom Python code. | Edge cases of the reader are hard to copy. | The Clojure fixture covers reader conditionals, syntax-quote, and keyword calls. |
| Floats print in a different way in Rust and Python. | Snapshots differ in the last digits, for example `0.890909090909`. | AC-1 compares parsed EDN. The port copies the number format of the original. |

## 10. Dependencies

1. Rust stable toolchain and Cargo on the build host.
2. Git 2.30 or later on each host that runs `--changed`.
3. For parity runs only: Python and the original at the pinned commit.

## 11. Open questions

None.
