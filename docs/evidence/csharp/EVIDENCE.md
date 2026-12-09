These files were copied from `/tmp/csharp-proofs/` on 2026-12-09. Each file whose name ended in a source extension, and each `Cargo.toml`, `Cargo.lock`, and `.gitignore`, got `.txt` appended to its name, so the source files here read `Name.cs.txt`, `Cargo.toml.txt`, and so on. The scripts keep their `/tmp` paths. To run a script again, copy its folder back to `/tmp/csharp-proofs/` and drop the `.txt` ends. Three files are left out because they are copies of coverlet sources: `r4/i4/LcovReporter-v6.0.2.cs` and `r4/i4/LcovReporter-master.cs` (EVIDENCE §31), and `r5/coverlet.collector.targets.txt` of the NuGet package `coverlet.collector` 10.1.1 (EVIDENCE §41). Two crate copies are left out too: `crapper-copy/` (a copy of `tools/crapper`, EVIDENCE §20) and `r7/mutator-copy/` (a copy of `tools/mutator`, EVIDENCE §47). Their logs stay, `p2/i9.log` and `r7/ctor.log`. The `.metrics/` folders and `r7/net/empty-home/` (the empty cargo home of EVIDENCE §48 and §49) are left out as well. The .NET environment script of the proof runs is kept as `dn-env.sh` in this folder; run `source docs/evidence/csharp/dn-env.sh` to set the variables that the .NET runs use. The byte-for-byte proof of Step T0 is `t0-byte-proof.sh`, which Step T0 of the plan added and which no proof run of `/tmp/csharp-proofs/` holds; it builds the base binary of commit `c8a1625` and the working-tree binary, then compares their exit code, stdout, and `.metrics/crap.edn`.

# C# plan proofs (plans/csharp-support.md)

Host: macOS arm64, .NET SDK 9.0.321 at /tmp/dotnet (`source /tmp/dn-env.sh`), VSTest 17.14.2, cargo.
All runs use `/tmp/dotnet/dotnet` by absolute path and write raw logs beside each script.
Every scratch tree is under /tmp/csharp-proofs/. No repository file was changed.

Environment note: every NuGet-touching command created a stray `.local/share/NuGet/Migrations/1`
folder in its working directory (HOME is /Users/user, which the sandbox does not let NuGet write)
[INFERENCE: sandbox artifact, not product behavior]. It shows up as `?? .local/` in git output below.

## Summary

| # | Claim | Verdict |
| --- | --- | --- |
| 1 | M3/D15: const, enum value, attribute arg, param default get no DA line | PROVEN |
| 2 | M4/D16: worker tree under `target/` breaks a root SDK build, `target/.csharp/` does not | PROVEN |
| 3 | M5/D8: `or`→`and` does not compile (CS8518, CS8120), TWAE turns warnings into errors | PARTLY |
| 4 | M6: `dotnet add package` edits central `Directory.Packages.props` | PROVEN |
| 5 | D5: one LCOV per test project, each lists the shared file | PROVEN |
| 6 | D6: the edit must last for the whole test run | PARTLY |
| 7 | D7: `a \|\| b` is CS0019, `b` compiles | PROVEN |
| 8 | grammar 0.24.0 exists, MIT, deps | PROVEN |
| 9 | grammar loads on 0.27.2 (and on 0.25.10) | PROVEN |
| 10 | plan node names exist in node-types.json | PARTLY |
| 11 | worker needs root MSBuild/NuGet files | PROVEN |

---

## 1. M3 / D15: which literals get an LCOV `DA` line

Script: /tmp/csharp-proofs/m3 (projects `Lits`, `Lits.Tests`, solution `M3.sln`), template xunit with coverlet.collector 6.0.2.

```
$ dotnet test --collect:"XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov
Passed!  - Failed:     0, Passed:     1, Skipped:     0, Total:     1, Duration: 4 ms - Lits.Tests.dll (net9.0)
Attachments:
  /private/tmp/csharp-proofs/m3/Lits.Tests/TestResults/b549f36d-.../coverage.info
```

Source (`nl -ba Lits/Lits.cs`):

```
     5	public enum Color
     6	{
     7	    Red = 0,
     8	    Green = 1,
     9	    Blue = 2,
    10	}
    12	[AttributeUsage(AttributeTargets.Method)]
    13	public sealed class TagAttribute : Attribute
    14	{
    15	    public TagAttribute(int level) { Level = level; }
    16	    public int Level { get; }
    17	}
    19	public class Calc
    20	{
    21	    public const int Limit = 1;
    22	    public const bool Enabled = true;
    23	    public static readonly int ReadOnlyOne = 1;
    24	    private int counter = 0;
    26	    [Tag(1)]
    27	    public int Add(int a, int b = 1, bool twice = false)
    28	    {
    29	        const int Offset = 0;
    30	        const bool Flag = true;
    31	        int start = 1;
    32	        int sum = a + b + Offset + start;
    33	        if (twice && Flag)
    34	        {
    35	            sum = sum * 1;
    36	        }
    37	        counter = counter + 1;
    38	        return sum + Limit + (int)Color.Green;
    39	    }
    41	    public bool IsOn() => Enabled;
    42	}
```

LCOV (`coverage.info`, Calc part, in file order):

```
SF:/private/tmp/csharp-proofs/m3/Lits/Lits.cs
FN:27,System.Int32 Lits.Calc::Add(System.Int32,System.Int32,System.Boolean)
DA:28,2  DA:31,2  DA:32,2  DA:33,2  DA:34,1  DA:35,1  DA:36,1  DA:37,2  DA:38,2  DA:39,2
BRDA:33,12,0,1
BRDA:33,12,1,2
FN:40,System.Boolean Lits.Calc::IsOn()          DA:41,1
FN:23,System.Void Lits.Calc::.ctor()            DA:24,1
FN:22,System.Void Lits.Calc::.cctor()           DA:23,1
(TagAttribute: DA:15,0 DA:16,0; no DA for 7-9, 12, 21, 22, 26, 27, 29, 30)
```

| Literal kind | Line | DA line? |
| --- | --- | --- |
| `const int` field `Limit = 1` | 21 | no |
| `const bool` field `Enabled = true` | 22 | no |
| enum member values `= 0`, `= 1`, `= 2` | 7-9 | no |
| attribute argument `[Tag(1)]` (also `[AttributeUsage(...)]`) | 26, 12 | no |
| parameter defaults `b = 1`, `twice = false` | 27 | no (only `FN:27`, which is not a `DA`) |
| `const` locals `Offset = 0`, `Flag = true` | 29, 30 | no |
| control: `int start = 1;` | 31 | yes `DA:31,2` |
| control: `sum = sum * 1;` | 35 | yes `DA:35,1` |
| extra: `static readonly int ReadOnlyOne = 1;` (runs in `.cctor`) | 23 | yes `DA:23,1` |
| extra: instance field initializer `counter = 0` (runs in `.ctor`) | 24 | yes `DA:24,1` |

Extra fact: line 33 `if (twice && Flag)` has only two BRDA entries. The compiler folds the const `Flag`,
so a `true`→`false` mutant of line 30 changes a branch that coverlet never reports.

Tree-sitter shapes of the same file (tsload, see claim 9): the parameter default is a direct child of
`parameter`, there is no `equals_value_clause`:

```
(parameter_list (parameter type: (predefined_type) name: (identifier)) (parameter type: (predefined_type) name: (identifier) (integer_literal)) (parameter type: (predefined_type) name: (identifier) (boolean_literal)))
(enum_member_declaration name: (identifier) value: (integer_literal))
(attribute_list (attribute name: (identifier) (attribute_argument_list (attribute_argument (integer_literal)))))
(field_declaration (modifier) (modifier) (variable_declaration type: (predefined_type) (variable_declarator name: (identifier) (integer_literal))))
(local_declaration_statement (modifier) (variable_declaration type: (predefined_type) (variable_declarator name: (identifier) (integer_literal))))
```

**Verdict: PROVEN** (D15 premise). The six "never run" literal kinds get no `DA` line; normal statements, `static readonly` and instance field initializers do.
Plan impact: keep D15 and `CSHARP_NO_SITE`, but do not add `static readonly`/instance initializers to it, and replace "`equals_value_clause` whose parent is a `parameter`" (plan lines 88, 485) with "a literal (expression) child of `parameter`", because 0.24.0 has no `equals_value_clause` node (claim 10).

---

## 2. M4 / D16: worker tree under `target/` breaks a root SDK build

Script: /tmp/csharp-proofs/m4/run.sh, output /tmp/csharp-proofs/m4/out.txt. Project `App/App.csproj` (classlib, net9.0) and `App/Board.cs` at the folder root.

```
== 1 baseline                                    exit=0  Build succeeded. 0 Error(s)
== 2 .cs copy under target/mutation-workers/run-1/worker-0   exit=1  Build FAILED. 2 Error(s)
target/mutation-workers/run-1/worker-0/Board.cs(2,14): error CS0101: The namespace 'App' already contains a definition for 'Board' [App.csproj]
target/mutation-workers/run-1/worker-0/Board.cs(4,16): error CS0111: Type 'Board' already defines a member called 'Size' with the same parameter types [App.csproj]
== 3 same copy moved to target/.csharp/mutation-workers/run-1/worker-0   exit=0  Build succeeded. 0 Error(s)
== 4 worker also holds App.csproj; build inside worker   exit=0  (worker now has bin/ and obj/)
== 4b root build with the built worker under the dot path  exit=0  Build succeeded.
== 5 same built worker moved to target/mutation-workers   exit=1  Build FAILED. 10 Error(s)
obj/Debug/net9.0/.NETCoreApp,Version=v9.0.AssemblyAttributes.cs(4,12): error CS0579: Duplicate 'global::System.Runtime.Versioning.TargetFrameworkAttribute' attribute [App.csproj]
obj/Debug/net9.0/App.AssemblyInfo.cs(13..19,12): error CS0579: Duplicate 'System.Reflection.Assembly*Attribute' attribute (7 lines)
target/mutation-workers/run-1/worker-0/Board.cs(2,14): error CS0101: ...
target/mutation-workers/run-1/worker-0/Board.cs(4,16): error CS0111: ...
```

**Verdict: PROVEN.** A `.cs` copy under `target/mutation-workers` breaks the root build (CS0101, CS0111); a built worker adds CS0579 from its own `obj/`. Under `target/.csharp/` the root build passes, also with a built worker inside.
Plan impact: D16 stands as written; the M5 proof can cite CS0101/CS0111/CS0579.

---

## 3. M5 / D8: pattern mutants and `TreatWarningsAsErrors`

Script: /tmp/csharp-proofs/m5/run.sh, output out.txt. Each case is its own net9.0 classlib with
`public static bool F(int x, object? o) => <expr>;` (Nullable enabled). Requested cases first, then boundary cases.

| Case | Expression | Default build | `TreatWarningsAsErrors=true` |
| --- | --- | --- | --- |
| orig1 | `x is 1 or 2` | ok | ok |
| mut1 | `x is 1 and 2` | **error CS8518** never match | error CS8518 |
| orig2 | `o is string or int` | ok | ok |
| mut2 | `o is string and int` | **error CS8121** `string` cannot be handled by a pattern of type `int` | error CS8121 |
| orig3 | `x is > 0 and < 10` | ok | ok |
| mut3 | `x is > 0 or < 10` | ok, **warning CS8794** always matches | **error CS8794** |
| orig4/mut5 | `o is null` | ok | ok |
| mut4/orig5 | `o is not null` (control, both directions) | ok | ok |
| x1mut | `o is System.IDisposable and System.IComparable` (from `or`) | ok, no diagnostic | ok |
| x2mut | `x is 1 and > 5` (constant and relational, from `or`) | **error CS8518** | error CS8518 |
| x3mut | `x is < 0 and > 10` (two relational, from `or`) | **error CS8518** | error CS8518 |
| x4mut | `x is >= 0 or <= 5` (from `and`) | ok, warning CS8794 | **error CS8794** |
| x5mut | `x is > 0 or not 5` (from `and`) | ok, warning CS8794 | **error CS8794** |

Raw lines, e.g.:
```
== mut1: `x is 1 and 2` exit=1
C.cs(4,47): error CS8518: An expression of type 'int' can never match the provided pattern.
== mut2: `o is string and int` exit=1
C.cs(4,63): error CS8121: An expression of type 'string' cannot be handled by a pattern of type 'int'.
== mut3: `x is > 0 or < 10` exit=0
C.cs(4,47): warning CS8794: An expression of type 'int' always matches the provided pattern.
(TWAE) == mut3: `x is > 0 or < 10` exit=1
C.cs(4,47): error CS8794: An expression of type 'int' always matches the provided pattern.
```

**Verdict: PARTLY.** `or`→`and` between two constants and between two unrelated types fails to compile, as D8 says, but the codes are CS8518 and **CS8121** (not CS8120). The rule "both sides constant or type patterns" is wrong at both edges: two interface type patterns compile (x1), and constant+relational or relational+relational also fail (x2, x3). `and`→`or` on relational patterns compiles only with warning CS8794, which `TreatWarningsAsErrors` turns into an error (false kill).
Plan impact: fix the code in D8 (CS8121), widen the `or`→`and` skip to every pair of constant/relational patterns on the same value (or accept the compile failure as a non-site), consider keeping interface type pairs, and keep the TWAE risk with CS8794 named.

---

## 4. M6: `dotnet add package coverlet.collector` with and without central package management

Script: /tmp/csharp-proofs/m6/run.sh, output out.txt. Layout: `Directory.Build.props` and
`Directory.Packages.props` at the repo root, solution in `src/` (one folder below), test project
`src/Lib.Tests` without coverlet. Committed before the add.

With CPM (`ManagePackageVersionsCentrally=true`):
```
$ dotnet add src/Lib.Tests/Lib.Tests.csproj package coverlet.collector     exit=0
info : PackageReference for package 'coverlet.collector' added to 'cpm/src/Lib.Tests/Lib.Tests.csproj' and PackageVersion added to central package management file 'cpm/Directory.Packages.props'.
info : PackageReference for package 'coverlet.collector' version '10.1.1' added to file 'cpm/Directory.Packages.props'.
$ git status --short
 M Directory.Packages.props
 M src/Lib.Tests/Lib.Tests.csproj
?? .local/          (sandbox artifact, see top)
$ git diff
--- a/Directory.Packages.props
+++ b/Directory.Packages.props
@@ -3,8 +3,12 @@
   <ItemGroup>
+    <PackageVersion Include="coverlet.collector" Version="10.1.1">
+      <IncludeAssets>runtime; build; native; contentfiles; analyzers; buildtransitive</IncludeAssets>
+      <PrivateAssets>all</PrivateAssets>
+    </PackageVersion>
     <PackageVersion Include="Microsoft.NET.Test.Sdk" Version="17.12.0" />
...
-</Project>
+</Project>
\ No newline at end of file
--- a/src/Lib.Tests/Lib.Tests.csproj
+++ b/src/Lib.Tests/Lib.Tests.csproj
+    <PackageReference Include="coverlet.collector">
+      <IncludeAssets>runtime; build; native; contentfiles; analyzers; buildtransitive</IncludeAssets>
+      <PrivateAssets>all</PrivateAssets>
+    </PackageReference>
```

Without CPM:
```
info : PackageReference for package 'coverlet.collector' version '10.1.1' added to file 'nocpm/src/Lib.Tests/Lib.Tests.csproj'.
$ git status --short
 M src/Lib.Tests/Lib.Tests.csproj
?? .local/
$ git diff
+    <PackageReference Include="coverlet.collector" Version="10.1.1">
+      <IncludeAssets>runtime; build; native; contentfiles; analyzers; buildtransitive</IncludeAssets>
+      <PrivateAssets>all</PrivateAssets>
+    </PackageReference>
```
`Directory.Build.props` was not touched in either run. `obj/project.assets.json` is written (ignored by `.gitignore`).

**Verdict: PROVEN.** With CPM the add edits the central `Directory.Packages.props` one folder above the solution (and strips its final newline) besides the csproj; without CPM only the csproj changes. The added version is the latest, 10.1.1.
Plan impact: the snapshot up to the project root is needed and must restore bytes, not XML. `Directory.Build.props` is never written by the add, so its snapshot is optional. The unpinned install pulls coverlet 10.x (claim 6 shows 10.1.1 still works with VSTest on .NET 9).

---

## 5. D5: two test projects give two LCOV files, each listing the shared source

Script: /tmp/csharp-proofs/d5/run.sh, output out.txt. Solution `Sol.sln` with `Lib`, `Lib.TestsA` (calls `Shared(2)`, `OnlyA`), `Lib.TestsB` (calls `Shared(0)`, `OnlyB`).

```
$ dotnet test --collect:"XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov   (in the solution folder)
exit=0
Passed!  - Failed:     0, Passed:     2, ... - Lib.TestsA.dll (net9.0)
Passed!  - Failed:     0, Passed:     2, ... - Lib.TestsB.dll (net9.0)
$ find . -name 'coverage.info'
./Lib.TestsB/TestResults/710c1f6a-48e3-42cf-96f3-4e0eaaaba68a/coverage.info
./Lib.TestsA/TestResults/7c7ccf4a-61e5-4e2b-9d3b-2f3f1d0f05db/coverage.info
```

Source lines 4-11 are `Shared(int x) { if (x > 0) { return x * 2; } return 0; }`.

```
=== Lib.TestsA/.../coverage.info
SF:/private/tmp/csharp-proofs/d5/sol/Lib/Calc.cs
FN:4,System.Int32 Lib.Calc::Shared(System.Int32)
DA:5,1 DA:6,1 DA:7,1 DA:8,1 DA:10,0 DA:11,1
BRDA:6,7,0,1  BRDA:6,7,1,0
DA:13,1 (OnlyA)  DA:15,0 (OnlyB)
=== Lib.TestsB/.../coverage.info
SF:/private/tmp/csharp-proofs/d5/sol/Lib/Calc.cs
FN:4,System.Int32 Lib.Calc::Shared(System.Int32)
DA:5,1 DA:6,1 DA:7,0 DA:8,0 DA:10,1 DA:11,1
BRDA:6,7,0,0  BRDA:6,7,1,1
DA:13,0 (OnlyA)  DA:15,1 (OnlyB)
```

**Verdict: PROVEN.** One `coverage.info` per test project, each in its own `<test project>/TestResults/<GUID>/` folder (not one results folder for the solution), each with the same `SF:` and complementary hits. Last-record-wins would lose lines 7-8 or 10.
Plan impact: D5 merge is needed. Without `--results-directory` the reports sit under each test project, so the merge must either pass `--results-directory` (as C3 plans) or search each project folder. `SF:` paths are absolute and realpath'd (`/private/tmp/...` for a `/tmp/...` root on macOS), so matching needs canonical paths.

---

## 6. D6: does the collector need the edited csproj during the run?

Script: /tmp/csharp-proofs/d6/run.sh (out.txt) and runA2.sh (outA2.txt). Test project without coverlet, committed.

```
######## 0 baseline: no coverlet.collector
exit=0
Data collection : Could not find data collector 'XPlat Code Coverage'
Data collection : Unable to find a datacollector with friendly name 'XPlat Code Coverage'.
Passed!  - Failed:     0, Passed:     1 ...
find: no coverage.* file

######## A: dotnet add package, git checkout csproj, then the coverage command
info : PackageReference for package 'coverlet.collector' version '10.1.1' added to file 'vA/Lib.Tests/Lib.Tests.csproj'.
(git checkout -- Lib.Tests/Lib.Tests.csproj; git status clean)
coverlet mentions in obj/project.assets.json before test: 37
exit=0
Data collection : Could not find data collector 'XPlat Code Coverage'
Data collection : Unable to find a datacollector with friendly name 'XPlat Code Coverage'.
Passed!  - Failed:     0, Passed:     1 ...
find: no coverage.* file
coverlet mentions in obj/project.assets.json after test: 0      (implicit restore removed it)

######## B: dotnet add package, csproj kept changed during the run
exit=0
Attachments:
  vB/Lib.Tests/TestResults/ae66b67c-.../coverage.info
Passed!  - Failed:     0, Passed:     1 ...
git status --short:  M Lib.Tests/Lib.Tests.csproj
SF:/private/tmp/csharp-proofs/d6/vB/Lib/M.cs  ...  DA:2,1

######## A2: add package, `dotnet restore S.sln` with csproj changed, git checkout csproj, `dotnet test --no-restore <coverage args>`
restore-exit=0
(git status clean before the test)
exit=0
Attachments:
  vA2/Lib.Tests/TestResults/d4bf63d7-.../coverage.info
Passed!  - Failed:     0, Passed:     1 ...
git status --short: (clean)
```
(A first A2 attempt without the solution-wide `dotnet restore` failed for an unrelated reason:
`error NETSDK1004: Assets file 'vA2/Lib/obj/project.assets.json' not found`, because `dotnet add package` restores only the test project.)

**Verdict: PARTLY.** With a plain `dotnet test`, D6 holds: restoring the csproj right after the install loses the collector, and the run still exits 0 with only a "Could not find data collector" line and no file. But variant A2 shows a short window is possible: `dotnet restore` with the edit, restore the files, then `dotnet test --no-restore` writes coverage with a clean tree.
Plan impact: either keep D6's long window with snapshot/guard/`target/` copy, or switch to restore → put files back → `dotnet test --no-restore`, which matches TypeScript's seconds-long window and makes the guard nearly moot. In both cases detect "Could not find data collector" / no `coverage.info`, because the exit code is 0.

---

## 7. D7: `a ?? b` → `a || b` vs `b`

Script: /tmp/csharp-proofs/d7/run.sh, output out.txt. Each line is the body of `public static object F()` in its own net9.0 project (Nullable disabled).

```
== orig:   string a = null; string b = "x"; string c = a ?? b; return c;   exit=0
== ormut:  string a = null; string b = "x"; string c = a || b; return c;   exit=1
C.cs(6,53): error CS0019: Operator '||' cannot be applied to operands of type 'string' and 'string'
== bmut:   string a = null; string b = "x"; string c = b; return c;        exit=0
C.cs(6,16): warning CS0219: The variable 'a' is assigned but its value is never used
== nvorig: int? a = null; int b = 1; int c = a ?? b; return c;   exit=0
== nvor:   int? a = null; int b = 1; int c = a || b; return c;   exit=1
C.cs(6,43): error CS0019: Operator '||' cannot be applied to operands of type 'int?' and 'int'
== nvb:    int? a = null; int b = 1; int c = b; return c;        exit=0  (warning CS0219 for 'a')
== nva:    int? a = null; int b = 1; int c = a; return c;        exit=1
C.cs(6,43): error CS0266: Cannot implicitly convert type 'int?' to 'int'. An explicit conversion exists (are you missing a cast?)
```

**Verdict: PROVEN.** `a || b` fails with CS0019 for reference and nullable value operands; `b` compiles; `a` fails with CS0266 for a nullable value type, as D7 says.
Plan impact: D7 stands. Side note: when `a` is a local only used in the `??`, the `b` mutant raises CS0219, which `TreatWarningsAsErrors` turns into a false kill; add it to the TWAE risk.

---

## 8. Grammar crate on crates.io

```
$ curl -s https://crates.io/api/v1/crates/tree-sitter-c-sharp/0.24.0 | jq '.version | {num, license, crate, created_at, yanked}'
{ "num": "0.24.0", "license": "MIT", "crate": "tree-sitter-c-sharp", "created_at": "2026-11-18T15:25:49.555661Z", "yanked": false }
$ curl -s https://crates.io/api/v1/crates/tree-sitter-c-sharp/0.24.0/dependencies | jq -c '.dependencies[] | {crate_id, req, kind}'
{"crate_id":"cc","req":"^1.1","kind":"build"}
{"crate_id":"tree-sitter","req":"^0.27","kind":"dev"}
{"crate_id":"tree-sitter-language","req":"^0.1","kind":"normal"}
```

**Verdict: PROVEN.** 0.24.0 exists, MIT, not yanked. Its only normal dependency is `tree-sitter-language ^0.1`; `tree-sitter ^0.27` is a dev-dependency only.
Plan impact: plan line 74 (grammar does not force the runtime) is right; owner decision 2 holds.

---

## 9. Grammar load with tree-sitter 0.27.2 and 0.25.10

Crates: /tmp/csharp-proofs/tsload (`tree-sitter = "=0.27.2"`, `tree-sitter-c-sharp = "=0.24.0"`) and
/tmp/csharp-proofs/tsload-025 (same source, `tree-sitter = "=0.25.10"`). `src/main.rs` parses a class
(property with accessors, method, local function, lambda, switch expression, `??`, `??=`, `?.`,
`is not null`) and a top-level-statements file, prints `root_node().to_sexp()` and each node's `operator` field.

```
$ cargo build   (0.27.2)
   Compiling tree-sitter v0.27.2
    Finished `dev` profile ...
Cargo.lock: tree-sitter 0.27.2, tree-sitter-c-sharp 0.24.0, tree-sitter-language 0.1.9
$ cargo run
== class has_error=false
(compilation_unit (file_scoped_namespace_declaration name: (identifier)) (class_declaration (modifier) name: (identifier) body: (declaration_list (property_declaration ... accessors: (accessor_list (accessor_declaration) (accessor_declaration (modifier)))) ... (method_declaration ... (local_function_statement ...) ... (lambda_expression ...) ... (switch_expression ... (switch_expression_arm ...) (switch_expression_arm (relational_pattern ...)) (switch_expression_arm (discard) ...)) ... (is_pattern_expression ... (negated_pattern (constant_pattern ...))) ...
  op: assignment_expression operator="??=" text="s ??= \"none\""
  op: binary_expression operator="??" text="s?.Length ?? Twice(f(1))"
  cae children=["identifier", "?", "member_binding_expression"] text="s?.Length"
== toplevel has_error=false
(compilation_unit (using_directive (identifier)) (global_statement (local_declaration_statement ...)) (global_statement (local_function_statement ... body: (arrow_expression_clause (binary_expression ...)))) (global_statement (expression_statement (invocation_expression ...))))

$ cargo build   (0.25.10)
   Compiling tree-sitter-c-sharp v0.24.0
   Compiling tree-sitter v0.25.10
    Finished `dev` profile ...
Cargo.lock: tree-sitter 0.25.10, tree-sitter-c-sharp 0.24.0, tree-sitter-language 0.1.9
$ diff <(0.27.2 output) <(0.25.10 output)   -> IDENTICAL_OUTPUT
```
Full outputs: tsload/run-0.27.2.txt, tsload-025/run-0.25.10.txt. Node counts in the class parse: local_function_statement 1 (+1 top-level), lambda_expression 1, switch_expression_arm 3, conditional_access_expression 1, accessor_declaration 4, global_statement 3, no ERROR node.

**Verdict: PROVEN.** 0.24.0 loads and parses every listed construct without errors on 0.27.2, and also builds and gives byte-identical output on 0.25.10.
Plan impact: T0 is an owner choice, not a technical need; `??=` is an `assignment_expression` and `??` a `binary_expression` (plan line 82 correct); `?.` is `conditional_access_expression` with a `?` token and a `member_binding_expression` (no `?.` token).

---

## 10. Node names in the plan vs node-types.json (v0.24.0)

```
$ curl -s -o node-types.json https://raw.githubusercontent.com/tree-sitter/tree-sitter-c-sharp/v0.24.0/src/node-types.json   (137058 bytes)
$ jq -r '.[] | select(.named) | .type' node-types.json | sort -u | wc -l     -> 233 named types
```
Method: every backticked snake_case name in plans/csharp-support.md (191 names) was checked by exact match (g/check-all.txt). C#-node names found:

| Name | In node-types.json | Plan lines |
| --- | --- | --- |
| accessor_declaration | yes | 87, 365, 551 |
| and_pattern | yes | 85, 225, 292, 369, 490 |
| anonymous_method_expression | yes | 87, 367, 370, 551 |
| arrow_expression_clause | yes | 87, 365, 551 |
| assignment_expression | yes | 82, 358, 369, 489 |
| attribute | yes | 127, 632 |
| attribute_list | yes | 88, 485 |
| binary_expression | yes | 82, 154, 358, 369 |
| boolean_literal | yes | 86 |
| catch_clause | yes | 81, 369 |
| catch_filter_clause | yes | 81, 225, 292, 369 |
| class_declaration | yes | 364 |
| compilation_unit | yes | 358 |
| conditional_access_expression | yes | 83, 225, 358, 369, 488 |
| conditional_expression | yes | 83, 369, 488 |
| constant_pattern | yes | 85, 490 |
| constructor_declaration | yes | 87, 365, 551 |
| constructor_initializer | yes | 366 |
| conversion_operator_declaration | yes | 87, 365, 551 |
| destructor_declaration | yes | 87, 365, 551 |
| do_statement | yes | 369 |
| enum_member_declaration | yes | 88, 485 |
| **equals_value_clause** | **no** | 88, 485 |
| expression_statement | yes | 76 (Python context) |
| field_declaration | yes | 87, 88, 367, 485 |
| file_scoped_namespace_declaration | yes | 364 |
| for_statement | yes | 369 |
| foreach_statement | yes | 369 |
| generic_name | yes | 552 |
| global_statement | yes | 87, 368 |
| if_statement | yes | 369 |
| implicit_object_creation_expression | yes | 552 |
| indexer_declaration | yes | 87, 551 |
| integer_literal | yes | 86 |
| interface_declaration | yes | 364 |
| interpolated_string_expression | yes | 271, 370, 552, 761 |
| invocation_expression | yes | 370, 552 |
| is_pattern_expression | yes | 85, 490 |
| lambda_expression | yes | 87, 367, 370, 551 |
| local_declaration_statement | yes | 88, 390, 485 |
| local_function_statement | yes | 87, 220, 368, 390, 551 |
| member_access_expression | yes | 552 |
| member_binding_expression | yes | 552 |
| method_declaration | yes | 87, 213, 365, 551 |
| namespace_declaration | yes | 364 |
| negated_pattern | yes | 85, 296, 490 |
| nullable_type | yes | 488 |
| operator_declaration | yes | 87, 365, 551 |
| or_pattern | yes | 85, 225, 292, 369, 490 |
| parameter | yes | 88, 485 |
| postfix_unary_expression | yes | 84, 484 |
| prefix_unary_expression | yes | 84, 484 |
| property_declaration | yes | 87, 551 |
| qualified_name | yes | 552 |
| raw_string_literal | yes | 370 |
| real_literal | yes | 552 |
| record_declaration | yes | 364 |
| relational_pattern | yes | 85, 296, 490 |
| string_literal | yes | 370 |
| struct_declaration | yes | 364 |
| switch_expression_arm | yes | 81, 225, 292, 369 |
| switch_section | yes | 80, 225, 358, 369 |
| type_argument_list | yes | 552 |
| type_parameter_list | yes | 552 |
| type_pattern | yes | 85, 490 |
| variable_declarator | yes | 87, 197, 220, 269, 367, 390 |
| verbatim_string_literal | yes | 370, 552 |
| when_clause | yes | 80, 81, 225, 292, 369 |
| while_statement | yes | 369 |

Names in the plan that are not C# nodes by intent (TypeScript or Rust identifiers): `generic_type`, `template_string`, `method_definition`, `switch_case`, `switch_default`, `node_modules`, and Rust function/test names. Not checked as C#.

Other node facts used by the plan: `modifier` has no children in node-types (the `const` keyword is an anonymous token inside it); `parameter` children are `attribute_list | expression | modifier | preproc_if_in_attribute_list` (the default value is a bare `expression` child); `element_binding_expression` exists (for `?[`).

Anonymous (operator) tokens, exact match against unnamed types:
```
YES '??'   YES '??='   YES '?'   YES '!'   YES 'not'   YES 'and'   YES 'or'   YES 'is'   YES 'when'   YES 'const'   YES '=>'   YES '&&'   YES '||'   YES ':'
no  '?.'   no  '?['    no  '?:'
```

**Verdict: PARTLY.** 68 of the 69 C# node names exist exactly; `equals_value_clause` does not exist in 0.24.0. `??` and `??=` are tokens; `?.` and `?[` are not tokens (they are `?` plus `member_binding_expression` / `element_binding_expression`), and `?:` is `?` and `:`.
Plan impact: replace `equals_value_clause` at plan lines 88 and 485 with "the expression child of `parameter`"; code for `?.`/`?[` must match `conditional_access_expression` and its `?` child, not a `?.` token.

---

## 11. Worker files: which root files a C# worker copy needs

Scripts: /tmp/csharp-proofs/w11/setup.sh and run.sh, output w11/out.txt, per-copy logs `w11/copies/<case>/test.log`.

Root `/tmp/csharp-proofs/w11/root` holds, each with a job that a build needs:

| Root file | What it does in this solution |
| --- | --- |
| `Directory.Build.props` | sets `TargetFramework=net9.0` and `ImplicitUsings` (the csproj files set no TFM) |
| `Directory.Packages.props` | CPM on, versions of `ProofHelper`, `Microsoft.NET.Test.Sdk`, `xunit`, `xunit.runner.visualstudio` (csproj `PackageReference`s carry no version) |
| `global.json` | `sdk 9.0.321 rollForward latestFeature` and `msbuild-sdks: Microsoft.Build.NoTargets 3.7.56` (used by `Tools/Tools.csproj`) |
| `nuget.config` | `<clear/>`, nuget.org, and local feed `localfeed/` that alone holds `ProofHelper 1.0.0` |

Projects: `S.sln` with `Lib` (uses `ProofHelper`), `Lib.Tests` (xunit), `Tools` (NoTargets SDK).
Each copy holds `S.sln` and the project folders without `bin/`, `obj/`, `TestResults/`, plus the listed root files, and runs `dotnet test` in the copy.
"warm" = `ProofHelper` and `Microsoft.Build.NoTargets` already in `NUGET_PACKAGES`; "cold" = both deleted from it before the run.

```
== E0 original root (cold): exit=0   Passed! 1/1

out-of-tree copies under /tmp/csharp-proofs/w11/copies
case                                         warm      cold
sln + project folders only                   exit=1    exit=1
all four root files + localfeed/             exit=0    exit=0
all four root files, no localfeed/ folder    exit=0    exit=1  error NU1301: The local source '.../cold-all-nofeed/localfeed' doesn't exist.
all but Directory.Build.props                exit=1    exit=1  NuGet.targets(178,5): error : Invalid framework identifier ''.
all but Directory.Packages.props             exit=1    exit=1  warning NU1604 (no lower bound) for each PackageReference; resolved Microsoft.NET.Test.Sdk 15.0.0,
                                                               xunit 1.7.0.1540, xunit.runner.visualstudio 0.99.2 (NU1701, .NETFramework);
                                                               "Failed to negotiate protocol, waiting for response timed out after 90 seconds." Test Run Aborted.
all but global.json                          exit=1    exit=1  Tools.csproj : error : Could not resolve SDK "Microsoft.Build.NoTargets". ...
                                                               The NuGetSdkResolver did not resolve this SDK because there was no version specified in the project or global.json.
all but nuget.config                         exit=0    exit=1  error NU1101: Unable to find package ProofHelper. No packages exist with this id in source(s): nuget.org

in-tree worker: sln + project folders only, copied to root/target/.csharp/mutation-workers/run-1/worker-0 (cold)
                                             exit=0    Passed! 1/1
```

Concrete list for a worker copy placed outside the project tree:

1. `*.sln` and each project folder (csproj + sources) without `bin/` and `obj/`: needed (baseline).
2. `Directory.Build.props`: needed whenever it sets properties the csproj files lack (here the TFM). Missing → restore error.
3. `Directory.Packages.props`: needed with central package management. Missing → no hard error, but NuGet resolves the lowest versions and the test run aborts after a 90 s host timeout. That is slow and looks like a test failure, so a mutant would count as killed.
4. `global.json`: needed when it carries `msbuild-sdks` (proven) or pins an SDK [INFERENCE: not testable here, the host has one SDK, so the `sdk` part alone changes nothing].
5. `nuget.config`: needed only on a cold cache when a package comes from a non-default feed. With a warm global cache restore never contacts the feed. When it is copied, the folders it names by relative path (here `localfeed/`) must be copied too, or restore fails with NU1301 on a cold cache.

For an in-tree worker (under `<root>/target/.csharp/...`, as D16 places it), MSBuild and NuGet walk up from the worker to the root and find all four root files there, so the copy with no root files passes.

**Verdict: PROVEN** (all four root files can change the result: `Directory.Build.props`, `Directory.Packages.props`, `global.json` always in this setup, `nuget.config` on a cold cache; plus any folder `nuget.config` names by a relative path).
Plan impact: MU-44's config list is right, but for a worker under `<root>/target/.csharp/` the copies are not needed for the root files (walk-up finds the originals); the plan should either rely on that and say so, or also copy the relative feed folders that a copied `nuget.config` names. `Directory.Build.targets` was not tested [INFERENCE: same walk-up import as `Directory.Build.props`].

---

# Round 2: Fable's "Still not proven" items 1-10 and "Not checked" items 11-12

Scripts and raw logs: `/tmp/csharp-proofs/p2/` (`i1.sh`, `i23.sh`, `i45.sh`, `cases.sh` with `i6.txt`/`i6b.txt`/`i7.txt`/`i7b.txt`/`i10.txt`, `i8.sh`, `i11.sh`; output `*.out`, per-case logs beside them). Same host and SDK as above (.NET SDK 9.0.321, VSTest 17.14.2, coverlet.collector 10.1.1, xunit 2.9.2). No repository file was changed; item 9 ran in a copy of the crate.

| # | Fable item | Verdict |
| --- | --- | --- |
| 12 | 1 `--results-directory` layout | PROVEN |
| 13 | 2 short window under CPM | PROVEN |
| 14 | 3 short window with an existing build / lock file (+ locked mode) | PROVEN (a, b); new finding (c) |
| 15 | 4 CS0219 under TWAE | PROVEN |
| 16 | 5 README advice `-p:TreatWarningsAsErrors=false` | PARTLY |
| 17 | 6 designation rule | PROVEN (code is CS8780) |
| 18 | 7 pattern mutants in switch arms | PROVEN (more non-compiling sites) |
| 19 | 8 linked worker | PROVEN (MU-44 layout); today's layout fails |
| 20 | 9 zero-test exit code | PROVEN |
| 21 | 10 type pairs | PROVEN |
| 22 | not checked: `Directory.Build.targets` in a worker | PROVEN |
| 23 | not checked: crapper LCOV reader (FN, SF) | PROVEN |

---

## 12. `--results-directory` layout with two test projects (Fable item 1)

Script `p2/i1.sh`, output `p2/i1.out`. Solution `d5/sol` (two test projects, see section 5).

```
$ cd d5/sol
$ dotnet test --collect "XPlat Code Coverage" --results-directory /tmp/csharp-proofs/r1/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov
exit=0
Passed!  - Failed:     0, Passed:     2, ... - Lib.TestsB.dll (net9.0)
Passed!  - Failed:     0, Passed:     2, ... - Lib.TestsA.dll (net9.0)
Attachments:
  /tmp/csharp-proofs/r1/raw/aa3d293d-bedf-45a2-84b7-e5950bf89664/coverage.info
  /tmp/csharp-proofs/r1/raw/29f880e5-d423-4a97-a855-26417e15fae7/coverage.info
$ find /tmp/csharp-proofs/r1/raw -name coverage.info
/tmp/csharp-proofs/r1/raw/29f880e5-d423-4a97-a855-26417e15fae7/coverage.info
/tmp/csharp-proofs/r1/raw/aa3d293d-bedf-45a2-84b7-e5950bf89664/coverage.info
files: 2    GUID folders: 2    (the tree holds nothing else)
== 29f880e5.../coverage.info   SF:/private/tmp/csharp-proofs/d5/sol/Lib/Calc.cs   DA:7,1 DA:10,0 DA:13,1 DA:15,0   (TestsA)
== aa3d293d.../coverage.info   SF:/private/tmp/csharp-proofs/d5/sol/Lib/Calc.cs   DA:7,0 DA:10,1 DA:13,0 DA:15,1   (TestsB)
$ find . -name coverage.info -newer p2/i1.sh       (new files below the test projects)
(none)
```

**Verdict: PROVEN.** With `--results-directory <dir>` both test projects write directly to `<dir>/<GUID>/coverage.info`: two files in two GUID folders, nothing below the projects' `TestResults/`. The path does not name the test project. Each file lists the shared `SF:` with complementary hits.
Plan consequence: C3 item 3 and the D5 merge stand as written: merge every `<report folder>/raw/*/coverage.info`. The merge must not depend on knowing which test project wrote a file.

---

## 13. Short window under central package management (Fable item 2)

Script `p2/i23.sh` (part "item 2"), output `p2/i23.out`. Fresh `git clone` of the committed `m6/cpm` layout (CPM, `Directory.Packages.props` at the root, `src/S.sln`, test project without coverlet, no `bin`/`obj`). `.gitignore` gained `.local/` and `*.log` in a commit, so the sandbox folder and logs stay out of `git status`.

```
$ dotnet add src/Lib.Tests/Lib.Tests.csproj package coverlet.collector         exit=0
info : PackageReference for package 'coverlet.collector' added to 'i2/src/Lib.Tests/Lib.Tests.csproj' and PackageVersion added to central package management file 'i2/Directory.Packages.props'.
$ git status --short
 M Directory.Packages.props
 M src/Lib.Tests/Lib.Tests.csproj
$ dotnet restore src/S.sln                                                       exit=0
coverlet in src/Lib.Tests/obj/project.assets.json: 38
$ git checkout -- .
$ git status --short
(clean)
$ dotnet test src/S.sln --no-restore --collect "XPlat Code Coverage" -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov
exit=0
  i2/src/Lib.Tests/TestResults/6d873068-099a-43c5-8b20-21ef14fd62e0/coverage.info
Passed!  - Failed:     0, Passed:     1, ... - Lib.Tests.dll (net9.0)
$ find . -name coverage.info
./src/Lib.Tests/TestResults/6d873068-099a-43c5-8b20-21ef14fd62e0/coverage.info
SF:/private/tmp/csharp-proofs/p2/sw/i2/src/Lib/M.cs
DA:2,1
$ git status --short
(clean)
```

**Verdict: PROVEN.** Under CPM the short window works: add, solution-wide restore, restore the bytes of both files, `dotnet test --no-restore`. `coverage.info` appears and the tree is clean before and after the test run.
Plan consequence: the short window of Fable's change 6 is valid in the CPM layout of C4. The snapshot must hold both `Directory.Packages.props` and the test csproj.

---

## 14. Short window with an existing build, a lock file, and locked mode (Fable item 3)

Script `p2/i23.sh` (parts 3a, 3b, 3c), output `p2/i23.out`. Each part is a fresh clone of `m6/cpm` as in section 13, then the same steps.

(a) `dotnet build src/S.sln` first (exit 0, `Build succeeded.`), then the steps:
```
$ dotnet add ... coverlet.collector   exit=0        git status:  M Directory.Packages.props   M src/Lib.Tests/Lib.Tests.csproj
$ dotnet restore src/S.sln            exit=0        coverlet in obj/project.assets.json: 38
$ git checkout -- .                                 git status: (clean)
$ dotnet test src/S.sln --no-restore --collect ... exit=0
./src/Lib.Tests/TestResults/25496039-2e60-4978-9fe1-eb0bd3e5293f/coverage.info   SF:.../i3a/src/Lib/M.cs DA:2,1
$ git status --short                                (clean)
```

(b) `<RestorePackagesWithLockFile>true</RestorePackagesWithLockFile>` in `Lib.Tests.csproj`, `dotnet restore` (exit 0), `packages.lock.json` committed (`git ls-files`: `src/Lib.Tests/packages.lock.json`, 0 coverlet mentions), `bin`/`obj` deleted, then the steps:
```
$ dotnet add ... coverlet.collector   exit=0
$ git status --short
 M Directory.Packages.props
 M src/Lib.Tests/Lib.Tests.csproj
 M src/Lib.Tests/packages.lock.json          <- the add rewrites the lock file too
$ dotnet restore src/S.sln            exit=0        coverlet in obj/project.assets.json: 38
$ git checkout -- .                                 git status: (clean)
$ dotnet test src/S.sln --no-restore --collect ... exit=0
./src/Lib.Tests/TestResults/c619708f-7bfd-40a0-8d81-7af6be67a112/coverage.info   SF:.../i3b/src/Lib/M.cs DA:2,1
$ git status --short                                (clean)
coverlet in packages.lock.json after the test: 0
```

(c) Extra: as (b) plus `<RestoreLockedMode>true</RestoreLockedMode>` (the usual CI setting):
```
$ dotnet add ... coverlet.collector   exit=1
error: NU1004: The package references have changed for net9.0. Lock file's package references: Microsoft.NET.Test.Sdk:[17.12.0, ), xunit:[2.9.2, ), xunit.runner.visualstudio:[2.8.2, ), project's package references: coverlet.collector:[10.1.1, ), ... The packages lock file is inconsistent with the project dependencies so restore can't be run in locked mode. Disable the RestoreLockedMode MSBuild property or pass an explicit --force-evaluate option to run restore to update the lock file.
error: Value cannot be null. (Parameter 'version')
$ git status --short                                (clean: the add changed no file)
$ dotnet restore src/S.sln            exit=0        coverlet in obj/project.assets.json: 0
$ dotnet test src/S.sln --no-restore --collect ... exit=0
Data collection : Could not find data collector 'XPlat Code Coverage'
Passed!  - Failed:     0, Passed:     1 ...
$ find . -name coverage.info                        (none)
```

**Verdict: PROVEN for (a) and (b).** A prior build does not break the short window. With a lock file the add also rewrites `packages.lock.json` (three changed files). Restoring all three bytes still gives `coverage.info` and a clean tree. (c) is a new finding: in locked mode `dotnet add package` fails with NU1004 (exit 1) and changes nothing. The coverage run then exits 0 with no `coverage.info`.
Plan consequence: the C4 snapshot must include `packages.lock.json` of each test project, not only the csproj and `Directory.Packages.props`. C4 must check the exit code of `dotnet add package` and report it (locked mode, NU1004). It must not go on to a run that silently writes no coverage. `--force-evaluate` / `-p:RestoreLockedMode=false` was not tried.

---

## 15. CS0219 under `TreatWarningsAsErrors` (Fable item 4)

Script `p2/i45.sh`, output `p2/i45.out`. `d7/bmut/C.cs` line 6: `string a = null; string b = "x"; string c = b; return c;` (the `b` mutant of `a ?? b`).

```
$ dotnet build d7/bmut/bmut.csproj --no-incremental -p:TreatWarningsAsErrors=true
exit=1
C.cs(6,16): error CS0219: The variable 'a' is assigned but its value is never used
    1 Error(s)    Build FAILED.
(control) $ dotnet build d7/bmut/bmut.csproj --no-incremental
exit=0
C.cs(6,16): warning CS0219: The variable 'a' is assigned but its value is never used
```

**Verdict: PROVEN.** Under TWAE the `b` mutant of `a ?? b` fails to build when `a` is a local constant-assigned and used nowhere else. The mutator counts any non-zero exit as killed (`tools/mutator/src/workers.rs` `outcome_of`), so this is a false kill.
Plan consequence: section 7 Risks can name CS0219 next to CS8794 without an [INFERENCE] mark.

---

## 16. The README advice `-p:TreatWarningsAsErrors=false` (Fable item 5)

Script `p2/i45.sh` and the extra runs in `p2/i5w.out`. `m5/mut3` has `<TreatWarningsAsErrors>true</TreatWarningsAsErrors>` and `x is > 0 or < 10`.

```
(control) $ dotnet build m5/mut3/mut3.csproj --no-incremental
exit=1   C.cs(4,47): error CS8794: An expression of type 'int' always matches the provided pattern.
$ dotnet build m5/mut3/mut3.csproj --no-incremental -p:TreatWarningsAsErrors=false
exit=0   C.cs(4,47): warning CS8794 ...   Build succeeded.

extra: project p2/i5w with <WarningsAsErrors>CS8794</WarningsAsErrors> (no TreatWarningsAsErrors), same C.cs
$ dotnet build p2/i5w/i5w.csproj --no-incremental                                   exit=1  error CS8794
$ dotnet build p2/i5w/i5w.csproj --no-incremental -p:TreatWarningsAsErrors=false    exit=1  error CS8794
$ dotnet build p2/i5w/i5w.csproj --no-incremental -p:TreatWarningsAsErrors=false -p:WarningsAsErrors=   exit=0  warning CS8794
$ dotnet build m5/mut3/mut3.csproj --no-incremental -p:TreatWarningsAsErrors=false -p:WarningsAsErrors= exit=0  warning CS8794
```

**Verdict: PARTLY.** The advice works for a project that sets `TreatWarningsAsErrors` (exit 0). It does not work for a project that lists codes in `<WarningsAsErrors>`: that still fails with `error CS8794`. Adding `-p:WarningsAsErrors=` (empty) fixes both cases.
Plan consequence: the README should tell the user to add `-p:TreatWarningsAsErrors=false -p:WarningsAsErrors=` to `--test-command`. Only the `dotnet build` form was run; the `dotnet test` form was not.

---

## 17. The designation rule of D8 (Fable item 6)

Script `p2/cases.sh` with `p2/i6.txt`, `p2/i6b.txt` and two inline cases, output `p2/i6.out`. Each case is the body of `public static bool F(int x, object? o)` in its own net9.0 project (Nullable enabled).

```
== d1: exit=1     return o is string s or int;
  C.cs(6,28): error CS8780: A variable may not be declared within a 'not' or 'or' pattern.
== d2: exit=1     return o is string s or int i;
  C.cs(6,28): error CS8780 ...   C.cs(6,37): error CS8780 ...
== d3orig: exit=0 return o is string s and { Length: > 0 };
== d3mut: exit=1  return o is string s or { Length: > 0 };
  C.cs(6,28): error CS8780 ...   C.cs(6,35): error CS0117: 'object' does not contain a definition for 'Length'
== d4orig: exit=0 return o is int i and > 0;
== d4mut: exit=1  return o is int i or > 0;                         error CS8780
== d5orig: exit=0 return o is (string s) and (string t);
== d5mut: exit=1  return o is (string s) or (string t);             error CS8780 (twice)
== d6orig: exit=0 return o is not string s;                         (a top-level `not` with a designation compiles)
== d6mut: exit=0  return o is string s;                             (delete-`not` mutant)
== d7: exit=1     return o is string { Length: var n } or int;      error CS8780 at (6,42), the nested `var n`
== d8: exit=0     return o is string _ or int;                      (a discard is not a designation)
== d9: exit=0     return o is int i and > 0 and < 9;
== d10mut: exit=1 return o is int i or > 0 and < 9;                 error CS8780
== d11mut: exit=1 return o is int i and > 0 or < 9;                 error CS8780 (designation in the left operand, one level down)
```

**Verdict: PROVEN, with a code and a scope.** An `or` with a designation on either side fails with **CS8780**. This holds when the designation is nested inside the side: a property subpattern `var n`, a parenthesized pattern, or an inner `and` (d7, d5, d11). A discard `_` is not a designation (d8 compiles). A designation under a top-level `not` compiles (d6orig), so the delete-`not` site is safe.
Plan consequence: D8 should cite CS8780. "One side holds a variable designation" must mean any `declaration_pattern`/`var_pattern` designation anywhere in the subtree of either operand, excluding the discard `_`. A check of the direct children only misses d7 and d11.

---

## 18. Pattern mutants in switch arms and switch statements (Fable item 7)

Script `p2/cases.sh` with `p2/i7.txt` and `p2/i7b.txt`, output `p2/i7.out`. Each case is the body of `public static int F(int x)`. "(TWAE) exit" is a rebuild with `-p:TreatWarningsAsErrors=true`, run only when the default build warned. The mutator's comparison flips are the boundary flips `>`↔`>=`, `<`↔`<=` (`tools/mutator/src/sites.rs:17-20`), and number literals change too (`sites.rs:879`: `0` → `1`).

```
first arm flipped, `_` follows: all compile, no diagnostic
== s1orig  exit=0  x switch { > 0 => 1, _ => 0 }
== s1lte   exit=0  x switch { <= 0 => 1, _ => 0 }
== s1gte   exit=0  x switch { >= 0 => 1, _ => 0 }
== s2orig  exit=0  x switch { > 0 and < 10 => 1, _ => 0 }
== s2lte   exit=0  x switch { > 0 and <= 10 => 1, _ => 0 }
== s2gt    exit=0  x switch { <= 0 and < 10 => 1, _ => 0 }
== b7mut   exit=0  x switch { >= 0 and < 10 => 1, _ => 0 }

`and` -> `or` in an arm: the arm always matches, so `_` is unreachable
== s2or    exit=1  x switch { > 0 or < 10 => 1, _ => 0 }       C.cs(6,45): error CS8510: The pattern is unreachable. It has already been handled by a previous arm of the switch expression or it is impossible to match.
   (compare b8mut: `x is > 0 or < 10 ? 1 : 0` -> warning CS8794 only, exit 0; TWAE exit=1)

`or` -> `and` of two constants in an arm
== s8orig  exit=0  x switch { 1 or 2 => 1, _ => 0 }
== s8mut   exit=1  x switch { 1 and 2 => 1, _ => 0 }           error CS8510 (not CS8518 as in an `is` expression)

a mutated arm subsumes a later arm (boundary flips and literal changes)
== b1orig  exit=0  x switch { > 5 => 2, 5 => 1, _ => 0 }
== b1mut   exit=1  x switch { >= 5 => 2, 5 => 1, _ => 0 }      error CS8510
== b2orig  exit=0  x switch { < 0 => -1, 0 => 0, _ => 1 }
== b2mut   exit=1  x switch { <= 0 => -1, 0 => 0, _ => 1 }     error CS8510
== b3orig  exit=0  x switch { 0 => 10, 1 => 11, _ => 12 }
== b3mut   exit=1  x switch { 1 => 10, 1 => 11, _ => 12 }      error CS8510   (literal 0 -> 1)
== s4orig  exit=0  x switch { > 5 => 2, > 0 => 1, _ => 0 }
== s4gte   exit=0  x switch { >= 5 => 2, > 0 => 1, _ => 0 }    (boundary flip, still compiles)
== s4mut   exit=1  x switch { > 0 => 2, > 0 => 1, _ => 0 }     error CS8510   (`> 5` -> `> 0`, as requested; not a mutator flip)
== s5orig  exit=0  x switch { < 0 => -1, > 5 => 2, _ => 0 }
== s5mut   exit=1  x switch { >= 0 => -1, > 5 => 2, _ => 0 }   error CS8510   (`<` -> `>=`, not a mutator flip)
== s3given exit=1  x switch { > 0 => 1, > 5 => 2, _ => 0 }     error CS8510: the requested ORIGINAL does not compile
== s3givenmut exit=1 x switch { >= 0 => 1, > 5 => 2, _ => 0 }  error CS8510

exhaustive switch without `_`: a flip opens a gap
== s6orig  exit=0  x switch { > 0 => 1, <= 0 => 0 }
== s6mut2  exit=0  x switch { > 0 => 1, < 0 => 0 }             warning CS8509: ... not exhaustive ... the pattern '0' is not covered.   (TWAE) exit=1
== b6mut   (same text as s6mut2)                                 warning CS8509   (TWAE) exit=1
== s6mut   exit=0  x switch { < 0 => 1, <= 0 => 0 }            warning CS8509 ('1' not covered)   (TWAE) exit=1

switch statements
== s7orig  exit=0  switch (x) { case > 5: return 2; case > 0: return 1; default: return 0; }
== s7mut2  exit=1  switch (x) { case >= 0: ... case > 0: ... }  C.cs(6,48): error CS8120: The switch case is unreachable. It has already been handled by a previous case or it is impossible to match.
== s7mut   exit=1  switch (x) { case > 0: ... case > 0: ... }   error CS8120
== b5orig  exit=0  switch (x) { case > 5: return 2; case 5: return 1; default: return 0; }
== b5mut   exit=1  switch (x) { case >= 5: return 2; case 5: ... }  error CS8120
== b4orig  exit=0  switch (x) { case 0: return 10; case 1: return 11; default: return 12; }
== b4mut   exit=1  switch (x) { case 1: return 10; case 1: ... }    C.cs(6,41): error CS0152: The switch statement contains multiple cases with the label value '1'
```

**Verdict: PROVEN: switch arms add non-compiling sites.** Boundary flips and literal changes in a switch arm or `case` label fail to compile when the mutated pattern subsumes a later arm. The codes are CS8510 for a switch expression, and CS8120 or CS0152 for a switch statement. An `and` → `or` that makes an arm always true fails with CS8510 at once. In an `is` expression it is only warning CS8794. `or` → `and` of constants in an arm gives CS8510, not CS8518. A flip in an exhaustive switch without `_` gives warning CS8509, which is an error under TWAE. A flipped arm with a later `_` and no later overlapping arm compiles. The CS8120 that the plan names is the switch-statement code; it is never the code for an `is` pattern.
Plan consequence: these sites are context dependent (later arms), so a syntactic skip rule cannot catch them all. D8 and the Risks should name CS8510, CS8120, CS0152 and CS8509 (TWAE). The owner must pick one: report a compile failure as a separate status, or accept these as kills. As things stand, `outcome_of` counts them as killed. The requested example `{ > 0 => 1, > 5 => 2, _ => 0 }` cannot be an original: it is CS8510 itself.

---

## 19. Linked worker (Fable item 8, plan line 189)

Script `p2/i8.sh`, output `p2/i8.out`, logs `p2/i8A-*.log`, `p2/i8B-*.log`.

What `tools/mutator/src/workers.rs` does today (read at lines 30-81, 180-237, 384-437, 556):
- `build_worker` (`:422-437`): `copy_configs` (`:194-202`) copies the CONFIGS names (`:57-81`, none for C#) from the root. `link_children(worker, root, &[first])` (`:204-218`) links every root entry except SKIP_LINK (`:32-50`, includes `target`) and the first segment of the mutated path. `overlay` (`:409-420`) makes each directory on the mutated path real and links all its other entries, then writes the mutated file as a real file. `copy_importer` (`:387-406`) adds real copies of JS/TS importers only. `outcome_of` (`:556`) counts any non-zero exit as killed.
- `link_to` (`:180-185`) makes a symlink to the canonical target path. `bin`, `obj`, `TestResults` are not in SKIP_LINK, so today they are linked.

Variant A mirrors today's rules plus MU-44 items 1-3 of the plan:
- Mirrored: SKIP_LINK at the root, canonical symlinks for every other entry, a real directory on the mutated path, the real mutated file, and the worker under `target/.csharp/mutation-workers/run-1/worker-0` (D16).
- MU-44 parts: each folder with a `*.csproj` is real. The csproj files and `Sol.sln` are copied. `bin`, `obj`, `TestResults` are not linked. Real empty `bin/` and `obj/` are made.
- Not mirrored: `copy_importer` and the import closures (JS/TS only), and the CONFIGS copies (no C# names).
The mutant is `Calc.cs` line 10 `return 0;` → `return 1;` (literal `0` → `1`), which `Lib.TestsB.BTests.Zero` (`Shared(0) == 0`) kills.

```
######## A: MU-44 worker at d5/sol/target/.csharp/mutation-workers/run-1/worker-0
  copy Sol.sln | link .local, test.log | skip target
  real Lib/ (real empty bin/ obj/): copy Lib/Lib.csproj, link Lib/.local, skip Lib/bin Lib/obj
  real Lib.TestsA/, Lib.TestsB/: copy *.csproj, link ATests.cs / BTests.cs / .local, skip bin obj TestResults
  real Lib/Calc.cs (mutated)
$ find worker -maxdepth 2   (l=link f=file d=dir)
l ./.local  d ./Lib  f ./Lib/Calc.cs  f ./Lib/Lib.csproj  d ./Lib/bin  d ./Lib/obj
d ./Lib.TestsA  l ./Lib.TestsA/ATests.cs  f ./Lib.TestsA/Lib.TestsA.csproj  d ./Lib.TestsA/bin  d ./Lib.TestsA/obj
d ./Lib.TestsB  l ./Lib.TestsB/BTests.cs  f ./Lib.TestsB/Lib.TestsB.csproj  d ./Lib.TestsB/bin  d ./Lib.TestsB/obj
f ./Sol.sln  l ./test.log
$ cd <worker> && dotnet test Sol.sln
exit=1
[xUnit.net 00:00:00.08]     Lib.TestsB.BTests.Zero [FAIL]
   Assert.Equal() Failure: Values differ
Expected: 0
Actual:   1
Failed!  - Failed:     1, Passed:     1, Skipped:     0, Total:     2 - Lib.TestsB.dll (net9.0)
Passed!  - Failed:     0, Passed:     2, Skipped:     0, Total:     2 - Lib.TestsA.dll (net9.0)
worker Lib/bin is a real directory; root Lib/bin/Debug/net9.0/Lib.dll mtime unchanged (22:40);
root Lib.TestsA/obj/project.assets.json mentions target/.csharp: 0
(control) same worker with the original bytes of Calc.cs: dotnet test Sol.sln   exit=0   Passed! 2/2, Passed! 2/2
$ cd d5/sol && dotnet build          (built worker still present)   exit=0   Build succeeded. 0 Error(s)
$ cd d5/sol && dotnet test                                           exit=0   Passed! 2/2 (TestsA), Passed! 2/2 (TestsB)

######## B: today's rules unchanged (no MU-44), on a built copy p2/solB of d5/sol, worker at target/mutation-workers/run-1/worker-0
  link .local, Lib.TestsA, Lib.TestsB, Sol.sln, test.log (whole test-project folders are links)
  link Lib/.local, Lib/Lib.csproj, Lib/bin, Lib/obj; real Lib/Calc.cs (mutated)
$ cd <worker> && dotnet test Sol.sln
exit=1
  Restored .../worker-0/Lib/Lib.csproj ... Restored .../worker-0/Lib.TestsB/Lib.TestsB.csproj ... Restored .../worker-0/Lib.TestsA/Lib.TestsA.csproj
  An exception occurred while invoking executor 'executor://xunit/VsTestRunner2/netcoreapp': Could not load file or assembly 'xunit.abstractions, Version=2.0.0.0, ...'. The system cannot find the file specified.   (both test projects; no test ran)
root Lib.TestsB/obj/project.assets.json changed by the worker run: yes (5 mentions of mutation-workers)
$ cd p2/solB && dotnet build   exit=0
```

**Verdict: PROVEN for the MU-44 layout.** A worker of links (sources, `.local`, `test.log`) with real project folders, copied csproj/sln files, real `bin`/`obj` and one real mutated file builds. Its test fails on the mutant and passes on the original bytes. The root build and tests still pass, and the root `bin`/`obj` are untouched. MSBuild compiles symlinked `.cs` files and resolves `../Lib/Lib.csproj` to the worker's real `Lib/`.
Today's layout without MU-44 (B) fails: the linked test-project folders and `Lib/bin`/`Lib/obj` make the worker restore rewrite the root's `obj/project.assets.json`, and the run crashes before any test. That exit 1 counts as a kill whatever the mutant is [INFERENCE: no control run with the original bytes in B].
Plan consequence: line 189 and MU-44 items 1-3 hold. MU-44 is required, not an optimisation. The test `mu_44_csharp_test_project_has_its_own_obj_and_bin` covers the B failure.

---

## 20. Zero-test exit code of `cargo test` (Fable item 9)

The repo crate has only a release build in `target/`, so the crate was copied (rsync without `target`, `.metrics`, `parity/.work`) to `/tmp/csharp-proofs/crapper-copy`. Log `p2/i9.log`.

```
$ cd /tmp/csharp-proofs/crapper-copy && cargo test zzz_no_such_test; echo $?
   Compiling crapper v0.1.0 (/private/tmp/csharp-proofs/crapper-copy)
    Finished `test` profile [unoptimized + debuginfo] target(s) in 8.96s
     Running unittests src/lib.rs ...       running 0 tests   test result: ok. 0 passed; 0 failed; 0 ignored; 0 measured; 403 filtered out
     Running unittests src/main.rs ...      running 0 tests   test result: ok. 0 passed; ... 0 filtered out
     Running tests/cli.rs ...               running 0 tests   test result: ok. 0 passed; ... 62 filtered out
     ... (11 test binaries in all, each "running 0 tests" / "test result: ok. 0 passed")
0
```

**Verdict: PROVEN.** A filter that matches no test exits 0, with 11 `test result: ok. 0 passed` lines.
Plan consequence: an exit criterion `cargo test csharp` alone proves nothing. Keep the `grep 'fn …'` lines (finding m4), or check that the output has a `test result: ok. N passed` with N > 0.

---

## 21. Type pairs for `or` → `and` (Fable item 10)

Script `p2/cases.sh` with `p2/i10.txt`, output `p2/i10.out`. Body of `public static bool F(int x, object? o)`.

```
== t1: exit=0  o is System.IO.Stream and System.IDisposable        (class + interface it implements)
== t2: exit=1  o is string and System.IDisposable                  error CS8121: An expression of type 'string' cannot be handled by a pattern of type 'IDisposable'.
== t3: exit=0  o is System.IDisposable and System.IComparable      (two interfaces)
== t4: exit=1  o is string and System.IO.Stream                    error CS8121: ... 'string' ... 'Stream'.
== t5: exit=1  o is System.IO.Stream and System.Exception          error CS8121: ... 'Stream' ... 'Exception'.   (two unrelated non-sealed classes)
== t6: exit=0  o is System.IO.Stream and System.IComparable        (non-sealed class + unrelated interface)
== t7: exit=0  o is string and System.IComparable                  (sealed class + interface it implements)
== t8: exit=0  o is int and System.IComparable                     (struct + interface it implements)
== t9: exit=1  o is int and System.IDisposable                     error CS8121: ... 'int' ... 'IDisposable'.
```

**Verdict: PROVEN.** No diagnostic (exit 0): 5 of 9 pairs, all with an interface on the right side that the left type implements or may implement. CS8121: 4 of 9 pairs. These are a sealed type or struct with an interface it does not implement (t2, t9), and two classes where neither derives from the other (t4, t5).
Plan consequence: whether a pair compiles depends on type facts (sealed, struct, implemented interfaces) that a tree-sitter tool cannot see. A syntactic "two type patterns" skip loses the 5 valid mutants here. Keeping all type pairs gives CS8121 compile-fail kills for the other 4. This is an owner choice; the data does not favor a syntactic middle rule.

---

## 22. `Directory.Build.targets` at the root and a worker under `target/.csharp` (not-checked item)

Script `p2/i11.sh`, output `p2/i11.out`. `p2/sol11` is a copy of `d5/sol` with the section-19 worker (MU-44 layout, no `Directory.Build.targets` in it) and `bin`/`obj`/`TestResults` removed. A root `Directory.Build.targets` was added:
```xml
<Project>
  <Target Name="RequireProofProp" BeforeTargets="Build" Condition="'$(ProofProp)' != 'yes'">
    <Error Text="ProofProp missing (root Directory.Build.targets at $(MSBuildThisFileDirectory))" />
  </Target>
</Project>
```
```
== 1 root:   dotnet build Sol.sln                    exit=1  <root>/Directory.Build.targets(3,5): error : ProofProp missing (root Directory.Build.targets at <root>/)
== 2 root:   dotnet build Sol.sln -p:ProofProp=yes   exit=0  Build succeeded.
== 3 worker: dotnet build Sol.sln                    exit=1  <root>/Directory.Build.targets(3,5): error : ProofProp missing (root Directory.Build.targets at <root>/)
== 4 worker: dotnet build Sol.sln -p:ProofProp=yes   exit=0  Build succeeded.
== 5 worker with its own copy (MU-44 item 2):        exit=1  <root>/target/.csharp/mutation-workers/run-1/worker-0/Directory.Build.targets(3,5): error : ProofProp missing (worker copy of Directory.Build.targets at <root>/target/.csharp/mutation-workers/run-1/worker-0/)
```

**Verdict: PROVEN.** A worker under `<root>/target/.csharp/` imports the root `Directory.Build.targets` by walk-up (case 3). A copy in the worker replaces it, because MSBuild imports only the nearest file (case 5). With the copy, `$(MSBuildThisFileDirectory)` is the worker folder.
Plan consequence: section 11's [INFERENCE] on `Directory.Build.targets` is settled. MU-44 item 2's copy is optional for an in-tree worker. If it is kept, paths relative to `$(MSBuildThisFileDirectory)` resolve inside the worker, where they work only because the other root entries are linked.

---

## 23. crapper's LCOV reader: `FN` lines and `SF` matching (not-checked item)

Code (repo `tools/crapper/src/coverage/`, read only):
- `formats.rs:118-138` `parse_lcov`: an `SF:` line starts a record keyed by the raw `SF` text (`:124-129`), and `end_of_record` stores it. Every other line goes to `read_lcov_line`.
- `formats.rs:146-155` `read_lcov_line` reads only `DA:` (`:147`) and `BRDA:` (`:150`). `FN`, `FNDA`, `FNF`, `FNH`, `LF`, `LH` match neither branch and are ignored.
- `formats.rs:140-144` plus `paths.rs:26-31` (`Keyed::insert`): a second record with the same `SF` key replaces the first, and `mod.rs:153-158` does the same across files. This is the last-wins that D5's merge works around.
- `mod.rs:123` (`--coverage-report`) and `mod.rs:139-146` (discovery in `target/coverage`, `coverage`) accept only files named `lcov.info`, never `coverage.info`. So the C3 merge must write `lcov.info`, as C3 item 4 says.
- `SF` matching, `paths.rs:184-227`:
  - `select_index` normalizes each key (`:201`, via `normalize_path` `:63-68`: URL-decode, `\`→`/`, strip `./` and leading `/`).
  - It compares the key with `candidates(source)` (`:108-122`): the relative path, the absolute path from `resolve` (`:144-166`, which canonicalizes the longest existing prefix at `:156`, so `/tmp/...` becomes `/private/tmp/...`), and the `src/`-stripped forms.
  - It tries an exact match first (`exact_index` `:220-227`), then a unique shortest key that ends with the source segments (`forward_matches` `:229-`), then a reverse suffix match.

Run check (TypeScript stand-in, because crapper has no C# yet). `p2/c12/src/app.ts` holds `f` on lines 1-6. Each `lcov.info` has `DA:1,1 DA:2,1 DA:3,1 DA:5,0` with the `SF`/`FN` lines below. Command: `crapper --root /tmp/csharp-proofs/p2/c12 --coverage-report cov/<v>/lcov.info src` from `/tmp/csharp-proofs/p2/c12` (debug binary of `crapper-copy`). Output `p2/i12.out`.
```
== a:  SF:/private/tmp/csharp-proofs/p2/c12/src/app.ts  FN:1,f FNDA:1,f                 f  app  2  75.0%  2.1
== b:  SF:/private/tmp/csharp-proofs/p2/c12/src/app.ts  FN:40,zzz FNDA:0,zzz FNF:9 FNH:0  f  app  2  75.0%  2.1
== b2: SF:/private/tmp/csharp-proofs/p2/c12/src/app.ts  (no FN lines)                     f  app  2  75.0%  2.1
== c:  SF:/tmp/csharp-proofs/p2/c12/src/app.ts          FN:1,f                            f  app  2  75.0%  2.1
== d:  SF:src/app.ts                                    FN:1,f                            f  app  2  75.0%  2.1
== e:  SF:/private/tmp/other/place/src/app.ts           FN:1,f                            f  app  2  75.0%  2.1   <- a path in another tree matches by suffix
== f:  SF:/private/tmp/csharp-proofs/p2/c12/src/other.ts FN:1,f                           f  app  2   0.0%  6.0   <- no matching record
(all exit=0)
```

**Verdict: PROVEN.** crapper ignores `FN*` lines; wrong or missing `FN` data does not change the result (a, b, b2). An `SF` path matches whether it is resolved (`/private/tmp`), unresolved (`/tmp`) or relative. A path from another tree matches too, if its tail is `src/app.ts` and no other key fits better (e).
Plan consequence: coverlet's resolved `/private/tmp/...` `SF` paths need no extra canonicalization in crapper; Fable's change 8 can say that for crapper. The mutator reads `DA` by its own code (`tools/mutator/src/coverage.rs:343-357`, not re-read here), so its path match is not covered by this check. The C3 merge must write `lcov.info`; crapper does not read `coverage.info`.

Cleanup: `dotnet build-server shutdown` ran (compiler and MSBuild servers shut down). Leftover `/tmp/dotnet` MSBuild worker nodes (`/nodeReuse:true`) were stopped with `pkill`, and no `/tmp/dotnet` process is left. The section-19 worker stays at `d5/sol/target/.csharp/mutation-workers/run-1/worker-0`, and `/tmp/csharp-proofs/r1/raw` stays as evidence.

# Round 3 (orchestrator runs for plan questions Q6 to Q9)

## 24. Q6: solution path, `--no-restore`, and `--results-directory` together

```
$ source /tmp/dn-env.sh; cd /tmp/csharp-proofs/d5/sol; rm -rf /tmp/q6
$ dotnet restore Sol.sln
  All projects are up-to-date for restore.
$ dotnet test Sol.sln --no-restore --collect "XPlat Code Coverage" --results-directory /tmp/q6/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov
Passed!  - Failed:     0, Passed:     2, Skipped:     0, Total:     2 ... - Lib.TestsA.dll (net9.0)
Passed!  ... - Lib.TestsB.dll (net9.0)
$ find /tmp/q6/raw -name coverage.info
eb44240f-9fa2-4122-b5aa-ad8b8a6efaad/coverage.info
f131f2a8-67a5-4d7c-9c8e-d6f0dc083fe7/coverage.info
```

**Verdict: PROVEN.** The full command of C3 writes one `coverage.info` for each test project, each in its own GUID folder directly under `raw`. Plan consequence: C3 item 3 and the D5 merge stand as written.

## 25. Q7: `dotnet test` with two solution files, and with no project

```
$ mkdir -p /tmp/q7/two /tmp/q7/none; cd /tmp/q7/two; dotnet new sln -n A; dotnet new sln -n B
$ dotnet test > two.log 2>&1; echo "two: exit=$?"
two: exit=1
MSBUILD : error MSB1011: Specify which project or solution file to use because this folder contains more than one project or solution file.
$ cd /tmp/q7/none; dotnet test; echo "none: exit=$?"
MSBUILD : error MSB1003: Specify a project or solution file. The current working directory does not contain a project or solution file.
none: exit=1
```

(A first try piped through `tail` and printed the exit of `tail`; the run above records the exit of `dotnet test` itself.)

**Verdict: PROVEN.** Both cases exit 1 before any test runs. Plan consequence: M4 keeps plain `dotnet test`. The baseline fails with the mutator baseline message, and the README names MSB1011 and MSB1003 and tells the user to pass `--test-command "dotnet test <path>.sln"`.

## 26. Q9: the warnings-as-errors advice in the `dotnet test` form

`m5/mut3` is a class library with no test project, and `dotnet test` on it only restores, so it proves nothing. This run uses a real xunit project, `q9/T`, with `<TreatWarningsAsErrors>true</TreatWarningsAsErrors>` and the mutant `x is > 0 or < 10` (CS8794).

```
$ cd /tmp/csharp-proofs/q9/T
$ dotnet test; echo "control (TWAE) exit=$?"
error CS8794
control (TWAE) exit=1
$ dotnet test -p:TreatWarningsAsErrors=false -p:WarningsAsErrors=; echo "advice exit=$?"
warning CS8794
Passed!  - Failed:     0, Passed:     2, Skipped:     0, Total:     2
advice exit=0
```

**Verdict: PROVEN.** The advice works in the `dotnet test` form. Plan consequence: the README and the skill give it as `--test-command "dotnet test -p:TreatWarningsAsErrors=false -p:WarningsAsErrors="`.

## 27. Q8: `#if` / `#else` in a method, parse tree and coverage

Parse with tree-sitter 0.27.2 and tree-sitter-c-sharp 0.24.0 (`tsload`, `cargo run -q --release -- /tmp/csharp-proofs/q8.cs`):

```
== /tmp/csharp-proofs/q8.cs has_error=false
(... body: (block (preproc_if condition: (identifier) (if_statement condition: (binary_expression ...) consequence: (return_statement ...)) alternative: (preproc_else (if_statement condition: (binary_expression ...) consequence: (return_statement ...)))) (return_statement (integer_literal))) ...)
```

Coverage (`q8cov`, Debug build, so `DEBUG` is defined and the `#else` branch is not compiled):

```
     6	#if DEBUG
     7	        if (x > 0) return 1;
     8	#else
     9	        if (x < 0) return 2;
    10	#endif
    11	        return 0;
DA:5,1
DA:7,2
DA:11,0
DA:12,1
```

**Verdict: PROVEN.** Both branches are real `if_statement` nodes in the tree, under `preproc_if` and `preproc_else`, with no error. A decision walk over the method counts both branches, so `F` has complexity 3. The branch that the build does not compile gets no `DA` line (line 9), so a mutation site there is uncovered. Plan consequence: crapper counts the decisions of every branch (new deviation D17). For mutator, the owner chooses how such sites count (Q10).

# Round 4: Fable's final review, M2, M3, and "Missing raw logs"

All raw logs of this round are under `/tmp/csharp-proofs/r4/`. Each section names its script and log.

## 28. `.slnx`: restore, coverage, and MSB1011 (M2, C3 item 2, M4 item 2, M5 item 2)

Script `r4/i1/run.sh`, log `r4/i1/run.log`. SDK 9.0.321 has the flag (`dotnet new sln --help`: `-f, --format <sln|slnx>`), so no file was written by hand.

```
$ dotnet new sln --format slnx -n X                         new sln exit=0
$ dotnet new classlib -n Lib -o Lib; dotnet new xunit -n Lib.Tests -o Lib.Tests; dotnet add ... reference; dotnet sln X.slnx add Lib/Lib.csproj Lib.Tests/Lib.Tests.csproj   (all exit=0)
$ cat X.slnx
<Solution>
  <Project Path="Lib.Tests/Lib.Tests.csproj" />
  <Project Path="Lib/Lib.csproj" />
</Solution>
$ dotnet restore X.slnx                                     restore exit=0
$ dotnet test X.slnx --no-restore --collect "XPlat Code Coverage" --results-directory r/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov
Passed!  - Failed:     0, Passed:     1, Skipped:     0, Total:     1 - Lib.Tests.dll (net9.0)
test exit=0
$ find r/raw -name coverage.info
r/raw/9471a50e-e560-4321-9e6c-1d8df49309d0/coverage.info
SF:/private/tmp/csharp-proofs/r4/i1/s/Lib/Class1.cs
DA:2,4
BRDA:2,7,0,1
BRDA:2,7,1,0
$ cd s && dotnet test        (plain, the folder holds one X.slnx only; log r4/i1/plain-slnx.log)
Passed!  ... Total: 1 - Lib.Tests.dll (net9.0)      exit=0
$ cd mixed && ls             Lib  Lib.Tests  X.slnx  Y.sln
$ dotnet test > plain.log 2>&1; echo $?                     (log r4/i1/mixed/plain.log)
MSBUILD : error MSB1011: Specify which project or solution file to use because this folder contains more than one project or solution file.
mixed plain dotnet test exit=1
```

**Verdict: PROVEN.** On SDK 9.0.321, `dotnet restore X.slnx` and the full C3 command with `X.slnx` work, and coverlet writes one `coverage.info` in a GUID folder under `raw`. Plain `dotnet test` picks up a lone `.slnx`. One `.sln` and one `.slnx` in one folder give MSB1011, exit 1, as two `.sln` files do (§25).
Plan consequence: keep `.slnx` in C3 item 2, M4 item 2 and M5 item 2, and cite §28. The "two or more solution files" rule of C3 item 2 must count `.sln` and `.slnx` together.

## 29. `a ?? throw ...`: the `b` mutant (M2, D7, M3 item 4)

Script `r4/i2/run.sh`, output `r4/i2/out.txt`, one log per case `r4/i2/<case>.log`. Each line is a member of `public static class C` in its own net9.0 project (Nullable disabled). `a` is a parameter, so no CS0219.

```
== decl_orig: exit=0  string c = a ?? throw new System.ArgumentNullException(); return c;
== decl_mut:  exit=1  string c = throw new System.ArgumentNullException(); return c;
C.cs(4,51): error CS8115: A throw expression is not allowed in this context.
== ret_orig:  exit=0  return a ?? throw new ...;
== ret_mut:   exit=1  return throw new ...;                       error CS8115
== arg_orig:  exit=0  return G(a ?? throw new ...);
== arg_mut:   exit=1  return G(throw new ...);                    error CS8115
== asg_orig:  exit=0  _s = a ?? throw new ...;
== asg_mut:   exit=1  _s = throw new ...;                         error CS8115
== body_orig: exit=0  public static string F(string a) => a ?? throw new ...;
== body_mut:  exit=0  public static string F(string a) => throw new ...;
== lam_orig:  exit=0  Func<string,string> F = a => a ?? throw new ...;
== lam_mut:   exit=0  Func<string,string> F = a => throw new ...;
```

Control: the `b` mutant of a plain `a ?? b` compiles (§7, `bmut` exit=0).

**Verdict: PARTLY.** In a declaration, a `return`, an argument and an assignment, the mutant `throw ...` fails with CS8115. A mutant that does not compile counts as killed (MU-15), so such a site is a sure false kill. As the whole body of an expression-bodied member or of a lambda, `throw ...` is legal and the mutant compiles and runs.
Plan consequence: D7 and M3 item 4 give the reason "the mutant is CS8115 (EVIDENCE §29), a sure false kill". The plan keeps "no site" for every `throw` right side as a simple rule and says that it also drops the legal mutant in an `arrow_expression_clause` or a lambda body. The other choice is to keep the site when the `binary_expression` is the direct body of an `arrow_expression_clause` or a `lambda_expression`.

## 30. C4 item 1: collector in `Directory.Build.props`, and the test-project marker (M2)

Scripts `r4/i3/run.sh` (log `run.log`), `r4/i3/run-b2.sh` (log `run-b2.log`), MSTest.Sdk coverage log `r4/i3/mssdk-cov.log`.

(a) Collector only in `Directory.Build.props` beside `S.sln`:

```
$ grep -c coverlet Lib.Tests/Lib.Tests.csproj
0
$ cat Directory.Build.props
<Project>
  <ItemGroup>
    <PackageReference Include="coverlet.collector" Version="6.0.2" />
  </ItemGroup>
</Project>
$ dotnet restore S.sln                     restore exit=0
$ grep -o '"coverlet.collector/[0-9.]*"' Lib.Tests/obj/project.assets.json Lib/obj/project.assets.json
"coverlet.collector/6.0.2"   (both projects)
$ dotnet test S.sln --no-restore --collect "XPlat Code Coverage" --results-directory .../a/raw -- ...Format=lcov
Passed!  - Failed: 0, Passed: 1 ... - Lib.Tests.dll (net9.0)       test exit=0
$ find raw -name coverage.info
raw/1bed9b6a-5d1c-4c3a-a71a-f008058f08b5/coverage.info
```

(b) The test templates of SDK 9.0.321:

```
dotnet new xunit   -> <Project Sdk="Microsoft.NET.Sdk">, line 12 Microsoft.NET.Test.Sdk 17.12.0, coverlet.collector 6.0.2
dotnet new nunit   -> <Project Sdk="Microsoft.NET.Sdk">, line 13 Microsoft.NET.Test.Sdk 17.12.0, coverlet.collector 6.0.2
dotnet new mstest  -> <Project Sdk="Microsoft.NET.Sdk">, line 11 Microsoft.NET.Test.Sdk 17.12.0, MSTest 3.6.4, NO coverlet.collector
dotnet new mstest --sdk ->
<Project Sdk="MSTest.Sdk/3.6.4">
  <PropertyGroup> <TargetFramework>net9.0</TargetFramework> ... <UseVSTest>true</UseVSTest> </PropertyGroup>
</Project>
$ grep -c Microsoft.NET.Test.Sdk Tmssdk/Tmssdk.csproj     0
$ cd Tmssdk && dotnet test                                exit=0   Passed! ... Total: 1 - Tmssdk.dll
$ grep -o '"Microsoft.NET.Test.Sdk/[0-9.]*"' obj/project.assets.json      "Microsoft.NET.Test.Sdk/17.11.1"
$ dotnet test --no-restore --collect "XPlat Code Coverage" --results-directory .../Tmssdk/raw -- ...Format=lcov     exit=0
Data collection : Unable to find a datacollector with friendly name 'XPlat Code Coverage'.
Data collection : Could not find data collector 'XPlat Code Coverage'
Passed! ... Total: 1 - Tmssdk.dll        (raw/<guid>/ holds no coverage.info)
```

(c) A classlib without `Microsoft.NET.Test.Sdk` (`r4/i3/c/test.log`), as §26 noted for `m5/mut3`:

```
$ dotnet new classlib -n L -o . && dotnet test
  Determining projects to restore...
  All projects are up-to-date for restore.
classlib dotnet test exit=0          (no test run, no "Passed!" line)
```

**Verdict: PARTLY.** (a) PROVEN: an unconditional `PackageReference` to `coverlet.collector` in `Directory.Build.props` reaches the test project and coverlet writes `coverage.info`. It also reaches every other project below that folder (`Lib` here). (b) The xunit, nunit and mstest templates all name `Microsoft.NET.Test.Sdk` in the project file. The `mstest --sdk` template (`Sdk="MSTest.Sdk/3.6.4"`) does not: it runs tests and pulls `Microsoft.NET.Test.Sdk` in through the SDK, but its project text has neither that name nor `coverlet.collector`, and the coverage run finds no collector and writes no `coverage.info`, exit 0. The plain mstest template has no collector. (c) A project without the test SDK runs no test and exits 0.
Plan consequence: C4 item 1 cites §30. It must also treat `Sdk="MSTest.Sdk` in the `<Project>` element as a test-project marker, or state that an MSTest.Sdk project is not found and then gets the C3 item 6 warning "wrote no coverage.info". [INFERENCE: not run] Whether `dotnet add package coverlet.collector` makes an MSTest.Sdk project write coverage is not checked here.

## 31. BRDA with `-` (M2, C3 item 4)

All `coverage.info` files under /tmp/csharp-proofs (11 earlier files and the round-4 ones):

```
$ for f in $(find . -name coverage.info); do echo "$f BRDA=$(grep -c '^BRDA:' $f) dash=$(grep -c '^BRDA:.*,-$' $f)"; done
./q8cov/raw/.../coverage.info BRDA=2 dash=0
./r1/raw/... (two files)       BRDA=2 dash=0
./d5/sol/Lib.TestsA|B/...       BRDA=2 dash=0
./m3/Lits.Tests/...             BRDA=2 dash=0
./p2/sw/*, ./d6/*               BRDA=0 dash=0
./r4/i1, ./r4/i3/a              BRDA=2 dash=0
```

Unreached branches (script `r4/i4/run.sh`, log `r4/i4/run.log`). The test calls only `Nested(-1)`. `NeverCalled` is never called.

```
     4	    public static int Nested(int x)
     6	        if (x > 0)
     8	            if (x > 100) return 2;
    13	    public static int NeverCalled(int x)
    15	        if (x > 0) return 1;
DA:7,0
DA:8,0
BRDA:6,7,0,0
BRDA:8,17,0,0
BRDA:8,17,1,0
BRDA:6,7,1,1
FNDA:0,System.Int32 Lib.B::NeverCalled(System.Int32)
BRDA:15,7,0,0
BRDA:15,7,1,0
```

Source of the line (coverlet v6.0.2, saved as `r4/i4/LcovReporter-v6.0.2.cs`, and `master` as `LcovReporter-master.cs`):

```
src/coverlet.core/Reporters/LcovReporter.cs:54   lcov.Add($"BRDA:{branch.Line},{branch.Offset},{branch.Path},{branch.Hits}");
src/coverlet.core/CoverageResult.cs:18           public int Hits { get; set; }
```

**Verdict: DISPROVEN.** coverlet writes the hits of a branch as an `int`. A branch in an unreached block and a branch of a method that never runs both get `0`, not `-`. No coverlet file here holds `-`.
Plan consequence: C3 item 4 drops "with `-` as 0 when another report has a number". The merge adds the integer hits of each `BRDA` line (EVIDENCE §31), and the test `cr_42_csharp_merge_adds_line_and_branch_hits` uses integer hits only.

## 32. MU-44 with a project at the root (M3)

Scripts `r4/i5/setup.sh`, `r4/i5/run.sh` (output `out.txt`), `run-b2.sh` (`out-b2.txt`), `run-b3.sh` (`out-b3.txt`); per-run logs `r4/i5/{A,B}-*.log`, `B2-*.log`, `B3-*.log`.

Layout: `Lib.csproj`, `Calc.cs` and `Sol.sln` at the root, the xunit project in `Tests/` with `<ProjectReference Include="..\Lib.csproj" />`. The mutant is `Calc.cs` line 7 `return 0;` → `return 1;`, which `Tests.CalcTests.Zero` kills. Each root is built before the worker is made.

The root csproj needs `<Compile Remove="Tests/**" />`. Without it the root project also compiles `Tests/CalcTests.cs` (`r4/i5/probe-build-noremove.log`):

```
Tests/CalcTests.cs(4,6): error CS0246: The type or namespace name 'Fact' could not be found ... [.../probe/Lib.csproj]
build without Compile Remove exit=1
```

The worker mirrors `tools/mutator/src/workers.rs` (`build_worker` `:422-437`, `link_children` `:204-218`, `overlay` `:409-420`, `link_to` `:180-185`, SKIP_LINK `:32-50`): every root entry except SKIP_LINK and the mutated file is a canonical symlink, `Calc.cs` is a real mutated file (it is at the root, so `overlay` makes no folder), and the worker is at `target/.csharp/mutation-workers/run-1/worker-0`.

```
######## A: MU-44 for the root AND each folder below it
  link .local, build.log | copy Lib.csproj, Sol.sln | skip bin, obj, target | real empty bin/ obj/
  real Tests/ with real empty bin/ obj/: copy Tests/Tests.csproj, link Tests/CalcTests.cs, Tests/.local
  real Calc.cs (mutated)
worker tree: f ./Calc.cs f ./Lib.csproj f ./Sol.sln d ./Tests l ./Tests/CalcTests.cs f ./Tests/Tests.csproj d ./Tests/bin d ./Tests/obj d ./bin l ./build.log d ./obj
$ cd <worker> && dotnet test Sol.sln                   exit=1
[xUnit.net 00:00:00.06]     Tests.CalcTests.Zero [FAIL]   Expected: 0  Actual: 1
Failed!  - Failed:     1, Passed:     1, Skipped:     0, Total:     2 - Tests.dll (net9.0)
root obj/project.assets.json changed: no; root bin/Debug/net9.0/Lib.dll rewritten: no
(control) original bytes: dotnet test Sol.sln         exit=0   Passed! 2/2
$ cd <root> && dotnet build Sol.sln                    exit=0   Build succeeded. 0 Error(s)
$ cd <root> && dotnet test Sol.sln                     exit=0   Passed! 2/2
$ cd <root> && dotnet test        (Lib.csproj and Sol.sln in one folder)   exit=1
MSBUILD : error MSB1011: Specify which project or solution file to use because this folder contains more than one project or solution file.

######## B: the plan's MU-44 as written (folders below the root): root csproj/sln copied, root bin/obj LINKED
  link .local, bin, build.log, obj | copy Lib.csproj, Sol.sln | skip target
  real Tests/ with real empty bin/ obj/, copy Tests/Tests.csproj, link Tests/CalcTests.cs | real Calc.cs (mutated)
$ cd <worker> && dotnet test Sol.sln                   exit=1   Tests.CalcTests.Zero [FAIL]  Failed! 1/2
root obj/project.assets.json changed: yes; mentions mutation-workers: 3
root bin/Debug/net9.0/Lib.dll rewritten by the worker run: yes
(control) original bytes: dotnet test Sol.sln         exit=0   Passed! 2/2
$ cd <root> && dotnet build Sol.sln / dotnet test Sol.sln            exit=0 / exit=0 Passed! 2/2
(out-b2) after a mutant worker run: root dotnet build exit=0; root dotnet test Sol.sln --no-build exit=0 Passed! 2/2

B with two workers at once (out-b3): worker-0 holds the mutant, worker-1 the ORIGINAL bytes; both link root bin/ obj/
round 1 worker-0 exit=1 Failed! 1/2 | worker-1 exit=0 Passed! 2/2
round 2 worker-0 exit=1 Failed! 1/2 | worker-1 exit=1 Failed! 1/2
round 3 worker-0 exit=1 Failed! 1/2 | worker-1 exit=1 Failed! 1/2
round 4 worker-0 exit=1 Failed! 1/2 | worker-1 exit=0 Passed! 2/2
```

**Verdict: PROVEN.** Variant A (MU-44 applied to the root too) kills the mutant, passes on the original bytes, and leaves the root `bin`, `obj` and build intact. Variant B (root `bin`/`obj` linked, the plan as written) gives the right result for one worker alone, but each worker run rewrites the root `obj/project.assets.json` and the root `Lib.dll`. With two workers at once, the worker with the original bytes failed in 2 of 4 rounds, so a surviving mutant can count as killed. The root build recovers afterwards.
Plan consequence: M5 items 1 and 2 say "the root and each folder below it that holds a `*.csproj`", so root `bin`/`obj` become real empty folders and the root csproj is copied. Add `mu_44_csharp_root_project_has_its_own_obj_and_bin` and cite §32. Two more facts for the README: a root project needs `<Compile Remove="Tests/**" />` when its tests are in a subfolder, and plain `dotnet test` at a root that holds a `*.csproj` and a `*.sln` gives MSB1011. That root needs `--test-command "dotnet test <x>.sln"`.

## 33. `x is null` and `x is not null` node kinds (M2, D8, M3 item 1)

Input `r4/ts/i6.cs`, output `r4/ts/i6.out` (`cd tsload && cargo run -q --release -- /tmp/csharp-proofs/r4/ts/i6.cs`, exit 0):

```
class C { void F(object x) { if (x is null) {} if (x is not null) {} } }
== has_error=false
(if_statement condition: (is_pattern_expression expression: (identifier) pattern: (constant_pattern (null_literal))) ...)
(if_statement condition: (is_pattern_expression expression: (identifier) pattern: (negated_pattern (constant_pattern (null_literal)))) ...)
```

**Verdict: PROVEN.** `x is null` is `is_pattern_expression` with `pattern: constant_pattern (null_literal)`. `x is not null` puts a `negated_pattern` between them.
Plan consequence: M3 item 1 adds `x is null` to the node-kind test, which asserts that the `pattern` field is a `constant_pattern` with a `null_literal` child. M3 item 5 can say "the `constant_pattern` holds a `null_literal`" (§33).

## 34. `#elif` (M2, D17)

Input `r4/ts/i7.cs`, output `r4/ts/i7.out` (tsload exit 0):

```
#if A
        if (x > 0) return 1;
#elif B
        if (x < 0) return 2;
#else
        if (x == 0) return 3;
#endif
== has_error=false
(block (preproc_if condition: (identifier) (if_statement ...)
   alternative: (preproc_elif condition: (identifier) (if_statement ...)
      alternative: (preproc_else (if_statement ...)))) (return_statement (integer_literal)))
  op: binary_expression operator=">" | "<" | "=="
```

`g/node-types.json`:

```
$ grep -n '"type": "preproc_elif"' g/node-types.json
4820:    "type": "preproc_elif",        (the entry; 4828, 5049, 5163 are references in field lists)
4819  {
4820    "type": "preproc_elif",
4821    "named": true,
4822    "fields": {
4823      "alternative": { "multiple": false, "required": false, "types": [ preproc_elif, preproc_else ] },
4837      "body": { "multiple": false, "required": false, "types": [ arrow_expression_clause, block ] },
```

The grammar makes it at `g/grammar.js:2485` (`alias($['preproc_elif' + suffix], $.preproc_elif)`) and `:2504`.

**Verdict: PROVEN.** An `#elif` branch is a `preproc_elif` node in the `alternative` field of `preproc_if`, it holds a real `if_statement`, and its own `alternative` holds the `preproc_else`. No error.
Plan consequence: D17 cites §34 and `node-types.json:4820`. The D17 test of crapper and of mutator adds an `#elif` branch.

## 35. Primary constructor (M2, C1 item 4)

Inputs `r4/ts/i8.cs`, `r4/ts/i8b.cs`, outputs `.out` (tsload exit 0):

```
public class P(int x) { public int X => x; }
public record R(int A);
== has_error=false
(class_declaration (modifier) name: (identifier) (parameter_list (parameter ...)) body: (declaration_list (property_declaration ... value: (arrow_expression_clause (identifier)))))
(record_declaration (modifier) name: (identifier) (parameter_list (parameter ...)))
$ grep -c constructor_declaration i8.out
0

public class D(string s) : B(s ?? "x") { }
(class_declaration (modifier) name: (identifier) (parameter_list (parameter ...))
  (base_list (identifier) (argument_list (argument (binary_expression left: (identifier) right: (string_literal ...))))) body: (declaration_list))
  op: binary_expression operator="??"
```

Grammar: `g/grammar.js:303-310` `_class_declaration_initializer` has `repeat(choice($.type_parameter_list, $.parameter_list, $.base_list))` after the name, and `:398-407` `_record_declaration_initializer` has `repeat(choice($.type_parameter_list, $.parameter_list))`. `:419-422` `primary_constructor_base_type` is a name and an `argument_list`.

**Verdict: PROVEN.** A primary constructor is a `parameter_list` that is a direct child of `class_declaration` or `record_declaration`, with no `constructor_declaration` and no body. A base call with arguments (`: B(s ?? "x")`) sits in `base_list` next to it and can hold a decision.
Plan consequence: C1 item 4 cites §35 and `grammar.js:303-310`, `:398-407`. It must also say where a decision in the `base_list` arguments of a primary constructor goes. It is outside every entry, so like other top-level code it counts for no entry. Name that in D2 or in a test.

## 36. `grammar.js` line cites (M2, "Not checked")

`curl -sSL https://raw.githubusercontent.com/tree-sitter/tree-sitter-c-sharp/v0.24.0/grammar.js -o g/grammar.js` exit 0, 2571 lines, sha256 `a56a42a496a5e07dcd60374872795dff8e0da922bb4196214c1b0a26321c63dc`. Check output `r4/i9.txt`: for each cite in plans/csharp-support.md (line 115-121), the line of the rule `    <name>: ` in the file.

```
:1117 switch_section ok | :1141 catch_clause ok | :1154 catch_filter_clause ok
:1788 switch_expression_arm  MISMATCH, line 1788 is blank, the rule is at :1789
:1795 when_clause            MISMATCH, line 1795 is blank, the rule is at :1796
:1560 binary_expression ok | :1538 assignment_expression ok | :1730 conditional_access_expression ok
:1722 conditional_expression ok | :1601 prefix_unary_expression ok | :1596 postfix_unary_expression ok
:1751 is_pattern_expression ok | :1434 negated_pattern ok | :1436 and_pattern ok | :1442 or_pattern ok
:1427 relational_pattern ok | :1285 constant_pattern ok | :1331 type_pattern ok
:2210 boolean_literal        MISMATCH, line 2210 is blank, the rule is at :2211
```

The contents also match the plan's claims. `switch_section` (`:1117-1129`) has one `choice` of `case` (an expression, or a pattern with optional `when_clause`) or `default`. `binary_expression` holds `&&`, `||`, `??` and the arithmetic and comparison operators. `assignment_expression` holds `??=` (`:1554`). `conditional_access_expression` is a condition, `?`, and a `member_binding_expression` or an aliased `element_binding_expression`. `prefix_unary_expression` holds `!` and `-` (`:1609`). `postfix_unary_expression` holds `!` (`:1598`). `catch_clause` holds `catch_filter_clause`.

**Verdict: PARTLY.** 16 of 19 cites are right. Three are off by one line.
Plan consequence: change `:1788` to `:1789`, `:1795` to `:1796`, and `:2210` to `:2211` in section 2.

## 37. Raw logs of §24 and §25 "none" (minor finding)

Script `r4/q6q7.sh`, logs `r4/q6.log` and `r4/q7-none.log`.

```
r4/q6.log:
+ dotnet restore Sol.sln                     All projects are up-to-date for restore.   restore exit=0
+ dotnet test Sol.sln --no-restore --collect 'XPlat Code Coverage' --results-directory /tmp/csharp-proofs/r4/q6/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov
Passed!  - Failed:     0, Passed:     2, ... - Lib.TestsA.dll (net9.0)
Passed!  - Failed:     0, Passed:     2, ... - Lib.TestsB.dll (net9.0)
test exit=0
/tmp/csharp-proofs/r4/q6/raw/ad406867-f208-4d47-953a-433642530311/coverage.info
/tmp/csharp-proofs/r4/q6/raw/5b8676ab-3590-40d4-9325-d055dbbe2d0b/coverage.info

r4/q7-none.log:   (empty folder r4/q7none; exit taken with ec=$? straight after dotnet test, no pipe)
+ dotnet test
MSBUILD : error MSB1003: Specify a project or solution file. The current working directory does not contain a project or solution file.
+ ec=1
none: exit=1
```

**Verdict: PROVEN.** Same results as §24 and §25, now with full logs under `/tmp/csharp-proofs/r4/`.
Plan consequence: cite `r4/q6.log` for §24 and `r4/q7-none.log` for §25 "none" (`q7/two.log` stays the source of the two-solutions case). The evidence criterion becomes `seq 1 37`.

Cleanup (round 4): `dotnet build-server shutdown` ran, and leftover `/tmp/dotnet/sdk` processes were stopped with `pkill`. The round-4 trees stay under `/tmp/csharp-proofs/r4/` as evidence.

## 38. `dotnet add package coverlet.collector` on an MSTest.Sdk test project

Layout `r4/mstestsdk-add`: `dotnet new classlib -o Lib`, `dotnet new mstest --sdk -o T`, `dotnet add T reference Lib`.

```
$ head -1 T/T.csproj
<Project Sdk="MSTest.Sdk/3.6.4">
$ cd T && dotnet add package coverlet.collector; echo "add exit=$?"
add exit=0
$ grep -i coverlet T.csproj
    <PackageReference Include="coverlet.collector" Version="10.1.1">
$ dotnet test --collect "XPlat Code Coverage" --results-directory r4/mstestsdk-add/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
Passed!  - Failed:     0, Passed:     1, Skipped:     0, Total:     1 ... - T.dll (net9.0)
test exit=0
$ find r4/mstestsdk-add/raw -name coverage.info
r4/mstestsdk-add/raw/366c2a8f-42a5-4c76-9873-14a6f735fa15/coverage.info
```

Logs: `r4/mstestsdk-add/add.log`, `r4/mstestsdk-add/test.log`.

**Verdict: PROVEN.** The add works on an MSTest.Sdk project, and the coverage run then writes `coverage.info`. Plan consequence: C4 item 1 treats `Sdk="MSTest.Sdk` (with or without a version) as a test-project marker, beside a `Microsoft.NET.Test.Sdk` reference (§30).

# Round 5 (orchestrator runs for Fable review 3)

## 39. `Sdk="MSTest.Sdk"` without a version

Layout `r5/a` and `r5/b`: `dotnet new mstest --sdk -o T`, then the version is removed from the `Sdk` attribute.

```
$ head -1 T/T.csproj
<Project Sdk="MSTest.Sdk">
# r5/a: no global.json
$ dotnet test; echo "exit=$?"
error MSB4236: The SDK 'MSTest.Sdk' specified could not be found.
exit=1
# r5/b: global.json beside T/
$ cat global.json
{ "msbuild-sdks": { "MSTest.Sdk": "3.6.4" } }
$ dotnet add package coverlet.collector; echo "add exit=$?"
add exit=0
$ dotnet test --collect "XPlat Code Coverage" --results-directory r5/b/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
Passed!  - Failed:     0, Passed:     1, Skipped:     0, Total:     1 ... - T.dll (net9.0)
test exit=0
$ find r5/b/raw -name coverage.info
r5/b/raw/4c518c93-63e6-4b6b-a32c-86e63310532e/coverage.info
```

Logs: `r5/a-noversion.log`, `r5/b-add.log`, `r5/b-test.log`.

**Verdict: PROVEN.** `Sdk="MSTest.Sdk"` without a version is a valid test project when `global.json` pins the SDK in `msbuild-sdks`. The add and the coverage run then work. Without the pin the project does not build (MSB4236). Plan consequence: decision 17 keeps "with or without a version" and cites this section.

## 40. A project that no test project references

Layout `r5/c`: solution `S.sln` with `Lib`, `Orphan`, and `Lib.Tests`. `Lib.Tests` references only `Lib`. `Orphan/Class1.cs` holds `O.G` with an `if`.

```
$ dotnet test S.sln --collect "XPlat Code Coverage" --results-directory r5/c/raw -- DataCollectionRunSettings.DataCollectors.DataCollector.Configuration.Format=lcov; echo "test exit=$?"
test exit=0
$ grep '^SF:' r5/c/raw/518d1f95-4a83-4ab3-a514-dc3b6e5ae90f/coverage.info
SF:/private/tmp/csharp-proofs/r5/c/Lib/Class1.cs
```

Log: `r5/c-test.log`.

**Verdict: PROVEN.** coverlet writes no `SF` record for a file of a project that no test project references. crapper scores a file with no matching record as 0% coverage (EVIDENCE §23, case f: `0.0%  6.0`). Plan consequence: section 7 states that such a file scores 0% and mutator reports its sites as uncovered, as for a TypeScript file that no test imports.

## 41. Build-time MSBuild targets of `coverlet.collector` 10.1.1

The package ships `build/<tfm>/coverlet.collector.targets` for `net8.0`, `net9.0`, `net10.0`, and `netstandard2.0`. A copy of the `net9.0` file is `r5/coverlet.collector.targets.txt`. Its targets:

```
13:  <Target Name="CopyCoverletDataCollectorFiles" AfterTargets="ComputeFilesToPublish">
18:    <Copy SourceFiles="@(CoverletDataCollectorFiles)" DestinationFolder="$(PublishDir)%(RecursiveDir)" />
21:  <Target Name="SetXPlatDataCollectorPath" BeforeTargets="VSTest">
35:  <Target Name="ReferencedPathMaps" BeforeTargets="CoreCompile" DependsOnTargets="ResolveProjectReferences" >
```

`ReferencedPathMaps` writes `$(OutputPath)CoverletSourceRootsMapping_$(AssemblyName)` with `WriteLinesToFile`. The file holds no `Exec` task. `grep -nE '<Target |Exec |Copy |<UsingTask'` finds only the lines above.

**Verdict: PROVEN.** The package runs MSBuild targets at build time. They copy files on publish, add the collector folder to the test adapter path, and write one mapping file into the build output folder. They run no program. Plan consequence: section 7 lists these targets beside D18. They write only below `bin`, which the snapshot does not hold and the restore does not touch.

Check in the §40 build: `ls r5/c/Lib.Tests/bin/Debug/net9.0/ | grep CoverletSourceRoots` prints `CoverletSourceRootsMapping_Lib.Tests`, so the mapping file lands in the build output folder of the test project.

## 42. Fetch of a pull request head by its full commit ID on GitHub

```
$ git init -q /tmp/fetchsha && cd /tmp/fetchsha && git remote add origin https://github.com/unclebob/crapper
$ git fetch -q --depth 1 origin e2522706b25ef2c9c19fdc6340581b72e07ad363; echo "fetch exit=$?"
fetch exit=0
$ git log -1 --format='%H %s' FETCH_HEAD
e2522706b25ef2c9c19fdc6340581b72e07ad363 Add C#: methods, accessors, top-level statements, and minimal-API endpoints
$ git init -q /tmp/fetchsha2 && cd /tmp/fetchsha2 && git remote add origin https://github.com/unclebob/dryer
$ git fetch -q --depth 1 origin c3aa50b7ed9d2bb4015c3b26287ff5c8b65078d8; echo "dryer fetch exit=$?"
dryer fetch exit=0
$ git log -1 --format='%H %s' FETCH_HEAD
c3aa50b7ed9d2bb4015c3b26287ff5c8b65078d8 Add C#: methods with a body are the forms
```

**Verdict: PROVEN for today.** GitHub serves a fetch by the full commit ID of the crapper PR 18 head and the dryer PR 9 head. The run does not show what happens after a force-push. Plan consequence: C1 item 8 and D2 item 8 cite this section for the fallback, and say that no source covers the force-push case.

# Round 6 (orchestrator runs for Fable review 5)

## 43. `rename` of a folder onto a folder that is not empty, on macOS

Host: macOS 26.7.3. Script in `r6/ren` (Python `os.rename` calls `rename(2)`):

```
rename onto non-empty: errno 66 ENOTEMPTY Directory not empty
rename onto empty dir: OK ['z']
```

**Verdict: PROVEN on macOS.** A rename onto a folder that holds a file fails with ENOTEMPTY, and a rename onto an empty folder replaces it. Linux was not run on this host. For Linux the plan keeps the quote of the POSIX `rename` page. Plan consequence: a left `.old-<own pid>` or `.tmp-<own pid>` folder that is not empty blocks the rename, so the run must delete it first (Fable review 5 finding 3).

## 44. `kill(pid, 0)`, PID 1, and a child before and after `wait`

Scratch crate `r6/sig` with `libc = "=0.2.191"`, run as user 501 inside the nono sandbox of this session. Log `r6/sig/ignored.log` (the run with SIGHUP ignored, so all four tests finish):

```
kill(own, 0) = 0
kill(1, 0) = -1 errno=1 EPERM=1 euid=501
child: before=0 zombie=0/60 after_wait=-1/errno 3 ESRCH=3
```

(The `60` after `zombie=0` is a stale errno. The call returned 0, so errno has no meaning there.)

**Verdict: PROVEN.** The own PID gives 0. PID 1 gives EPERM for a user that is not root, also inside the nono sandbox. An ended child that the parent has not waited for still gives 0, as the POSIX page says. After `wait` the same PID gives ESRCH. Plan consequence: the live-check tests (`live_check_finds_this_process`, `live_check_counts_eperm_as_alive`, `live_check_calls_an_ended_child_dead`) hold on this host, and the ended-child test must call `wait` first.

## 45. SIGHUP to the own process, with and without an ignored SIGHUP

Same crate. Test `sighup_to_self` calls `kill(own pid, libc::SIGHUP)`.

```
$ cargo test -q --release -- --nocapture --test-threads=1          # normal.log
SIGHUP=1
  process didn't exit successfully: ... (signal: 1, SIGHUP: hangup)
normal exit=101
$ ( trap '' HUP; cargo test -q --release -- --nocapture --test-threads=1 )   # ignored.log
SIGHUP=1
still alive after kill(own, SIGHUP) = 0
test result: ok. 4 passed; 0 failed
HUP-ignored exit=0
$ nohup cargo test -q --release -- --nocapture --test-threads=1 sighup      # nohup.log
  process didn't exit successfully: ... (signal: 1, SIGHUP: hangup)
nohup exit=101
```

**Verdict: PROVEN.** With the default action, SIGHUP ends the test process, so a `kill(pid, 0)` to `kill(pid, 1)` mutant is killed. When the parent shell ignores SIGHUP (`trap '' HUP`), the test process inherits the ignore, the call returns 0, and the test passes, so the mutant survives. The `nohup` run on this host still ended with SIGHUP. Plan consequence: the safety argument must not rest on the signal action. The null signal must have no literal that mutator can flip (Fable review 5 finding 4, fix B).

## 46. Cross-crate dryer pairs today, and how the lagom gate calls dryer

Copies of `tools/crapper/src/languages/typescript.rs` and `tools/mutator/src/functions/typescript.rs` in `r6/dry`:

```
$ dryer --threshold 0.8 crapper_typescript.rs mutator_typescript.rs; echo "exit=$?"
exit=0
DUPLICATE score=0.91  crapper_typescript.rs:274-277  mutator_typescript.rs:290-296
DUPLICATE score=0.88  crapper_typescript.rs:301-307  mutator_typescript.rs:315-321
DUPLICATE score=0.85  crapper_typescript.rs:328-337  mutator_typescript.rs:341-350
DUPLICATE score=0.83  crapper_typescript.rs:587-604  mutator_typescript.rs:352-368
DUPLICATE score=0.82  crapper_typescript.rs:194-203  mutator_typescript.rs:391-400
```

`~/.omp/agent/commands/review-tools/review.ts`:
- `:2539`: "Runs dryer on the changed files it supports, and crapper and mutator once per changed file".
- `:3112`: one dryer argv for all files of the scope: `argv[tool] = k.files.dryer.length ? [lagomArgv(tool, null, null, k.files.dryer)] : []`.
- `:2014-2036` (`dryerCounted`): a pair counts when a side holds a changed line of the scope.
- `:60`: `const LAGOM_EXCEPTION_TOOLS = ["crapper", "mutator"];` so a `lagom_exception` cannot cover dryer.

`~/.omp/agent/commands/implement.md:241`: "run `$RT lagom --plan "$P" --whole-plan --lint --reuse`. It gates the whole plan, from the merge base of the parent branch and the plan branch to the code head."

**Verdict: PROVEN.** The TypeScript copies of crapper and mutator already pair at 0.82 to 0.91. The whole-plan lagom gate of `/implement` runs one dryer call over every changed file of the plan, across crates, and counts a pair when a side holds a changed line. The ledger has no exception for dryer. Plan consequence: "one crate per work item" keeps the item gates inside one crate, but the whole-plan gate still runs dryer across crapper and mutator. If the C# code of mutator copies crapper as the TypeScript code does, the whole-plan gate counts those pairs.

# Round 7 (orchestrator runs for the Fable review of the four plans)

## 47. mutator name handling of `.ctor`, nested names, and `operator +`

A scratch copy of `tools/mutator` (`r7/mutator-copy`, built with `CARGO_TARGET_DIR=r7/target`) gets two tests appended to `src/bind.rs`. Log `r7/ctor.log`:

```
own_name(".ctor") = "ctor"
own_name(".cctor") = "cctor"
own_name("Board..ctor") = "ctor"
own_name("Board..ctor.Check") = "Check"
own_name("operator +") = "operator +"
own_name("Board.operator +") = "operator +"
own_name("get_X") = "get_X"
own_name("Board.get_X#2") = "get_X"
form_id="defn/.ctor" id=["src/Board.cs","Demo.Board","defn/.ctor",10,12,"+","-"] namespace_back=Some("Demo.Board") edn=["[\"src/Board.cs\",\"Demo.Board\",\"defn/.ctor\",10,12,\"+\",\"-\"]" "defn/.ctor"] edn_round_trip=true
form_id="defn/Board..ctor.Check" id=["src/Board.cs","Demo.Board","defn/Board..ctor.Check",10,12,"+","-"] namespace_back=Some("Demo.Board") edn=[...] edn_round_trip=true
form_id="defn/operator +" id=["src/Board.cs","Demo","defn/operator +",10,12,"+","-"] namespace_back=Some("Demo") edn=[...] edn_round_trip=true
test result: ok. 2 passed; 0 failed
```

`own_name` has one caller, `is_private` (`tools/mutator/src/bind.rs:145`). The `--lines` filter parses line numbers only (`tools/mutator/src/cli.rs:281`, `:335`), so it reads no name.

**Verdict: PROVEN.** `own_name` drops the leading dot of `.ctor` and gives `Check` for `Board..ctor.Check`, as it does for every dotted name (MU-31). The form id, the mutation id, and an EDN render and parse keep `.ctor`, `Board..ctor.Check`, and `operator +` byte for byte. Plan consequence: owner decision 7 must not say that the leading dot survives `own_name`. It survives the form id, the mutation id, and the EDN history. The C# privacy rule reads the header only (M1 item 4), so the value of `own_name` does not change it. The Q2 stop rule cannot fire on the mutator side for these names.

## 48. A new grammar crate in `Cargo.lock` with and without a warm cargo cache

Scratch crates `r7/net/a` and `r7/net/b`, each with `tree-sitter-c-sharp = "=0.24.0"`.

```
$ cd r7/net/a && cargo generate-lockfile --offline; echo "exit=$?"
     Locking 5 packages to highest compatible versions
warm cache, --offline: exit=0
$ cd r7/net/b && CARGO_HOME=r7/net/empty-home cargo generate-lockfile --offline; echo "exit=$?"
error: no matching package named `tree-sitter-c-sharp` found
help: if this error is too confusing you may wish to retry without `--offline`
empty CARGO_HOME, --offline: exit=101
```

Logs `r7/net/a.log`, `r7/net/b.log`. The cargo cache of this host (`~/.cargo/registry/cache/`) holds `tree-sitter-c-sharp-0.24.0.crate` from the §9 run.

**Verdict: PROVEN.** With a cargo cache that holds the crate, cargo adds it with no network access. With an empty cargo home and no network, cargo cannot add it (exit 101). Plan consequence: M1 item 1 and D2 item 1 need network access, unless the cargo cache of the host already holds `tree-sitter-c-sharp` 0.24.0, for example after C1 of the crapper plan ran on the same host.

## 49. The T0 lock update with and without a warm cargo cache

Scratch copy `r7/t0`: `tools/crapper/Cargo.toml` and `Cargo.lock`, with the grammar specs changed to the dryer and mutator versions (`tree-sitter = "0.27.2"`, `tree-sitter-java = "0.23.5"`, `tree-sitter-go = "0.25.0"`, `tree-sitter-typescript = "0.23.2"`, `tree-sitter-javascript = "0.25.0"`, `tree-sitter-rust = "0.24.2"`, `tree-sitter-python = "0.25.0"`).

```
$ cargo update --offline -p tree-sitter --precise 0.27.2; echo "exit=$?"
    Updating tree-sitter v0.25.10 -> v0.27.2
T0 offline (specs edited) exit=0
$ grep -A1 'name = "tree-sitter"$' Cargo.lock
version = "0.27.2"
$ CARGO_HOME=r7/net/empty-home cargo update --offline -p tree-sitter --precise 0.27.2; echo "exit=$?"
error: no matching package named `regex` found
T0 empty CARGO_HOME exit=101
```

Logs `r7/t0/t0b.log`, `r7/t0c/t0c.log`. A first try with the old spec `tree-sitter = "0.25"` failed with "failed to select a version for the requirement `tree-sitter = "^0.25"`" (`r7/t0/t0.log`), so T0 must change the spec before the update.

**Verdict: PROVEN.** With the cargo cache of this host, the T0 update runs with no network access. With an empty cargo home and no network, it fails (exit 101). The spec in `Cargo.toml` must say 0.27.2 before `cargo update --precise 0.27.2` can run. Plan consequence: T0 is a network step unless the cargo cache holds tree-sitter 0.27.2 and the aligned grammar crates, as it does on this host from the dryer and mutator builds.

## 50. cargo without `--offline` when the network is blocked

Scratch crate `r7/net/a` (`tree-sitter-c-sharp = "=0.24.0"`). The cargo cache of this host holds the crate (§48). The network is blocked with a proxy that refuses each connection: `HTTPS_PROXY=http://127.0.0.1:9 CARGO_HTTP_PROXY=http://127.0.0.1:9 CARGO_NET_RETRY=0`.

```
$ rm -f Cargo.lock; cargo generate-lockfile; echo "exit=$?"
  download of config.json failed
Caused by:
  [7] Couldn't connect to server (Failed to connect to 127.0.0.1 port 9 after 0 ms: Couldn't connect to server)
no flag, network blocked: exit=101
$ rm -f Cargo.lock; cargo generate-lockfile --offline; echo "exit=$?"
     Locking 5 packages to highest compatible versions
--offline, network blocked: exit=0
$ cargo build -q; echo "exit=$?"      # Cargo.lock present, crates cached
build with lock, network blocked: exit=0
```

Logs `r7/net/n1-noflag.log`, `r7/net/n1-offline.log`, `r7/net/n1-build.log`.

**Verdict: PROVEN.** Without `--offline`, cargo asks the registry index to add a dependency, also when the cache holds the crate, and it fails when the network is blocked. With `--offline` it uses the cache. A build with an up-to-date `Cargo.lock` and cached crates needs no network and no flag. Plan consequence: T0 item 2, C1 item 1, M1 item 1, and D2 item 1 say: with no network, run the cargo command that changes `Cargo.lock` with `--offline` (EVIDENCE §48 to §50). Builds and tests need no flag.
