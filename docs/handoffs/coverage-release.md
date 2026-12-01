# Release notes: coverage options of crapper and mutator

Status: draft for review. The source tree of the three tools is final for the three features. Four things are still open: the approval of the `fixes.toml` entries (section 7), the parity runs against the original tools, the last gate run (section "Gates"), and a refresh of this note after the last tool commit. A commit under `tools/` after this note changes the changelog count and the hashes, so run these steps again then.

## 1. Release id and commit

- Release id: `coverage-1`.
- Tool source commit: `03610899d90d6fe7b574a79689d265e5ae728dd7`. The binaries in section 3 were built from this tree. The one later commit under `tools/`, `87b31a061373a9b4098802afa03a26a30749de99`, changes only the three `LOG.md` files, so the binaries do not change.
- The skills and this note are in the commit that follows it. Find that commit with `git log -1 -- docs/handoffs/coverage-release.md`.

## 2. Install

You need the repository at the commit of section 1, the Rust stable toolchain, and a C compiler.

1. Build and install the three tools. Run each command in the root of the repository.

   ```bash
   for tool in crapper dryer mutator; do
     (cd tools/$tool && cargo build --release)
     install -m 755 tools/$tool/target/release/$tool ~/.cargo/bin/$tool
   done
   ```

2. Make sure that the installed tools are the new ones. Both commands must print a line.

   ```bash
   crapper --help | grep -F -- --coverage-only
   mutator --help | grep -F -- --coverage-report
   ```

3. Copy the skills. Run this command in the root of the repository. It replaces the four folders.

   ```bash
   for skill in crapper dryer lagom-mode mutator; do
     rsync -a --delete skills/$skill/ ~/.omp/agent/lagom-mode/$skill/
   done
   ```

4. Make sure that the hashes of section 3 match: `shasum -a 256 ~/.cargo/bin/crapper ~/.cargo/bin/dryer ~/.cargo/bin/mutator`. A build on another host or another toolchain gives other bytes. In that case, compare the `--help` text with section 5 and not the hash.

## 3. SHA-256 of the binaries

The hashes are of the release builds on the build host (macOS, arm64) at the commit of section 1.

| Binary | SHA-256 |
| --- | --- |
| `crapper` | `cd9bcedc9c637f6691cdf0ebf255772c8d1d459d3722bb4aa8cabc0b33f77edf` |
| `mutator` | `f737eceeef02f335d5ddd783df1e3cc16d276be5e3cc3d3f61c9a8d47b81d487` |
| `dryer` | `13836b58cec5e778f75aa2d4be0bc6a39d5cea2831d960df6361821fcb82013b` |

`dryer` has no new feature in this release. Its binary ships because the changelog below holds dryer commits that change its output. The hash of dryer differs when the same tree builds in another directory, so compare its `--help` text with the tool skills when it does not match.

## 4. The reserved exit code, the failure line, and the flag names

- Reserved exit code: `4`. Both tools use it. No other result of either tool uses it. The Git passthrough codes of both tools do not change.
- Failure line, on stderr, as the first line after the command ends:

  ```
  Coverage command failed: <reason>
  ```

  The reason is `exited with code N`, `killed by signal N`, or `could not start: <system error>`. If only a child of the command dies from a signal, `sh` ends with 128 plus the signal, and the line reads `exited with code 137` for `SIGKILL`. The line reads `killed by signal 9` only when the `sh` process itself dies, for example with `kill -9 $$`.
- Flags: `--coverage-only` and `--coverage-report <path>`, in both tools. The old flag `--coverage-command` keeps its name.

### What changed for a caller

1. A failed explicit `--coverage-command` exits 4. Before this release, crapper exited 0 (or 2 with `--threshold`) after a warning and scored every function at 0%, and mutator exited with the code of the command or with 128 plus the signal. This is a breaking change. A caller that read code 2 or 3 of mutator as a baseline failure or a survivor must read code 4 first. crapper writes no table and no snapshot after a failure. mutator runs no baseline and no mutant, and it leaves the snapshots as they are. mutator prints the last 20 lines of the output after the failure line, except after `could not start:`.
2. A normal run with `--use-existing-coverage` (both tools) or `--scan` (mutator) does not run `--coverage-command`. A failing command gives no failure there. This is as before.
3. `--coverage-command ''` and a value that starts with `-` are still a usage error with exit 1 and the message `--coverage-command requires a value`.
4. The coverage tools that a tool starts by itself, with no `--coverage-command`, are not changed. A failure of one of them is still a warning, and every function or site scores 0%.

### `--coverage-only`

- It needs `--coverage-command`. It cannot be combined with `--no-coverage` or `--use-existing-coverage`, and in mutator not with `--scan`. Each of these exits 1.
- It selects the source files as a normal run does, so `--changed`, paths, and filters have an effect. If no source file is selected, the command does not run, stdout is empty, stderr has the note `No source files. The coverage command did not run.`, and the exit is 0. A command that exits 0 and writes no report also gives an empty stdout, but with no note.
- Otherwise it runs the command once with `sh -c` in the project root. The stdout of the command goes to stderr. The command has no time limit, so a hung command hangs the tool. The caller sets the time limit.
- On success it prints one absolute path on each line of stdout, for each report file that exists and is not empty. Each real file is listed once, and the first path wins. The order is Go profile, JaCoCo, LCOV, then Cloverage HTML. A stale report in a discovery place is listed too, because a normal run reads it.
- mutator lists only the reports that match the languages of the selected files: JaCoCo for Java, Go profiles for Go, LCOV and Cloverage HTML for Clojure, and LCOV for the other languages.
- It writes no snapshot. crapper does not score. mutator runs no restore, no baseline, and no mutant. `--lines`, `--threshold`, `--max-workers`, and `--test-command` have no effect.

### `--coverage-report <path>`

- The option can repeat. A relative path is relative to `--root`. An absolute path stays as it is.
- The file name sets the type: `lcov.info`, `coverage.out` (Go), or `jacoco.xml`. Any other name, and any `.html` path, exits 1 with `Report type is not supported: <path>`. There is no typed form such as `lcov:<path>`.
- The tool reads only the named files, in the given order, each real file once. A later LCOV file replaces the record of an earlier file for the same source file. The tool runs no coverage tool and no coverage command. The rest of the run is a normal run.
- It cannot be combined with `--coverage-command`, `--use-existing-coverage`, `--no-coverage`, or `--coverage-only`, and in mutator not with `--scan`. Each of these exits 1.
- A missing or empty named file gives no coverage and no error. crapper exits 1 for a malformed Go profile or JaCoCo report. mutator skips a malformed Go profile. Both are as for a report that a normal run finds.
- A caller with no report path must not use the option. A run with zero `--coverage-report` options is a normal run, and it starts the default coverage tools. A normal run with no reports writes a snapshot, and a skipped tool writes none.
- mutator reads the named files with the language rule of a normal run: Java reads only JaCoCo files, Go only Go profiles, and the other languages only LCOV files. A named file of another type is ignored.
- mutator refuses the option when a selected file is a Clojure file. A normal run reads Cloverage HTML for Clojure, and HTML is not a supported type. mutator exits 1 with `--coverage-report is not supported for Clojure files`. The caller uses another way to get coverage for Clojure.

### How `SF:` paths resolve

Both tools match the `SF:` text of an LCOV record to the path of each source file. They try the exact spelling first, then the best suffix. Neither tool uses the place of the report file, and neither resolves a relative `SF:` path against the directory of the report. So a copy of a report in another directory, with the same name, gives the same result. The caller needs to do nothing. Two equally good keys give no coverage for the file. There is one difference between the tools: crapper also tries the spelling without a leading `src/`, and mutator does not.

## 5. Full `--help` text

### crapper

```text
Usage: crapper [options] [path-or-filter ...]

Detect the language of each source file and score it with the CRAP metric
CRAP = CC² × (1 − coverage)³ + CC. Writes .metrics/crap.edn for uml-viewer
and prints a report sorted worst first.

Languages: Clojure (.clj .cljc .cljs .bb), Java (.java), Go (.go),
TypeScript and JavaScript (.ts .tsx .mts .cts .js .jsx .mjs .cjs),
Rust (.rs), Python (.py).

Options:
  -h, --help                    Print this help and exit.
  --root <path>                 Project root. Metrics are written here.
                                Default: the current directory.
  -s, --source-root <path>      Walk this tree instead of the project root.
                                May be repeated.
  --changed                     Analyze added and modified source files from
                                git status.
  --no-coverage                 Score complexity only. Coverage and CRAP are N/A.
  --use-existing-coverage       Read coverage already on disk. Do not rerun tests.
  --coverage-command <cmd>      Run this command instead of the per-language
                                coverage tools, then read the reports it wrote.
  --coverage-only               Run --coverage-command, print the paths of the
                                reports it wrote, one per line, and stop.
  --coverage-report <path>      Read this coverage report instead of running
                                coverage. May be repeated. The file name sets
                                the type: lcov.info, coverage.out, jacoco.xml.
  --threshold <number>          Exit 2 when the worst CRAP score is above this.
  --lines <n,n,...>             Score only the functions that contain one of
                                these source lines. The report, the snapshot,
                                and --threshold see only those functions.

Exit codes:
  0  success
  1  usage error or another failure
  2  the worst CRAP score is above --threshold
  4  coverage command failed

Arguments:
  path              File or directory to analyze. Test paths are included when
                    you name them explicitly.
  filter            When the argument is not a path, only source files whose
                    path contains this text are analyzed.

With no paths, source files under the project root are analyzed. Directories
named .clj-kondo, .git, .hg, .idea, .metrics, .svn, .venv, __pycache__, __tests__, build, coverage, dist, node_modules, out, spec, specs, target, test, testdata, tests, vendor, venv are skipped, as are *_test.go, *_test.clj, *_test.cljc, *_test.cljs, *_test.bb, *.test.ts, *.spec.ts, *.test.tsx, *.spec.tsx, *.test.mts, *.spec.mts, *.test.cts, *.spec.cts, *.test.js, *.spec.js, *.test.jsx, *.spec.jsx, *.test.mjs, *.spec.mjs, *.test.cjs, *.spec.cjs, test_*.py, *_test.py, conftest.py.

Coverage, when it is produced:
  Clojure      clj -M:cov --lcov, then Cloverage form counts or LCOV
  Java         Maven JaCoCo instruction coverage, for each pom.xml module
  Go           go test ./... -coverprofile=...
  TypeScript   npm run coverage, Vitest's own LCOV, or c8 around npm test
  Rust         cargo llvm-cov, or cargo tarpaulin, in the nearest Cargo.toml
  Python       coverage.py LCOV, via pytest or unittest, per project

uml-viewer joins .metrics/crap.edn on :namespace and :name.
  Clojure      the ns, and the defn name
  Java         package.Class, and the method name
  Go           import path, or import.path.Receiver for methods
  TypeScript   dotted module path, or module.Class for methods
  Rust         crate::module, or crate::module::Type for methods
  Python       dotted module path, or module.Class for methods
```

### mutator

```text
Usage: mutator [options] [path-or-filter ...]

Discover mutation sites in Clojure, Java, Go, TypeScript, JavaScript, Rust,
and Python, run the project's tests against each one, and write
`.metrics/mutate` for uml-viewer. Namespaces and function names are the ones
crapper writes into `.metrics/crap.edn`.

A form id is `defn/<name>` or, for a private operation, `defn-/<name>`.
uml-viewer joins that name to the operation and joins `:namespace` to the
class.

Options:
  -h, --help                    Print this help and exit.
  --root <path>                 Project root. Metrics are written here.
                                Default: the current directory.
  -s, --source-root <path>      Walk this tree instead of the project root.
                                May be repeated.
  --changed                     Mutate added and modified source files from
                                git status.
  --scan                        List mutation sites. Do not run tests or
                                write metrics.
  --mutate-all                  Run every covered site, including ones the
                                last snapshot already killed.
  --since-last-run              Run survivors and sites in new or rewritten
                                functions. This is the default when a snapshot
                                exists.
  --lines <n,n,...>             Run only mutations on these source lines.
  --no-coverage                 Treat every site as covered.
  --use-existing-coverage       Read coverage already on disk. Same as
                                --reuse-coverage.
  --reuse-coverage              Read coverage already on disk.
  --coverage-command <cmd>      Run this command instead of the per-language
                                coverage tools, then read the reports it wrote.
  --coverage-only               Run --coverage-command, print the paths of the
                                reports it wrote, one per line, and stop.
  --coverage-report <path>      Read this coverage report instead of running
                                coverage. May be repeated. The file name sets
                                the type: lcov.info, coverage.out, jacoco.xml.
  --test-command <cmd>          Run this command for the baseline and every
                                mutant. The working directory is the project
                                root.
  --timeout-factor <number>     Mutant timeout, as a multiple of the baseline
                                duration. Default: 10. The timeout is at least
                                2 seconds.
  --mutation-warning <number>   Warn when a file selects more covered sites
                                than this. Default: 50.
  --max-workers <number>        Run at most this many mutants of one file at
                                once. Default: half the cores, at least one.
                                The run uses the smaller of this limit, half
                                the cores, and the number of selected sites.
  --max-memory-mb <number>      Kill a mutant test run when its process group
                                uses more than this many MiB of resident
                                memory. Default: 4096. 0 turns the limit off.
                                The baseline run has no limit.
  --verbose                     Print each test command and each mutant.

Arguments:
  path              File or directory to mutate. Test paths are skipped.
  filter            When the argument is not a path, only source files whose
                    path contains this text are mutated.

With no paths, source files under the project root are mutated. Directories
named .clj-kondo, .git, .hg, .idea, .metrics, .svn, .venv, __pycache__, __tests__, build, coverage, dist, node_modules, out, spec, specs, target, test, testdata, tests, vendor, and venv are skipped.

The default, once a snapshot exists, reruns survivors and sites in functions
whose text changed. Killed mutants in unchanged functions are kept.

Selected mutants of one file run at the same time, at most one worker per two
cores, even when --max-workers asks for more. A worker is a symlink overlay under
target/mutation-workers with its own copy of the mutated file. The project
tree is left unchanged. A copy left under target/mutator-backup/ by an
interrupted older run is restored before a non-scan run.

Exit codes:
  0  every executed mutant was killed, or there was nothing to run
  1  usage error
  2  baseline tests failed
  3  at least one mutant survived
  4  coverage command failed

Coverage, when it is produced, uses the same commands as crapper:
  Clojure      clj -M:cov --lcov
  Java         Maven JaCoCo
  Go           go test ./... -coverprofile=...
  TypeScript   npm run coverage, Vitest, or c8
  Rust         cargo llvm-cov or cargo tarpaulin
  Python       coverage.py LCOV

A site on a line the report does not mark as hit is uncovered and is not run.
```

## 6. Changelog: every tool commit since the installed build

The installed build is at commit `9130296` (`91302965ea2b66c574968d89d7dbc2a97d539a46`, dated 2026-11-28 00:26:41). This base is an inference. The commit is dated 00:26:41, and the installed binaries are dated 00:29. The caller gave no hash of the installed binary. If the base is different, the list below changes.

The list has one line for each commit under `tools/` since that commit. It was made with `git rev-list --no-commit-header --format='%h %ci %s' 9130296..HEAD -- tools`, and the tags come from the diff of each commit, not from its subject. Each line ends with one or more tags:

- `names`: the name of a function or an entry changes.
- `ids`: a form id or a storage name changes.
- `waivers`: an existing mutant waiver can stop matching, for example because a nested function became its own form or a name changed.
- `dryer`: the output or the pairing of dryer changes.
- `none`: logs, docs, approvals, tests, pins, parity runs, and changes with no effect on a caller.

Warning: an existing waiver can stop matching. A waiver matches a mutant on its form id and on a hash. The tools give no warning when a waiver stops matching. After you install this release, run each gate once and read each new survivor. Treat a survivor in a function that has a nested function, a Go declaration list, a generator, a Rust trait impl, or a Clojure `comment`, `quote`, or `#_` form as a possible waiver that no longer matches.

The first ten lines are the commits of this release. Two merge commits (`26aeed1` and `d8b17e0`) carry no change of their own.

- 87b31a0 crapper, dryer, mutator: log the final gates and parity runs of the coverage release (CR-36, CR-37, CR-38, MU-35, MU-36, MU-37) [none]
- 0361089 mutator: parity test for --coverage-only and --coverage-report (MU-35, MU-36, MU-37) [none]
- 55bdfce crapper: parity test for --coverage-only and --coverage-report (CR-36, CR-37, CR-38) [none]
- a96482e mutator: add --coverage-report (MU-37) [none]
- 4fb88f8 crapper: add --coverage-report (CR-38) [none]
- 4023e5a mutator: add --coverage-only (MU-36) [none]
- 40b4657 crapper: add --coverage-only (CR-37) [none]
- ba69197 crapper: exit 4 when the explicit coverage command fails (CR-36, CR-13, CR-3) [none]
- 71c35cb mutator: exit 4 when the explicit coverage command fails (MU-35, MU-3, MU-20) [none]
- 478705b mutator: delete dead cover_run::run_custom (MU-12) [none]
- 135bcdf crapper, dryer, mutator: run the parity runners against the pinned originals (CR-PB-2, DR-PB-2, MU-PB-2) [none]
- cc6f808 mutator: approve the four older worker fixes entries (MU-PB-6) [none]
- a640545 crapper, dryer, mutator: approve the nested-function fixes entries (CR-28 to CR-35, DR-17, DR-18, MU-31 to MU-34) [none]
- 4ac08b8 mutator: drop an equivalent condition in the Python route flag, log (MU-34) [none]
- d342bbf dryer: one-name Go declaration is the form, several names give the literals, log (DR-17) [waivers,dryer]
- c19e5ff crapper: log, README, and module doc of the review fixes B (CR-21, CR-29, CR-30, CR-33) [none]
- 627cb0c mutator: same Rust names as crapper for trait impls and reference self types (MU-32, MU-33) [names,waivers]
- 2b7b3e1 crapper: Rust trait impls name their helpers, reference self types keep the receiver, local impl methods leave the enclosing complexity (CR-29) [names,waivers]
- cddf4fa mutator: the form id holds a storage name and privacy reads the declared identifier (MU-34) [ids]
- 56d6d16 dryer: Go bound literals follow CR-33 (DR-17) [dryer,waivers]
- 036149f mutator: a comment in a Go declaration list does not shift the names (MU-32, MU-33) [names,waivers]
- a4bd9b6 crapper: a comment in a Go declaration list does not shift the names (CR-33) [names,waivers]
- f7fc275 dryer: generators and JavaScript class fields are forms (DR-17) [dryer,waivers]
- 65bd32d mutator: a generator is a function (MU-32, MU-33) [names,waivers]
- 5048a50 crapper: a generator is a function (CR-21, CR-30) [names,waivers]
- 6aebda2 dryer: log of the Clojure hidden forms change (DR-17) [none]
- aac3af4 mutator: log of the review fixes for Rust test code sites, Clojure hidden forms, and the naming corpus [none]
- 130f7b9 crapper: log of the review fixes for Java names, Clojure hidden forms, and the naming corpus [none]
- 3717e35 mutator: a comment between a quote and its form keeps the quote pending (MU-33, CR-34) [none]
- 24539fe crapper: pass the quote itself to masked_form_end (CR-34) [none]
- e1cce80 dryer: pin that a quote inside a symbol still hides the next form (DR-17) [none]
- be0e6ec mutator: same cases for the quote rule, synced corpus (MU-33, CR-34) [none]
- be8e877 crapper: symbol character rule for a quote, and more corpus cases (CR-34, CR-35) [none]
- 70b657c dryer: pin metadata after a quote (DR-17, CR-34) [none]
- 58c2d0a mutator: pin metadata after a quote and sync the corpus (MU-33, CR-34) [none]
- 784bfe4 crapper: pin metadata after a quote and skip the identity check when regenerating (CR-34, CR-35) [none]
- d49f396 crapper, mutator: one naming corpus that both crates check (CR-35, MU-33) [none]
- cd6cc63 dryer: Clojure nested forms follow the hidden form policy (DR-17, CR-34) [dryer,waivers]
- c47239e mutator: Clojure scanner follows the hidden form policy (MU-33, CR-34) [waivers]
- b88461b crapper: Clojure hidden forms and top-level names (CR-31, CR-34) [names,waivers]
- 094190d mutator: no site in a test fn or test mod nested in a production fn (MU-26, MU-31) [waivers]
- d3ba1f7 crapper: pin that a test fn in a production fn adds no decision point (CR-29, CR-25) [none]
- f5c8e98 crapper: Java binary names keep the member class of a local class (CR-32) [ids]
- 14ecf0a docs: fix review findings on IDs and wording (CR-27, CR-28, CR-33, MU-31, MU-32, DR-NFR-5) [none]
- f960247 mutator: PRD, README, fixes entry, and log for the naming parity with crapper (MU-33) [none]
- 6df2538 mutator: Clojure scanner reads comment, quote, discard, and #() like crapper (MU-33, CR-31) [names,waivers]
- f2e2f32 mutator: TypeScript and JavaScript scanner gives the entries of crapper (MU-33, CR-21, CR-30) [names,waivers]
- 2ecd09b mutator: Python route labels name a nested function like crapper (MU-33, CR-22) [names,waivers]
- f31972a mutator: differential naming test, and the Go and Rust scanners name the same functions as crapper (MU-33) [names,waivers]
- 2bab255 crapper: a method of an impl in a test function makes no entry (CR-29, CR-25) [waivers]
- 26aeed1 merge: Merge branch 'lagom-mode/nested-mutator' [none]
- d8b17e0 merge: Merge branch 'lagom-mode/nested-dryer' [none]
- 4d87ec2 mutator: log the nested-function work and its gates (MU-31, MU-32) [none]
- 062ec9d crapper: meet the quality gates for the nested-function entries (CR-31, CR-32, CR-33) [none]
- 958c14d mutator: kill the survivors of the nested-function gate (MU-31) [none]
- e21fc95 mutator: add the nested-functions fix, parity fixture, and run; PRD MU-31, MU-32, AC-26 to AC-30; README (MU-31, MU-32) [none]
- 65c9206 mutator: read the own name for privacy and test binding of nested entries end to end (MU-31, AC-26, AC-27, AC-28, AC-30) [ids]
- ce941bc mutator: make a letfn binding, named fn, and inner defn its own entry in Clojure (MU-31, MU-32) [names,waivers]
- 94c338d mutator: make a method of a local or anonymous Java class its own entry (MU-31, MU-32) [waivers]
- 9f5f263 mutator: make a named Go function literal inside a function its own entry (MU-31, MU-32) [names,waivers]
- 4343ebd mutator: make a nested TypeScript or JavaScript function its own entry (MU-31, MU-32) [waivers]
- c88e264 mutator: make a nested Rust fn item its own entry (MU-31, MU-32) [waivers]
- 2ed651a mutator: make a nested Python function its own entry (MU-31, MU-32) [waivers]
- 63b0b9c dryer: PRD, README, and log for nested function forms (DR-17, DR-18, AC-17, AC-18) [none]
- 2c74402 dryer: parity fixtures, cases, and pending fixes entries for DR-17 and DR-18 [none]
- 5a90c76 dryer: compare each named nested function as its own form (DR-17) [dryer,waivers]
- 47ad6a8 dryer: never pair a form with a form that holds it (DR-18) [dryer,waivers]
- 7f977c0 crapper: make each named nested Clojure function its own entry (CR-31, AC-42) [waivers]
- 5982659 crapper: make each method of a local or anonymous Java class its own entry (CR-32, AC-43) [waivers]
- 08b0ce5 crapper: make each named nested TypeScript and JavaScript function its own entry (CR-30, AC-41) [waivers]
- 43fc6c5 crapper: make each named Go function literal inside a function its own entry (CR-33, AC-44) [waivers]
- 6cd89f5 crapper: make each nested Rust fn its own entry (CR-29, AC-40) [waivers]
- 4beb7cd crapper: make each ordinary nested Python function its own entry (CR-28, AC-39) [waivers]

## 7. Approval

Mads Madsen has not approved the `fixes.toml` entries yet, so this release is not complete. Each of these entries needs the approval.

- crapper (drafts in `docs/handoffs/coverage-release-fixes-draft.md`, not yet in `tools/crapper/parity/fixes.toml`): `coverage-command-exit-code`, `coverage-command-killed-by-signal`, `coverage-command-start-failure`, `coverage-only`, `coverage-report`. An entry gets `approved_by = "Mads Madsen"` in the same commit that adds its fixture, its recording under `parity/recorded/`, and its test.
- mutator (in `tools/mutator/parity/fixes.toml`, without `approved`): `coverage-command-exit-code`, `coverage-command-killed-by-signal`, `coverage-command-start-failure`, `coverage-only`, `coverage-report`. After the approval, each gets `approved = true`, and `parity/test_status.py` names the approved ids.

Mads Madsen also decides these points. The notes follow the defaults of the plan.

1. The reserved code is 4, and the Git passthrough codes stay as they are.
2. There is no typed form `--coverage-report lcov:<path>`.
3. `--coverage-only` is a conflict with `--use-existing-coverage`.
4. The second, dead `run_custom` of mutator is deleted.
5. A malformed Go or JaCoCo report: each tool stays as it is.
6. An empty `--coverage-command ''` stays a usage error. The request assumed that it runs. Both tools rejected it before this release.
7. The failure line is the first line that the tool prints after the command ends.
8. A normal run with `--use-existing-coverage` or `--scan` does not run the command.
9. With no source file, the tool exits 0 before the command runs.
10. The coverage command has no time limit.
11. `--coverage-report` has no form for an empty set. A normal run with no reports writes a snapshot, and a skipped tool writes none.
12. `--coverage-report` for Clojure in mutator is refused with exit 1. The rule is stricter than needed, because a normal run falls back to LCOV when no Cloverage HTML matches. Mads Madsen can relax it.

When the approval is complete, this section must say so in one sentence that names each approved entry.

## Gates

The final run was done on a clean worktree of the commit in section 1, with release builds of the three tools. The gate commands ran on the lines that the release changed in each source file (`git diff -U0 0d37c29 HEAD`). The files are `src/cli.rs`, `src/runners/mod.rs`, and `src/coverage/mod.rs` of crapper, and `src/cli.rs`, `src/cover_run.rs`, `src/coverage.rs`, `src/runner.rs`, and `src/workers.rs` of mutator.

| Gate | Result |
| --- | --- |
| `cargo test`, `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` in `tools/crapper`, `tools/mutator`, and `tools/dryer` | all three crates pass |
| `dryer --threshold 0.8` on the changed files of crapper and of mutator | exit 0, no pair |
| `crapper --threshold 10 --lines <changed lines>` on each of the eight files | exit 0 for each file |
| `mutator --max-workers 2 --lines <changed lines>` on the three crapper files | exit 0. 8 mutants killed in `cli.rs`, 2 in `runners/mod.rs`, 4 in `coverage/mod.rs`. No survivor, nothing uncovered |
| `mutator --max-workers 2 --lines <changed lines>` on the five mutator files | exit 0. 18 mutants killed in `cli.rs`, 5 in `coverage.rs`. `cover_run.rs`, `runner.rs`, and `workers.rs` have no mutation site on the changed lines. No survivor, nothing uncovered |

Two limits showed up. Neither is part of this release.

1. mutator does not link a directory named `coverage` into a worker (`SKIP_LINK` in `tools/mutator/src/workers.rs`). So the mutator gate fails its baseline on `src/coverage/` of crapper, and it still exits 0 with every site reported as uncovered. The gate for crapper's `src/coverage/mod.rs` ran on a scratch copy where that directory is called `src/cov`, with `#[path = "cov/mod.rs"]` on the `mod` line.
2. The mutator unit test `mu_10_vitest_package_uses_its_own_coverage_not_c8` fails when the random name of its temp directory contains `c8`. It passed in this run. Run the suite again when it fails for this reason.

### Parity runners

The runners ran against the pinned originals, in a scratch worktree. None of them changed a file in the repository.

| Tool | Result |
| --- | --- |
| dryer | 41 cases, 0 failed, 11 accepted differences. The original needs `tree-sitter==0.26.1` and `tree-sitter-language-pack==1.25.0`. With the newest grammar bundle, five cases fail, as `tools/dryer/LOG.md` says. |
| crapper | 66 runs, 48 pass, 17 accepted differences, 1 skipped (`cr13-python`, because this host has no `coverage` tool), 0 failed. |
| mutator | 42 runs, 36 pass, 4 accepted differences, 2 fail. The two failures are `flag-help-short` and `flag-help-long`. The help text of the port has the new options and the line `4  coverage command failed`. These differences name `coverage-command-exit-code`, `coverage-only`, and `coverage-report`, which are not approved. So the runner does not accept them. The other 40 runs are pass or accepted. |

The mutator runner needs an absolute `MUTATOR_BIN`, because runs happen in copies of the fixture. The dryer runner needs an absolute `--port`, for the same reason, and Python 3.10 or later.

### Exit criteria of the plan

I ran all 43 criteria. Criteria 10, 11, and 37 failed in my first batch run only because of a quoting error of my script. They pass when run alone. 39 criteria pass. These four do not pass yet.

1. Criterion 20 fails until the approval. The mutator parity runner fails the two help runs until the three ids `coverage-command-exit-code`, `coverage-only`, and `coverage-report` get `approved = true`. The command also uses a relative `MUTATOR_BIN`, which fails in the fixture copies, so the run above used an absolute path.
2. Criterion 36 fails until the approval. The crapper `fixes.toml` has 17 entries and needs 22. The five drafts are in `docs/handoffs/coverage-release-fixes-draft.md`.
3. Criterion 41 needs the approval sentence of section 7.
4. Criterion 19 fails as written, because `python3` is Python 3.9 on this host and the dryer runner needs the arguments `--port` and `--original`. In its working form, with Python 3.12 and those arguments, the dryer run passes.
