# Plan: C# support in dryer

## 1. Summary

The goal is to make dryer read C# (`.cs`) files, and to keep the operator `??=` for TypeScript and C#. This plan is one of four plans that replace the joint plan `plans/csharp-support.md`. Each of the four plans is one `/implement` run and changes the files of one crate. The reference for each C# behavior is the TypeScript behavior of the port: the TypeScript behavior of the original at the pin in `tools/dryer/parity/upstream.toml`, plus each TypeScript fix of the port. Each C# rule maps a TypeScript rule to C# grammar nodes. A C# rule differs from TypeScript only for one of the reasons in section 4, and section 4.5 lists each such rule.

dryer already uses tree-sitter 0.27.2 (`tools/dryer/Cargo.toml:11-17`) and keeps its python git pin. Step D1 adds `??=` to the dryer operators as an upstream fix from PR 9 (DR-19). Step D2 adds the grammar `tree-sitter-c-sharp` 0.24.0 and the C# forms (DR-20). Each requirement gets its own commit with its PRD text, its unapproved fixes.toml entry, its failing test, and its code. Each fact about C# or the grammar comes from a recorded run. Step P1 of the crapper plan copied these runs into `docs/evidence/csharp/`, and this plan cites them as "EVIDENCE §N" (section N of `docs/evidence/csharp/EVIDENCE.md`). No step needs a .NET SDK. D2 item 1 needs network access to add `tree-sitter-c-sharp` 0.24.0 to `Cargo.lock`, unless the cargo cache of the host already holds that crate, for example after C1 of the crapper plan ran on the same host (EVIDENCE §48). With no network, D2 item 1 runs the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Without the flag, cargo asks the registry index also when the cache holds the crate, and fails (EVIDENCE §50). Builds and tests need no flag (EVIDENCE §50). D2 item 8 needs network access for a clone of the original and a fetch of the pull request head.

The original has no C# at the pinned commit. An open pull request adds it: dryer [PR 9](https://github.com/unclebob/dryer/pull/9) (head `c3aa50b7ed9d2bb4015c3b26287ff5c8b65078d8`). This pull request is now a source only for C# grammar node names. Where its behavior differs from the TypeScript behavior of the port, the port follows TypeScript.

Non-goal 1 of the dryer PRD says that the port does not add languages (`docs/prd/dryer.md:31`). Mads Madsen approved the change of this non-goal (Q0). Step P0 makes it before D1.

Each step keeps its name from the joint plan. A reference to a step of another plan points to that plan: P1, T0, C1 to C4, and M2b-c are in `plans/csharp-crapper.md`. M1 to M6 are in `plans/csharp-mutator.md`. P0, D1, and D2 are in `plans/csharp-dryer.md`. S1 is in `plans/csharp-skills.md`. Each of the three tool plans has its own Step P0 for its own PRD. After a plan is archived, its file is in `plans/completed/`.

Before `/implement`: the orchestrator commits the four plan files to `master` in one `docs:` commit before the crapper run starts. This is not a step of a plan. Step 0 item 2 of `/implement` stops and asks on any change outside `.review/` (`~/.omp/agent/commands/implement.md`, step 0 item 2), so an untracked plan file would stop each of the four runs. After that commit, the `':!plans/csharp-*.md'` exclusion of the isolation criterion matters only for later plan edits.

## Order across plans

The four plans are `plans/csharp-crapper.md`, `plans/csharp-mutator.md`, `plans/csharp-dryer.md` (this plan), and `plans/csharp-skills.md`. They run in this order:

1. The crapper plan runs first. Its Step P1 puts the evidence into the repository, and the other three plans cite it.
2. The mutator plan starts after the crapper plan is merged. M1 copies the crapper names of C1 and C2, and M2b adds C# cases to the crapper naming corpus.
3. This plan starts after the crapper plan is merged, because its steps cite the evidence that P1 adds. It does not depend on the mutator plan, so it can run before or after the mutator plan, and during it only from a second clone. `/implement` runs each call "from the main checkout, with the plan branch checked out" (`~/.omp/agent/commands/implement.md:16`), so one checkout holds one run. When two runs overlap, the second run to land stops with `parent_not_ancestor`. Its owner then merges `master` into its plan branch, with no rebase, and runs `/implement` again (`implement.md:256`, step 16 item 2). The isolation criterion against `master...` still holds after that merge.
4. The skills plan runs last, after the crapper, mutator, and dryer plans are merged, because its text names the behavior of all three tools.

Before `/implement` of this plan, the owner runs the two precondition commands of section 8 by hand, from the root of the checkout on `master`. `/implement` runs the criteria in step 7 and step 15, not in step 0, so a run that starts too early fails only after its work is done (Fable review of the split S4). Each command must exit 0:

- `test -f docs/evidence/csharp/EVIDENCE.md`
- `bash -c 'for n in $(seq 1 50); do grep -q "^## $n\. " docs/evidence/csharp/EVIDENCE.md || exit 1; done'`

Why this plan waits for the crapper plan and carries no own copy of P1. This plan cites EVIDENCE §1, §2, §4, §8, §9, §10, §20, §27, §34, §36, §42, §46, and §48 to §50, and the file `docs/evidence/csharp/g/node-types.json`. Owner decision 12 needs each cite to point to a file in the repository. dryer code does not read the evidence, so the code itself could land first. But a second copy of P1 in this plan would add the same folder in two plans and give two merges of one folder. A wait for one merge is simpler. So the first two criteria of section 8 check that the evidence exists, and this plan runs after the crapper plan.

## Paths this plan changes

This plan changes only `tools/dryer/` and `docs/prd/dryer.md`. The orchestrator commits the plan files under `plans/` and the review files under `plans/.review/`. The last criterion of section 8 checks that no other path changed against the merge base with `master`.

## Owner decisions that this plan applies

The numbers come from the joint plan `plans/csharp-support.md`. This plan keeps them, so that cross-references stay valid. It lists only the decisions that apply to dryer.

1. New rule (binding). C# is close to the way the originals treat TypeScript. Where the port has a TypeScript fix or enhancement (a fixes.toml entry, or a requirement in the PRD that touches TypeScript or JavaScript), C# uses the fixed or enhanced behavior. Section 3 lists the TypeScript behavior of the port. Section 4 is the matrix and the one list of deviations. A deviation is allowed only when TypeScript has no matching syntax, when C# syntax has no TypeScript match, or when a literal mapping gives a mutant that does not compile in C#.
2. One tree-sitter version (0.27.2) in all three crates, and `tree-sitter-c-sharp` 0.24.0 in all three crates with no fallback. The grammar 0.24.0 is on crates.io under the MIT license (EVIDENCE §8). T0 is an owner choice, not a technical need: the grammar also builds and parses with identical output on tree-sitter 0.25.10 (EVIDENCE §9). Step T0 comes before any C# step, with a byte-for-byte proof. Dryer keeps its python git pin.
3. `??=` joins the dryer operators for TypeScript and C# as an upstream fix from PR 9, in its own step (D1) and commit (DR-19).
4. Language facts. C# `??`, `??=`, `?:`, `?.`, and `?[` behave as in TypeScript, with null only and no undefined. C# has no `&&=`, `||=`, `**`, `**=`, `===`, or `!==`. A C# `?` also marks a nullable type (`int?`).
5. Q0: yes. The non-goal "no new languages" changes in all three PRDs, and so does the "mutation rules" part of mutator non-goal 1 (`docs/prd/mutator.md:35`). Step P0.
6. Q1: `&&=`, `||=`, and `**=` are not in this plan (see "Non-goals of this plan").
12. No inference. Each fact about C#, MSBuild, NuGet, coverlet, or the grammar cites an EVIDENCE section, a grammar file, or a line of this repository. A fact without a source is an open question in section 9, with the command that settles it.
13. Q4: the plan keeps D9 (the declared namespace) and D14 (`obj` is skipped only for C# files) as listed deviations. D14 is in section 4.5 of this plan. D9 is in section 4.5 of the crapper and mutator plans.
14. Q10: mutator gives normal sites in every preprocessor branch. A site in a branch that the build does not compile has no `DA` line (EVIDENCE §27), so mutator reports it as uncovered, as it reports every other line without a `DA` line. There is no C# skip rule for preprocessor branches. The code of that branch runs in another build configuration, and D15 covers only code that no build ever runs. (D15 is in section 4.5 of the mutator plan.)
19. Each tool has its own snapshot folder for the C# project files. crapper uses `<root>/target/.crapper-csharp-restore/`, and mutator uses `<root>/target/.mutator-csharp-restore/`. Each tool creates, recovers, restores from, and deletes only its own folder. Each crate defines its own format in its own PRD requirement, CR-43 for crapper and MU-45 for mutator, and neither PRD refers to the format of the other tool. The format of each folder is `pid.txt`, `before/`, `after/`, and the `absent.txt` list in each copy. No crate depends on another crate (rule 1 of "Rules of the repository"), so each crate has its own code for its format. There is one read across the tools. Before a C# install, a tool reads `pid.txt` of the folder of the other tool, so that it does not edit project files while a live run of the other tool is inside its install window (C4 item 3, M6 item 2). It reads nothing else from that folder, and it never writes, restores, or deletes it. A folder that a killed run left is recovered only by the next run of the same tool. The README and the skill of each tool say so (C4 item 11, M6 item 5, S1 items 2 and 3). Mads Madsen made this decision. It replaces the earlier decision 19 (one shared folder `<root>/target/.csharp-restore/` for both tools), because of owner decision 20.
20. Each tool is isolated. The dryer gate runs once for each crate, on the changed files of that crate, and a pair across crates is not a finding (rule 10). Code that crapper and mutator both need, for example the C# naming and the snapshot code, has one copy in each crate, as AGENTS.md requires. Each tool keeps its own snapshot folder and its own format (owner decision 19).

Answer to Q11 (Fable review 5 finding 1). It applies to decision 20 and to rule 10. Mads Madsen chose option 1: the joint plan is split into four plans, one for each `/implement` run, and each plan changes the files of one crate. The whole-plan lagom gate of `/implement` (`~/.omp/agent/commands/implement.md:241`) runs one dryer call over the changed files of the plan (`~/.omp/agent/commands/review-tools/review.ts:3112`) and counts a pair when a side holds a changed line (`review.ts:2014-2036`). This plan changes dryer files only. So its item gates and its whole-plan gate see dryer files only, and a pair across two crates cannot reach them (EVIDENCE §46).

What the new rule removes from the earlier revision:

- The skip of generated files `*.g.cs`, `*.g.i.cs`, `*.Designer.cs` (old Q2). TypeScript leaves out only `.d.ts`, which holds no code.
- DR-21 is folded into DR-20, because the TypeScript forms already hold constructors, accessors, and bound functions.

## Non-goals of this plan

- `&&=`, `||=`, and `**=` do not join the dryer OPERATORS. No upstream issue or pull request names them, and each one changes the TypeScript output of the port against the pin. C# has none of them. A later requirement can add them after an upstream dryer issue names them. The D1 fixture stays valid either way.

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
10. The dryer gate fails on a pair at a score of 0.8 or more that holds a changed line (`skills/lagom-mode/SKILL.md:41`, `:214`). Each tool is isolated (owner decision 20). Mads Madsen answered Q11 with option 1, the split into four plans (see the answer below owner decision 20). This plan changes dryer files only, so its item gates and the whole-plan gate of `/implement` see dryer files only (EVIDENCE §46). The C# form code of D2 copies the structure of the TypeScript form code of the crate (`typescript_form` in `src/extract.rs`). If dryer pairs the two at 0.8 or more, the step moves the shared code into a helper in the same crate before its commit, and records the pair and the helper in the crate `LOG.md`. No crate imports another crate (rule 1).

The new requirement IDs are:

- dryer: DR-19 and DR-20 with AC-19 and AC-20. The highest IDs today are DR-18 and AC-18.

This revision adds no requirement ID. The new rules of Fable review 1 fit in CR-40, CR-42, CR-43, DR-20, MU-41, MU-42, MU-44, and MU-45. The AC numbers do not change.

## 2. Evidence

Proof runs (step P1 copies them into the repository):

- Host and versions: macOS arm64, .NET SDK 9.0.321, VSTest 17.14.2, target net9.0, xunit 2.9.2. `coverlet.collector` 6.0.2 in §1 and §30, and 10.1.1 in §4, §6, §12 to §14, §38, and §41 (EVIDENCE header, §1, §4, §30, §38, §41, Round 2 header).
- §1: a `const` field or local, an enum member value, an attribute argument, and a parameter default get no LCOV `DA` line. A normal statement, a `static readonly` initializer (`DA:23,1`), and an instance field initializer (`DA:24,1`) get one. coverlet names the constructors `.ctor` and `.cctor`. In 0.24.0 a parameter default is an expression that is a direct child of `parameter`.
- §2: a `.cs` copy under `target/mutation-workers` breaks the build of an SDK project at the root (CS0101, CS0111), and a built worker adds CS0579 from its `obj/`. Under `target/.csharp/mutation-workers` the root build passes.
- §4: `dotnet add package coverlet.collector` edits the test project file. With central package management it also edits the central `Directory.Packages.props` one folder above the solution and strips its final newline. It never writes `Directory.Build.props`. It takes the latest version, 10.1.1.
- §8: `tree-sitter-c-sharp` 0.24.0 is on crates.io, MIT, not yanked. Its only normal dependency is `tree-sitter-language ^0.1`. `tree-sitter ^0.27` is a dev dependency.
- §9: the grammar builds and parses each listed construct with no error node on tree-sitter 0.27.2 and on 0.25.10, with identical output. `??=` is an `assignment_expression`, `??` is a `binary_expression`, and `s?.Length` is a `conditional_access_expression` with the children `identifier`, `?`, and `member_binding_expression`. Top-level statements are `global_statement` nodes under `compilation_unit`.
- §10: 68 of the 69 C# node names of the earlier plan exist in `node-types.json` of 0.24.0. `equals_value_clause` does not. `const` is an unnamed token inside a `modifier` node. `??`, `??=`, and `?` are tokens. `?.` and `?[` are not tokens.
- §20: `cargo test zzz_no_such_test` exits 0 with "0 passed" lines.
- §27: in a method, `#if` and `#else` branches parse as real `if_statement` nodes under `preproc_if` and `preproc_else`, with no error. The branch that the build does not compile gets no `DA` line.
- §34: an `#elif` branch is a `preproc_elif` node in the `alternative` field of `preproc_if`. It holds a real `if_statement`, and its own `alternative` holds the `preproc_else`. No error. `g/node-types.json:4820` holds the `preproc_elif` entry.
- §36: `grammar.js` of tag v0.24.0 has 2571 lines and sha256 `a56a42a496a5e07dcd60374872795dff8e0da922bb4196214c1b0a26321c63dc`. 16 of the 19 line cites of the earlier revision were right. Three were one line off, and section 2 now gives the right lines.
- §42: GitHub serves `git fetch --depth 1 origin <full ID>` for the crapper PR 18 head `e2522706b25ef2c9c19fdc6340581b72e07ad363` and the dryer PR 9 head `c3aa50b7ed9d2bb4015c3b26287ff5c8b65078d8`, exit 0 for both. The run does not show the force-push case.
- §46: `dryer --threshold 0.8` on copies of crapper `src/languages/typescript.rs` and mutator `src/functions/typescript.rs` reports five pairs with scores from 0.82 to 0.91. `review.ts` runs one dryer call over all changed files of the scope (`:3112`), counts a pair when a side holds a changed line (`:2014-2036`), and allows a `lagom_exception` only for crapper and mutator (`LAGOM_EXCEPTION_TOOLS`, `:60`). `implement.md:241` runs the whole-plan lagom gate. Raw output `r6/dry/out.txt`.
- §48: with a cargo cache that holds `tree-sitter-c-sharp` 0.24.0, `cargo generate-lockfile --offline` adds it with exit 0. With an empty cargo home and `--offline`, cargo fails with exit 101 ("no matching package named `tree-sitter-c-sharp` found"). The cargo cache of the proof host holds the crate. Raw logs `r7/net/a.log` and `r7/net/b.log`.
- §49: after the T0 spec change, `cargo update --offline -p tree-sitter --precise 0.27.2` moves the lock from 0.25.10 to 0.27.2 with exit 0 when the cargo cache holds the crates. With an empty cargo home it fails with exit 101. With the old spec `tree-sitter = "0.25"` the update fails ("failed to select a version for the requirement"). Raw logs `r7/t0/t0.log`, `r7/t0/t0b.log`, and `r7/t0c/t0c.log`.
- §50: the network is blocked by a proxy that refuses each connection, and the cargo cache holds `tree-sitter-c-sharp` 0.24.0. `cargo generate-lockfile` without `--offline` asks the registry index and fails with exit 101. `cargo generate-lockfile --offline` exits 0. `cargo build` with an up-to-date `Cargo.lock` and cached crates exits 0 with no flag. Raw logs `r7/net/n1-noflag.log`, `r7/net/n1-offline.log`, and `r7/net/n1-build.log`.

Grammar and tree-sitter versions:

- The dryer python pin. `tools/dryer/Cargo.toml:15` pins `tree-sitter-python` to git rev `26855eabccb19c6abf499fbc5b8dc7cc9ab8bc64`. `tools/dryer/LOG.md:28-32` gives the reason: crates.io 0.25.0 wraps each statement in `expression_statement`, and the grammar bundle of the original does not. Dryer counts nodes, so the wrapper changed its scores. crapper (`src/languages/ts.rs:252-270`) and mutator (`src/sites.rs:226-237`) depend on the wrapper. So dryer keeps the git pin, and crapper and mutator keep crates.io 0.25.0.

C# grammar 0.24.0: [grammar.js](https://raw.githubusercontent.com/tree-sitter/tree-sitter-c-sharp/v0.24.0/grammar.js), saved as `/tmp/csharp-proofs/g/grammar.js` (2571 lines, sha256 `a56a42a496a5e07dcd60374872795dff8e0da922bb4196214c1b0a26321c63dc`, EVIDENCE §36), which P1 copies to `docs/evidence/csharp/g/grammar.js.txt`, and `node-types.json` (EVIDENCE §10). EVIDENCE §36 checked each `grammar.js` line cite below against the file.

- Entry nodes: `method_declaration`, `constructor_declaration`, `destructor_declaration`, `operator_declaration`, `conversion_operator_declaration`, `accessor_declaration`, `property_declaration`, `indexer_declaration`, `local_function_statement`, `lambda_expression`, `anonymous_method_expression`, `variable_declarator`, `field_declaration`, `global_statement`, `arrow_expression_clause` (EVIDENCE §10).
- `preproc_elif` (`g/node-types.json:4820`) sits in the `alternative` field of `preproc_if` and has its own `alternative` field (EVIDENCE §34).

Other grammars:

- `type_parameter_list` is also a Go node (`tree-sitter-go-0.25.0/src/node-types.json:2357` in the cargo registry). The planner checked on 2026-12-08 that none of `real_literal`, `verbatim_string_literal`, `invocation_expression`, `implicit_object_creation_expression`, `member_access_expression`, `member_binding_expression`, `qualified_name`, `generic_name`, `type_argument_list`, and `interpolated_string_expression` is a node type in the `node-types.json` of go 0.25.0, java 0.23.5, javascript 0.25.0, python 0.25.0, the python git pin `26855ea`, rust 0.24.2, and typescript 0.23.2 (`typescript` and `tsx`). P1 records this check as `docs/evidence/csharp/g/other-grammars.txt`.
- `tools/dryer/src/astnorm.rs:92` and `:262-266`: TYPE_ARGS (`type_arguments`, `type_parameters`) is read only by `split_type_args`, which `assemble_call` uses on the named children of a call node.

Skip directories (finding M1):

- `tools/dryer/src/discover.rs:32`, `:104`, and `tools/dryer/src/select.rs:148-159` (`tracked_source`) apply SKIP_DIRS. `tools/dryer/src/args.rs:52` prints it in help.

dryer (findings M7, m5, m8):

- `tools/dryer/src/astnorm.rs:33-65`: `template_string` is in LITERALS. `:81-87`: ATTRIBUTES holds `attribute`, which is also the C# node of `[Obsolete]`.
- `tools/dryer/parity/coverage.toml:79-91`: each help case has one `fix` string. `tools/dryer/tests/parity_expected.rs:125-129` reads `fix` as a string only. `:899-920` checks only that the named entry exists. `tools/dryer/parity/run_parity.py:281-288` groups the fixes.toml entries by `fixture` (the case name), so one case can have many entries.
- `tools/dryer/parity/fixes.toml:3-13`: each entry needs `id`, `requirement`, `fixture`, `upstream`, `original_behavior`, `changed_behavior`, and `test` (`tests/parity_expected.rs:855-867`).
- `tools/dryer/parity/run_parity.py:224-233` and `tools/dryer/tests/parity_expected.rs:260-296`: both copy a fixture with no rename. `tools/dryer/LOG.md:175`: the gate binaries failed on fixture files once (crapper 20.0, mutator 15 uncovered sites).
- `tools/dryer/tests/parity_expected.rs:674` (`ac1_dr2_dr3_dr4_every_case_matches_recorded_original`) compares the port output of each case with the recorded output.

CI and samples:

- `ci/linux-vm/guest-setup.sh` installs no Go, Java, or Node. Those tests use stubs or injected `exec` closures. No automated test of this plan needs a .NET SDK, and no step runs `dotnet`.

## 3. TypeScript in the port

This section lists the TypeScript behavior that C# copies. Each line names the code or the requirement.

### 3.3 dryer

- Files: DR-5, DR-6 (22 skip dirs, 23 test suffixes, 5 test dir names). DR-14 reads JavaScript as TypeScript and keeps `.d.ts` out.
- Forms (`src/extract.rs:15-19`, `:200-220`, DR-17): each function declaration, generator declaration, and `method_definition` with a block body (so constructors and accessors too), and each arrow function, function expression, or generator expression whose parent is a `variable_declarator` or a class field. The form of a bound function is that declarator. Forms sit at any depth. A callback stays inside.
- DR-18 keeps a form from pairing with a form that holds it.
- Normalization (`src/astnorm.rs:33-92`): `template_string` is a literal (`:62`). OPERATORS at 67-71 has no `??=`. A dropped token is an unnamed token that is not in OPERATORS.

TypeScript fixes of dryer and how C# takes them: DR-14 has no C# form (the port reads one extension, `.cs`). DR-17 gives the C# nested and bound forms (DR-20). DR-18 holds for every language. DR-19 is new and holds for TypeScript and C#.

## 4. Feature matrix and deviations

### 4.3 dryer

| Feature | TypeScript in the port (fix IDs) | C# |
| --- | --- | --- |
| Files | 8 extensions, `.test.*`, `.spec.*` (DR-14) | `.cs`, the obj rule of D14, the C# test names of D10 (DR-20, D2) |
| Forms | functions and methods with a block, constructors and accessors included | methods, constructors, accessors, and the D2 kinds (finalizers, operators, conversions), each with a block or `=>` body. An expression-bodied property or indexer is a form, as a TypeScript getter is (D12) (DR-20, D2) |
| Bound and nested forms (DR-17) | function values that a declarator or a class field binds, at any depth | lambdas and anonymous methods that a local or field `variable_declarator` binds, and local functions, at any depth. The form is the declarator (DR-20, D2) |
| Preprocessor branches | no syntax | forms in every `#if`, `#elif`, and `#else` branch (D17) (DR-20, D2) |
| Contained forms (DR-18) | never pair | never pair (no change) |
| Normalization | TS node names, `template_string` is a literal | PR 9 node names except `type_parameter_list`, and `interpolated_string_expression` is a literal, as `template_string` is (DR-20, D2) |
| `??=` | dropped today | kept for TS and C# (DR-19, D1) |
| Help | yes | yes (DR-20, D2) |
| Parity fixtures | plain source files | `.cs.txt` files that both copy functions rename to `.cs` (DR-20, D2) |

### 4.5 The full list of deviations

Each C# rule that is not a plain mapping of a TypeScript rule is here, with its reason. A deviation that a later step finds goes into this list before its code lands.

- D2. Finalizers, operators, and conversion operators are entries and forms, named `.dtor`, `operator +`, `operator checked +`, and `operator int`. C# has syntax that TypeScript lacks (EVIDENCE §10). The closest TypeScript analog is a method.
- D10. A `.cs` file is a test file when its name ends in `Tests.cs` or `Test.cs`, or when a path part ends in `.Tests` or `.Test` (PR 18 naming). TypeScript uses the suffixes `.test.*` and `.spec.*`. The test projects of the evidence, `Lits.Tests` and `Lib.Tests` (EVIDENCE §1, §4), match the PR 18 rule and not the TypeScript rule.
- D12. Expression-bodied members (`=> expr`) of methods, operators, accessors, properties, and indexers are entries and forms. C# has syntax that TypeScript lacks (`arrow_expression_clause`, EVIDENCE §10): a TypeScript method always has a block. The closest TypeScript analog is a method, and a getter for a property or an indexer.
- D14. A `.cs` file below a folder named `obj` is left out, and `obj` does not join the shared SKIP_DIRS. The build writes generated `.cs` files there, for example `App.AssemblyInfo.cs` (EVIDENCE §2). TypeScript build output (`dist`, `build`, `out`) is in the shared list. A literal mapping would put `obj` there too and change the scan of the six other languages against their pins, because a Go or Python folder named `obj` would leave the scan. The owner chose the C#-only rule (Fable review 1 finding M1).
- D17. Preprocessor branches. The decisions in every branch of an `#if`, `#elif`, and `#else` block count, dryer reads the forms of every branch, and mutator gives sites in every branch. TypeScript has no preprocessor. The grammar parses each branch as real code under `preproc_if`, `preproc_elif`, and `preproc_else`, with no error (EVIDENCE §27, §34). An `#elif` branch is a `preproc_elif` node in the `alternative` field of `preproc_if`, and its own `alternative` holds the `preproc_else` (EVIDENCE §34, `g/node-types.json:4820`). The port does not know which symbols the build defines. So `F` with `if` in both branches of `#if DEBUG` has complexity 3, and with one `if` in each of an `#if`, an `#elif`, and an `#else` branch it has complexity 4. The branch that the build does not compile gets no `DA` line (EVIDENCE §27), so mutator reports its sites as uncovered (owner decision 14).

## 5. Steps

Order. The plan starts after the crapper plan is merged (section "Order across plans"). P0 runs first. D1 runs after P0, because both edit `docs/prd/dryer.md`, and `git commit -- <path>` would take the half-done edit of the other step. D2 runs after D1. Inside the crate the steps run in order, one cargo command at a time.

No step needs a .NET SDK. D2 item 1 needs network access, unless the cargo cache of the host already holds `tree-sitter-c-sharp` 0.24.0 (EVIDENCE §48). With no network, D2 item 1 runs the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag (EVIDENCE §50). D2 item 8 needs network access for a clone of the original and a fetch of the pull request head.

The C# fixture sources of all three crates are stored as `.cs.txt`. crapper and mutator rename them in the `setup` of the parity run, as in the runs `fix-lines-option` and `fix-python-nested-functions`. Dryer has no `setup` key, so D2 adds a rename to its two copy functions. So the repository gates never score fixture code.

Negative greps. Some Exit Criteria grep for a word that must be absent. A comment, a doc comment, or a test string with that word fails the criterion too. The words are: `cobertura` in any letter case and `dotnet-coverage` (crapper and mutator `src`), `TestCategory` (mutator `src`), `equals_value_clause` (the three `src` trees), `"type_parameter_list"` and `"&&="` (dryer `src/astnorm.rs`), `Command::new("dotnet` (the three `tests` trees), and the PRD lines that start with `- CR-44:`, `- DR-21:`, or `- MU-46:`. Steps D1, D2, C3, M3, and M6 repeat this rule in the brief of each code-writer.

### Step P0. docs: name C# in the non-goal of the dryer PRD. Runs before D1.

Files: `docs/prd/dryer.md`.

The joint Step P0 changed the non-goals of all three PRDs. This plan changes only the dryer PRD. The crapper plan and the mutator plan each change the non-goal of their own PRD in their own Step P0. The item numbers are the numbers of the joint step.

2. `docs/prd/dryer.md:31` (non-goal 1): the port adds one language, C#, with a link to PR 9 (DR-20).
4. Each text names C# as the only added language.

Commit: `docs: name C# as the one added language in the dryer non-goals (DR-20)`.

### Step D1. dryer DR-19: keep the operator `??=` (PR 9). After P0.

Files: `src/astnorm.rs`, `docs/prd/dryer.md`, `parity/fixes.toml`, `parity/coverage.toml`, `parity/fixtures/nullish-assign/`, `parity/expected/nullish-assign-fix/`, `tests/cli.rs`, `LOG.md`.

1. Failing test first: `dr19_typescript_nullish_assignment_keeps_its_operator` in `astnorm.rs`. It normalizes `function f(a, b) { a ??= b }` and asserts a `??=` leaf.
2. Add `"??="` to OPERATORS. C# gets it through the same table in D2.
3. Fixture `parity/fixtures/nullish-assign/` holds two TypeScript files with one function each. The bodies are the same except `x ??= y` in one and `x &&= y` in the other. The bodies hold no literal `0`, `1`, `true`, or `false`, no operator of the mutator table, and no branch, so the gates find no site and no decision in them. Use calls and identifiers to reach the node count. The case `nullish-assign-fix` runs with `--threshold 1.0 --min-lines 3 --min-nodes 10`. The original drops both tokens and prints the pair with score 1.00. The port prints "No duplicate candidates found.". Each function has at least 3 lines and at least 10 nodes, so the case keeps it. Each function also has exactly 3 lines, or from 10 to 19 nodes, so the gate drops it. The dryer gate runs with the defaults `min_lines` 4 and `min_nodes` 20 (`tools/dryer/src/args.rs:42-43`), and `keep` keeps only a form with at least `min_lines` lines and at least `min_nodes` nodes (`tools/dryer/src/scan.rs:28-30`). So the case finds the pair and the gate never compares it. `tools/dryer/LOG.md:175` records a gate failure on a fixture pair of this kind. Record the port output in `parity/expected/nullish-assign-fix/port/`. Run the three gates on the fixture files and write the result in `LOG.md`.
4. Test `dr19_nullish_assignment_breaks_the_identical_pair` in `tests/cli.rs` runs that case.
5. PRD: DR-19 in section 5.1 Upstream fixes with the link to PR 9, and AC-19. Fix entry `nullish-assignment-operator` with `requirement = "DR-19"`, `fixture = "nullish-assign-fix"`, `upstream` set to the PR 9 link, `original_behavior`, `changed_behavior`, and `test`, and no `approved_by`.
6. Negative greps (section 5): the code-writer writes no `"&&="` and no `"type_parameter_list"` in `src/astnorm.rs`, also not in a comment or a test string. The `x &&= y` of item 3 lives only in the fixture.

Commit: `dryer: keep the ??= operator for TypeScript (DR-19, AC-19)`.

### Step D2. dryer DR-20: C# forms as TypeScript has them (PR 9 node names). After D1, P0, and P1.

Files: `Cargo.toml`, `Cargo.lock`, `src/model.rs`, `src/discover.rs`, `src/select.rs`, `src/treesitter.rs`, `src/extract.rs`, `src/astnorm.rs`, `src/args.rs`, `docs/prd/dryer.md`, `parity/fixes.toml`, `parity/coverage.toml`, `parity/run_parity.py`, `parity/test_run_parity.py`, `parity/fixtures/csharp/`, `parity/fixtures/nested-csharp/`, `parity/expected/`, `tests/`, `README.md`, `LOG.md`.

1. Add `tree-sitter-c-sharp = "0.24.0"`. Add `Language::CSharp` with the name `csharp`, the `.cs` extension, and the test rules of D10 (section 4.5). The obj rule of D14 applies in the walk (`discover.rs:104`) and in `tracked_source` (`select.rs:148-159`). `obj` does not join SKIP_DIRS, so the skip list of the help (`args.rs:52`) does not change. This item needs network access to add the crate to `Cargo.lock`, unless the cargo cache of the host already holds `tree-sitter-c-sharp` 0.24.0, for example after C1 of the crapper plan ran on the same host (EVIDENCE §48). With no network, run the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag (EVIDENCE §50).
2. Forms, the C# form of `typescript_form`: each `method_declaration`, `constructor_declaration`, `destructor_declaration`, `operator_declaration`, `conversion_operator_declaration`, and `accessor_declaration` with a block or an `arrow_expression_clause`. A `property_declaration` or `indexer_declaration` with an `arrow_expression_clause` is a form (D12). A `local_function_statement` with a body is a form. A `lambda_expression` or `anonymous_method_expression` whose parent is a `variable_declarator` gives that declarator as the form. Forms sit at any depth (DR-17), also in each `#if`, `#elif`, and `#else` branch (D17, EVIDENCE §27, §34). A callback stays inside.
3. Normalization adds the PR 9 node names: `real_literal` and `verbatim_string_literal` to LITERALS, `invocation_expression` and `implicit_object_creation_expression` to CALLS, `member_access_expression` and `member_binding_expression` to ATTRIBUTES, `qualified_name` to SCOPED, `generic_name` beside `generic_type` in `is_path`, and `type_argument_list` to TYPE_ARGS. Add `interpolated_string_expression` to LITERALS, as `template_string` is a literal for TypeScript (`astnorm.rs:62`, finding M7). Do not add `type_parameter_list`: it is also a Go node (section 2, "Other grammars"), and the tables are shared by all languages (`astnorm.rs:92`, `:262-266`). Leaving it out keeps the Go output as it is at the pin with no Go parity check. It costs C# nothing, because TYPE_ARGS is read only for the named children of a call node (`split_type_args` in `assemble_call`), and a type parameter list belongs to a declaration. None of the ten added names is a node of another grammar of the three crates (section 2, `docs/evidence/csharp/g/other-grammars.txt`). `??=` is already in OPERATORS from D1.
4. Help names C#. Add the fix entries `help-long-names-csharp` (`fixture = "help-long"`) and `help-short-names-csharp` (`fixture = "help-short"`), as in commit `a64fffc`. The `fix` key of the cases `help-long` and `help-short` in `coverage.toml` stays one string with the JavaScript id, because `tests/parity_expected.rs:125-129` reads only a string. The runner groups all entries of a case by their `fixture` (`run_parity.py:281-288`), so the C# entries join the JavaScript entries of the same case. Record the port output again in `parity/expected/help-long/port/` and `parity/expected/help-short/port/`.
5. Fixture files (finding m8). Store each C# fixture source as `.cs.txt`, so that crapper and mutator, which now read `.cs`, do not score it as a changed file. In `run_parity.py` `make_copy` (`:224-233`) and in `tests/parity_expected.rs` `copy_dir` (`:260-274`), write a file whose name ends in `.cs.txt` without the `.txt`. No other fixture name ends in `.cs.txt`, so the other cases do not change. Test `test_make_copy_drops_txt_from_cs_fixture_files` in `parity/test_run_parity.py`.
6. Fixture `parity/fixtures/csharp/` holds two `.cs.txt` files with two methods that pair at a score of 0.8 or more, case `csharp-forms` with `fix = "csharp-forms"`. Fixture `parity/fixtures/nested-csharp/` beside the other `nested-*` fixtures holds a bound lambda inside a method that pairs with a method of a second file, case `nested-csharp` with `fix = "nested-csharp-function-own-form"`. Record the port output of both cases in `parity/expected/<case>/port/`.
7. Tests: `dr20_csharp_files_and_test_files`, `dr20_csharp_obj_is_skipped`, `dr20_csharp_obj_rule_leaves_other_languages_alone`, `dr20_csharp_methods_are_forms`, `dr20_csharp_expression_bodied_method_is_a_form`, `dr20_csharp_constructor_is_a_form`, `dr20_csharp_accessor_is_a_form`, `dr20_csharp_operator_is_a_form`, `dr20_csharp_local_function_is_a_form`, `dr20_csharp_bound_lambda_is_a_form`, `dr20_csharp_callback_stays_inside`, `dr20_csharp_pair_is_reported`, `dr20_csharp_null_assignment_keeps_its_operator`, `dr20_csharp_interpolated_string_is_a_literal` (two forms that differ only in the text of an interpolated string normalize to the same tree), `dr20_csharp_preprocessor_branches_all_hold_forms` (a method with one local function in each of its `#if`, `#elif`, and `#else` branches gives three local function forms, D17, EVIDENCE §34).
8. In `/tmp`, get the original at the PR 9 head as C1 item 8 does: `git clone https://github.com/unclebob/dryer /tmp/dryer-pr9`, then `git -C /tmp/dryer-pr9 fetch origin pull/9/head:pr9` and `git -C /tmp/dryer-pr9 checkout c3aa50b7ed9d2bb4015c3b26287ff5c8b65078d8`. If the checkout fails, use the fallback of C1 item 8: `git -C /tmp/dryer-pr9 fetch origin c3aa50b7ed9d2bb4015c3b26287ff5c8b65078d8` and the checkout again. This needs network access. Run the original on both fixtures and write each difference in `LOG.md`, with the TypeScript rule that the port follows instead. Leaving out `type_parameter_list` is one such difference.
9. PRD: DR-20 in Upstream fixes with the PR 9 link. The text says that the forms follow the TypeScript forms of the port (DR-11, DR-17) and lists D2, D10, D12, D14, and D17. AC-20. DR-5, DR-6 (the 22 skip names stay, the suffixes become 25, and the obj rule of D14 is added), DR-8, DR-11, and DR-17. Goal 2 (`docs/prd/dryer.md:26`), AC-2 (`:95`), and AC-17 (`:110`) keep "the six languages" (finding M1 of Fable review 2). Goal 2 gets the sentence "The port also reads C# (DR-20)." AC-2 gets the sentence "C# has its own fixtures, `csharp` and `nested-csharp`, with their sources stored as `.cs.txt` (AC-20)." AC-17 gets the sentence "For C#, the case `nested-csharp` shows the rule of DR-17 (AC-20)." So `tests/parity_expected.rs` does not change: `LANGS` (`:39`, read by `ac1_coverage_toml_covers_every_flag_and_readme_row` at `:693-748`) and the table of `ac2_dr5_dr8_fixture_exists_for_each_language` (`:750-785`) stay at six, and that table matches the real extension. Non-goal 1 changed in P0. Fix entries `csharp-forms` with `fixture = "csharp-forms"` and `nested-csharp-function-own-form` with `fixture = "nested-csharp"`, each with `requirement = "DR-20"` and the other keys of `fixes.toml:3-13`, and no `approved_by`. The `fixture` of an entry is its case name, because `dr_pb_3_every_fix_case_has_a_fixes_entry` (`tests/parity_expected.rs:899-920`) looks for the entry whose `fixture` equals the case name. A dryer case name needs no `fix-` prefix.
10. Negative greps (section 5): the code-writer writes no `"type_parameter_list"`, no `"&&="`, and no `equals_value_clause` in `src`, also not in a comment or a test string. The reason for leaving out `type_parameter_list` goes in `LOG.md` and in the PRD, not in `src/astnorm.rs`.

Commit: `dryer: read C# forms with the TypeScript rules (DR-20, AC-20)`.

### Removed and renumbered

| Earlier ID and step | Now |
| --- | --- |
| DR-20, D2 | DR-20, D2. Gains old DR-21. Loses the generated-file skip |
| DR-21, D3 | folded into DR-20 |
| AC IDs | crapper AC-52 to AC-55, mutator AC-39 to AC-43, dryer AC-19 and AC-20, skills AC-18 |

## 6. Callers and test files

rust-analyzer does not start in this sandbox ("Could not locate working directory: Operation not permitted"). This list comes from `grep` over `tools/`. Each step that adds an enum variant gets the full list of `match` sites from the compiler, because a missing arm does not compile.

- `Language` (dryer and mutator) is matched in `functions/mod.rs`, `bind.rs`, `cover_run.rs`, `runner.rs`, `ts.rs`, `sites.rs`, `coverage.rs`, and the dryer `extract.rs` and `treesitter.rs`. A new variant does not compile until each arm exists.
- mutator `visit_dir` (`discover.rs:152`) and `changed_sources` (`cli.rs:574-581`), dryer `discover.rs:104` and `tracked_source` (`select.rs:148-159`): each gains the obj rule of D14.
- dryer `make_copy` (`parity/run_parity.py:224-233`) and `copy_dir` (`tests/parity_expected.rs:260-274`) gain the `.cs.txt` rename.
- dryer `split_type_args` (`astnorm.rs:262-266`) reads TYPE_ARGS, which gains `type_argument_list` only.
- `tests/parity_expected.rs` (dryer): `ac9_dr_pb_4_every_fixes_entry_has_a_named_test` and `dr_pb_3_every_fix_case_has_a_fixes_entry` check the new entries. `ac1_dr2_dr3_dr4_every_case_matches_recorded_original` shows any output change of another language.
- The help snapshots of all three crates change. The help runs list the new fix IDs. crapper hides its C# help blocks with `PORT_ONLY_HELP`.
- The PRD acceptance criteria that count six languages (crapper AC-2, dryer AC-2 and AC-17, mutator AC-2 and AC-26) keep "six languages of the original" and gain one C# sentence each (C1 item 9, D2 item 9, and M3 item 9 for mutator AC-2 and AC-26). Their tests do not change: crapper `tests/meta.rs:14-21`, dryer `tests/parity_expected.rs:39` and `:750-785`, mutator `tests/parity_map.rs:21`, `tests/fixtures_langs.rs:101-130`, and `tests/mu31_nested_functions.rs:38-62`.

## 7. Risks

- The Python original with PR 18 or PR 9 can differ from the port on purpose now. C1 item 8 and D2 item 8 log each difference with the TypeScript rule that the port follows.
- The grammar parses each `#if` branch as real code (EVIDENCE §27). crapper and dryer read every branch (D17). mutator reports the sites of a branch that the build does not compile as uncovered (owner decision 14), so the gate "no uncovered sites" fails for such a file. The mutator README and skill say so.
- dryer ATTRIBUTES holds `attribute` (`astnorm.rs:81-87`), which is also the C# node of `[Obsolete]`. An attribute inside a form body then normalizes as a member access. This changes only the C# tree, and only for attributes on local functions or lambdas. The `dr20` tests show the result, and `LOG.md` records it.
- Fixture `.cs` files would be scored by the repository gates. All three crates store them as `.cs.txt`, and P1 renames the source files of the evidence.

Rejected options:

- `type_parameter_list` in TYPE_ARGS: it is a Go node and would need a Go parity check for no C# gain.
- A global `bin` or `obj` skip in discovery or SKIP_LINK: it drops code of other languages and changes their output against the pins.
- `obj` beside a `*.csproj` only: it needs a file lookup for each folder.
- Counting `??=` as a decision in TypeScript and C#: it changes TypeScript scores against the pin with no upstream source.
- A `fix` list in the dryer help cases: the test reader takes only a string, and the runner already groups entries by case.
- "Seven languages" in the AC text: the AC tests match the real file extension or compare with a golden of the original, and the C# fixtures hold `.cs.txt` and have no original (finding M1 of Fable review 2).

## 8. Exit Criteria

Each command runs from the root of the checkout, builds what it needs, and leaves the checkout clean. A cargo test filter that matches no test exits 0 (EVIDENCE §20), so the grep lines below prove that the named tests exist.

The first two criteria are preconditions. They check the evidence that Step P1 of the crapper plan added.

- `test -f docs/evidence/csharp/EVIDENCE.md` exits 0.
- `bash -c 'for n in $(seq 1 50); do grep -q "^## $n\. " docs/evidence/csharp/EVIDENCE.md || exit 1; done'` exits 0.
- `grep -qx 'tree-sitter-c-sharp = "0.24.0"' tools/dryer/Cargo.toml` exits 0.
- `bash -c 'grep -A1 -x "name = \"tree-sitter-c-sharp\"" tools/dryer/Cargo.lock | grep -qx "version = \"0.24.0\""'` exits 0.
- `grep -qF 'rev = "26855eabccb19c6abf499fbc5b8dc7cc9ab8bc64"' tools/dryer/Cargo.toml` exits 0.
- `cd tools/dryer && cargo test` exits 0.
- `cd tools/dryer && cargo test dr19` exits 0. It proves DR-19 of section 5.1 of the dryer PRD, one line for each test.
- `cd tools/dryer && cargo test csharp` exits 0. It proves DR-20 of section 5.1 of the dryer PRD, one line for each test.
- `cd tools/dryer && cargo clippy --all-targets` exits 0.
- `cd tools/dryer && cargo fmt --check` exits 0.
- `grep -qF '"??="' tools/dryer/src/astnorm.rs` exits 0.
- `grep -qF '"interpolated_string_expression"' tools/dryer/src/astnorm.rs` exits 0.
- `grep -qF '"type_argument_list"' tools/dryer/src/astnorm.rs` exits 0.
- `grep -qF '"type_parameter_list"' tools/dryer/src/astnorm.rs` exits with status 1.
- `grep -rqF 'equals_value_clause' tools/dryer/src` exits with status 1.
- `grep -rq 'fn dr19_' tools/dryer/src tools/dryer/tests` exits 0.
- `grep -rq 'fn dr20_csharp' tools/dryer/src tools/dryer/tests` exits 0.
- `grep -rq 'fn dr20_csharp_obj_rule_leaves_other_languages_alone' tools/dryer/src tools/dryer/tests` exits 0.
- `grep -rq 'fn dr20_csharp_preprocessor_branches_all_hold_forms' tools/dryer/src tools/dryer/tests` exits 0.
- `bash -c 'for f in nullish-assignment-operator csharp-forms nested-csharp-function-own-form help-long-names-csharp help-short-names-csharp; do grep -qx "id = \"$f\"" tools/dryer/parity/fixes.toml || exit 1; done'` exits 0.
- `test -z "$(git ls-files 'tools/dryer/parity/fixtures/*.cs')"` exits 0.
- `grep -rqE 'Command::new\("dotnet' tools/dryer/tests` exits with status 1.
- `grep -qF '"&&="' tools/dryer/src/astnorm.rs` exits with status 1. It proves the non-goal of Q1: `&&=` is not in OPERATORS.
- `grep -q '^- DR-20:' docs/prd/dryer.md` exits 0.
- `grep -q '^- DR-21:' docs/prd/dryer.md` exits with status 1.
- `bash -c 'sed -n "/^## 4. Non-goals/,/^## 5/p" docs/prd/dryer.md | grep -qF "C#"'` exits 0.
- `bash -c 'awk "/^\[\[fix\]\]/{p=0} /^id = .*(csharp|nullish)/{p=1; n++} p && /^approved_by/{bad=1} END{exit !(n>0 && !bad)}" tools/dryer/parity/fixes.toml'` exits 0.
- `bash -c 'cd tools/dryer && cargo build --release && ./target/release/dryer --help | grep -qF "C#"'` exits 0.
- `test -z "$(git status --porcelain -- tools/dryer docs/prd/dryer.md)"` exits 0.
- `test -z "$(git diff --name-only master... -- . ':!plans/.review' ':!plans/csharp-*.md' ':!plans/completed/csharp-*.md' ':!tools/dryer' ':!docs/prd/dryer.md')"` exits 0. It proves that this plan changes only the paths of section "Paths this plan changes".

## 9. Open questions for Mads Madsen

The owner answers settled Q0, Q1, Q4, and Q11, and the proof rounds settled the facts that this plan cites, the last of them in proof round 8 (EVIDENCE §50). Section "Owner decisions that this plan applies" applies them. Mads Madsen chose option 1 for Q11, the split into four plans (the answer below owner decision 20). No question is open for this plan.

Run `bun ~/.omp/agent/commands/review-tools/review.ts extract --plan plans/csharp-dryer.md` after each change to this plan. The lists `status_unstated`, `malformed_commands`, `skipped_commands`, and `review_dir_diffs` must be empty. Section 8 has 30 criteria.

## 10. Fable reviews 1 to 5: how each finding was applied

- M1 (`obj` in the shared skip list): D14, section 4.1 row Skip dirs, C1 item 3, M1 item 2, D2 item 1, the `obj_rule_leaves_other_languages_alone` tests, section 8. The plan applies the first fix of Fable (C# files only).
- M7 (`interpolated_string_expression`): section 4.3 row Normalization, D2 items 3 and 7.
- m4 (missing criteria): section 8 (crapper lock, grammar lock loop, dryer python pin, crapper parity runner tests, and the `grep 'fn ...'` lines, because a zero-test filter exits 0, EVIDENCE §20). dryer and mutator run their Python runner tests under `cargo test`.
- m5 (dryer help cases carry one `fix`): D2 item 4.
- m7 (stale last sentence): section 9, last paragraph.
- m8 (dryer `.cs` fixtures and the gates): D2 items 5 and 6, section 4.3 row Parity fixtures, D1 item 3, P1 item 2, section 8 (`git ls-files` criteria).
- m9 (plan file untracked): section 1, the "Before /implement" note.
- Q0 to Q3: owner decisions 5 to 8, Step P0, C1 items 6, 7, and 10, C2 items 1 and 5, M1 items 6 and 8, C4, M6, and "Non-goals of this plan".

### Proof round

One line for each claim of the earlier revision and of Fable's proof review, with its verdict and its source. "EVIDENCE §N" is section N of `docs/evidence/csharp/EVIDENCE.md`.

- The grammar crate exists under MIT with no runtime dependency on tree-sitter: PROVEN, EVIDENCE §8.
- The grammar works on 0.27.2 and on 0.25.10 with identical output: PROVEN, EVIDENCE §9. T0 is an owner choice (owner decision 2).
- Node names of the plan: PARTLY, 68 of 69 exist, EVIDENCE §10. The one missing name is gone from the plan.
- "These names occur only in the C# grammar": DISPROVEN for `type_parameter_list`, a Go node (section 2). It is dropped from TYPE_ARGS (D2 item 3). The other ten names occur in no other grammar of the three crates (section 2, P1 item 4).
- Zero-test `cargo test` exits 0: PROVEN, EVIDENCE §20. The `grep 'fn ...'` criteria stay.
- Old Q8, `#if` and `#else` parse as real code in both branches, and the inactive branch has no `DA` line: PROVEN, EVIDENCE §27. Applied as D17, C1 item 11, M3 item 10, and owner decision 14.

### Fable review 2: how each finding was applied

- M1 ("seven languages" with no test step): the AC text keeps "six languages of the original" and gains one C# sentence in C1 item 9, D2 item 9, M1 item 7, and M3 item 9 (AC-26, with the new test `mu_42_csharp_scan_binds_nested_sites_to_the_nested_entry`). D2 item 6 drops "AC-17 then counts seven languages". Section 6 and section 7 (rejected options). No test file changes for the AC text, because each AC test matches the real extension or compares with a golden of the original.
- M2 (facts with no source): `.slnx` and the joint count in C3 item 2, M4 item 2, M5 item 2, sections 4.1 and 4.2 (EVIDENCE §28). `throw`: owner decision 16, D7, M3 items 4 and 7 (EVIDENCE §29). C4 detection: owner decision 17, C4 item 1, M6 item 1 (EVIDENCE §30, §38). BRDA `-`: dropped from C3 item 4 (EVIDENCE §31). Primary constructor and its `base_list` decision: C1 item 4, section 2 (EVIDENCE §35, `grammar.js:303-310`, `:398-407`). `#elif`: D17, C1 item 11, M3 item 10, D2 items 2 and 7 (EVIDENCE §34, `node-types.json:4820`). `x is null`: M3 items 1 and 5 (EVIDENCE §33). Grammar line numbers: section 2 (EVIDENCE §36). `grammar.js` now exists: section 2, P1 item 3.
- M4 (risks for `/implement`): section 5 Order and the headings of P0 and D1. Code-writer units in C1 item 14, M1 item 10, and M6 item 7. The dryer gate in rule 10, C1 item 13, and M1 item 9.
- D17 and dryer: D2 items 2, 7, and 9, the "Preprocessor branches" rows of sections 4.1, 4.2, and 4.3, section 8.
- Network: section 1, section 5 preamble, P1 item 3.
- Fragile negative greps: section 5 preamble, D1 item 6, D2 item 10, C3 item 12, M3 item 11, M6 item 6.
- Untracked plan: section 1 note. No step.

### Proof round 4

- `#elif`: PROVEN, EVIDENCE §34. Applied in D17 and the tests of C1 item 11, M3 item 10, and D2 item 7.
- `grammar.js` line cites: PARTLY, 16 of 19 right, EVIDENCE §36. Three lines fixed in section 2.

### Fable review 3: how each finding was applied

- N1 (a prose code span in section 8 is read as a command): section 8, first paragraph. The words cargo test and grep lost their code spans. No other prose code span in section 8 holds a command of more than one word.
- N2 (C2 run name): C2 files and item 6, section 8 run loop. The run is `fix-csharp-nested-functions` and the recording `parity/recorded/fix-csharp-nested-functions/`, because `tests/fixes.rs` looks up `fix-<fix id>` (`:39`, `:124`). The other crapper runs already fit. mutator runs use `name = "fix-<fix id>"` (`parity/coverage.toml:338`, `:358`, `:372`, `:383`), and `fix-csharp-mutation-rules` of M3 item 8 fits. dryer has no prefix rule: `dr_pb_3_every_fix_case_has_a_fixes_entry` (`tests/parity_expected.rs:899-920`) needs the `fixture` of an entry to equal the case name, so D2 item 9 now names the `fixture` of each entry. D1 already does.
- N12 (D1 fixture and the dryer gate): D1 item 3.
- N13 (network for the PR heads): section 1, section 5 preamble, C1 item 8, D2 item 8.

### Fable review 5: how each finding was applied

- Finding 1 (the per-crate dryer gate has no mechanism): answered. Mads Madsen chose option 1 of Q11, the split into four plans. This plan changes dryer files only, so its item gates and its whole-plan gate see dryer files only (rule 10, the answer below owner decision 20, EVIDENCE §46).

### Proof round 6

- Cross-crate dryer pairs and the whole-plan lagom gate: PROVEN, EVIDENCE §46. Applied through the answer to Q11: each plan changes one crate (rule 10).

### Fable review of the split: how each finding was applied

- S4 (preconditions run only at the end): section "Order across plans" lists the two precondition commands for a run by hand before `/implement`.
- S5 (one checkout holds one run): section "Order across plans" item 3.
- S6 (untracked plan files stop preflight): section 1, the "Before /implement" note.
- S9 (network claim): section 1, section 5 preamble, and D2 item 1 (EVIDENCE §48).
- S10 (dangling text): owner decisions 14 and 19 are listed. The heading of Step D1 drops "Parallel with T0", because T0 is merged before this plan starts.
- Evidence criterion: section 8 (`seq 1 49`), section 2 (the §48 bullet), and the list of cites in section "Order across plans".

### Proof round 7

- A new grammar crate in `Cargo.lock` with and without a warm cargo cache: PROVEN, EVIDENCE §48. Applied in section 1, section 5 preamble, and D2 item 1.

### Fable review of the split 2: how each finding was applied

- N1 (the cache claim is proven only with `--offline`): section 1, section 5 preamble, and D2 item 1. With no network, the cargo command that changes `Cargo.lock` runs with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag (EVIDENCE §50).
- N6 (§49 and §50 in the bookkeeping): section 2 (the §49 and §50 bullets), the list of cites in section "Order across plans", and section 9.
- N7 (dangling references): owner decision 13 says that D14 is in section 4.5 of this plan and that D9 is in section 4.5 of the crapper and mutator plans. D2 item 1 cites D10 of this plan, not C1 item 3.
- Evidence criterion: section 8 and section "Order across plans" (`seq 1 50`), section 2 (the §49 and §50 bullets).

### Proof round 8

- cargo without `--offline` when the network is blocked: PROVEN, EVIDENCE §50. Without the flag cargo asks the registry index also with a warm cache and fails. With `--offline` it uses the cache. A build with an up-to-date `Cargo.lock` needs no network and no flag. Applied in section 1, section 5 preamble, and D2 item 1.
