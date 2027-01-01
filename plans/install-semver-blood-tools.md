# Plan: versions, one install command, and Blood versions of the tools

Status: draft for review. Owner and approver: Mads Madsen.

## 1. Goal

1. A user installs or upgrades the four skills and the three tools with one documented command.
2. Each tool has a Rust version and a Blood version. The install uses the Blood version by default.
3. The repository uses Semantic Versioning (SemVer, https://semver.org). Each skill and each tool has its own version, and all of them have the same major number.

## 2. State today

- The README gives three `cargo install` commands and one `cp` command. It has no upgrade steps.
- The three crates all say `0.1.0`. No Git tag exists on GitHub. `crapper --version`, `dryer --version` and `mutator --version` print `Unknown option: --version`.
- A skill cannot find out which version of a tool is installed. Two skills tell the agent to search the `--help` text instead.
- No Blood version of a tool exists. The tools can read `.blood` files, but all three are written in Rust.

The port is the large part of this plan. This is the Rust code without its unit tests:

|Tool|Lines to port|
|---|---|
|dryer|3,271|
|crapper|9,491|
|mutator|18,935|

## 3. Decisions

Mads Madsen decided items 1, 2 and 6 on 2027-01-01. The other items are proposals of this plan, and each has a reason.

1. **Blood becomes the default when all three Blood tools pass the same checks as the Rust tools.** Until then, the install uses Rust. A default that points to a missing or different tool breaks the gates.
2. **All skills and tools have the same major number. Each has its own minor and patch number.** For example, `dryer 1.0.3`, `crapper 1.2.0` and the skill `lagom-mode 1.1.0` belong together. The Rust and Blood versions of one tool share one version, because they behave the same.
3. **The install runs from a checkout of a release tag.** The user clones the repository and runs `./install.sh`. The user can read the script first, and the script has no download code for the repository.
4. **The install never changes from Blood to Rust by itself.** If Blood cannot run on the host, the script stops and names `--impl rust`. Otherwise two hosts could run different tools without a sign of it.
5. **The Rust tools stay in place and stay supported.** They keep their folders, so `cargo install --git` still works. The Blood code goes in `tools/<tool>/blood/`.
6. **Both versions of each tool are maintained permanently.** Each behavior change lands in both versions in the same release. So each later change needs two implementations.
7. **The Blood tools call the C library of tree-sitter.** They do not use the `tree_sitter` package of Blood. Section 4 gives the reason.
8. **The first release is `1.0.0`.** SemVer lets any `0.x` release break its users. So with major number 0, an equal major number would promise nothing. Version 1.0.0 promises a stable interface. It does not say that the acceptance runs in section 6 of `docs/PRD.md` are done.
9. **Each release has one Git tag for the whole set.** The set has its own version in the file `VERSION`, with the same major number. A user needs one tag to get skills and tools that were tested together.

## 4. Evidence

These results come from temporary test programs, on macOS arm64 with Blood 0.0.29. The programs are deleted. Part 2 writes the comparison again as a test.

1. A Blood program linked tree-sitter 0.27.2 and the grammars of the eight languages that use one. Clojure has its own reader in the tools. The Blood program and a Rust program parsed the same 304 source files of this repository. The two outputs were byte-identical, with 997,521 syntax nodes. The files were Rust, Python, TypeScript, TSX, Go, Java and C#. JavaScript and Blood grammars linked, but no file tested them.
2. Both programs took 0.6 seconds for the 304 files.
3. The `tree_sitter` package of Blood cannot replace the C library. Its README says that it has no scanner for languages other than JavaScript, and that it recovers from syntax errors in a different way. The trees would differ.
4. Blood refuses a C source path outside its package (`a path stays inside its package`). So each Blood package needs its own copy of the grammars.
5. The unpacked grammars take 87 MB. The downloads take 3.6 MB. `Cargo.lock` of crapper already holds the SHA-256 checksum of each download, and all nine checksums matched.
6. `blood test` takes 5.3 seconds when it compiles the grammars. It takes 0.4 seconds when it links them as a prebuilt library. mutator runs the tests once for each mutant, so the prebuilt library is necessary.
7. `blood-cov` reports coverage for a package that calls C code on Blood 0.0.29.
8. Blood can start a child in its own process group, set a time limit, and watch `SIGINT`, `SIGTERM`, `SIGHUP` and `SIGQUIT`. mutator needs all of these. No test program ran them yet.
9. The parity runners already accept another binary: `--port-bin` (crapper), `--port` (dryer) and `MUTATOR_BIN` (mutator).

## 5. Limits of the Blood version

The README states these limits next to the install command.

|Need|Rust version|Blood version|
|---|---|---|
|macOS arm64|14 or later|15 or later|
|Linux x86_64|any x86_64 processor|x86-64-v3 processor (about 2013 or later)|
|Linux arm64|yes|yes|
|Compiler|Rust stable and a C compiler|Blood 0.0.29 and Clang 16 or later|

Blood is not stable before its version 1.0. Each `package.blood` pins one Blood version with `toolchain`. A change of the pin is a separate commit that passes all the checks of Part 5.

## 6. Order of work

```mermaid
flowchart LR
  P1[Part 1: versions and install] --> P2[Part 2: dryer in Blood]
  P2 --> P3[Part 3: crapper in Blood]
  P3 --> P4[Part 4: mutator in Blood]
  P4 --> P5[Part 5: Blood as the default]
```

Each part is one `/implement` run and one release. Before a part starts, its section and its exit criteria move to a plan file of their own. Part 1 has one: `plans/versions-and-install.md`. The C# work used the same split, because the dryer gate of `/implement` compares all changed files, and two tools can hold similar code on purpose.

|Part|Release|
|---|---|
|1|Set `1.0.0`. Each skill and tool also starts at `1.0.0`.|
|2, 3, 4|No tag. The Blood code is on `master`, and the install does not offer it.|
|5|Set `1.1.0`. Each changed skill or tool gets its own new number.|

These numbers assume that no other release comes between the parts.

## 7. Part 1: versions and install

Part 1 has its own plan: `plans/versions-and-install.md`. It holds the rules for versions (RL-1 to RL-5), the rules for `install.sh` (RL-6 to RL-12), the `--version` option of each tool (DR-22, CR-52 and MU-49), the version check of `lagom-mode` (SK-37), and the README text. After Part 1, `docs/prd/release.md` holds the `RL` requirements.

## 8. Rules for Parts 2, 3 and 4

These rules apply to each port.

1. The Blood package is `tools/<tool>/blood/`, with its own `package.blood`. It uses no code of another tool.
2. `tools/<tool>/blood/build.sh` prepares the grammars. It reads the versions and checksums from the `Cargo.lock` of the tool, downloads the sources, checks them, and builds a library from them in `tools/<tool>/blood/.cache/`. It copies the Blood grammar from the folder that the Rust tool uses. It sets the macOS target to 15.0. Then it builds the tool as `tools/<tool>/blood/target/<tool>`. Git ignores both folders. The library must not be in `target/`, because mutator leaves that folder out of its worker copies, and the tests in a worker need the library.
3. `dryer` takes its Python grammar from a Git commit, not from crates.io. Its script fetches that commit by its full hash.
4. One file holds all calls to C. It turns a syntax tree into a plain list of nodes. All other code works on that list, so its tests need no C code.
5. The Blood tool has the same flags, exit codes, stdout, stderr and snapshots as the Rust tool. Only the word in `--version` differs.
6. The port uses the existing `fixes.toml`, fixtures and recorded outputs. It adds no second set.
7. The Rust integration tests start the tool through one helper. The helper uses `DRYER_BIN`, `CRAPPER_BIN` or `MUTATOR_BIN` when it is set. So the same tests check both versions. A test that calls Rust functions directly cannot do this, and its cases become Blood tests.
8. The port follows the `lagom-mode` loop, with the gates of `AGENTS.md`. `blood check` and `blood lint` must pass too.
9. `ci/same-output.sh <tool>` runs both versions on the sources of this repository and compares exit code, stdout, stderr and snapshot.

## 9. Part 2: dryer

dryer comes first, because it is the smallest. It proves the build, the C calls, the snapshot writer and the gates.

1. Before the port, run one real mutator gate on a small Blood package that links the grammars. Record the time for each mutant in `tools/dryer/LOG.md`. If one mutant takes more than 10 seconds, stop and report to Mads Madsen. Parts 3 and 4 would take too long with that cost.
2. Add requirement DR-23 (the Blood version) and its acceptance criterion.
3. Write `build.sh`, the C file, and a test that compares the node list with the Rust version for each language. Include files with syntax errors, JavaScript and Blood, because section 4 item 1 does not cover them.
4. Port in this order: arguments, file search, Clojure reader, form selection, normalization, score, report.
5. Add the `DRYER_BIN` helper and `ci/same-output.sh`.

## 10. Part 3: crapper

1. Add requirement CR-53 and its acceptance criterion.
2. Port in this order: arguments, file search, the language modules, coverage reports (LCOV, Go, JaCoCo), score and report, and then the coverage runs for each language.
3. Use the `regex` and `xml` packages of Blood. For each regular expression of the Rust version, add a test with the same inputs, because two regular expression libraries can differ.
4. The C# install window edits project files of the user and restores them. Port its crash tests before its code.

## 11. Part 4: mutator

mutator is the largest port and the one with the most risk, because it changes source files, starts many processes and kills them.

1. Before the port, write a test program for the process control: a process group, a time limit, a kill of the whole group, the four signals, and the memory use of a group on macOS and Linux. Run it on macOS and in a Linux guest. If one of these does not work in Blood, use a small C file in the package for it.
2. Add requirement MU-50 and its acceptance criterion.
3. Port in this order: sites and functions, snapshots, backup and restore, process control, coverage, workers, memory limit, and the matching-test run (MU-47).
4. Port the tests for a killed run before the restore code. A mistake there can damage the source files of a user.

## 12. Part 5: Blood as the default

1. Run all checks of Parts 2 to 4 again on macOS 15, Linux arm64 and Linux x86_64. Add Blood and Clang 16 to the guests of `ci/linux-vm/`.
2. Change the default of `install.sh` to `blood`. Add the checks for the Blood version, the Clang version, the macOS version and the processor. Each message names `--impl rust`.
3. Update the README with the table of section 5. State that Blood compiles the tools, and that the installed tools do not need it.
4. Update `docs/PRD.md` (sections 1, 2 and 5.2) and the PRD of each tool, so that "port" covers both versions.
5. Propose the Blood commands and the rule of decision 6 for `AGENTS.md`. Mads Madsen approves that text.
6. Release set `1.1.0`. The changelog says that an upgrade changes the tools from Rust to Blood, and that `--impl rust` keeps Rust.

Mads Madsen approves the change of the default, as `docs/PRD.md` section 5.1 item 2 asks for a replaced tool.

## 13. Risks

|Risk|Answer|
|---|---|
|A new Blood version breaks the code.|The pin in `package.blood` holds the version. The Rust tools keep working.|
|The two versions drift apart.|The same tests and parity runs check both. `ci/same-output.sh` compares them directly.|
|The two versions double the work of each change.|Mads Madsen accepted this cost (decision 6). The shared tests, fixtures and recorded outputs keep the extra work to the code itself.|
|A user upgrades only some parts.|The install script always installs the whole set. SK-37 finds a tool that is too old.|
|A stopped `blood test` leaves processes behind (anomalyco/blood issue 4005).|Use the test time limits and the cleanup commands of SK-36.|
|crates.io is not available during an install.|The script stops before it changes the old install (RL-9).|

## 14. Out of scope

- Ready-made binaries, Homebrew, crates.io, and a public skill registry. The tools build on the host of the user, as today.
- Windows, and macOS on x86_64.
- New metrics, languages or flags, except `--version`.
- An automatic check for new versions.
- The push of a tag. Mads Madsen does it.

## 15. Exit criteria

### Part 1

The criteria are in the plan of Part 1. The numbers below start at 10 so that they stay stable.

### Part 2

10. `bash -c 'cd tools/dryer/blood && ./build.sh && blood check && blood lint && blood test --timeout 10'` exits 0.
11. `bash -c 'tools/dryer/blood/build.sh && DRYER_BIN="$PWD/tools/dryer/blood/target/dryer" cargo test --manifest-path tools/dryer/Cargo.toml'` exits 0. It proves DR-23: the Rust integration tests, with the recorded outputs of the original, pass on the Blood binary.
12. `bash ci/same-output.sh dryer` exits 0. It builds both versions and prints one line for each language.

### Part 3

13. `bash -c 'cd tools/crapper/blood && ./build.sh && blood check && blood lint && blood test --timeout 10'` exits 0.
14. `bash -c 'tools/crapper/blood/build.sh && CRAPPER_BIN="$PWD/tools/crapper/blood/target/crapper" cargo test --manifest-path tools/crapper/Cargo.toml'` exits 0. It proves CR-53.
15. `bash -c 'tools/crapper/blood/build.sh && python3.12 tools/crapper/parity/run.py --port-bin "$PWD/tools/crapper/blood/target/crapper"'` exits 0. It proves CR-53 against the original.
16. `bash ci/same-output.sh crapper` exits 0.

### Part 4

17. `bash -c 'cd tools/mutator/blood && ./build.sh && blood check && blood lint && blood test --timeout 10'` exits 0.
18. `bash -c 'tools/mutator/blood/build.sh && MUTATOR_BIN="$PWD/tools/mutator/blood/target/mutator" cargo test --manifest-path tools/mutator/Cargo.toml'` exits 0. It proves MU-50, with the cases for a killed run, a time limit and the memory limit.
19. `bash ci/same-output.sh mutator` exits 0.

The parity run of mutator needs the Python environment of the original. The steps are in the README of its parity folder. The run uses the Blood binary, and its result goes in the log of the tool.

### Part 5

20. `bash ci/install-test.sh` exits 0. It has these new cases: `default-is-blood`, `impl-rust`, `old-clang`, `old-macos`, `old-processor`, `wrong-blood-version`, `rust-user-moves-to-blood`, `explicit-rust-stays-rust`.
21. `bash -c 'd=$(mktemp -d) && XDG_DATA_HOME="$d/data" PATH="$d/bin:$PATH" ./install.sh --bin-dir "$d/bin" --skills-dir "$d/skills" && for t in crapper dryer mutator; do test "$("$d/bin/$t" --version)" = "$t $(grep -m1 "^version" tools/$t/Cargo.toml | cut -d\" -f2) (blood)" || exit 1; done; s=$?; rm -rf "$d"; exit $s'` exits 0. It proves that a real install uses Blood by default.
22. `scripts/check-version.sh` exits 0, now with the three `package.blood` files.

The runs on Linux arm64 and Linux x86_64 use the guests. Their results go in the logs of the tools.
