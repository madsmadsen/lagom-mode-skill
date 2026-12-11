# Plan: C# support in mutator

## 1. Summary

The goal is to make mutator read and mutate C# (`.cs`) files. This plan is one of four plans that replace the joint plan `plans/csharp-support.md`. Each of the four plans is one `/implement` run and changes the files of one crate. The reference for each C# behavior is the TypeScript behavior of the port: the TypeScript behavior of the original at the pin in `tools/mutator/parity/upstream.toml`, plus each TypeScript fix of the port. Each C# rule maps a TypeScript rule to C# grammar nodes. A C# rule differs from TypeScript only for one of the reasons in section 4, and section 4.5 lists each such rule.

mutator already uses tree-sitter 0.27.2 (`tools/mutator/Cargo.toml:14-20`). Step M1 adds the grammar `tree-sitter-c-sharp` 0.24.0. Each requirement gets its own commit with its PRD text, its unapproved fixes.toml entry, its failing test, and its code. Each fact about C#, MSBuild, NuGet, coverlet, or the grammar comes from a recorded run. Step P1 of the crapper plan copied these runs into `docs/evidence/csharp/`, and this plan cites them as "EVIDENCE §N" (section N of `docs/evidence/csharp/EVIDENCE.md`). The first criteria of section 8 check that the copy exists. No step needs a .NET SDK. M1 item 1 needs network access to add `tree-sitter-c-sharp` 0.24.0 to `Cargo.lock`, unless the cargo cache of the host already holds that crate, for example after C1 of the crapper plan ran on the same host (EVIDENCE §48). With no network, M1 item 1 runs the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Without the flag, cargo asks the registry index also when the cache holds the crate, and fails (EVIDENCE §50). Builds and tests need no flag (EVIDENCE §50). No other step needs network access.

mutator has no upstream C# work. M1 ports the names of crapper C1 and C2. Those names follow the naming formats of crapper [PR 18](https://github.com/unclebob/crapper/pull/18) and [PR 6](https://github.com/unclebob/crapper/pull/6) (`get_X`, `.ctor`, `operator +`, `MAP`). Where their behavior differs from the TypeScript behavior of the port, the port follows TypeScript.

Non-goal 1 of the mutator PRD says that the port does not add languages (`docs/prd/mutator.md:35`). Mads Madsen approved the change of this non-goal and of its "mutation rules" part (Q0). Step P0 makes it before M1.

Each step keeps its name from the joint plan. A reference to a step of another plan points to that plan: P1, T0, C1 to C4, and M2b-c are in `plans/csharp-crapper.md`. P0 and M1 to M6 are in `plans/csharp-mutator.md`. D1 and D2 are in `plans/csharp-dryer.md`. S1 is in `plans/csharp-skills.md`. Each of the three tool plans has its own Step P0 for its own PRD. After a plan is archived, its file is in `plans/completed/`.

Before `/implement`: the orchestrator commits the four plan files to `master` in one `docs:` commit before the crapper run starts. This is not a step of a plan. Step 0 item 2 of `/implement` stops and asks on any change outside `.review/` (`~/.omp/agent/commands/implement.md`, step 0 item 2), so an untracked plan file would stop each of the four runs. After that commit, the `':!plans/csharp-*.md'` exclusion of the isolation criterion matters only for later plan edits.

## Order across plans

The four plans are `plans/csharp-crapper.md`, `plans/csharp-mutator.md` (this plan), `plans/csharp-dryer.md`, and `plans/csharp-skills.md`. They run in this order:

1. The crapper plan runs first. Its Step P1 puts the evidence into the repository, and the other three plans cite it.
2. The mutator plan starts after the crapper plan is merged. M1 copies the crapper names of C1 and C2, and M2b adds C# cases to the crapper naming corpus with the crapper scanner. Section 8 checks both preconditions.
3. The dryer plan starts after the crapper plan is merged, because its steps cite the evidence that P1 adds. It does not depend on this plan, so it can run before or after this plan, and during it only from a second clone. `/implement` runs each call "from the main checkout, with the plan branch checked out" (`~/.omp/agent/commands/implement.md:16`), so one checkout holds one run. When two runs overlap, the second run to land stops with `parent_not_ancestor`. Its owner then merges `master` into its plan branch, with no rebase, and runs `/implement` again (`implement.md:256`, step 16 item 2). The isolation criterion against `master...` still holds after that merge.
4. The skills plan runs last, after the crapper, mutator, and dryer plans are merged, because its text names the behavior of all three tools.

Before `/implement` of this plan, the owner runs the seven precondition commands of section 8 by hand, from the root of the checkout on `master`. `/implement` runs the criteria in step 7 and step 15, not in step 0, so a run that starts too early fails only after its work is done (Fable review of the split S4). Each command must exit 0:

- `test -f docs/evidence/csharp/EVIDENCE.md`
- `bash -c 'for n in $(seq 1 50); do grep -q "^## $n\. " docs/evidence/csharp/EVIDENCE.md || exit 1; done'`
- `test -f plans/completed/csharp-crapper.md`
- `grep -q '^- CR-41:' docs/prd/crapper.md`
- `grep -q '^- CR-43:' docs/prd/crapper.md`
- `grep -qF '"cs" => "csharp"' tools/crapper/tests/naming_parity.rs`
- `test -f tools/crapper/src/runners/csharp_cov.rs`

## Paths this plan changes

This plan changes `tools/mutator/` and `docs/prd/mutator.md`. The orchestrator commits the plan files under `plans/` and the review files under `plans/.review/`.

One named exception: Step M2b also changes `tools/crapper/tests/naming/`, the data files of the CR-35 naming corpus (`expected.txt` and `sources/*.cs.txt`), and `tools/crapper/LOG.md`, where it writes its entry as rule 7 of "How to make a change" in `AGENTS.md` asks (`AGENTS.md:53`). crapper keeps the reference copy of the corpus, and `ci/naming-corpus.sh sync` copies it to mutator (`ci/naming-corpus.sh:8-18`). The corpus test of each crate fails when the two copies differ (`tools/crapper/tests/naming_parity.rs:223-237`, `tools/mutator/tests/naming_parity.rs:238-248`). So a new C# case changes both copies in one commit. The crapper plan cannot add the cases with all commits green: the mutator test maps an unknown extension to TypeScript (`tools/mutator/tests/naming_parity.rs:66-75`), and mutator has no C# scanner before M1. So the cases land here, after M1 and M2a. M2b changes no crapper code. The crapper gates read no `.txt` or `.md` file, so they see no changed source. Owner decision 21 accepts this order (Q12, option (a)) and names both crapper paths. The last criterion of section 8 checks that no other path changed against the merge base with `master`.

## Owner decisions that this plan applies

The numbers come from the joint plan `plans/csharp-support.md`. This plan keeps them, so that cross-references stay valid. It lists only the decisions that apply to mutator.

1. New rule (binding). C# is close to the way the originals treat TypeScript. Where the port has a TypeScript fix or enhancement (a fixes.toml entry, or a requirement in the PRD that touches TypeScript or JavaScript), C# uses the fixed or enhanced behavior. Section 3 lists the TypeScript behavior of the port. Section 4 is the matrix and the one list of deviations. A deviation is allowed only when TypeScript has no matching syntax, when C# syntax has no TypeScript match, or when a literal mapping gives a mutant that does not compile in C#.
2. One tree-sitter version (0.27.2) in all three crates, and `tree-sitter-c-sharp` 0.24.0 in all three crates with no fallback. The grammar 0.24.0 is on crates.io under the MIT license (EVIDENCE §8). T0 is an owner choice, not a technical need: the grammar also builds and parses with identical output on tree-sitter 0.25.10 (EVIDENCE §9). Step T0 comes before any C# step, with a byte-for-byte proof. Dryer keeps its python git pin.
4. Language facts. C# `??`, `??=`, `?:`, `?.`, and `?[` behave as in TypeScript, with null only and no undefined. C# has no `&&=`, `||=`, `**`, `**=`, `===`, or `!==`. A C# `?` also marks a nullable type (`int?`).
5. Q0: yes. The non-goal "no new languages" changes in all three PRDs, and so does the "mutation rules" part of mutator non-goal 1 (`docs/prd/mutator.md:35`). Step P0.
7. Q2: a C# constructor is named `.ctor` (and `.cctor` for a static one). Tests in C1 and M1 prove that the leading dot, the double dot of a nested name (`Board..ctor.Check`), and the space of `operator +` survive the form id, the mutation id, and the EDN history of mutator (EVIDENCE §47), and the EDN snapshot of crapper (the C1 test `cr_40_csharp_snapshot_keeps_dot_ctor_and_operator_names`). `own_name` (`tools/mutator/src/bind.rs:111-123`) drops the leading dot, as it does for every dotted name (MU-31): `own_name(".ctor")` is `ctor`, and `own_name("Board..ctor.Check")` is `Check` (EVIDENCE §47). This does not matter, because the C# privacy rule reads the header only (M1 item 4). The mutator `--lines` filter reads line numbers only (`tools/mutator/src/cli.rs:281`, `:335`, EVIDENCE §47). If a C1 test shows a break, C1 stops, writes the failure in `tools/crapper/LOG.md`, commits nothing, and sends it to Mads Madsen. Mads Madsen then decides the constructor name (C1 item 10). If an M1 test shows a break, M1 stops, writes the failure in `tools/mutator/LOG.md`, commits nothing, and sends it to Mads Madsen. A new crapper plan then changes the name first (M1 item 8). C1 proves only the crapper side. EVIDENCE §47 shows that the mutator side holds for the three names. Corrected by EVIDENCE §47: the earlier text said that the names survive `own_name`, and that is false.
8. Q3: yes, crapper and mutator may add `coverlet.collector` to a test project for a short window before the coverage run, with the fixes of Fable review 1 finding M6: a snapshot of each changed project file, a restore from a drop guard, and a copy of the snapshot under `target/` so that the next run of the same tool restores it after a kill (C4, M6, D6).
9. D6 uses the short window: `dotnet add <test project> package coverlet.collector`, then `dotnet restore <solution>`, then the restore of each changed file byte for byte from the snapshot (the project file, each `Directory.Packages.props` up to the project root, and `packages.lock.json`), then `dotnet test <solution> --no-restore` with the collector arguments. The on-disk snapshot under `target/` and the drop guard stay, because the window spans a network restore. The port checks the exit code of `dotnet add package` and warns on a failure, as the TypeScript install failure path does (EVIDENCE §4, §6, §13, §14).
10. A mutant that does not compile counts as killed, as today for every language (MU-15). There is no new status. The plan keeps only the syntax-only skip rules that the evidence proves (D8). There is no skip for a pair of type patterns, because whether such a pair compiles depends on type facts (EVIDENCE §21). The mutator README and skill tell the user to add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to the test command of a project that turns warnings into errors (EVIDENCE §16).
11. The collector install takes the latest `coverlet.collector` version, with no pin, as TypeScript CR-19 does. The evidence ran with 10.1.1 on net9.0 (EVIDENCE §4, §6, §13, §14).
12. No inference. Each fact about C#, MSBuild, NuGet, coverlet, or the grammar cites an EVIDENCE section, a grammar file, or a line of this repository. A fact without a source is an open question in section 9, with the command that settles it.
13. Q4: the plan keeps D9 (the declared namespace) and D14 (`obj` is skipped only for C# files) as listed deviations in section 4.5.
14. Q10: mutator gives normal sites in every preprocessor branch. A site in a branch that the build does not compile has no `DA` line (EVIDENCE §27), so mutator reports it as uncovered, as it reports every other line without a `DA` line. There is no C# skip rule for preprocessor branches. The code of that branch runs in another build configuration, and D15 covers only code that no build ever runs.
15. The MU-41 exception is accepted. MU-41 is named in three commits (M1, M2a, M2c), against one commit per requirement (section "Rules of the repository", Step M2).
16. `a ?? b` gives no site when `b` is a `throw_expression` (`g/node-types.json:6163`). In a declaration, a `return`, an argument, or an assignment, the `b` mutant fails with CS8115, a sure false kill (EVIDENCE §29). As the whole body of an expression-bodied member or of a lambda, the same mutant compiles (EVIDENCE §29). The rule drops those mutants too. The reason: one syntax-only rule with no exception, and it needs no type facts.
17. A test project is a project file that names `Microsoft.NET.Test.Sdk`, or whose `<Project>` element has `Sdk="MSTest.Sdk`, with or without a version (EVIDENCE §30, §38, §39). Without a version, the project builds only when `global.json` pins the SDK in `msbuild-sdks`. Without that pin `dotnet test` fails with MSB4236 (EVIDENCE §39). A `coverlet.collector` reference in a `Directory.Build.props` counts as present (EVIDENCE §30).
18. The snapshot folder that protects the C# project files holds `pid.txt` with the process ID of the run that made it. Recovery and the install use the live check `libc::kill(pid, libc::c_int::default())`, the null signal written without a literal (EVIDENCE §45) (C4 items 3 and 8, M6 item 2).
19. Each tool has its own snapshot folder for the C# project files. crapper uses `<root>/target/.crapper-csharp-restore/`, and mutator uses `<root>/target/.mutator-csharp-restore/`. Each tool creates, recovers, restores from, and deletes only its own folder. Each crate defines its own format in its own PRD requirement, CR-43 for crapper and MU-45 for mutator, and neither PRD refers to the format of the other tool. The format of each folder is `pid.txt`, `before/`, `after/`, and the `absent.txt` list in each copy. No crate depends on another crate (rule 1 of "Rules of the repository"), so each crate has its own code for its format. There is one read across the tools. Before a C# install, a tool reads `pid.txt` of the folder of the other tool, so that it does not edit project files while a live run of the other tool is inside its install window (C4 item 3, M6 item 2). It reads nothing else from that folder, and it never writes, restores, or deletes it. A folder that a killed run left is recovered only by the next run of the same tool. The README and the skill of each tool say so (C4 item 11, M6 item 5, S1 items 2 and 3). Mads Madsen made this decision. It replaces the earlier decision 19 (one shared folder `<root>/target/.csharp-restore/` for both tools), because of owner decision 20.
20. Each tool is isolated. The dryer gate runs once for each crate, on the changed files of that crate, and a pair across crates is not a finding (rule 10). Code that crapper and mutator both need, for example the C# naming and the snapshot code, has one copy in each crate, as AGENTS.md requires. Each tool keeps its own snapshot folder and its own format (owner decision 19).
21. Q12: option (a). Step M2b of this plan writes the C# data files of the CR-35 naming corpus into `tools/crapper/tests/naming/` (`expected.txt` and `sources/*.cs.txt`) and its synced copy `tools/mutator/tests/naming/` in one commit, after M1 and M2a. It changes no crapper code. It writes its log entry in `tools/crapper/LOG.md`, as rule 7 of "How to make a change" in `AGENTS.md` asks (`AGENTS.md:53`), and in `tools/mutator/LOG.md`. The crapper plan changes only the crapper test code (its Step M2b-c). This is the one named exception to "one crate for each plan", and the isolation criterion of section 8 allows exactly two crapper paths: `tools/crapper/tests/naming` and `tools/crapper/LOG.md`. M2b changes crapper data and the crapper LOG, so its commit subject starts with `crapper:` (rule 7), although a mutator run makes it and the commit also holds the synced mutator copy and the mutator LOG entry. Mads Madsen chose to allow `tools/crapper/LOG.md` (Fable review of the split S7).

Answer to Q11 (Fable review 5 finding 1). It applies to decision 20 and to rule 10. Mads Madsen chose option 1: the joint plan is split into four plans, one for each `/implement` run, and each plan changes the files of one crate. The whole-plan lagom gate of `/implement` (`~/.omp/agent/commands/implement.md:241`) runs one dryer call over the changed files of the plan (`~/.omp/agent/commands/review-tools/review.ts:3112`) and counts a pair when a side holds a changed line (`review.ts:2014-2036`). This plan changes mutator code only. M1 and M6 copy crapper code, but the crapper code is not a changed file of this plan, so the whole-plan dryer call does not hold it. So the item gates and the whole-plan gate of this plan see mutator code only, and a pair across two crates cannot reach them (EVIDENCE §46).

What the new rule removes from the earlier revision:

- Cobertura reading (old CR-42, old MU-46) and the `dotnet-coverage` fallback (old CR-43). TypeScript reads only LCOV.
- The C# default privacy rule (old Q3). TypeScript reads only the word `private` (and `#`).
- The Python operator mutants `%`, `+=`, `-=`, `*=`, `/=`, and the Python clause coverage lines of MU-24 for C#.
- The `no-mutate` test filter (old Q5). The TypeScript command `npm test` has no filter.

## Non-goals of this plan

- No Cobertura reader, no `dotnet-coverage`, and no C# sample project.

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
10. The dryer gate fails on a pair at a score of 0.8 or more that holds a changed line (`skills/lagom-mode/SKILL.md:41`, `:214`). Each tool is isolated (owner decision 20). Mads Madsen answered Q11 with option 1, the split into four plans (see the answer below owner decision 20). This plan changes mutator code only. The one exception, M2b, changes only `.txt` data files of the crapper corpus and `tools/crapper/LOG.md`. So the item gates and the whole-plan gate of `/implement` see mutator code only (EVIDENCE §46). A new C# file copies the structure of the TypeScript file of the crate (`src/functions/csharp.rs` and `functions/typescript.rs`). If dryer pairs the two at 0.8 or more, the step moves the shared code into a helper in the same crate before its commit, and records the pair and the helper in the crate `LOG.md`. No crate imports another crate (rule 1).

The new requirement IDs are:

- mutator: MU-41 to MU-45 with AC-39 to AC-43. The highest IDs today are MU-39 and AC-38. MU-40 stays free, because commit `094571f` dropped it and `docs/handoffs/mutator-kept-cargo-target.md` keeps that idea for a later plan.

This revision adds no requirement ID. The new rules of Fable review 1 fit in CR-40, CR-42, CR-43, DR-20, MU-41, MU-42, MU-44, and MU-45. The AC numbers do not change.

Known exception to "one commit per requirement": MU-41 is named in three commits (M1, M2a, M2c). The naming corpus test of each crate fails when the two copies of `tests/naming/` differ, so the C# corpus can land green only in the order M2a, M2b, M2c (section 5, Step M2). Mads Madsen accepted this exception (owner decision 15).

## 2. Evidence

Proof runs (step P1 copies them into the repository):

- Host and versions: macOS arm64, .NET SDK 9.0.321, VSTest 17.14.2, target net9.0, xunit 2.9.2. `coverlet.collector` 6.0.2 in §1 and §30, and 10.1.1 in §4, §6, §12 to §14, §38, and §41 (EVIDENCE header, §1, §4, §30, §38, §41, Round 2 header).
- §1: a `const` field or local, an enum member value, an attribute argument, and a parameter default get no LCOV `DA` line. A normal statement, a `static readonly` initializer (`DA:23,1`), and an instance field initializer (`DA:24,1`) get one. coverlet names the constructors `.ctor` and `.cctor`. In 0.24.0 a parameter default is an expression that is a direct child of `parameter`.
- §2: a `.cs` copy under `target/mutation-workers` breaks the build of an SDK project at the root (CS0101, CS0111), and a built worker adds CS0579 from its `obj/`. Under `target/.csharp/mutation-workers` the root build passes.
- §3: `x is 1 and 2` gives CS8518, `o is string and int` gives CS8121, `x is 1 and > 5` and `x is < 0 and > 10` give CS8518. `x is > 0 or < 10` gives warning CS8794, which `TreatWarningsAsErrors` turns into an error. `o is null` and `o is not null` both compile.
- §4: `dotnet add package coverlet.collector` edits the test project file. With central package management it also edits the central `Directory.Packages.props` one folder above the solution and strips its final newline. It never writes `Directory.Build.props`. It takes the latest version, 10.1.1.
- §5: a solution with two test projects gives one `coverage.info` per test project. Each lists the shared source file with its own hits.
- §6: with no collector, `dotnet test --collect "XPlat Code Coverage"` exits 0, prints "Could not find data collector 'XPlat Code Coverage'", and writes no file. A restore of the project file right after `dotnet add package`, followed by a plain `dotnet test`, loses the collector. The short window (add, `dotnet restore` of the solution, restore the file, `dotnet test --no-restore`) writes coverage with a clean tree. Without the solution-wide restore the run fails with NETSDK1004.
- §7: `a ?? b` to `a || b` gives CS0019, to `a` gives CS0266 for a nullable value type, and to `b` compiles with warning CS0219 when `a` is a local used nowhere else.
- §8: `tree-sitter-c-sharp` 0.24.0 is on crates.io, MIT, not yanked. Its only normal dependency is `tree-sitter-language ^0.1`. `tree-sitter ^0.27` is a dev dependency.
- §9: the grammar builds and parses each listed construct with no error node on tree-sitter 0.27.2 and on 0.25.10, with identical output. `??=` is an `assignment_expression`, `??` is a `binary_expression`, and `s?.Length` is a `conditional_access_expression` with the children `identifier`, `?`, and `member_binding_expression`. Top-level statements are `global_statement` nodes under `compilation_unit`.
- §10: 68 of the 69 C# node names of the earlier plan exist in `node-types.json` of 0.24.0. `equals_value_clause` does not. `const` is an unnamed token inside a `modifier` node. `??`, `??=`, and `?` are tokens. `?.` and `?[` are not tokens.
- §11: a worker copy outside the project tree needs the root `Directory.Build.props`, `Directory.Packages.props`, `global.json`, and (on a cold cache) `NuGet.config` with the feed folders it names. A worker under `<root>/target/.csharp/` with no root files passes on a cold cache, because MSBuild and NuGet walk up to the root files. A copy of all four root files at the top of a copied tree serves the build.
- §12: with `--results-directory <dir>`, two test projects write `<dir>/<GUID>/coverage.info`, one GUID folder each, and nothing below the test projects.
- §13: the short window works under central package management. Both changed files restored, `coverage.info` appears, the tree is clean.
- §14: the short window works after a prior build, and with `packages.lock.json`, which the add also rewrites (three changed files). With `RestoreLockedMode`, `dotnet add package` exits 1 with NU1004 and changes no file. The test run then exits 0 with no `coverage.info`.
- §15: the `b` mutant of `a ?? b` fails under `TreatWarningsAsErrors` with error CS0219.
- §16: `-p:TreatWarningsAsErrors=false` fixes a project that sets `TreatWarningsAsErrors`, but not one that lists codes in `WarningsAsErrors`. `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` fixes both. The run used `dotnet build`.
- §17: an `or` with a designation on either side fails with CS8780, also when the designation sits deeper in the side (a property subpattern, a parenthesized pattern, an inner `and`). A discard `_` is not a designation. A designation under a top-level `not` compiles, and so does its delete-`not` mutant.
- §18: boundary flips, literal changes, and `and` to `or` in a switch arm can make a later arm unreachable: CS8510 in a switch expression, CS8120 or CS0152 in a switch statement. `or` to `and` of constants in an arm gives CS8510. A flip in an exhaustive switch without `_` gives warning CS8509.
- §19: a worker of links with real project folders, copied project and solution files, real empty `bin` and `obj`, no `TestResults`, and one real mutated file builds, fails on the mutant, passes on the original, and leaves the root `bin` and `obj` alone. Today's layout (linked project folders, linked `bin` and `obj`) rewrites the root `obj/project.assets.json` and crashes before any test. `outcome_of` (`tools/mutator/src/workers.rs:556`) counts any non-zero exit as killed.
- §20: `cargo test zzz_no_such_test` exits 0 with "0 passed" lines.
- §21: `or` to `and` of two type patterns compiles for 5 of 9 pairs and gives CS8121 for 4. The result depends on sealed types, structs, and implemented interfaces.
- §22: a worker under `<root>/target/.csharp/` imports the root `Directory.Build.targets` by walk-up. A copy in the worker replaces it, and its `$(MSBuildThisFileDirectory)` is the worker folder.
- §23: crapper reads only `DA` and `BRDA` LCOV lines (`tools/crapper/src/coverage/formats.rs:146-155`). A later record of the same `SF` replaces an earlier one (`formats.rs:140-144`, `mod.rs:153-158`). crapper accepts only files named `lcov.info` (`mod.rs:123`, `:139-146`). It matches an `SF` path exactly after it resolves the source path, else by suffix (`paths.rs:108-166`, `:184-227`), so `/private/tmp/...`, `/tmp/...`, and relative `SF` paths all match.
- §24: `dotnet restore Sol.sln`, then `dotnet test Sol.sln --no-restore --collect "XPlat Code Coverage" --results-directory <dir>/raw -- ...Format=lcov` writes one `coverage.info` for each test project, each in its own GUID folder directly under `raw`. Raw log `r4/q6.log` (EVIDENCE §37).
- §25: plain `dotnet test` in a folder with two solution files exits 1 with MSB1011 (`q7/two.log`), and in a folder with no project or solution file exits 1 with MSB1003 (`r4/q7-none.log`, EVIDENCE §37). Both stop before any test runs.
- §26: on an xunit project with `TreatWarningsAsErrors` and the mutant `x is > 0 or < 10`, plain `dotnet test` exits 1 with error CS8794, and `dotnet test -p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` passes with warning CS8794.
- §27: in a method, `#if` and `#else` branches parse as real `if_statement` nodes under `preproc_if` and `preproc_else`, with no error. The branch that the build does not compile gets no `DA` line.
- §28: on SDK 9.0.321, `dotnet restore X.slnx` and the full C3 command with `X.slnx` work, and coverlet writes one `coverage.info` in a GUID folder under `raw`. Plain `dotnet test` finds a lone `.slnx`. One `.sln` and one `.slnx` in one folder give MSB1011 and exit 1, as two `.sln` files do.
- §29: the `b` mutant of `a ?? throw new ...` fails with CS8115 in a declaration, a `return`, an argument, and an assignment. It compiles as the whole body of an expression-bodied member and of a lambda.
- §30: (a) a `coverlet.collector` reference in a `Directory.Build.props` beside the solution reaches the test project, and coverlet writes `coverage.info`. (b) The xunit, nunit, and mstest templates name `Microsoft.NET.Test.Sdk` in the project file. The `mstest --sdk` template uses `<Project Sdk="MSTest.Sdk/3.6.4">`, names neither `Microsoft.NET.Test.Sdk` nor `coverlet.collector`, runs its tests, and its coverage run exits 0 with no `coverage.info`. (c) `dotnet test` on a class library runs no test and exits 0.
- §31: coverlet writes the hits of a `BRDA` line as an integer. A branch in an unreached block and a branch of a method that never runs get `0`, not `-`. No `coverage.info` of the proof runs holds `-` (coverlet v6.0.2 `LcovReporter.cs:54`, `CoverageResult.cs:18`).
- §32: a project at the root (`Lib.csproj`, `Sol.sln`, tests in `Tests/`). Variant A (the root `bin` and `obj` are real empty folders, the root csproj is copied) kills the mutant, passes on the original bytes, and leaves the root `bin`, `obj`, and build alone. Variant B (the root `bin` and `obj` linked) rewrites the root `obj/project.assets.json` and `Lib.dll` on each worker run, and with two workers the worker with the original bytes failed in 2 of 4 rounds. The root csproj needs `<Compile Remove="Tests/**" />`, else it compiles the test sources and fails with CS0246. Plain `dotnet test` at a root with a `*.csproj` and a `*.sln` gives MSB1011.
- §33: `x is null` is an `is_pattern_expression` with `pattern: constant_pattern (null_literal)`. `x is not null` puts a `negated_pattern` between them.
- §34: an `#elif` branch is a `preproc_elif` node in the `alternative` field of `preproc_if`. It holds a real `if_statement`, and its own `alternative` holds the `preproc_else`. No error. `g/node-types.json:4820` holds the `preproc_elif` entry.
- §35: a primary constructor is a `parameter_list` that is a direct child of `class_declaration` or `record_declaration`, with no `constructor_declaration` and no body. A base call with arguments (`: B(s ?? "x")`) sits in the `base_list` beside it and holds the `??` `binary_expression`.
- §36: `grammar.js` of tag v0.24.0 has 2571 lines and sha256 `a56a42a496a5e07dcd60374872795dff8e0da922bb4196214c1b0a26321c63dc`. 16 of the 19 line cites of the earlier revision were right. Three were one line off, and section 2 now gives the right lines.
- §37: the raw logs of §24 (`r4/q6.log`) and of the "none" case of §25 (`r4/q7-none.log`) give the same results as §24 and §25.
- §38: `dotnet add package coverlet.collector` on an MSTest.Sdk test project exits 0 and adds `coverlet.collector` 10.1.1. The coverage run then writes `coverage.info`.
- §39: a project with `<Project Sdk="MSTest.Sdk">` and no version fails `dotnet test` with MSB4236 and exit 1 when no `global.json` pins the SDK. With `{ "msbuild-sdks": { "MSTest.Sdk": "3.6.4" } }` in `global.json` beside the project, `dotnet add package coverlet.collector` exits 0 and the coverage run writes `coverage.info`. Raw logs `r5/a-noversion.log`, `r5/b-add.log`, and `r5/b-test.log`.
- §40: a solution holds `Lib`, `Orphan`, and `Lib.Tests`, and `Lib.Tests` references only `Lib`. The coverage run exits 0, and its `coverage.info` holds an `SF` record for `Lib/Class1.cs` only, none for `Orphan/Class1.cs`. Raw log `r5/c-test.log`.
- §41: `coverlet.collector` 10.1.1 ships `build/<tfm>/coverlet.collector.targets` for `net8.0`, `net9.0`, `net10.0`, and `netstandard2.0`. Its targets copy the collector files on publish (`CopyCoverletDataCollectorFiles`, after `ComputeFilesToPublish`), add the collector folder to the test adapter path (`SetXPlatDataCollectorPath`, before `VSTest`), and write `CoverletSourceRootsMapping_<AssemblyName>` into the build output folder (`ReferencedPathMaps`, before `CoreCompile`). The file holds no `Exec` task. In the §40 build the mapping file lands in `Lib.Tests/bin/Debug/net9.0/`.
- §43: on macOS 26.7.3, a `rename` of a folder onto a folder that holds a file fails with errno 66 ENOTEMPTY, and a rename onto an empty folder replaces it. Linux was not run. Raw files `r6/ren/`.
- §44: with libc 0.2.191, as user 501 inside the nono sandbox, `kill(own pid, 0)` gives 0, and `kill(1, 0)` gives -1 with `EPERM`. An ended child that the parent has not waited for gives 0, and after `wait` the same PID gives `ESRCH`. Raw log `r6/sig/ignored.log`.
- §45: `libc::SIGHUP` is 1. With the default action, `kill(own pid, SIGHUP)` ends the test process, and `cargo test` exits 101. When the parent shell ignores SIGHUP (`trap '' HUP`), the test process inherits the ignore, the call returns 0, and the test passes. A `nohup` run on this host still ended with SIGHUP. Raw logs `r6/sig/normal.log`, `r6/sig/ignored.log`, and `r6/sig/nohup.log`.
- §46: `dryer --threshold 0.8` on copies of crapper `src/languages/typescript.rs` and mutator `src/functions/typescript.rs` reports five pairs with scores from 0.82 to 0.91. `review.ts` runs one dryer call over all changed files of the scope (`:3112`), counts a pair when a side holds a changed line (`:2014-2036`), and allows a `lagom_exception` only for crapper and mutator (`LAGOM_EXCEPTION_TOOLS`, `:60`). `implement.md:241` runs the whole-plan lagom gate. Raw output `r6/dry/out.txt`.
- §47: in a scratch copy of `tools/mutator`, `own_name(".ctor")` is `ctor`, `own_name("Board..ctor.Check")` is `Check`, `own_name("operator +")` is `operator +`, and `own_name("Board.get_X#2")` is `get_X`. The form id, the mutation id, and an EDN render and parse keep `.ctor`, `Board..ctor.Check`, and `operator +` byte for byte. `own_name` has one caller, `is_private` (`tools/mutator/src/bind.rs:145`), and the `--lines` filter reads line numbers only (`tools/mutator/src/cli.rs:281`, `:335`). Raw log `r7/ctor.log`.
- §48: with a cargo cache that holds `tree-sitter-c-sharp` 0.24.0, `cargo generate-lockfile --offline` adds it with exit 0. With an empty cargo home and `--offline`, cargo fails with exit 101 ("no matching package named `tree-sitter-c-sharp` found"). The cargo cache of the proof host holds the crate. Raw logs `r7/net/a.log` and `r7/net/b.log`.
- §49: after the T0 spec change, `cargo update --offline -p tree-sitter --precise 0.27.2` moves the lock from 0.25.10 to 0.27.2 with exit 0 when the cargo cache holds the crates. With an empty cargo home it fails with exit 101. With the old spec `tree-sitter = "0.25"` the update fails ("failed to select a version for the requirement"). Raw logs `r7/t0/t0.log`, `r7/t0/t0b.log`, and `r7/t0c/t0c.log`.
- §50: the network is blocked by a proxy that refuses each connection, and the cargo cache holds `tree-sitter-c-sharp` 0.24.0. `cargo generate-lockfile` without `--offline` asks the registry index and fails with exit 101. `cargo generate-lockfile --offline` exits 0. `cargo build` with an up-to-date `Cargo.lock` and cached crates exits 0 with no flag. Raw logs `r7/net/n1-noflag.log`, `r7/net/n1-offline.log`, and `r7/net/n1-build.log`.

Grammar and tree-sitter versions:

- The dryer python pin. `tools/dryer/Cargo.toml:15` pins `tree-sitter-python` to git rev `26855eabccb19c6abf499fbc5b8dc7cc9ab8bc64`. `tools/dryer/LOG.md:28-32` gives the reason: crates.io 0.25.0 wraps each statement in `expression_statement`, and the grammar bundle of the original does not. Dryer counts nodes, so the wrapper changed its scores. crapper (`src/languages/ts.rs:252-270`) and mutator (`src/sites.rs:226-237`) depend on the wrapper. So dryer keeps the git pin, and crapper and mutator keep crates.io 0.25.0.

C# grammar 0.24.0: [grammar.js](https://raw.githubusercontent.com/tree-sitter/tree-sitter-c-sharp/v0.24.0/grammar.js), saved as `/tmp/csharp-proofs/g/grammar.js` (2571 lines, sha256 `a56a42a496a5e07dcd60374872795dff8e0da922bb4196214c1b0a26321c63dc`, EVIDENCE §36), which P1 copies to `docs/evidence/csharp/g/grammar.js.txt`, and `node-types.json` (EVIDENCE §10). EVIDENCE §36 checked each `grammar.js` line cite below against the file.

- `binary_expression` (`:1560`) holds `&&`, `||`, `??`, and the arithmetic and comparison operators. `assignment_expression` (`:1538`) holds `=`, the compound operators, and `??=`. So `??=` is not a `binary_expression` (EVIDENCE §9).
- `conditional_access_expression` (`:1730`) is a condition, a `?` token, and a `member_binding_expression` or an `element_binding_expression` (EVIDENCE §9, §10). `conditional_expression` (`:1722`) is `?:`.
- `prefix_unary_expression` (`:1601`) holds `!` and `-`. `postfix_unary_expression` (`:1596`) holds the null-forgiving `!`.
- `is_pattern_expression` (`:1751`), `negated_pattern` (`:1434`), `and_pattern` (`:1436`), `or_pattern` (`:1442`), `relational_pattern` (`:1427`), `constant_pattern` (`:1285`), `type_pattern` (`:1331`).
- A designation is an `identifier` in the `name` field of a `declaration_pattern`, a `var_pattern`, a `recursive_pattern`, or a `parenthesized_variable_designation`. A discard is a `discard` node (`docs/evidence/csharp/g/node-types.json`, the entries of these four types).
- `boolean_literal` (`:2211`) is `true` or `false`. `integer_literal` is in mutator NUMBERS already (`src/sites.rs:65-72`).
- Entry nodes: `method_declaration`, `constructor_declaration`, `destructor_declaration`, `operator_declaration`, `conversion_operator_declaration`, `accessor_declaration`, `property_declaration`, `indexer_declaration`, `local_function_statement`, `lambda_expression`, `anonymous_method_expression`, `variable_declarator`, `field_declaration`, `global_statement`, `arrow_expression_clause` (EVIDENCE §10).
- Nodes that hold literals that never run (EVIDENCE §1, §10): `attribute_list`, `enum_member_declaration`, an expression that is a direct child of `parameter`, and a `field_declaration` or `local_declaration_statement` with a `modifier` child whose text is `const`.
- `preproc_elif` (`g/node-types.json:4820`) sits in the `alternative` field of `preproc_if` and has its own `alternative` field (EVIDENCE §34).
- `x is null` is an `is_pattern_expression` whose `pattern` is a `constant_pattern` with a `null_literal` child, and `x is not null` puts a `negated_pattern` between them (EVIDENCE §33). `throw_expression` is a node type (`g/node-types.json:6163`).

Coverage reports:

- The coverlet collector with the format option `lcov` writes `coverage.info` in a GUID folder (EVIDENCE §1, §5, §12).
- crapper reads only `lcov.info` files and only their `DA` and `BRDA` lines (EVIDENCE §23). mutator reads only `lcov.info` files (`tools/mutator/src/coverage.rs:67`, `:639-640`) and only their `DA` lines (`:333-360`). It matches an `SF` path exactly against the written and the resolved source path, else by the best suffix (`:222-235`, `:252-263`).
- An SDK project compiles each `.cs` file below its folder, also below `target/`, and leaves out a dot folder (EVIDENCE §2).

Skip directories (finding M1):

- `tools/mutator/src/discover.rs:12`, `:135-138` prune the walk. `tools/mutator/src/cli.rs:560-581` drops a changed file below a skip folder, relative to the root. `:575` and `discover.rs:111-118` print the list in help.

mutator (findings M3, M4, M5, Q2):

- `tools/mutator/src/sites.rs:74-82` (`TYPE_NODES`) and `:328-331` (`visit_node`): a literal in a TypeScript type gives no site, because it never runs.
- `tools/mutator/src/engine.rs:180-183`: a site is covered only when the report holds its line or its anchor line.
- `tools/mutator/src/workers.rs:149-156`: `new_run_dir` makes `<root>/target/mutation-workers/run-<id>`. Its one non-test caller is `workers.rs:872`. `workers.rs:30-50`: SKIP_LINK holds `target`, so a worker does not link the worker tree. `build_worker` (`:422-437`) links each root entry outside SKIP_LINK (`link_children`, `:204-218`) and makes each folder on the mutated path real (`overlay`, `:409-420`) (EVIDENCE §19).
- `tools/mutator/src/runner.rs:371-381`: `is_worker_home` checks only the names `worker-*`, `run-*`, and `mutation-workers`, not `target`.
- `tools/mutator/src/engine.rs:60-72` and `src/cli.rs:96-101`, `:834`: the port writes no backup. It only restores a copy that an interrupted older run left under `target/mutator-backup/`. So the C# risk of finding M4 is the worker tree, not a backup.
- `tools/mutator/src/bind.rs:111-123`: `own_name` takes the text after the last dot, so `own_name(".ctor")` is `ctor` and `own_name("Board..ctor.Check")` is `Check` (EVIDENCE §47). `:144-155`: `is_private` reads the own name only for Go, Python, and TypeScript. The C# rule reads the header only (M1 item 4).

crapper coverage restore (finding M6):

- `tools/crapper/src/runners/typescript_cov.rs:204-218`: `restoring_manifests` restores right after the install, so the TypeScript window is seconds. The C# short window of D6 restores after `dotnet restore`, before the test run (EVIDENCE §6, §13, §14).

Naming corpus (finding M8):

- `tools/crapper/tests/naming_parity.rs:223-237` and `tools/mutator/tests/naming_parity.rs:238-248`: each crate fails its own `cargo test` when the two copies of `tests/naming/` differ.
- `tools/mutator/tests/naming_parity.rs:66-75`: `language_of` maps an unknown extension to TypeScript. `:128-150`: `check` asserts at least 3 cases for its language.
- `ci/naming-corpus.sh:8-18`: the copy in crapper is the reference, and `sync` copies it to mutator.

CI and samples:

- `ci/linux-vm/guest-setup.sh` installs no Go, Java, or Node. Those tests use stubs or injected `exec` closures. No automated test of this plan needs a .NET SDK, and no step runs `dotnet`.

## 3. TypeScript in the port

This section lists the TypeScript behavior that C# copies. Each line names the code or the requirement.

### 3.2 mutator

- Discovery and entries are the same as crapper (MU-5, MU-6, MU-33). Claim lists: one for the nested names, and one for the route labels (MU-33 rule 8). A route entry has an empty declared identifier (MU-34).
- Privacy (`src/bind.rs:132-134`): a name that starts with `#`, or the word `private` in the header.
- Mutants (`src/sites.rs:12-30`, `:191-216`, `:279-286`, `:288-314`): `true` and `false`, `==` and `!=`, `===` and `!==`, the comparisons, `+` and `-`, `*` and `/`, `&&` and `||`, `??` to `||`, delete a prefix `!` and a prefix `-`, `0` and `1`, and `?.` to `.` on a member or deleted on a call or a subscript. Only a parent in BINARY_PARENTS gives a binary site, so `+=` and `??=` give no site. A literal in a type gives no site, because it never runs (`:74-82`, `:328-331`). CLAUSES (`:218-224`) are Python only (MU-24).
- Default test command (`src/runner.rs:435-438`): `npm test` in the nearest folder with `package.json`, else the project root (`:451-456`). No `no-mutate` filter.
- Workers (`src/workers.rs:32-83`): SKIP_LINK holds the build outputs `dist`, `build`, `out`. CONFIGS copies `package.json`, the lockfiles, and `tsconfig.json`. MU-28 leaves out `test-results` and `playwright-report`. MU-29 copies `.html` files. MU-30 copies the root JavaScript and TypeScript config modules. MU-22 copies a test that imports the mutated module with `.` or `..`. The worker tree lives under `<root>/target/mutation-workers` (`:149-156`).
- Coverage (`src/cover_run.rs:29-55`, `:508-700`): the same commands and installs as crapper (MU-10, MU-11). LCOV only.

TypeScript fixes of mutator and how C# takes them:

| Fix | fixes.toml id | C# |
| --- | --- | --- |
| MU-22 dot imports | `ts-dot-imports-are-relative` | No C# syntax: C# has no relative imports. The SDK project compiles each `.cs` file below its folder (EVIDENCE §2) |
| MU-28 output dirs | `worker-output-directories` | `TestResults` is not linked (MU-44) |
| MU-29 HTML copies | `worker-html-copies` | No C# form: the MU-44 worker of links builds and fails on the mutant with no copies besides the project and solution files (EVIDENCE §19) |
| MU-30 config module copies | `worker-config-module-copies` | The root MSBuild and NuGet files are neither linked nor copied, so the worker walks up to the root originals (EVIDENCE §11, §22). The same files in a real folder below the root are copied (MU-44) |
| MU-31, MU-32, MU-33, MU-34 | `nested-functions`, `naming-parity`, `snapshot-storage-identity` | C# rules in MU-32 and MU-33, empty route identifier (MU-41) |
| MU-21, MU-25, MU-27, MU-35 to MU-39 | several | No change. They hold for every language |

## 4. Feature matrix and deviations

### 4.2 mutator

| Feature | TypeScript in the port (fix IDs) | C# |
| --- | --- | --- |
| Discovery and entries | as crapper (MU-5, MU-6, MU-33) | as crapper, with the obj rule of D14 (MU-41, M1, M2) |
| Nested names, claim lists | MU-31, MU-32, MU-33 rule 8 | the same, with C# items in MU-32 and MU-33 (MU-41, M1) |
| Route identity | empty declared identifier (MU-34) | empty declared identifier (MU-41, M1) |
| Privacy | `#` or the word `private` | the word `private` (C# has no `#`) (MU-41, M1) |
| Common row | booleans, `==`/`!=`, comparisons, `+`/`-`, `*`/`/`, `&&`/`||`, delete `!` and `-`, `0`/`1` | the same (MU-42, M3) |
| `===`, `!==` | flipped | no C# syntax |
| `??` | to `||` | `a ?? b` to `b`, and no site when `b` is a `throw` expression (D7, owner decision 16) (MU-42, M3) |
| `?.` | to `.` or deleted | delete the `?` of `a?.b` and `a?[i]` (MU-42, M3) |
| `+=`, `??=` and other compound assignments | no site | no site (MU-42, M3) |
| Patterns | no syntax | `is null` to `is not null`, delete `not`, `and` to `or` unless a designation would land under `or`, `or` to `and` unless both sides are constant or relational patterns, relational pattern flip (D8) (MU-42, M3) |
| Literals that never run | no site in a type (`TYPE_NODES`) | no site in a `const` declaration, an enum member value, an attribute argument, or a parameter default (D15, EVIDENCE §1) (MU-42, M3) |
| Preprocessor branches | no syntax | sites in every `#if`, `#elif`, and `#else` branch. A branch that the build does not compile has no `DA` line, so its sites are uncovered (D17, owner decision 14) (MU-42, M3) |
| Mutants that do not compile | killed (MU-15) | killed (MU-15). No new status (owner decision 10) |
| Clause coverage lines | none (MU-24 is Python) | none (MU-42, M3) |
| Default test command | `npm test` at the nearest `package.json`, else the root | `dotnet test` at the nearest folder with `*.sln` or `*.slnx` (EVIDENCE §28), else the root (MU-43, M4) |
| `no-mutate` filter | none | none (MU-43, M4) |
| Build output not linked | `dist`, `build`, `out` | `bin` and `obj` of each folder that holds a `*.csproj`, the root too when it holds one. A root with no `*.csproj` keeps its links to `bin` and `obj` (MU-44, M5, EVIDENCE §19, §32) |
| Worker tree | `target/mutation-workers` | `target/.csharp/mutation-workers` (D16, EVIDENCE §2) (MU-44, M5) |
| Config copies | `package.json`, lockfiles, `tsconfig.json` (CONFIGS), root config modules (MU-30) | each `*.csproj` of the root and of each project folder, and each `*.sln` and `*.slnx` (EVIDENCE §19, §28, §32). The root `global.json`, `Directory.Build.props`, `Directory.Build.targets`, `Directory.Packages.props`, and `NuGet.config` are neither linked nor copied (EVIDENCE §11, §22). The same names in a real folder below the root are copied (EVIDENCE §11) (MU-44, M5) |
| Test output dirs (MU-28) | `test-results`, `playwright-report` | `TestResults` (MU-44, M5) |
| Import copies (MU-22), HTML copies (MU-29) | yes | no C# form (section 3.2) |
| Coverage run and install | as crapper (MU-10, MU-11) | as crapper CR-42 and CR-43, with the short window, snapshot, guard, and the copy in the mutator folder `target/.mutator-csharp-restore/` of D6 (owner decision 19) (MU-45, M6) |
| Report formats | LCOV | LCOV (MU-45, M6) |
| Help and README | yes | yes (MU-41, M1) |

### 4.5 The full list of deviations

Each C# rule that is not a plain mapping of a TypeScript rule is here, with its reason. A deviation that a later step finds goes into this list before its code lands.

- D1. No left-out file kind. TypeScript leaves out `.d.ts` because it holds only declarations. The port reads one C# extension, `.cs`, and each `.cs` file parses to one `compilation_unit` (EVIDENCE §9). Generated files are scored, as generated TypeScript is.
- D2. Finalizers, operators, and conversion operators are entries and forms, named `.dtor`, `operator +`, `operator checked +`, and `operator int`. C# has syntax that TypeScript lacks (EVIDENCE §10). The closest TypeScript analog is a method.
- D3. Top-level local functions and bound lambdas use the namespace `Program`. TypeScript uses the module path. C# top-level statements are `global_statement` nodes directly under `compilation_unit` with no declared namespace (EVIDENCE §9), so the port names the namespace `Program`.
- D5. The C# coverage run merges the LCOV report of each test project into one `lcov.info` for each solution. With `--results-directory <report folder>/raw` each test project writes `raw/<GUID>/coverage.info` (EVIDENCE §12). Each report lists the shared production file with its own hits (EVIDENCE §5, §12). crapper keeps only the last record of a file and reads only files named `lcov.info` (EVIDENCE §23), so without the merge one report hides another. TypeScript has one report for each package and needs no merge.
- D6. The coverlet install uses a short window that differs from TypeScript in one step. TypeScript restores `package.json` right after the install. A C# restore right after `dotnet add package` loses the collector, and the test run still exits 0 with no report (EVIDENCE §6). So the port runs `dotnet restore <solution>` with the edit in place, restores the changed files byte for byte, and then runs `dotnet test <solution> --no-restore` (EVIDENCE §6, §13, §14). The changed files are the test project file, the central `Directory.Packages.props` (EVIDENCE §4, §13), and `packages.lock.json` (EVIDENCE §14). The add strips the final newline of `Directory.Packages.props` (EVIDENCE §4), so the restore writes bytes, not XML. The add never writes `Directory.Build.props` (EVIDENCE §4), so the snapshot leaves it out. The window spans a network restore, so a drop guard restores the files, and a copy in the own folder of the tool under `target/` lets the next run of the same tool restore them after a kill (owner decision 19). In locked mode the add fails with NU1004 and changes no file (EVIDENCE §14). The port checks the exit code of the add, warns, and skips the unit, as TypeScript skips a package whose install failed.
- D7. `a ?? b` mutates to `b`, not to `a || b`. `a || b` gives CS0019 for reference and nullable value operands, `a` gives CS0266 for a nullable value type, and `b` compiles (EVIDENCE §7). No site when `b` is a `throw_expression` (owner decision 16). In a declaration, a `return`, an argument, or an assignment, the mutant `throw ...` fails with CS8115, a sure false kill (EVIDENCE §29). As the whole body of an expression-bodied member or of a lambda, the mutant compiles (EVIDENCE §29), and the rule drops it too: one syntax-only rule, with no type facts.
- D8. Pattern mutants. C# has pattern syntax that TypeScript lacks. The closest TypeScript analogs are these: `x is null` to `x is not null` as `===` to `!==` (category `equality`), delete the `not` of a `negated_pattern` as delete `!` (category `unary`), `and` to `or` and `or` to `and` in a pattern as `&&` to `||` (category `logical`), and the comparison flips in a `relational_pattern` as in a comparison (category `comparison`). Both directions of `is null` compile (EVIDENCE §3). The delete-`not` mutant compiles also with a designation under the `not` (EVIDENCE §17). Two syntax-only skip rules hold:
  - No `and` to `or` site when the subtree of either side holds a designation, at any depth. The mutant fails with CS8780 (EVIDENCE §17, cases d1 to d11). A discard `_` is not a designation (case d8).
  - No `or` to `and` site when each side is a `constant_pattern` or a `relational_pattern`. The mutant fails with CS8518 in an `is` expression (EVIDENCE §3, mut1, x2mut, x3mut) and with CS8510 in a switch arm (EVIDENCE §18, s8mut).
  - Two type patterns keep their `or` to `and` site. Whether the mutant compiles depends on type facts that a syntax tree does not hold: 5 of 9 pairs compile and 4 give CS8121 (EVIDENCE §21). A mutant that does not compile counts as killed (owner decision 10).
- D9. The namespace is the declared `namespace` plus the type names, not the file path. TypeScript uses the module path because a TypeScript module is its file and has no declared name. A C# file has a declared namespace node (`namespace_declaration`, `file_scoped_namespace_declaration`, EVIDENCE §9, §10) with no TypeScript match. coverlet names a method by namespace and type, for example `Lits.Calc::Add` (EVIDENCE §1).
- D10. A `.cs` file is a test file when its name ends in `Tests.cs` or `Test.cs`, or when a path part ends in `.Tests` or `.Test` (PR 18 naming). TypeScript uses the suffixes `.test.*` and `.spec.*`. The test projects of the evidence, `Lits.Tests` and `Lib.Tests` (EVIDENCE §1, §4), match the PR 18 rule and not the TypeScript rule.
- D11. Route verbs. TypeScript gives the method name in capitals. C# `app.Use(lambda)` gives `USE`, as TypeScript `use` does, with no deviation. The ASP.NET methods `MapGet`, `MapPost`, `MapPut`, `MapPatch`, and `MapDelete` carry a `Map` prefix that TypeScript lacks, so the label drops it and gives `GET`, `POST`, `PUT`, `PATCH`, `DELETE`. `Map` gives `MAP`, the method name in capitals. `MapMethods` takes a list of verbs, which has no TypeScript match, so it gives `MAP` (PR 18 naming). TypeScript `head`, `options`, and `all` get no C# label in this rule.
- D12. Expression-bodied members (`=> expr`) of methods, operators, accessors, properties, and indexers are entries and forms. C# has syntax that TypeScript lacks (`arrow_expression_clause`, EVIDENCE §10): a TypeScript method always has a block. The closest TypeScript analog is a method, and a getter for a property or an indexer.
- D13. Constructor and accessor names. TypeScript names a constructor `constructor` and an accessor by its property. C# writes no `constructor` keyword, and the two accessors of one property share one name, so a literal mapping gives `X` and `X#2`. The port uses `.ctor` and `.cctor`, the names that coverlet reports (EVIDENCE §1), and `get_X`, `set_X`, `init_X`, `add_X`, `remove_X`, and `Item` for an indexer (PR 6 and PR 18 naming, owner answer Q2).
- D14. A `.cs` file below a folder named `obj` is left out, and `obj` does not join the shared SKIP_DIRS. The build writes generated `.cs` files there, for example `App.AssemblyInfo.cs` (EVIDENCE §2). TypeScript build output (`dist`, `build`, `out`) is in the shared list. A literal mapping would put `obj` there too and change the scan of the six other languages against their pins, because a Go or Python folder named `obj` would leave the scan. The owner chose the C#-only rule (Fable review 1 finding M1).
- D15. A literal in a `const` field or local, an enum member value, an attribute argument, or a parameter default gives no site. TypeScript gives no site to a literal in a type (`TYPE_NODES`), because it never runs. These C# literals get no `DA` line in the coverlet report (EVIDENCE §1), so each site would stay uncovered for good and fail the gate. A `static readonly` initializer and an instance field initializer get a `DA` line (EVIDENCE §1), so they keep their sites. The tradeoff: a `const` or default-value mutant does change behavior, and D15 gives it up because no test run can ever cover its line. The compiler also folds a `const` into its use, so coverlet reports no branch for it (EVIDENCE §1, the `if (twice && Flag)` line).
- D16. For a C# file, the worker tree lives under `target/.csharp/mutation-workers`, not `target/mutation-workers`. A `.cs` copy under `target/mutation-workers` breaks the build of an SDK project at the root with CS0101 and CS0111, and a built worker adds CS0579. Under `target/.csharp/` the root build passes (EVIDENCE §2).
- D17. Preprocessor branches. The decisions in every branch of an `#if`, `#elif`, and `#else` block count, dryer reads the forms of every branch, and mutator gives sites in every branch. TypeScript has no preprocessor. The grammar parses each branch as real code under `preproc_if`, `preproc_elif`, and `preproc_else`, with no error (EVIDENCE §27, §34). An `#elif` branch is a `preproc_elif` node in the `alternative` field of `preproc_if`, and its own `alternative` holds the `preproc_else` (EVIDENCE §34, `g/node-types.json:4820`). The port does not know which symbols the build defines. So `F` with `if` in both branches of `#if DEBUG` has complexity 3, and with one `if` in each of an `#if`, an `#elif`, and an `#else` branch it has complexity 4. The branch that the build does not compile gets no `DA` line (EVIDENCE §27), so mutator reports its sites as uncovered (owner decision 14).
- D18. No flag for the scripts part of CR-23. TypeScript passes `--ignore-scripts` to each install command, so no install script of a package runs (`tools/crapper/src/runners/typescript_cov.rs:333-344`, `docs/prd/crapper.md:86`). `dotnet add package` writes a `PackageReference` (EVIDENCE §4, §38), and NuGet runs no `install.ps1` or `uninstall.ps1` script for a `PackageReference` ([Microsoft Learn: migrate to PackageReference](https://learn.microsoft.com/en-us/nuget/consume-packages/migrate-packages-config-to-package-reference), [NU5120](https://learn.microsoft.com/en-us/nuget/reference/errors-and-warnings/nu5120)). So C# has no install script to turn off. The SemVer part of CR-23 has no C# form either, because the add takes the latest version (owner decision 11). The package does ship MSBuild targets that run at build time (EVIDENCE §41). They copy the collector files on publish, add the collector folder to the test adapter path before `VSTest`, and write `CoverletSourceRootsMapping_<AssemblyName>` into the build output folder. They hold no `Exec` task, so they start no program (EVIDENCE §41). They write only below `bin`, which the snapshot does not hold and the guard does not touch (EVIDENCE §41). CR-23 turns off install scripts (`docs/prd/crapper.md:86`), not build targets, so these targets need no C# flag.
- D19. No `--coverage.include`. TypeScript passes each selected file to Vitest as `--coverage.include` (`tools/crapper/src/runners/typescript_cov.rs:449-482`), because Vitest reports only the files that the test run loads unless `coverage.include` names others ([Vitest coverage config](https://vitest.dev/config/coverage)). coverlet reports each method of an instrumented assembly, also a method that no test calls: `NeverCalled` gets `FNDA:0` and `BRDA` lines with hits 0 (EVIDENCE §31). So the C# run needs no include list. A file of a project that no test project references gets no `SF` record (EVIDENCE §40). crapper scores a file with no matching record as 0% (EVIDENCE §23, case f), and mutator reports its sites as uncovered, because a site is covered only when the report holds its line (`tools/mutator/src/engine.rs:180-183`). The score is the same as for a TypeScript file with zero hits.

## 5. Steps

Order. The plan starts after the crapper plan is merged (section "Order across plans"). P0 runs first, because P0 and M1 both edit `docs/prd/mutator.md`, and `git commit -- <path>` would take the half-done edit of the other step. Then M1, M2a, M2b, M2c, M3, M4, M5, and M6 run in that order. M6 copies crapper C3 and C4, which the crapper plan merged. Inside the crate the steps run in order, one cargo command at a time.

No step needs a .NET SDK. M1 item 1 needs network access, unless the cargo cache of the host already holds `tree-sitter-c-sharp` 0.24.0 (EVIDENCE §48). With no network, M1 item 1 runs the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag (EVIDENCE §50). No other step needs network access. Steps M3 and M5 copy the results of their evidence sections into the crate `LOG.md`, under a heading that starts with `C# proof:` and names `docs/evidence/csharp/EVIDENCE.md` and the sections. The code of a step does not start before its LOG entry is written.

The C# fixture sources of all three crates are stored as `.cs.txt`. crapper and mutator rename them in the `setup` of the parity run, as in the runs `fix-lines-option` and `fix-python-nested-functions`. Dryer has no `setup` key, so D2 adds a rename to its two copy functions. So the repository gates never score fixture code.

Code-writer units. Rule 3 gives each unit to a code-writer agent on a small model. C1, C4, M1, and M6 are large, so each lists its units in order. A unit names its files, its one change, and its tests. The units of a step land in that order, and the step still makes one commit. Each other step is one unit.

Crapper source (binding, Fable review of the split S2). M1 and M6 copy crapper behavior, and this plan cites crapper steps for it: C1 item 3, the names of C1 and C2, C3 items 2 to 8, C4 items 1 to 9, and C4 item 13 unit 3. Before M1 and before M6, read Steps C1 to C4 of `plans/completed/csharp-crapper.md`, and quote each cited item in each code-writer brief of M1 and M6. The Planner, the Engineers, and the QA Engineer of this run get only this plan, so the brief must hold the quoted text. The source of the behavior is the merged repository: `tools/crapper/src/languages/csharp.rs` (the names, entries, and namespaces of C1 and C2), `tools/crapper/src/discover.rs` (the discovery of C1 item 3), `tools/crapper/src/runners/csharp_cov.rs` (the coverage run of C3, and the install and recovery of C4), and the CR-40 to CR-43 text of `docs/prd/crapper.md`. When the plan text and the merged files differ, the step follows the merged files and writes the difference in `tools/mutator/LOG.md`.

Negative greps. Some Exit Criteria grep for a word that must be absent. A comment, a doc comment, or a test string with that word fails the criterion too. The words are: `cobertura` in any letter case and `dotnet-coverage` (crapper and mutator `src`), `TestCategory` (mutator `src`), `equals_value_clause` (the three `src` trees), `"type_parameter_list"` and `"&&="` (dryer `src/astnorm.rs`), `Command::new("dotnet` (the three `tests` trees), and the PRD lines that start with `- CR-44:`, `- DR-21:`, or `- MU-46:`. Steps D1, D2, C3, M3, and M6 repeat this rule in the brief of each code-writer.

### Step P0. docs: name C# in the non-goal of the mutator PRD. Runs before M1.

Files: `docs/prd/mutator.md`.

The joint Step P0 changed the non-goals of all three PRDs. This plan changes only the mutator PRD. The crapper plan and the dryer plan each change the non-goal of their own PRD in their own Step P0. The item numbers are the numbers of the joint step.

3. `docs/prd/mutator.md:35` (non-goal 1): the port adds one language, C#, and the C# mutation rules of MU-42. Add MU-41 to MU-45 to the list of exceptions in the same sentence. Non-goal 2 (`:36`) is about the rules of the original languages, so it does not change.
4. Each text names C# as the only added language.

Commit: `docs: name C# as the one added language in the mutator non-goals (MU-41, MU-42)`.

### Step M1. mutator MU-41: C# files, entries, and privacy

Files: `Cargo.toml`, `Cargo.lock`, `src/model.rs`, `src/discover.rs`, `src/ts.rs`, new `src/functions/csharp.rs`, `src/functions/mod.rs`, `src/bind.rs`, `src/cli.rs`, `src/lib.rs`, `docs/prd/mutator.md`, `parity/fixes.toml`, `parity/coverage.toml`, `tests/mu41_csharp.rs`, `README.md`, `LOG.md`.

1. Add `tree-sitter-c-sharp = "0.24.0"`. Add `Language::CSharp` with the name `csharp`. The compiler then lists each `match` to complete. This item needs network access to add the crate to `Cargo.lock`, unless the cargo cache of the host already holds `tree-sitter-c-sharp` 0.24.0, for example after C1 of the crapper plan ran on the same host (EVIDENCE §48). With no network, run the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag (EVIDENCE §50).
2. Discovery copies C1 item 3. The obj rule of D14 applies in the walk (`visit_dir`, `discover.rs:152-164`) and in `changed_sources` (`cli.rs:560-581`, relative to the root). `obj` does not join SKIP_DIRS, so `skipped_directory_text` and the help do not change.
3. `functions/csharp.rs` ports the names, namespaces, and lines of crapper C1 and C2 (MU-33). A route entry has an empty declared identifier (MU-34).
4. Privacy in `is_private`: a C# entry is private when its header holds the word `private`, as the TypeScript rule reads it. The arm `Language::CSharp => has_word(&head(), "private")` reads no name, so `own_name` cannot change it. A nested entry reads its own header. The `match` of `is_private` (`src/bind.rs:147-154`) is exhaustive, so unit 1 of item 10 adds the arm `Language::CSharp => false` to make the crate compile. Unit 4 writes its tests first: `mu_41_csharp_private_method_has_a_private_form_id` and `mu_41_csharp_private_constructor_is_private` fail on that arm. Then unit 4 replaces the arm with the header rule.
5. Help: the language lists at `src/cli.rs:26` and `:112`, and the doc comment of `src/lib.rs`. The help runs `flag-help-short` and `flag-help-long` list the fixes `help-short-names-csharp` and `help-long-names-csharp`.
6. Tests in `tests/mu41_csharp.rs`: `mu_41_csharp_files_are_found`, `mu_41_csharp_test_files_are_skipped`, `mu_41_csharp_obj_is_skipped`, `mu_41_csharp_obj_rule_leaves_other_languages_alone`, `mu_41_csharp_changed_file_below_obj_is_skipped`, `mu_41_csharp_private_method_has_a_private_form_id`, `mu_41_csharp_method_without_a_modifier_is_public`, `mu_41_csharp_route_entry_is_public`. Q2 tests: `mu_41_csharp_private_constructor_is_private` (a `private Board()` is private and a `public Board()` is public, whatever `own_name` gives for `.ctor`), `mu_41_csharp_own_name_keeps_operator_and_nested_names` (in `bind.rs`: `own_name(".ctor")` is `ctor`, `own_name("Board..ctor.Check")` is `Check`, `own_name("operator +")` is `operator +`, `own_name("Board.operator +")` is `operator +`, and `own_name("Board.get_X#2")` is `get_X`, the inputs and values that EVIDENCE §47 logs), `mu_41_csharp_snapshot_keeps_dot_ctor_and_operator_names` (a scan writes the snapshot, and a second run reads the history back: the form ids `defn/.ctor`, `defn/Board..ctor.Check`, and `defn/operator +` match, and a filter by `--lines` on the constructor line selects the `.ctor` form).
7. PRD: MU-41, AC-39, MU-5, MU-6, MU-8, a C# item 7 in MU-32, a C# rule in MU-33 with its two claim lists, and the C# rule in MU-34. Goal 2 (`docs/prd/mutator.md:30`) keeps "the six languages of the original" (finding M1 of Fable review 2) and gets the sentence "The port also reads C# (MU-41 to MU-45)." AC-2 (`:211`) gets its C# sentence in M3 item 9, because its fixture `parity/fixtures/csharp` exists only from M3 on. Non-goal 1 changed in P0. Add `csharp-language` (`fixture = "tests/mu41_csharp.rs (project built inline)"`) and the two help entries to `fixes.toml` with `approved = false`.
8. Q2 stop rule: if a test of item 6 shows that a `.ctor` name, a nested name, or an operator name breaks, stop. Write the failure in `tools/mutator/LOG.md`, commit nothing, and send it to Mads Madsen. A new crapper plan changes the name first: the corpus rows come from the crapper scanner, and the isolation criterion of section 8 allows no crapper code change. EVIDENCE §47 shows that the mutator side holds for `.ctor`, `Board..ctor.Check`, and `operator +` (owner decision 7).
9. Dryer gate: rule 10 of "Rules of the repository" applies to `functions/csharp.rs` and `functions/typescript.rs`.
10. Code-writer units, in this order (section 5). The test names start with `mu_41_csharp_`.
   1. `Cargo.toml`, `Cargo.lock`, `src/model.rs`, and each `match` that the compiler names: item 1. In `is_private` (`src/bind.rs:147-154`) the new arm is `Language::CSharp => false`, which unit 4 replaces (item 4).
   2. `src/discover.rs`, `src/cli.rs` (`changed_sources`): item 2, with `files_are_found`, `test_files_are_skipped`, `obj_is_skipped`, `obj_rule_leaves_other_languages_alone`, and `changed_file_below_obj_is_skipped`.
   3. New `src/functions/csharp.rs`, `src/functions/mod.rs`, `src/ts.rs`: item 3, with `route_entry_is_public` and `snapshot_keeps_dot_ctor_and_operator_names`.
   4. `src/bind.rs`: item 4, with `private_method_has_a_private_form_id`, `method_without_a_modifier_is_public`, `private_constructor_is_private`, and `own_name_keeps_operator_and_nested_names`. Write the tests first. `private_method_has_a_private_form_id` and `private_constructor_is_private` fail on the `Language::CSharp => false` arm of unit 1. Then replace that arm with `Language::CSharp => has_word(&head(), "private")`.
   5. `src/cli.rs`, `src/lib.rs`: the help of item 5. The orchestrator then does item 7 (`docs/prd/mutator.md`, `parity/fixes.toml`, `parity/coverage.toml`, `README.md`, `LOG.md`).

Commit: `mutator: read C# files (MU-41, AC-39)`.

### Step M2. naming corpus: C# cases in mutator and in the crapper corpus (three commits)

Fable review 1 finding M8 asks for the corpus commits right after M1 and before the coverage steps. The corpus test of each crate fails when the two copies of `tests/naming/` differ (`tools/crapper/tests/naming_parity.rs:223-237`, `tools/mutator/tests/naming_parity.rs:238-248`). The mutator test maps an unknown extension to TypeScript (`:66-75`), and `check` asserts at least 3 cases (`:143`). The crapper plan already maps `.cs` to C# in the crapper test (its Step M2b-c) and leaves the corpus as it is. So each commit stays green only in this order: M2a, M2b, M2c. This is why MU-41 is named in three commits (M1, M2a, M2c), the known exception of section "Rules of the repository". M2b is the one named exception to "one crate for each plan" (section "Paths this plan changes", owner decision 21).

M2a. Files: `tools/mutator/tests/naming_parity.rs`, `tools/mutator/LOG.md`.

1. Map the extension `cs` to `Language::CSharp` in `language_of`. Update the header doc comment. The corpus does not change, so every test still passes.

Commit: `mutator: map .cs in the naming test (MU-41, MU-33)`.

M2b. Files: `tools/crapper/tests/naming/` (the reference corpus, data files only), `tools/mutator/tests/naming/` (the synced copy), `tools/crapper/LOG.md`, `tools/mutator/LOG.md`.

1. Add C# sources to `tools/crapper/tests/naming/sources/` as `csharp-*.cs.txt`, and add a header line with a `.cs` path and no rows for each source to `tools/crapper/tests/naming/expected.txt`. Cover namespaces and nested types, accessors, constructors with a nested local function (`Board..ctor.Check`), operators, field lambdas, top-level local functions and routes, `Use`, `MapGroup` paths, a repeated route label with `#2`, local functions, and bound lambdas. Add at least 3 cases, so that the mutator `check` of M2c passes its count.
2. Run `NAMING_REGENERATE=1 cargo test --test naming_parity` in `tools/crapper`, read the diff, and run `bash ci/naming-corpus.sh sync`. The crapper scanner of the merged crapper plan (CR-40, CR-41) writes the rows. The regeneration also writes the `HEADER_NOTE` line of the crapper test as the first line of `expected.txt` (`tools/crapper/tests/naming_parity.rs:48`, `:130`). Step M2b-c of the crapper plan added CR-40 and CR-41 to that line, so both copies get the new line.
3. Change no other crapper file. `tools/crapper/tests/naming_parity.rs` already maps `.cs` (crapper plan, Step M2b-c). Write an entry in `tools/crapper/LOG.md`, as rule 7 of "How to make a change" in `AGENTS.md` asks (`AGENTS.md:53`): the C# cases, the regeneration, and that the rows come from the crapper scanner. Write the same entry in `tools/mutator/LOG.md` (owner decision 21).
4. Run `cargo test -- --skip ac_24_fixes_entries_approved` in `tools/crapper` and `cargo test` in `tools/mutator`. Both pass, because M2a maps `.cs` in mutator, Step M2b-c of the crapper plan maps `.cs` in crapper, and M1 names C# as crapper does. The skip covers the case that Mads Madsen has not yet approved the crapper entries (crapper plan, C1 item 12).
5. If the check of M2c then shows a difference, the mutator names of M1 are wrong, because M1 copies the crapper names. Fix the mutator code before the M2c commit. This plan does not change the crapper scanner.

Commit: `crapper: add C# cases to the naming corpus (CR-35, CR-40, CR-41)`.

M2c. Files: `tools/mutator/tests/naming_parity.rs`, `tools/mutator/LOG.md`.

1. Add `mu_33_ac_31_csharp_names_the_same_functions_as_crapper`, which calls `check(Language::CSharp)`.

Commit: `mutator: check the C# names against crapper (MU-41, MU-33)`.

### Step M3. mutator MU-42: C# mutation rules from the TypeScript row

Files: `src/sites.rs`, `docs/prd/mutator.md`, `parity/fixes.toml`, `parity/fixtures/csharp/`, `parity/coverage.toml`, `tests/mu42_csharp_sites.rs`, `README.md`, `LOG.md`.

0. LOG entries (findings M3 and M5). In `tools/mutator/LOG.md`, under the heading `C# proof: constant literals (docs/evidence/csharp/EVIDENCE.md §1)`, copy the literal table of §1 and its tree-sitter shapes. Under the heading `C# proof: pattern mutants (docs/evidence/csharp/EVIDENCE.md §3, §15, §16, §17, §18, §21)`, copy the pattern table of §3, the designation cases of §17, the switch cases of §18, the type pairs of §21, and the `TreatWarningsAsErrors` runs of §15 and §16.
1. The first test parses `a?.b`, `a?[i]`, `a ?? b`, `a ??= b`, `x is null`, `x is not null`, `x is > 0 and < 9`, `x is 1 or 2`, `o is string or int`, `o is string s and { Length: > 0 }`, `o is string _ or int`, `!x`, `x!`, `int? n`, `c ? 1 : 0`, `true`, `const int K = 1;`, `enum E { A = 0 }`, `[Range(0, 1)]`, and `void F(int n = 1)`, and asserts the node kinds that the rules below name. It asserts that the `pattern` field of `x is null` is a `constant_pattern` with a `null_literal` child, and that `x is not null` has a `negated_pattern` above that `constant_pattern` (EVIDENCE §33). It asserts that `s` is the `name` of a `declaration_pattern` and that `_` is a `discard` node.
2. The common row of TypeScript: `true` and `false`, `==` and `!=`, the comparisons, `+` and `-`, `*` and `/`, `&&` and `||`, delete a prefix `!`, delete a prefix `-`, and `0` and `1`. Add `prefix_unary_expression` to the unary parents for C# only. The null-forgiving `x!` (`postfix_unary_expression`) gives no site.
3. Literals that never run (D15, EVIDENCE §1): add `CSHARP_NO_SITE` beside `TYPE_NODES` with `attribute_list` and `enum_member_declaration`. Add two checks: an expression that is a direct child of `parameter`, and a `field_declaration` or `local_declaration_statement` with a `modifier` child whose text is `const` (EVIDENCE §10). `visit_node` (`sites.rs:328-331`) skips a node inside one of them when the language is C#, as it skips a TypeScript type. A `static readonly` initializer and an instance field initializer keep their sites.
4. Null operators:
   - `a ?? b` to `b` (D7). The site runs from the start of `a` to the end of `??`, the original is that text, and the mutant is empty. The category is `logical`. No site when `b` is a `throw_expression` (owner decision 16, EVIDENCE §29). This holds also when the `binary_expression` is the whole body of an `arrow_expression_clause` or a `lambda_expression`, where the mutant would compile.
   - `a?.b` to `a.b` and `a?[i]` to `a[i]`: delete the `?` token child of a `conditional_access_expression` (EVIDENCE §9, §10). The category is `optional`. The `?` of a `nullable_type` and of a `conditional_expression` gives no site.
   - `??=` and the other compound assignments give no site, because `assignment_expression` is not a binary parent. This is the TypeScript rule.
5. Patterns (D8): `is null` to `is not null` when the pattern of an `is_pattern_expression` is a `constant_pattern` that holds a `null_literal` (EVIDENCE §33) (category `equality`). Delete `not` of a `negated_pattern` (category `unary`). `and` to `or` in an `and_pattern` (category `logical`), except when the subtree of either side holds a designation: an `identifier` in the `name` field of a `declaration_pattern`, `var_pattern`, `recursive_pattern`, or `parenthesized_variable_designation`, at any depth. A `discard` is not a designation. `or` to `and` in an `or_pattern` (category `logical`), except when each side is a `constant_pattern` or a `relational_pattern`. Two type patterns keep their site (owner decision 10). The comparison flips in a `relational_pattern` (category `comparison`).
6. A mutant that does not compile is killed (MU-15, `outcome_of` at `src/workers.rs:556`). There is no new status. Section 7 Risks lists the compiler codes.
7. Tests: `mu_42_csharp_common_row_is_applied`, `mu_42_csharp_null_forgiving_has_no_site`, `mu_42_csharp_null_coalescing_drops_the_left_side`, `mu_42_csharp_no_site_before_a_throw_expression` (a declaration, a `return`, an argument, an assignment, an expression body, and a lambda body, EVIDENCE §29), `mu_42_csharp_conditional_access_drops_the_question_mark`, `mu_42_csharp_nullable_type_and_ternary_have_no_optional_site`, `mu_42_csharp_compound_assignments_have_no_site`, `mu_42_csharp_is_null_gains_not`, `mu_42_csharp_negated_pattern_loses_not`, `mu_42_csharp_negated_pattern_with_a_designation_loses_not`, `mu_42_csharp_pattern_and_or_swap`, `mu_42_csharp_and_with_a_designation_has_no_or_site`, `mu_42_csharp_designation_in_a_nested_side_is_left_out` (`o is string { Length: var n } and int`, `o is (string s) and (string t)`, and `o is int i and > 0 and < 9`), `mu_42_csharp_discard_is_not_a_designation`, `mu_42_csharp_or_of_constants_and_relations_has_no_and_site` (`1 or 2`, `1 or > 5`, `< 0 or > 10`), `mu_42_csharp_or_of_types_keeps_its_and_site`, `mu_42_csharp_relational_pattern_flips`, `mu_42_csharp_constants_have_no_site`, `mu_42_csharp_enum_values_have_no_site`, `mu_42_csharp_attribute_arguments_have_no_site`, `mu_42_csharp_parameter_defaults_have_no_site`, `mu_42_csharp_readonly_field_keeps_its_site` (a `static readonly` value runs in `.cctor`, so it keeps its site), `mu_42_csharp_instance_field_initializer_keeps_its_site` (`private int counter = 0;` runs in `.ctor`, EVIDENCE §1 `DA:24,1`), `mu_42_csharp_scan_binds_nested_sites_to_the_nested_entry` (the AC-26 sentence of item 9).
8. Fixture `parity/fixtures/csharp/` with `.cs.txt` sources and a `check.sh` test script. The run `fix-csharp-mutation-rules` renames the sources in `setup`, passes `--test-command "sh check.sh"`, so no .NET SDK is needed, and names `fix = "csharp-mutation-rules"`. The original has no C# golden, so the test checks the sites and outcomes of the port, as `tests/mu31_nested_functions.rs` does.
9. The C# row goes in the README Differences section, not in the rule list. `LANGUAGES` in `tests/parity_map.rs` (`:20-21`) stays at six. The README tells the user to add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command` for a project that sets `TreatWarningsAsErrors` or lists codes in `WarningsAsErrors` (EVIDENCE §16). PRD: MU-42 with D7, D8, and D15, AC-40. AC-2 (`docs/prd/mutator.md:211`) keeps "the six languages of the original" (finding M1 of Fable review 2) and gets the sentence "C# has the fixture `parity/fixtures/csharp` of MU-42, with its sources stored as `.cs.txt` (AC-40)." The sentence lands in this step, because the fixture exists only from here on. The tests of AC-2 do not change: the golden tests of `tests/fixtures_langs.rs` (`:101-130`) compare with recorded output of the original, which has no C#, and `mu_5_scan_detects_six_languages_and_ignores_txt` (`tests/cli_exit.rs:197-246`) lists six files. AC-26 (`docs/prd/mutator.md:235`) keeps "each of the six languages" (finding M1 of Fable review 2) and gets the sentence "In C#, a scan of `class C { bool Outer(int a) { bool inner(int b) { return b > 1; } return a > 2; } }` gives the forms `C.Outer.inner` and `Outer`. The test is `mu_42_csharp_scan_binds_nested_sites_to_the_nested_entry` in `tests/mu42_csharp_sites.rs`." So `tests/mu31_nested_functions.rs` (`:38-62`) does not change. Fix entry `csharp-mutation-rules` with `fixture = "fixtures/csharp"`, `test` naming a test of `tests/mu42_csharp_sites.rs`, and `approved = false`.
10. Preprocessor branches (D17, owner decision 14): add `mu_42_csharp_preprocessor_branch_sites_are_uncovered_without_a_da_line`. It uses the method of EVIDENCE §34, with an `#if`, an `#elif`, and an `#else` branch, and an LCOV report that holds `DA` lines only for the `#if` branch and the final `return`, as §27 shows for the branch that the build compiles. It asserts that the `#elif` and `#else` branches have their sites and that mutator reports them as uncovered, not run. Name D17 in the PRD text of MU-42.
11. Negative greps (section 5): the code-writer writes no `equals_value_clause`, no `cobertura`, and no `TestCategory` in `src`, also not in a comment or a test string.

Commit: `mutator: mutate C# with the TypeScript rules (MU-42, AC-40)`.

### Step M4. mutator MU-43: default C# test command

Files: `src/runner.rs`, `docs/prd/mutator.md`, `parity/fixes.toml`, `tests/mu43_csharp_test_command.rs`, `README.md`, `LOG.md`.

1. The default command is `dotnet test` as an argument vector, with no filter, as `npm test` has none.
2. It runs in the nearest folder above the source file that holds a `*.sln` or `*.slnx` file, else in the project root, as `npm test` runs at the nearest `package.json`, else the root. Plain `dotnet test` finds a lone `.slnx` (EVIDENCE §28). Add a form of `nearest_marker` that matches a file extension.
3. Tests: `mu_43_csharp_runs_dotnet_test_at_the_solution`, `mu_43_csharp_runs_dotnet_test_at_a_slnx_solution` (a folder with one `.slnx` and no `.sln`, EVIDENCE §28), `mu_43_csharp_runs_dotnet_test_at_the_root_without_a_solution`. They check the plan data and do not run `dotnet`.
4. PRD: MU-43, AC-41. Fix entry `csharp-default-test-command` with `fixture = "tests/mu43_csharp_test_command.rs (project built inline)"`, `test` naming the first test, and `approved = false`.

Commit: `mutator: run dotnet test as the default C# test command (MU-43, AC-41)`.

Risk: when the baseline `dotnet test` exits non-zero, mutator stops with its baseline message, and the user passes `--test-command`. A folder with two solution files fails with MSB1011 and exit 1, and a folder with no project or solution file fails with MSB1003 and exit 1, before any test runs (EVIDENCE §25). One `.sln` and one `.slnx` in one folder give MSB1011 too (EVIDENCE §28), and so does a root with a `*.csproj` and a `*.sln` (EVIDENCE §32). The README names both codes and tells the user to pass `--test-command "dotnet test <path>.sln"` with the real path.

### Step M5. mutator MU-44: C# worker isolation

Files: `src/workers.rs`, `src/cli.rs` (help sentence), `docs/prd/mutator.md`, `parity/fixes.toml`, `tests/mu44_csharp_workers.rs`, `README.md`, `LOG.md`.

This is the C# form of SKIP_LINK for `dist` and `build`, of CONFIGS, of MU-28, and of MU-30. MU-44 is required: today's worker layout makes a C# worker rewrite the root `obj/project.assets.json` and crash before any test (EVIDENCE §19, variant B).

0. LOG entry (findings M4 of Fable review 1 and M3 of Fable review 2). In `tools/mutator/LOG.md`, under the heading `C# proof: worker tree (docs/evidence/csharp/EVIDENCE.md §2, §11, §19, §22, §32)`, copy the build results of §2, the in-tree row of §11, both worker variants of §19, cases 3 and 5 of §22, and variants A and B and the two-worker rounds of §32.
1. When the selected file is a C# file, the root and each folder below it that holds a `*.csproj` file are real folders in each worker. The worker root is always a real folder. The search skips SKIP_DIRS, `bin`, and `obj`. In each folder that holds a `*.csproj` file, the root too when it holds one, the worker links no child named `bin` or `obj` and makes an empty real `bin` and `obj`, so each worker builds each project, the test projects and a project at the root too, into its own `bin` and `obj`. A root with no `*.csproj` file keeps its links to `bin` and `obj`, as for every other language, because such a root can keep scripts in `bin/` (item 5). This is the layout of EVIDENCE §19 variant A and §32 variant A: it fails on the mutant, passes on the original, and leaves the root `bin`, `obj`, and build alone. With the root `bin` and `obj` linked (§32 variant B), each worker run rewrites the root `obj/project.assets.json` and the root `Lib.dll`, and with two workers the worker with the original bytes failed in 2 of 4 rounds, so a surviving mutant can count as killed.
2. The worker copies each `*.csproj` of the folders of item 1, and each `*.sln` and `*.slnx` of the root and of the folder where the test command runs (EVIDENCE §19 variant A, §28, §32 variant A).
3. Root MSBuild and NuGet files. For a C# run, the worker neither links nor copies the root files named `global.json`, `Directory.Build.props`, `Directory.Build.targets`, `Directory.Packages.props`, and `NuGet.config` (any letter case). A worker under `<root>/target/.csharp/` walks up to the root originals: it passes on a cold cache with no root file in it (EVIDENCE §11), and it imports the root `Directory.Build.targets` (EVIDENCE §22, case 3). A copy in the worker would replace the root file and move `$(MSBuildThisFileDirectory)` into the worker (EVIDENCE §22, case 5), so the plan does not copy. The same names in a folder below the root that the worker makes real (item 1, the mutated path, or the folder where the test command runs) are copied, as MU-30 copies config modules. Copies of these files at the top of a copied tree serve the build (EVIDENCE §11, row "all four root files + localfeed/").
4. The worker does not link `TestResults` at the root and in the folder where the test command runs (MU-28, EVIDENCE §19 variant A).
5. Do not add `bin` or `obj` to SKIP_LINK. That list applies to every language, and a Python or shell project can keep code in `bin/`.
6. The port writes no backup under `target/mutator-backup` (`engine.rs:60-72`, `cli.rs:96-101`). So the backup needs no C# change.
7. Worker tree (D16, EVIDENCE §2): `new_run_dir` takes the parent folder. Its caller (`workers.rs:872`) passes `<root>/target/.csharp/mutation-workers` when the file under test is a `.cs` file, else `<root>/target/mutation-workers`. `is_worker_home` (`runner.rs:371-381`) checks only the last three names, so it finds a C# worker too. Add one sentence to the help text at `cli.rs:96-101`: "A C# run uses target/.csharp/mutation-workers." The help fix entries `help-short-names-csharp` and `help-long-names-csharp` of M1 name the sentence in their `changed_behavior`.
8. Tests: `mu_44_csharp_worker_has_its_own_obj_and_bin`, `mu_44_csharp_test_project_has_its_own_obj_and_bin`, `mu_44_csharp_root_project_has_its_own_obj_and_bin` (a root `Lib.csproj` and `Sol.sln` with the test project in `Tests/`: the worker has a copied root `Lib.csproj` and `Sol.sln`, a real empty root `bin` and `obj`, and no link to the root `bin` or `obj`, EVIDENCE §32), `mu_44_csharp_worker_copies_project_files`, `mu_44_csharp_root_msbuild_files_are_not_linked_or_copied`, `mu_44_csharp_nested_msbuild_files_are_copied`, `mu_44_csharp_worker_does_not_link_test_results`, `mu_44_csharp_rules_do_not_touch_a_python_bin` (two layouts: a Python project with a `bin/` of scripts, and a C# root with a `Sol.sln`, a `bin/` of scripts, no `*.csproj`, and the project in `src/Lib/`. In both, the worker links the root `bin` and makes no empty root `bin`), `mu_44_csharp_worker_tree_is_under_a_dot_folder` (the run folder of a `.cs` file is below `target/.csharp/mutation-workers`, the run folder of a `.py` file is below `target/mutation-workers`, and `worker_home` finds both).
9. PRD: MU-44 with D16, AC-42. Fix entry `csharp-worker-isolation` with `fixture = "tests/mu44_csharp_workers.rs (project built inline)"`, `test` naming the first test, and `approved = false`.
10. README (EVIDENCE §32). A project at the root with its tests in a subfolder needs `<Compile Remove="Tests/**" />` in the root project file, with the real folder name. Without it the root project also compiles the test sources and fails with CS0246. A root that holds a `*.csproj` and a `*.sln` gives MSB1011 for plain `dotnet test` (EVIDENCE §25, §32), so the user passes `--test-command "dotnet test <name>.sln"` with the real name.

Commit: `mutator: give each C# worker its own build output (MU-44, AC-42)`.

Risk: each worker runs its own NuGet restore, because its `obj` folders start empty (EVIDENCE §19). A package that is not in the NuGet cache comes from the feeds of the root `NuGet.config` (EVIDENCE §11, cold-cache rows). So a worker needs the same feed access as a root build. The README says so.

### Step M6. mutator MU-45: C# coverage

Files: `src/cover_run.rs`, `src/cli.rs`, `docs/prd/mutator.md`, `parity/fixes.toml`, `tests/mu45_csharp_coverage.rs`, `README.md`, `LOG.md`.

1. `COVER_ORDER` grows to seven languages with C# last. `COVERAGE_DIRS` gets `csharp`. `cover_language` gets the C# arm. Its steps copy C3 and C4, because MU-10 and MU-11 say that mutator runs the same coverage commands and installs as crapper. The units and the two-solution warning of C3 item 2, the merge of D5, the no-report warning of C3 item 6, and the test-project rule of C4 item 1 (owner decision 17) are steps too.
2. The install of D6 copies the behavior of C4 items 2 to 8 into mutator code, with the mutator folder: one snapshot for all adds of a unit (project file, `packages.lock.json`, each `Directory.Packages.props` up to the project root), the claim of the own folder `<root>/target/.mutator-csharp-restore/` (`create_dir_all` on `target/`, the delete of a left `.mutator-csharp-restore.tmp-<pid>` and a left `.mutator-csharp-restore.old-<pid>` with the own process ID before the `create_dir` (EVIDENCE §43), the `.mutator-csharp-restore.tmp-<pid>` folder with `pid.txt`, and the rename), the skip and the warning "Another mutator run (process <pid>) is changing the C# project files under <root>. C# coverage of <unit> will score 0%. Its snapshot folder is <root>/target/.mutator-csharp-restore/." while another mutator run holds the folder, with `unknown` in place of the process ID when that folder is gone or its `pid.txt` fails the number rule by the time of the read, then one read of `pid.txt` of `<root>/target/.crapper-csharp-restore/` after the rename, with the back off of C4 item 3 and the warning "A crapper run (process <pid>) is changing the C# project files under <root>. C# coverage of <unit> will score 0%. Its snapshot folder is <root>/target/.crapper-csharp-restore/." with the process ID of that read while a live crapper run holds that folder, and with the run going on when that folder is gone or its `pid.txt` cannot be read, the `before/` and `after/` copies with their `.tmp` names and renames, the delete order, the exit code check of `dotnet add package` with its warning, `dotnet restore <solution>`, the drop guard that restores from the bytes it holds in memory before the test run and ignores a missing folder, `dotnet test <solution> --no-restore`, and the recovery of a left `<root>/target/.mutator-csharp-restore/` folder in the order of checks of C4 item 8, with the `pid.txt` rule (also for the `<n>` of the `.tmp-<n>` and `.old-<n>` names), `NotFound` ignored, and the live check `libc::kill(pid, libc::c_int::default())` (mutator already depends on `libc`, `Cargo.toml:10`). mutator creates, recovers, restores from, and deletes only its own folder and its `.mutator-csharp-restore.tmp-<n>` and `.mutator-csharp-restore.old-<n>` folders. From the crapper folder it reads only `pid.txt`, and it never writes, restores, renames, or deletes that folder or its `.tmp` and `.old` folders (owner decision 19). A folder that a killed crapper run left waits for the next crapper run. mutator has its own code for its own format, because no crate depends on another crate (rule 1). The recovery runs at the start of every run, as in crapper. The call to `restore` (`cli.rs:833-837`) is no such place: `execute` calls it only for a mutation run with files (`cli.rs:946-953`), so a `--scan` run, a `--coverage-only` run (`:935-936`), and a run with no files skip it. So the call sits in `run` (`cli.rs:966-979`), right after the root is resolved (`:971`) and before `select_files`. The `-kept-` folder is `<root>/target/.mutator-csharp-restore-kept-<unix seconds>/`, and the other messages are those of C4 item 8.
3. `lines_with` reads LCOV for C#, as for TypeScript. `--coverage-report` accepts `lcov.info` for C#. The unsupported names stay unsupported.
4. Tests check the plan of steps: `mu_45_csharp_runs_dotnet_test_at_the_nearest_solution`, `mu_45_csharp_warns_and_skips_two_solutions_in_one_folder` (one `.sln` and one `.slnx`, as in C3 item 2), `mu_45_csharp_merges_project_reports`, `mu_45_csharp_missing_report_gives_no_coverage`, `mu_45_csharp_installs_restores_puts_back_then_tests_without_restore`, `mu_45_csharp_two_test_projects_share_one_snapshot`, `mu_45_csharp_install_skips_while_another_run_holds_the_snapshot` (the own folder `<root>/target/.mutator-csharp-restore/`), `mu_45_csharp_install_backs_off_from_a_live_crapper_run` (the folder `<root>/target/.crapper-csharp-restore/` holds a `pid.txt` whose process the injected check calls alive: after the run no folder whose name starts with `.mutator-csharp-restore` is left, no add runs, the warning names the crapper folder and its process ID, and no `dotnet test` call runs. When the injected check is called with the crapper process ID, it asserts that `<root>/target/.mutator-csharp-restore/pid.txt` exists and holds the own process ID. This pins the order of item 2, own folder first and then the read of the crapper folder, that the race reasoning of C4 item 3 needs. The end state of a run does not show the order, and the mutation gate cannot see an order, so this assert is the guard of the order), `mu_45_csharp_install_ignores_a_dead_crapper_folder`, `mu_45_csharp_failed_add_warns_and_skips`, `mu_45_csharp_failed_restore_puts_back_and_warns`, `mu_45_csharp_snapshot_reaches_the_project_root`, `mu_45_csharp_snapshot_holds_the_lock_file`, `mu_45_csharp_restores_on_a_panic`, `mu_45_csharp_next_run_restores_a_left_snapshot`, `mu_45_csharp_left_snapshot_keeps_a_file_the_user_changed`, `mu_45_csharp_half_restored_files_count_as_restored`, `mu_45_csharp_empty_pid_file_counts_as_dead`, `mu_45_csharp_recovery_skips_a_live_run`, `mu_45_csharp_recovery_never_touches_the_crapper_folder`, `mu_45_csharp_live_check_finds_this_process`, `mu_45_csharp_live_check_calls_an_ended_child_dead`, `mu_45_csharp_live_check_counts_eperm_as_alive`, `mu_45_csharp_runs_recovery_at_the_start_of_every_run` (a `--scan --no-coverage` run on a Python project restores a left folder whose `pid.txt` is empty), `mu_45_csharp_mstest_sdk_project_is_a_test_project`, `mu_45_csharp_collector_in_directory_build_props_is_present`, `mu_45_csharp_reads_lcov`. Each test, except the three of the next sentences, has the case of the crapper test of C3 item 8 or C4 items 9 and 13 with the same name after the prefix (`cr_42_csharp_` or `cr_43_csharp_`). `mu_45_csharp_missing_report_gives_no_coverage` has the case of `cr_42_csharp_missing_report_warns_and_scores_zero` (C3 item 8), and mutator reads no coverage for the unit. `mu_45_csharp_installs_restores_puts_back_then_tests_without_restore` has the case of `cr_43_csharp_runs_add_restore_put_back_then_test_without_restore` (C4 item 13 unit 2). `mu_45_csharp_reads_lcov` has no crapper twin, because crapper reads `lcov.info` for C# with no change (C3 item 7). Its case is item 3: `lines_with` (`tools/mutator/src/coverage.rs:124`) reads the `DA` lines of a C# `lcov.info` as it reads them for TypeScript, and `--coverage-report` accepts an `lcov.info` file for C#. In the three tests that name the other tool, crapper and mutator swap places, and so do `.crapper-csharp-restore` and `.mutator-csharp-restore`. The live check tests follow the brief of C4 item 13 unit 3.
5. PRD: MU-45 with D5, D6, D18, and D19, AC-43, and the C# lines of MU-10 and MU-11. The MU-45 text defines the mutator snapshot format in its own words (owner decision 19): the folder `<root>/target/.mutator-csharp-restore/`, its `pid.txt`, its `before/` and `after/` copies with their `absent.txt` lists and `.tmp` names, the `.mutator-csharp-restore.tmp-<pid>` and `.mutator-csharp-restore.old-<pid>` folders, the `-kept-` name, and the checks of the recovery. It also states the one read of item 2: mutator reads `pid.txt` of `<root>/target/.crapper-csharp-restore/` and nothing else there. MU-45 does not cite CR-43, and it says nothing else about the crapper folder or its format. Fix entry `csharp-coverage` with `fixture = "tests/mu45_csharp_coverage.rs (project built inline)"`, `test` naming the first test, and `approved = false`. The C# section of `README.md` gets this text, and S1 item 3 puts it in the mutator skill. Keep its last sentence on one line, because section 8 greps for it:
   > If the warning "Another mutator run (process <pid>) is changing the C# project files" repeats and no other mutator run is active, first run `ps -p <pid>` with the process ID from the warning. Restore the files by hand only when that command prints no process. When it prints a process that is not mutator, the process ID now belongs to another program: wait until that process ends, and the next mutator run restores the files. To restore by hand, copy each file in `<root>/target/.mutator-csharp-restore/before/` back to the same path below `<root>`, delete each file that `before/absent.txt` lists, and then delete `<root>/target/.mutator-csharp-restore/`. If the folder has no `before/`, no file changed, so delete only the folder. If the warning "A crapper run (process <pid>) is changing the C# project files" repeats, follow the C# section of the crapper README for `<root>/target/.crapper-csharp-restore/`. Only the next mutator run restores a folder that a killed mutator run left.
6. Negative greps (section 5): the code-writer writes no `cobertura` (any letter case), no `dotnet-coverage`, no `TestCategory`, and no `Command::new("dotnet`, also not in a comment or a test string.
7. Code-writer units, in this order (section 5). The test names start with `mu_45_csharp_`.
   1. `src/cover_run.rs`: item 1 without the install (units, the two-solution warning, the command, the merge, the no-report warning) and item 3, with `runs_dotnet_test_at_the_nearest_solution`, `warns_and_skips_two_solutions_in_one_folder`, `merges_project_reports`, `missing_report_gives_no_coverage`, and `reads_lcov`.
   2. `src/cover_run.rs`: the test-project rule and the install of item 2 up to the drop guard, with `mstest_sdk_project_is_a_test_project`, `collector_in_directory_build_props_is_present`, `installs_restores_puts_back_then_tests_without_restore`, `two_test_projects_share_one_snapshot`, `install_skips_while_another_run_holds_the_snapshot`, `install_backs_off_from_a_live_crapper_run`, `install_ignores_a_dead_crapper_folder`, `failed_add_warns_and_skips`, `failed_restore_puts_back_and_warns`, `snapshot_reaches_the_project_root`, `snapshot_holds_the_lock_file`, and `restores_on_a_panic`. This unit takes the live check as an argument, and its tests pass a closure.
   3. `src/cover_run.rs`, `src/cli.rs` (`run`, `:966-979`): the recovery of item 2 and the live check, with `next_run_restores_a_left_snapshot`, `left_snapshot_keeps_a_file_the_user_changed`, `half_restored_files_count_as_restored`, `empty_pid_file_counts_as_dead`, `recovery_skips_a_live_run`, `recovery_never_touches_the_crapper_folder`, `live_check_finds_this_process`, `live_check_calls_an_ended_child_dead`, `live_check_counts_eperm_as_alive`, and `runs_recovery_at_the_start_of_every_run`. The brief of C4 item 13 unit 3 applies.
   4. The orchestrator then does item 5 (`docs/prd/mutator.md`, `parity/fixes.toml`, `README.md`, `LOG.md`).

Commit: `mutator: run C# coverage (MU-45, AC-43)`.

### Removed and renumbered

| Earlier ID and step | Now |
| --- | --- |
| MU-41 to MU-45, M1 to M6 | same IDs. M1 privacy is the word `private`. M3 drops the Python mutants and clause lines and adds D8 and D15. M4 drops the filter. M5 covers every project folder and adds D16. M6 drops Cobertura |
| M2 (one cross-crate commit) | M2a (mutator), M2b (the corpus data of both crates, the named exception of this plan), M2c (mutator), after M1 and before M3. The crapper test change is Step M2b-c of the crapper plan |
| MU-46 (Cobertura) | removed |
| AC IDs | crapper AC-52 to AC-55, mutator AC-39 to AC-43, dryer AC-19 and AC-20, skills AC-18 |

## 6. Callers and test files

rust-analyzer does not start in this sandbox ("Could not locate working directory: Operation not permitted"). This list comes from `grep` over `tools/`. Each step that adds an enum variant gets the full list of `match` sites from the compiler, because a missing arm does not compile.

- `Language` (dryer and mutator) is matched in `functions/mod.rs`, `bind.rs`, `cover_run.rs`, `runner.rs`, `ts.rs`, `sites.rs`, `coverage.rs`, and the dryer `extract.rs` and `treesitter.rs`. A new variant does not compile until each arm exists.
- mutator `visit_dir` (`discover.rs:152`) and `changed_sources` (`cli.rs:574-581`), dryer `discover.rs:104` and `tracked_source` (`select.rs:148-159`): each gains the obj rule of D14.
- `COVER_ORDER` changes its length from 6 to 7. Only `run_coverage` reads it.
- mutator `visit_node` (`sites.rs:328-331`) gains the C# no-site check. `TYPE_NODES` does not change.
- mutator `new_run_dir` (`workers.rs:150`) gains a parent argument. Its caller `workers.rs:872` and its tests (`workers.rs:1031` and later) pass `root.join("target/mutation-workers")` unless the file is C#. `is_worker_home` (`runner.rs:371-381`) does not change.
- mutator `build_worker` (`workers.rs:422-437`), `link_children` (`:204-218`), and `copy_configs` (`:194-202`) gain the C# rules of M5 items 1 to 4. The other languages keep their links and copies.
- mutator `run` (`cli.rs:966-979`) gains the C# recovery call after the root is resolved (`:971`). `restore` (`:833-837`) and its call in `execute` (`:951-953`) do not change.
- `tests/naming_parity.rs` in both crates: the `language_of` arm. `ci/naming-corpus.sh check` must pass after M2b.
- `tests/fixes.rs` (crapper): new `cr_40` to `cr_43` checks. `tests/fixes_toml.rs` (mutator) checks that each new entry names an existing test fn, and that a test-file fixture holds that fn. `tests/parity_map.rs` (mutator) checks the help runs against the help text.
- `parity/test_status.py` (mutator) pins the approved IDs. It does not change, because the new entries are not approved.
- The help snapshots of all three crates change. The help runs list the new fix IDs. crapper hides its C# help blocks with `PORT_ONLY_HELP`.
- The PRD acceptance criteria that count six languages (crapper AC-2, dryer AC-2 and AC-17, mutator AC-2 and AC-26) keep "six languages of the original" and gain one C# sentence each (C1 item 9, D2 item 9, and M3 item 9 for mutator AC-2 and AC-26). Their tests do not change: crapper `tests/meta.rs:14-21`, dryer `tests/parity_expected.rs:39` and `:750-785`, mutator `tests/parity_map.rs:21`, `tests/fixtures_langs.rs:101-130`, and `tests/mu31_nested_functions.rs:38-62`.
- `tools/crapper/tests/naming/expected.txt` and `tools/crapper/tests/naming/sources/` (M2b): the crapper test `cr_35_ac_46_the_rows_of_the_corpus_are_the_rows_of_the_scanner` reads them. Section 8 runs it.

## 7. Risks

- Mutants that do not compile count as killed (owner decision 10, MU-15, `outcome_of` at `tools/mutator/src/workers.rs:556`, EVIDENCE §19). The evidence shows these compiler errors:
  - CS8518: `or` to `and` of two constants or relations in an `is` expression (EVIDENCE §3). D8 skips this site.
  - CS8121: `or` to `and` of two type patterns that cannot both match (EVIDENCE §3, §21). D8 keeps this site.
  - CS8780: a designation under `or` (EVIDENCE §17). D8 skips this site.
  - CS8510: a switch expression arm that a mutant makes unreachable, or that hides a later arm (EVIDENCE §18).
  - CS8120 and CS0152: the same in a switch statement (EVIDENCE §18).
  - CS0019 and CS0266: the `a || b` and `a` forms of `a ?? b` (EVIDENCE §7). D7 makes neither.
- Warnings that `TreatWarningsAsErrors` or `WarningsAsErrors` turn into errors, so the mutant counts as a false kill:
  - CS8794: `and` to `or` that always matches (EVIDENCE §3, §16).
  - CS0219: the `b` mutant of `a ?? b` when `a` is a local used nowhere else (EVIDENCE §7, §15).
  - CS8509: a flip that makes a switch expression without `_` not exhaustive (EVIDENCE §18).
  The README and the mutator skill tell the user to add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command`. The flag pair fixes both kinds of project (EVIDENCE §16), and it works in the `dotnet test` form (EVIDENCE §26).
- D15 gives up the `const` and default-value mutants. They change behavior, but no test run can cover their lines (EVIDENCE §1). The tests `mu_42_csharp_readonly_field_keeps_its_site` and `mu_42_csharp_instance_field_initializer_keeps_its_site` guard the nearest cases that run. EVIDENCE §1 ran on SDK 9.0.321 and net9.0 with coverlet.collector 6.0.2.
- A left worker tree or a stale `target/` copy can break a root SDK build (EVIDENCE §2). D16 moves the C# worker tree into a dot folder, and the project file snapshots live in the dot folders `target/.crapper-csharp-restore/` and `target/.mutator-csharp-restore/`, one for each tool (owner decision 19).
- Generated `.Designer.cs` files beside the sources are scored (D1). A user passes paths or filters to leave them out. The build writes its generated files to `obj/` (EVIDENCE §2), which is skipped.
- A C# project with no `*.sln` or `*.slnx`, or with two in one folder (`.sln` and `.slnx` counted together, EVIDENCE §28), gets no default coverage (C3 item 2), as a TypeScript project without `package.json` gets none. The user passes `--coverage-command`. The README says so.
- The coverlet install edits the project files for the length of `dotnet add package` and `dotnet restore` (D6), and the restore can use the network. The drop guard restores the files before the test run, after a failure, and on a panic. A signal does not run the guard, so the copy in the own folder of the tool under `target/` lets the next run of the same tool restore it. Until that next run, a killed run leaves the edit in place. The README says so.
- Stale snapshot. A snapshot that a killed run left can overwrite edits that the user makes to the project file before the next run. C4 item 8 and M6 item 2 restore a file only when its bytes still equal the `after/` copy, the bytes that the adds left. A file that equals its `before/` copy counts as restored, with no message. A file that differs from both copies keeps the bytes of the user, and the snapshot folder stays under a `-kept-` name with a warning. One gap stays: a run killed during the adds has no `after/` copy, so the next run restores each file that differs from `before/`. The adds last seconds, so the plan accepts this gap.
- Two runs of one tool at once. "Other agents can work in this repository at the same time." (`AGENTS.md:68`). A second run sees the own snapshot folder of a run that is in its install window. C4 item 8 and M6 item 2 skip a folder whose `pid.txt` names a live process. C4 item 3 and M6 item 2 claim the own folder with one rename, which fails while the folder exists, so of two runs of one tool only one installs. The other run skips the unit, which scores 0% with a warning that names the process and the folder.
- A crapper run and a mutator run at once (owner decision 19, Fable review 4 finding 4). Each run makes its own folder with its `pid.txt` first, and only then reads `pid.txt` of the folder of the other tool (C4 item 3, M6 item 2). So the two runs cannot both pass the check and both install. Accepted case: when both runs start at the same time, each run can see the live folder of the other. Then both runs delete their own folder and skip the install with a warning that names the other folder and its process. Both runs score the units of that run without the collector, at 0%, and warn. Neither run edits a project file, so the project stays safe. The next run installs as usual.
- A folder that a killed run left. Only the next run of the same tool recovers it (owner decision 19). Until then the edit of the killed run stays in the project files. A run of the other tool reads only the `pid.txt` of that folder, which names a dead process, so it goes on. It finds the collector present and runs no install, or its own snapshot takes the edited bytes as its `before/` copy and its guard puts them back after the adds. Either way it leaves the project files as it found them, so the next run of the killed tool still finds them as its own snapshot expects. The README and the skill of each tool say which run recovers each folder (C4 item 11, M6 item 5, S1 items 2 and 3).
- Two runs of one tool recover the same dead folder (Fable review 5 finding 5). Runs Y and Z of one tool both read a `pid.txt` that names a dead process. Y recovers the folder, deletes it, and later claims a new folder for its own install. Z can then restore from the new `before/` of Y and delete the live folder of Y. The files still end at the right bytes: the `before/` of Y holds the bytes that Z restores, the guard of Y restores from the bytes that it holds in memory and ignores a missing folder (C4 item 7), and recovery ignores `NotFound` (C4 item 8, M6 item 2). Z can undo the edit of Y before the test run of Y, so Y can score 0% with the warning of C3 item 6. The plan accepts this case.
- PID reuse. After a kill, the system can give the PID of the dead run to a new process. The check of `kill(pid, 0)` tests only "the validity of pid" ([POSIX kill](https://pubs.opengroup.org/onlinepubs/9799919799/functions/kill.html)), so recovery leaves the folder alone while that process lives. Each install under that root then warns and skips: a run of the same tool cannot claim the folder, and a run of the other tool backs off from it. The warning names the process and the folder that holds the `pid.txt`, `<root>/target/.crapper-csharp-restore/` or `<root>/target/.mutator-csharp-restore/`. Recovery runs at the first run of the tool that owns the folder after that process ends. Until then the README and skill text of C4 item 11 and M6 item 5 tell the user to run `ps -p <pid>` with the process ID from the warning first, and to restore the files from `before/` and delete the folder only when that command prints no process.
- The mutation gate on the live check (Fable review 5 finding 4). mutator flips a Rust `0` to `1` (`integer_literal` in NUMBERS, `tools/mutator/src/sites.rs:65-72`, `visit_constant` at `:310-313`, and the test `mu_12_rust_row_is_applied` at `:554-571`). A literal null signal in `libc::kill(pid, 0)` would give the mutant `libc::kill(pid, 1)`, and `libc::SIGHUP` is 1 (EVIDENCE §45). With the default action, SIGHUP ends the test process, so the gate kills that mutant. But a parent that ignores SIGHUP passes the ignore to the test process. Then the call returns 0, the test passes, and the mutant survives (EVIDENCE §45, the `trap '' HUP` run). No test can kill it then, and mutator has no way to exclude a site: `visit_node` skips only TypeScript types (`sites.rs:328-331`). So the check writes the null signal with no literal: `libc::kill(pid, libc::c_int::default())`. `libc::c_int` is `i32` ([libc 0.2.191 c_int](https://docs.rs/libc/0.2.191/libc/type.c_int.html)), and the `Default` of `i32` "Returns the default value of `0`" ([Rust i32](https://doc.rust-lang.org/std/primitive.i32.html)). That expression gives no site. `visit_constant` adds a site only for a NUMBERS node whose text is `0` or `1` (`:310-313`). The other leaf visitors (`:318-326`) match only a binary operator under a binary parent (`:260-270`), the TypeScript `?.` (`:279-286`), `!` and `not` (`:288-293`), a prefix `-` (`:295-299`), and `true` and `false` (`:301-308`). `visit_compound` acts only for Python (`:340-345`). The leaves of `libc::c_int::default()` are names, `::`, and parentheses. So the gate makes no SIGHUP mutant, and the safety of the gate does not rest on the action of a signal. These points also hold:
  - mutator never mutates test code (MU-26, `tools/mutator/src/functions/rust.rs:85-107`), so the PIDs that the tests pass do not change.
  - The install and the recovery take the check as an argument, so their tests never pass a `pid.txt` value to the real `kill`. `runs_recovery_at_the_start_of_every_run` writes an empty `pid.txt`, which counts as dead with no call.
  - The tests of the real check hold on macOS (EVIDENCE §44). The own PID gives 0. PID 1 gives `EPERM` for user 501, also inside the nono sandbox. The PID 1 test first checks with its own call that PID 1 gives `EPERM`, so a root run skips it. An ended child gives 0 until its parent waits for it, and `ESRCH` after the wait, so the ended-child test calls `wait` first.
  - One gap stays. Between the wait and the check, the system can give the PID of the waited child to a new process. Then the check calls it alive, and the test fails once. No signal reaches that process, because the check sends only the null signal. The wait and the check are two statements that follow each other, so the plan accepts this gap.
- A root run skips the case of `live_check_counts_eperm_as_alive` in both crates, because PID 1 does not give `EPERM` for root. The test prints the skip with `eprintln!`, and `cargo test` hides the output of a test that passes. So a root run passes with no visible sign of the skip. The plan accepts this (Fable review 5 finding 7).
- A project with `Sdk="MSTest.Sdk"` and no version builds only with a `msbuild-sdks` pin in `global.json`. Without the pin `dotnet test` exits 1 with MSB4236 (EVIDENCE §39), so C3 item 5 gives the exit warning, as for any build that fails.
- A file of a project that no test project references gets no `SF` record (EVIDENCE §40). crapper scores it 0% (EVIDENCE §23, case f), and mutator reports its sites as uncovered (`tools/mutator/src/engine.rs:180-183`). D19 records this.
- `coverlet.collector` runs MSBuild targets at build time (EVIDENCE §41). They start no program and write only below `bin` (EVIDENCE §41). The snapshot and the guard do not touch `bin`. D18 records this.
- In NuGet locked mode the add fails with NU1004 and changes no file (EVIDENCE §14). C4 item 5 warns and skips the unit. The user adds the collector to the test project by hand. The README says so.
- A test run that writes no `coverage.info`, for any reason, exits 0 (EVIDENCE §6, §14). C3 item 6 warns and scores 0%.
- The collector is unpinned (owner decision 11). A later coverlet version can change its output. The evidence ran with 10.1.1 on net9.0 (EVIDENCE §4).
- The grammar parses each `#if` branch as real code (EVIDENCE §27). crapper and dryer read every branch (D17). mutator reports the sites of a branch that the build does not compile as uncovered (owner decision 14), so the gate "no uncovered sites" fails for such a file. The mutator README and skill say so.
- Fixture `.cs` files would be scored by the repository gates. All three crates store them as `.cs.txt`, and P1 renames the source files of the evidence.
- M2b changes data files of the crapper crate and `tools/crapper/LOG.md`. The crapper gates read no `.txt` or `.md` file, so they see no changed source. The criterion `cd tools/crapper && cargo test --test naming_parity` of section 8 proves that the rows are the rows of the crapper scanner.

Rejected options:

- Cobertura and `dotnet-coverage`: TypeScript reads only LCOV.
- The C# default privacy rule: TypeScript reads only the written word `private`.
- The Python mutants and MU-24 clause lines for C#: they are Python fixes, not TypeScript ones.
- A `no-mutate` filter: `npm test` has none.
- `a ?? b` to `a || b` or to `a`: CS0019 and CS0266 (EVIDENCE §7).
- The long install window (edit kept for the whole test run): the short window works with a clean tree (EVIDENCE §6, §13, §14).
- A restore right after `dotnet add package`, as TypeScript does: the test run then loses the collector (EVIDENCE §6).
- A pinned collector version: the owner chose the latest (owner decision 11).
- A separate status for mutants that do not compile: the owner chose kills (owner decision 10).
- A skip for two type patterns: it loses the 5 of 9 pairs that compile (EVIDENCE §21).
- `or` to `and` skip for "two constants or two types": wrong at both edges (EVIDENCE §3, x1mut, x2mut, x3mut).
- Copies of the root MSBuild and NuGet files in the worker: a copy replaces the root file and moves `$(MSBuildThisFileDirectory)` (EVIDENCE §22).
- A global `bin` or `obj` skip in discovery or SKIP_LINK: it drops code of other languages and changes their output against the pins.
- `obj` beside a `*.csproj` only: it needs a file lookup for each folder.
- `tree-sitter-python` from the git pin in crapper and mutator: it changes their trees.
- One cross-crate commit for M2: the owner asked for a crapper commit and a mutator commit.
- A new path for the worker tree of every language: it changes the six other languages and their help.
- Keep the `b` site of `a ?? throw` as the whole body of an arrow clause or a lambda, where it compiles (EVIDENCE §29): one more parent check for a rare form (owner decision 16).
- "Seven languages" in the AC text: the AC tests match the real file extension or compare with a golden of the original, and the C# fixtures hold `.cs.txt` and have no original (finding M1 of Fable review 2).
- Restore a left snapshot when it is newer than the file: file times change with a copy or a checkout, and the `after/` copy compares bytes.
- A `-` case in the `BRDA` merge: coverlet writes integer hits only (EVIDENCE §31).
- Root `bin` and `obj` linked for a project at the root: a surviving mutant can count as killed (EVIDENCE §32 variant B).
- A file lock (`flock` or `File::try_lock`) in place of `pid.txt`: owner decision 18 chose the PID file, and mutator already calls `libc::kill` (`tools/mutator/src/runner.rs:330`).
- One shared snapshot folder `<root>/target/.csharp-restore/` for both tools (the earlier owner decision 19, and the simpler option of Fable review 4 finding 4): each tool would recover and delete a folder that the other tool made, which breaks owner decision 20. The revised owner decision 19 gives each tool its own folder.
- A check of the folder of the other tool before the own folder exists: two runs can each check, find none, and both install (Fable review 4 finding 4). C4 item 3 and M6 item 2 make the own folder first.
- Fix A of Fable review 5 finding 4 (a brief that forbids a gate run under `nohup`): a parent can ignore SIGHUP in other ways, for example `trap '' HUP` (EVIDENCE §45), so a rule about `nohup` does not close the gap. The plan uses fix B.
- Recovery that also deletes a `.tmp-<n>` or `.old-<n>` folder whose `<n>` is the own process ID: the claim of C4 item 3 already deletes both before its `create_dir`, so the delete stays in one place.
- `create_dir` of the snapshot folder and then a write of `pid.txt`: a second run can see the folder before `pid.txt` exists and delete it (Fable review 4 finding 1). The plan renames a whole folder with its `pid.txt` into place.
- One snapshot folder for each process: a second run would take the bytes that the first run edited as its `before/` copy.
- The C# corpus cases in the crapper plan, with the synced mutator copy: mutator `cargo test` fails from that commit until M1 and M2a land (`tools/mutator/tests/naming_parity.rs:66-75`), and the crapper plan changes a mutator path.

## 8. Exit Criteria

Each command runs from the root of the checkout, builds what it needs, and leaves the checkout clean. A cargo test filter that matches no test exits 0 (EVIDENCE §20), so the grep lines below prove that the named tests exist.

The first seven criteria are preconditions. They check the evidence that Step P1 of the crapper plan added, that the crapper plan is archived, and the crapper code and PRD text that M1, M2b, and M6 need (Fable review of the split S2 and S3). Section "Order across plans" asks the owner to run them by hand before `/implement`.

- `test -f docs/evidence/csharp/EVIDENCE.md` exits 0.
- `bash -c 'for n in $(seq 1 50); do grep -q "^## $n\. " docs/evidence/csharp/EVIDENCE.md || exit 1; done'` exits 0.
- `test -f plans/completed/csharp-crapper.md` exits 0.
- `grep -q '^- CR-41:' docs/prd/crapper.md` exits 0.
- `grep -q '^- CR-43:' docs/prd/crapper.md` exits 0.
- `grep -qF '"cs" => "csharp"' tools/crapper/tests/naming_parity.rs` exits 0.
- `test -f tools/crapper/src/runners/csharp_cov.rs` exits 0.
- `grep -qx 'tree-sitter-c-sharp = "0.24.0"' tools/mutator/Cargo.toml` exits 0.
- `bash -c 'grep -A1 -x "name = \"tree-sitter-c-sharp\"" tools/mutator/Cargo.lock | grep -qx "version = \"0.24.0\""'` exits 0.
- `grep -qx 'tree-sitter-python = "0.25.0"' tools/mutator/Cargo.toml` exits 0.
- `cd tools/mutator && cargo test` exits 0.
- `cd tools/mutator && cargo test csharp` exits 0. It proves MU-41 to MU-45 of section 5 of the mutator PRD, one line for each test.
- `cd tools/mutator && cargo clippy --all-targets` exits 0.
- `cd tools/mutator && cargo fmt --check` exits 0.
- `bash ci/naming-corpus.sh check` exits 0.
- `cd tools/crapper && cargo test --test naming_parity` exits 0. It proves that the C# rows of M2b are the rows of the crapper scanner (CR-35), and cargo prints one line for each test.
- `grep -qF 'CR-28 to CR-34, CR-40, CR-41). The file' tools/crapper/tests/naming/expected.txt` exits 0.
- `grep -rqF 'equals_value_clause' tools/mutator/src` exits with status 1.
- `grep -qF -- '--no-restore' tools/mutator/src/cover_run.rs` exits 0.
- `grep -rq 'fn mu_41_csharp' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_41_csharp_snapshot_keeps_dot_ctor_and_operator_names' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_41_csharp_obj_rule_leaves_other_languages_alone' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_instance_field_initializer_keeps_its_site' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_designation_in_a_nested_side_is_left_out' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_discard_is_not_a_designation' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_or_of_constants_and_relations_has_no_and_site' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_or_of_types_keeps_its_and_site' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_preprocessor_branch_sites_are_uncovered_without_a_da_line' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_no_site_before_a_throw_expression' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_42_csharp_scan_binds_nested_sites_to_the_nested_entry' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_43_csharp' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_43_csharp_runs_dotnet_test_at_a_slnx_solution' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_44_csharp' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_44_csharp_root_msbuild_files_are_not_linked_or_copied' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_44_csharp_root_project_has_its_own_obj_and_bin' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_44_csharp_rules_do_not_touch_a_python_bin' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_failed_add_warns_and_skips' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_next_run_restores_a_left_snapshot' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_left_snapshot_keeps_a_file_the_user_changed' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_mstest_sdk_project_is_a_test_project' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_two_test_projects_share_one_snapshot' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_half_restored_files_count_as_restored' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_recovery_skips_a_live_run' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_install_skips_while_another_run_holds_the_snapshot' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_install_backs_off_from_a_live_crapper_run' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_install_ignores_a_dead_crapper_folder' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_recovery_never_touches_the_crapper_folder' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_runs_recovery_at_the_start_of_every_run' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_warns_and_skips_two_solutions_in_one_folder' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_snapshot_holds_the_lock_file' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_failed_restore_puts_back_and_warns' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_collector_in_directory_build_props_is_present' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_empty_pid_file_counts_as_dead' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_live_check_calls_an_ended_child_dead' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_live_check_counts_eperm_as_alive' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -rq 'fn mu_45_csharp_live_check_finds_this_process' tools/mutator/src tools/mutator/tests` exits 0.
- `grep -qF '.mutator-csharp-restore' tools/mutator/src/cover_run.rs` exits 0.
- `grep -qF '.crapper-csharp-restore' tools/mutator/src/cover_run.rs` exits 0.
- `grep -qF 'libc::c_int::default()' tools/mutator/src/cover_run.rs` exits 0.
- `grep -rqF '.csharp-restore' tools/mutator/src tools/mutator/README.md docs/prd/mutator.md` exits with status 1.
- `grep -q 'fn mu_33_ac_31_csharp_names_the_same_functions_as_crapper' tools/mutator/tests/naming_parity.rs` exits 0.
- `test -z "$(git ls-files 'tools/mutator/parity/fixtures/*.cs')"` exits 0.
- `test -z "$(git ls-files 'tools/crapper/tests/naming/*.cs' 'tools/mutator/tests/naming/*.cs')"` exits 0.
- `bash -c 'for f in csharp-language help-short-names-csharp help-long-names-csharp csharp-mutation-rules csharp-default-test-command csharp-worker-isolation csharp-coverage; do grep -qx "id = \"$f\"" tools/mutator/parity/fixes.toml || exit 1; done'` exits 0.
- `grep -qF 'C# proof: constant literals (docs/evidence/csharp/EVIDENCE.md §1)' tools/mutator/LOG.md` exits 0.
- `grep -qF 'C# proof: pattern mutants (docs/evidence/csharp/EVIDENCE.md §3, §15, §16, §17, §18, §21)' tools/mutator/LOG.md` exits 0.
- `grep -qF 'C# proof: worker tree (docs/evidence/csharp/EVIDENCE.md §2, §11, §19, §22, §32)' tools/mutator/LOG.md` exits 0.
- `grep -qF -- '-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=' tools/mutator/README.md` exits 0.
- `grep -qF 'Compile Remove' tools/mutator/README.md` exits 0.
- `grep -qF 'target/.mutator-csharp-restore/' tools/mutator/README.md` exits 0.
- `grep -qF 'Only the next mutator run restores a folder that a killed mutator run left.' tools/mutator/README.md` exits 0.
- `grep -rqE 'Command::new\("dotnet' tools/mutator/tests` exits with status 1.
- `grep -rqi 'cobertura' tools/mutator/src` exits with status 1.
- `grep -rqF 'dotnet-coverage' tools/mutator/src` exits with status 1.
- `grep -rqF 'TestCategory' tools/mutator/src` exits with status 1.
- `grep -q '^- MU-45:' docs/prd/mutator.md` exits 0.
- `grep -q '^- MU-46:' docs/prd/mutator.md` exits with status 1.
- `bash -c 'sed -n "/^## 4. Non-goals/,/^## 5/p" docs/prd/mutator.md | grep -qF "C#"'` exits 0.
- `bash -c 'awk "/^\[\[fix\]\]/{p=0} /^id = .*csharp/{p=1; n++} p && /^approved = true/{bad=1} END{exit !(n>0 && !bad)}" tools/mutator/parity/fixes.toml'` exits 0.
- `bash -c 'cd tools/mutator && cargo build --release && ./target/release/mutator --help | grep -qF "C#"'` exits 0.
- `test -z "$(git status --porcelain -- tools/mutator tools/crapper/tests/naming tools/crapper/LOG.md docs/prd/mutator.md)"` exits 0.
- `test -z "$(git diff --name-only master... -- . ':!plans/.review' ':!plans/csharp-*.md' ':!plans/completed/csharp-*.md' ':!tools/mutator' ':!docs/prd/mutator.md' ':!tools/crapper/tests/naming' ':!tools/crapper/LOG.md')"` exits 0. It proves that this plan changes only the paths of section "Paths this plan changes", with the two named crapper paths.

## 9. Open questions for Mads Madsen

The owner answers settled Q0 to Q4, Q10, Q11, and Q12, and the proof rounds settled the old Q5 and Q6 to Q9 (EVIDENCE §24 to §27), the gaps of Fable review 2 (EVIDENCE §28 to §38), the open points of Fable review 3 (EVIDENCE §39 to §41), the points of Fable review 5 findings 3 and 4 (EVIDENCE §43 to §45), the points of the Fable review of the split (EVIDENCE §47, §48), and finding N1 of the Fable review of the split 2 (EVIDENCE §50). Section "Owner decisions that this plan applies" applies them. Owner decisions 18 and 19 settle the PID file and the snapshot folders of Fable review 4. Mads Madsen chose option 1 for Q11, the split into four plans (the answer below owner decision 20), and option (a) for Q12 (owner decision 21). Mads Madsen chose to allow `tools/crapper/LOG.md` for S7 of the Fable review of the split (owner decision 21). No question is open.

Run `bun ~/.omp/agent/commands/review-tools/review.ts extract --plan plans/csharp-mutator.md` after each change to this plan. The lists `status_unstated`, `malformed_commands`, `skipped_commands`, and `review_dir_diffs` must be empty. Section 8 has 84 criteria.

## 10. Fable reviews 1 to 5: how each finding was applied

- M1 (`obj` in the shared skip list): D14, section 4.1 row Skip dirs, C1 item 3, M1 item 2, D2 item 1, the `obj_rule_leaves_other_languages_alone` tests, section 8. The plan applies the first fix of Fable (C# files only).
- M3 (C# literals that never run): D15 (EVIDENCE §1), M3 items 0, 1, 3, and 7.
- M4 (worker tree inside the C# project glob): D16 (EVIDENCE §2), M5 items 0, 6, 7, and 8, section 7. The port writes no backup, so only the worker tree needs a remedy.
- M5 (`or` to `and` pattern mutants): D8 (EVIDENCE §3, §17, §18, §21), M3 items 0, 5, and 7, the compiler code and `TreatWarningsAsErrors` risks in section 7.
- M6 (snapshot scope and restore guard): D6 (EVIDENCE §4, §6, §13, §14), owner decisions 8 and 9, C4 items 0 and 2 to 9, M6 item 2, section 7.
- M8 (M2 commits and order): M2 is split into M2a, M2b, and M2c, and runs after M1 and before M3 (section 5 Order). M2b carries the data files of the crapper corpus, the named exception of this plan (owner decision 21). The crapper test change is Step M2b-c of the crapper plan. MU-41 in three commits is the named exception in section "Rules of the repository".
- m4 (missing criteria): section 8 (crapper lock, grammar lock loop, dryer python pin, crapper parity runner tests, and the `grep 'fn ...'` lines, because a zero-test filter exits 0, EVIDENCE §20). dryer and mutator run their Python runner tests under `cargo test`.
- m6 (M3 to M6 name no fix ids): M3 item 9, M4 item 4, M5 item 9, M6 item 5, section 8.
- m7 (stale last sentence): section 9, last paragraph.
- m9 (plan file untracked): section 1, the "Before /implement" note.
- Q0 to Q3: owner decisions 5 to 8, Step P0, C1 items 6, 7, and 10, C2 items 1 and 5, M1 items 6 and 8, C4, M6, and "Non-goals of this plan".

### Proof round

One line for each claim of the earlier revision and of Fable's proof review, with its verdict and its source. "EVIDENCE §N" is section N of `docs/evidence/csharp/EVIDENCE.md`.

- D15, the four literal kinds get no `DA` line: PROVEN, EVIDENCE §1. Applied in D15 and M3 item 3. Instance and `static readonly` initializers keep their sites (M3 item 7).
- `equals_value_clause` under `parameter`: DISPROVEN, the node does not exist in 0.24.0, EVIDENCE §1, §10. Replaced by "an expression that is a direct child of `parameter`" (section 2, M3 item 3).
- D16, a worker under `target/` breaks a root build: PROVEN, EVIDENCE §2. D16 and M5 item 7 no longer depend on a proof.
- D8, `or` to `and` of constants or types gives CS8518 and CS8120: PARTLY. The codes are CS8518 and CS8121, EVIDENCE §3. CS8120 is the switch statement code, EVIDENCE §18. The skip rule is now "constant or relational on both sides" (D8).
- D8, the designation rule: PROVEN with code CS8780 and subtree scope, EVIDENCE §17. Applied in D8 and M3 item 5.
- D8, type pairs: depend on type facts, EVIDENCE §21. No skip (owner decision 10).
- Pattern mutants in switch arms: more non-compiling sites (CS8510, CS8120, CS0152, warning CS8509), EVIDENCE §18. Counted as kills (section 7).
- `TreatWarningsAsErrors` turns CS8794 into an error: PROVEN, EVIDENCE §3, §16.
- CS0219 for the `b` mutant under `TreatWarningsAsErrors`: PROVEN, EVIDENCE §15.
- README advice `-p:TreatWarningsAsErrors=false`: PARTLY. It needs `-p:WarningsAsErrors=` too, EVIDENCE §16. The `dotnet test` form works with both flags, EVIDENCE §26 (old Q9).
- C4, the add edits the central `Directory.Packages.props`: PROVEN, EVIDENCE §4. The add also strips the final newline and never writes `Directory.Build.props`.
- D6, the edit must last for the whole test run: DISPROVEN as a need. The short window works, EVIDENCE §6, §13, §14 (owner decision 9).
- Short window with a lock file: PROVEN, and the lock file joins the snapshot, EVIDENCE §14.
- Locked mode: `dotnet add package` fails with NU1004 and changes nothing, EVIDENCE §14. C4 item 5 warns and skips.
- A missing collector exits 0 with no report: PROVEN, EVIDENCE §6. C3 item 6 warns.
- D5, one LCOV per test project with the shared file: PROVEN, EVIDENCE §5.
- `--results-directory` layout: PROVEN, one GUID folder for each test project directly under `raw`, EVIDENCE §12.
- crapper reads only `DA` and `BRDA`, keeps the last record, accepts only `lcov.info`, and matches resolved `SF` paths: PROVEN, EVIDENCE §23. No extra path handling (C3 item 4).
- D7, `a || b` fails and `b` compiles: PROVEN, EVIDENCE §7.
- The grammar crate exists under MIT with no runtime dependency on tree-sitter: PROVEN, EVIDENCE §8.
- The grammar works on 0.27.2 and on 0.25.10 with identical output: PROVEN, EVIDENCE §9. T0 is an owner choice (owner decision 2).
- Node names of the plan: PARTLY, 68 of 69 exist, EVIDENCE §10. The one missing name is gone from the plan.
- MU-29 HTML copies have no C# meaning: PROVEN, the worker of links builds and kills the mutant without them, EVIDENCE §19.
- MU-44 worker layout: PROVEN and required, EVIDENCE §19.
- Root MSBuild and NuGet files in an in-tree worker: not needed, walk-up finds them, EVIDENCE §11, §22. M5 item 3 neither links nor copies them.
- Zero-test `cargo test` exits 0: PROVEN, EVIDENCE §20. The `grep 'fn ...'` criteria stay.
- MU-41 in three commits: stays. The owner accepted the exception (owner decision 15).
- Old Q6, the full C3 command writes one report for each test project under `raw`: PROVEN, EVIDENCE §24.
- Old Q7, two solution files or no project: PROVEN, MSB1011 and MSB1003 with exit 1, EVIDENCE §25. Applied in the M4 risk.
- Old Q8, `#if` and `#else` parse as real code in both branches, and the inactive branch has no `DA` line: PROVEN, EVIDENCE §27. Applied as D17, C1 item 11, M3 item 10, and owner decision 14.

### Fable review 2: how each finding was applied

- M1 ("seven languages" with no test step): the AC text keeps "six languages of the original" and gains one C# sentence in C1 item 9, D2 item 9, M1 item 7, and M3 item 9 (AC-26, with the new test `mu_42_csharp_scan_binds_nested_sites_to_the_nested_entry`). D2 item 6 drops "AC-17 then counts seven languages". Section 6 and section 7 (rejected options). No test file changes for the AC text, because each AC test matches the real extension or compares with a golden of the original.
- M2 (facts with no source): `.slnx` and the joint count in C3 item 2, M4 item 2, M5 item 2, sections 4.1 and 4.2 (EVIDENCE §28). `throw`: owner decision 16, D7, M3 items 4 and 7 (EVIDENCE §29). C4 detection: owner decision 17, C4 item 1, M6 item 1 (EVIDENCE §30, §38). BRDA `-`: dropped from C3 item 4 (EVIDENCE §31). Primary constructor and its `base_list` decision: C1 item 4, section 2 (EVIDENCE §35, `grammar.js:303-310`, `:398-407`). `#elif`: D17, C1 item 11, M3 item 10, D2 items 2 and 7 (EVIDENCE §34, `node-types.json:4820`). `x is null`: M3 items 1 and 5 (EVIDENCE §33). Grammar line numbers: section 2 (EVIDENCE §36). `grammar.js` now exists: section 2, P1 item 3.
- M3 (project at the root): M5 items 0, 1, 2, 8, and 10, M4 risk, sections 4.2, 7, and 8 (EVIDENCE §32).
- M4 (risks for `/implement`): section 5 Order and the headings of P0 and D1. Code-writer units in C1 item 14, M1 item 10, and M6 item 7. The dryer gate in rule 10, C1 item 13, and M1 item 9.
- M5 (MU-41 exception open): owner decision 15, "Rules of the repository", the section 7 risk removed.
- Missing raw logs: section 2 bullets of §24 and §25 (`r4/q6.log`, `r4/q7-none.log`, EVIDENCE §37).
- D17 and dryer: D2 items 2, 7, and 9, the "Preprocessor branches" rows of sections 4.1, 4.2, and 4.3, section 8.
- Restore trigger: one trigger, at the start of every run, in C4 item 8 and M6 item 2.
- Stale snapshot: C4 items 3 and 8, M6 item 2, section 7, section 8. The check compares with the bytes that the add left.
- Unlisted deviations: D18 (`--ignore-scripts`) and D19 (`--coverage.include`) in section 4.5, the CR-23 row of section 3.1, the Vitest row of section 4.1.
- Fragile negative greps: section 5 preamble, D1 item 6, D2 item 10, C3 item 12, M3 item 11, M6 item 6.
- Untracked plan: section 1 note. No step.

### Proof round 4

- `.slnx` restore, coverage, and the joint MSB1011 count: PROVEN, EVIDENCE §28. Applied in C3 item 2, M4 item 2, M5 item 2.
- `a ?? throw`, the `b` mutant: PARTLY. CS8115 in a declaration, a `return`, an argument, and an assignment, and it compiles as an expression body or a lambda body, EVIDENCE §29. Applied as owner decision 16, D7, M3 items 4 and 7.
- Collector in `Directory.Build.props` and the test-project marker: PARTLY, EVIDENCE §30. The props reference works, and MSTest.Sdk names no `Microsoft.NET.Test.Sdk`. Applied as owner decision 17 and C4 item 1.
- BRDA `-`: DISPROVEN, coverlet writes integer hits, EVIDENCE §31. Dropped from C3 item 4.
- MU-44 with a project at the root: PROVEN, variant A works and variant B corrupts the root build output, EVIDENCE §32. Applied in M5 items 1, 2, 8, and 10.
- `x is null` node kinds: PROVEN, EVIDENCE §33. Applied in M3 items 1 and 5.
- `#elif`: PROVEN, EVIDENCE §34. Applied in D17 and the tests of C1 item 11, M3 item 10, and D2 item 7.
- `grammar.js` line cites: PARTLY, 16 of 19 right, EVIDENCE §36. Three lines fixed in section 2.
- Raw logs of §24 and §25 "none": PROVEN, EVIDENCE §37. Cited in section 2.
- `dotnet add package coverlet.collector` on an MSTest.Sdk project: PROVEN, EVIDENCE §38. Applied in C4 item 1.

### Fable review 3: how each finding was applied

- N1 (a prose code span in section 8 is read as a command): section 8, first paragraph. The words cargo test and grep lost their code spans. No other prose code span in section 8 holds a command of more than one word.
- N2 (C2 run name): C2 files and item 6, section 8 run loop. The run is `fix-csharp-nested-functions` and the recording `parity/recorded/fix-csharp-nested-functions/`, because `tests/fixes.rs` looks up `fix-<fix id>` (`:39`, `:124`). The other crapper runs already fit. mutator runs use `name = "fix-<fix id>"` (`parity/coverage.toml:338`, `:358`, `:372`, `:383`), and `fix-csharp-mutation-rules` of M3 item 8 fits. dryer has no prefix rule: `dr_pb_3_every_fix_case_has_a_fixes_entry` (`tests/parity_expected.rs:899-920`) needs the `fixture` of an entry to equal the case name, so D2 item 9 now names the `fixture` of each entry. D1 already does.
- N3 (C4 cannot wire recovery): C4 files (`src/cli.rs`, `Cargo.toml`, `Cargo.lock`), C4 item 8 (the call at the start of `analyze`), C4 item 13 (three code-writer units), section 5 "Code-writer units". mutator has the same gap: `restore` runs only for a mutation run with files (`cli.rs:946-953`). M6 items 2 and 7 move the C# recovery to `run` (`cli.rs:966-979`). Section 6.
- N4 (stale-snapshot holes): C4 items 2 to 5, 8, and 9, M6 items 2, 4, and 7, section 7, section 8. All adds of a unit share one snapshot, `before/` and `after/` are written to a `.tmp` name and renamed, and a file that equals `before/` counts as restored with no message. New tests `cr_43_csharp_two_test_projects_share_one_snapshot`, `cr_43_csharp_half_restored_files_count_as_restored`, and their `mu_45` twins.
- N5 (recovery races with a live run): C4 items 3, 8, 9, and 13, M6 items 2, 4, and 7, section 6, section 7 (two new risks), rejected options, section 8. `pid.txt` holds the process ID, `libc::kill(pid, 0)` checks it (POSIX), and crapper gains `libc`. The install also skips a unit while a live run of either tool holds a snapshot. New tests `cr_43_csharp_recovery_skips_a_live_run`, `cr_43_csharp_install_skips_while_another_run_holds_the_snapshot`, `cr_43_csharp_live_check_finds_this_process`, and their `mu_45` twins.
- N6 (root `bin` in M5 item 1): M5 items 1, 2, and 8, section 4.2 row "Build output not linked", section 8.
- N8 (MSTest.Sdk without a version): owner decision 17, C4 item 1, section 2, section 7 (EVIDENCE §39).
- N9 (thin mutator tests): M4 item 3 (`.slnx`), M6 items 4 and 7 (recovery at every run, two solutions with a `.slnx`, lock file, failed restore, `Directory.Build.props`), section 8.
- N11 (D18 and D19 not in the PRD items): C3 item 10 (D19), C4 item 11 (D18), M6 item 5 (D18 and D19).
- N14 (forward reference in M1): M1 item 7, M3 item 9, section 6.
- "Not checked" D19: D19 and section 7 (EVIDENCE §40).
- "Not checked" D18: D18 and section 7 (EVIDENCE §41).

### Proof round 5

- `Sdk="MSTest.Sdk"` without a version: PROVEN with a `msbuild-sdks` pin in `global.json`, and MSB4236 without the pin, EVIDENCE §39. Applied in owner decision 17, C4 item 1, and section 7.
- A project that no test project references: PROVEN, coverlet writes no `SF` record for its files, EVIDENCE §40. Applied in D19 and section 7.
- Build-time MSBuild targets of `coverlet.collector` 10.1.1: PROVEN, three targets, no `Exec` task, and one mapping file in the build output folder, EVIDENCE §41. Applied in D18 and section 7.

### Fable review 4: how each finding was applied

- Finding 1 (`pid.txt` rules): C4 item 3 (`create_dir_all` on `target/` as `tools/mutator/src/workers.rs:151-152` does, the `.crapper-csharp-restore.tmp-<pid>` folder with `pid.txt`, and one rename into place), C4 item 8 (a `pid.txt` that is missing, empty, or not a whole number above 0 counts as dead, and the delete order), C4 items 9 and 13, M6 items 2, 4, and 7 (the `.mutator-csharp-restore.tmp-<pid>` folder), section 7 (rejected options), section 8. New tests `cr_43_csharp_empty_pid_file_counts_as_dead` and `mu_45_csharp_empty_pid_file_counts_as_dead`.
- Finding 2 (one test for the real check): C4 items 9 and 13 (the brief), M6 items 4 and 7, section 7 (the risk "The mutation gate on the live check"), section 8. New tests `live_check_calls_an_ended_child_dead` (with the POSIX zombie quote) and `live_check_counts_eperm_as_alive` in both crates. mutator does flip a Rust `0` to `1` (`sites.rs:554-571`), so section 7 says why the gate stays safe and names the one gap that stays.
- Finding 3 (C4 unit 1 test needs unit 2): C4 item 13 moves `two_test_projects_share_one_snapshot` to unit 2.
- Finding 4 (check of the folder of the other tool): first closed by the earlier owner decision 19 (one shared folder). Mads Madsen revised that decision, so the last two lines of this section give the fix that applies now.
- Finding 5 (PID reuse has no way out): C4 item 3 (the warning names the folder), C4 item 11 (the README text), M6 item 5, S1 items 2 and 3, section 7, section 8 (README and skill criteria).
- Finding 6 (D19 cite): D19 ends with "The score is the same as for a TypeScript file with zero hits." EVIDENCE §40 stays only for the C# fact.
- Finding 7 (`EPERM` with no quote): C4 item 8 quotes the `EPERM` and `ESRCH` entries of the POSIX `kill` page, and section 7 quotes "If kill() fails, no signal shall be sent."
- Finding 8 (no owner decision for the PID file): owner decision 18, and section 7 (rejected options) cites it.
- Finding 9 (small text points): D1 item 3 states both limits of the case and of the gate (`tools/dryer/src/scan.rs:28-30`, `tools/dryer/src/args.rs:42-43`). C4 item 13 unit 3 lists `src/runners/mod.rs`, because `mod.rs` declares the runner files as private modules (`:12-13`) and `cli.rs` imports only from `crate::runners` (`:25`). Section 6 says so too. C1 item 8 and D2 item 8 add a fetch by full commit ID as the fallback after a force-push.
- Owner decision 19 revised: Mads Madsen replaced the one shared folder with one folder for each tool, because each tool is isolated (owner decision 20). crapper uses `<root>/target/.crapper-csharp-restore/`, and mutator uses `<root>/target/.mutator-csharp-restore/`. CR-43 and MU-45 each define their own format, and neither refers to the other. Applied in owner decisions 19 and 20, section 4.1 row Missing tool, section 4.2 row Coverage run and install, D6, C4 items 3, 8, 9, 11, and 13, M6 items 2, 4, 5, and 7, S1 items 2 and 3, section 7 (risks and rejected options), section 8, and section 9.
- Fable review 4 finding 4 (revised): each tool makes its own folder with its `pid.txt` first, then reads `pid.txt` of the folder of the other tool, and backs off while that process is live (C4 item 3, M6 item 2). Two runs that start at the same time cannot both pass the check. At worst both back off and warn, and section 7 accepts this case. Recovery never touches the folder of the other tool, and only the next run of the same tool recovers a left folder (C4 item 8, M6 item 2, section 7). New tests `cr_43_csharp_install_backs_off_from_a_live_mutator_run`, `cr_43_csharp_install_ignores_a_dead_mutator_folder`, `cr_43_csharp_recovery_never_touches_the_mutator_folder`, `mu_45_csharp_install_backs_off_from_a_live_crapper_run`, `mu_45_csharp_install_ignores_a_dead_crapper_folder`, and `mu_45_csharp_recovery_never_touches_the_crapper_folder`. `install_skips_while_another_run_holds_the_snapshot` stays in each crate for the own folder. Section 8 greps for the own folder name and the other folder name in the code of each tool, for the new tests, and for the folder and the recovery sentence in each README and skill. A negative grep proves that `.csharp-restore` without a tool prefix is absent from the code, the READMEs, the two PRDs, and the skills.

### Fable review 5: how each finding was applied

- Finding 1 (the per-crate dryer gate has no mechanism): answered. Mads Madsen chose option 1 of Q11, the split into four plans. This plan changes mutator code only, so its item gates and its whole-plan gate see mutator code only (rule 10, the answer below owner decision 20, EVIDENCE §46).
- Finding 2 (no test pins the race order): C4 item 3 (the last sentences of "Why this order is safe") and C4 item 9 (the injected check of `cr_43_csharp_install_backs_off_from_a_live_mutator_run` asserts that the own `pid.txt` exists with the own process ID when it is called with the mutator process ID). M6 item 4 gives the twin `mu_45_csharp_install_backs_off_from_a_live_crapper_run` the same case with the tools swapped.
- Finding 3 (a left `.old-<own pid>` blocks the delete): C4 item 3 deletes a left `.tmp-<pid>` and `.old-<pid>` of the own process ID before the `create_dir` (EVIDENCE §43), M6 item 2, the fourth case of `next_run_restores_a_left_snapshot` in C4 item 9 and its M6 twin, section 7 (rejected options).
- Finding 4 (the SIGHUP argument assumes the default action): fix B. C4 items 8 and 13 and M6 item 2 write the null signal as `libc::c_int::default()`. Section 7 replaces the SIGHUP argument (EVIDENCE §45) and keeps the PID 1 rule and the wait of the ended-child test (EVIDENCE §44). Section 7 (rejected options) names fix A. Section 8 gains two `libc::c_int::default()` criteria.
- Finding 5 (two runs of one tool recover the same dead folder): C4 item 7 (the guard restores from memory and ignores a missing folder), C4 item 8 (recovery ignores `NotFound`), M6 item 2, section 7 (the accepted case).
- Finding 7 (criteria gaps): section 8 gains `live_check_finds_this_process` for both crates. `live_check_counts_eperm_as_alive` and `live_check_calls_an_ended_child_dead` already have a criterion in both crates. Section 7 accepts that a root run skips the `EPERM` case with no visible sign.
- Finding 8 (small text points): owner decision 8 says "the next run of the same tool". C4 item 3 and M6 item 2 say which process ID each warning prints and what a run does when the folder is gone or its `pid.txt` cannot be read by then. C4 item 8 and M6 item 2 apply the `pid.txt` number rule to the `<n>` of the `.tmp-<n>` and `.old-<n>` names. The README and skill text of C4 item 11 and M6 item 5, and section 7 (PID reuse), tell the user to run `ps -p <pid>` first and to restore only when it prints no process.

### Proof round 6

- A `rename` of a folder onto a folder that is not empty: PROVEN on macOS, it fails with ENOTEMPTY, EVIDENCE §43. Linux was not run, and the plan keeps the POSIX quote for Linux. Applied in C4 item 3 and M6 item 2.
- `kill(pid, 0)` for the own PID, PID 1, and an ended child: PROVEN, EVIDENCE §44. The own PID gives 0, PID 1 gives `EPERM` for user 501 inside the nono sandbox, and an ended child gives 0 before `wait` and `ESRCH` after it. Applied in C4 item 9 and section 7. The root skip of the PID 1 test stays.
- SIGHUP to the own process: PROVEN, EVIDENCE §45. With the default action the `kill(pid, 1)` mutant is killed, and with an ignored SIGHUP it survives. Applied as fix B of Fable review 5 finding 4.
- Cross-crate dryer pairs and the whole-plan lagom gate: PROVEN, EVIDENCE §46. Applied through the answer to Q11: each plan changes one crate (rule 10).

### Fable review of the split: how each finding was applied

- Stale phrase of owner decision 18: owner decision 18 now names `libc::kill(pid, libc::c_int::default())`, the null signal written without a literal (EVIDENCE §45).
- S1 (the Q2 stop rule orders a forbidden change): M1 item 8 stops, writes the failure in `tools/mutator/LOG.md`, commits nothing, and sends it to Mads Madsen. A new crapper plan changes the name first. Owner decision 7 says the same and cites EVIDENCE §47 for the mutator side of the three names.
- S2 (crapper behavior lives only in the crapper plan): section 5, the paragraph "Crapper source". It names the merged files `tools/crapper/src/languages/csharp.rs`, `tools/crapper/src/discover.rs`, `tools/crapper/src/runners/csharp_cov.rs`, and the CR-40 to CR-43 text. Section 8 gains the precondition `test -f plans/completed/csharp-crapper.md`. M6 item 4 writes out the order assert of `mu_45_csharp_install_backs_off_from_a_live_crapper_run`.
- S3 (preconditions miss C3 and C4): section 8 gains the CR-43 and `csharp_cov.rs` preconditions.
- S4 (preconditions run only at the end): section "Order across plans" lists the seven precondition commands for a run by hand before `/implement`.
- S5 (one checkout holds one run): section "Order across plans" item 3.
- S6 (untracked plan files stop preflight): section 1, the "Before /implement" note.
- S7 (M2b against AGENTS.md): Mads Madsen chose to allow `tools/crapper/LOG.md`. Owner decision 21, section "Paths this plan changes", rule 10, M2b files and item 3, section 7, and the last two criteria of section 8. Owner decision 21 keeps the `crapper:` subject of M2b and says why.
- S8 (`HEADER_NOTE` goes stale): M2b item 2 regenerates both copies with the new line of crapper Step M2b-c, and section 8 checks the line in the corpus.
- S9 (network claim): section 1, section 5 preamble, and M1 item 1 (EVIDENCE §48).
- Evidence criterion: section 8 (`seq 1 49`), section 2 (one bullet for each of §47 and §48).

### Proof round 7

- mutator name handling of `.ctor`, nested names, and `operator +`: PROVEN, EVIDENCE §47. `own_name` drops the leading dot, and the form id, the mutation id, and the EDN history keep each name byte for byte. Applied in owner decision 7 (corrected by EVIDENCE §47), section 2 (`bind.rs`), M1 items 6 and 8. The `own_name` test of M1 item 6 asserts the values of §47.
- A new grammar crate in `Cargo.lock` with and without a warm cargo cache: PROVEN, EVIDENCE §48. Applied in section 1, section 5 preamble, and M1 item 1.

### Fable review of the split 2: how each finding was applied

- N1 (the cache claim is proven only with `--offline`): section 1, section 5 preamble, and M1 item 1. With no network, the cargo command that changes `Cargo.lock` runs with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag (EVIDENCE §50).
- N3 (the C1 stop rule renames in silence): owner decision 7 says that C1 stops, writes the failure in `tools/crapper/LOG.md`, commits nothing, and sends it to Mads Madsen, who decides the name. The crapper plan says the same in its owner decision 7 and its C1 item 10.
- N4 (an asserted value is not in §47): M1 item 6. The `own_name` test asserts only inputs that EVIDENCE §47 logs: `.ctor`, `Board..ctor.Check`, `operator +`, `Board.operator +`, and `Board.get_X#2`.
- N5 ("with the same name" is wrong for three M6 tests): M6 item 4 names the crapper twin `cr_42_csharp_missing_report_warns_and_scores_zero` of `mu_45_csharp_missing_report_gives_no_coverage` and the twin `cr_43_csharp_runs_add_restore_put_back_then_test_without_restore` of `mu_45_csharp_installs_restores_puts_back_then_tests_without_restore`. It says that `mu_45_csharp_reads_lcov` has no crapper twin, and gives its case.
- N6 (§49 and §50 in the bookkeeping): section 2 (the §49 and §50 bullets) and section 9 (§50).
- N10 (M1 unit 4 cannot fail first): M1 item 4 and item 10 units 1 and 4. Unit 1 adds `Language::CSharp => false` to the exhaustive `match` of `is_private` (`src/bind.rs:147-154`). Unit 4 writes its tests, which fail on that arm, and then replaces it with the header rule.
- Evidence criterion: section 8 and section "Order across plans" (`seq 1 50`), section 2 (the §49 and §50 bullets).

### Proof round 8

- cargo without `--offline` when the network is blocked: PROVEN, EVIDENCE §50. Without the flag cargo asks the registry index also with a warm cache and fails. With `--offline` it uses the cache. A build with an up-to-date `Cargo.lock` needs no network and no flag. Applied in section 1, section 5 preamble, and M1 item 1.
