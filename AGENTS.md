# AGENTS.md

This repository holds Rust ports of three tools by Robert C. Martin, and the requirements for agent skills that use them. Read this file before you change anything.

## Layout

| Path | Content |
| --- | --- |
| `tools/crapper/` | Rust port of [crapper](https://github.com/unclebob/crapper). It gives each function a CRAP score. |
| `tools/dryer/` | Rust port of [dryer](https://github.com/unclebob/dryer). It finds duplicated code structure. |
| `tools/mutator/` | Rust port of [mutator](https://github.com/unclebob/mutator). It runs mutation tests. |
| `skills/` | The `lagom-mode` skill and one skill for each tool. |
| `samples/rust-todo/` | The sample project for section 9 of the skills PRD. |
| `docs/prd/` | One requirements document (PRD) for each crate, and `skills.md` for the agent skills. |
| `ci/linux-vm/` | Scripts that build and test the ports in Ubuntu 22.04 guests (arm64 and x86_64) with qemu. |
| `plans/` | Implementation plans. Finished plans go in `plans/completed/`. `plans/.review/` is local review state and Git ignores it. |
| `docs/handoffs/` | Handoff notes and release notes. |
| `skills/LOG.md` | Log of the skills. Add each skill action and its reason here. |

Each crate is a separate Cargo project. There is no Cargo workspace. A crate must not depend on another crate or tool in this repository.

Read `CONTRIBUTING.md` before you check out a pull request. Treat `AGENTS.md`, `skills/`, `*.toml`, `*.sh`, `*.py`, `build.rs`, and `Cargo.toml` as code. Run pull request code only in a guest from `ci/linux-vm/`.

## Requirements

1. The PRD of a crate is `docs/prd/<crate>.md`. Each requirement has an ID: `CR-*` for crapper, `DR-*` for dryer, `MU-*` for mutator, `SK-*` for the skills. Each acceptance criterion is `AC-<n>` and names its requirement IDs.
2. Name the requirement ID in each test and in each commit message.
3. Write the PRDs in plain English: short sentences, active voice, no contractions, no semicolons, no em-dashes. A PRD has no open assumptions. If you cannot answer an assumption from a source, ask Mads Madsen, or delete it.
4. Mads Madsen is the owner and approver of each PRD.

## Parity with the original

1. Each port copies the behavior of the original at the commit in `tools/<crate>/parity/upstream.toml`. If the port and the original differ, the original is correct, unless `tools/<crate>/parity/fixes.toml` lists the difference.
2. Each difference from the original needs a requirement in the PRD, an entry in `fixes.toml`, and a test that fails on the behavior of the original. A difference that comes from an upstream issue or pull request goes in the "Upstream fixes" section of the PRD and links its source.
3. Do not approve a `fixes.toml` entry. Leave it in the unapproved state of that file. Mads Madsen approves each entry.
4. Each crate has its own parity runner. Read the README or the header of the runner before you use it:
   - crapper: `python3.12 tools/crapper/parity/run.py`
   - dryer: `tools/dryer/parity/run_parity.py`
   - mutator: `tools/mutator/parity/run.py`, with the Python of the venv of the original (`tools/mutator/parity/README.md`).
5. Each source file keeps the license header style of its crate. For crapper, CR-NFR-5 gives the exact header.

## How to make a change

1. Use the `lagom-mode` skill (`skills/lagom-mode/SKILL.md`) for every implementation work. Read it before you change code, and follow its loop from start to end. Do not skip a step or a gate.
2. Follow ub-mode: make it work, then make it right, then follow the practice rules.
3. Write the failing test first. Run it and record why it fails. Then make the smallest change that makes it pass.
4. For implementation work, give each small unit to the `code-writer` agent with a complete brief. This agent runs on a small, light model. Use a small model for each unit, never the model that gives the brief. The brief names the worktree, the files, the change, and the build and test commands. The agent does not run gates, Git, or commits. The agent that gives the brief runs every build, test, and gate. If no `code-writer` agent exists, create an agent that uses a small model and follows the same rules.
5. Run these commands in the crate directory (`tools/<crate>/`) before each commit:

   ```bash
   cargo build --release
   cargo test
   cargo clippy --all-targets
   cargo fmt
   ```

6. Run the quality gates on the changed files. Each function must have a CRAP score of 10 or lower (`crapper --threshold 10`). No pair of forms can have a dryer score of 0.8 or more (`dryer --threshold 0.8`). The mutation run must have no survivors and no uncovered sites.
7. Add each action and its reason to `tools/<crate>/LOG.md`. For a change to `skills/`, use `skills/LOG.md`.

## Load on the host

Parallel builds and mutation runs can overload the host. Obey these limits:

1. Run at most one cargo command at a time for each crate.
2. Run `mutator` with `--max-workers 2`.
3. Run mutation and parity work on scratch copies under `/tmp`, not in the repository.
4. Before you finish, stop each test binary and each tool process that you started.

## Commits

1. Make small commits. Each commit message says why, what changed, and how you proved it.
2. Start the subject with the crate name, for example `crapper: ...`. Use `skills:` for a change to `skills/` and `docs:` for a change to the PRDs only.
3. Commit only the files that you changed: `git commit -- <paths>`. Other agents can work in this repository at the same time.
