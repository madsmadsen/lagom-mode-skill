#!/usr/bin/env bash
# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
#
# Checks the versions of the skills, the tools, and the set (RL-1, RL-2).
# Usage: scripts/check-version.sh [--release]

set -u

root="$(cd "$(dirname "$0")/.." && pwd)"
errfile="$(mktemp "${TMPDIR:-/tmp}/check-version.XXXXXX")" || {
  printf 'cannot create a temporary file\n' >&2
  exit 1
}
trap 'rm -f "$errfile"' EXIT
status=0
release=0
if [ "${1:-}" = "--release" ]; then
  release=1
elif [ -n "${1:-}" ]; then
  printf 'usage: %s [--release]\n' "$0" >&2
  exit 2
fi

problem() {
  printf '%s\n' "$1" >&2
  status=1
}

major_of() {
  printf '%s\n' "${1%%.*}"
}

minor_of() {
  local rest="${1#*.}"
  printf '%s\n' "${rest%%.*}"
}

patch_of() {
  local rest="${1#*.}"
  printf '%s\n' "${rest#*.}"
}

valid_version() {
  case "$1" in
    ""|*[!0-9.]*|.*|*..*|*.) return 1 ;;
  esac
  case "$1" in
    *.*.*) ;;
    *) return 1 ;;
  esac
  case "$(patch_of "$1")" in
    *.*) return 1 ;;
  esac
  [ -n "$(major_of "$1")" ] && [ -n "$(minor_of "$1")" ] && [ -n "$(patch_of "$1")" ]
}

version_gt() {
  if [ "$(major_of "$1")" -gt "$(major_of "$2")" ]; then return 0; fi
  if [ "$(major_of "$1")" -lt "$(major_of "$2")" ]; then return 1; fi
  if [ "$(minor_of "$1")" -gt "$(minor_of "$2")" ]; then return 0; fi
  if [ "$(minor_of "$1")" -lt "$(minor_of "$2")" ]; then return 1; fi
  [ "$(patch_of "$1")" -gt "$(patch_of "$2")" ]
}

# The step from $1 to $2: 3 major, 2 minor, 1 patch, 0 when $2 is not higher.
version_step() {
  if ! version_gt "$2" "$1"; then
    printf '0\n'
  elif [ "$(major_of "$2")" -gt "$(major_of "$1")" ]; then
    printf '3\n'
  elif [ "$(minor_of "$2")" -gt "$(minor_of "$1")" ]; then
    printf '2\n'
  else
    printf '1\n'
  fi
}

skill_version_stdin() {
  awk '
    NR == 1 && $0 == "---" { in_front = 1; next }
    in_front && $0 == "---" { exit }
    in_front {
      line = $0
      sub(/^[[:space:]]+/, "", line)
      if (line ~ /^version:[[:space:]]*/) {
        sub(/^version:[[:space:]]*/, "", line)
        sub(/[[:space:]]+$/, "", line)
        print line
        exit
      }
    }'
}

skill_version() {
  skill_version_stdin < "$1"
}

skill_min_stdin() {
  awk '
    NR == 1 && $0 == "---" { in_front = 1; next }
    in_front && $0 == "---" { exit }
    in_front {
      line = $0
      sub(/^[[:space:]]+/, "", line)
      if (line ~ /^min-tool-version:[[:space:]]*/) {
        sub(/^min-tool-version:[[:space:]]*/, "", line)
        sub(/[[:space:]]+$/, "", line)
        print line
        exit
      }
    }'
}

skill_min() {
  skill_min_stdin < "$1"
}

cargo_version_stdin() {
  awk '
    /^\[package\]/ { in_pkg = 1; next }
    /^\[/ { in_pkg = 0 }
    in_pkg && /^version = "/ {
      line = $0
      sub(/^version = "/, "", line)
      sub(/"$/, "", line)
      print line
      exit
    }'
}

cargo_version() {
  cargo_version_stdin < "$1"
}

lock_version() {
  awk -v want="$2" '
    /^\[\[package\]\]/ { name = ""; in_pkg = 1; next }
    in_pkg && /^name = "/ {
      line = $0
      sub(/^name = "/, "", line)
      sub(/"$/, "", line)
      name = line
      next
    }
    in_pkg && /^version = "/ {
      if (name == want) {
        line = $0
        sub(/^version = "/, "", line)
        sub(/"$/, "", line)
        print line
        exit
      }
      in_pkg = 0
    }' "$1"
}

blood_version() {
  awk '
    match($0, /version:[[:space:]]*"[^"]*"/) {
      text = substr($0, RSTART, RLENGTH)
      sub(/^version:[[:space:]]*"/, "", text)
      sub(/"$/, "", text)
      print text
      exit
    }' "$1"
}

section_of() {
  awk -v wanted="$2" '
    $0 == "## " wanted { found = 1; next }
    found && /^## / { exit }
    found { print }' "$1"
}

changelog_row_ok() {
  printf '%s\n' "$1" | grep -Fqx -- "| $2 | $3 |"
}

git_skill_version() {
  local content
  content="$(git -C "$root" show "$1:skills/$2/SKILL.md" 2>"$errfile")" || return 1
  printf '%s\n' "$content" | skill_version_stdin
}

git_tool_version() {
  local content
  content="$(git -C "$root" show "$1:tools/$2/Cargo.toml" 2>"$errfile")" || return 1
  printf '%s\n' "$content" | cargo_version_stdin
}

tool_changed() {
  printf '%s\n' "$1" | awk -v prefix="tools/$2/" '
    index($0, prefix) == 1 {
      rest = substr($0, length(prefix) + 1)
      if (rest ~ /^tests\// || rest ~ /^parity\//) next
      if (rest == "README.md" || rest == "LICENSE" || rest == "LOG.md") next
      found = 1
      exit
    }
    END { exit !found }'
}

if [ ! -f "$root/VERSION" ]; then
  problem "VERSION: missing"
  exit 1
fi
set_version="$(tr -d '[:space:]' < "$root/VERSION")"
if ! valid_version "$set_version"; then
  problem "VERSION: not a version"
  exit 1
fi
set_major="$(major_of "$set_version")"

for skill in lagom-mode crapper dryer mutator; do
  file="$root/skills/$skill/SKILL.md"
  if [ ! -f "$file" ]; then
    problem "skills/$skill/SKILL.md: missing"
    continue
  fi
  version="$(skill_version "$file")"
  if ! valid_version "$version"; then
    problem "skills/$skill/SKILL.md: missing metadata.version"
    continue
  fi
  if [ "$(major_of "$version")" -ne "$set_major" ]; then
    problem "skills/$skill/SKILL.md: major $version differs from VERSION $set_version"
  fi
done

for tool in crapper dryer mutator; do
  cargo="$root/tools/$tool/Cargo.toml"
  if [ ! -f "$cargo" ]; then
    problem "tools/$tool/Cargo.toml: missing"
    continue
  fi
  version="$(cargo_version "$cargo")"
  if ! valid_version "$version"; then
    problem "tools/$tool/Cargo.toml: missing version"
    continue
  fi
  if [ "$(major_of "$version")" -ne "$set_major" ]; then
    problem "tools/$tool/Cargo.toml: major $version differs from VERSION $set_version"
  fi
  lock="$root/tools/$tool/Cargo.lock"
  if [ ! -f "$lock" ]; then
    problem "tools/$tool/Cargo.lock: missing"
  else
    lock_ver="$(lock_version "$lock" "$tool")"
    if [ -z "$lock_ver" ]; then
      problem "tools/$tool/Cargo.lock: no package $tool"
    elif [ "$lock_ver" != "$version" ]; then
      problem "tools/$tool/Cargo.lock: version $lock_ver differs from $version in tools/$tool/Cargo.toml"
    fi
  fi
  blood="$root/tools/$tool/blood/package.blood"
  if [ -f "$blood" ]; then
    blood_ver="$(blood_version "$blood")"
    if [ -z "$blood_ver" ]; then
      problem "tools/$tool/blood/package.blood: no version"
    elif [ "$blood_ver" != "$version" ]; then
      problem "tools/$tool/blood/package.blood: version $blood_ver differs from $version in tools/$tool/Cargo.toml"
    fi
  fi
done

changelog="$root/CHANGELOG.md"
if [ ! -f "$changelog" ]; then
  problem "CHANGELOG.md: missing"
else
  section="$(section_of "$changelog" "$set_version")"
  if [ -z "$section" ]; then
    problem "CHANGELOG.md: no entry for set version $set_version"
  else
    for skill in lagom-mode crapper dryer mutator; do
      file="$root/skills/$skill/SKILL.md"
      [ -f "$file" ] || continue
      version="$(skill_version "$file")"
      valid_version "$version" || continue
      changelog_row_ok "$section" "$skill skill" "$version" ||
        problem "CHANGELOG.md: entry for $set_version lacks $skill skill $version"
    done
    for tool in crapper dryer mutator; do
      cargo="$root/tools/$tool/Cargo.toml"
      [ -f "$cargo" ] || continue
      version="$(cargo_version "$cargo")"
      valid_version "$version" || continue
      changelog_row_ok "$section" "$tool tool" "$version" ||
        problem "CHANGELOG.md: entry for $set_version lacks $tool tool $version"
    done
  fi
fi

for tool in crapper dryer mutator; do
  skillfile="$root/skills/$tool/SKILL.md"
  cargo="$root/tools/$tool/Cargo.toml"
  [ -f "$skillfile" ] || continue
  minimum="$(skill_min "$skillfile")"
  if ! valid_version "$minimum"; then
    problem "skills/$tool/SKILL.md: missing metadata.min-tool-version"
    continue
  fi
  [ -f "$cargo" ] || continue
  version="$(cargo_version "$cargo")"
  if valid_version "$version" && version_gt "$minimum" "$version"; then
    problem "skills/$tool/SKILL.md: min-tool-version $minimum is higher than $tool $version"
  elif valid_version "$version" && [ "$(major_of "$minimum")" -ne "$(major_of "$version")" ]; then
    problem "skills/$tool/SKILL.md: min-tool-version $minimum has another major number than $tool $version"
  fi
done

lagom="$root/skills/lagom-mode/SKILL.md"
if [ -f "$lagom" ]; then
  for tool in crapper dryer mutator; do
    need="$(awk -v tool="$tool" '$1 == "need" && $2 == tool { print $3; exit }' "$lagom")"
    if [ -z "$need" ]; then
      problem "skills/lagom-mode/SKILL.md: no need line for $tool"
      continue
    fi
    if ! valid_version "$need"; then
      problem "skills/lagom-mode/SKILL.md: bad need line for $tool: $need"
      continue
    fi
    cargo="$root/tools/$tool/Cargo.toml"
    if [ -f "$cargo" ]; then
      version="$(cargo_version "$cargo")"
      if valid_version "$version" && version_gt "$need" "$version"; then
        problem "skills/lagom-mode/SKILL.md: need $tool $need is higher than $tool $version"
      elif valid_version "$version" && [ "$(major_of "$need")" -ne "$(major_of "$version")" ]; then
        problem "skills/lagom-mode/SKILL.md: need $tool $need has another major number than $tool $version"
      fi
    fi
    skillfile="$root/skills/$tool/SKILL.md"
    if [ -f "$skillfile" ]; then
      minimum="$(skill_min "$skillfile")"
      if valid_version "$minimum" && [ "$minimum" != "$need" ]; then
        problem "skills/lagom-mode/SKILL.md: need $tool $need differs from metadata.min-tool-version $minimum in skills/$tool/SKILL.md"
        problem "skills/$tool/SKILL.md: metadata.min-tool-version $minimum differs from need $tool $need in skills/lagom-mode/SKILL.md"
      fi
    fi
  done
fi

if [ "$release" -eq 1 ]; then
  if ! tag_list="$(git -C "$root" tag --list 'v*' --sort=-version:refname 2>"$errfile")"; then
    problem "git: cannot list release tags: $(cat "$errfile")"
    exit 1
  fi
  tag="$(printf '%s\n' "$tag_list" | head -n 1)"
  if [ -n "$tag" ]; then
    if ! changed="$(set -o pipefail; git -C "$root" diff --no-renames --name-only -z "$tag" -- 2>"$errfile" | tr '\000' '\n')"; then
      problem "git: cannot compare with $tag: $(cat "$errfile")"
      exit 1
    fi
    if ! old_set="$(git -C "$root" show "$tag:VERSION" 2>"$errfile")"; then
      problem "git: cannot read VERSION at $tag: $(cat "$errfile")"
      exit 1
    fi
    old_set="$(printf '%s\n' "$old_set" | tr -d '[:space:]')"
    if ! valid_version "$old_set"; then
      old_set="0.0.0"
    fi
    max_step=0
    for skill in lagom-mode crapper dryer mutator; do
      if printf '%s\n' "$changed" | grep -q "^skills/$skill/"; then
        if ! old_version="$(git_skill_version "$tag" "$skill")"; then
          problem "git: cannot read skills/$skill/SKILL.md at $tag: $(cat "$errfile")"
          exit 1
        fi
        if ! valid_version "$old_version"; then
          old_version="0.0.0"
        fi
        new_version="$(skill_version "$root/skills/$skill/SKILL.md" 2>/dev/null || true)"
        if valid_version "$new_version"; then
          step="$(version_step "$old_version" "$new_version")"
          if [ "$step" -eq 0 ]; then
            problem "skills/$skill/SKILL.md: changed since $tag but its version $new_version is not higher than $old_version"
          elif [ "$step" -gt "$max_step" ]; then
            max_step="$step"
          fi
        fi
      fi
    done
    for tool in crapper dryer mutator; do
      if tool_changed "$changed" "$tool"; then
        if ! old_version="$(git_tool_version "$tag" "$tool")"; then
          problem "git: cannot read tools/$tool/Cargo.toml at $tag: $(cat "$errfile")"
          exit 1
        fi
        if ! valid_version "$old_version"; then
          old_version="0.0.0"
        fi
        new_version="$(cargo_version "$root/tools/$tool/Cargo.toml" 2>/dev/null || true)"
        if valid_version "$new_version"; then
          step="$(version_step "$old_version" "$new_version")"
          if [ "$step" -eq 0 ]; then
            problem "tools/$tool/Cargo.toml: changed since $tag but its version $new_version is not higher than $old_version"
          elif [ "$step" -gt "$max_step" ]; then
            max_step="$step"
          fi
        fi
      fi
    done
    if printf '%s\n' "$changed" | grep -qx 'install.sh'; then
      if [ "$max_step" -lt 1 ]; then
        max_step=1
      fi
    fi
    if [ "$max_step" -gt 0 ]; then
      set_step="$(version_step "$old_set" "$set_version")"
      if [ "$set_step" -eq 0 ]; then
        problem "VERSION: $set_version is not higher than $old_set at $tag"
      elif [ "$set_step" -lt "$max_step" ]; then
        problem "VERSION: $set_version goes up by less than the largest part step ($max_step) since $tag"
      fi
    fi
  fi
fi

exit "$status"
