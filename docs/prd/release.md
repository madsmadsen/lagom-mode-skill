# PRD: release, versions, and install script

Status: Draft 1. Owner and approver: Mads Madsen. Date: 2027-01-01.

This document states the requirements for the versions of the parts, the version check, the install script, and the release steps of the `lagom-mode-skill` repository. It contains no Blood version of the tools.

## 1. Problem

The repository holds four skills and three tools. Each file has its own version or no version at all. A user cannot tell which build of a tool a skill expects. A user also cannot install the three tools and the four skills with one command.

## 2. Definitions

| Term | Meaning |
| --- | --- |
| Part | One of the four skills (`lagom-mode`, `crapper`, `dryer`, `mutator`) or one of the three tools (`crapper`, `dryer`, `mutator`). |
| Set | All seven parts and the install script, released together. |
| Receipt | A text file in which the install script records what it installed. |

## 3. Goals

1. Each skill and each tool has one version. All parts of the repository share one major number.
2. The file `VERSION` holds the version of the set.
3. A check script verifies that all versions agree and that a release changes each changed part and the set.
4. Each tool prints its version with the option `--version`.
5. `lagom-mode` checks the tool versions before it creates a worktree.
6. `./install.sh` installs the three tools and the four skills from its own checkout.

## 4. Non-goals

1. The repository does not ship a Blood version of the tools in this release.
2. The repository does not publish the tools to crates.io.
3. The repository does not ship ready-made binaries, Homebrew packages, or Windows support.

## 5. Requirements for versions

- RL-1: The version of a skill is `metadata.version` in its `SKILL.md`. The version of a tool is in its `Cargo.toml`, and its own entry in `Cargo.lock` holds the same version. If `tools/<tool>/blood/package.blood` exists, it holds the same version too. The file `VERSION` in the root holds the version of the set.
- RL-2: `scripts/check-version.sh` exits 0 when the versions are correct. Otherwise it prints each wrong file and exits 1. It fails in these cases:
  1. The major number of a part differs from the major number in `VERSION`.
  2. The places that hold the version of one tool differ.
  3. `CHANGELOG.md` has no entry for the version of the set, or the entry does not list the version of each part.
  4. A minimum tool version in a skill has another major number than the version of that tool, is higher than the version of that tool, or the `lagom-mode` skill and the tool skill name a different minimum.
  5. With the option `--release`, a part changed since the newest tag `v*` and its version is not higher, or the set did not go up by at least the largest step of its parts. Without such a tag, this case does not apply.
  6. Git cannot list the release tags, compare the checkout with the newest tag, or read a version file from that tag.
  7. A version is not three dot-separated decimal numbers.
- RL-3: The public interface is section 5 of `docs/prd/skills.md` (flags, exit codes, outputs and snapshots), the steps that the skills give, and the options of `install.sh`. The default of `--impl` is not part of it.
- RL-4: The version of a part changes by these rules:

  | Change in the part | Number that goes up |
  | --- | --- |
  | Something in the public interface is removed or changes its meaning | major |
  | A new flag, language or skill rule | minor |
  | A fix that can change a gate from pass to fail on the same files | minor |
  | Another fix | patch |

  A new major number in one part gives all parts and the set that major number, with minor and patch 0. Otherwise, a part that did not change keeps its version. The set goes up by the largest change of its parts. A change of only the install script counts as a change of the set.
- RL-5: A release is an annotated tag `v<version of the set>` on `master`. A published tag never moves. A wrong release gets a new patch version.

For case 5 of RL-2, a skill changed when a file in its folder changed. A tool changed when a file in its folder changed, except in `tests/`, `parity/`, `README.md`, `LICENSE` and `LOG.md`.

## 6. Requirements for the install script

The script is `install.sh` in the root.

- RL-6: `./install.sh` installs the three tools and the four skills from its own checkout. The same command from another checkout upgrades or downgrades.
- RL-7: The options are `--impl blood|rust`, `--bin-dir <dir>`, `--skills-dir <dir>`, `--force` and `--help`. An unknown option exits 1 with the help text on stderr. The default of `--bin-dir` is `~/.local/bin`. `--skills-dir` can occur more than once. A first install without it exits 1 and names example folders.
- RL-8: The receipt is `${XDG_DATA_HOME:-~/.local/share}/lagom-mode/receipt`. It holds the version of the set and of each part, the folders, and the SHA-256 checksum of each installed file. A later run without folder options uses the folders of the receipt. A later `--skills-dir` adds a folder. On a file system that ignores letter case, a folder that differs from a receipt folder only in letter case is the same folder, and the receipt lists it once. The receipt holds the value of `--impl` only when the user gave that option. A later run without `--impl` uses the value in the receipt. A recorded value of `blood` stops the run as RL-12 says.
- RL-9: The script builds the three tools in a temporary folder with `cargo install --locked --path`. It runs `--version` on each of them before it changes an installed file. If a build or this check fails, the script exits 1 and the old install stays as it was. It installs each file with a rename in the target folder, so a stopped run leaves no half-written file.
- RL-10: The script exits 1 before it changes an installed file in these cases, and it prints how to fix the problem:
  1. `cargo` is missing or older than 1.90, or no C compiler `cc` exists.
  2. Another `crapper`, `dryer` or `mutator` comes before the bin folder on the `PATH`. For a tool in the Cargo folder, the message gives the `cargo uninstall` command. On a file system that ignores letter case, a `PATH` entry and the bin folder that differ only in letter case are the same folder, and so are a Cargo folder and the folder that holds the tool.
  3. A file in an installed skill folder differs from both the receipt and the new version, or is not in either of them. With `--force`, the script copies that folder to `backup/` next to the receipt and then replaces it. A folder where the new version has a file is replaced when every file in it matches the receipt.
  4. A skill folder in the target is a symbolic link. `--force` does not change this case.
  5. A tool target in the bin folder is a symbolic link or is not a regular file. A skills folder would put a folder at or below a tool target. The bin folder puts a tool target in the backup folder, or puts the backup folder inside a tool target. On a file system that ignores letter case, two names that differ only in letter case are the same folder.
  6. A skill target is the receipt folder or the backup folder. A skill target is inside the receipt folder or the backup folder. The receipt folder or the backup folder is inside a skill target. A skill target is a source folder of the checkout, is inside one, or holds one. The receipt folder or the backup folder is a source folder of the checkout or is inside one. The checkout is a skill target or is inside one. `--force` does not replace the checkout. The receipt and the backups stay outside every skill folder. On a file system that ignores letter case, two folder names that differ only in letter case are the same folder. A symbolic link counts as the folder it points to.
  7. A target folder cannot be created or written. A skill target exists and is not a directory. The receipt path exists and is a folder or a link to a folder. `HOME` is not set and a folder option uses `~`, or the receipt folder or the default bin folder needs `HOME`. Neither `shasum` nor `sha256sum` exists. `--force` does not change these cases.
- RL-11: If the bin folder is not on the `PATH`, the install succeeds and prints the line that adds it. The printed line quotes the bin folder, so a folder name with shell characters still adds that exact folder. On a file system that ignores letter case, a bin folder on the `PATH` with other letter case counts as on the `PATH`.
- RL-12: In this release, the default of `--impl` is `rust`. `--impl blood` exits 1 with `This release has no Blood version of the tools.` A receipt that records `impl blood` also exits 1. The message gives the `./install.sh --impl rust` command and repeats the folder options and `--force` of the current run.

The script does not write outside the bin folder, the skill folders, the folder of the receipt, the temporary folder, and the normal build folders of Cargo.

## 7. Acceptance criteria

1. AC-1 (RL-1, RL-2): `scripts/check-version.sh` exits 0 when the files hold the correct versions. It exits 1 and prints the path of each wrong file for each failure case of RL-2 cases 1 to 5. It prints a message and exits 1 when a Git command of case 6 fails or a version does not have the form of case 7. With `--release`, it applies the tag rule of RL-2 case 5 and does nothing for that case when no tag `v*` exists.
2. AC-2 (RL-1, RL-2): `bash ci/check-version-test.sh` exits 0. It changes one place at a time in a temporary copy of the repository and prints one PASS line for each of these cases: `correct`, `own-minor-and-patch-pass`, `tool-major-differs`, `skill-major-differs`, `cargo-lock-differs`, `package-blood-differs`, `changelog-missing`, `changelog-part-missing`, `minimum-too-high`, `minimum-differs-between-skills`, `minimum-major-differs`, `release-tool-not-raised`, `release-skill-not-raised`, `release-set-not-raised`, `release-set-step-too-small`, `release-correct-steps-pass`, `release-tests-change-passes`, `release-parity-change-passes`, `release-readme-change-passes`, `release-license-change-passes`, `release-log-change-passes`, `release-without-tag-passes`, `release-install-change-not-raised`, `release-skill-file-moved-not-raised`, `release-tool-source-moved-to-tests-not-raised`, `release-git-tag-list-failure-fails`, `release-git-diff-failure-fails`, `release-non-ascii-skill-file-change-fails`, `release-quoted-tool-file-change-fails`, `release-git-warning-ignored`, `release-git-set-read-failure-fails`, `release-skill-read-failure-fails`, `release-tool-read-failure-fails`, `malformed-set-version-fails`, `malformed-tool-version-fails`, `malformed-skill-version-fails`, `malformed-min-tool-version-fails`, `malformed-need-version-fails`, and `release-git-tag-list-error-text-fails`.
3. AC-3 (RL-6 to RL-12): `bash ci/install-test.sh` exits 0. It prints one PASS line for each of these cases: `first-install`, `default-bin-dir`, `no-skills-dir`, `two-skills-dirs`, `later-skills-dir-is-added`, `unknown-option`, `help`, `upgrade-uses-receipt`, `downgrade`, `receipt-content`, `build-fails-keeps-old`, `failed-build-leaves-no-folders`, `wrong-built-version-keeps-old`, `missing-cargo`, `old-cargo`, `missing-c-compiler`, `other-tool-first-on-path`, `cargo-tool-names-uninstall`, `changed-skill-stops`, `added-skill-file-stops`, `force-keeps-backup`, `run-again-after-stopped-run`, `symlinked-skill-stops`, `bin-dir-not-on-path`, `impl-recorded-only-when-given`, `blood-not-available`, `blood-receipt-names-impl-rust`, `nothing-outside-named-folders`, `run-again-after-killed-run`, `quoted-tilde-path`, `force-command-keeps-folders`, `broken-c-compiler`, `unwritable-bin-stops-before-changes`, `home-unset-with-folders`, `blood-receipt-command-keeps-folders`, `leftover-receipt-temp-removed`, `tool-target-folder-or-link-stops`, `bin-dir-matches-skills-dir-stops`, `skill-target-directory-stops`, `skill-folder-from-receipt-replaced`, `bin-dir-special-characters-path-line`, `skills-dir-case-uses-receipt`, `path-case-matches-bin-dir`, `cut-off-checksum-receipt-installs`, `receipt-write-fails-keeps-old`, `skill-list-write-failure-stops`, `parent-step-path-collision-stops`, `path-entry-parent-step-ignored`, `relative-missing-path-entry-ignored`, `tilde-path-entry-is-literal`, `tilde-path-entry-conflict-stops`, `tilde-parent-step-path-entry-ignored`, `tilde-plus-path-entry-conflict-stops`, `tilde-tool-folder-entry-reinstall-passes`, `non-executable-path-entry-ignored`, `backslash-skills-path-checksum-receipt`, `skills-dir-receipt-folder-overlap-stops`, `receipt-in-skills-folder-force-stops`, `receipt-folder-symlink-stops`, `backup-folder-symlink-stops`, `bin-dir-backup-folder-overlap-stops`, `backup-folder-inside-tool-target-stops`, `skill-folder-file-stops`, `missing-checksum-program-stops`, `path-entry-symlink-parent-ignored`, `symlink-parent-folder-option-resolves`, `cdpath-relative-script-path`, `checkout-is-skill-target-stops`, `checkout-inside-skill-target-stops`, `skills-dir-in-checkout-sources-stops`, `skills-dir-inside-checkout-installs`, `receipt-folder-in-checkout-sources-stops`, and `receipt-path-is-folder-stops`.
4. AC-4 (RL-6, RL-9): `./install.sh` in a temporary environment builds the three tools and installs them with one command. Each installed tool prints `<tool> <version> (rust)` for `--version`, and the install contains `skills/lagom-mode/SKILL.md`.
5. AC-5 (SK-37): `bash ci/version-block-test.sh` exits 0. It takes the version block out of `skills/lagom-mode/SKILL.md` and runs it with fake tools on the `PATH`. It prints one PASS line for each of these cases: `minimum-version-passes`, `newer-minor-passes`, `newer-patch-passes`, `other-major-fails`, `too-old-fails`, `two-digit-minor-passes`, `no-version-option-fails`, `tool-missing-fails`, `empty-version-fails`, `one-part-version-fails`, `huge-major-version-fails`, `huge-minor-version-passes`, and `four-part-version-fails`.

## 8. Risks

| Risk | Effect | Mitigation |
| --- | --- | --- |
| A release forgets to raise the version of a changed part. | Two different builds have the same version. | `scripts/check-version.sh --release` fails until the part and the set go up. |
| An installed skill folder holds local edits. | The install overwrites edits. | RL-10 stops on a changed file. `--force` keeps a backup first. |
| The wrong tool is first on the `PATH`. | A gate runs an old binary. | RL-10 stops when another tool comes before the bin folder. |
| A tool build fails in the middle of an install. | The old install is half replaced. | RL-9 builds and checks the new tools before it changes installed files. |

## 9. Dependencies

1. Git 2.30 or later.
2. Bash 3.2 or later, with the standard programs of macOS and Ubuntu 22.04.
3. Rust 1.90 or later and Cargo.
4. A C compiler `cc`.

## 10. Open questions

None.
