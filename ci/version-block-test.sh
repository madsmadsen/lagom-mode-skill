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

need_version() {
  awk -v tool="$1" '$1 == "need" && $2 == tool { print $3; exit }' "$block"
}

write_all_needs() {
  local out="$1"
  local ver="$2"
  awk -v ver="$ver" '
    $1 == "need" { print "need " $2 " " ver; next }
    { print }' "$block" > "$out"
}

bump_minor() {
  local v="$1"
  local major="${v%%.*}"
  local rest="${v#*.}"
  local minor="${rest%%.*}"
  printf '%s.%s.0\n' "$major" "$((10#$minor + 1))"
}

bump_patch() {
  local v="$1"
  local major="${v%%.*}"
  local rest="${v#*.}"
  local minor="${rest%%.*}"
  local patch="${rest#*.}"
  printf '%s.%s.%s\n' "$major" "$minor" "$((10#$patch + 1))"
}

bump_major() {
  local v="$1"
  local major="${v%%.*}"
  printf '%s.0.0\n' "$((10#$major + 1))"
}

need_crapper="$(need_version crapper)"
need_dryer="$(need_version dryer)"
need_mutator="$(need_version mutator)"
need_major="${need_crapper%%.*}"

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
  script="$2"
  name="$3"
  want_code="$4"
  want_lines="$5"
  want_text="$6"
  out="$(PATH="$dir:/usr/bin:/bin" sh "$script" 2>&1)"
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
write_tool "$dir" crapper "$need_crapper"
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" minimum-version-passes 0 0 ""

dir="$tmp/newer-minor-passes"
mkdir -p "$dir"
write_tool "$dir" crapper "$(bump_minor "$need_crapper")"
write_tool "$dir" dryer "$(bump_minor "$need_dryer")"
write_tool "$dir" mutator "$(bump_minor "$need_mutator")"
check "$dir" "$block" newer-minor-passes 0 0 ""

dir="$tmp/newer-patch-passes"
mkdir -p "$dir"
write_tool "$dir" crapper "$(bump_patch "$need_crapper")"
write_tool "$dir" dryer "$(bump_patch "$need_dryer")"
write_tool "$dir" mutator "$(bump_patch "$need_mutator")"
check "$dir" "$block" newer-patch-passes 0 0 ""

dir="$tmp/other-major-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "$(bump_major "$need_crapper")"
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" other-major-fails 1 1 "another major number"

too_old_block="$tmp/block-too-old.sh"
write_all_needs "$too_old_block" "${need_major}.5.5"
dir="$tmp/too-old-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "${need_major}.4.9"
write_tool "$dir" dryer "${need_major}.5.4"
write_tool "$dir" mutator "${need_major}.5.5"
check "$dir" "$too_old_block" too-old-fails 1 2 "older than the minimum"

two_digit_block="$tmp/block-two-digit.sh"
write_all_needs "$two_digit_block" "${need_major}.9.0"
dir="$tmp/two-digit-minor-passes"
mkdir -p "$dir"
write_tool "$dir" crapper "${need_major}.10.0"
write_tool "$dir" dryer "${need_major}.10.0"
write_tool "$dir" mutator "${need_major}.10.0"
check "$dir" "$two_digit_block" two-digit-minor-passes 0 0 ""

dir="$tmp/no-version-option-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "$need_crapper"
write_tool "$dir" dryer "$need_dryer"
write_no_version_tool "$dir" mutator
check "$dir" "$block" no-version-option-fails 1 1 "does not know --version"

dir="$tmp/tool-missing-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "$need_crapper"
write_tool "$dir" dryer "$need_dryer"
check "$dir" "$block" tool-missing-fails 1 1 "mutator is missing"

dir="$tmp/empty-version-fails"
mkdir -p "$dir"
write_tool "$dir" crapper ""
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" empty-version-fails 1 1 "unexpected version"

dir="$tmp/one-part-version-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "1"
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" one-part-version-fails 1 1 "unexpected version"

dir="$tmp/huge-major-version-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "99999999999999999999.0.0"
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" huge-major-version-fails 1 1 "another major number"

dir="$tmp/huge-minor-version-passes"
mkdir -p "$dir"
write_tool "$dir" crapper "${need_major}.99999999999999999999.0"
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" huge-minor-version-passes 0 0 ""

dir="$tmp/four-part-version-fails"
mkdir -p "$dir"
write_tool "$dir" crapper "${need_major}.0.0.1"
write_tool "$dir" dryer "$need_dryer"
write_tool "$dir" mutator "$need_mutator"
check "$dir" "$block" four-part-version-fails 1 1 "unexpected version"

if [ "$failures" -ne 0 ]; then
  exit 1
fi
exit 0
