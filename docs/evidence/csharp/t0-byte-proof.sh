#!/bin/bash
# T0 byte-for-byte proof (plan csharp-crapper, Step T0 items 1 and 4, requirement R84).
#
# It runs the release binary of the base commit and the release binary of the working tree on:
#   - each run of tools/crapper/parity/coverage.toml whose `requires` list is empty,
#   - a copy of the whole tools/ tree,
#   - an error corpus: three copies of one source for each tree-sitter grammar of crapper
#     (Java, Go, Python, Rust, TypeScript, TSX, and JavaScript), with a missing closing brace or
#     bracket, an unclosed string, and a stray token in a function. Clojure has no tree-sitter
#     grammar, so it is not in the corpus.
# It keeps each stdout, stderr, exit code, and .metrics/crap.edn, and it compares each pair with
# cmp, byte for byte. It prints one line for each case. A difference, or a case that only one
# phase recorded, makes the `after` phase exit with status 1.
#
# Usage: docs/evidence/csharp/t0-byte-proof.sh [all|before|after] [work root]
#   before   build the base binary and record its outputs
#   after    build the working-tree binary, record its outputs, and compare with `before`
#   all      before and then after (the default)
# The base commit is BASE_COMMIT, default c8a1625 (the plan branch head before T0).
set -u
MODE=${1:-all}
case "$MODE" in all|before|after) ;; *) echo "usage: $0 [all|before|after] [work root]" >&2; exit 2 ;; esac
ROOT=$(cd "$(dirname "$0")/../../.." && pwd)
WORK=${2:-/tmp/csharp-crapper-t0-proof}
BASE=${BASE_COMMIT:-c8a1625cd2a55e9ae5feca860f629c22fe27b9b5}
CRATE="$ROOT/tools/crapper"

build_before() {
  rm -rf "$WORK/before-src"
  mkdir -p "$WORK/before-src"
  git -C "$ROOT" archive "$BASE" tools/crapper | tar -x -C "$WORK/before-src" || return 1
  cargo build --release --quiet --manifest-path "$WORK/before-src/tools/crapper/Cargo.toml" || return 1
}

build_after() {
  cargo build --release --quiet --manifest-path "$CRATE/Cargo.toml" || return 1
}

# record <phase> <binary> <base binary or ->
record() {
  local phase=$1 bin=$2 before=$3
  python3.12 - "$ROOT" "$WORK" "$phase" "$bin" "$BASE" <<'PY'
import os, re, shutil, subprocess, sys, tomllib
from pathlib import Path

root, work, phase, bin_path, base = Path(sys.argv[1]), Path(sys.argv[2]), sys.argv[3], sys.argv[4], sys.argv[5]
crate = root / "tools" / "crapper"
out = work / "out" / phase
GIT_ENV = {
    "GIT_AUTHOR_NAME": "parity", "GIT_AUTHOR_EMAIL": "parity@example.invalid",
    "GIT_COMMITTER_NAME": "parity", "GIT_COMMITTER_EMAIL": "parity@example.invalid",
    "GIT_AUTHOR_DATE": "2000-01-01T00:00:00+0000", "GIT_COMMITTER_DATE": "2000-01-01T00:00:00+0000",
}
INLINE = {
    "tsx": """\
export function Badge(props: { label: string }) {
  return <span className="badge">{props.label}</span>;
}

export function Count({ n }: { n: number }) {
  if (n > 10) {
    return <b>{n}</b>;
  }
  return <i>{n}</i>;
}
""",
}
CORPUS = {
    "python": ("python/src/pricing.py", "py", ")"),
    "java": ("java/src/main/java/demo/pkg/Board.java", "java", "}"),
    "go": ("go/calc/calc.go", "go", "}"),
    "typescript": ("typescript/src/api/users.ts", "ts", "}"),
    "tsx": (None, "tsx", "}"),
    "javascript": ("javascript/src/a.js", "js", "}"),
    "rust": ("rust/src/lib.rs", "rs", "}"),
}
STRAY = {
    "py": r"^def ", "java": r"^\s*public .*\)\s*\{",
    "go": r"^func ", "ts": r"^export function ", "tsx": r"^export function ",
    "js": r"^export function ", "rs": r"^pub fn ",
}

def setup(commands, project):
    for command in commands:
        subprocess.run(["sh", "-c", command], cwd=project, env={**os.environ, **GIT_ENV}, check=True)

def run_env(run, project):
    env = dict(os.environ)
    stubs = project / ".stubs"
    if stubs.is_dir():
        env["PATH"] = f"{stubs}{os.pathsep}{env.get('PATH', '')}"
    for entry in run.get("env") or []:
        name, _, value = entry.partition("=")
        env[name] = value.replace("{project}", str(project))
    return env

def metrics_root(project, args):
    if "--root" in args:
        index = args.index("--root")
        if index + 1 < len(args):
            return project / args[index + 1]
    return project

def run_case(name, binary, project, args, env):
    done = subprocess.run([binary, *args], cwd=project, capture_output=True, env=env)
    edn = metrics_root(project, args) / ".metrics" / "crap.edn"
    target = out / f"{name}-unchanged"
    shutil.rmtree(target, ignore_errors=True)
    target.mkdir(parents=True)
    (target / "stdout").write_bytes(done.stdout)
    (target / "stderr").write_bytes(done.stderr)
    (target / "exit").write_text(f"{done.returncode}\n", encoding="utf-8")
    if edn.is_file():
        shutil.copyfile(edn, target / "crap.edn")
    else:
        (target / "crap.edn.absent").write_text("no .metrics/crap.edn\n", encoding="utf-8")

def corpus():
    base = crate / "parity" / "fixtures"
    root = work / "corpus"
    shutil.rmtree(root, ignore_errors=True)
    root.mkdir(parents=True)
    for grammar, (rel, ext, close) in CORPUS.items():
        text = INLINE[grammar] if rel is None else (base / rel).read_text(encoding="utf-8")
        cut = text.rfind(close)
        assert cut >= 0, (grammar, close)
        cases = {
            "missing-close": text[:cut] + text[cut + 1:],
            "open-string": text + '\n"unterminated\n',
            "stray-token": stray(text, ext),
        }
        for error, body in cases.items():
            (root / f"{grammar}-{error}.{ext}").write_text(body, encoding="utf-8")
    return root

def stray(text, ext):
    lines = text.splitlines(keepends=True)
    for index, line in enumerate(lines):
        if re.search(STRAY[ext], line):
            lines.insert(index + 1, "@@@\n")
            return "".join(lines)
    lines.insert(1, "@@@\n")
    return "".join(lines)

def tools_copy():
    copy = work / "cases" / "tools-copy"
    shutil.rmtree(copy, ignore_errors=True)
    copy.mkdir(parents=True)
    archive = subprocess.run(["git", "-C", str(root), "archive", base, "tools"], capture_output=True, check=True).stdout
    subprocess.run(["tar", "-x", "-C", str(copy)], input=archive, check=True)
    return copy

runs = tomllib.load(open(crate / "parity" / "coverage.toml", "rb"))["run"]
shutil.rmtree(out, ignore_errors=True)
for run in runs:
    if run.get("requires"):
        continue
    rid = run["id"]
    project = work / "cases" / rid / "project"
    shutil.rmtree(work / "cases" / rid, ignore_errors=True)
    project.mkdir(parents=True)
    shutil.copytree(crate / "parity" / "fixtures" / run["fixture"], project, dirs_exist_ok=True)
    setup(run.get("setup") or [], project)
    run_case(rid, bin_path, project, list(run.get("args") or []), run_env(run, project))

tools = tools_copy()
run_case("tools-copy", bin_path, tools, ["--no-coverage"], dict(os.environ))

root = corpus()
for path in sorted(root.iterdir()):
    run_case(path.stem, bin_path, root, ["--no-coverage", str(path)], dict(os.environ))

if phase == "after":
    def same(left, right):
        if left.is_file() != right.is_file():
            return False
        return not left.is_file() or subprocess.run(["cmp", "-s", str(left), str(right)]).returncode == 0
    before_dir = work / "out" / "before"
    old_names = {path.name for path in before_dir.iterdir()} if before_dir.is_dir() else set()
    new_names = {path.name for path in out.iterdir()}
    differed = 0
    for name in sorted(old_names | new_names):
        old, case = before_dir / name, out / name
        ok = old.is_dir() and case.is_dir() and same(old / "exit", case / "exit") and same(old / "stdout", case / "stdout") and same(old / "crap.edn", case / "crap.edn") and same(old / "crap.edn.absent", case / "crap.edn.absent")
        differed += 0 if ok else 1
        print(f"case {name}: {'same' if ok else 'DIFFERS'}")
    print(f"result: {len(old_names | new_names)} cases, {differed} differ")
    if differed:
        raise SystemExit(1)
PY
}

case "$MODE" in
  before)
    build_before && record before "$WORK/before-src/tools/crapper/target/release/crapper" -
    ;;
  after)
    build_after && record after "$CRATE/target/release/crapper" "$WORK/before-src/tools/crapper/target/release/crapper"
    ;;
  all)
    build_before && record before "$WORK/before-src/tools/crapper/target/release/crapper" - &&
      build_after && record after "$CRATE/target/release/crapper" "$WORK/before-src/tools/crapper/target/release/crapper"
    ;;
esac
