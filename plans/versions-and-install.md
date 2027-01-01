# Plan: versions and one install command (Part 1)

Status: draft for review. Owner and approver: Mads Madsen.

This is Part 1 of `plans/install-semver-blood-tools.md`. It gives each skill and each tool a version, adds `--version` to the Rust tools, and adds one script that installs and upgrades everything. It prepares the release `1.0.0`. It contains no Blood version of a tool.

## 1. Decisions of Mads Madsen (2027-01-01)

1. All skills and tools have the same major number. Each has its own minor and patch number.
2. The first release is `1.0.0`.
3. Rust stays the default until all three Blood tools pass the same checks.

## 2. Words

- Part: one of the four skills (`lagom-mode`, `crapper`, `dryer`, `mutator`) or one of the three tools (`crapper`, `dryer`, `mutator`).
- Set: all seven parts and the install script, released together.
- Receipt: a text file in which the install script records what it installed.

## 3. Facts about the repository

- The three `Cargo.toml` files say `0.1.0`. No Git tag exists.
- `tree-sitter` 0.27.2 needs Rust 1.90. This is the highest minimum of all dependencies.
- macOS has Bash 3.2. The scripts must run on it and on Bash 5.
- Three tests in `tools/crapper/tests/recorded.rs` fail on `master` today, also in a clean checkout: `ac_8_table_equals_recorded_original_table`, `ac_11_language_fixtures_pass_without_python` and `ac_16_stored_reports_give_recorded_snapshots`. Commit `0bb89ca` deleted the coverage report that they read. With the file of commit `f1406c6`, all 12 tests of that file pass.
- `ac_24_fixes_entries_approved` in crapper also fails today. 12 entries of `fixes.toml` wait for the approval of Mads Madsen. This plan adds one more and does not approve any.
- The full test suites of dryer and mutator pass today.

## 4. Requirements for versions

These go in a new PRD, `docs/prd/release.md`.

- RL-1: The version of a skill is `metadata.version` in its `SKILL.md`. The version of a tool is in its `Cargo.toml`, and its own entry in `Cargo.lock` holds the same version. If `tools/<tool>/blood/package.blood` exists, it holds the same version too. The file `VERSION` in the root holds the version of the set.
- RL-2: `scripts/check-version.sh` exits 0 when the versions are correct. Otherwise it prints each wrong file and exits 1. It fails in these cases:
  1. The major number of a part differs from the major number in `VERSION`.
  2. The places that hold the version of one tool differ.
  3. `CHANGELOG.md` has no entry for the version of the set, or the entry does not list the version of each part.
  4. A minimum tool version in a skill is higher than the version of that tool, or the `lagom-mode` skill and the tool skill name a different minimum.
  5. With the option `--release`, a part changed since the newest tag `v*` and its version is not higher, or the set did not go up by at least the largest step of its parts. Without such a tag, this case does not apply.
- RL-3: The public interface is section 5 of `docs/prd/skills.md` (flags, exit codes, outputs and snapshots), the steps that the skills give, and the options of `install.sh`. The default of `--impl` is not part of it.
- RL-4: The version of a part changes by these rules:

  |Change in the part|Number that goes up|
  |---|---|
  |Something in the public interface is removed or changes its meaning|major|
  |A new flag, language or skill rule|minor|
  |A fix that can change a gate from pass to fail on the same files|minor|
  |Another fix|patch|

  A new major number in one part gives all parts and the set that major number, with minor and patch 0. Otherwise, a part that did not change keeps its version. The set goes up by the largest change of its parts. A change of only the install script counts as a change of the set.
- RL-5: A release is an annotated tag `v<version of the set>` on `master`. A published tag never moves. A wrong release gets a new patch version.

For case 5 of RL-2, a skill changed when a file in its folder changed. A tool changed when a file in its folder changed, except in `tests/`, `parity/`, `README.md`, `LICENSE` and `LOG.md`.

## 5. Requirements for the install script

These also go in `docs/prd/release.md`. The script is `install.sh` in the root.

- RL-6: `./install.sh` installs the three tools and the four skills from its own checkout. The same command from another checkout upgrades or downgrades.
- RL-7: The options are `--impl blood|rust`, `--bin-dir <dir>`, `--skills-dir <dir>`, `--force` and `--help`. An unknown option exits 1 with the help text on stderr. The default of `--bin-dir` is `~/.local/bin`. `--skills-dir` can occur more than once. A first install without it exits 1 and names example folders.
- RL-8: The receipt is `${XDG_DATA_HOME:-~/.local/share}/lagom-mode/receipt`. It holds the version of the set and of each part, the folders, and the SHA-256 checksum of each installed file. A later run without folder options uses the folders of the receipt. A later `--skills-dir` adds a folder. The receipt holds the value of `--impl` only when the user gave that option.
- RL-9: The script builds the three tools in a temporary folder with `cargo install --locked --path`. It runs `--version` on each of them before it changes an installed file. If a build or this check fails, the script exits 1 and the old install stays as it was. It installs each file with a rename in the target folder, so a stopped run leaves no half-written file.
- RL-10: The script exits 1 before it changes an installed file in these cases, and it prints how to fix the problem:
  1. `cargo` is missing or older than 1.90, or no C compiler `cc` exists.
  2. Another `crapper`, `dryer` or `mutator` comes before the bin folder on the `PATH`. For a tool in the Cargo folder, the message gives the `cargo uninstall` command.
  3. A file in an installed skill folder differs from both the receipt and the new version, or is not in either of them. With `--force`, the script copies that folder to `backup/` next to the receipt and then replaces it.
  4. A skill folder in the target is a symbolic link. `--force` does not change this case.
- RL-11: If the bin folder is not on the `PATH`, the install succeeds and prints the line that adds it.
- RL-12: In this release, the default of `--impl` is `rust`. `--impl blood` exits 1 with `This release has no Blood version of the tools.`

The script does not write outside the bin folder, the skill folders, the folder of the receipt, the temporary folder, and the normal build folders of Cargo.

## 6. Requirements for the tools

- DR-22, CR-52 and MU-49: When `--version` is the only argument, the tool prints `<tool> <version> (rust)` and a line end on stdout, prints nothing on stderr, writes no file, and exits 0. An example is `dryer 1.0.0 (rust)`. The number comes from `Cargo.toml` at build time. The help text lists the option.
- With any other argument next to it, `--version` keeps the behavior of today. For example, `crapper --explain --version` still explains a function with that name.

The original tools reject `--version` with exit 1. So each tool gets an entry `version-option` in `tools/<tool>/parity/fixes.toml`, without approval, and a parity case with the same meaning.

## 7. Requirements for the skills

- SK-37: Before `lagom-mode` creates a worktree, the agent runs a short shell block that the skill contains. The block runs `--version` on the three tools. It fails when a tool is missing, does not know `--version`, has another major number than the minimum version, or is older than the minimum version. It prints one line for each problem. If it fails, the loop stops and asks the user to upgrade. This is a new entry in the list of stop conditions (SK-25).
- The block names each minimum in a line of the form `need crapper 1.0.0`. Each tool skill names the same minimum in `metadata.min-tool-version`.
- SK-30 changes. The agent uses `--version`, and not a search of the `--help` text, to find an older build.
- No `SKILL.md` contains the word `cargo` or the name of this repository (AC-2 of `docs/PRD.md`). This is a guard.

## 8. Steps

1. Restore `tools/crapper/parity/fixtures/rust/target/coverage/rust/lcov.info` with the bytes of commit `f1406c6`. Git ignores `target/`, so add it with `git add -f`. Write in `tools/crapper/LOG.md` why the file must stay. Do this first, because the later checks need a test suite that passes.
2. Write `docs/prd/release.md` with RL-1 to RL-12 and one acceptance criterion for each of the scripts. Add DR-22 with AC-22, CR-52 with AC-65, MU-49 with AC-47, and SK-37 with AC-22 to their PRDs. Update SK-25, SK-30 and AC-17 in `docs/prd/skills.md`, and add `--version` to its section 5. Update `docs/PRD.md`: the number of PRDs, and section 5.2 item 6. Update the non-goals of the tool PRDs that list the added flags. Add SK-37 to `docs/skill-checklist.md`.
3. Add `--version` to each tool. Put the check in the function `run` or `run_with` of `cli.rs`, before the parse of the arguments. Names of the new tests start with `dr22_version_`, `cr_52_version_` and `mu_49_version_`. Each tool has at least three: the output and exit code, no file written, and the behavior next to another argument.
4. Add the help line, the `fixes.toml` entry and the parity case of each tool. Update the code and recordings that compare the help text: `PORT_ONLY_HELP` in `tools/crapper/parity/run.py` and in `tools/crapper/tests/recorded.rs`, the folders `help-long` and `help-short` in `tools/dryer/parity/expected/`, and the two help runs in `tools/mutator/parity/coverage.toml`. Record the original side with the parity runner of each tool.
5. Write `ci/check-version-test.sh`, see it fail, and then write `scripts/check-version.sh`.
6. Set each part and the set to `1.0.0`. Write `CHANGELOG.md`. Its entry has a table with the version of each part, and a short list for users of what changed since `0.1.0`.
7. Write `ci/version-block-test.sh`, see it fail, and then add the block, the minimum versions and the new stop condition to the skills. The test takes the block out of `skills/lagom-mode/SKILL.md` and runs it with small fake tools on the `PATH`.
8. Write `ci/install-test.sh`, see it fail, and then write `install.sh`. The test uses temporary folders and a small fake `cargo` on the `PATH`. It sets `HOME` to a temporary folder, so it cannot change the real one.
9. Replace the Install section of `README.md` with the text of section 9. Add C# and Blood to the sentence of the README that lists the languages. In each tool README, keep the `cargo install` line and add one with `--tag v1.0.0`.
10. Write `docs/releasing.md` with the release steps.
11. Add each action and its reason to the `LOG.md` of each tool and to `skills/LOG.md`.

## 9. Text for the README

The requirements are Git 2.30 or later, Rust 1.90 or later, and a C compiler. The first build needs network access.

First install:

```bash
git clone --branch v1.0.0 https://github.com/madsmadsen/lagom-mode-skill
cd lagom-mode-skill
./install.sh --skills-dir ~/.claude/skills
```

Upgrade, in the same checkout. The example uses version 1.1.0:

```bash
git fetch --tags
git checkout v1.1.0
./install.sh
```

To go back to an older version, check out its tag and run `./install.sh` again. This works for version 1.0.0 and later.

If you installed version 0.1.0 by hand, first remove the old tools with `cargo uninstall crapper dryer mutator`. Then run the first install with `--force`. The script keeps a copy of your old skill folders.

To uninstall, delete the three tools, the four skill folders, and the folder of the receipt. The receipt lists the folders.

## 10. Rules for the work

- `AGENTS.md` applies. This includes one cargo command at a time for each tool, and `--max-workers 2` for mutator.
- The scripts use Bash 3.2 syntax and only the standard programs of macOS and Ubuntu 22.04. They use `shasum -a 256` or `sha256sum`, whichever exists.
- The gates do not read shell scripts. So the three test scripts in `ci/` are the only check of the scripts, and each case of section 12 must exist.
- Each test script prints `PASS <case>` or `FAIL <case>` for each case, and it exits 1 if a case fails.

## 11. Out of scope

- The Blood versions of the tools and the change of the default (Parts 2 to 5).
- The approval of `fixes.toml` entries. Mads Madsen does this.
- The tag `v1.0.0` and its push. Mads Madsen does this after the plan lands.
- Changes to `AGENTS.md`.
- Ready-made binaries, crates.io, Homebrew and Windows.

## 12. Exit Criteria

1. `bash ci/check-version-test.sh` exits 0. It proves RL-1 and RL-2. The choice between major, minor and patch for one part (RL-4) is a decision of a person, and no script checks it. The test changes one place at a time in a temporary copy and prints one line for each case: `correct`, `own-minor-and-patch-pass`, `tool-major-differs`, `skill-major-differs`, `cargo-lock-differs`, `package-blood-differs`, `changelog-missing`, `changelog-part-missing`, `minimum-too-high`, `minimum-differs-between-skills`, `release-tool-not-raised`, `release-skill-not-raised`, `release-set-not-raised`, `release-set-step-too-small`, `release-correct-steps-pass`, `release-tests-change-passes`, `release-parity-change-passes`, `release-readme-change-passes`, `release-license-change-passes`, `release-log-change-passes`, `release-without-tag-passes`.
2. `scripts/check-version.sh` exits 0.
3. `bash -c 'test "$(cat VERSION)" = 1.0.0 && test "$(grep -hE "^version = \"1\.0\.0\"" tools/*/Cargo.toml | wc -l | tr -d " ")" = 3'` exits 0.
4. `bash ci/install-test.sh` exits 0. It proves RL-6 to RL-12 and prints one line for each case: `first-install`, `default-bin-dir`, `no-skills-dir`, `two-skills-dirs`, `later-skills-dir-is-added`, `unknown-option`, `help`, `upgrade-uses-receipt`, `downgrade`, `receipt-content`, `build-fails-keeps-old`, `wrong-built-version-keeps-old`, `missing-cargo`, `old-cargo`, `missing-c-compiler`, `other-tool-first-on-path`, `cargo-tool-names-uninstall`, `changed-skill-stops`, `added-skill-file-stops`, `force-keeps-backup`, `run-again-after-stopped-run`, `symlinked-skill-stops`, `bin-dir-not-on-path`, `impl-recorded-only-when-given`, `blood-not-available`, `nothing-outside-named-folders`.
5. `bash -c 'd=$(mktemp -d) && XDG_DATA_HOME="$d/data" PATH="$d/bin:$PATH" ./install.sh --bin-dir "$d/bin" --skills-dir "$d/skills" && for t in crapper dryer mutator; do v=$("$d/bin/$t" --version) && echo "$v" && test "$v" = "$t $(grep -m1 "^version" tools/$t/Cargo.toml | cut -d\" -f2) (rust)" || exit 1; done && test -f "$d/skills/lagom-mode/SKILL.md"; s=$?; rm -rf "$d"; exit $s'` exits 0. It proves RL-6 and RL-9 with a real build of the three tools.
6. `bash ci/version-block-test.sh` exits 0. It proves SK-37 and prints one line for each case: `minimum-version-passes`, `newer-minor-passes`, `newer-patch-passes`, `other-major-fails`, `too-old-fails`, `two-digit-minor-passes`, `no-version-option-fails`, `tool-missing-fails`.
7. `bash -c 'test "$(cargo test --manifest-path tools/dryer/Cargo.toml -- --list 2>/dev/null | grep -c "dr22_version_.*: test$")" -ge 3 && cargo test --manifest-path tools/dryer/Cargo.toml dr22_version_'` exits 0. It proves DR-22.
8. `bash -c 'test "$(cargo test --manifest-path tools/crapper/Cargo.toml -- --list 2>/dev/null | grep -c "cr_52_version_.*: test$")" -ge 3 && cargo test --manifest-path tools/crapper/Cargo.toml cr_52_version_'` exits 0. It proves CR-52.
9. `bash -c 'test "$(cargo test --manifest-path tools/mutator/Cargo.toml -- --list 2>/dev/null | grep -c "mu_49_version_.*: test$")" -ge 3 && cargo test --manifest-path tools/mutator/Cargo.toml mu_49_version_'` exits 0. It proves MU-49.
10. `cargo test --manifest-path tools/dryer/Cargo.toml` exits 0.
11. `cargo test --manifest-path tools/crapper/Cargo.toml -- --skip ac_24_fixes_entries_approved` exits 0. It proves step 1, because the three tests of `recorded.rs` pass again.
12. `cargo test --manifest-path tools/mutator/Cargo.toml` exits 0.
13. `bash -c 'for t in crapper dryer mutator; do cargo fmt --manifest-path tools/$t/Cargo.toml --check || exit 1; done'` exits 0.
14. `bash -c 'for t in crapper dryer; do cargo clippy --manifest-path tools/$t/Cargo.toml --all-targets -- -D warnings || exit 1; done'` exits 0. mutator is not in this criterion, because its code has 14 clippy warnings today, and this plan does not change that code.
15. `bash -c '! grep -nE "cargo|lagom-mode-skill" skills/*/SKILL.md'` exits 0. This is a guard.
16. `git ls-files --error-unmatch tools/crapper/parity/fixtures/rust/target/coverage/rust/lcov.info docs/prd/release.md docs/releasing.md CHANGELOG.md` exits 0.
17. `bash -c 'grep -qF "./install.sh --skills-dir" README.md && grep -qF "git fetch --tags" README.md && for t in crapper dryer mutator; do grep -qF -- "--tag v1.0.0" tools/$t/README.md || exit 1; done'` exits 0.
