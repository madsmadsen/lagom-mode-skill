# Plan: the skills name C#

## 1. Summary

The goal is to make the four skills say that crapper, dryer, and mutator read C# (`.cs`) files, and to record this in the skills PRD and the skill checklist. This plan is one of four plans that replace the joint plan `plans/csharp-support.md`. Each of the four plans is one `/implement` run. This plan changes only Markdown files under `skills/` and two `docs/` files. Its one step, S1, describes the behavior that the crapper, mutator, and dryer plans merged. It cites EVIDENCE §16 and the steps of those plans. "EVIDENCE §N" is section N of `docs/evidence/csharp/EVIDENCE.md`, which Step P1 of the crapper plan added. No step needs a .NET SDK or network access.

Each step keeps its name from the joint plan. A reference to a step of another plan points to that plan: P1, T0, C1 to C4, and M2b-c are in `plans/csharp-crapper.md`. M1 to M6 are in `plans/csharp-mutator.md`. D1 and D2 are in `plans/csharp-dryer.md`. S1 is in `plans/csharp-skills.md`. After a plan is archived, its file is in `plans/completed/`.

Before `/implement`: the orchestrator commits the four plan files to `master` in one `docs:` commit before the crapper run starts. This is not a step of a plan. Step 0 item 2 of `/implement` stops and asks on any change outside `.review/` (`~/.omp/agent/commands/implement.md`, step 0 item 2), so an untracked plan file would stop each of the four runs. After that commit, the `':!plans/csharp-*.md'` exclusion of the isolation criterion matters only for later plan edits.

## Order across plans

The four plans are `plans/csharp-crapper.md`, `plans/csharp-mutator.md`, `plans/csharp-dryer.md`, and `plans/csharp-skills.md` (this plan). They run in this order:

1. The crapper plan runs first. Its Step P1 puts the evidence into the repository, and the other three plans cite it.
2. The mutator plan starts after the crapper plan is merged. M1 copies the crapper names of C1 and C2, and M2b adds C# cases to the crapper naming corpus.
3. The dryer plan starts after the crapper plan is merged, because its steps cite the evidence that P1 adds. It can run before or after the mutator plan, and during it only from a second clone. `/implement` runs each call "from the main checkout, with the plan branch checked out" (`~/.omp/agent/commands/implement.md:16`), so one checkout holds one run. When two runs overlap, the second run to land stops with `parent_not_ancestor`. Its owner then merges `master` into its plan branch, with no rebase, and runs `/implement` again (`implement.md:256`, step 16 item 2). The isolation criterion against `master...` still holds after that merge.
4. This plan runs last, after the crapper, mutator, and dryer plans are merged, because its text names the behavior of all three tools. The first five criteria of section 8 check these preconditions.

Before `/implement` of this plan, the owner runs the five precondition commands of section 8 by hand, from the root of the checkout on `master`. `/implement` runs the criteria in step 7 and step 15, not in step 0, so a run that starts too early fails only after its work is done (Fable review of the split S4). Each command must exit 0:

- `test -f docs/evidence/csharp/EVIDENCE.md`
- `bash -c 'for n in $(seq 1 50); do grep -q "^## $n\. " docs/evidence/csharp/EVIDENCE.md || exit 1; done'`
- `grep -q '^- CR-43:' docs/prd/crapper.md`
- `grep -q '^- MU-45:' docs/prd/mutator.md`
- `grep -q '^- DR-20:' docs/prd/dryer.md`

## Paths this plan changes

This plan changes only `skills/`, `docs/prd/skills.md`, and `docs/skill-checklist.md`. The orchestrator commits the plan files under `plans/` and the review files under `plans/.review/`. The last criterion of section 8 checks that no other path changed against the merge base with `master`.

## Owner decisions that this plan applies

The numbers come from the joint plan `plans/csharp-support.md`. This plan keeps them, so that cross-references stay valid. It lists only the decisions that apply to the skills.

1. New rule (binding). C# is close to the way the originals treat TypeScript. Where the port has a TypeScript fix or enhancement (a fixes.toml entry, or a requirement in the PRD that touches TypeScript or JavaScript), C# uses the fixed or enhanced behavior. Section 3 of the crapper, mutator, and dryer plans lists the TypeScript behavior of the port. Section 4 of those plans is the matrix, and their section 4.5 is the one list of deviations. Section 4.4 of this plan is the skills row of the matrix. A deviation is allowed only when TypeScript has no matching syntax, when C# syntax has no TypeScript match, or when a literal mapping gives a mutant that does not compile in C#.
8. Q3: yes, crapper and mutator may add `coverlet.collector` to a test project for a short window before the coverage run, with the fixes of Fable review 1 finding M6: a snapshot of each changed project file, a restore from a drop guard, and a copy of the snapshot under `target/` so that the next run of the same tool restores it after a kill (C4, M6, D6). (D6 is in section 4.5 of the crapper plan and of the mutator plan.)
10. A mutant that does not compile counts as killed, as today for every language (MU-15). There is no new status. The mutator plan keeps only the syntax-only skip rules that the evidence proves (D8, in section 4.5 of the mutator plan). There is no skip for a pair of type patterns, because whether such a pair compiles depends on type facts (EVIDENCE §21). The mutator README and skill tell the user to add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to the test command of a project that turns warnings into errors (EVIDENCE §16).
12. No inference. Each fact about C#, MSBuild, NuGet, coverlet, or the grammar cites an EVIDENCE section, a grammar file, or a line of this repository. A fact without a source is an open question in section 9, with the command that settles it.
19. Each tool has its own snapshot folder for the C# project files. crapper uses `<root>/target/.crapper-csharp-restore/`, and mutator uses `<root>/target/.mutator-csharp-restore/`. Each tool creates, recovers, restores from, and deletes only its own folder. Each crate defines its own format in its own PRD requirement, CR-43 for crapper and MU-45 for mutator, and neither PRD refers to the format of the other tool. The format of each folder is `pid.txt`, `before/`, `after/`, and the `absent.txt` list in each copy. No crate depends on another crate (rule 1 of "Rules of the repository"), so each crate has its own code for its format. There is one read across the tools. Before a C# install, a tool reads `pid.txt` of the folder of the other tool, so that it does not edit project files while a live run of the other tool is inside its install window (C4 item 3, M6 item 2). It reads nothing else from that folder, and it never writes, restores, or deletes it. A folder that a killed run left is recovered only by the next run of the same tool. The README and the skill of each tool say so (C4 item 11, M6 item 5, S1 items 2 and 3). Mads Madsen made this decision. It replaces the earlier decision 19 (one shared folder `<root>/target/.csharp-restore/` for both tools), because of owner decision 20.
20. Each tool is isolated. The dryer gate runs once for each crate, on the changed files of that crate, and a pair across crates is not a finding (rule 10). Code that crapper and mutator both need, for example the C# naming and the snapshot code, has one copy in each crate, as AGENTS.md requires. Each tool keeps its own snapshot folder and its own format (owner decision 19).

Answer to Q11 (Fable review 5 finding 1). It applies to decision 20 and to rule 10. Mads Madsen chose option 1: the joint plan is split into four plans, one for each `/implement` run, and each plan changes the files of one crate or, for this plan, the skills only. The whole-plan lagom gate of `/implement` (`~/.omp/agent/commands/implement.md:241`) runs one dryer call over the changed files of the plan (`~/.omp/agent/commands/review-tools/review.ts:3112`) and counts a pair when a side holds a changed line (`review.ts:2014-2036`, EVIDENCE §46). This plan changes Markdown files only.

## Rules of the repository

These rules come from `AGENTS.md` and `skills/lagom-mode/SKILL.md`. They bind every step.

1. Each crate is a separate Cargo project. No crate depends on another crate.
2. Each new behavior has a requirement in `docs/prd/<crate>.md`, an acceptance criterion, an entry in `tools/<crate>/parity/fixes.toml` without approval, and a test that fails on the behavior of the original.
3. Write the failing test first. Give each unit to a code-writer agent on a small model.
4. Gates: `crapper --threshold 10`, `dryer --threshold 0.8`, and mutator with no survivors and no uncovered sites. Run mutator with `--max-workers 2`. Do mutation and parity work on scratch copies under `/tmp`.
5. Run one cargo command per crate at a time. Write each action to `tools/<crate>/LOG.md`. Skill work goes to `skills/LOG.md`.
6. Before each commit, run `cargo build --release`, `cargo test`, `cargo clippy --all-targets`, and `cargo fmt` in the crate directory. In crapper, from C1 until Mads Madsen approves the new entries, run `cargo test -- --skip ac_24_fixes_entries_approved`. `ac_24_fixes_entries_approved` (`tools/crapper/tests/meta.rs:194-206`) asserts `approved_by = "Mads Madsen"` on every entry, and the new entries have none, so it is the one expected failure. Commit `08b0ce5` records the same state for CR-30. dryer and mutator have no approval test in `tests/`, and mutator `parity/test_status.py` pins only the approved ids (section 6), so their `cargo test` runs in full.
7. A commit subject starts with `crapper:`, `dryer:`, `mutator:`, `skills:`, or `docs:` and names the requirement ID. Commit with `git commit -- <paths>`.
8. PRD text uses plain English, short sentences, active voice, no contractions, no semicolons, and no em-dashes.
9. Each new crapper `.rs` file starts with the crapper header (CR-NFR-5), with `// upstream-path: none`, because `parity/run.py --check-meta` checks it (`tools/crapper/parity/run.py:643-656`).
10. The dryer gate fails on a pair at a score of 0.8 or more that holds a changed line (`skills/lagom-mode/SKILL.md:41`, `:214`). Each tool is isolated (owner decision 20). Mads Madsen answered Q11 with option 1, the split into four plans (see the answer below owner decision 20). This plan changes only Markdown files. dryer has a grammar only for Java, Go, Python, Rust, TypeScript, TSX, and JavaScript (`tools/dryer/src/treesitter.rs:10-21`), and the dryer plan adds C#. So the gates of this plan see no source file (EVIDENCE §46).

The new requirement IDs are:

- skills: SK-32 with AC-18. The highest IDs today are SK-31 and AC-17.

## 2. Evidence

Proof runs (step P1 copies them into the repository):

- §16: `-p:TreatWarningsAsErrors=false` fixes a project that sets `TreatWarningsAsErrors`, but not one that lists codes in `WarningsAsErrors`. `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` fixes both. The run used `dotnet build`.
- §20: `cargo test zzz_no_such_test` exits 0 with "0 passed" lines.
- §21: `or` to `and` of two type patterns compiles for 5 of 9 pairs and gives CS8121 for 4. The result depends on sealed types, structs, and implemented interfaces.
- §26: on an xunit project with `TreatWarningsAsErrors` and the mutant `x is > 0 or < 10`, plain `dotnet test` exits 1 with error CS8794, and `dotnet test -p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` passes with warning CS8794.
- §46: `dryer --threshold 0.8` on copies of crapper `src/languages/typescript.rs` and mutator `src/functions/typescript.rs` reports five pairs with scores from 0.82 to 0.91. `review.ts` runs one dryer call over all changed files of the scope (`:3112`), counts a pair when a side holds a changed line (`:2014-2036`), and allows a `lagom_exception` only for crapper and mutator (`LAGOM_EXCEPTION_TOOLS`, `:60`). `implement.md:241` runs the whole-plan lagom gate. Raw output `r6/dry/out.txt`.

CI and samples:

- The skills AC uses only `samples/rust-todo/`. So no C# sample project is needed.

## 4. Feature matrix and deviations

### 4.4 skills

| Feature | Today | C# |
| --- | --- | --- |
| Language paragraph of each tool skill | six languages | C# (`.cs`), and `.cs` files below `obj/` are skipped (SK-32, S1) |
| crapper coverage | LCOV for TypeScript | `dotnet test` with the coverlet collector, the short install window and restore, the warning on a failed add, and `lcov.info` (SK-32, S1) |
| mutator default test command | `npm test` for TS | `dotnet test` at the nearest solution, and the advice `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` (SK-32, S1) |
| lagom-mode test file names | Go, TS, Python, Rust names | `*Tests.cs`, `*Test.cs`, `*.Tests`, `*.Test` (SK-32, S1) |

## 5. Steps

Order. S1 is the one step of this plan. It runs after the crapper, mutator, and dryer plans are merged (section "Order across plans").

### Step S1. skills SK-32: the skills name C#

Files: `skills/crapper/SKILL.md:13`, `:45`, `:53`, `:55`, `skills/dryer/SKILL.md:13`, `skills/mutator/SKILL.md:14`, `:97`, `:98`, `skills/lagom-mode/SKILL.md:70-72`, `docs/prd/skills.md`, `docs/skill-checklist.md`, `skills/LOG.md`.

1. Each tool skill adds C# (`.cs`) to its language paragraph and says that `.cs` files below `obj/` are skipped.
2. The crapper skill names the C# coverage run of C3 (`dotnet test` with the coverlet collector at the nearest solution), the short install window of C4 (add, restore, put the files back, test without restore), the warning when `dotnet add package` fails (for example in locked mode), the restore after a killed run, and that C# reads `lcov.info`. It also gets the text about a warning that repeats from the C# section of `tools/crapper/README.md`, which the crapper plan merged: the crapper folder `<root>/target/.crapper-csharp-restore/`, the check with `ps -p <pid>` before a restore by hand, and, on one line, the sentence "Only the next crapper run restores a folder that a killed crapper run left."
3. The mutator skill names the default C# test command of M4, the place where it runs, the C# coverage of M6, and the advice to add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command` for a project that turns warnings into errors (EVIDENCE §16). It also gets the text about a warning that repeats from the C# section of `tools/mutator/README.md`, which the mutator plan merged: the mutator folder `<root>/target/.mutator-csharp-restore/`, the check with `ps -p <pid>` before a restore by hand, and, on one line, the sentence "Only the next mutator run restores a folder that a killed mutator run left."
4. The lagom-mode skill adds the C# test files: names that end in `Tests.cs` or `Test.cs`, and `.cs` files in a folder whose name ends in `.Tests` or `.Test`.
5. `docs/prd/skills.md`: SK-32 and AC-18. Check the tool table in section 5. Add one row to `docs/skill-checklist.md`, as commit `29c3a57` did.

Commit: `skills: say that C# is supported (SK-32, AC-18)`.

## 6. Callers and test files

The skills and the checklist are text for agents and people. S1 changes no code, so no caller changes. No code or test under `tools/` or `ci/` reads the skill files: on 2026-12-09, `rg -n 'skills/|SKILL\.md|skill-checklist' tools ci --glob '!**/target/**' --glob '!**/LOG.md'` found no match (exit 1). The criteria of section 8 check the skill text.

## 7. Risks

- The skill text can drift from the tool behavior. S1 runs after the three tool plans are merged, so it describes merged behavior. The criteria of section 8 grep the key words of each skill.
- The advice `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` fixes a project that sets `TreatWarningsAsErrors` and a project that lists codes in `WarningsAsErrors` (EVIDENCE §16), and it works in the `dotnet test` form (EVIDENCE §26).

## 8. Exit Criteria

Each command runs from the root of the checkout, builds what it needs, and leaves the checkout clean. A cargo test filter that matches no test exits 0 (EVIDENCE §20), so the grep lines below prove that the named tests exist.

The first five criteria are preconditions. They check the evidence that Step P1 of the crapper plan added, and the PRD requirements of the last step of each tool plan.

- `test -f docs/evidence/csharp/EVIDENCE.md` exits 0.
- `bash -c 'for n in $(seq 1 50); do grep -q "^## $n\. " docs/evidence/csharp/EVIDENCE.md || exit 1; done'` exits 0.
- `grep -q '^- CR-43:' docs/prd/crapper.md` exits 0.
- `grep -q '^- MU-45:' docs/prd/mutator.md` exits 0.
- `grep -q '^- DR-20:' docs/prd/dryer.md` exits 0.
- `grep -qF -- '-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=' skills/mutator/SKILL.md` exits 0.
- `grep -qF 'target/.crapper-csharp-restore/' skills/crapper/SKILL.md` exits 0.
- `grep -qF 'target/.mutator-csharp-restore/' skills/mutator/SKILL.md` exits 0.
- `grep -qF 'Only the next crapper run restores a folder that a killed crapper run left.' skills/crapper/SKILL.md` exits 0.
- `grep -qF 'Only the next mutator run restores a folder that a killed mutator run left.' skills/mutator/SKILL.md` exits 0.
- `grep -qF 'ps -p' skills/crapper/SKILL.md` exits 0.
- `grep -qF 'ps -p' skills/mutator/SKILL.md` exits 0.
- `grep -q '^- SK-32:' docs/prd/skills.md` exits 0.
- `for f in skills/crapper/SKILL.md skills/dryer/SKILL.md skills/mutator/SKILL.md; do grep -qF 'C#' "$f" || exit 1; done` exits 0.
- `grep -qF 'coverlet' skills/crapper/SKILL.md` exits 0.
- `grep -qF 'dotnet test' skills/mutator/SKILL.md` exits 0.
- `grep -qF 'Tests.cs' skills/lagom-mode/SKILL.md` exits 0.
- `grep -qF '.csharp-restore' skills/crapper/SKILL.md skills/dryer/SKILL.md skills/mutator/SKILL.md skills/lagom-mode/SKILL.md` exits with status 1.
- `test -z "$(git status --porcelain -- skills docs/prd/skills.md docs/skill-checklist.md)"` exits 0.
- `test -z "$(git diff --name-only master... -- . ':!plans/.review' ':!plans/csharp-*.md' ':!plans/completed/csharp-*.md' ':!skills' ':!docs/prd/skills.md' ':!docs/skill-checklist.md')"` exits 0. It proves that this plan changes only the paths of section "Paths this plan changes".

## 9. Open questions for Mads Madsen

The owner answers of the joint plan settle the behavior that this plan describes. Mads Madsen chose option 1 for Q11, the split into four plans (the answer below owner decision 20). No question is open for this plan.

Run `bun ~/.omp/agent/commands/review-tools/review.ts extract --plan plans/csharp-skills.md` after each change to this plan. The lists `status_unstated`, `malformed_commands`, `skipped_commands`, and `review_dir_diffs` must be empty. Section 8 has 20 criteria.

## 10. Fable reviews 1 to 5: how each finding was applied

- m9 (plan file untracked): section 1, the "Before /implement" note.

### Fable review 2: how each finding was applied

- Untracked plan: section 1 note. No step.

### Fable review 3: how each finding was applied

- N16 (stale text): section 4.4 row lists `*.Test`. The P1 `git ls-files` criterion of section 8 checks all 19 name kinds that P1 item 2 renames.

### Fable review 4: how each finding was applied

- Finding 5 (PID reuse has no way out): C4 item 3 (the warning names the folder), C4 item 11 (the README text), M6 item 5, S1 items 2 and 3, section 7, section 8 (README and skill criteria).
- Owner decision 19 revised: Mads Madsen replaced the one shared folder with one folder for each tool, because each tool is isolated (owner decision 20). crapper uses `<root>/target/.crapper-csharp-restore/`, and mutator uses `<root>/target/.mutator-csharp-restore/`. CR-43 and MU-45 each define their own format, and neither refers to the other. Applied in owner decisions 19 and 20, section 4.1 row Missing tool, section 4.2 row Coverage run and install, D6, C4 items 3, 8, 9, 11, and 13, M6 items 2, 4, 5, and 7, S1 items 2 and 3, section 7 (risks and rejected options), section 8, and section 9.

### Fable review 5: how each finding was applied

- Finding 1 (the per-crate dryer gate has no mechanism): answered. Mads Madsen chose option 1 of Q11, the split into four plans. This plan changes Markdown files only (rule 10, the answer below owner decision 20, EVIDENCE §46).
- Finding 6 (the negative grep covers `skills/LOG.md`): section 8 greps the four files `skills/crapper/SKILL.md`, `skills/dryer/SKILL.md`, `skills/mutator/SKILL.md`, and `skills/lagom-mode/SKILL.md`.
- Finding 8 (small text points): owner decision 8 says "the next run of the same tool". C4 item 3 and M6 item 2 say which process ID each warning prints and what a run does when the folder is gone or its `pid.txt` cannot be read by then. C4 item 8 and M6 item 2 apply the `pid.txt` number rule to the `<n>` of the `.tmp-<n>` and `.old-<n>` names. The README and skill text of C4 item 11 and M6 item 5, and section 7 (PID reuse), tell the user to run `ps -p <pid>` first and to restore only when it prints no process.

### Proof round 6

- Cross-crate dryer pairs and the whole-plan lagom gate: PROVEN, EVIDENCE §46. Applied through the answer to Q11: each plan changes one crate or the skills only (rule 10).

### Fable review of the split: how each finding was applied

- S4 (preconditions run only at the end): section "Order across plans" lists the five precondition commands for a run by hand before `/implement`.
- S5 (one checkout holds one run): section "Order across plans" item 3.
- S6 (untracked plan files stop preflight): section 1, the "Before /implement" note.
- S10 (dangling text): owner decision 8 is listed. S1 items 2 and 3 take their text from the merged `tools/crapper/README.md` and `tools/mutator/README.md`, not from C4 item 11 and M6 item 5. Section 8 gains a `ps -p` criterion for the crapper skill and one for the mutator skill.
- Evidence criterion: section 8 (`seq 1 49`). This plan cites neither §47 nor §48.

### Fable review of the split 2: how each finding was applied

- N7 (dangling references): owner decision 1 says that section 3 and section 4.5 are in the crapper, mutator, and dryer plans, and that section 4.4 of this plan is the skills row. Owner decision 10 says that D8 is in section 4.5 of the mutator plan.
- Evidence criterion: section 8 and section "Order across plans" (`seq 1 50`). This plan cites none of §47 to §50.

### Proof round 8

- cargo without `--offline` when the network is blocked: PROVEN, EVIDENCE §50. This plan runs no cargo command that changes a `Cargo.lock`, so it applies §50 only through the evidence criterion of section 8.
