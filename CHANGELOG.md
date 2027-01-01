# Changelog

## 1.0.0

| Part | Version |
| --- | --- |
| lagom-mode skill | 1.0.0 |
| crapper skill | 1.0.0 |
| dryer skill | 1.0.0 |
| mutator skill | 1.0.0 |
| crapper tool | 1.0.0 |
| dryer tool | 1.0.0 |
| mutator tool | 1.0.0 |

Changes for users since 0.1.0:

- Each tool has a `--version` option. With no other argument, it prints the tool name and version, for example `dryer 1.0.0 (rust)`.
- `lagom-mode` checks the version of the three tools before it creates a worktree. It stops when a tool is missing, does not know `--version`, has another major number than the minimum, or is older than the minimum.
- The skills use `--version` to find an older build.
- `scripts/check-version.sh` checks that the version of each skill and tool agrees with the version in `VERSION`. It also checks the changelog entry and the minimum tool versions.
- `./install.sh` installs the three tools and the four skills from a checkout. It records the installed files in a receipt and can upgrade or downgrade the install.
- This release contains the four skills and the three Rust tools at version 1.0.0.
