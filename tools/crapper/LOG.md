# crapper port: log of actions and reasons

Orchestrated by `CrapperOrchestrator`. Every Rust file was written by an implementer agent (`implementer`, about 30 tasks in all). The orchestrator only wrote Cargo.toml, README, LICENSE, .gitignore, parity/upstream.toml and this log, and ran every build, test, format and lint step once per phase.

## Route label compatibility and pending nested-function entry (CR-28)

- Applied the patch `/tmp/crapper-nested-python.patch` (Python nested functions) on commit 29c3a57. The patch named the new requirement CR-27 and the new criterion AC-38. Both IDs were taken, so the port uses CR-28 and AC-39.
- Route labels are assigned before lexical names, so a route handler keeps its historical label in both declaration orders. The patch has three CR-22 collision tests for this.
- Added the fixture `python-nested-functions` and the entry `python-nested-functions` in `parity/fixes.toml`. The entry has no `approved_by` and stays pending until Mads Madsen approves it. AC-24 refuses the entry until then.

## Nested functions in Rust (CR-29)

- Context: Mads Madsen asked for one contract in every language and tool. A named function declared in a function body is its own entry. Its name lists the enclosing functions and types. Its decision points leave the enclosing function. A repeated name gets `#2`, `#3`. This unit does Rust. The other languages follow in CR-30 to CR-33.
- Wrote the failing tests first in `src/languages/rust.rs`. They failed on their assertions: for example the left side held `("demo", "outer", 2)` and no `outer.inner` row, and `cr_29_a_nested_fn_has_its_own_lines_and_the_outer_range_still_holds_them` found two rows where it expected six.
- Changed `src/languages/rust.rs`: `record_function` now takes the nested `fn` item of a function body as an entry. `lexical_name` joins the names of the enclosing functions, `impl` types, and traits. `claim` gives the `#N` suffix. `function_complexity` skips the `fn` items that sit in a block, so their decisions leave the enclosing function. A function that no function encloses (a `const` block) and a function nested in test code (CR-25) are not entries. Reason: the contract in the task, and CR-25 still applies.
- Updated the existing unit test `cr_8_cr_11_functions_methods_and_skipped_tests`, because `outer` is now CC 1 and `outer.inner` is its own row.
- Added the fixture `rust-nested-functions`, the run `fix-rust-nested-functions`, the entry `rust-nested-functions` in `parity/fixes.toml` (no `approved_by`), the test `fix_rust_nested_functions_makes_nested_fn_items_their_own_entries`, PRD CR-29 and AC-40.
- Recorded `parity/recorded/fix-rust-nested-functions/` with the port before the change (`/tmp/crapper-base-nested`, built from commit 4beb7cd). Caveat as for CR-27: the original could not run here, so the recording is not the output of the original. That the original leaves a nested function inside comes from its code and from the task. [INFERENCE]

## Nested functions in Go (CR-33)

- Wrote the failing tests first in `src/languages/golang.rs` (four tests). They failed on their assertions: for example `[("sample", "Outer", 7, 3, 27)]` where the test expected `Outer` CC 4 plus the rows `Outer.check` and `Outer.each`.
- Changed `src/languages/golang.rs`: a `func_literal` that `bound_name` finds in a `:=` or `var` declaration is an entry when a function declaration or method encloses it. `lexical_name` joins the segments of the enclosing function, method (receiver type, then method name), and bound literals. `function_complexity` skips such literals. `claim` gives `#N`. Goroutine and callback literals have no bound name, so they stay inside. Reason: the contract.
- Chose: the line range of the entry is the range of the `func_literal` node, not of the declaration statement.
- Added the fixture `go-nested-functions`, the run `fix-go-nested-functions`, the entry `go-nested-functions` in `parity/fixes.toml` (no `approved_by`), the test `fix_go_nested_functions_makes_bound_function_literals_their_own_entries`, PRD CR-33 and AC-44, and the README line. The fixture keeps its source as `calc/calc.go.txt` and the run renames it.
- Recorded `parity/recorded/fix-go-nested-functions/` with the port before the change. Same caveat as CR-29: it is not the output of the original. [INFERENCE]

## Nested functions in TypeScript and JavaScript (CR-30)

- Wrote the failing tests first in `src/languages/typescript.rs`: six new `cr_30_*` tests and the changed expectations of three old tests. They failed on their assertions: for example `[("demo.box", "outer", 8)]` where the test expected `outer` CC 5 and three nested rows.
- Changed `src/languages/typescript.rs`: `nested_name` finds a `function_declaration`, or an `arrow_function` or `function_expression` that a `variable_declarator` binds, with a function around it and at least one named item (function, method, class, name-bound function value) in its chain. `append_nested` gives it an entry with a `claim`ed dotted name. `complexity_of` skips these nodes, so their decisions leave the enclosing function and the route callbacks. Reason: the contract.
- Chose: only a declarator-bound arrow or function expression is nested (not a class field, not an object method). A function declared in an anonymous callback takes the names of the named items around the callback. With no named item around it, it stays inside. Route labels cannot equal a dotted name, so route labels and lexical names use separate suffix sets. The entry line range of a bound function is the declarator, as for a top-level `const f = () => ...`.
- Updated the expectations of `cr_8_cr_11_function_class_method_and_arrow_are_separate_entries`, `cr_11_a_callback_bound_to_a_name_is_not_a_route`, and `cr_21_shapes_inside_a_function_stay_inside_it`: a function declaration or a `var`/`const` function inside a function is now an entry.
- Added the fixture `ts-nested-functions` (a `.ts` and a `.js` file kept as `.txt`), the run `fix-ts-nested-functions`, the entry `ts-nested-functions` in `parity/fixes.toml` (no `approved_by`), the test `fix_ts_nested_functions_makes_named_nested_functions_their_own_entries`, PRD CR-30 and AC-41, and the README line.
- Recorded `parity/recorded/fix-ts-nested-functions/` with the port before the change. Same caveat as CR-29. [INFERENCE]

## Nested functions in Java (CR-32)

- Wrote the failing tests first in `src/languages/java.rs` (six new `cr_32_*` tests and one changed test) and in `src/coverage/mod.rs`. They failed on their assertions: for example `["f"]` where the test expected `["f", "f.<anon>.g"]`. The coverage test failed with `None` where it expected `Some(100.0)`. I wrote the coverage test and its code together first, then put the old code back and saw it fail for that reason, then restored the new code.
- Changed `src/languages/java.rs`: a `method_declaration` with a method or constructor around it is a nested entry (`nesting`, `nested_function`). Its namespace is the member type chain above the outermost method or constructor. Its name lists the method, constructor, local class, and `<anon>` parts below that, then its own name, with `claim` for `#N`. A method that only a lambda encloses (a lambda in a field) is still no entry. Reason: the contract and the old rule for lambdas.
- Chose: the name uses `<anon>` for an anonymous class and the constructor name (the class name) for a constructor. Annotation decision points are not moved: a nested method keeps the decisions of its own annotations. Java annotation values cannot hold a realistic decision, so the rule has no visible effect. [INFERENCE]
- Chose: `jacoco_class` is the javac binary name (`pkg.Outer$1Local`, `pkg.Outer$1`) when the rule is exact. The number counts the classes of the same name with the same directly enclosing class before it in source order (javac `Check.localClassName`). The rule is not exact when the file has a lambda, a diamond anonymous class, or an enum constant body (javac can number in another order), or when an anonymous class or a local type surrounds the outermost method. Then the field is None. [INFERENCE: from the javac source rule, not from a javac run]
- Changed `src/coverage/mod.rs`: the JaCoCo lookup takes the bare method name (after the last dot, without `#N`) and, for a nested entry, only its own `jacoco_class`. Reason: JaCoCo knows the method as `tick` in `Board$1Local`. Without this change a nested row would find nothing, and an entry with no class would take the coverage of a member method of the same bare name.
- Updated the doc comment of `java.rs` and the test `cr_11_anonymous_class_methods_do_not_raise_the_complexity_of_the_method_around_them`.
- Added the fixture `java-nested-functions` (source kept as `Board.java.txt`), the run `fix-java-nested-functions`, the entry `java-nested-functions` in `parity/fixes.toml` (no `approved_by`), the test `fix_java_nested_functions_makes_local_and_anonymous_class_methods_their_own_entries`, PRD CR-32 and AC-43, and the README line. Recorded `parity/recorded/fix-java-nested-functions/` with the port before the change. Same caveat as CR-29. [INFERENCE]

## Nested functions in Clojure (CR-31)

- Wrote the failing tests first in `src/languages/clojure.rs` (five `cr_31_*` tests). I added the field `nested` to `Found` and to each `Found` literal of the old tests first, so the tests compiled. They failed because the reader gave only the top-level row.
- Changed `src/languages/clojure.rs`: `entries_of` reads the nested functions of each top-level `defn` from the text with strings and comments blanked (`nested_spans`): a `letfn` binding, a named `(fn name [...])`, and an inner `(defn name ...)`. A list that starts after `'` or a backquote holds none. `score` replaces each direct nested function by one atom (`0`) before it counts the decisions, so the clause count of a `cond` around it does not change. `dotted_names` joins the names. `functions_in_source` gives `#N` with `claim`. Reason: the contract. The reader still does not read EDN.
- Chose: the entry lines of a `letfn` binding are the lines of the binding list. A `letfn` or `fn` at the top level (outside a `defn`) is no entry.
- Added the fixture `clojure-nested-functions` (source kept as `core.clj.txt`), the run `fix-clojure-nested-functions`, the entry `clojure-nested-functions` in `parity/fixes.toml` (no `approved_by`), the test `fix_clojure_nested_functions_makes_letfn_bindings_and_named_fn_forms_their_own_entries`, PRD CR-31 and AC-42, and the README line. Recorded `parity/recorded/fix-clojure-nested-functions/` with the port before the change. Same caveat as CR-29. [INFERENCE]

## Gates for the nested-function entries (CR-29 to CR-33)

- Scratch copy `/tmp/gate-crapper` (not the repo): the entries of `parity/fixes.toml` got `approved_by` there only, so `ac_24` passes in the copy and `cargo llvm-cov` and the mutator baselines can run. `src/coverage/` was renamed to `src/cover/` with a `#[path]` line in the copy, because the mutator does not link a directory named `coverage` into its workers (same workaround as in section "Mutation gate" above). `git init` in the copy.
- Crapper gate (`--threshold 10 --lines <lines of git diff -U0 4beb7cd HEAD>`): `golang.rs` `function_entry` was CC 11 at first (CRAP 11.0). Split it into `identity` and `function_entry` (CC 9 and lower). All files then exit 0. Worst functions: `functions_in_source` in `typescript.rs` 10.0, `nested_name` 9.0, `identity` in `golang.rs` 9.0, `record_function` in `rust.rs` 8.0.
- Dryer gate (`dryer --threshold 0.8` on the seven changed `.rs` files): no candidates.
- Mutator gate (`--max-workers 2`, one snapshot delete before each run): `rust.rs` 8 killed, `typescript.rs` 5 killed, `golang.rs` 8 killed, `coverage/mod.rs` 3 killed, all with 0 survivors and 0 uncovered. `java.rs` had one survivor in `in_source_order` (`&&` to `||` in the diamond check). The check had a redundant kind test, so I removed it and added `cr_32_explicit_type_arguments_keep_the_jacoco_class`. Then 25 killed, 0 survivors. `clojure.rs` had 11 survivors. Several were equivalent constants (`resume = 1`, `lo = 0`, the blank width). I restructured: the form itself is the first span, so the span code holds no start constant, `nested_spans` uses a `while` loop, `direct_spans` compares the start only, and `score` pushes `"0 "`. I added `cr_31_adjacent_nested_functions_are_siblings`, `cr_31_letfn_bindings_keep_source_order_and_quotes_hide_inner_functions`, and `cr_31_the_first_nested_function_can_repeat_a_name`. The run with `--max-workers 2` failed its baseline on a `git commit` setup of `ac_5`, so the final Clojure run used `--max-workers 1`: 24 killed, 0 survivors, 0 uncovered.
- Known failing test: `ac_24_fixes_entries_approved` in the repo, by design. Six entries have no `approved_by` (`python-nested-functions`, `rust-nested-functions`, `ts-nested-functions`, `clojure-nested-functions`, `java-nested-functions`, `go-nested-functions`).

## Method (ub-mode)

1. Make it work: data shape first (`Function`, `Entry`), tests ported from the Python tests before code, smallest change.
2. Make it right: behaviour tests with CR/AC IDs, crapper gate (CRAP < 10), dryer gate (< 0.8), mutator gate, kill survivors.
3. Practice: this log, small ordered commits that say why, what, proof.

## Actions and reasons

| Step | Action | Reason |
| --- | --- | --- |
| 1 | Read the skill, `docs/PRD.md`, `docs/prd/crapper.md`. | Rules and IDs. |
| 2 | Cloned `unclebob/crapper` to `/tmp/crapper-work/upstream`. HEAD is `6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d`. | Pin the original (CR-PB-1). |
| 3 | Installed the original in a venv (Python 3.12, tree-sitter 0.26.1, tree-sitter-language-pack 1.25.0). Its own tests: 145 pass, 1 fails because `bb` is not installed. | The original works as a gate and parity oracle. No need to hand-apply thresholds. |
| 4 | Chose crates: tree-sitter 0.25 with per-language grammars (java 0.23, go 0.25, typescript 0.23, javascript 0.25, rust 0.24, python 0.25), roxmltree, regex, serde_json. Dev: tempfile, toml. | CR-9. Static grammars need no run-time download. |
| 5 | Wrote `/tmp/crapper-work/CONTEXT.md`: module contract, header rule (CR-NFR-5), test-naming rule. | One shared contract so 9 implementers could work in parallel. |
| 6 | Batch 1 (9 implementers): core (model, crap, metrics, report), discover/analyze/lib/main, cli, language base (ts helpers, java, go), rust+python, typescript, clojure, coverage, runners. | Independent files, one owner each. |
| 7 | The runners implementer stalled (3 requests in 8 minutes). Killed it, split into three units (mod, typescript, rust+python) with a fixed contract. | Smaller units finish. |
| 8 | The coverage implementer wrote to `<repo>/src/coverage/` (wrong root). Moved the files into `crapper/src/coverage/`. | Stay inside the tool directory. |
| 9 | First build in a scratch copy found 4 compile errors (roxmltree lifetime, a missing `is_empty`, two temporary borrows in tests). Dispatched one fix-up. | One compile loop per phase. |
| 10 | Fixtures and parity runner written by two more implementers (`parity/`). Recorded the original's output for 29 runs. | AC-1, AC-2, AC-8, AC-16, AC-25, CR-PB-*. |
| 11 | Ran `parity/run.py`: 33 runs, 29 pass, 4 skip, 0 diffs. | Language readers matched the original on the first run. |
| 12 | Extra differential runs (not in the repo): original vs port with `--no-coverage` on tokio (3395 lines of EDN), syn, clap_builder, npm (JS), upstream's own Python, crap4clj, crap4java, crap4go, uml-viewer, concurrent-ruby Java. All identical. | The fixtures are small. Real code finds reader differences. |
| 13 | Added replay tests (`tests/recorded.rs`) and meta tests (`tests/meta.rs`). `flags-root` exposed that both the runner and the replay read `.metrics` under cwd, not under `--root`. Fixed both. | AC-11, AC-20..24. |
| 14 | MISTAKE: ran the original crapper inside the crate directory. It deleted stored coverage reports in the Go, Java and Clojure fixtures (its default clean step) and tried a `pip install` into user Python. Recreated the three reports from the recorded output (verified against the original in scratch copies) and moved all later gate runs to a scratch copy (`/tmp/gate`). | Never run a coverage-cleaning tool on the fixtures in place. |
| 15 | Live install checks (AC-6, AC-7). Rust: no `cargo-llvm-cov` on PATH, port printed `Installing cargo-llvm-cov` and the install command on stderr, installed it, and wrote coverage (66.7% for `classify`). Vitest: port installed `@vitest/coverage-v8@2.1.9` with `npm install --no-save --no-package-lock`, `package.json` unchanged. Python: port installed `coverage` and `pytest` into the project `.venv`. | CR-14, CR-15. |
| 16 | Timing: median of 5 runs, `--use-existing-coverage`, macOS arm64: original about 0.17 s, port about 0.006 s on all six fixtures. | AC-17 (macOS only). |
| 17 | Compared stdout, stderr and exit code for 14 flag cases. Found one Python-only difference: `--threshold 1_0` (Python `float` accepts underscores). Copied the Python rule into `python_float` instead of adding a `fixes.toml` entry. | Drop-in behaviour needs no approval when the port matches. |
| 18 | Crapper gate (original, on a scratch copy, `-s src`, real `cargo llvm-cov`): 11 functions at CRAP 12-72 (all `cover_*` in `runners`, 0% covered). Dispatched 3 refactors: inject an executor, split, test with a recording executor. | ub-mode: CRAP < 10. |
| 19 | Dryer gate (original): 3 pairs at 1.00, 1.00, 0.91. Dispatched one refactor (shared `ts::ancestor_names`, `ts::resolve`, `format_optional`, `begin_form`). Dryer now reports none. | ub-mode: dryer < 0.8. |
| 20 | Mutator gate: see section below. | ub-mode. |

## Gate results

- `cargo build --release`, `cargo test`, `cargo clippy --all-targets`, `cargo fmt`: clean.
- Crapper (original) on `src`: no function with CRAP >= 10 after step 18.
- Dryer (original) on `src`: `No duplicate candidates found.`
- Parity runner: 33 runs, 33 pass, 0 skipped, 0 diffs (live `cr13-*` runs: see Live parity runs).

## Mutation gate

Tool: the original mutator at its HEAD, run per file in scratch copies under /tmp (never in `crapper/`), `--no-coverage --mutate-all --timeout-factor 30`, several copies in parallel.

Workarounds for the original mutator (not port bugs): `src/coverage/` is not copied into its workers, so in the scratch copy only it is renamed (`src/cover` + `#[path]`); timeouts count as KILLED, so the timeout factor is raised so compile time does not hide survivors; the test command skips the git-setup replay tests (`ac_4`, `ac_5`) that fail inside a worker, except for `cli.rs` which runs `--test cli`.

Round results (survivors found -> killed):

| File | Found | Result |
| --- | --- | --- |
| `crap.rs`, `golang.rs`, `java.rs`, `metrics.rs` | 0 | clean |
| `cli.rs` | 7 + 4 + 2 | killed (tests for `--changed` filters, exit codes, git failure, unwritable `.metrics`, `--coverage-command` status) |
| `discover.rs`, `report.rs` | 5 | killed or made equivalent |
| `languages/python.rs` | 5 | killed or made equivalent |
| `languages/rust.rs`, `typescript.rs` | 14 | killed or made equivalent |
| `runners/*` | 22 | killed (pure warning helpers, injected executor); equivalent literals removed |
| `coverage/*` | 15 | killed; redundant clause and DOCTYPE regex removed |
| `languages/clojure.rs` | 25 | killed or made equivalent (17 new tests, 6 dead helpers removed) |
| `languages/ts.rs` | 0 | clean |

Total survivors found across rounds: about 112. All were killed with a behaviour test or removed as equivalent code.

### Gate closure (re-mutation of every file after the fixes)

Same tool and flags as above, one scratch copy per group under /tmp, at most 4 runs at once. Test command: `cargo test -- --skip ac_4_ --skip ac_5_` (`cargo test --lib --test cli` for `cli.rs`), `ulimit -t 120`, git `commit.gpgsign` forced off through `GIT_CONFIG_*` env.

| Step | Action | Reason |
| --- | --- | --- |
| G1 | `tests/cli.rs` `git` helper now passes `-c commit.gpgsign=false`. | `git commit` in the test repos failed once in a few runs because the user's global config signs commits (flaky red test). |
| G2 | Re-mutated `cli.rs` (52 sites), `discover.rs` (21), `report.rs` (1), `analyze.rs` (0), `languages/python.rs` (11), `rust.rs` (25), `typescript.rs` (44), `coverage/formats.rs` (49), `coverage/mod.rs` (7), `coverage/paths.rs` (46), `runners/mod.rs` (23), `runners/rustpy.rs` (38), `runners/typescript_cov.rs` (20). | Every fixed file was never re-mutated. Result: 0 survivors in all of them. |
| G3 | Re-mutated `languages/clojure.rs`: 94 sites, 1 survivor (`blank_span` `end - start` -> `end + start`: no test compared the blanked text exactly). | Added exact-output tests for `without_strings_and_comments`. |
| G4 | Found the runaway mutant. Diagnostic test script: build under `ulimit -t 120`, run tests under `ulimit -t 15`, and log the mutated diff when the test binary dies with a signal. 12 mutants hung (`string_end` `start + 2 + offset` -> `start - 2 + offset` is the one that spun with no memory growth: `string_end` returns `start`, so `without_strings_and_comments` never advances; others: l.68/69/84/111 `skip_while` operators, l.146 and l.460 `index += 1` -> `+= 0`, l.171, l.217, l.360, l.370). | A hang is only "killed" by the mutator timeout. |
| G5 | Replaced the five hand-advanced `while`/`loop` scans (`balanced_end`, `without_strings_and_comments`/`blank_or_copy` (now `Option<usize>`), `extract_top_level_defns`, `skip_ignorable`, `skip_leading_metadata`) by bounded `for` loops with a `resume` index; deleted `skip_space_and_comment`. 9 new `cr_11_*` tests with exact values. | A wrong skip index now gives wrong output (fast assertion failure), never an endless loop. Behaviour on valid input is identical. |
| G6 | Re-ran `clojure.rs`: 1 survivor (`0..form.len()` bound -> `1..`), fixed with `for _ in form`. Final: 95 killed, 0 survived, no hung mutant (hang detector found none). | Equivalent bound removed, not kept. |

### Live parity runs (clj, mvn, go, java installed)

Parity runner on a scratch copy (`/tmp/par2`, `/tmp/par3`), release binary, original from the pinned venv, `coverage` and `pytest` from a scratch venv on PATH, one run at a time with `timeout`.

| Run | Result | Cause / action |
| --- | --- | --- |
| `cr13-python` | pass | |
| `cr13-java` (mvn) | pass | |
| `cr13-clojure` (clj) | pass | |
| `cr13-go` | diff in stdout | Only the `go test` wall time (`0.261s` vs `0.264s`) in the `ok <pkg> <time> coverage: ...` line. Same coverage (22.2%), same table, same snapshot. Test-runner noise, not a port or original bug: `parity/run.py` `normalize` now replaces the tab-delimited elapsed time by `<TIME>` (`parity/test_normalize.py`, CR-PB-3 area). No `fixes.toml` entry, no `src` change, so no re-mutation. |

Full run after the fix: 33 runs, 33 pass, 0 skip, 0 diffs; `parity/last-run.toml` rewritten (`skipped = []`). No candidate `fixes.toml` entry found. `cargo test` 321 pass, clippy clean.

Files with no mutation sites: `lib.rs`, `main.rs`, `model.rs`, `languages/mod.rs`. `crap.rs`, `golang.rs`, `java.rs`, `ts.rs`, `metrics.rs` were already clean and were not changed.

Final: every `src` file has 0 survivors. `cargo test`: 321 pass. `cargo clippy --all-targets`: clean. `parity/run.py` (scratch copy, release binary): 33 runs, 29 pass, 4 skip (`clj`, `mvn`, `go`), 0 diffs. The 4 skips were closed later, see Live parity runs.

Lint: `cargo clippy --all-targets` reports no issues (fixed `cloned_ref_to_slice_refs` in `rustpy.rs` and `unnecessary_map_or` in `clojure.rs`).

## Differences from the original and decisions of Mads Madsen

- Until the upstream-fix work (section "Upstream fixes CR-18 to CR-24"), `parity/fixes.toml` had no entries. The owner decided two points (next section). Both make the port equal to the original, so neither needed an entry. Now it has seven entries, all unapproved.
- Still open (not copied, decision for Mads Madsen): `float()` in `--threshold` and `int()` in Go and JaCoCo numbers accept non-ASCII digits in Python; the port accepts ASCII only. The other open items are in the list at the end of the next section.

## Owner decisions: CR-10 and crash behavior (CR-3, AC-26)

Orchestrated by `CrapperDecisions`. 19 `implementer` tasks (never more than 2 at once). The orchestrator ran every build, test, clippy, fmt, fuzz and gate step.

### Item 1: CR-10 and AC-25 say 0.0, not nil

Decision: the original is right. A function that the coverage report does not mention gets `:coverage 0.0` and `:crap` for coverage 0. The port already did this. `docs/prd/crapper.md` (CR-10, AC-25) now says 0.0, and nil stays for `--no-coverage`. New test `cr_10_ac_25_function_missing_from_the_report_scores_coverage_0_0` (tests/cli.rs) names CR-10 and AC-25 and asserts the whole snapshot for a function the report does not mention. The open question is removed from this log. No [ASSUMPTION] label depended on it. Commit 9d61a8f.

### Item 2: crash behavior, original vs port

Decision: the port behaves like the original. Exit code 1, nothing on stdout, no snapshot, one line on stderr (the text need not match the Python traceback). Reproduced against the pinned original (`6fd92c4`, scratch venv `/tmp/orig-venv`, Python 3.12.16, tree-sitter 0.26.1, tree-sitter-language-pack 1.25.0, run in scratch copies under /tmp). In every row the original wrote 0 bytes on stdout and wrote no `.metrics/crap.edn`.

| Case | Original: exit, last stderr line | Port before | Port now |
| --- | --- | --- | --- |
| Broken symlink `src/broken.py` -> `/nonexistent/missing.py` | 1, `FileNotFoundError: [Errno 2] No such file or directory: '/nonexistent/missing.py'` | 101 (panic) | 1 |
| Source file with mode 000 | 1, `PermissionError: [Errno 13] Permission denied: '<root>/src/secret.py'` | 101 | 1 |
| Symlink loop `src/loop.py` -> `loop.py` | 1, `RuntimeError: Symlink loop from '<root>/src/loop.py'` | 101 | 1 |
| Go profile line with 2 fields | 1, `ValueError: invalid coverage segment on line 2: 'foo.go:1.1,2.2 1'` | 101 | 1 |
| Go profile, start line `a.1` | 1, `ValueError: invalid literal for int() with base 10: 'a'` | 101 | 1 |
| Go profile block without a comma | 1, `ValueError: not enough values to unpack (expected 2, got 1)` | 101 | 1 |
| Go profile line without a colon | 1, `ValueError: invalid coverage segment on line 2: 'foo.go 1 1'` | 101 | 1 |
| Go profile statements `x` | 1, `ValueError: invalid literal for int() with base 10: 'x'` | 101 | 1 |
| JaCoCo XML unclosed tag | 1, `xml.etree.ElementTree.ParseError: unclosed token: line 1, column 8` | 101 | 1 |
| JaCoCo counter `missed="x"` | 1, `ValueError: invalid literal for int() with base 10: 'x'` | 101 | 1 |
| JaCoCo `standalone="yeses"` in the XML declaration | 1, `ParseError: XML declaration not well-formed` | 0 (accepted) | 1 |
| Report without read permission (lcov.info, coverage.out, jacoco.xml, Cloverage .html) | 1, `PermissionError: [Errno 13] Permission denied: '<root>/coverage/lcov.info'` | 0 (ignored the file) | 1 |
| Source symlinked from outside the root, package marker (pyproject.toml) outside the root, no flags | 1, `ValueError: '<ext>' is not in the subpath of '<root>'` (before any tool starts) | 101 | 1 |

Cases where the original does NOT crash (exit 0) and the port did not match, now equal: Go numbers and JaCoCo numbers with a sign, underscores between digits (`1_0`, `0_4`) or more than 64 bits (port before: exit 1 or an overflow risk); a garbage or lowercase DOCTYPE in the JaCoCo XML (port before: exit 1). Same in both from the start: a JaCoCo `line="zz"` (read as 0); a broken symlink whose target has no source extension (skipped).

How: every fallible reader returns `Result<_, String>` up to `cli::analyze`, which prints the message through one `fail()` helper and returns 1. New `src/pynum.rs` holds `python_float` (moved) and `python_int` (sign, underscores between digits, magnitude clamped at i64::MAX). `parse_jacoco_index` removes DOCTYPE text with the original's regex and checks the XML declaration. Order of work, as in the original: coverage reports first (Go, JaCoCo, LCOV, forms), then source files.

Parity: 16 new runs in `parity/coverage.toml` (`crash-*` x 12, `lenient-*` x 4) with the original's recorded exit code and stdout, compared by `parity/run.py` (exit code, stdout, snapshot) and replayed offline by `tests/recorded.rs` (`ac_26_crashes_exit_1_like_the_recorded_original`, AC-8 group for `lenient-*`). Each fixture state is built by `setup` shell commands in the copy (symlinks, `chmod 000`, report files), so nothing odd is checked in.

Commits (all red tests first, then code): 1112a57 (source files), 6fc8f33 (Go profile, JaCoCo XML, unreadable report), 92af57e (Python int rules), aa762e3 (package outside root, report directory errors), ab23eef (JaCoCo DOCTYPE and XML declaration).

### Other panic paths (audit)

Method: read every `unwrap`, `expect`, `panic!`, index and slice in non-test code; then differential fuzzing against the original (random edits of the fixture sources and reports, both tools run in scratch copies): 4150 mutated sources (all six languages), 2100 mutated report sets of all four formats, 2100 mutated JaCoCo XML files, 900 mutated Go profiles.

Fixed (reachable from a file or a report): `analyze::read_source` panic; `coverage::merge_go` and `merge_jacoco` panics; `read_text` ignoring an unreadable report; `runners::coverage_report` `expect` (source outside the root); `rustpy::make_report_dir` and `remove_if_present` panics; possible i64 overflow in `span_totals`, `go_percent`, `method_percent` and `jacoco_percent` (made safe together with the Python int clamp).

Checked, not reachable from input, left as is: `ts::node_text` (source is lossy UTF-8, tree-sitter offsets sit on character boundaries); `golang::package_namespace` (absolute path has a parent, go.mod directory is an ancestor); `expect` on static regex patterns and on `crap.rs` number formatting; indexing in `languages/clojure.rs` (bounded loops since step G5). The fuzz found no panic in any source file.

Result of the fuzz after the fixes: no exit-code difference and no panic. Open differences (not fixed, decisions for Mads Madsen):

- About 1 in 100 mutated sources differ in output, all on invalid syntax where tree-sitter error recovery differs (for example a NUL byte inside a Rust file gives another tree). Not a crash.
- The XML parser of the port (roxmltree) accepts an invalid processing-instruction target that Python's expat rejects (2 of 1200 fuzzed JaCoCo reports). The port exits 0 where the original exits 1.
- Numbers above 2^63 - 1 in a Go profile or JaCoCo report are clamped; Python ints are unbounded. A sum of two such numbers can score differently from the original. This is a difference from the original that is not in `fixes.toml` (an entry needs approval, CR-PB-6). CR-12 in the PRD states the clamp.
- Live coverage run only: when creating or removing a report directory fails for Clojure, Java, Go and TypeScript (`attempt`, `prepare_report`), the port warns and goes on; the original raises (exit 1). Not reproduced here, no panic.
- Non-ASCII digits, see the section above.

### Results

`cargo test`: 375 pass. `cargo clippy --all-targets`: clean. `parity/run.py` (pinned original in a scratch venv, `clj`, `mvn`, `go`, `java`, `npm`, `cargo-llvm-cov` live): 49 runs, 49 pass, 0 skip, 0 diffs (33 earlier + 16 new); `last-run.toml` rewritten.

Mutation gate re-run on every touched `src` file (scratch copy of the committed tree, `ulimit -t 120`, 2 workers, at most 2 runs at once, process groups killed after each run, `pgrep` empty): `analyze.rs` 0 sites; `coverage/mod.rs` 7 killed, 0 survived; `coverage/formats.rs` 40 killed, 0 survived; `pynum.rs` 24 killed, 0 survived; `runners/mod.rs` 23 and `runners/rustpy.rs` 38 and `runners/typescript_cov.rs` 20 and `cli.rs` 38: all killed, 0 survived. No test-only code in `src`.

## Not reachable here (blockers)

- Mutation gate: closed (see Gate closure).
- AC-18 CI matrix: macOS arm64 and, in qemu guests, Ubuntu 22.04 arm64 and x86_64 are done (see Linux guests). macOS x86_64 is not available here. No CI file was written because CI lives outside `crapper/`.
- AC-17 on the named CI runner (Ubuntu 22.04 x86_64): measured in a qemu TCG guest (emulated, slow), see Linux guests. A real x86_64 runner is not available here.
- AC-19 `cargo install --git <repo>`: the private repository URL is unknown. `cargo install --path crapper` succeeded and the installed binary printed `--help` with exit 0.
- AC-22 CI check: `python3.12 parity/run.py --check-meta` and `tests/meta.rs` implement it; no CI job runs it.
- (closed) `cr13-clojure`, `cr13-java`, `cr13-go`, `cr13-python` now run live, see Live parity runs.
- (closed) AC-11 "host with no Python": `cargo test` ran on Ubuntu 22.04 guests with every Python interpreter removed, see Linux guests.
- `uml_viewer_commit` checks (AC-5 of the main PRD): no `fixes.toml` entry changes snapshot shape, so none is needed.

## Linux guests (arm64 and x86_64, Ubuntu 22.04, glibc 2.35)

Scripts: `ci/linux-vm/` (`vm.sh`, `guest-setup.sh`, `guest-test.sh`, `guest-timing.sh`, `guest-nopython.sh`). Official Ubuntu 22.04 cloud images, cloud-init, ssh.
arm64 guest: qemu with HVF (native speed). x86_64 guest: qemu with TCG (emulated, about 10 times slower). Nothing is shared with the guest: sources go in as a tar stream
(`git ls-files`, so no `target/`, no `.metrics`), and cargo builds in the guest's own disk. Rust 1.99.1 stable (rustup, minimal + clippy + rustfmt).

| Step | Action | Result |
| --- | --- | --- |
| L1 | First arm64 run. 6 tests in `tests/recorded.rs` failed. | Cause: my copy script excluded every directory called `target`, and the fixtures keep their stored coverage under `target/coverage/`. Not a crapper bug. The copy now uses `git ls-files`. |
| L2 | `cargo build --release`, `cargo test`, `cargo clippy --all-targets` on both architectures. | arm64: build ok, 321 tests pass, clippy 0 warnings. x86_64: build ok, 321 tests pass, clippy 0 warnings. |
| L3 | AC-11/AC-18: clone of each guest, `dpkg --purge` of all python3 packages, `which python3` and `command -v python` print nothing, no executable `python*` file on disk, fresh `target`. Same three commands. | arm64: 321 pass, clippy 0. x86_64: 321 pass, clippy 0. `tests/recorded.rs` (AC-11) passes with no Python on both. |
| L4 | AC-17 (CR-NFR-2): `parity/run.py --only <the six *-existing runs> --timing` with the pinned original (Python 3.12.16 from uv, tree-sitter 0.26.1, tree-sitter-language-pack 1.25.0), release port, median of 5. All six runs matched the original. | arm64 (native): original 0.027 to 0.039 s, port 0.001 to 0.002 s. x86_64 (TCG, emulated): original 0.335 to 0.498 s, port 0.015 to 0.023 s. The port is lower on all six fixtures on both. |

The x86_64 times are not comparable with a real Ubuntu 22.04 runner (both sides are slowed by the emulator, the ratio is about 20 to 30 times as on arm64). The AC-17 relation (port median lower than original median) holds in the guest; the absolute numbers say nothing about a real runner.

## Upstream fixes CR-18 to CR-24 (PRD commits 8f31773 and bc91fc4)

Orchestrated by `CrapperOrchestrator`. Implementer agents (`implementer`) wrote the production code, at most 3 at a time: TsInstall, TsShapes, PyRoutes, DoctypeRule, GitEnv, SplitAnalyze. The orchestrator wrote every test first, ran every build, test, clippy, fmt, and gate, and wrote the fixtures, the parity runner changes, and this log.

Read first: `git diff 4384d65 HEAD -- docs/prd/crapper.md`. The new items are CR-18 to CR-24 and AC-27 to AC-33. CR-3, CR-9, CR-12, and AC-26 were already met by commits 8465981 to 4384d65 and c97b1be. No parity or `upstream.toml` change is needed (CR-PB-1, pinned commit unchanged).

| Step | Action | Reason |
| --- | --- | --- |
| U1 | Fetched issue 20 and PRs 27, 30, 34 of the original (diffs). | The PRD says "copy the rules of PR 30" and names exact commands. The diffs give the order of flags (`--ignore-scripts` before the spec) and the Python reference for the route rules. |
| U2 | Wrote the red tests. Ran them. CR-24: `cr_24_jacoco_doctype_with_an_internal_subset_is_deleted` and `cr_24_ac_33_*` panicked at `expect("valid jacoco")` (the old regex left `]>` behind, the XML parser failed). CR-20: `cr_20_ac_29_*` failed because `--changed` read the decoy repository (no `untracked_fn` in stdout). CR-18/19/23: 7 tests failed (`left: [npm, install, --no-save, --no-package-lock, ...]` for pnpm, yarn, bun, packageManager, a lockfile not restored, and `@vitest/coverage-v8@file:../untrusted`). CR-21: 4 tests failed (`left: [plain, method]`, 2 of 7 entries). CR-22: 3 tests failed (`left: [build_router]` with CC 6, handlers had no entries). | TDD: see each test fail for the expected reason before the code. |
| U3 | Fixed a wrong expectation of my own: the guard test `cr_21_shapes_inside_a_function_stay_inside_it` expected CC 4 but a class inside a function is skipped by the counter (CC 3). | The test is a regression guard, not a new behavior. It passed before and after. |
| U4 | Briefed implementer agents (CR-18/19/23 in `typescript_cov.rs`, CR-21 in `typescript.rs`, CR-22 in `python.rs` and `ts.rs`, then CR-24 in `formats.rs` and CR-20 in `cli.rs`). `cargo fmt`, `cargo test` (394 pass), clippy clean. Five commits, one for each requirement group. | One owner for each file. |
| U5 | The old DOCTYPE tests used junk with a `[`. The CR-24 rule does not delete an unclosed `[`, so the original and the port differ there. Removed the `[` from the junk in `tests/cli.rs`, `coverage.toml` (`lenient-jacoco-doctype`), and the formats test. Added `cr_24_jacoco_doctype_with_an_unclosed_internal_subset_is_an_error`. | The PRD replaces the DOCTYPE rule (CR-24). The lenient parity run must stay a run where both agree. |
| U6 | Seven `fixes.toml` entries (`vitest-package-manager`, `vitest-npm-lockfile`, `vitest-untrusted-install`, `git-env`, `ts-shapes`, `python-routes`, `jacoco-doctype-subset`). None has `approved_by`. | CR-PB-3, CR-PB-6: only Mads Madsen approves. |
| U7 | Seven fixtures: `vitest-pnpm`, `vitest-npm-locked`, `vitest-untrusted`, `changed-git-env`, `ts-shapes`, `python-routes`, `jacoco-subset`. The three Vitest fixtures have stub package managers in `.stubs/` (shell scripts: npm, pnpm) and a stub `node_modules/.bin/vitest`. The stub npm fails the way the real npm fails (a tree made by pnpm, a `file:` spec, an install that would run scripts, `--no-package-lock` that ignores the lock). Real `pnpm` and `yarn` installs are not run in the repository tests. | A real install needs the network and changes with time. The stubs give a fixed, fast, offline result for both the original and the port. |
| U8 | Runs in `coverage.toml` can now have `env` (`NAME=VALUE`, `{project}` is the project path) and a fixture `.stubs` directory goes first on PATH. Changed `run.py`, `record_original.py`, and `tests/recorded.rs`. Runs with `fix` are not part of the offline replay of `tests/recorded.rs`. | The `git-env` fix needs `GIT_DIR`. The install fixes need stub tools. One mechanism for both. |
| U9 | Recorded the original for the seven `fix-*` runs with `record_original.py` (pinned original, tree-sitter 0.26.1, tree-sitter-language-pack 1.25.0). The original: `big` has 0.0% (pnpm), 40.0% (npm lock ignored), 0.0% (untrusted version), selects all files with `GIT_DIR` set, lists 2 TypeScript entries, lists `build_router` with CC 5 and no handlers, exits 1 on the internal subset. | CR-PB-4: a test must fail on the recorded output. |
| U10 | `tests/fixes.rs`: one test for each entry. Each test asserts a property that is false for the recorded original and true for the port. `tests/meta.rs`: `ac_24_fixes_entries_approved` is `#[ignore]` (it fails by design until Mads Madsen approves). New test `ac_24_fixes_entries_name_no_other_approver`. `python3.12 parity/run.py --check-meta` still fails on the 7 entries. | AGENTS.md: do not approve. `cargo test` must stay clean. The strict check is kept and is one flag away. |
| U11 | Gate: `crapper -s src --threshold 9.99` found `cli::analyze` at CC 10, CRAP 10.0. Split it into `scored_entries` and `report`. | Our own source must pass our own gate. |
| U12 | Mutation: `cli.rs:238` `code: 1` was uncovered (the line had no region in the LCOV). Added `GitError::new`, so the literal sits on a line with a region. Now 0 uncovered. | Cover the uncovered. |

### Decisions and open points

- `last-run.toml` is NOT rewritten. A full parity run now fails by design: the seven runs `fix-*` differ and no entry is approved (AC-24, AC-1). The file still says `pass` for the last full run at the pinned commit (49 runs, before the fix runs). AC-22 in CI stays green on that file. After Mads Madsen approves the entries, run `python3.12 parity/run.py` and the file is rewritten.
- CR-23 regex: Python `$` also matches before a trailing newline, so PR 27 accepts `4.1.11\n`. The port uses the Rust `$` (end of text only) and so rejects it. The PRD says "valid SemVer version". The test `cr_23_ac_32_a_version_that_is_not_semver_is_not_pinned` pins this.
- AC-26 says the port and the original give the same result for "odd DOCTYPE text", but CR-24 replaces the DOCTYPE rule of the original. They differ on a DOCTYPE with a `[` and no `]`, and on a DOCTYPE with an internal subset. Tracked by the entry `jacoco-doctype-subset`. The PRD should say that AC-26 means DOCTYPE text without `[`. Not changed (PRDs are read-only for this task).
- The CR-18 order for `packageManager` is pnpm, yarn, bun, as in PR 34. A lockfile or `node_modules/.pnpm` always wins over the field.
- The install notice (CR-15) still says "package.json and the lockfile are restored afterward". The command itself is on stderr from `run_shell` (`+ (cwd) pnpm add ...`), which is what AC-27 asks for.
- `yarn add --no-lockfile` and `bun add --no-save` flags are as the PRD states. The repository tests use stub tools, not live installs.



## 2026-11-11: License holder and credit (CR-NFR-5, AC-20)

- Mads Madsen chose: MIT, copyright Mads Madsen <mads@onmadsen.com>, credit "based on crapper by Robert C. Martin" in LICENSE and README.
- `LICENSE`: copyright line is now Mads Madsen. An acknowledgment paragraph names the original and its license.
- Every `.rs` file in `src/` and `tests/` and every parity `.py` script starts with `Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>` and `SPDX-License-Identifier: MIT`. The old per-file license credit to Robert C. Martin is gone. The reference to the matching upstream file stays, for the parity checks.
- `Cargo.toml` names the author. README names the copyright holder and the original. `tests/meta.rs` (AC-20) and `parity/run.py --check-meta` now require the two new header lines and the new LICENSE text. `--check-meta` reports only the seven unapproved `fixes.toml` entries.
- Proof: `cargo fmt --check` clean, `cargo clippy --all-targets` no issues, `cargo test` 401 passed, 1 ignored. Only comments, metadata and test checks changed, so the crapper, dryer and mutator gates were not rerun.

## 2026-11-12: moved to tools/crapper

- Moved the crate from `crapper/` to `tools/crapper/`. Reason: Mads Madsen asked for one `tools/` folder for the three ports. Paths in the crate are relative to the crate or to the runner file, so no code changed. Updated the docs that name the old path.
- Ran `cargo clean --profile dev`, then `cargo test`, `cargo clippy --all-targets`, and `cargo fmt --check`. Reason: the old test binaries kept the absolute path of the crate in `CARGO_BIN_EXE_crapper`, and cargo did not rebuild them after the move. All tests pass, with 0 clippy warnings.
- Rewrote `LICENSE` from the shared template: MIT, Mads Madsen as copyright holder, the acknowledgment of Robert C. Martin, and a thank-you line. Changed the install command in `README.md` to the new repository URL `https://github.com/madsmadsen/lagom-mode-skill`. Reason: Mads Madsen asked for one license form and the repository name `lagom-mode-skill`.
- Pre-publish privacy review: removed the home Gitea URL and the local home path from the whole history with `git filter-repo`, and removed the tracked `.pyc` files. Reason: the repository goes public on GitHub.
- Changed the license of this repository from 0BSD to MIT in every commit with `git filter-repo`: each `LICENSE` file, each SPDX header, each `Cargo.toml` `license` field, the crapper license test, and the license sentences in the PRDs, READMEs, and logs. Statements that the originals by Robert C. Martin use 0BSD stay. Reason: Mads Madsen chose MIT for the public release.

## 2026-11-15: Rust test code is left out (CR-25, AC-34)

Loop `lagom-mode/rust-test-code-crapper` in `/tmp/lagom-wt/crapper`, source branch `master`, base commit `9089d0ab413270e38cd9f5e0c46e2ffd1e1e32f`.

- Reason: the port skipped a Rust function only when an enclosing `mod` was named `tests`. A `#[cfg(test)] mod unit_tests` or a `#[test]` fn in a plain module was scored as production code. This is a difference from the original, so it has CR-25 in the PRD, the entry `rust-test-code` in `parity/fixes.toml` (not approved), and a test that fails on the recorded output of the original.
- `src/languages/rust.rs`: new `is_test_code` and `has_attribute`. `record_function` calls `is_test_code`. A function is test code when an enclosing mod is named `tests` or has `#[cfg(test)]`, or when the function has `#[test]` or `#[cfg(test)]` (the `attribute_item` siblings right before the item, spaces ignored). `cfg(all(test, ..))`, `cfg(not(test))` and `tokio::test` do not match. The attribute check sits in its own function so that every function stays at CRAP 10 or lower.
- Unit a (`#[cfg(test)] mod unit_tests`): the test failed because all four functions were reported (`["keep","b","helper","deep"]` instead of `["keep"]`: the module name `unit_tests` is not `tests`). Fixed with the module attribute check.
- Units b and c (`#[test]` fn in a plain module, `#[cfg(test)]` helper fn): the tests failed because `check`, `slow` and `helper`, `spaced`, `second` were reported. Fixed with the check on the attributes of the function itself.
- Units d and e (`#[cfg(not(test))]` and look-alike attributes stay production code, `mod tests` still skipped and its neighbor still reported): these tests pass at once, because they pin behavior that must not change. They guard the exact match of the attribute text.
- `tests/cli.rs` `cr_25_ac_34_rust_test_code_is_left_out_of_the_report`: end-to-end check on `--no-coverage`. It passes at once after units a to c.
- Parity: new fixture `parity/fixtures/rust-test-code`. It keeps its Rust source as `lib.rs.txt`, and the run copies it to `src/lib.rs` in its `setup`. Reason: with a real `src/lib.rs` the dryer gate found two similar sample functions, and the mutator gate ran the fixture as a crate and reported uncovered sites and survivors in the sample code. Run `fix-rust-test-code` in `coverage.toml`, original output recorded in `parity/recorded/fix-rust-test-code/` with the runner (`--record --only fix-rust-test-code` on a scratch copy in `/tmp`). The original reports all six functions except `named_tests`. `tests/fixes.rs` `fix_rust_test_code_leaves_out_cfg_test_modules_and_test_functions` asserts that the property is false for that record and true for the port.
- PRD: new CR-25 in section 5.2, AC-34, a note in CR-8 and in section 7.
- Unit gates (crate directory, uncommitted changes), all with the installed older builds: `crapper --changed --threshold 10` exit 0 (worst function `record_function`, CRAP 6.0, new `is_test_code` 4 and `has_attribute` 1 after 100% coverage). `dryer --changed --threshold 0.8` no candidates. `mutator --changed --max-workers 2` exit 0, 0 survivors, 0 uncovered (30 sites killed).
- Feature gates on the feature files: `crapper --threshold 10 src/languages/rust.rs` exit 0. `mutator --max-workers 2 src/languages/rust.rs` exit 0, 0 survivors, 0 uncovered. `dryer --threshold 0.8 src/languages/rust.rs` no candidates. `dryer` on `tests/cli.rs` and `tests/fixes.rs` also lists 45 and 6 pairs at 0.8 or higher. They are in the base commit as well (checked on a copy of both files at the base commit), and none of them contains the new tests (`cli.rs:239`, `fixes.rs:226`). The existing tests were not refactored, because that is outside this feature.
- Full parity run on a scratch copy under `/tmp` (`python3.12 parity/run.py`): 57 runs, 48 pass, 1 skip (`cr13-python`, the `coverage` tool is not installed here), 8 diffs. The 8 diffs are the 7 old fix runs and the new `fix-rust-test-code`, each without approval, so the run reports `fail` by design. `parity/last-run.toml` is not changed (same decision as for the earlier fix entries).
- Rebase: master moved from `9089d0ab413270e38cd9f5e0c46e2ffd1e1e32f` to `0820fbd14bbd4f5d034886b46fffc365b490b6fd` (the dryer loop, files under `tools/dryer` and `docs/prd/dryer.md` only). Ran `git rebase master` in the worktree without conflict. New base commit: `0820fbd14bbd4f5d034886b46fffc365b490b6fd`. Reran all tests and the feature gates (crapper exit 0, dryer no candidates, mutator exit 0 with 0 survivors and 0 uncovered) after the rebase.

## 2026-11-15: crapper --lines (CR-26, AC-35)

Loop `lagom-mode/crapper-lines` in `/tmp/lagom-wt/crapper-lines`, source branch `master`, base commit `ce9b9ff7685949d02ce28fadafe400eb9d3ed6f8`.

- Reason: a review session found that crapper scores every function in each file it gets. An old function that the change did not touch fails the gate (`crapper --changed --threshold 10` on this change reported `run_parity` with CRAP 110 in `parity/run.py`, a function that this change does not touch). `mutator --lines` already limits a run to the listed source lines. crapper needed an option for the same job: it takes the same line list and scores the functions that hold those lines. This is a difference from the original (it rejects `--lines` as an unknown option), so it has CR-26 and AC-35 in the PRD, the entry `lines-option` in `parity/fixes.toml` (not approved), the fixture `parity/fixtures/lines-option`, and a test that fails on the recorded output of the original.
- Red tests first (`tests/cli.rs`, 7 tests named `cr_26_ac_35_*`). All 7 failed with `Unknown option: --lines` and exit code 1, because the option did not exist.
- `src/cli.rs`: `Options.lines`, `parse_lines` (positive whole numbers, Python `int()` rules from `pynum`, empty items skipped, a number above `u32::MAX` becomes `u32::MAX`), help text for `--lines`. `src/analyze.rs`: `holds_a_line` and a `lines` argument of `analyze_files`. The filter runs before the entry is made, so the report, the snapshot, and the `--threshold` status all see only the scored functions. Coverage still runs for all files (the option does not change how coverage runs). A function holds a line from its first to its last line, so the lines of an inner function also belong to the outer function. The 7 tests passed after the change. Unit tests for `parse_lines` (3) and `holds_a_line` (1) pin the edge cases.
- Parity: the new run `fix-lines-option` in `coverage.toml` runs `--no-coverage --lines 9` on the fixture. The fixture keeps its Python source as `app.py.txt` and the run renames it to `app.py` in its `setup`, because a real `app.py` in the repository is scored by `crapper --changed` and has `choose` at CRAP 12. I recorded the original with a scratch venv in `/tmp` (tree-sitter 0.26.1, tree-sitter-language-pack 1.25.0, the original at the pinned commit): exit code 1, empty stdout, no snapshot. `tests/fixes.rs` `fix_lines_option_scores_only_the_functions_that_hold_a_listed_line` asserts that the property is false for that record and true for the port.
- The help text of the port now lists `--lines`, and the original help does not. The parity runner (`parity/run.py` `normalize`) and the replay test (`tests/recorded.rs` `normalize`) remove that exact help block before they compare, so `help-short` and `help-long` stay equal to the original. `parity/test_normalize.py` has a test for the block. Without this, `ac_8_table_equals_recorded_original_table` failed for `help-short` and `help-long`.
- PRD: new CR-26 in section 5.2, AC-35, non-goal 1 and the first paragraph of section 7 name the new flag. README `Use` lists `--lines`.
- Verification: `cargo build --release`, `cargo test` (all suites pass: 338 unit tests, 52 cli, 9, 9, 12 recorded, and the fixes tests), `cargo clippy --all-targets` no issues, `cargo fmt --check` clean, `python3.12 -m unittest parity/test_normalize.py` 4 tests pass.
- Unit gates (crate directory, uncommitted changes) with the installed older builds: `crapper --changed --threshold 10` exit 2 only because of old functions in `parity/run.py` (worst `run_parity` CRAP 110). That is the problem this change fixes. The Rust functions are all 9.0 or lower (worst `apply_option` 9.0, `holds_a_line` 1.0, `parse_lines` 4.0). `normalize` in `parity/run.py`, the one changed Python function, has CRAP 6.0. `dryer --changed --threshold 0.8` no candidates. `mutator --changed --max-workers 2` exit 0, 0 survivors, the Rust files have 0 uncovered sites (42 killed). It reports 197 uncovered sites in `parity/run.py`, because the Python run has no coverage data for that script (its tests run with `python3.12 -m unittest`).
- Install: `cargo install --path tools/crapper --force` fails in this sandbox (`Operation not permitted` on `~/.cargo/.crates.toml`, because the sandbox gives read access only to `~/.cargo`). I installed the build with `--root /tmp/crapper-lines-root`, so `crapper --help` there lists `--lines <n,n,...>`. The binary in `~/.cargo/bin` is still the old build.
- Feature gates, with the new build and the rule that each non-test feature file gets its own `--lines` (lines from `git diff -U0 HEAD -- <file>`): `crapper --threshold 10 --lines <lines> src/analyze.rs` exit 0 (`analyze_files` 6.0, `holds_a_line` 1.0). `src/cli.rs` exit 0 (worst `apply_option` 9.0). `parity/run.py` exit 0 (`normalize` 6.0). `mutator --max-workers 2 --lines <lines> <file>` exit 0 for `src/analyze.rs` (1 killed) and `src/cli.rs` (3 killed, 0 survivors, 0 uncovered). For `parity/run.py` it exits 0 and reports 197 uncovered sites for the whole file (the changed lines have no mutation site). `dryer --threshold 0.8` on the changed `.rs` and `.py` files lists 5 pairs, all in code that is in the base commit (`parity/test_normalize.py` 31-46, `tests/fixes.rs` and `tests/recorded.rs` helper functions); none holds the new tests.
- Parity run on a scratch copy under `/tmp` with the scratch original (`python3.12 parity/run.py --only fix-lines-option help-short help-long fix-rust-test-code`): `help-short` and `help-long` pass. `fix-lines-option` and `fix-rust-test-code` show a DIFF without approval, so the run reports `fail` by design. `parity/last-run.toml` is not changed.
- Rebase: master moved from `ce9b9ff7685949d02ce28fadafe400eb9d3ed6f8` to `a84fd23afd27d8af4d3677893d869712f2b3a691` (the skills commit: `docs/prd/skills.md` and `skills/` only, nothing under `tools/`). Ran `git rebase master` in the worktree without conflict. New base commit: `a84fd23afd27d8af4d3677893d869712f2b3a691`. Reran all tests (all pass, same counts). I did not rerun the gate tools, because `git diff ce9b9ff a84fd23 -- tools` is empty, so the checked files are the same.

## 2026-11-19: review findings (CR-NFR-4, CR-3, AC-20, CR-25, CR-15)

- `README.md` install command: added `--locked`, because `Cargo.toml` uses version ranges for the grammars and a new grammar can change CC (CR-NFR-4, finding 3 of the review).
- `README.md` exit codes: exit code `1` now also names a file that cannot be read (CR-3), and a Git failure under `--changed` returns the exit code of Git. Verified in `src/cli.rs` (`fail` returns 1, `GitError::new(exit_code(...))` carries the Git code).
- `tests/meta.rs`: renamed `ac_20_license_is_0bsd` to `ac_20_license_is_mit`, because the test asserts MIT (AC-20). AC-24 keeps its `#[ignore]`.
- `src/languages/rust.rs` (CR-25): `has_attribute` stopped at the first sibling that is not an attribute, so a comment between `#[test]` and `fn` hid the attribute and the test function was scored. New test `cr_25_a_comment_between_the_attribute_and_the_function_is_skipped` failed with `["keep", "check", "helper"]` before the change. The scan now walks over `line_comment` and `block_comment` siblings and keeps only `attribute_item` nodes.
- `src/runners/typescript_cov.rs` (CR-15): `npx --yes c8` downloads c8 from the network with no announcement. New black-box test `tests/cli.rs` `cr_15_c8_download_is_announced_on_stderr_before_it_runs` puts a fake `npx` on PATH and checks that the notice line comes before the `npx --yes c8` line on stderr and that the fake npx ran. It failed with `no install notice on stderr` before the change. `run_report` now prints `install_notice` for an `npx --yes <package>` command on stderr before it starts. The test file is outside the brief's file list, because the unit test on a new seam would only check the seam, not what the user sees.
- Verification: `cargo build --release` ok, `cargo test` 422 passed and 1 ignored, `cargo clippy --all-targets` no issues, `cargo fmt --check` clean.
- `src/runners/typescript_cov.rs` (CR-15, review finding 1): the install notice had no unit test, so a mutation of the `||` in `install_notice` survived. New unit test `cr_15_install_notice_is_only_for_a_download_command` asserts `None` for `npx vitest run` and for `npx`, and a notice for the c8 command. Reason: the black-box test only covers the c8 path, so nothing pinned the two quiet cases. I swapped `||` for `&&` as a check and the test failed with `Some("Installing vitest ...")`, so the test kills that mutation. The swap was reverted.
- `src/runners/typescript_cov.rs` (CR-15, review finding 2): the notice said `npx downloads it from the network before the run`, which is false when c8 is present. It now says `npx downloads {package} from the network if it is not installed`. The new unit test failed on the old text first and now passes.
- `tests/cli.rs` (CR-15, review finding 3): the c8 notice test named `CR-15, AC-6`, but AC-6 is the cargo-llvm-cov case. It now names CR-15 only. The test checks the notice prefix and the order, not the old wording, so no other change was needed.
- Verification: `cargo build --release` ok, `cargo test` 423 passed and 1 ignored, `cargo clippy --all-targets` no issues, `cargo fmt` applied.

## 2026-11-19: review round 2 (CR-15, CR-25)

- `src/runners/typescript_cov.rs` (CR-15, review finding 3): the unit test `cr_15_install_notice_is_only_for_a_download_command` now also asserts `None` for `pnpm --yes c8` and for `npx --yes`. Reason: in the first case the first word is not `npx`, and in the second case the package is missing. Nothing pinned those two quiet cases. The test passed at once, because `install_notice` already returns `None` for both.
- `src/languages/rust.rs` (CR-25): the doc comment of `has_attribute` had a semicolon. It now has two short sentences, because the house style of this repository forbids a semicolon in prose.
- `src/languages/rust.rs` (CR-25): `has_attribute` dropped `.filter(|n| n.kind() == "attribute_item")`. The `take_while` above it keeps only `attribute_item` and comment nodes, and a comment text never equals `#[test]` or `#[cfg(test)]`, so the filter cannot change the result. The function stays at CC 2 and CRAP 2.0. The CR-25 tests still pass.
- `LOG.md`: put the `422 passed` verification line of the `crapper --lines` change back in front of the later lines. That line is the record of that change. The `423 passed` line is the record of this one. Both stay.
- Verification: `cargo build --release` ok, `cargo test` 423 passed and 1 ignored, `cargo clippy --all-targets` no issues, `cargo fmt --check` clean.
- Unit gates on the changed lines: `dryer --changed --threshold 0.8` exit 0, no candidates. `crapper --threshold 10 --lines 196,197,199,200,201 src/languages/rust.rs` exit 0 (`has_attribute` CC 2, CRAP 2.0). `crapper --threshold 10 --lines 438 src/runners/typescript_cov.rs` exit 0 (`install_notice` CC 4, CRAP 4.0). `crapper --threshold 10 --lines 1191,1192 src/runners/typescript_cov.rs` reports no function, because those lines are test code.
- Mutation gates: `mutator --max-workers 2 --lines 196,197,199,200,201 src/languages/rust.rs` exit 0, `has_attribute` 2 killed, 0 survivors, 0 uncovered. `mutator --max-workers 2 --lines 433 src/runners/typescript_cov.rs` exit 0, `install_notice` 3 killed, 0 survivors, 0 uncovered. `mutator --max-workers 2 --lines 438 src/runners/typescript_cov.rs` exit 0, `install_notice` 0 survivors, 0 uncovered. `mutator --max-workers 2 --lines 1191,1192 src/runners/typescript_cov.rs` exit 0, 0 survivors, 0 uncovered.
- Gate results of commit 2f16fa8, for the record: `cargo test` 423 passed and 1 ignored, `cargo clippy --all-targets` no issues, `cargo fmt` clean, `crapper` 4.0, `dryer` no candidates, `mutator` 0 survivors and 0 uncovered on line 438.

## 2026-11-19: corrections to this log from the review of 9f70152 (CR-15, CR-25)

- Correction to the verification lines above. The `422 passed` line at line 275 belongs to commit 13f41d0, the commit of the first review findings. The `423 passed` line at line 279 is the line that commit 2f16fa8 wrote, because the review of 2f16fa8 states that its diff changed the `422 passed` line of 13f41d0 to `423 passed` in place, and the change of 9f70152 moved that line down by putting the `422 passed` line back in front of it. Line 286 calls the `422 passed` line the record of the `crapper --lines` change, and that names the wrong change and gives no commit. The `--lines` change is the section of 2026-11-15 with 338 unit tests and 52 cli tests. The same line calls the `423 passed` line the record of "this one", and the review of 9f70152 names 2f16fa8 for that line, so the sentence is unclear at best. This session had no `git show` and no `git log`, so I cannot tell from the files whether the second `423 passed` line at line 287 was written by 2f16fa8 or by 9f70152, and this line does not claim which.
- Open owner item (CR-15): c8 stays unpinned in `c8_command` in `src/runners/typescript_cov.rs`. Line 443 runs `npx --yes c8` with no version, so a newer c8 can change the coverage counts of a TypeScript project. CR-15 asks only for the install notice on stderr, so a version pin is an owner decision and Mads Madsen decides. Reason for the record: the review of 2f16fa8 and the review of 9f70152 both name this item, and neither this log nor the open list of `skills/LOG.md` named it before this line.
- The two mutator runs on line 438 and on lines 1191 and 1192 prove only exit 0. Line 438 is the text of a `format!` string and holds no operator, and the mutator makes no site inside a string (MU-13, `tools/mutator/src/sites.rs`). Lines 1191 and 1192 are two assertions of a test function, and both tools skip test code, so the mutator had no site and crapper had no scored function. `src/languages/rust.rs` skips test functions through `is_test_code`, and `tools/mutator/src/functions/rust.rs` skips them through its own `is_test_code`. So the `0 survivors, 0 uncovered` of those runs and the `reports no function` of the crapper run say nothing about behavior. The crapper run on line 438 does score `install_notice` at CRAP 4.0, and the mutator runs on line 433 and on lines 196 to 201 do have kill counts.
- The label `review finding 3` appears on two lines and names two different findings. Line 278 names finding 3 of the review of 13f41d0, which is the wrong acceptance criterion AC-6 on the c8 notice test. Line 283 names finding 3 of the review of 2f16fa8, which is the two quiet cases of `install_notice` with no test. The heading `review round 2` at line 281 means the second review of the crapper fix commits, which is the review of 2f16fa8, and the review of 13f41d0 came before it. `skills/LOG.md:33` calls that same pass the third review, because the skills log counts the first pass of the whole repository, which holds one review for each crate, as one review.

## 2026-11-19: PRD corrections from the confirmed review findings (AC-19, CR-14, CR-15, CR-25, CR-26, CR-NFR-4)

- `docs/prd/crapper.md` AC-19: the command now reads `cargo install --locked --git <repo> crapper`. Reason: `tools/crapper/README.md` and CR-NFR-4 both use `--locked`, and `Cargo.toml` gives the grammars version ranges, so an unlocked install can move a grammar.
- `docs/prd/crapper.md` CR-NFR-4: the requirement now says the port is published in a public repository on GitHub and not on crates.io, and that the install is one `cargo install --locked --git <repo>` command. Reason: the port is public, and the old text said private.
- `docs/prd/crapper.md` non-goal 3: the text now says the port is published in a public repository on GitHub and is not published to crates.io. Reason: same as the CR-NFR-4 line.
- `docs/prd/crapper.md` CR-14: the requirement now states that the port pins no version of `coverage`, of `pytest`, or of `c8`, that `cargo-llvm-cov` is installed with `--locked` (which pins the dependencies of the tool build, not the tool), and that the only pinned install is the Vitest provider of CR-23. Reason: the code in `src/runners/rustpy.rs` (`module_install_steps`, `rust_install_plan`) and in `src/runners/typescript_cov.rs` (`c8_command`) accepts no version, and the review asked for the fact in the requirement.
- `docs/prd/crapper.md` CR-14: the same line names the original commands at the pinned commit. I read them in `src/crapper/runners.py` of `unclebob/crapper` at commit `6fd92c4` over the network, because `parity/.cache` is absent from this worktree. The original runs `<python> -m pip install --disable-pip-version-check <module>`, `npx --yes c8`, `cargo install cargo-llvm-cov --locked`, and `npm install --no-save --no-package-lock @vitest/coverage-v8@<version>`. So the pin behavior of the port matches the original for pip, c8, and cargo-llvm-cov, and the command differences are only the ones CR-18, CR-19, and CR-23 name.
- `docs/prd/crapper.md` CR-26: the requirement now states that each item follows the rules of Python `int()`: an optional `+` sign, an underscore between two digits, and spaces around the item. `--lines 1_0` asks for line 10. A number above `u32::MAX` becomes `u32::MAX`. Reason: `parse_lines` in `src/cli.rs` calls `python_int` from `src/pynum.rs` and clamps with `u32::try_from(...).unwrap_or(u32::MAX)`. The word `positive` stays, because the code rejects a number below 1.
- `docs/prd/crapper.md` CR-25: the text now defines the attributes of an item as the `attribute_item` nodes before it, up to the first node that is neither an attribute nor a comment, and says that a comment between the attribute and the item does not break the attribute. Reason: `has_attribute` in `src/languages/rust.rs` walks over `line_comment` and `block_comment` siblings, and the test `cr_25_a_comment_between_the_attribute_and_the_function_is_skipped` pins that behavior.
- `docs/prd/crapper.md` CR-25: new paragraph with an example that a `#[cfg(test)] impl` block is not a module, so the port scores each function in it as production code. Reason: `is_test_code` looks at enclosing `mod_item` nodes only, so an `impl_item` never counts as a test module. Mads Madsen decided to document this and to leave the code as it is.
- `docs/prd/crapper.md` CR-25 and CR-26: no test is added, because this change touches documents only.
- `tools/crapper/README.md` Install: new paragraph that the port lives in a public repository on GitHub, is not on crates.io, and that the install takes the repository URL and the crate name. Reason: the old text left the repository visibility to the PRD, and the PRD said private.
- `tools/crapper/LOG.md`: this section. Reason: record each action and its reason. The lines at line 165 (`the private repository URL is unknown`) and line 231 (`the repository goes public on GitHub`) stay as they are, because this file never rewrites an old line. Line 165 and line 231 are both out of date: the repository URL is `https://github.com/madsmadsen/lagom-mode-skill` and the repository is public now.
- Check: `cargo test --test meta` passes (9 passed, 1 ignored). A scan of each added line for an em-dash, a semicolon, and the short form of "is not" finds nothing in the PRD and the README. The two PRD hits that remain are old lines.
- CR-26 test check for the number forms: a test exists. `src/cli.rs` unit test `cr_26_lines_parse_to_a_sorted_set_and_skip_empty_items` passes ` 9, 3,,3,+4_0 ` and expects `3, 9, 40`, which pins the spaces, the `+` sign, and the underscore. `cr_26_lines_above_u32_max_become_u32_max` pins the clamp. The end-to-end tests in `tests/cli.rs` use plain numbers only. No code change was made, so no test was added here.

## 2026-11-19: corrections from the review of 1d61e86, and review items CR-26, CR-NFR-4, CR-25, CR-14

- Correction to the heading `2026-11-19: PRD corrections from the confirmed review findings (AC-19, CR-14, CR-15, CR-25, CR-26, CR-NFR-4)`. The heading names CR-15, and no CR-15 text changed in that PRD commit. The CR-15 work of that day is in `src/runners/typescript_cov.rs` and `tests/cli.rs`, not in `docs/prd/crapper.md`. The heading stays as written, because this file never rewrites an old line.
- Correction to the commit message of 1d61e86. The message says that the meta test reads the PRD. It does not: `grep -c prd tools/crapper/tests/meta.rs` returns 0, and the file holds no check against `docs/prd/crapper.md`. The same message says that `cargo test` passes, and the log of that round records only `cargo test --test meta`. The full `cargo test` in `tools/crapper` ran (423 passed, 1 ignored), and the result belongs to that round.
- `docs/prd/crapper.md` CR-26: deleted the last sentence, `Its value has the same form as the value of --lines of mutator`. Reason: `tools/mutator/src/cli.rs` parses with Rust `parse` at lines 253 and 281, so it rejects `1_0` and an overflow, and the CR-26 text allows both.
- `docs/prd/crapper.md` CR-26: deleted the repeated sentence `Spaces around a number do not matter`, because the sentence before it already says that spaces around the item do not change the number. The empty item rule stays, because no other sentence states it.
- `docs/prd/crapper.md` CR-26: `the rules of Python int()` is now `the rules of Python int() for ASCII digits`. Reason: `python_int` in `src/pynum.rs` accepts ASCII digits only and rejects `٣`, which Python accepts.
- `docs/prd/crapper.md` CR-12: the same phrase is now `the rules of Python int() for ASCII digits`. Reason: same function, same limit.
- `docs/prd/crapper.md` CR-NFR-4: the install command now names the crate: `cargo install --locked --git <repo> crapper`. Reason: AC-19 and `README.md` name the crate, and the repository holds three crates with no workspace.
- `docs/prd/crapper.md` CR-14: the list of original commands now ends with the full `npm install --no-save --no-package-lock @vitest/coverage-v8@<version>`. Reason: the list ended with a package spec, and `LOG.md` line 305 names that command and its source (`src/crapper/runners.py` of the original at commit `6fd92c4`).
- `src/languages/rust.rs` (CR-25): new test `cr_25_a_cfg_test_impl_block_keeps_its_functions_as_production_code`. It holds a `#[cfg(test)] impl Board { fn place(&self) {} }` and a `#[cfg(test)] mod unit_tests { fn hidden() {} }` and asserts that only `place` is scored. Reason: the CR-25 paragraph about an `impl` block had no test. `is_test_code` filters on `mod_item` nodes only, so the test passes on the existing code. It pins the documented rule.
- `README.md` (root, install block): added `--locked` to the three `cargo install` lines. Reason: the three crate READMEs and CR-NFR-4 use `--locked`, and no test reads the root README.
- Check: `cargo test cr_25` 8 passed. `cargo build --release` ok. `cargo test` 424 passed and 1 ignored. `cargo clippy --all-targets` no issues. `cargo fmt --check` clean. `dryer --changed --threshold 0.8` no candidates. A scan of each added prose line for an em-dash, a semicolon, and the short form of "is not" finds nothing.

## 2026-11-19: corrections from the review of 25e0075 (CR-12, AC-36)

- Correction to the heading at line 315, `2026-11-19: corrections from the review of 1d61e86, and review items CR-26, CR-NFR-4, CR-25, CR-14`. That heading omits CR-12, and the change under it touched CR-12: line 322 changes the `int()` phrase of CR-12. The commit subject of 25e0075 names CR-12 as well. The heading stays as written, because this file never rewrites an old line.
- Correction to line 318, which says the full `cargo test` in `tools/crapper` ran with `423 passed` for the round of 1d61e86. That line records no time and no command output, so this log cannot prove the run. The main agent ran the full `cargo test` before it made the commit of 1d61e86, and no other record of that run exists. The count of 423 agrees with line 287 and line 290, and the count alone does not prove the run. Read the sentence of line 318 as a report of the main agent, not as a checked result.
- `docs/prd/crapper.md` (CR-25): new AC-36. It names a Rust file with `#[cfg(test)] impl Board { fn place(&self) {} }` and `#[cfg(test)] mod unit_tests { fn hidden() {} }`, and it says that the port scores `place` and does not score `hidden`. AC-36 names the unit test that checks the case. Reason: CR-25 has a paragraph about an `impl` block, and AC-34 does not cover it.
- AC-36 check of the test that proves it. The test `cr_25_a_cfg_test_impl_block_keeps_its_functions_as_production_code` in `src/languages/rust.rs` calls `functions_in`, which wraps `functions_in_source` and reads the function list of the port. It does not run the CLI. No test in `tests/cli.rs` holds an `impl` block: `grep -c "impl " tests/cli.rs` prints 0. So AC-36 words the check on the function list and not on the report text. `cargo test --lib cr_25` passes with 7 tests, and the `impl` test is one of them.
- Check: `cargo test --test meta` passes (9 passed, 1 ignored). A scan of each added line for an em-dash, a semicolon, and the short form of "is not" finds nothing.

## 2026-11-20: approval of the fixes.toml entries (CR-PB-6, AC-24)

- Mads Madsen approved every entry of this crate's `parity/fixes.toml` in the chat of 2026-11-20. The agent set the approval key on each entry as he said. `approved_by = "Mads Madsen"` is now on all 9 entries. `ac_24_fixes_entries_approved` in `tests/meta.rs` lost its `#[ignore]` and runs in `cargo test`. Proof: `python3.12 parity/run.py --check-meta` exits 0, and `cargo test --test meta` passes with 10 tests.

## 2026-11-20: full parity run after the approval (CR-PB-2, CR-PB-6, AC-22)

- Ran the full parity set on a scratch copy of 987d9dd against the original at `6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d` (a clone in a python3.12 venv with tree-sitter 0.26.1 and tree-sitter-language-pack 1.25.0). Command: `python3.12 parity/run.py --port-bin target/release/crapper --original-python <venv python> --record`. Result: runs=58 pass=49 skip=0 diff=9 failed=0, RESULT pass, exit 0. The 9 diffs are the 9 approved entries, and each run reports "exempt: approved fixes.toml entry". `parity/last-run.toml` is the file that the runner wrote, with no hand edit: it now says runs = 58 and lists the 9 diffs, where it said runs = 49 and no diffs before. The run also wrote `parity/recorded/cr13-*` for the six live language runs. `python3.12 parity/run.py --check-meta` exits 0. One earlier attempt stopped at `crash-jacoco-standalone` because another process removed the original venv during the run, and the run was repeated.

## 2026-11-20: fixture coverage for CR-18 and AC-27

- Added `vitest-yarn`, `vitest-bun`, and `vitest-package-manager-field` under `parity/fixtures/`. The last fixture has only the `packageManager` field in `package.json` and no lockfile. Each fixture uses local package manager and Vitest stubs. No real yarn, bun, pnpm, or npm install ran.
- Added `cr_18_ac_27_fixtures_print_install_commands_and_restore_manifest_bytes` in `tests/fixes.rs`. It runs the built port on all four AC-27 fixtures. It checks the exact install command on stderr, coverage `100.0%` for `big`, the bytes of each existing manifest, and the absence of each previously absent lockfile.
- The install stubs deliberately overwrite all seven manifest paths, then install the stub provider. This makes the byte and absence assertions test restoration rather than an install that changes nothing. The pnpm fixture now uses the same deliberate changes. Rejecting stubs for other managers prevent a regression from reaching a real package manager.
- The three new fixtures have Rust tests only and no parity run. The parity runner exempts differences by fixture name, and the approved `vitest-package-manager` entry names only `vitest-pnpm`. Main agreed to omit the three runs because new differences need changes to `fixes.toml`. Neither `fixes.toml` nor `coverage.toml` changed.
- Updated AC-27 in `docs/prd/crapper.md` to name the test file, the fixtures, and the reason for the missing parity runs.
- Failing check before the new fixtures existed: `cargo test --test fixes cr_18_ac_27` exited 101. The test compiled and failed at `copy_dir` with `read dir: No such file or directory`.
- Checks after the fixtures existed: `cargo build --release` exited 0. `cargo test` exited 0 with 426 tests passed. This includes the new AC-27 matrix and the existing pnpm test for coverage `100.0%`. `cargo clippy --all-targets` exited 0 with no issues. `cargo fmt` exited 0.
- Metadata check: `PATH=/tmp/cov-venv/bin:$PATH python3.12 parity/run.py --check-meta` exited 0 and printed `meta ok`. No full parity run ran.
- Test gates: `PATH=/tmp/cov-venv/bin:$PATH dryer --threshold 0.8 tests/fixes.rs` exited 0 with no duplicate candidates. `PATH=/tmp/cov-venv/bin:$PATH crapper --threshold 10 --lines 170,180,214 tests/fixes.rs` exited 0 and scored `install_manifest_bytes` at CRAP 2.0. Formatting moved `assert_fixture_install` to line 181, so that command did not score it. Main must use lines `170,181,215` for the final gate. No production Rust source changed, so no mutation gate applies.

## 2026-11-21: macOS on x86_64 is not a target (crapper)

- Mads Madsen said that macOS on x86_64 is not relevant. The platform requirement of this crate now names macOS 14 or later on arm64 and Linux on x86_64 and arm64, and says that macOS on x86_64 is not a target. Older log lines that say macOS x86_64 was not available stay as written. Proof: `cargo test` for the crate checks that cite the PRD still pass (see the commit message).

## 2026-11-21: review round six, crapper findings (CR-1, CR-13, CR-18, AC-1, AC-17, AC-27, CR-NFR-2)

Corrections first, because this file never rewrites an old line.

- Correction to the entry `2026-11-20: full parity run after the approval (CR-PB-2, CR-PB-6, AC-22)`. It says the run wrote `parity/recorded/cr13-*` for the six live language runs, and it reports `pass=49`. Both statements are true of the run. The sentence leaves the wrong impression about commit c3276b4, which adds only four recording directories: `cr13-clojure`, `cr13-go`, `cr13-java` and `cr13-python`. `cr13-rust` and `cr13-typescript` date from cfda2ab and did not change content. `git show --diff-filter=A c3276b4` lists 12 added files under those four directories, and no file of `cr13-rust` or `cr13-typescript`. The runner rewrites every recording (`parity/run.py`, `record_run`), so the run did write six and the commit added four.
- Correction to the same entry's claim that the six live runs are proof of live coverage. Two of the six held a failed coverage tool. `parity/recorded/cr13-java/stdout.txt` line 1 was `[ERROR] Could not create local repository at ~/.m2/repository -> [Help 1]`. Maven never ran, and `cr13-java/crap.edn` gave coverage `0.0` for both methods, where the stored-report run gives `40.0%` and `100.0%` on the same fixture. `cr13-clojure/crap.edn` gave `0.0` for all three functions, where `clojure-existing` gives `66.7%`, `100.0%` and `0.0%`. Both runs passed only because the original and the port printed the same failure. See the re-run below.
- Correction to the same entry's `--lines` gate line. The line says "Main must use lines `170,181,215` for the final gate". Those numbers held at that commit. After the module comment change of this round the functions are at `175`, `186` and `220`, and the gate ran on those lines (below).
- Correction to the AC-27 entry: the log said `cargo test` ran 426 tests. The count in this crate is 341 in the library unit tests, 0 in the main binary, 53 in `tests/cli.rs`, 10 in `tests/fixes.rs`, 10 in `tests/meta.rs`, 12 in `tests/recorded.rs`, and 0 doc-tests: 426 passed and 0 ignored. A static `grep` of `#[test]` finds 427. The extra hit is `src/languages/rust.rs:324`, which is a `#[test]` line inside a Rust source string that the test feeds to the parser. It is data, not an attribute. The other 426 are real attributes.

### The two failed live runs, re-run with a writable home (CR-13, AC-1)

The root causes were in the fixtures, not in the tools.

- Java: the fixture had no test source, so `mvn ... prepare-agent test ... report` printed `Skipping JaCoCo execution due to missing execution data file` and wrote no `jacoco.xml`. Added `parity/fixtures/java/src/test/java/demo/pkg/BoardTest.java` with three JUnit 5 tests, and the `junit-jupiter` 5.10.2 test dependency in `parity/fixtures/java/pom.xml`.
- Clojure: cloverage 1.2.4 with the old alias printed `No namespaces selected for instrumentation using {:ns-regex (), :ns-exclude-regex ()}` because it defaults `src-ns-path` and `test-ns-path` to empty. The fixture also had no test namespace. Added `parity/fixtures/clojure/test/demo/core_test.clj` and pointed the alias at `-p src -s test -t .*-test`. Cloverage and clojure.test print an elapsed time and a download notice, so the alias now runs the entry point `cov.quiet` in `parity/fixtures/clojure/test/cov/quiet.clj`, which captures that text, prints it on stderr and exits with the cloverage status. `deps.edn` now has `:paths ["src" "test"]`.
- The Maven and `clj` runs need a writable `~/.m2`. The host blocked `~/.m2`. I ran with `_JAVA_OPTIONS=-Duser.home=/tmp/par-home` plus `CLJ_CONFIG`, `CLJ_CACHE` and `GITLIBS` under `/tmp/par-home`, and a pre-created `/tmp/par-home/.m2/repository`. I did not set `HOME`, because the Rust fixture needs `~/.cargo`, and an earlier full run with `HOME=/tmp/par-home` recorded `cr13-rust` at coverage `0.0` instead of `66.6667`. That run is why the recording below has no `HOME` override.
- Command, in `tools/crapper`, once, with the release binary and the original from a python3.12 venv at pinned commit `6fd92c4` with `tree-sitter==0.26.1` and `tree-sitter-language-pack==1.25.0`: `_JAVA_OPTIONS=-Duser.home=/tmp/par-home CLJ_CONFIG=/tmp/par-home/.clojure CLJ_CACHE=/tmp/par-home/.clj-cache GITLIBS=/tmp/par-home/.gitlibs PATH=/tmp/cov-venv/bin:/opt/homebrew/opt/openjdk/bin:$PATH python3.12 parity/run.py --port-bin target/release/crapper --original-python /tmp/par3-venv/bin/python --record`
- Output tail: `SUMMARY runs=58 pass=49 skip=0 diff=9 failed=0`, `RESULT pass`, exit 0. The nine diffs are the nine approved `fixes.toml` entries, each reported as `exempt: approved fixes.toml entry`. The run covers the changed `vitest-pnpm` stub, so `recorded/fix-vitest-package-manager` is current.
- `parity/recorded/cr13-java/crap.edn` now gives `place` `66.6667` and `name` `100.0`. `parity/recorded/cr13-clojure/crap.edn` now gives `grade` `92.3077`, `describe-item` `94.4444` and `tag` `100.0`. `grep -rn "/Users/\|\[ERROR\]\|Picked up" parity/recorded/` finds nothing.
- `parity/recorded/cr13-python` changed in the same run, because I first added `parity/fixtures/python/test_pricing.py` to give the Python fixture a test. The old recording happened to equal `python-existing` and so was a copy of a stored-report run, not of a live run. The new one is live: `discount` `83.3333`, `label` `100.0`, `clamp` `50.0`.
- `parity/last-run.toml` after the run: `commit = "6fd92c4c9bcc56efb64a2f8743d5a2993bcfd42d"`, `result = "pass"`, `runs = 58`, `skipped = []`, and the nine `fix-*` ids in `diffs`. The runner wrote it. No hand edit.

### The AC-27 test does fail on a port that does not restore (AC-27, CR-18)

- Scratch copy `/tmp/lagom-norestore` of this crate. In `src/runners/typescript_cov.rs` I replaced the body of `restore_all` with `let _ = snapshot;`, built, and ran `cargo test --test fixes cr_18_ac_27`.
- Result: exit 101, `0 passed; 1 failed`. Message: `assertion left == right failed: vitest-yarn: manifest bytes or lockfile presence changed` at `tests/fixes.rs:211`. `left` held the stub's `changed by the install stub` bytes for the manifests the stub overwrote, and `right` held the fixture bytes. The test checks restoration and not only the install.
- Second variant, same copy with `restore_all` restored: `parity/fixtures/vitest-pnpm/.stubs/pnpm` replaced by `#!/bin/sh` and `exit 0`. Result: exit 101, `0 passed; 1 failed`, `vitest-pnpm: coverage run failed:` at `tests/fixes.rs:206`, and the port printed `Vitest's coverage provider is missing. TypeScript coverage will score 0%`. The no-op stub fails the coverage assertion, as intended.
- Neither scratch change is in the worktree.

### L4: the crapper gate on the changed lines of `tests/fixes.rs`

- After the comment change the functions are at `175` (`install_manifest_bytes`), `186` (`assert_fixture_install`) and `220` (the AC-27 test).
- `PATH=/tmp/cov-venv/bin:$PATH crapper --threshold 10 --lines 175,186,220 tests/fixes.rs` exited 0. Report: `assert_fixture_install` CC 1, coverage 0.0, CRAP 2.0 and `install_manifest_bytes` CC 1, coverage 0.0, CRAP 2.0. Both are below the threshold. The test function is not scored, because a `#[test]` function is test code (CR-25), and the same command with `--lines 220` prints an empty table and exits 0. The earlier gate at `170,180,214` scored only `install_manifest_bytes`, which is why it did not score `assert_fixture_install`.
- `PATH=/tmp/cov-venv/bin:$PATH dryer --threshold 0.8 tests/fixes.rs` exited 0 with no duplicate candidates.

### L5: the module comment of `tests/fixes.rs`

- The comment said "One test for each entry of `parity/fixes.toml`" and "The property is false for the recorded output of the original", and the AC-27 matrix is a second test for the same entry and reads no recording. Added one paragraph that names `cr_18_ac_27_fixtures_print_install_commands_and_restore_manifest_bytes`, says it is the AC-27 matrix, says it reads no recording, and says what it checks (CR-18, AC-27).

### I1: the named runner for CR-NFR-2 and AC-17

- CR-NFR-2 now names the runner: the Ubuntu 22.04 x86_64 guest of `ci/linux-vm`, run in qemu with TCG. The guest is emulated, so the requirement says the check measures only the relation of the two medians and not absolute times. AC-17 names the same runner and says the same. The wording follows DR-NFR-2 and AC-10 of `docs/prd/dryer.md`. `tools/crapper/README.md` has no timing text, so nothing there needed the change.

### I3: the real test count

- `cargo test --no-fail-fast` in `tools/crapper` exited 0. Per suite: `src/lib.rs` 341 passed, `src/main.rs` 0, `tests/cli.rs` 53, `tests/fixes.rs` 10, `tests/meta.rs` 10, `tests/recorded.rs` 12, doc-tests 0. Total 426 passed, 0 ignored, 0 failed. `cargo test --lib -- --list` counts 341, which matches the library total.
- `grep -rc "^\s*#\[test\]" src tests --include=*.rs` sums to 427. The one extra is `src/languages/rust.rs:324`: inside the multi-line `let source = "..."` string of `cr_25_functions_in_a_cfg_test_module_are_skipped`, the text `    #[test]` starts a line. It is fixture text for the parser, not an attribute. So 427 static lines and 426 tests are both right, and the log's earlier 426 was right too.

### Decision 2: the public repository sentence

- `docs/prd/crapper.md` non-goal 3 and CR-NFR-4, and `tools/crapper/README.md`, now attribute the statement to Mads Madsen and say the document does not check it. The repository is not checked here.

### Checks

- `cargo build --release` exited 0. `cargo test` exited 0 with 426 passed. `cargo clippy --all-targets` exited 0 with no issues. `cargo fmt --check` exited 0. `PATH=/tmp/cov-venv/bin:$PATH python3.12 parity/run.py --check-meta` exited 0 and printed `meta ok`.

## 2026-11-21: where lcov.info is read (CR-12, AC-16)

The skill says that crapper reads `lcov.info` only below `coverage/` and `target/coverage/`, and that a report at another path gives each function 0% coverage with no warning. The PRD cites a test for that rule. No test named it, so this entry adds one. The test characterizes the current behavior. The source did not change.

### The new test file

- New file `tests/lcov_paths.rs`, with the CR-NFR-5 header (`upstream-path: none`). Two tests:
  - `cr_12_lcov_is_read_only_below_coverage_and_target_coverage`: a project with one Python function and one LCOV report that says every line ran. (a) the report at `<root>/lcov.info` gives `Cov%` `0.0%` and stderr holds no warning. (b) `<root>/coverage/lcov.info` gives `100.0%`. (c) `<root>/target/coverage/lcov.info` gives `100.0%`. (d) `<root>/target/coverage/rust/src-x/lcov.info` gives `100.0%`.
  - `cr_12_no_report_at_all_gives_zero_coverage_and_no_warning`: `--use-existing-coverage` with no report gives `0.0%` and no warning.
- The `Cov%` cell is compared as its own whitespace token, so a `100.0%` value cannot pass an assertion that expects `0.0%` by substring. The stderr check drops only the `Wrote <path>` snapshot line, which every successful run prints (`src/cli.rs:485`). Any other line fails the test.

### Proof that each case bites (scratch copy `/tmp/crapper-bite`, not in the worktree)

Each run was `cargo test --test lcov_paths` in the copy after one temporary source edit, and the copy was reset from the worktree after each one:

- `merge_lcov` changed to `find_named(root, ...)`, so it reads the root: exit 101, `1 passed; 1 failed`. `CR-12 case (a), a report at the project root is not read, so coverage is 0.0% and not the report value`, left `"100.0%"`, right `"0.0%"`.
- `merge_lcov` changed to read only `target/coverage`: exit 101, `1 passed; 1 failed`. `CR-12 case (b), a report below coverage/ is read, so coverage is 100.0%`, left `"0.0%"`, right `"100.0%"`.
- `merge_lcov` changed to read only `coverage`: exit 101, `1 passed; 1 failed`. `CR-12 case (c), a report below target/coverage/ is read, so coverage is 100.0%`, left `"0.0%"`, right `"100.0%"`.
- `collect_named` changed so it does not descend: exit 101, `1 passed; 1 failed`. `CR-12 case (d), a nested report below target/coverage/rust/src-x/ is read, so coverage is 100.0%`, left `"0.0%"`, right `"100.0%"`.
- A warning added when no LCOV file is found: exit 101, `0 passed; 2 failed`. `CR-12 no report: stderr must hold no warning`, left `["No LCOV coverage report found below coverage/ or target/coverage/."]`, right `[]`, and the same failure for case (a).

### The warning claim, from the source

- With `--use-existing-coverage`, `src/cli.rs` `coverage_bundle` calls `load_bundle` and nothing else. `src/coverage/mod.rs` `merge_lcov` collects files and parses them. No branch prints when none is found, so a missing report gives 0% and no stderr line. The only stderr line of a successful run is `Wrote <root>/.metrics/crap.edn`.
- Without the flag, the run executes the coverage commands. `src/runners/mod.rs` `run_shell` prints `+ (<cwd>) <command>` before each command, and these warnings exist for a failure: `Coverage command exited N. Reports already on disk will not be read.` (custom command, `custom_exit_warning`), `<Language> coverage exited N in <module>. <Language> coverage will score 0%.` (`exit_warning`), `coverage is missing in <package>. Python coverage will score 0%.`, `Neither cargo-llvm-cov nor cargo-tarpaulin is installed...`, `No Cargo.toml; skipping Rust coverage.`, and the Python test and lcov exit warnings of `python_run_warning`. So a successful command that writes its report at a path crapper does not read gives no warning. A failed command or a missing tool does warn, and that warning names the failure, not the path.
- Probe with the release binary in a temp project with one Python file and no report: `--use-existing-coverage` printed only the `Wrote ...` line. `--coverage-command false` printed `+ (...) false` and `Coverage command exited 1. Reports already on disk will not be read.` Default coverage (no flag) ran `python3 -c 'import coverage'`, tried the install, and printed `coverage is missing in ... Python coverage will score 0%.` All three exited 0.

### Checks (in `tools/crapper`, one cargo command at a time)

- `cargo build --release` exited 0.
- `cargo test` exited 0. Suites: `src/lib.rs` 341, `src/main.rs` 0, `tests/cli.rs` 53, `tests/fixes.rs` 10, `tests/lcov_paths.rs` 2, `tests/meta.rs` 10, `tests/recorded.rs` 12, doc-tests 0. Total 428 passed.
- `cargo clippy --all-targets` exited 0 with no issues. `cargo fmt --check` exited 0.
- `PATH=/tmp/cov-venv/bin:$PATH crapper --threshold 10 tests/lcov_paths.rs` exited 0. Report: `fully_hit_record` CC 2, CRAP 6.0, and the six helpers `write_text`, `crapper_in`, `stdout`, `warnings`, `coverage_cell` and `project_with_report` at CRAP 2.0. All below 10. The two `#[test]` functions are not scored, because a `#[test]` function is test code (CR-25).
- `PATH=/tmp/cov-venv/bin:$PATH dryer --threshold 0.8 tests/lcov_paths.rs` exited 0 with `No duplicate candidates found.`

## 2026-11-22: privacy rewrite of the history before the public release

- Rewrote each of the 189 commits of `master`. The rewrite removed the local home path, the name of the sandbox, the folder of the installed skills, the names of the model and of the review agents, and a note about where approvals happened, from the files and from the commit messages. It also removed `docs/.review/` and `docs/prd/.review/`. Each commit hash in a file or in a commit message now names the new commit. Each commit keeps its author, its dates and a GPG signature. Reason: Mads Madsen asked for this before the release. Proof: a search of all files and messages of the new history for the removed words finds only the crate name `iana-time-zone-haiku` in `Cargo.lock`. No path in the history holds `.review`. Each short hash in the files and messages of the new head names a new commit. `git diff` from the old head to the new head shows changes only in the four `LOG.md` files and the removed review files.

## 2026-11-28: CR-27, the Languages line names JavaScript

- Added the fixture `parity/fixtures/javascript`: `package.json`, `src/a.js` (functions `pick` and `sign`, each with an `if`), and `src/b.mjs` (function `twice` with an `if`). Reason: one run with `.js` and `.mjs` files shows the label for both extensions.
- Added the run `fix-javascript-language-label` to `parity/coverage.toml`, with `--no-coverage`, no setup, and `fix = "javascript-language-label"`. Reason: each entry in `fixes.toml` needs a recorded run (CR-PB-4, AC-12).
- Recorded the run in `parity/recorded/fix-javascript-language-label/` (`exit.txt`, `stdout.txt`, `crap.edn`). The recording is the output of the port before the change, and its `Languages:` line says `typescript`. Caveat: the original Python crapper could not run in this environment, because the clone of the pinned commit needs the network. So the recording is not the output of the original. The claim that the original names `typescript` for these files comes from the task brief for CR-27. It was not checked by running the original. [INFERENCE]
- Wrote the failing tests before the change. Each one failed on its assertion, not on a compile error:
  - `fix_javascript_language_label_names_javascript_for_js_files` in `tests/fixes.rs`: "javascript-language-label: the property fails for the port (exit 0)". The stdout of the port held `Languages: typescript`.
  - `cr_27_only_js_files_give_javascript` in `src/report.rs`: left `Some("Languages: typescript")`, right `Some("Languages: javascript")`.
  - `cr_27_languages_name_javascript_for_js_jsx_mjs_and_cjs_files` in `src/report.rs`: left `Some("Languages: python, typescript")`, right `Some("Languages: javascript, python, typescript")`.
- Changed `src/report.rs`: added `language_label`. It returns `javascript` for an entry whose language is `typescript` and whose file extension is `js`, `jsx`, `mjs`, or `cjs`. Other entries keep their language. `language_list` uses it. Reason: only the `Languages:` line uses the label. The check reads the extension with `Path::extension`, so `.cjs` cannot match `.js`. The snapshot does not change, because the writer in `src/metrics.rs` does not write a `:language` key. Added the helper `entry_at` in the test module, because the existing `entry` helper fixes the path to `src/demo/core.clj`.
- Changed `docs/prd/crapper.md`: added CR-27 to section 5.2. Section 7 now names CR-27 as a third deliberate difference. Added the CR-27 exception to AC-8, and added AC-38 for CR-27. Reason: each difference of the port needs its requirement, its entry in `fixes.toml` (CR-PB-3), and its test (CR-PB-4).
- Added the entry `javascript-language-label` to `parity/fixes.toml`, first without `approved_by`. The test `ac_24_fixes_entries_approved` in `tests/meta.rs` then failed with "fix not approved" (left `""`, right `"Mads Madsen"`). Mads Madsen approved the entry on 2026-11-28 in this session, and `approved_by = "Mads Madsen"` was added to the entry after that approval.
- Changed `tools/crapper/README.md`: added a note on the `Languages:` line to the "Use" section, and a list of the approved differences (CR-25, CR-26, CR-27) to "Parity with the original". Reason: the README must say what differs from the original. It had no such list before this change.
- Restored the file `parity/fixtures/rust/target/coverage/rust/lcov.info`. Main restored it, and it is not part of the CR-27 change. Reason: an earlier commit deleted it by mistake. The `rust-existing` replay tests in `tests/recorded.rs` read it, and they failed without it.

## 2026-11-29: CR-29, a method of an impl in a test function is test code

Worktree `/tmp/lagom-mode-skill-lagom-align`, loop branch `lagom-mode/align-nested`, source branch `master`, base commit `26aeed1`. The cause is a differential test of the mutator crate (MU-33) that compares the entries of the two scanners. The Rust case `#[test] fn check() { struct S; impl S { fn method() {} } }` gave a `method` entry in crapper and none in mutator.

- Cause: `record_function` in `src/languages/rust.rs` looked at the attributes of the enclosing functions only for a function that sits directly in a block. A method of an `impl` block that a `#[test]` function holds is not directly in a block, so it was an entry. CR-29 says that a function nested in test code is test code and makes no entry. The mutator already skipped such a method (MU-26).
- Wrote the failing test first: `cr_29_cr_25_a_method_of_an_impl_in_a_test_function_is_not_an_entry`. It failed with left `["keep", "method", "outer", "method"]` and right `["keep", "outer", "method"]`.
- Changed `record_function`: the test of the enclosing functions now holds for every function item. A function in a block that no function encloses is still no entry.
- PRD: CR-29 and AC-40 name the method of an `impl` in a test function. No new entry in `parity/fixes.toml`: the entry for CR-29 already says that a function nested in test code is not an entry.
- Gates in `tools/crapper`: `cargo test --no-fail-fast` passes except `ac_24_fixes_entries_approved`, which fails on the base commit too, because the entries of the nested-function work are not approved yet (this is on purpose). `cargo clippy --all-targets` has no finding. `cargo fmt` is clean. `crapper --threshold 10 --lines 248,284,285,540-546 src/languages/rust.rs` exit 0 (`record_function` 8.0). For this run `parity/fixes.toml` had `approved_by` on each entry, and I restored the file after the run. `dryer --threshold 0.8 src/languages/rust.rs` found no candidates. `mutator --max-workers 2 --lines ... src/languages/rust.rs` on a scratch copy killed 2 sites, 0 survivors, 0 uncovered. In the scratch copy `src/coverage` was renamed, because a mutator worker does not link a directory named `coverage`.

## 2026-11-29: review fixes for IDs and the list of differences

- `tests/fixes.rs`: the comment of the Python nested-function test said CR-27 and AC-38. It now says CR-28 and AC-39. Reason: CR-27 and AC-38 belong to the Languages line. A search of `tools/` and `docs/` found no other wrong use. The comment at the JavaScript label test is right.
- `docs/prd/crapper.md` section 7: the sentence with nine differences is now a short sentence and a list with one item for each difference. Reason: the single sentence was hard to read.

## 2026-11-29: review fixes for Java binary names, Clojure hidden forms, and the naming corpus (CR-31, CR-32, CR-34, CR-35)

Worktree `/tmp/lagom-mode-skill-lagom-fix-a`, loop branch `lagom-mode/fix-review-a`, source branch `master`, base commit `14ecf0a`.

- Item 1, Java (real). `class Board { void f() { class L { void hit() {} class M { void hit() {} } } } }` gave both `hit` methods the key `Board$1L#hit`, as the review said. The two tests `cr_32_a_member_class_in_a_local_class_adds_its_name_to_the_binary_name` and `cr_32_a_diamond_with_no_class_body_keeps_the_jacoco_class` failed first. `nested_jacoco` now adds `$Name` for a member type inside a numbered class (`Board$1L$M`, `Board$1$N`), and `in_source_order` counts a diamond only when the creation has a class body. `cr_32_a_member_class_in_a_local_class_does_not_take_the_coverage_of_the_local_class` reads the real entries and a JaCoCo report with 100 and 0 for the two classes. CR-32 and AC-43 say so. I wrote the coverage test after the fix, so only the two unit tests failed first.
- Item 2, complexity (not a defect). `function_complexity` skips each `fn` item in a block, test code or not, so a `#[test]` or `#[cfg(test)]` fn in a production fn adds no decision point. `cr_29_cr_25_a_test_fn_in_a_production_fn_adds_no_decision_point` pins this and passed on the unchanged code. Left as it is: a `#[cfg(test)] mod` or a `mod tests` in the body of a production fn still counts its fns for that fn, because a fn in a module is not a block item. This is rare. A fix needs a new requirement and a fixes entry, so I did not make one.
- Item 3, Clojure (real). A top-level `(defn outer.inner ...)` and `(defn outer [] (fn inner ...))` both got `outer.inner`. `functions_in_source` now claims the top-level names first, so the nested one gets `#2`, in either order in the file. The quote rule looked only at the character before `(`, so `' (fn ...)`, `'[(fn ...)]`, `'{...}`, `(quote ...)`, and `(comment ...)` made entries. One policy is now CR-34: a hidden form is the form after a quote or a syntax quote (white space, a comment, a `#_` form, or metadata between them), a `(quote ...)` list, a `(comment ...)` list, and a `#_` form. `nested_spans` reads a text where strings are atoms and comments and `#_` forms are spaces (`masked`), so a quoted string does not hide the next form. A `'` after a symbol character, as in `inc'`, is not a quote. A hidden form still counts for the complexity of the `defn` around it, as in the original. mutator and dryer follow the same rule (see their logs). `(fn :name ...)` is not copied from either scanner.
- New requirement CR-34 and criterion AC-45, new fixture `clojure-hidden-forms`, run `fix-clojure-hidden-forms`, test `fix_clojure_hidden_forms_makes_no_entry_for_a_function_in_a_hidden_form`, and the entry `clojure-hidden-forms` in `parity/fixes.toml` (no `approved_by`). I recorded `parity/recorded/fix-clojure-hidden-forms/` with the port before the change, because the original is not available here. [INFERENCE] The original has no nested entries, so its output has only the `host` row.
- Item 4, naming corpus (real). `tools/mutator/tests/naming_parity.rs` ran only the mutator against frozen rows, a source that no row listed was not noticed, and the program that made the rows was not committed. The corpus is now the same files in `tools/crapper/tests/naming/` and `tools/mutator/tests/naming/`. `tests/naming_parity.rs` of crapper checks the rows against the scanner of crapper, makes them again with `NAMING_REGENERATE=1`, checks that the sources on disk and the blocks of `expected.txt` are the same set, and checks that the copy in mutator is byte for byte the same when both crates sit side by side. `ci/naming-corpus.sh check|sync` does the copy check and the copy without cargo. New requirement CR-35 and criterion AC-46. The regeneration reproduced all 130 old blocks except the Clojure cases that CR-34 changes, so the generator is the program that made the rows. New cases: top-level name collisions, each hidden form, a member class of a local Java class, a diamond with no class body, and a test fn in a production fn.
- Known difference between the tools: the reader of dryer ends a symbol at a quote, as the original does, so `(inc' (fn f [] 1))` hides the fn in dryer and not in crapper or mutator. DR-17 says so, and a dryer test pins it.
- Gates (scratch copies under `/tmp/fra-gate`, never in the repo). In the crapper copy the entries of `parity/fixes.toml` got `approved_by` and `src/coverage/` was renamed to `src/cover/` with a `#[path]` line, as in the earlier gate. In the mutator copy nothing was approved, because `parity/test_status.py` pins the list of approved ids. Crapper gate on `java.rs`, `coverage/mod.rs`, `rust.rs`, `clojure.rs` (lines of `git diff -U0 14ecf0a HEAD`): exit 0, worst CRAP 7.0. Dryer gate per crate: no candidates. Dryer over the files of all three crates together lists copies between the two `naming_parity.rs` tests and between the two Clojure and Rust scanners. They are on purpose, because no crate may depend on another. Mutator gate (`--max-workers 2 --timeout-factor 30`): `java.rs` 3 killed, 0 survivors. `clojure.rs` first had 10 survivors (the `starts_token` character list, a dead `.max(index + 1)` guard, and one equivalent `index + 1`). I made `starts_token` one rule on symbol characters, removed the guard, passed the quote itself to `masked_form_end`, and added tests for a quote after `[`, `(`, a comma, and `~`, and for `inc'` and `+'` before a list. Then 18 killed, 0 survivors, 0 uncovered.
- Tests: `cargo test --no-fail-fast` fails only `ac_24_fixes_entries_approved`, by design. Seven entries have no `approved_by` now (the six of the earlier log and `clojure-hidden-forms`). Clippy and `cargo fmt --check` are clean.

## 2026-11-29: review fixes B for generators, Go declaration lists, and Rust names (CR-21, CR-29, CR-30, CR-33)

Worktree `/tmp/lagom-mode-skill-lagom-fix-b`, loop branch `lagom-mode/fix-review-b`, source branch `master`, base commit `6aebda2`.

- Item 5, generators (real). `function* gen() { function helper() {} }` gave the top-level entry `helper` and no entry `gen`, because only an unnamed `export default` generator was read. `cr_30_generators_are_entries_and_enclosing_functions` and `cr_30_typescript_generators_and_anonymous_generator_callbacks` failed first on `helper`, `step`, `local`, and `turn` without their parents. Now `generator_function_declaration` and `generator_function` are function kinds. A generator declaration is an entry like a function declaration (CR-21 item 5). A generator expression that a declarator or a class field binds is an entry like an arrow function. A generator is an enclosing name for the entries inside it, and its nested entries leave its complexity. A route callback stays an arrow function or a function expression, and an anonymous generator callback stays inside its function. CR-21, CR-30, AC-41, and the README say so. New corpus source `ts-generators.js.txt`, and the row of `ts-default-arrow` now has `gen` and `gen.inGen`, where it had only `inGen`. The old row was a frozen quirk (see the log of mutator).
- Item 6, Go (real). A comment inside a multiline list of names or values moved the pairing of a name with its literal, because `bound_name` paired by position among all named children. The test `cr_33_a_comment_in_a_multiline_list_does_not_shift_the_names` failed first (`Outer.b` and `Outer.d` missing, and a name `Outer.// one`). `named_children` skips comments. A bound literal already needed a function or a method around it, and `_` already made no entry, so those two parts of the review were not defects in crapper. They are in the new corpus case `go-comments-in-declaration-lists`. The real defect of the review was in dryer (see its log).
- Item 8, Rust (real, three parts). (a) `impl Trait for &Widget` lost its receiver: `impl_type` read the direct children and knew three type kinds. It reads the `type` field now and looks through `reference_type`, so `&Widget`, `&mut Widget`, and `&'a Widget` give `Widget`. Other self types (`i32`, `[T]`, `dyn T`) still give no type, so no established outer name changes. (b) Decision: helper names include the implemented trait. An impl gives its self type and then the last path segment of the trait without type arguments: `Widget.Display.fmt.helper` and `Widget.Debug.fmt.helper`, in either order of the impls. The type comes first because it is also the namespace. A trait declaration gives its own name, as before. Two impls of one trait with other type arguments (`From<A>`, `From<B>`) still share `Widget.From.from.helper` and take `#2` in source order. I chose this over a note in the PRD because the old rule made the name of a helper depend on the order of the impls. The helpers in trait impls get new names, so earlier snapshots of mutator lose the retained outcomes for them (they run again). Outer method names and namespaces do not change. (c) `function_complexity` skipped only an `fn` whose parent is a block, so a method in an `impl` or a default method of a trait inside a function had its own row and also added its branches to the function. It skips every `fn` item with a body now. This also removes the old rule that a `mod` inside a function counted its `fn` items for that function. The tests `cr_29_helper_names_in_a_trait_impl_list_the_trait`, `cr_29_a_reference_self_type_keeps_the_receiver`, and `cr_29_a_method_in_a_local_impl_does_not_add_its_branches_to_the_enclosing_function` failed first (`Widget.fmt.helper#2`, namespace `demo` for `&Widget`, `outer` CC 5 instead of 2). The corpus has the new case `rust-reference-self-types-and-trait-helpers`, and the rows of `rust-traits` and of the trait impl in `holder` changed (`area` of `&Widget` now has the namespace `demo::Widget`). CR-29, AC-40, the README, and `fixes.toml` say so.
- Dryer: no change for item 8 (c). DR-17 keeps the full structure of the outer function, so dryer has no complexity to prune.
- Gates (scratch copy `/tmp/fixb-gate/repo`, never in the repo). In the crapper copy the entries of `parity/fixes.toml` got `approved_by`, and `src/coverage/` was renamed to `src/cover/` with a `#[path]` line, because a worker copy skips a directory named `coverage`. Nothing of this is in the repo. Crapper gate on `typescript.rs`, `golang.rs`, `rust.rs` (lines of `git diff -U0 6aebda2 HEAD`): exit 0, worst CRAP 10.0 (`functions_in_source`, which is at the limit and passes). Dryer gate on the three files: no candidates. Mutator gate (`--max-workers 2 --timeout-factor 600`, test command `cargo test --lib languages::`): `typescript.rs` has no site on the changed lines, `golang.rs` 2 killed, `rust.rs` 5 killed, 0 survivors, 0 uncovered.
- Tests: `cargo test --no-fail-fast` fails only `ac_24_fixes_entries_approved`, by design. Clippy and `cargo fmt --check` are clean.

## 2026-11-29: parity run against the pinned original (CR-PB-1, CR-PB-2)

- Ran `python3.12 parity/run.py --workdir /tmp/crapper-work --record` with the original at `6fd92c4` and the pinned dependencies. Result: pass, 66 runs, 17 approved differences, 0 failures. `cr13-python` was skipped because the host has no coverage tool for it.
- The run replaced the port recordings of the nested-function fixtures with the output of the original. `fix-python-nested-functions` is a new recording. `fix-ts-nested-functions` and `fix-clojure-hidden-forms` changed. The original names `typescript` in the Languages line and does not hide quoted forms.
- The run also rewrote `recorded/cr13-clojure` and `recorded/cr13-java` with 0% coverage, because this host has no Clojure or Java coverage tool. I restored those two recordings with `git checkout`.

## 2026-11-30: exit code 4 for a failed explicit coverage command (CR-36, CR-13, CR-3)

- Wrote the failing tests first in `tests/cli.rs`: the two old tests that expected exit 0 after a failed `--coverage-command` (status 1 and status 3), and new tests for a `--threshold` run, `kill -9 $$`, a `PATH` without `sh`, `--use-existing-coverage` with a failing command, a successful command, and the empty and dash-leading values. Five tests failed for the expected reason: the exit code was 0, 2 or 127 and not 4, and the line `Coverage command failed:` was missing.
- Replaced `run_custom` and `custom_exit_warning` in `src/runners/mod.rs` with `run_explicit_command`. It prints the `+` echo, runs `sh -c`, and prints `Coverage command failed: <reason>` as the first line after the command ends. `run_coverage` now returns `Result<(), CoverageError>`, and `scored_entries` in `src/cli.rs` turns `CommandFailed` into exit code 4 before the report and the snapshot. `run_shell` and `exit_code` stay for the Clojure, Java, and Go runners, because the request does not ask for them.
- Added the block "Exit codes" to the help text. The original has no such block, so `LINES_HELP` in `tests/recorded.rs` and `parity/run.py` became `PORT_ONLY_HELP`, a list of two port-only blocks. The recorded help files of the original are unchanged.
- Added CR-36 and AC-47 to `docs/prd/crapper.md`. Wrote the three `fixes.toml` drafts to `docs/handoffs/coverage-release-fixes-draft.md` and not to `fixes.toml`, because only Mads Madsen approves an entry (CR-PB-6) and an entry without `approved_by` fails `ac_24_fixes_entries_approved`.
- Gates on the changed lines: `crapper --threshold 10` exit 0 for `src/runners/mod.rs` and `src/cli.rs`, `dryer --threshold 0.8` found no candidates, and `mutator --max-workers 2` exit 0 with 0 survivors and 0 uncovered sites.

## 2026-12-01: `--coverage-only` (CR-37)

- Wrote 15 black-box tests first in `tests/coverage_only.rs`. All failed with `Unknown option: --coverage-only` (exit 1). Later gate runs added `cr_37_coverage_only_lists_a_report_of_one_byte` and, in `tests/cli.rs`, `cr_36_normal_run_passes_the_command_stdout_through`, because the mutator gate found two survivors (`len() > 0` to `> 1`, and the stdout switch of the normal run).
- `src/coverage/mod.rs` now builds the report path lists in `go_paths`, `jacoco_paths`, `lcov_paths`, and `form_html_paths`. The `merge_*` readers and the new `report_paths` share them, so the order of a normal run and the listing cannot differ. `run_explicit` in `src/runners/mod.rs` serves both the normal run and the new mode, with a switch that sends the stdout of the command to stderr. `src/cli.rs` has `coverage_only` and `coverage_only_paths`.
- The help lists `--coverage-only`. The original has no such lines, so `PORT_ONLY_HELP` in `tests/recorded.rs` and `parity/run.py` got a third block. The recorded help of the original is unchanged.
- Added CR-37 and AC-48 to `docs/prd/crapper.md`. Added the draft entry `coverage-only` to `docs/handoffs/coverage-release-fixes-draft.md`. It is not in `fixes.toml`, because only Mads Madsen approves an entry.
- The mutator gate cannot run on this crate in place. Mutator does not link a directory named `coverage` into a worker (`SKIP_LINK` in `tools/mutator/src/workers.rs`), so the baseline fails on `src/coverage/`. I ran the gate on a scratch copy in `/tmp` where that directory is `src/cov` with `#[path = "cov/mod.rs"]` on the `mod` line. The line numbers stay the same. This is a limit of mutator, not a change of this work.
- Gates on the changed lines (T1 and T2 together, against `0d37c29`): `crapper --threshold 10` exit 0, `dryer --threshold 0.8` no candidates, `mutator --max-workers 2` exit 0 with 0 survivors and 0 uncovered sites.

## 2026-12-01: `--coverage-report` and the typed-form decision (CR-38)

- Wrote 16 black-box tests first in `tests/coverage_report.rs`. All failed with `Unknown option: --coverage-report`. The three parity tests (LCOV, Go, JaCoCo) also ran their `--use-existing-coverage` half first, which proved that the fixtures give nonzero coverage.
- `src/coverage/mod.rs`: the three readers `merge_go`, `merge_jacoco`, and `merge_lcov` now have a variant that takes a list of files, and the discovery versions call it with their path lists. `load_named_bundle` splits the named files by file name and uses the same readers. So discovery and named reports cannot drift. `src/cli.rs` parses the repeatable option, checks the conflicts first (so that the message `--coverage-report cannot be combined with <option>` wins), then the type of each name, and `coverage_bundle` loads the named bundle.
- One test case needed a rule: `--coverage-report` with `--coverage-only` and `--coverage-command` gives the message about `--coverage-only`, because `--coverage-command` is part of the `--coverage-only` mode.
- Typed form (plan step 8): not built, as decided. CR-38 says that a prefix such as `lcov:<path>` is not supported and that the file name sets the type. The decision about an empty set of reports is recorded too: zero options is a normal run, so a caller with no report path must not use the option.
- The help lists the option, and `PORT_ONLY_HELP` in `tests/recorded.rs` and `parity/run.py` has a fourth block. Added CR-38 and AC-49 to `docs/prd/crapper.md`, and the draft entry 5 to `docs/handoffs/coverage-release-fixes-draft.md`. Mads Madsen must approve it.
- Gates on the changed lines: `crapper --threshold 10` exit 0, `dryer --threshold 0.8` no candidates, `mutator --max-workers 2` exit 0 with 0 survivors and 0 uncovered sites. The mutator gate ran on the scratch copy with `src/cov`, as before (mutator does not link a `coverage` directory into a worker).

## 2026-12-01: parity test for the coverage options, and how `SF:` paths resolve (CR-36, CR-37, CR-38)

- Plan step 9. I read `lookup` and `candidates` in `src/coverage/paths.rs`. Crapper matches the `SF:` text of a record to the path of each source file. It tries the exact spellings first (relative, absolute, and each without a leading `src/`), then the best suffix match. It never uses the place of the report file, and it does not resolve a relative `SF:` path against the report directory. So a copy of a report in another directory, with the same name, gives the same result, and a caller needs to do nothing. Two keys with an equal rank give no coverage. mutator does the same with two spellings (relative and absolute) and no `src/`-stripped spelling. I wrote this into CR-38 (rule 8) and MU-37 (rule 10). The release notes and the skills still need it (plan step 11).
- Plan step 10. Added `tests/coverage_only_parity.rs` with 19 tests for the 13 cases. Each compares `--coverage-only` and `--coverage-report` with a normal `--coverage-command` run by exit code and snapshot bytes, with real LCOV, Go, and JaCoCo files. All 19 passed at the first run, because the features already existed. A first dryer run found one pair of helpers in the test file (score 0.83), and I merged them. Added AC-50 to `docs/prd/crapper.md`.
- Tests: `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`, and `dryer --threshold 0.8` on the new file pass. No production file changed, so the crapper and mutator gates have no changed line to check.

## 2026-12-01: final gates and parity run of the coverage release (CR-36, CR-37, CR-38)

- Plan step 12. Ran `cargo test`, `cargo clippy --all-targets -- -D warnings`, and `cargo fmt --check` on a clean worktree of the release commit. All passed.
- Ran `crapper --threshold 10`, `dryer --threshold 0.8`, and `mutator --max-workers 2` on the lines that the release changed in `src/cli.rs`, `src/runners/mod.rs`, and `src/coverage/mod.rs`. No finding. The first mutator run on `src/coverage/` reported every site as uncovered, because mutator does not link a directory named `coverage` into a worker. I ran it again on a scratch copy where the directory is called `src/cov`. It killed 4 mutants with no survivor.
- Ran the parity runner against the pinned original: 66 runs, 48 pass, 17 accepted differences, 1 skipped (`cr13-python`, no `coverage` tool on this host), 0 failed. It changed no file.
- Reason: the plan asks for the last gate and parity run before the release note. The five new `fixes.toml` entries stay drafts until Mads Madsen approves them.

## 2026-12-01: five approved fixes for the coverage release (CR-36, CR-37, CR-38)

- Mads Madsen approved the five drafts of `docs/handoffs/coverage-release-fixes-draft.md`. I added them to `parity/fixes.toml` with `approved_by = "Mads Madsen"`: `coverage-command-exit-code`, `coverage-command-killed-by-signal`, `coverage-command-start-failure`, `coverage-only`, and `coverage-report`.
- The five entries share one new fixture, `parity/fixtures/coverage-options`, a copy of `python`. The runner exempts a difference by fixture name, so a copy keeps the exemption away from the normal runs on `python`. The `target/` folder of the fixture needs `git add -f`, like the other fixtures.
- Added the five runs `fix-coverage-*` to `parity/coverage.toml`. The run of the start failure sets `PATH={project}/no-such-dir`, so no `sh` is found.
- Recorded the five outputs of the original with `parity/run.py --record --only <five ids>` in a scratch copy under `/tmp`, then copied only the five new folders into `parity/recorded/`. The original exits with 0 for the three command cases and with 1 for the two options.
- Added five tests to `tests/fixes.rs`, one for each entry. Each test fails on the recording of the original and passes on the port. `Outcome` has a new field `stderr`, because the failure line is on stderr. The test of `--coverage-only` expects exactly one line, the path of the report of the fixture. The draft expected an empty stdout, which is wrong for a fixture that holds a report.
- The full parity run on a scratch copy: 71 runs, 48 pass, 1 skipped (`cr13-python`), 22 accepted differences, 0 failed. `--check-meta` prints `meta ok`. The runner rewrote `parity/last-run.toml` with 71 runs.
- Checks: `cargo test` (562 tests), `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check`.

- CR-39 (issue 1): `crapper` scored an outer function at 0% when a nested closure had an unhit `BRDA` record, because the span of the outer function holds the branches of the closure. Loop branch `lagom-mode/nested-coverage`, base `1e9aeb6`.
- Wrote three tests in `src/analyze.rs` first. Two failed with outer coverage 0.0 instead of 100.0 and 6/7. The third (no nested function) passed and guards the old behavior.
- `analyze_files` now gives the spans of the nested entries of a file to `CoverageBundle::percent_for_excluding`. `span_totals` skips the lines in those spans for LCOV and Cloverage. `percent_for` keeps its signature. Go and JaCoCo are not changed.
- Added CR-39 and AC-51 to the PRD. I did not add a `fixes.toml` entry: `tests/meta.rs` (AC-24) requires that every entry has `approved_by`, and only Mads Madsen can add that. The entry needs approval and a parity recording first.

## 2026-12-09: one tree-sitter version in all three crates (CR-9, plan csharp-crapper Step T0)

- Reason: owner decision 2 of `plans/csharp-crapper.md` asks for tree-sitter 0.27.2 in all three crates, so that the C# steps add one grammar version everywhere. T0 changes no behavior, and the crate PRDs record no crate version, so the step names CR-9.
- Changed `Cargo.toml`: `tree-sitter = "0.27.2"`, and the grammar specs that dryer and mutator use: java 0.23.5, go 0.25.0, typescript 0.23.2, javascript 0.25.0, rust 0.24.2, python 0.25.0. A spec is a caret range, so the lock is the pin.
- Ran `cargo update -p tree-sitter --precise 0.27.2`. Only the `tree-sitter` entry of `Cargo.lock` changed: 0.25.10 to 0.27.2, with its checksum, and its dependency list lost `regex-syntax`. No grammar entry changed.
- One compile error: `src/languages/golang.rs:88` passed a `usize` from `named_child_count()` to `named_child`, which takes `u32` in 0.27. Added `as u32`, a type change only. No logic changed.
- Python pins stay: crates.io 0.25.0 in crapper and mutator, the git pin `26855ea` in dryer (the dryer wrapper reason, see the entry above). No C# grammar was added; Step C1 adds it.
- Proof (requirement R84, plan T0 items 1 and 4): `docs/evidence/csharp/t0-byte-proof.sh` builds the base binary (commit c8a1625) in a scratch copy under `/tmp`, builds the working-tree binary, and runs both on each of the 64 runs of `parity/coverage.toml` that need no host tool, on a copy of the whole `tools/` tree, and on an error corpus of 21 files: a missing closing brace or bracket, an open string, and a stray token for each tree-sitter grammar of crapper (Java, Go, Python, Rust, TypeScript, TSX, and JavaScript). It keeps each exit code, stdout, stderr, and `.metrics/crap.edn`, and compares the exit code, the stdout, and the snapshot with `cmp`. All 86 cases were the same. Raw outputs are in `/tmp/csharp-crapper-t0-proof/`.
- The `after` phase walks the union of the case names of both phases and exits with status 1 when a case differs or only one phase recorded it. Before, it walked only the cases that the `after` phase wrote and always exited 0, so a case that only the `before` phase recorded went unseen and the script still passed.
- Parity: `python3.12 parity/run.py` gave `SUMMARY runs=71 pass=48 skip=1 diff=22 failed=0` and `RESULT pass` with the new binary, and the same two lines with the base binary (`--port-bin`). `parity/last-run.toml` did not change.
- Other checks: `cargo test` 566 passed with no test edit, `cargo clippy --all-targets` no issues, `cargo fmt --check` clean.

## 2026-12-09: the T0 proof holds each tree-sitter grammar of crapper (CR-9, requirement R84)

- Reason: the first error corpus took one broken source for each of the six languages of the original crapper. Clojure has no tree-sitter grammar in crapper, so its three broken sources could not show the runtime change. JavaScript and TSX of the port had no case in the corpus. The corpus now holds 21 files, three for each of the seven tree-sitter grammars of crapper: Java, Go, Python, Rust, TypeScript, TSX, and JavaScript. TSX uses a small inline source, because the fixtures hold no `.tsx` file.
- The `after` phase now compares the union of the case names of both phases, and it exits with status 1 when a case differs or only one phase recorded it. A scratch run of a split pair proved that the old loop missed a case that only the `before` phase recorded and still exited 0.
- Result: `docs/evidence/csharp/t0-byte-proof.sh` compared 86 of 86 cases the same and exited 0: 64 parity runs that need no host tool, the `tools/` copy, and the 21 corpus files. The raw outputs of both phases are in `/tmp/csharp-crapper-t0-proof/`. The proof paragraph of the entry above names this corpus and these 86 cases.

