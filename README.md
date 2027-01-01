# lagom-mode-skill

Lagom is Swedish for "just enough, not too much".

lagom-mode is an agent skill that makes an AI coding agent stop when the work is done. It does not decide for itself when to stop. Three tools measure the code, and the same files always get the same verdict. The agent finishes only when every test passes and every tool passes. If it cannot get there in 5 tries, it stops and tells you why.

The skill is based on [ub-mode](https://github.com/unclebob/ub-mode) by Robert C. Martin. The tools are Rust ports of his [crapper](https://github.com/unclebob/crapper), [dryer](https://github.com/unclebob/dryer), and [mutator](https://github.com/unclebob/mutator). The ports need no Python.

AI agents wrote most of this project, under the direction of Mads Madsen.

## Why

An agent says "done" when it feels done, and that feeling changes from run to run. Then you must read the full diff to find complex functions, copied code, and tests that check nothing.

lagom-mode replaces the feeling with gates. A gate is a tool run and a fixed rule on its result. The rule gives pass or fail, and the agent cannot argue with it:

| Gate | It finds | It passes when |
| --- | --- | --- |
| Tests | Broken behavior | All tests pass. |
| `crapper` | Functions that are complex and not tested well | No function has a CRAP score over 10. |
| `dryer` | Code that repeats in a similar shape | No pair of functions scores 0.8 or more. |
| `mutator` | Tests that run the code but do not check it | Every mutant is killed, and no site is uncovered. |

The CRAP score is `CC² × (1 − coverage)³ + CC`, where `CC` is the number of paths through the function. A mutant is a copy of the code with one small change. A good test fails on it.

## The loop

The agent works on one small feature at a time, in its own Git worktree (a second checkout on its own branch). Other agents in the same repository do not change its results.

```mermaid
flowchart TD
  S[Feature request] --> W[Create worktree from base commit]
  W --> B[Write one failing test]
  B --> C[See it fail for the expected reason]
  C --> D[Smallest change to pass]
  D --> E{All tests pass?}
  E -->|no| D
  E -->|yes| G[Unit gates on uncommitted changes]
  G -->|fail| R[Refactor or add tests]
  R --> E
  G -->|pass| K[Commit the unit]
  K --> I{More behavior in the feature?}
  I -->|yes| B
  I -->|no| F[Feature gates on all feature files]
  F -->|fail| R
  F -->|pass| P[Fast-forward source branch, push, remove worktree]
```

The gates run two times. The unit gates check each small step before its commit. The feature gates check all files of the feature at the end. They catch a problem that spans two steps, for example code in step 3 that copies code from step 1.

At the end, the agent fast-forwards the branch that you started from. It never makes a merge commit, and it never force-pushes. If something goes wrong, the agent stops and keeps the worktree, so you can look at it. `skills/lagom-mode/SKILL.md` lists every stop condition.

## Install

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

## Use

Ask your agent for a small feature, and tell it to use lagom-mode:

```text
/lagom-mode Add a `done <id>` command that marks a task as done.
```

The agent loads the tool skills by itself when it needs them. When it finishes or stops, it gives you a log of each action and the reason for it.

The tools also work without the skill. Run them in the root of a project:

```bash
crapper --threshold 10 --lines 12,40,41 src/demo.rs   # CRAP scores of the functions that hold these lines
dryer --changed --threshold 0.8                       # similar pairs in the changed files
mutator --lines 12,40,41 src/demo.rs                  # mutation tests on these lines
```

Each tool works on Clojure, Java, Go, TypeScript, JavaScript, Rust, Python, C#, and Blood. The README of each tool lists its flags and exit codes.

## Repository

| Path | Content |
| --- | --- |
| `skills/lagom-mode/` | The main skill: the loop, the gates, and the rules of ub-mode. |
| `skills/crapper/`, `skills/dryer/`, `skills/mutator/` | One skill for each tool. It tells the agent how to run the tool and what to do about each result. |
| `install.sh` | The install script for the three tools and the four skills. |
| `tools/crapper/` | Rust port of crapper. See [its README](tools/crapper/README.md). |
| `tools/dryer/` | Rust port of dryer. See [its README](tools/dryer/README.md). |
| `tools/mutator/` | Rust port of mutator. See [its README](tools/mutator/README.md). |
| `samples/rust-todo/` | A small command-line to-do list. The sample features of the skills PRD run on it. |
| `docs/prd/` | The requirements: one document for each tool, one for the skills, and one for the release. |
| `docs/releasing.md` | The steps for a release. |
| `CHANGELOG.md` | The changes of each release. |
| `ci/linux-vm/` | Scripts that build and test the ports in Ubuntu guests with qemu. |

Each tool is its own Cargo project. No tool depends on another tool.

## Parity with the originals

Each port copies the behavior of the original at one pinned commit. The pin is in `tools/<tool>/parity/upstream.toml`. A parity runner runs the original and the port on the same small projects and compares the exit codes and the snapshots.

A port differs from its original only where `tools/<tool>/parity/fixes.toml` lists the difference. Each difference has a requirement and a test that fails on the original. For example, mutator runs a mutant a second time when it times out, and it limits the memory of each test run.

## Development

Read `AGENTS.md` before you change anything, and `CONTRIBUTING.md` before you run the code of a pull request. In short:

1. Write the failing test first, with the requirement ID in its name.
2. In the folder of the tool, run `cargo build --release`, `cargo test`, `cargo clippy --all-targets`, and `cargo fmt`.
3. Run the three gates on the files that you changed.
4. Add each action and its reason to the `LOG.md` of the tool.

## Status

The three tools pass their tests. The skills are written, but the acceptance runs that use an agent (the skills PRD, AC-2 to AC-14) are not done yet.

## License

Everything in this repository uses the MIT License. Copyright (C) 2026 Mads Madsen. See [LICENSE](LICENSE).

This work stands on the work of Robert C. Martin. ub-mode gave the rules, and crapper, dryer, and mutator gave the gates. Thank you, Robert. ub-mode uses the MIT License, and its notice is in [LICENSE](LICENSE) and in `skills/lagom-mode/LICENSE`.
