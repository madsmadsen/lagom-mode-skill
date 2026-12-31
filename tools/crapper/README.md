# crapper

Rust port of [crapper](https://github.com/unclebob/crapper) by Robert C. Martin. It scores each function with the CRAP metric `CRAP = CC² × (1 − coverage)³ + CC` for Clojure, Java, Go, TypeScript (and JavaScript), Rust, Python, C#, and Blood. It needs no Python at run time.

Requirements: `docs/prd/crapper.md` (CR-*). License: MIT (`LICENSE`). Copyright (C) 2026 Mads Madsen. crapper is based on crapper by Robert C. Martin, which uses the BSD Zero Clause License.

## Install

```bash
cargo install --locked --git https://github.com/madsmadsen/lagom-mode-skill crapper
```

Mads Madsen says that the port is published in a public repository on GitHub. This README does not check that. The port is not published to crates.io, so the install command takes the repository URL and the name `crapper`.

The build needs Rust stable and a C compiler. `--locked` makes Cargo use the committed `Cargo.lock`, so the grammar versions of a release do not move (CR-NFR-4).

## Use

Same command line as the original:

```bash
crapper                              # score every source file under the current directory
crapper --no-coverage                # complexity only; coverage and CRAP are nil
crapper --use-existing-coverage      # read coverage reports already on disk
crapper src/demo/core.clj src/ui     # these files and trees
crapper --changed                    # git additions and edits
crapper combat                       # path fragment filter
crapper --threshold 30               # exit 2 when the worst score is higher
crapper --lines 12,40,41             # score only the functions that hold these lines (CR-26)
crapper --coverage-command '<cmd>'   # run your own coverage command
crapper --coverage-basis line        # LCOV rule: line, branch, or auto (CR-48)
crapper --explain choose             # print how a function's coverage was found (CR-47)
crapper --root <path> -s <tree>      # project root and source trees
```

It prints a table on stdout (worst score first) and writes `.metrics/crap.edn`. Exit codes: `0` ok, `1` bad arguments or a file that cannot be read, `2` threshold exceeded, `4` coverage command failed, `5` coverage report incomplete or in conflict, `6` no row to check against `--threshold`. A Git failure under `--changed` returns the exit code of Git.

The last column `Basis` names the rule behind `Cov%`: `line` or `branch` for an LCOV report, `statement` for Go, `instruction` for JaCoCo, `form` for Cloverage form coverage, and `none` under `--no-coverage` or for a row with no coverage record (CR-50). For an LCOV row, `--coverage-basis line|branch|auto` selects the rule (CR-48). `branch` keeps the rule of the original, and `line` uses line coverage only. `auto` is the default: when a function holds fewer branch records than its decision points (CC minus one), it uses line coverage, and otherwise it uses branch coverage (CR-49). Two LCOV reports that hold different records for a used source file are a conflict: crapper prints `Coverage reports conflict for <key>: <path>, <path>` on stderr, prints no table, writes no snapshot, and exits 5 (CR-44).

`--explain <function>` prints on stderr, after the table, a block for each row with that name (CR-47). The block names the file, the line span, the language, the reports that crapper read, the report keys that matched, the chosen key or class, the basis, the covered and total counts, the branch records and decision points, and the lines left out for nested functions. The option can repeat, takes any non-empty value including one that starts with `-`, has no effect on stdout, the snapshot, or the exit code, and has no effect with `--coverage-only`. An unknown name lists every function the parser found in the selected files, with the number of lines of its file.

```
Function                       Namespace                             CC    Cov%     CRAP Basis      
----------------------------------------------------------------------------------------------------
choose                         app                                    3  50.0%      4.1 branch     
```

The `Languages:` line lists the language of each file. Files in `.js`, `.jsx`, `.mjs`, and `.cjs` are listed as `javascript`, and other TypeScript files as `typescript` (CR-27). C# files are listed as `csharp` (CR-40). Blood files are listed as `blood` (CR-51). The snapshot in `.metrics/crap.edn` does not change.

C# follows the TypeScript rules of the port (CR-40, CR-41). A method, a constructor (`.ctor` or `.cctor`), a finalizer (`.dtor`), an operator (`operator +`), a conversion operator (`operator int`), an accessor (`get_X`, `set_X`, `init_X`, `add_X`, `remove_X`, or `Item` for an indexer), an expression-bodied property or indexer (`get_X` or `get_Item`), and a field that holds a lambda are entries. In top-level statements a local function and a bound lambda are entries in the namespace `Program`. A local function and a bound lambda inside an entry are entries of their own, for example `Board.Total.add`. A `.cs` file below a folder named `obj` is left out, and a `.cs` file is a test file when its name ends in `Tests.cs` or `Test.cs` or a path part ends in `.Tests` or `.Test`.

C# coverage runs `dotnet test <solution> --collect "XPlat Code Coverage"` with the coverlet collector once for each folder that holds one `.sln` or `.slnx` file, and merges the report of each test project into `target/coverage/csharp/lcov.info` (CR-42). A folder with no solution file, or with two or more, gets no default C# coverage. Pass `--coverage-command` for it.

C# installs `coverlet.collector` in each test project that lacks it (CR-43). The port runs `dotnet add <project> package coverlet.collector` and `dotnet restore <solution>` with the edit in place, puts the project files back byte for byte, and runs `dotnet test <solution> --no-restore`. The window spans a network restore, so `<root>/target/.crapper-csharp-restore/` holds `pid.txt` and the bytes of each changed file in its `before/` and `after/` copies, below `root/` for a file below the root and below `above/` for a central `Directory.Packages.props` above the root, which the add also edits (EVIDENCE §4), at its absolute path without the leading `/`. The two name spaces stay apart, so a folder named `above` below the root keeps its own copies. A drop guard restores the files, and the next crapper run recovers a folder that a killed run left. A run restores only the three file names that the install copies. It ignores every other name in the folder, and it follows no symbolic link. The project search keeps no project file that is a link, and a lock file or central package file that is a link stops the install with a warning, so no add changes a file through a link.

If the warning "Another crapper run (process <pid>) is changing the C# project files" repeats and no other crapper run is active, first run `ps -p <pid>` with the process ID from the warning. Restore the files by hand only when that command prints no process. When it prints a process that is not crapper, the process ID now belongs to another program: wait until that process ends, and the next crapper run restores the files. To restore by hand, restore only the names that the install itself writes: `root/<path>`, where `<path>` has no `..` part and its last part is `*.csproj`, `packages.lock.json`, or `Directory.Packages.props`, and `above/<path>`, where `<path>` has no `..` part and is the absolute path of the nearest `Directory.Packages.props` above `<root>` that exists, without the leading `/`. A name of `before/absent.txt` counts only when it starts with `root/`. Ignore every other name, and read only a saved copy that is a plain file: skip a copy that is a symbolic link, or that lies below a symbolic link, because the copy would hold the bytes of another file. A file needs no work when it still equals its copy from before the run, or when it is absent and `before/absent.txt` lists it. The killed run wrote a file below `<root>` when the folder has no `after/`, or when the file still equals its `after/` copy (a name in `after/absent.txt` counts only when the file is absent). It wrote a file above `<root>` only when `after/` holds its copy and the file still equals it. Copy each file in `<root>/target/.crapper-csharp-restore/before/root/` back to the same path below `<root>` only when the killed run wrote it. Copy each file in `<root>/target/.crapper-csharp-restore/before/above/` back to the absolute path that the rest of the name gives only when the killed run wrote it. Delete each file that `before/absent.txt` lists with `<root>` in place of the `root/` prefix only when the killed run wrote it. Leave each file that the killed run did not write as it is, because a file that differs from its `after/` copy is not its work. Skip a destination whose last part is a symbolic link, or whose folder below `<root>` is one, because the write would leave `<root>`, and leave that file as it is too. When you leave no file as it is, delete `<root>/target/.crapper-csharp-restore/`. When you leave a file as it is, rename the folder to `<root>/target/.crapper-csharp-restore-kept-<seconds>`, with the whole number of seconds that keeps the name free, because the bytes of each left file from before the killed run are only there, and name each left file with that folder. The kept folder stays until you remove it. If the folder has no `before/`, no file changed, so delete only the folder. If the warning "A mutator run (process <pid>) is changing the C# project files" repeats, follow the C# section of the mutator README for `<root>/target/.mutator-csharp-restore/`.

Only the next crapper run restores a folder that a killed crapper run left.

Blood follows CR-51. An entry is each `fn` with a body, except inside a `test` block. A trait method without a body is not an entry. A closure is not an entry. A function name joins its dotted parts, for example `Line.total`. A method lists its owner first, for example `Greeter.Plain.greet`. The namespace is the latest `namespace a.b` item before the function in file order, or the path relative to the project root without `src/` and `.blood` (CR-51). A `.blood` file is a test file when its name is `tests.blood`, or ends in `_tests.blood` or `_spec.blood`. A `.blood` file below a folder named `.blood` or `.blood-cov` is left out.

Blood coverage needs the third party `blood-cov` tool on `PATH`. The port does not install it. Install it from https://github.com/madsmadsen/blood-cov:

```sh
git clone https://github.com/madsmadsen/blood-cov.git
cd blood-cov
blood build --release -o ~/.local/bin/blood-cov
```

crapper runs `blood-cov --lcov <report> test` once for each nearest folder that holds `package.blood`. It writes the LCOV report to `target/coverage/blood/lcov.info`, or to `target/coverage/blood/<slug>/lcov.info` below the root, and reads it as LCOV (CR-51). A project with no `package.blood` gets the warning `No package.blood; skipping Blood coverage.`. `blood-cov` writes one branch record per region, so under `--coverage-basis auto` a Blood function with branch records gets the share of taken branches, and one missed side of a `??` or `&&` in a function with no other region gives 0% (CR-51).

## Parity with the original

`parity/` holds the pin (`upstream.toml`), the fixtures, the runner (`run.py`), the recorded output of the original, and the list of approved differences (`fixes.toml`).

```bash
python3.12 parity/run.py             # clone the original at the pinned commit, run both, compare
python3.12 parity/run.py --check-meta
```

The approved differences from the original are listed in `parity/fixes.toml`. Each one has a test:

- CR-25: In Rust, test code is left out. A function in a `#[cfg(test)]` module, or a function with `#[test]` or `#[cfg(test)]`, is not scored.
- CR-26: The option `--lines <n,n,...>` scores only the functions that hold the listed lines.
- CR-27: The `Languages:` line names `javascript` for `.js`, `.jsx`, `.mjs`, and `.cjs` files. The original names `typescript` for them. The snapshot does not change.
- CR-28 and CR-29: In Python and in Rust, a named function inside another function is its own entry, for example `decorate.patched` and `Widget.run.helper`. In Rust, the helpers of a trait impl list the trait, for example `Widget.Display.fmt.helper`, and `impl Trait for &Widget` keeps the receiver `Widget`. A method of an `impl` in a function does not add its decision points to that function. The original leaves a nested function inside the enclosing function. These entries wait for approval in `parity/fixes.toml`.
- CR-33: In Go, a function literal that a declaration binds to a name inside a function is its own entry, for example `Total.positive`. Each literal of a declaration of several names is an entry, and a comment in a list does not move a literal to another name. Goroutine and callback literals, and literals bound to `_`, stay inside. The original leaves all of them inside. This entry waits for approval in `parity/fixes.toml`.
- CR-30: In TypeScript and JavaScript, a function declaration inside a function, and an arrow function or function expression that a declarator binds to a name inside a function, is its own entry, for example `Box.open.helper`. A generator is a function in every rule of CR-21 and CR-30. Callbacks stay inside. The original leaves all of them inside. This entry waits for approval in `parity/fixes.toml`.
- CR-32: In Java, a method of a local class or of an anonymous class that sits in a method body is its own entry, for example `play.Local.tick` and `play.<anon>.run`. Lambdas stay inside. The original ignores these methods. This entry waits for approval in `parity/fixes.toml`.
- CR-31: In Clojure, a `letfn` binding, a named `(fn name [...])` form, and an inner `defn` inside a `defn` is its own entry, for example `total.positive`. Anonymous `fn` forms and `#(...)` stay inside. The original keeps all of them inside. This entry waits for approval in `parity/fixes.toml`.
- CR-34: In Clojure, a function in a hidden form of a `defn` is not an entry. A hidden form is the form after a quote or a syntax quote, a `(quote ...)` list, a `(comment ...)` list, and a form that `#_` discards. The hidden form still counts for the complexity of the `defn` around it. `mutator` and `dryer` follow the same rule. This entry waits for approval in `parity/fixes.toml`.
- CR-40 and CR-41: C# files are scored with the TypeScript rules of the port. A local function and a bound lambda inside an entry are their own entries, for example `Board.Total.add`. The original reads no C#. These entries wait for approval in `parity/fixes.toml`.
- CR-42: C# coverage runs `dotnet test` with the coverlet collector and merges the LCOV reports of the test projects of one solution. The original runs no C# coverage. This entry waits for approval in `parity/fixes.toml`.
- CR-43: C# installs the coverlet collector in a test project that lacks it, restores the project files from a snapshot, and recovers the snapshot after a kill. The original runs no C# coverage. This entry waits for approval in `parity/fixes.toml`.
- CR-44: Two LCOV reports that hold different records for a used source file are a conflict. Crapper prints `Coverage reports conflict for <key>: <path>, <path>` on stderr, prints no table, writes no snapshot, and exits 5.
- CR-45: An LCOV report whose last non-empty line is not `end_of_record` is incomplete. Crapper prints `Coverage report is incomplete: <path>` on stderr and, when every coverage command succeeded, exits 5 with no table and no snapshot.
- CR-46: A table with no row prints its reason on stderr, and a line of `--lines` that no function holds is named. `--threshold` with no row exits 6. A selected source file that changes while coverage runs is named.
- CR-47: The option `--explain <function>` prints on stderr how the coverage of each matching row was found, and lists the selected functions for an unknown name.
- CR-48: The option `--coverage-basis line|branch|auto` sets the LCOV coverage rule. The default is `auto`.
- CR-49: Under `--coverage-basis auto`, an LCOV row with fewer branch records than its decision points uses line coverage.
- CR-50: The table has a last column `Basis` with the coverage rule of the row. The snapshot keeps the keys of the original.
- CR-51: Blood files are scored with the vendored `tree-sitter-blood` grammar. Blood coverage runs `blood-cov` from `PATH` once for each folder of `package.blood` and reads its LCOV report. The original reads no Blood. These entries wait for approval in `parity/fixes.toml`.

The naming corpus (CR-35) is the set of sources and expected rows in `tests/naming/` that `crapper` and `mutator` both check, so `crapper --lines` and `mutator --lines` name the same function. `mutator` keeps a copy of the same files. `NAMING_REGENERATE=1 cargo test --test naming_parity` makes the rows from the scanner of `crapper`, and `ci/naming-corpus.sh check|sync` compares or copies the two copies.
