# Releasing lagom-mode

This document gives the steps for a release of the four skills, the three tools, and `install.sh` (RL-1 to RL-5).

## Before the release

- Work on `master` with a clean working tree.
- You need Rust 1.90 or later, a C compiler `cc`, and network access for the first build.
- You need permission to push to `https://github.com/madsmadsen/lagom-mode-skill`.
- Mads Madsen approves each entry in `tools/<tool>/parity/fixes.toml` before the release.

## Steps

1. Choose the new version with the rules of RL-4. A new major number in one part gives all parts and the set that major number, with minor and patch 0. Otherwise, only the parts that changed get a new version. The set goes up by the largest step of its parts. A change to `install.sh` alone counts as a change of the set.

2. Update the version in each place:

   - `VERSION` holds the version of the set.
   - `README.md` holds the release tag in `git clone --branch v<version>`.
   - `skills/<skill>/SKILL.md` holds `metadata.version`.
   - `tools/<tool>/Cargo.toml` holds the package version.
   - `tools/<tool>/README.md` holds the release tag in `cargo install ... --tag v<version>`.
   - The `[[package]]` entry for the tool in `tools/<tool>/Cargo.lock` holds the same version.
   - `tools/<tool>/blood/package.blood` holds the same version when that file exists.
   - If the release raises a minimum tool version, update `need <tool> <version>` in `skills/lagom-mode/SKILL.md` and `metadata.min-tool-version` in that tool's skill. Keep both values equal.

3. Add a section to `CHANGELOG.md` with the heading `## <version>`. Put the version of each of the seven parts in a table. Add a short list for users of what changed since the last release.

4. Run the checks from the root:

   ```bash
   scripts/check-version.sh
   scripts/check-version.sh --release
   bash ci/check-version-test.sh
   bash ci/version-block-test.sh
   bash ci/install-test.sh
   cargo test --manifest-path tools/crapper/Cargo.toml
   cargo test --manifest-path tools/dryer/Cargo.toml
   cargo test --manifest-path tools/mutator/Cargo.toml
   ```

   `scripts/check-version.sh --release` compares the checkout with the newest tag `v*`. Before the first release there is no tag, so that check skips the comparison with a tag.

5. Check a real install from the checkout:

   ```bash
   d=$(mktemp -d)
   XDG_DATA_HOME="$d/data" PATH="$d/bin:$PATH" ./install.sh --bin-dir "$d/bin" --skills-dir "$d/skills"
   for t in crapper dryer mutator; do "$d/bin/$t" --version; done
   rm -rf "$d"
   ```

6. Commit the version and changelog changes. Use a clean commit on `master`.

7. Make an annotated tag on `master`. The tag name is `v<version>`:

   ```bash
   git tag -a v<version> -m "Release <version>"
   ```

8. Push `master` and the tag:

   ```bash
   git push origin master
   git push origin v<version>
   ```

9. A published tag never moves. If a release is wrong, fix it on `master`, raise the patch version, add a new changelog section, and publish a new tag. Do not delete or move the old tag.

## User upgrade

A user upgrades or downgrades in the same checkout with:

```bash
git fetch --tags
git checkout v<version>
./install.sh
```

The script uses the folders in the receipt when the user does not give `--bin-dir` or `--skills-dir`.
