# Note: a kept cargo build folder for each mutator worker is unsafe as designed

This note records why the plan `plans/handoff-lagom-mutator-speed.md` dropped MU-40. A later plan can start from it.

## The idea of MU-40

Each mutator worker would run the test command with `CARGO_TARGET_DIR=<root>/target/mutation-target/worker-<i>`. The folder would stay after the call. The next call would reuse the builds of the dependencies. The expected saving was less than 25 s for each call. It was not measured.

## The fault

Cargo checks time stamps, not file content. After a mutant run, the worker restores the source text. The restored file has an older time stamp than the mutant build. In a kept folder, the next call sees the mutant build as current and does not rebuild it. The tests then run against the mutant of an earlier call.

The fault is silent. If no test of the later crate catches the mutant, the baseline passes and the result is wrong with no error. `review.ts` reuses results by head, argument list and tool hash, so a wrong result can be reused.

## Proof

Fable ran each case with cargo 1.99.0 in `/tmp/fable-proof`. The workspace had crate `a` (`x > y`, mutant `x >= y`), crate `b` (a test that catches the mutant) and crate `c` (a test that does not). All runs used one fixed `CARGO_TARGET_DIR`. The runs did not use the real mutator or the real `revoly-review-repository`.

1. Stale mutant stays. After the restore with an older time stamp, `cargo test -p b` printed no `Compiling` line and the test still saw the mutant.
2. The workspace path does not matter. Copies in two other paths, one shaped like `run-7/worker-0`, reused the same build. The folder held one `a` artifact.
3. Silent case. `cargo test -p c` exited 0 while the binary ran `x >= y` and the source said `x > y`.
4. Same package. Call 2 changed only `a/tests/x.rs`. Cargo printed `Compiling a` but rebuilt only the test target. The library stayed a mutant.
5. Fixes. `cargo clean -p a` forced the rebuild. Setting the time of the `dep-*` files under `debug/.fingerprint` for the crate to a time older than every source file (for example `touch -t 202001010000`) also forced it. A time newer than the source did not work.

## Rules for a later plan

1. The probe in the old plan was not valid. A `Compiling <crate>` line also appears when only the test target rebuilds (case 4). A probe must use `cargo test -v` and look for `rustc --crate-name <crate> ... src/lib.rs`. A test of behavior, as in case 3, is better.
2. Before reuse, make the crate of each mutated file stale. Run `cargo clean -p <package>` for each local package, or set the time of its `dep-*` files to the epoch. Take the local packages from `cargo metadata` where `source` is null.
3. Do this on every exit path. If the process dies first, the folder stays poisoned. A marker file written at call start and removed after the cleanup could cover this. It was not tested. A marker means: delete the folder.
4. Do not rely on `.fingerprint` names alone. They are not a public interface, and they cover only the `debug` folder. A test command with `--release`, `--target` or `cargo llvm-cov` uses other folders.
5. The acceptance criterion for "no stale mutant" must test behavior. It must not look for a `Compiling` line.
6. `RUSTC_WRAPPER=sccache` needs no mutator change and holds no stale state. It was not measured. Measure it before any MU-40 work.

## Not checked

- The real `link_children` links in `tools/mutator/src/workers.rs`.
- The real `revoly-review-repository` (build scripts, proc macros).
- Other cargo versions.
- Two calls at the same time on one folder.

## Existing risk outside MU-40

`spawn` in `tools/mutator/src/runner.rs` passes the environment through unchanged. If `CARGO_TARGET_DIR` is set when mutator runs, or a test command sets a fixed one, all calls share one kept folder today. They have the same fault. A warning in the README or the PRD is worth adding. This is not done.
