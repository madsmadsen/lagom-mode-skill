#!/usr/bin/env bash
# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
#
# Tests scripts/check-version.sh on temporary copies of the repository, one
# change at a time (RL-1, RL-2). It prints PASS <case> or FAIL <case> for each
# case and exits 1 if a case fails.

set -u

root="$(cd "$(dirname "$0")/.." && pwd)"
git_bin="$(command -v git)"
failures=0
tmp="$(mktemp -d "${TMPDIR:-/tmp}/check-version-test.XXXXXX")"
trap 'rm -rf "$tmp"' EXIT

setver="$(tr -d '[:space:]' < "$root/VERSION")"
set_major="${setver%%.*}"
set_rest="${setver#*.}"
set_minor="${set_rest%%.*}"
set_patch="${set_rest#*.}"
next_major=$((10#$set_major + 1))
next_minor=$((10#$set_minor + 1))
next_patch=$((10#$set_patch + 1))
other_minor="${set_major}.${next_minor}.${next_patch}"
higher_major="${next_major}.0.0"
higher_minor="${set_major}.${next_minor}.0"
higher_patch="${set_major}.${set_minor}.${next_patch}"

base="$tmp/base"
mkdir -p "$base/scripts" "$base/skills" "$base/tools"
cp "$root/scripts/check-version.sh" "$base/scripts/check-version.sh"
cp "$root/VERSION" "$base/VERSION"
cp "$root/CHANGELOG.md" "$base/CHANGELOG.md"
printf '#!/bin/sh\nexit 0\n' > "$base/install.sh"
for skill in lagom-mode crapper dryer mutator; do
  mkdir -p "$base/skills/$skill"
  cp "$root/skills/$skill/SKILL.md" "$base/skills/$skill/SKILL.md"
done
printf 'note\n' > "$base/skills/dryer/notes.md"
for tool in crapper dryer mutator; do
  mkdir -p "$base/tools/$tool/src" "$base/tools/$tool/tests" "$base/tools/$tool/parity"
  cp "$root/tools/$tool/Cargo.toml" "$base/tools/$tool/Cargo.toml"
  cp "$root/tools/$tool/Cargo.lock" "$base/tools/$tool/Cargo.lock"
  cp "$root/tools/$tool/README.md" "$base/tools/$tool/README.md"
  cp "$root/tools/$tool/LICENSE" "$base/tools/$tool/LICENSE"
  cp "$root/tools/$tool/LOG.md" "$base/tools/$tool/LOG.md"
  printf 'source\n' > "$base/tools/$tool/src/probe.txt"
  printf 'test\n' > "$base/tools/$tool/tests/probe.txt"
  printf 'parity\n' > "$base/tools/$tool/parity/probe.txt"
done
git -C "$base" init -q
git -C "$base" add -A
git -C "$base" -c user.name=test -c user.email=test@example.invalid commit -qm base
git -C "$base" tag "v$setver"

new_copy() {
  dir="$tmp/$1"
  mkdir -p "$dir"
  cp -R "$base/." "$dir/"
}

set_lock_version() {
  file="$1"
  pkg="$2"
  ver="$3"
  awk -v pkg="$pkg" -v ver="$ver" '
    /^\[\[package\]\]/ { name = ""; in_pkg = 1 }
    in_pkg && /^name = "/ {
      line = $0
      sub(/^name = "/, "", line)
      sub(/"$/, "", line)
      name = line
    }
    in_pkg && name == pkg && /^version = "/ {
      print "version = \"" ver "\""
      in_pkg = 0
      next
    }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

set_tool_version() {
  dir="$1"
  tool="$2"
  ver="$3"
  cargo="$dir/tools/$tool/Cargo.toml"
  awk -v ver="$ver" '
    !done && /^version = "/ { print "version = \"" ver "\""; done = 1; next }
    { print }' "$cargo" > "$cargo.tmp" && mv "$cargo.tmp" "$cargo"
  set_lock_version "$dir/tools/$tool/Cargo.lock" "$tool" "$ver"
}

set_skill_version() {
  file="$1/skills/$2/SKILL.md"
  ver="$3"
  awk -v ver="$ver" '
    NR == 1 && $0 == "---" { front = 1; print; next }
    front && $0 == "---" { front = 0; print; next }
    front && /^[[:space:]]+version:/ { print "  version: " ver; next }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

set_skill_min() {
  file="$1/skills/$2/SKILL.md"
  ver="$3"
  awk -v ver="$ver" '
    NR == 1 && $0 == "---" { front = 1; print; next }
    front && $0 == "---" { front = 0; print; next }
    front && /^[[:space:]]+min-tool-version:/ { print "  min-tool-version: " ver; next }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

set_need() {
  file="$1/skills/lagom-mode/SKILL.md"
  tool="$2"
  ver="$3"
  awk -v tool="$tool" -v ver="$ver" '
    $1 == "need" && $2 == tool { print "need " tool " " ver; next }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

skill_version() {
  awk '
    NR == 1 && $0 == "---" { front = 1; next }
    front && $0 == "---" { exit }
    front && /^[[:space:]]+version:/ {
      sub(/^[[:space:]]+version:[[:space:]]*/, "")
      sub(/[[:space:]]+$/, "")
      print
      exit
    }' "$1/skills/$2/SKILL.md"
}

tool_version() {
  awk '
    /^version = "/ {
      sub(/^version = "/, "")
      sub(/"$/, "")
      print
      exit
    }' "$1/tools/$2/Cargo.toml"
}

set_set_version() {
  printf '%s\n' "$2" > "$1/VERSION"
}

replace_exact() {
  file="$1"
  old="$2"
  new="$3"
  awk -v old="$old" -v new="$new" '$0 == old { print new; next } { print }' \
    "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

remove_changelog_part() {
  file="$1/CHANGELOG.md"
  prefix="| $2 |"
  awk -v prefix="$prefix" 'index($0, prefix) == 1 { next } { print }' \
    "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

set_changelog_row() {
  file="$1/CHANGELOG.md"
  prefix="| $2 |"
  row="| $2 | $3 |"
  awk -v prefix="$prefix" -v row="$row" '
    index($0, prefix) == 1 { print row; next }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

add_changelog_section() {
  local dir="$1"
  local section="$2"
  shift 2
  {
    printf '\n## %s\n\n' "$section"
    printf '| Part | Version |\n| --- | --- |\n'
    for spec in "$@"; do
      label="${spec%%=*}"
      ver="${spec#*=}"
      printf '| %s | %s |\n' "$label" "$ver"
    done
  } >> "$dir/CHANGELOG.md"
}

git_commit() {
  git -C "$1" add -A
  git -C "$1" -c user.name=test -c user.email=test@example.invalid commit -qm "${2:-change}"
}

report() {
  name="$1"
  want_code="$2"
  got_code="$3"
  pattern="$4"
  ok=1
  [ "$got_code" -eq "$want_code" ] || ok=0
  case "$pattern" in
    "")
      ;;
    *)
      case "$out" in
        *"$pattern"*) ;;
        *) ok=0 ;;
      esac
      ;;
  esac
  if [ "$ok" -eq 1 ]; then
    printf 'PASS %s\n' "$name"
  else
    printf 'FAIL %s\n' "$name"
    failures=$((failures + 1))
    printf '  exit %s (want %s), output: %s\n' "$got_code" "$want_code" "$out" >&2
  fi
}

# 1. correct
new_copy correct
out="$(bash "$tmp/correct/scripts/check-version.sh" 2>&1)"
report correct 0 "$?" ""

# 2. own-minor-and-patch-pass
new_copy own-minor-and-patch-pass
set_tool_version "$tmp/own-minor-and-patch-pass" dryer "$other_minor"
set_changelog_row "$tmp/own-minor-and-patch-pass" "dryer tool" "$other_minor"
out="$(bash "$tmp/own-minor-and-patch-pass/scripts/check-version.sh" 2>&1)"
report own-minor-and-patch-pass 0 "$?" ""

# 3. tool-major-differs
new_copy tool-major-differs
set_tool_version "$tmp/tool-major-differs" crapper "$higher_major"
set_changelog_row "$tmp/tool-major-differs" "crapper tool" "$higher_major"
out="$(bash "$tmp/tool-major-differs/scripts/check-version.sh" 2>&1)"
report tool-major-differs 1 "$?" "tools/crapper/Cargo.toml"

# 4. skill-major-differs
new_copy skill-major-differs
set_skill_version "$tmp/skill-major-differs" crapper "$higher_major"
set_changelog_row "$tmp/skill-major-differs" "crapper skill" "$higher_major"
out="$(bash "$tmp/skill-major-differs/scripts/check-version.sh" 2>&1)"
report skill-major-differs 1 "$?" "skills/crapper/SKILL.md"

# 5. cargo-lock-differs
new_copy cargo-lock-differs
set_lock_version "$tmp/cargo-lock-differs/tools/dryer/Cargo.lock" dryer "$higher_patch"
out="$(bash "$tmp/cargo-lock-differs/scripts/check-version.sh" 2>&1)"
report cargo-lock-differs 1 "$?" "tools/dryer/Cargo.lock"

# 6. package-blood-differs
new_copy package-blood-differs
mkdir -p "$tmp/package-blood-differs/tools/dryer/blood"
printf 'Package {\n    name: "dryer"\n    version: "%s"\n}\n' "$higher_patch" \
  > "$tmp/package-blood-differs/tools/dryer/blood/package.blood"
out="$(bash "$tmp/package-blood-differs/scripts/check-version.sh" 2>&1)"
report package-blood-differs 1 "$?" "tools/dryer/blood/package.blood"

# 7. changelog-missing
new_copy changelog-missing
replace_exact "$tmp/changelog-missing/CHANGELOG.md" "## $setver" "## $higher_major"
out="$(bash "$tmp/changelog-missing/scripts/check-version.sh" 2>&1)"
report changelog-missing 1 "$?" "CHANGELOG.md"

# 8. changelog-part-missing
new_copy changelog-part-missing
remove_changelog_part "$tmp/changelog-part-missing" "dryer tool"
out="$(bash "$tmp/changelog-part-missing/scripts/check-version.sh" 2>&1)"
report changelog-part-missing 1 "$?" "CHANGELOG.md"

# 9. minimum-too-high
new_copy minimum-too-high
set_skill_min "$tmp/minimum-too-high" crapper "$higher_minor"
set_need "$tmp/minimum-too-high" crapper "$higher_minor"
out="$(bash "$tmp/minimum-too-high/scripts/check-version.sh" 2>&1)"
report minimum-too-high 1 "$?" "skills/crapper/SKILL.md"

# 10. minimum-differs-between-skills
new_copy minimum-differs-between-skills
set_need "$tmp/minimum-differs-between-skills" dryer "$higher_minor"
out="$(bash "$tmp/minimum-differs-between-skills/scripts/check-version.sh" 2>&1)"
report minimum-differs-between-skills 1 "$?" "skills/lagom-mode/SKILL.md"

# 11. release-tool-not-raised
new_copy release-tool-not-raised
printf 'changed\n' >> "$tmp/release-tool-not-raised/tools/dryer/src/probe.txt"
git_commit "$tmp/release-tool-not-raised"
out="$(bash "$tmp/release-tool-not-raised/scripts/check-version.sh" --release 2>&1)"
report release-tool-not-raised 1 "$?" "tools/dryer/Cargo.toml"

# 12. release-skill-not-raised
new_copy release-skill-not-raised
printf '\nchanged\n' >> "$tmp/release-skill-not-raised/skills/dryer/SKILL.md"
git_commit "$tmp/release-skill-not-raised"
out="$(bash "$tmp/release-skill-not-raised/scripts/check-version.sh" --release 2>&1)"
report release-skill-not-raised 1 "$?" "skills/dryer/SKILL.md"

# 13. release-set-not-raised
new_copy release-set-not-raised
printf 'changed\n' >> "$tmp/release-set-not-raised/tools/dryer/src/probe.txt"
set_tool_version "$tmp/release-set-not-raised" dryer "$higher_patch"
set_changelog_row "$tmp/release-set-not-raised" "dryer tool" "$higher_patch"
git_commit "$tmp/release-set-not-raised"
out="$(bash "$tmp/release-set-not-raised/scripts/check-version.sh" --release 2>&1)"
report release-set-not-raised 1 "$?" "VERSION"

# 14. release-set-step-too-small
new_copy release-set-step-too-small
dir="$tmp/release-set-step-too-small"
lagom_skill="$(skill_version "$dir" lagom-mode)"
crapper_skill="$(skill_version "$dir" crapper)"
dryer_skill="$(skill_version "$dir" dryer)"
mutator_skill="$(skill_version "$dir" mutator)"
crapper_tool="$(tool_version "$dir" crapper)"
mutator_tool="$(tool_version "$dir" mutator)"
printf 'changed\n' >> "$dir/tools/dryer/src/probe.txt"
set_tool_version "$dir" dryer "$higher_minor"
set_set_version "$dir" "$higher_patch"
add_changelog_section "$dir" "$higher_patch" \
  "lagom-mode skill=$lagom_skill" "crapper skill=$crapper_skill" "dryer skill=$dryer_skill" \
  "mutator skill=$mutator_skill" "crapper tool=$crapper_tool" "dryer tool=$higher_minor" \
  "mutator tool=$mutator_tool"
git_commit "$dir"
out="$(bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-set-step-too-small 1 "$?" "VERSION"

# 15. release-correct-steps-pass
new_copy release-correct-steps-pass
dir="$tmp/release-correct-steps-pass"
lagom_skill="$(skill_version "$dir" lagom-mode)"
crapper_skill="$(skill_version "$dir" crapper)"
mutator_skill="$(skill_version "$dir" mutator)"
crapper_tool="$(tool_version "$dir" crapper)"
dryer_tool="$(tool_version "$dir" dryer)"
mutator_tool="$(tool_version "$dir" mutator)"
printf '\nchanged\n' >> "$dir/skills/dryer/SKILL.md"
set_skill_version "$dir" dryer "$higher_minor"
set_set_version "$dir" "$higher_minor"
add_changelog_section "$dir" "$higher_minor" \
  "lagom-mode skill=$lagom_skill" "crapper skill=$crapper_skill" "dryer skill=$higher_minor" \
  "mutator skill=$mutator_skill" "crapper tool=$crapper_tool" "dryer tool=$dryer_tool" \
  "mutator tool=$mutator_tool"
git_commit "$dir"
out="$(bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-correct-steps-pass 0 "$?" ""

# 16. release-tests-change-passes
new_copy release-tests-change-passes
printf 'changed\n' >> "$tmp/release-tests-change-passes/tools/dryer/tests/probe.txt"
git_commit "$tmp/release-tests-change-passes"
out="$(bash "$tmp/release-tests-change-passes/scripts/check-version.sh" --release 2>&1)"
report release-tests-change-passes 0 "$?" ""

# 17. release-parity-change-passes
new_copy release-parity-change-passes
printf 'changed\n' >> "$tmp/release-parity-change-passes/tools/dryer/parity/probe.txt"
git_commit "$tmp/release-parity-change-passes"
out="$(bash "$tmp/release-parity-change-passes/scripts/check-version.sh" --release 2>&1)"
report release-parity-change-passes 0 "$?" ""

# 18. release-readme-change-passes
new_copy release-readme-change-passes
printf 'changed\n' >> "$tmp/release-readme-change-passes/tools/dryer/README.md"
git_commit "$tmp/release-readme-change-passes"
out="$(bash "$tmp/release-readme-change-passes/scripts/check-version.sh" --release 2>&1)"
report release-readme-change-passes 0 "$?" ""

# 19. release-license-change-passes
new_copy release-license-change-passes
printf 'changed\n' >> "$tmp/release-license-change-passes/tools/dryer/LICENSE"
git_commit "$tmp/release-license-change-passes"
out="$(bash "$tmp/release-license-change-passes/scripts/check-version.sh" --release 2>&1)"
report release-license-change-passes 0 "$?" ""

# 20. release-log-change-passes
new_copy release-log-change-passes
printf 'changed\n' >> "$tmp/release-log-change-passes/tools/dryer/LOG.md"
git_commit "$tmp/release-log-change-passes"
out="$(bash "$tmp/release-log-change-passes/scripts/check-version.sh" --release 2>&1)"
report release-log-change-passes 0 "$?" ""

# 21. release-without-tag-passes
new_copy release-without-tag-passes
git -C "$tmp/release-without-tag-passes" tag -d "v$setver" >/dev/null
printf 'changed\n' >> "$tmp/release-without-tag-passes/tools/dryer/src/probe.txt"
git_commit "$tmp/release-without-tag-passes"
out="$(bash "$tmp/release-without-tag-passes/scripts/check-version.sh" --release 2>&1)"
report release-without-tag-passes 0 "$?" ""

# 22. release-install-change-not-raised
new_copy release-install-change-not-raised
printf 'change\n' >> "$tmp/release-install-change-not-raised/install.sh"
git_commit "$tmp/release-install-change-not-raised"
out="$(bash "$tmp/release-install-change-not-raised/scripts/check-version.sh" --release 2>&1)"
report release-install-change-not-raised 1 "$?" "VERSION"

# 23. release-skill-file-moved-not-raised
new_copy release-skill-file-moved-not-raised
git -C "$tmp/release-skill-file-moved-not-raised" mv skills/dryer/notes.md skills/notes.md
git_commit "$tmp/release-skill-file-moved-not-raised"
out="$(bash "$tmp/release-skill-file-moved-not-raised/scripts/check-version.sh" --release 2>&1)"
report release-skill-file-moved-not-raised 1 "$?" "skills/dryer/SKILL.md"

# 24. release-tool-source-moved-to-tests-not-raised
new_copy release-tool-source-moved-to-tests-not-raised
git -C "$tmp/release-tool-source-moved-to-tests-not-raised" mv \
  tools/dryer/src/probe.txt tools/dryer/tests/moved.txt
git_commit "$tmp/release-tool-source-moved-to-tests-not-raised"
out="$(bash "$tmp/release-tool-source-moved-to-tests-not-raised/scripts/check-version.sh" --release 2>&1)"
report release-tool-source-moved-to-tests-not-raised 1 "$?" "tools/dryer/Cargo.toml"

# 25. minimum-major-differs
new_copy minimum-major-differs
set_skill_min "$tmp/minimum-major-differs" crapper 0.0.0
set_need "$tmp/minimum-major-differs" crapper 0.0.0
out="$(bash "$tmp/minimum-major-differs/scripts/check-version.sh" 2>&1)"
report minimum-major-differs 1 "$?" "skills/crapper/SKILL.md"

# 26. release-git-tag-list-failure-fails
new_copy release-git-tag-list-failure-fails
out="$(GIT_TEST_ASSUME_DIFFERENT_OWNER=1 bash "$tmp/release-git-tag-list-failure-fails/scripts/check-version.sh" --release 2>&1)"
report release-git-tag-list-failure-fails 1 "$?" "git: cannot list release tags"

# 27. release-git-diff-failure-fails
new_copy release-git-diff-failure-fails
dir="$tmp/release-git-diff-failure-fails"
printf 'changed\n' >> "$dir/tools/dryer/src/probe.txt"
git_commit "$dir"
mkdir -p "$tmp/fake-git-diff"
cat > "$tmp/fake-git-diff/git" <<EOF
#!/bin/sh
case "\$*" in
  *" tag --list "*) exec "$git_bin" "\$@" ;;
  *) echo "fatal: fake git diff failure" >&2; exit 128 ;;
esac
EOF
chmod +x "$tmp/fake-git-diff/git"
out="$(PATH="$tmp/fake-git-diff:$PATH" bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-git-diff-failure-fails 1 "$?" "git: cannot compare with v$setver: fatal: fake git diff failure"

# 28. release-non-ascii-skill-file-change-fails
new_copy release-non-ascii-skill-file-change-fails
dir="$tmp/release-non-ascii-skill-file-change-fails"
printf 'note\n' > "$dir/skills/dryer/café.md"
git_commit "$dir"
out="$(bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-non-ascii-skill-file-change-fails 1 "$?" "skills/dryer/SKILL.md"

# 29. release-quoted-tool-file-change-fails
new_copy release-quoted-tool-file-change-fails
dir="$tmp/release-quoted-tool-file-change-fails"
printf 'note\n' > "$dir/tools/dryer/src/q\"uote\\slash.txt"
git_commit "$dir"
out="$(bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-quoted-tool-file-change-fails 1 "$?" "tools/dryer/Cargo.toml"

# 30. release-git-warning-ignored
new_copy release-git-warning-ignored
dir="$tmp/release-git-warning-ignored"
mkdir -p "$tmp/fake-git-warning"
cat > "$tmp/fake-git-warning/git" <<EOF
#!/bin/sh
case "\$*" in
  *" tag --list "*) echo "warning: fake git warning" >&2 ;;
esac
exec "$git_bin" "\$@"
EOF
chmod +x "$tmp/fake-git-warning/git"
out="$(PATH="$tmp/fake-git-warning:$PATH" bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-git-warning-ignored 0 "$?" ""

# 31. release-git-set-read-failure-fails
new_copy release-git-set-read-failure-fails
dir="$tmp/release-git-set-read-failure-fails"
printf 'changed\n' >> "$dir/tools/dryer/src/probe.txt"
git_commit "$dir"
mkdir -p "$tmp/fake-git-set-read"
cat > "$tmp/fake-git-set-read/git" <<EOF
#!/bin/sh
case "\$*" in
  *" tag --list "*|*" diff "*) exec "$git_bin" "\$@" ;;
  *) echo "fatal: fake git show failure" >&2; exit 128 ;;
esac
EOF
chmod +x "$tmp/fake-git-set-read/git"
out="$(PATH="$tmp/fake-git-set-read:$PATH" bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-git-set-read-failure-fails 1 "$?" "git: cannot read VERSION at v$setver: fatal: fake git show failure"

# 32. release-skill-read-failure-fails
new_copy release-skill-read-failure-fails
dir="$tmp/release-skill-read-failure-fails"
printf '\nchanged\n' >> "$dir/skills/dryer/SKILL.md"
git_commit "$dir"
mkdir -p "$tmp/fake-git-skill-read"
cat > "$tmp/fake-git-skill-read/git" <<EOF
#!/bin/sh
case "\$*" in
  *" tag --list "*|*" diff "*|*" show "*":VERSION"*) exec "$git_bin" "\$@" ;;
  *) echo "fatal: fake git show failure" >&2; exit 128 ;;
esac
EOF
chmod +x "$tmp/fake-git-skill-read/git"
out="$(PATH="$tmp/fake-git-skill-read:$PATH" bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-skill-read-failure-fails 1 "$?" "git: cannot read skills/dryer/SKILL.md at v$setver: fatal: fake git show failure"

# 33. release-tool-read-failure-fails
new_copy release-tool-read-failure-fails
dir="$tmp/release-tool-read-failure-fails"
printf 'changed\n' >> "$dir/tools/dryer/src/probe.txt"
git_commit "$dir"
mkdir -p "$tmp/fake-git-tool-read"
cat > "$tmp/fake-git-tool-read/git" <<EOF
#!/bin/sh
case "\$*" in
  *" tag --list "*|*" diff "*|*" show "*":VERSION"*) exec "$git_bin" "\$@" ;;
  *) echo "fatal: fake git show failure" >&2; exit 128 ;;
esac
EOF
chmod +x "$tmp/fake-git-tool-read/git"
out="$(PATH="$tmp/fake-git-tool-read:$PATH" bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-tool-read-failure-fails 1 "$?" "git: cannot read tools/dryer/Cargo.toml at v$setver: fatal: fake git show failure"

# 34. malformed-set-version-fails
new_copy malformed-set-version-fails
set_set_version "$tmp/malformed-set-version-fails" "1.0"
out="$(bash "$tmp/malformed-set-version-fails/scripts/check-version.sh" 2>&1)"
report malformed-set-version-fails 1 "$?" "VERSION: not a version"

# 35. malformed-tool-version-fails
new_copy malformed-tool-version-fails
set_tool_version "$tmp/malformed-tool-version-fails" dryer "1.0"
out="$(bash "$tmp/malformed-tool-version-fails/scripts/check-version.sh" 2>&1)"
report malformed-tool-version-fails 1 "$?" "tools/dryer/Cargo.toml: missing version"

# 36. malformed-skill-version-fails
new_copy malformed-skill-version-fails
set_skill_version "$tmp/malformed-skill-version-fails" crapper "1.0"
out="$(bash "$tmp/malformed-skill-version-fails/scripts/check-version.sh" 2>&1)"
report malformed-skill-version-fails 1 "$?" "skills/crapper/SKILL.md: missing metadata.version"

# 37. release-git-tag-list-error-text-fails
new_copy release-git-tag-list-error-text-fails
dir="$tmp/release-git-tag-list-error-text-fails"
mkdir -p "$tmp/fake-git-tag-error"
cat > "$tmp/fake-git-tag-error/git" <<EOF
#!/bin/sh
case "\$*" in
  *" tag --list "*) echo "fatal: fake tag list failure" >&2; exit 128 ;;
esac
exec "$git_bin" "\$@"
EOF
chmod +x "$tmp/fake-git-tag-error/git"
out="$(PATH="$tmp/fake-git-tag-error:$PATH" bash "$dir/scripts/check-version.sh" --release 2>&1)"
report release-git-tag-list-error-text-fails 1 "$?" "git: cannot list release tags: fatal: fake tag list failure"

# 38. malformed-min-tool-version-fails
new_copy malformed-min-tool-version-fails
set_skill_min "$tmp/malformed-min-tool-version-fails" crapper "1.0"
out="$(bash "$tmp/malformed-min-tool-version-fails/scripts/check-version.sh" 2>&1)"
report malformed-min-tool-version-fails 1 "$?" "skills/crapper/SKILL.md: missing metadata.min-tool-version"

# 39. malformed-need-version-fails
new_copy malformed-need-version-fails
set_need "$tmp/malformed-need-version-fails" crapper "1.0"
out="$(bash "$tmp/malformed-need-version-fails/scripts/check-version.sh" 2>&1)"
report malformed-need-version-fails 1 "$?" "skills/lagom-mode/SKILL.md: bad need line for crapper: 1.0"

if [ "$failures" -ne 0 ]; then
  exit 1
fi
exit 0
