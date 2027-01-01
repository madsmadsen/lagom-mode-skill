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

Each part is one `/implement` run and one release. Before a part starts, its section and its exit criteria move to a plan file of their own. The C# work used the same split, because the dryer gate of `/implement` compares all changed files, and two tools can hold similar code on purpose.

|Part|Release|
|---|---|
|1|Set `1.0.0`. Each skill and tool also starts at `1.0.0`.|
|2, 3, 4|No tag. The Blood code is on `master`, and the install does not offer it.|
|5|Set `1.1.0`. Each changed skill or tool gets its own new number.|

These numbers assume that no other release comes between the parts.

## 7. Part 1: versions and install

### 7.1 Requirements

A new PRD, `docs/prd/release.md`, holds the `RL` requirements.

- RL-1: The seven parts are the four skills and the three tools. The version of a skill is `metadata.version` in its `SKILL.md`. The version of a tool is in its `Cargo.toml`. Its entry in `Cargo.lock` and its `package.blood`, if it exists, hold the same version. The file `VERSION` in the root holds the version of the set.
- RL-2: `scripts/check-version.sh` names each wrong file and fails in these cases:
  1. The major number of a part differs from the major number in `VERSION`.
  2. The places that hold the version of one tool differ.
  3. `CHANGELOG.md` has no entry for the set, or the entry does not list the version of each part.
  4. A skill needs a tool version that is newer than the one in the repository (SK-37).
  5. With `--release`, a part changed since the last tag and its version is not higher, or the version of the set is not higher.
- RL-3: The public interface is section 5 of `docs/prd/skills.md` (flags, exit codes, outputs and snapshots), the steps that the skills give, and the options of `install.sh`. The default of `--impl` is not part of it, because both versions of a tool behave the same.
- RL-4: The version of a part changes by these rules:

  |Change in the part|Number that goes up|
  |---|---|
  |Something in the public interface is removed or changes its meaning|major|
  |A new flag, language or skill rule|minor|
  |A fix that can change a gate from pass to fail on the same files|minor|
  |Another fix, also a fix in only the Rust or only the Blood version|patch|

  A new major number in one part gives all seven parts and the set that major number, with minor and patch 0. Otherwise, a part that did not change keeps its version. The set goes up by the largest change of its parts. A change of only the install script counts as a change of the set.
- RL-5: A release is an annotated tag `v<version of the set>` on `master`. A published tag never moves. A wrong release gets a new patch version.
- RL-6: `./install.sh` installs the three tools and the four skills from its own checkout. An upgrade is the same command from a newer tag.
- RL-7: The options are `--impl blood|rust`, `--bin-dir <dir>`, `--skills-dir <dir>`, `--force` and `--help`. The default of `--bin-dir` is `~/.local/bin`. The first install needs `--skills-dir`, because each agent has its own folder. The option can occur more than once.
- RL-8: The script writes a receipt to `${XDG_DATA_HOME:-~/.local/share}/lagom-mode/receipt`. It holds the version of the set and of each part, the folders, and the checksum of each installed file. The next run reads the folders from it. It holds the value of `--impl` only when the user gave the option, so another user follows the default.
- RL-9: The script builds all three tools in a temporary folder and runs `--version` on each before it changes an installed file. If a build fails, the old install stays as it was.
- RL-10: The script stops before it changes a file in these cases, and it names the command that fixes the problem:
  1. A build tool is missing or too old.
  2. Another `crapper`, `dryer` or `mutator` comes first on the `PATH`, for example in `~/.cargo/bin`.
  3. A skill file differs from the receipt, so the user changed it. With `--force`, the script first copies that file to the `backup` folder next to the receipt.

Each tool gets one new requirement: DR-22, CR-52 and MU-49. `--version` prints `<tool> <version> (<impl>)` and exits 0, for example `dryer 1.0.0 (rust)`. The originals do not have this flag, so each tool needs an entry in `fixes.toml` without approval, and a test that fails on the original.

The skills get SK-37. Before `lagom-mode` creates a worktree, it runs `--version` on the three tools. Each tool must have the same major number as the skill, and at least the minimum version that the skill names for it. The minimum is necessary because a skill can use a flag that a later minor version added. For example, a skill that uses a new flag of crapper 1.2.0 names `crapper 1.2.0`. Each tool skill names the same minimum for its own tool. If a tool is outside these limits, or does not know `--version`, the loop stops and asks the user to upgrade. The list of stop conditions (SK-25) gets this case.

### 7.2 Steps

1. Write `docs/prd/release.md`. Add the tool and skill requirements with their acceptance criteria. Change `docs/PRD.md`: the number of PRDs, section 5.2 item 6, and the reference to the new PRD.
2. Add `--version` to each Rust tool, its help text, and its recorded help files. Read the number with `env!("CARGO_PKG_VERSION")`.
3. Add `VERSION`, `CHANGELOG.md` and `scripts/check-version.sh`. Set every place to `1.0.0`. Each changelog entry has a table with the version of each part, and it lists the changes for users, not each commit.
4. Write `ci/install-test.sh` first, and then `install.sh`. The test uses temporary folders and a small fake `cargo` on the `PATH`, so it needs no build and does not touch the home folder.
5. In this part, `--impl blood` stops with `This release has no Blood version`.
6. Replace the Install section of the README with the text of section 7.3. Keep the `cargo install` line in each tool README, because the PRDs need it, and add `--tag v1.0.0` in a second example.
7. Update the skills: `metadata.version`, the minimum tool versions of SK-37, and the two passages that tell the agent to search `--help` for an older build.
8. Write `docs/releasing.md` with the release steps: change the version of each changed part, change the version of the set, write the changelog entry, run `scripts/check-version.sh --release` and the other checks, tag, push.

### 7.3 Text for the README

First install:

```bash
git clone --branch v1.0.0 https://github.com/madsmadsen/lagom-mode-skill
cd lagom-mode-skill
./install.sh --skills-dir ~/.claude/skills
```

Upgrade, in the same checkout:

```bash
git fetch --tags
git checkout v1.1.0
./install.sh
```

To go back to an older version, check out its tag and run `./install.sh` again. This works for version 1.0.0 and later.

If you installed version 0.1.0 by hand, remove the old tools first with `cargo uninstall crapper dryer mutator`. Then run the first install with `--force`. The script keeps a copy of each old skill file.

The README also says how to uninstall: delete the three tools, the four skill folders, and the `lagom-mode` data folder.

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

1. `scripts/check-version.sh` exits 0. It proves RL-1 and RL-2.
2. `bash ci/check-version-test.sh` exits 0. It proves RL-2. It changes one place at a time in a temporary copy and prints one line for each case: `own-minor-and-patch-pass`, `tool-major-differs`, `skill-major-differs`, `cargo-lock-differs`, `package-blood-differs`, `changelog-missing`, `minimum-too-new`, `release-part-not-raised`, `release-set-not-raised`.
3. `bash ci/install-test.sh` exits 0. It proves RL-6 to RL-10 and prints one line for each case: `first-install`, `no-skills-dir`, `two-skills-dirs`, `upgrade-uses-receipt`, `downgrade`, `build-fails-keeps-old`, `missing-build-tool`, `other-tool-first-on-path`, `changed-skill-stops`, `force-keeps-backup`, `impl-recorded-only-when-given`, `blood-not-available`.
4. `bash -c 'd=$(mktemp -d) && XDG_DATA_HOME="$d/data" PATH="$d/bin:$PATH" ./install.sh --bin-dir "$d/bin" --skills-dir "$d/skills" && for t in crapper dryer mutator; do test "$("$d/bin/$t" --version)" = "$t $(grep -m1 "^version" tools/$t/Cargo.toml | cut -d\" -f2) (rust)" || exit 1; done; s=$?; rm -rf "$d"; exit $s'` exits 0. It proves RL-6 and RL-9 with a real build.
5. `cargo test --manifest-path tools/dryer/Cargo.toml` exits 0. It proves DR-22.
6. `cargo test --manifest-path tools/crapper/Cargo.toml -- --skip ac_24_fixes_entries_approved` exits 0. It proves CR-52. The skipped test passes after Mads Madsen approves the new entry.
7. `cargo test --manifest-path tools/mutator/Cargo.toml` exits 0. It proves MU-49.
8. `bash -c 'for t in crapper dryer mutator; do grep -qE "$t [0-9]+\.[0-9]+\.[0-9]+" skills/lagom-mode/SKILL.md && grep -qE "$t [0-9]+\.[0-9]+\.[0-9]+" skills/$t/SKILL.md || exit 1; done; grep -q -- "--version" skills/lagom-mode/SKILL.md'` exits 0. It proves SK-37.
9. `grep -qF './install.sh --skills-dir' README.md` exits 0.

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
