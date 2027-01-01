#!/usr/bin/env bash
# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
#
# Tests the version block of skills/lagom-mode/SKILL.md with small fake tools
# on the PATH (SK-37). It prints PASS <case> or FAIL <case> for each case and
# exits 1 if a case fails.

set -u

root="$(cd "$(dirname "$0")/.." && pwd)"
failures=0
tmp="$(mktemp -d "${TMPDIR:-/tmp}/version-block-test.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

block="$tmp/block.sh"
awk -v out="$block" '
  /^```sh$/ { in_block = 1; buf = ""; next }
  in_block && /^```$/ {
    if (buf ~ /need crapper /) {
      printf "%s", buf > out
      close(out)
      done = 1
      exit
    }
    in_block = 0
    next
  }
  in_block { buf = buf $0 "\n" }
  END { exit !done }
' "$root/skills/lagom-mode/SKILL.md"

if [ ! -s "$block" ]; then
  printf 'FAIL block-extraction\n' >&2
  printf 'the version block of skills/lagom-mode/SKILL.md was not found\n' >&2
  exit 1
fi

write_tool() {
  dir="$1"
  name="$2"
  version="$3"
  {
    printf '#!/bin/sh\n'
    printf 'if [ "$1" = "--version" ]; then\n'
    printf '  echo "%s %s (rust)"\n' "$name" "$version"
    printf '  exit 0\n'
    printf 'fi\n'
    printf 'echo "Unknown option: $1" >&2\n'
    printf 'exit 1\n'
  } > "$dir/$name"
  chmod +x "$dir/$name"
}

write_no_version_tool() {
  dir="$1"
  name="$2"
  printf '#!/bin/sh\necho "%s does not know --version" >&2\nexit 1\n' "$name" > "$dir/$name"
  chmod +x "$dir/$name"
}

check() {
  dir="$1"
  name="$2"
  want_code="$3"
  want_lines="$4"
  want_text="$5"
  out="$(PATH="$dir:/usr/bin:/bin" sh "$block" 2>&1)"
  code=$?
  lines="$(printf '%s\n' "$out" | grep -c '[^[:space:]]' || true)"
  ok=1
  [ "$code" -eq "$want_code" ] || ok=0
  [ "$lines" -eq "$want_lines" ] || ok=0
  case "$out" in
    *"$want_text"*) ;;
    *) ok=0 ;;
  esac
  if [ "$ok" -eq 1 ]; then
    printf 'PASS %s\n' "$name"
  else
    printf 'FAIL %s\n' "$name"
    failures=$((failures + 1))
    printf '  exit %s (want %s), lines %s (want %s), output: %s\n' \
      "$code" "$want_code" "$lines" "$want_lines" "$out" >&2
  fi
}

dir="$tmp/minimum-version-passes"
mkdir -p "$dir"
write_tool "$dir" crapper 1.0.0
write_tool "$dir" dryer 1.0.0
write_tool "$dir" mutator 1.0.0
check "$dir" minimum-version-passes 0 0 ""

dir="$tmp/newer-minor-passes"
mkdir -p "$dir"
write_tool "$dir" crapper 1.2.0
write_tool "$dir" dryer 1.2.0
write_tool "$dir" mutator 1.2.0
check "$dir" newer-minor-passes 0 0 ""

dir="$tmp/newer-patch-passes"
mkdir -p "$dir"
write_tool "$dir" crapper 1.0.1
write_tool "$dir" dryer 1.0.1
write_tool "$dir" mutator 1.0.1
check "$dir" newer-patch-passes 0 0 ""

dir="$tmp/other-major-fails"
mkdir -p "$dir"
write_tool "$dir" crapper 2.0.0
write_tool "$dir" dryer 1.0.0
write_tool "$dir" mutator 1.0.0
check "$dir" other-major-fails 1 1 "another major number"

dir="$tmp/too-old-fails"
mkdir -p "$dir"
write_tool "$dir" crapper 1.0.0
write_tool "$dir" dryer 0.9.0
write_tool "$dir" mutator 1.0.0
check "$dir" too-old-fails 1 1 "older than the minimum"

dir="$tmp/two-digit-minor-passes"
mkdir -p "$dir"
write_tool "$dir" crapper 1.10.0
write_tool "$dir" dryer 1.10.0
write_tool "$dir" mutator 1.10.0
check "$dir" two-digit-minor-passes 0 0 ""

dir="$tmp/no-version-option-fails"
mkdir -p "$dir"
write_tool "$dir" crapper 1.0.0
write_tool "$dir" dryer 1.0.0
write_no_version_tool "$dir" mutator
check "$dir" no-version-option-fails 1 1 "does not know --version"

dir="$tmp/tool-missing-fails"
mkdir -p "$dir"
write_tool "$dir" crapper 1.0.0
write_tool "$dir" dryer 1.0.0
check "$dir" tool-missing-fails 1 1 "mutator is missing"

if [ "$failures" -ne 0 ]; then
  exit 1
fi
exit 0
