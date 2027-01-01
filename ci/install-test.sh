#!/usr/bin/env bash
# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
#
# Tests install.sh against temporary folders and a fake cargo (RL-6 to RL-12).
# It prints PASS <case> or FAIL <case> for each case and exits 1 if a case fails.

set -u
unset CDPATH

root="$(cd -P "$(dirname "$0")/.." && pwd -P)"
tmp="$(mktemp -d "${TMPDIR:-/tmp}/install-test.XXXXXX")" || exit 1
tmp="$(cd "$tmp" && pwd -P)"
failures=0
install_time_limit=30
trap 'chmod -R u+w "$tmp" 2>/dev/null; rm -rf "$tmp"' EXIT

bash_bin="${INSTALL_TEST_BASH:-${BASH:-}}"
case "$bash_bin" in
  /*) [ -x "$bash_bin" ] || bash_bin="/bin/bash" ;;
  *) bash_bin="/bin/bash" ;;
esac
real_cp=""
if [ -x /bin/cp ]; then
  real_cp=/bin/cp
elif [ -x /usr/bin/cp ]; then
  real_cp=/usr/bin/cp
else
  real_cp="$(command -v cp)"
fi
if command -v shasum >/dev/null 2>&1; then
  sha_kind=shasum
elif command -v sha256sum >/dev/null 2>&1; then
  sha_kind=sha256sum
else
  printf 'no SHA-256 program found\n' >&2
  exit 1
fi

sha_file() {
  local out
  if [ "$sha_kind" = shasum ]; then
    out="$(shasum -a 256 "$1")"
  else
    out="$(sha256sum "$1")"
  fi
  out="${out%% *}"
  printf '%s\n' "${out#\\}"
}

fail() {
  printf '  %s\n' "$*" >&2
}

write_fake_tool() {
  local dir="$1"
  local name="$2"
  {
    printf '#!/bin/sh\n'
    printf 'echo "%s"\n' "$name"
    printf 'exit 0\n'
  } > "$dir/$name"
  chmod +x "$dir/$name"
}

write_fake_cargo() {
  dir="$1"
  cat > "$dir/cargo" <<'FAKE_CARGO'
#!/bin/sh
if [ "${1:-}" = "--version" ]; then
  printf 'cargo %s (fake)\n' "${FAKE_CARGO_VERSION:-1.90.0}"
  exit 0
fi
if [ "${1:-}" != "install" ]; then
  printf 'fake cargo: unsupported command: %s\n' "$*" >&2
  exit 1
fi
locked=0
path=""
root=""
while [ $# -gt 0 ]; do
  case "$1" in
    --locked) locked=1 ;;
    --path) shift; path="${1:-}" ;;
    --root) shift; root="${1:-}" ;;
    --path=*) path="${1#--path=}" ;;
    --root=*) root="${1#--root=}" ;;
  esac
  shift
done
if [ "$locked" -ne 1 ] || [ -z "$path" ] || [ -z "$root" ]; then
  printf 'fake cargo: expected --locked --path <dir> --root <dir>\n' >&2
  exit 1
fi
tool="${path##*/}"
if [ "${FAKE_CARGO_FAIL:-}" = "$tool" ]; then
  printf 'fake cargo: build failed for %s\n' "$tool" >&2
  exit 1
fi
version="$(awk '
  /^\[package\]/ { in_pkg = 1; next }
  /^\[/ { in_pkg = 0 }
  in_pkg && /^version = "/ {
    line = $0
    sub(/^version = "/, "", line)
    sub(/"$/, "", line)
    print line
    exit
  }' "$path/Cargo.toml")"
if [ -z "$version" ]; then
  printf 'fake cargo: no version in %s\n' "$path/Cargo.toml" >&2
  exit 1
fi
if [ "${FAKE_CARGO_WRONG_VERSION:-}" = "$tool" ]; then
  version="9.9.9"
fi
mkdir -p "$root/bin" || exit 1
out="$root/bin/$tool"
{
  printf '#!/bin/sh\n'
  printf 'if [ "${1:-}" = "--version" ]; then\n'
  printf '  echo "%s %s (rust)"\n' "$tool" "$version"
  printf '  exit 0\n'
  printf 'fi\n'
  printf 'echo "unexpected arguments" >&2\n'
  printf 'exit 1\n'
} > "$out"
chmod +x "$out"
exit 0
FAKE_CARGO
  chmod +x "$dir/cargo"
}

set_cargo_version() {
  local file="$1"
  local version="$2"
  awk -v v="$version" '
    /^\[package\]/ { print; in_pkg = 1; next }
    /^\[/ { in_pkg = 0 }
    in_pkg && /^version = "/ {
      print "version = \"" v "\""
      in_pkg = 0
      next
    }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

set_skill_version() {
  local file="$1"
  local version="$2"
  awk -v v="$version" '
    /^  version:[[:space:]]/ {
      print "  version: " v
      next
    }
    { print }' "$file" > "$file.tmp" && mv "$file.tmp" "$file"
}

make_checkout() {
  dest="$1"
  version="$2"
  mkdir -p "$dest/tools/crapper" "$dest/tools/dryer" "$dest/tools/mutator" "$dest/skills" || return 1
  cp "$root/install.sh" "$dest/install.sh" || return 1
  chmod +x "$dest/install.sh" || return 1
  printf '%s\n' "$version" > "$dest/VERSION" || return 1
  for skill in lagom-mode crapper dryer mutator; do
    cp -R "$root/skills/$skill" "$dest/skills/$skill" || return 1
    set_skill_version "$dest/skills/$skill/SKILL.md" "$version" || return 1
  done
  for tool in crapper dryer mutator; do
    cp "$root/tools/$tool/Cargo.toml" "$dest/tools/$tool/Cargo.toml" || return 1
    set_cargo_version "$dest/tools/$tool/Cargo.toml" "$version" || return 1
  done
}

setup_case() {
  local name="$1"
  case_dir="$tmp/$name"
  case_home="$case_dir/home"
  case_data="$case_dir/data"
  case_tmp="$case_dir/tmp"
  case_fakebin="$case_dir/fake-cargo"
  case_bin="$case_dir/install-bin"
  case_skills="$case_dir/skills"
  case_checkout="$case_dir/checkout"
  capture_dir="$case_tmp"
  stdout_file="$capture_dir/stdout"
  stderr_file="$capture_dir/stderr"
  fake_cargo_version=""
  fake_cargo_fail=""
  fake_cargo_wrong=""
  mkdir -p "$case_home" "$case_data" "$case_tmp" "$case_fakebin" "$case_bin" "$case_skills" || return 1
  write_fake_cargo "$case_fakebin" || return 1
  make_checkout "$case_checkout" "1.0.0" || return 1
  run_home="$case_home"
  run_xdg="$case_data"
  run_path="$case_fakebin:/usr/bin:/bin"
  run_tmp="$case_tmp"
  run_unset_home=0
  run_file_limit=""
  run_cwd=""
  run_cdpath=""
}

kill_process_tree() {
  local signal="$1" pid="$2" child
  for child in $(ps -axo pid=,ppid= | awk -v parent="$pid" '$2 == parent { print $1 }'); do
    kill_process_tree "$signal" "$child"
  done
  kill -"$signal" "$pid" 2>/dev/null || true
}

run_install() {
  checkout="$1"
  shift
  (
    unset CARGO_HOME
    unset CDPATH
    if [ -n "${run_cdpath:-}" ]; then
      export CDPATH="$run_cdpath"
    fi
    export PATH="$run_path" XDG_DATA_HOME="$run_xdg" TMPDIR="$run_tmp" \
      FAKE_CARGO_VERSION="${fake_cargo_version:-}" \
      FAKE_CARGO_FAIL="${fake_cargo_fail:-}" \
      FAKE_CARGO_WRONG_VERSION="${fake_cargo_wrong:-}"
    if [ "${run_unset_home:-0}" -eq 1 ]; then
      unset HOME
    else
      export HOME="$run_home"
    fi
    if [ -n "${run_file_limit:-}" ]; then
      trap '' XFSZ
      ulimit -f "$run_file_limit" || exit 1
    fi
    if [ -n "${run_cwd:-}" ]; then
      cd "$run_cwd" || exit 1
    fi
    exec "$bash_bin" "$checkout/install.sh" "$@"
  ) > "$stdout_file" 2> "$stderr_file" &
  install_pid=$!
  timeout_marker="$tmp/install-timeout"
  rm -f "$timeout_marker"
  (
    sleep_pid=""
    trap 'if [ -n "$sleep_pid" ]; then kill "$sleep_pid" 2>/dev/null; fi; exit 0' TERM
    sleep "$install_time_limit" &
    sleep_pid=$!
    wait "$sleep_pid" 2>/dev/null
    : > "$timeout_marker"
    kill_process_tree TERM "$install_pid"
    sleep 1
    kill_process_tree KILL "$install_pid"
  ) &
  watchdog_pid=$!
  wait "$install_pid"
  install_status=$?
  kill -TERM "$watchdog_pid" 2>/dev/null
  wait "$watchdog_pid" 2>/dev/null
  if [ -e "$timeout_marker" ]; then
    install_status=124
  fi
  rm -f "$timeout_marker"
}

expect_status() {
  want="$1"
  if [ "$install_status" -ne "$want" ]; then
    fail "expected exit $want, got $install_status"
    fail "stdout: $(cat "$stdout_file")"
    fail "stderr: $(cat "$stderr_file")"
    return 1
  fi
  return 0
}

expect_file() {
  if [ ! -f "$1" ]; then
    fail "missing file: $1"
    return 1
  fi
  return 0
}

expect_contains() {
  file="$1"
  text="$2"
  if ! grep -Fq -- "$text" "$file"; then
    fail "$file does not contain: $text"
    fail "content: $(cat "$file")"
    return 1
  fi
  return 0
}

expect_line() {
  file="$1"
  text="$2"
  if ! grep -Fqx -- "$text" "$file"; then
    fail "$file does not have line: $text"
    fail "content: $(cat "$file")"
    return 1
  fi
  return 0
}

lookup_in_path() {
  local lookup_shell="$1" lookup_tool="$2" lookup_path="$3" lookup_home="$4" lookup_dir="$5"
  (
    if [ -n "$lookup_dir" ]; then
      cd "$lookup_dir" || exit 1
    fi
    HOME="$lookup_home" PATH="$lookup_path" "$lookup_shell" -c 'type -P "$1"' _ "$lookup_tool" 2>/dev/null
  )
}

check_tool_versions() {
  bin="$1"
  version="$2"
  for tool in crapper dryer mutator; do
    if [ ! -x "$bin/$tool" ]; then
      fail "missing tool $bin/$tool"
      return 1
    fi
    got="$("$bin/$tool" --version)" || {
      fail "$bin/$tool --version failed"
      return 1
    }
    if [ "$got" != "$tool $version (rust)" ]; then
      fail "$bin/$tool --version printed '$got', expected '$tool $version (rust)'"
      return 1
    fi
  done
  return 0
}

check_skills() {
  skills_dir="$1"
  checkout="$2"
  for skill in lagom-mode crapper dryer mutator; do
    if ! cmp -s "$checkout/skills/$skill/SKILL.md" "$skills_dir/$skill/SKILL.md"; then
      fail "$skills_dir/$skill/SKILL.md does not match the checkout"
      return 1
    fi
  done
  return 0
}

snapshot_install() {
  for dir in "$case_bin" "$case_skills"; do
    if [ -d "$dir" ]; then
      find "$dir" -type f -print | sort | while IFS= read -r file; do
        printf '%s %s\n' "$(sha_file "$file")" "$file"
      done
    fi
  done
  receipt="$case_data/lagom-mode/receipt"
  if [ -f "$receipt" ]; then
    printf '%s %s\n' "$(sha_file "$receipt")" "$receipt"
  fi
}

snapshot_dir() {
  for dir in "$@"; do
    if [ -d "$dir" ]; then
      find "$dir" -type f -print | sort | while IFS= read -r file; do
        printf '%s %s\n' "$(sha_file "$file")" "$file"
      done
    fi
  done
}

snapshot_checkout() {
  snapshot_install
  snapshot_dir "$case_checkout"
}

case_first_install() {
  setup_case first-install || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  expect_file "$case_data/lagom-mode/receipt" || return 1
  return 0
}

case_default_bin_dir() {
  setup_case default-bin-dir || return 1
  run_home="$case_home"
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_home/.local/bin" 1.0.0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_file "$receipt" || return 1
  expect_line "$receipt" "bin-dir $case_home/.local/bin" || return 1
  return 0
}

case_no_skills_dir() {
  setup_case no-skills-dir || return 1
  run_install "$case_checkout" --bin-dir "$case_bin"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "~/.claude/skills" || return 1
  expect_contains "$stderr_file" "~/.codex/skills" || return 1
  if [ -e "$case_bin/crapper" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "refused install changed files"
    return 1
  fi
  return 0
}

case_two_skills_dirs() {
  setup_case two-skills-dirs || return 1
  skills2="$case_dir/skills2"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --skills-dir "$skills2"
  expect_status 0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  check_skills "$skills2" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "skills-dir $case_skills" || return 1
  expect_line "$receipt" "skills-dir $skills2" || return 1
  return 0
}

case_later_skills_dir_is_added() {
  setup_case later-skills-dir-is-added || return 1
  skills2="$case_dir/skills2"
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  run_install "$case_checkout" --skills-dir "$skills2"
  expect_status 0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  check_skills "$skills2" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "skills-dir $case_skills" || return 1
  expect_line "$receipt" "skills-dir $skills2" || return 1
  expect_line "$receipt" "bin-dir $case_bin" || return 1
  return 0
}

case_unknown_option() {
  setup_case unknown-option || return 1
  run_install "$case_checkout" --not-an-option
  expect_status 1 || return 1
  expect_contains "$stderr_file" "Usage:" || return 1
  expect_contains "$stderr_file" "--skills-dir" || return 1
  expect_contains "$stderr_file" "--force" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "unknown option wrote a receipt"
    return 1
  fi
  return 0
}

case_help() {
  setup_case help || return 1
  run_install "$case_checkout" --help
  expect_status 0 || return 1
  expect_contains "$stdout_file" "Usage:" || return 1
  for option in --impl --bin-dir --skills-dir --force --help; do
    expect_contains "$stdout_file" "$option" || return 1
  done
  if [ -s "$stderr_file" ]; then
    fail "help wrote to stderr: $(cat "$stderr_file")"
    return 1
  fi
  return 0
}

case_upgrade_uses_receipt() {
  setup_case upgrade-uses-receipt || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  run_install "$checkout2"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.1.0 || return 1
  check_skills "$case_skills" "$checkout2" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.1.0" || return 1
  expect_line "$receipt" "bin-dir $case_bin" || return 1
  expect_line "$receipt" "skills-dir $case_skills" || return 1
  return 0
}

case_downgrade() {
  setup_case downgrade || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout2" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  run_install "$case_checkout"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.0.0" || return 1
  return 0
}

case_receipt_content() {
  setup_case receipt-content || return 1
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_file "$receipt" || return 1
  expect_line "$receipt" "version 1.0.0" || return 1
  for name in lagom-mode crapper dryer mutator; do
    expect_line "$receipt" "part skill $name 1.0.0" || return 1
  done
  for name in crapper dryer mutator; do
    expect_line "$receipt" "part tool $name 1.0.0" || return 1
  done
  expect_line "$receipt" "bin-dir $case_bin" || return 1
  expect_line "$receipt" "skills-dir $case_skills" || return 1
  expected=0
  for tool in crapper dryer mutator; do
    path="$case_bin/$tool"
    expect_line "$receipt" "sha256 $(sha_file "$path") $path" || return 1
    expected=$((expected + 1))
  done
  for skill in lagom-mode crapper dryer mutator; do
    for file in "$case_skills/$skill"/*; do
      [ -f "$file" ] || continue
      expect_line "$receipt" "sha256 $(sha_file "$file") $file" || return 1
      expected=$((expected + 1))
    done
  done
  count="$(grep -c '^sha256 ' "$receipt")"
  if [ "$count" -ne "$expected" ]; then
    fail "receipt has $count checksum lines, expected $expected"
    return 1
  fi
  return 0
}

case_build_fails_keeps_old() {
  setup_case build-fails-keeps-old || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_install > "$case_dir/before"
  fake_cargo_fail="dryer"
  run_install "$checkout2"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "dryer" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a failed build changed the old install"
    return 1
  fi
  return 0
}

case_failed_build_leaves_no_folders() {
  setup_case failed-build-leaves-no-folders || return 1
  skills2="$case_dir/skills2"
  fake_cargo_fail="dryer"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --skills-dir "$skills2"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "dryer" || return 1
  for path in "$case_data/lagom-mode" "$skills2" "$case_skills/lagom-mode" "$case_skills/crapper" "$case_skills/dryer" "$case_skills/mutator" "$case_bin/crapper"; do
    if [ -e "$path" ]; then
      fail "a failed build left $path"
      return 1
    fi
  done
  return 0
}

case_wrong_built_version_keeps_old() {
  setup_case wrong-built-version-keeps-old || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_install > "$case_dir/before"
  fake_cargo_wrong="mutator"
  run_install "$checkout2"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "mutator" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a wrong built version changed the old install"
    return 1
  fi
  return 0
}

case_missing_cargo() {
  setup_case missing-cargo || return 1
  empty_path="$case_dir/empty-path"
  mkdir -p "$empty_path"
  run_path="$empty_path"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "cargo" || return 1
  expect_contains "$stderr_file" "1.90" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "missing cargo changed the install"
    return 1
  fi
  return 0
}

case_old_cargo() {
  setup_case old-cargo || return 1
  fake_cargo_version="1.89.0"
  run_path="$case_fakebin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "1.89.0" || return 1
  expect_contains "$stderr_file" "1.90" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "old cargo changed the install"
    return 1
  fi
  return 0
}

case_missing_c_compiler() {
  setup_case missing-c-compiler || return 1
  run_path="$case_fakebin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "cc" || return 1
  expect_contains "$stderr_file" "C compiler" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "missing cc changed the install"
    return 1
  fi
  return 0
}

case_other_tool_first_on_path() {
  setup_case other-tool-first-on-path || return 1
  other="$case_dir/other-bin"
  mkdir -p "$other"
  write_fake_tool "$other" crapper
  run_path="$case_fakebin:$other:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "crapper" || return 1
  expect_contains "$stderr_file" "$other/crapper" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "PATH conflict changed the install"
    return 1
  fi
  return 0
}

case_cargo_tool_names_uninstall() {
  setup_case cargo-tool-names-uninstall || return 1
  cargo_bin="$case_home/.cargo/bin"
  mkdir -p "$cargo_bin"
  write_fake_tool "$cargo_bin" crapper
  run_path="$case_fakebin:$cargo_bin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "cargo uninstall crapper" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "Cargo PATH conflict changed the install"
    return 1
  fi
  return 0
}

case_changed_skill_stops() {
  setup_case changed-skill-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  printf 'local change\n' >> "$case_skills/lagom-mode/SKILL.md"
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "lagom-mode/SKILL.md" || return 1
  expect_contains "$stderr_file" "--force" || return 1
  expect_contains "$case_skills/lagom-mode/SKILL.md" "local change" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "changed skill conflict changed the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ]; then
    fail "changed skill conflict made a backup without --force"
    return 1
  fi
  return 0
}

case_added_skill_file_stops() {
  setup_case added-skill-file-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  printf 'local notes\n' > "$case_skills/lagom-mode/local-notes.md"
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "local-notes.md" || return 1
  expect_contains "$stderr_file" "--force" || return 1
  expect_file "$case_skills/lagom-mode/local-notes.md" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "added skill file conflict changed the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ]; then
    fail "added skill file conflict made a backup without --force"
    return 1
  fi
  return 0
}

case_force_keeps_backup() {
  setup_case force-keeps-backup || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  printf 'local change\n' >> "$case_skills/lagom-mode/SKILL.md"
  printf 'local notes\n' > "$case_skills/lagom-mode/local-notes.md"
  run_install "$checkout2" --force
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.1.0 || return 1
  check_skills "$case_skills" "$checkout2" || return 1
  backup_root="$case_data/lagom-mode/backup"
  if [ ! -d "$backup_root" ]; then
    fail "missing backup folder: $backup_root"
    return 1
  fi
  if ! grep -RFq -- "local change" "$backup_root"; then
    fail "backup has no copy of the changed skill file"
    return 1
  fi
  if ! find "$backup_root" -type f -name local-notes.md -print | grep -q .; then
    fail "backup has no copy of the added skill file"
    return 1
  fi
  if [ -e "$case_skills/lagom-mode/local-notes.md" ]; then
    fail "--force kept an old added file in the installed skill folder"
    return 1
  fi
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.1.0" || return 1
  return 0
}

case_run_again_after_stopped_run() {
  setup_case run-again-after-stopped-run || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_install > "$case_dir/before"
  wrap="$case_dir/cp-wrap"
  mkdir -p "$wrap"
  {
    printf '#!/bin/sh\n'
    printf 'last=\n'
    printf 'for arg in "$@"; do last="$arg"; done\n'
    printf 'case "$last" in\n'
    printf '  */skills/*/.lagom-install-tmp.*)\n'
    printf '    printf "partial" > "$last"\n'
    printf '    kill -TERM "$PPID" 2>/dev/null\n'
    printf '    exit 1\n'
    printf '    ;;\n'
    printf 'esac\n'
    printf 'exec "%s" "$@"\n' "$real_cp"
  } > "$wrap/cp"
  chmod +x "$wrap/cp"
  run_path="$wrap:$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout2"
  if [ "$install_status" -eq 0 ]; then
    fail "the interrupted install exited 0"
    return 1
  fi
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "the stopped run changed an installed file"
    return 1
  fi
  if find "$case_skills" -name '.lagom-install-tmp.*' -print | grep -q .; then
    fail "the stopped run left a temporary file"
    return 1
  fi
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout2"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.1.0 || return 1
  check_skills "$case_skills" "$checkout2" || return 1
  if find "$case_skills" -name '.lagom-install-tmp.*' -print | grep -q .; then
    fail "the rerun left a temporary file"
    return 1
  fi
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.1.0" || return 1
  return 0
}

case_symlinked_skill_stops() {
  setup_case symlinked-skill-stops || return 1
  target="$case_dir/symlink-target"
  mkdir -p "$target"
  printf 'keep\n' > "$target/keep.txt"
  ln -s "$target" "$case_skills/lagom-mode"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "symbolic link" || return 1
  if [ ! -L "$case_skills/lagom-mode" ]; then
    fail "the symbolic link was changed"
    return 1
  fi
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "symbolic link" || return 1
  if [ ! -L "$case_skills/lagom-mode" ]; then
    fail "--force changed the symbolic link"
    return 1
  fi
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "a symbolic link changed the install"
    return 1
  fi
  expect_file "$target/keep.txt" || return 1
  return 0
}

case_bin_dir_not_on_path() {
  setup_case bin-dir-not-on-path || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  expect_contains "$stdout_file" "export PATH='$case_bin':\"\$PATH\"" || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  return 0
}

case_impl_recorded_only_when_given() {
  setup_case impl-recorded-only-when-given || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  if grep -Eq '^impl ' "$receipt"; then
    fail "receipt records impl without --impl"
    return 1
  fi
  run_install "$case_checkout" --impl rust
  expect_status 0 || return 1
  expect_line "$receipt" "impl rust" || return 1
  run_install "$case_checkout"
  expect_status 0 || return 1
  expect_line "$receipt" "impl rust" || return 1
  return 0
}

case_blood_receipt_names_impl_rust() {
  setup_case blood-receipt-names-impl-rust || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  printf 'impl blood\n' >> "$receipt" || return 1
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$receipt" || return 1
  expect_contains "$stderr_file" "--impl rust" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a recorded Blood choice changed the install"
    return 1
  fi
  run_install "$case_checkout" --impl rust
  expect_status 0 || return 1
  expect_line "$receipt" "impl rust" || return 1
  return 0
}

case_blood_not_available() {
  setup_case blood-not-available || return 1
  run_install "$case_checkout" --impl blood --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_line "$stderr_file" "This release has no Blood version of the tools." || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "blood refusal changed the install"
    return 1
  fi
  return 0
}

snapshot_outside() {
  find "$case_dir" -print | sort | while IFS= read -r path; do
    case "$path" in
      "$case_bin"|"$case_bin"/*) continue ;;
      "$case_skills/lagom-mode"|"$case_skills/lagom-mode"/*) continue ;;
      "$case_skills/crapper"|"$case_skills/crapper"/*) continue ;;
      "$case_skills/dryer"|"$case_skills/dryer"/*) continue ;;
      "$case_skills/mutator"|"$case_skills/mutator"/*) continue ;;
      "$case_data/lagom-mode"|"$case_data/lagom-mode"/*) continue ;;
      "$case_tmp"|"$case_tmp"/*) continue ;;
    esac
    if [ -f "$path" ]; then
      printf '%s file %s\n' "$path" "$(sha_file "$path")"
    elif [ -L "$path" ]; then
      printf '%s link\n' "$path"
    elif [ -d "$path" ]; then
      printf '%s dir\n' "$path"
    else
      printf '%s other\n' "$path"
    fi
  done
}

case_nothing_outside_named_folders() {
  setup_case nothing-outside-named-folders || return 1
  before_file="$tmp/nothing-outside-before"
  after_file="$tmp/nothing-outside-after"
  snapshot_outside > "$before_file"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_outside > "$after_file"
  if ! cmp -s "$before_file" "$after_file"; then
    fail "install wrote outside the named folders"
    return 1
  fi
  expect_file "$case_data/lagom-mode/receipt" || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  return 0
}

case_run_again_after_killed_run() {
  setup_case run-again-after-killed-run || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  wrap="$case_dir/kill-wrap"
  mkdir -p "$wrap" || return 1
  {
    printf '#!/bin/sh\n'
    printf 'last=\n'
    printf 'for arg in "$@"; do last="$arg"; done\n'
    printf 'case "$last" in\n'
    printf '  */skills/*/.lagom-install-tmp.*)\n'
    printf '    printf "partial" > "$last"\n'
    printf '    kill -KILL "$PPID" 2>/dev/null\n'
    printf '    exit 1\n'
    printf '    ;;\n'
    printf 'esac\n'
    printf 'exec "%s" "$@"\n' "$real_cp"
  } > "$wrap/cp"
  chmod +x "$wrap/cp"
  run_path="$wrap:$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout2"
  if [ "$install_status" -eq 0 ]; then
    fail "the killed install exited 0"
    return 1
  fi
  if ! find "$case_skills" -name '.lagom-install-tmp.*' -print | grep -q .; then
    fail "the killed run left no temporary file to test"
    return 1
  fi
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout2"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.1.0 || return 1
  check_skills "$case_skills" "$checkout2" || return 1
  if find "$case_skills" -name '.lagom-install-tmp.*' -print | grep -q .; then
    fail "the rerun left a temporary file"
    return 1
  fi
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.1.0" || return 1
  checkout3="$case_dir/checkout-v1.2"
  make_checkout "$checkout3" "1.2.0" || return 1
  wrap="$case_dir/kill-tool-wrap"
  mkdir -p "$wrap" || return 1
  {
    printf '#!/bin/sh\n'
    printf 'last=\n'
    printf 'for arg in "$@"; do last="$arg"; done\n'
    printf 'case "$last" in\n'
    printf '  */install-bin/.lagom-install-tmp.*)\n'
    printf '    printf "partial" > "$last"\n'
    printf '    kill -KILL "$PPID" 2>/dev/null\n'
    printf '    exit 1\n'
    printf '    ;;\n'
    printf 'esac\n'
    printf 'exec "%s" "$@"\n' "$real_cp"
  } > "$wrap/cp"
  chmod +x "$wrap/cp"
  run_path="$wrap:$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout3"
  if [ "$install_status" -eq 0 ]; then
    fail "the killed tool copy install exited 0"
    return 1
  fi
  if ! find "$case_bin" -name '.lagom-install-tmp.*' -print | grep -q .; then
    fail "the killed tool copy left no temporary file to test"
    return 1
  fi
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout3"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.2.0 || return 1
  check_skills "$case_skills" "$checkout3" || return 1
  if find "$case_bin" "$case_skills" -name '.lagom-install-tmp.*' -print | grep -q .; then
    fail "the rerun left a temporary file in the tool or skill folder"
    return 1
  fi
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.2.0" || return 1
  return 0
}

case_quoted_tilde_path() {
  setup_case quoted-tilde-path || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir '~/.local/bin' --skills-dir '~/.claude/skills'
  expect_status 0 || return 1
  check_tool_versions "$case_home/.local/bin" 1.0.0 || return 1
  check_skills "$case_home/.claude/skills" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "bin-dir $case_home/.local/bin" || return 1
  expect_line "$receipt" "skills-dir $case_home/.claude/skills" || return 1
  return 0
}

case_force_command_keeps_folders() {
  setup_case force-command-keeps-folders || return 1
  cp -R "$case_checkout/skills/lagom-mode" "$case_skills/lagom-mode" || return 1
  printf 'hand copied\n' >> "$case_skills/lagom-mode/SKILL.md"
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  cmd_line="$(sed -n 's/^Run \(.*\) to copy .*$/\1/p' "$stderr_file" | head -n 1)"
  case "$cmd_line" in
    './install.sh --force'*) ;;
    *) fail "force message has no usable command: $cmd_line"; return 1 ;;
  esac
  force_args="${cmd_line#./install.sh }"
  eval "set -- $force_args"
  run_install "$case_checkout" "$@"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  if ! grep -RFq -- "hand copied" "$case_data/lagom-mode/backup"; then
    fail "backup has no copy of the hand copied skill folder"
    return 1
  fi
  skills2="$case_dir/skills2"
  mkdir -p "$skills2" || return 1
  cp -R "$case_checkout/skills/lagom-mode" "$skills2/lagom-mode" || return 1
  printf 'old copy\n' >> "$skills2/lagom-mode/SKILL.md"
  run_install "$case_checkout" --skills-dir "$skills2"
  expect_status 1 || return 1
  cmd_line="$(sed -n 's/^Run \(.*\) to copy .*$/\1/p' "$stderr_file" | head -n 1)"
  case "$cmd_line" in
    './install.sh --force'*) ;;
    *) fail "force message has no usable command: $cmd_line"; return 1 ;;
  esac
  force_args="${cmd_line#./install.sh }"
  eval "set -- $force_args"
  run_install "$case_checkout" "$@"
  expect_status 0 || return 1
  check_skills "$skills2" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "skills-dir $case_skills" || return 1
  expect_line "$receipt" "skills-dir $skills2" || return 1
  return 0
}

case_broken_c_compiler() {
  setup_case broken-c-compiler || return 1
  printf '#!/bin/sh\nexit 1\n' > "$case_fakebin/cc"
  chmod +x "$case_fakebin/cc"
  run_path="$case_fakebin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "C compiler" || return 1
  expect_contains "$stderr_file" "xcode-select --install" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "a broken cc changed the install"
    return 1
  fi
  return 0
}

case_unwritable_bin_stops_before_changes() {
  setup_case unwritable-bin-stops-before-changes || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_install > "$case_dir/before"
  chmod 555 "$case_bin" || return 1
  run_install "$checkout2"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_bin" || return 1
  snapshot_install > "$case_dir/after"
  chmod 755 "$case_bin"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "an unwritable bin folder changed the install"
    return 1
  fi
  check_skills "$case_skills" "$case_checkout" || return 1
  return 0
}

case_home_unset_with_folders() {
  setup_case home-unset-with-folders || return 1
  run_unset_home=1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  expect_file "$case_data/lagom-mode/receipt" || return 1
  rm -rf "$case_data/lagom-mode" || return 1
  rm -rf "$case_bin" || return 1
  rm -rf "$case_skills" || return 1
  mkdir -p "$case_bin" "$case_skills" || return 1
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "HOME" || return 1
  expect_contains "$stderr_file" "--bin-dir" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "an unset HOME changed the install"
    return 1
  fi
  run_xdg=""
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "XDG_DATA_HOME" || return 1
  run_xdg="$case_data"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "~/skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "absolute path" || return 1
  run_install "$case_checkout" --bin-dir "~/bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "absolute path" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ] || [ -e "$case_skills/lagom-mode" ]; then
    fail "a tilde folder option with an unset HOME changed the install"
    return 1
  fi
  return 0
}

case_blood_receipt_command_keeps_folders() {
  setup_case blood-receipt-command-keeps-folders || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  printf 'local change\n' >> "$case_skills/lagom-mode/SKILL.md" || return 1
  receipt="$case_data/lagom-mode/receipt"
  printf 'impl blood\n' >> "$receipt" || return 1
  bin2="$case_dir/install-bin2"
  skills2="$case_dir/skills2"
  run_path="$case_fakebin:$bin2:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin2" --skills-dir "$skills2" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "--impl rust" || return 1
  expect_contains "$stderr_file" "--force" || return 1
  expect_contains "$stderr_file" "--bin-dir" || return 1
  expect_contains "$stderr_file" "$bin2" || return 1
  expect_contains "$stderr_file" "--skills-dir" || return 1
  expect_contains "$stderr_file" "$skills2" || return 1
  cmd_line="$(sed -n 's/^.* Run \(\.\/install\.sh .*\) to install the Rust tools\.$/\1/p' "$stderr_file" | head -n 1)"
  case "$cmd_line" in
    './install.sh --impl rust'*) ;;
    *) fail "blood receipt message has no usable command: $cmd_line"; return 1 ;;
  esac
  cmd_args="${cmd_line#./install.sh }"
  eval "set -- $cmd_args"
  run_install "$case_checkout" "$@"
  expect_status 0 || return 1
  check_tool_versions "$bin2" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  check_skills "$skills2" "$case_checkout" || return 1
  expect_line "$receipt" "bin-dir $bin2" || return 1
  expect_line "$receipt" "skills-dir $case_skills" || return 1
  expect_line "$receipt" "skills-dir $skills2" || return 1
  expect_line "$receipt" "impl rust" || return 1
  if ! grep -RFq -- "local change" "$case_data/lagom-mode/backup"; then
    fail "backup has no copy of the changed skill file"
    return 1
  fi
  return 0
}

case_leftover_receipt_temp_removed() {
  setup_case leftover-receipt-temp-removed || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  leftover="$case_data/lagom-mode/.receipt.stale123"
  printf 'partial' > "$leftover" || return 1
  run_install "$case_checkout"
  expect_status 0 || return 1
  if [ -e "$leftover" ]; then
    fail "the rerun kept the leftover receipt temporary file"
    return 1
  fi
  expect_file "$case_data/lagom-mode/receipt" || return 1
  return 0
}

case_tool_target_folder_or_link_stops() {
  setup_case tool-target-folder-or-link-stops || return 1
  mkdir -p "$case_bin/crapper" || return 1
  printf 'keep\n' > "$case_bin/crapper/keep.txt" || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_bin/crapper" || return 1
  expect_contains "$stderr_file" "not a file" || return 1
  if [ "$(ls -A "$case_bin/crapper" | sort | tr '\n' ' ')" != "keep.txt " ]; then
    fail "the folder at the tool target got new entries: $(ls -A "$case_bin/crapper")"
    return 1
  fi
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_skills/lagom-mode" ] || [ -e "$case_bin/dryer" ]; then
    fail "a folder at a tool target changed the install"
    return 1
  fi
  rm -rf "$case_bin/crapper" || return 1
  target="$case_dir/link-target"
  mkdir -p "$target" || return 1
  printf 'keep\n' > "$target/keep.txt" || return 1
  ln -s "$target" "$case_bin/mutator" || return 1
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_bin/mutator" || return 1
  expect_contains "$stderr_file" "symbolic link" || return 1
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --force
  expect_status 1 || return 1
  if [ ! -L "$case_bin/mutator" ]; then
    fail "--force changed the symbolic link at the tool target"
    return 1
  fi
  if [ "$(ls -A "$target" | sort | tr '\n' ' ')" != "keep.txt " ]; then
    fail "the folder of the tool target link got new entries: $(ls -A "$target")"
    return 1
  fi
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_skills/lagom-mode" ] || [ -e "$case_bin/dryer" ]; then
    fail "a link at a tool target changed the install"
    return 1
  fi
  return 0
}

case_bin_dir_matches_skills_dir_stops() {
  setup_case bin-dir-matches-skills-dir-stops || return 1
  shared="$case_dir/shared"
  mkdir -p "$shared" || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$shared" --skills-dir "$shared"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$shared" || return 1
  if [ -n "$(ls -A "$shared")" ]; then
    fail "the shared bin and skills folder got entries: $(ls -A "$shared")"
    return 1
  fi
  if [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "the shared folder wrote a receipt"
    return 1
  fi
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_bin/crapper"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_bin" || return 1
  if [ -n "$(ls -A "$case_bin")" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "a skills folder inside a tool target changed the install"
    return 1
  fi
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ -d "$case_dir/caseprobe" ] && [ "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    run_install "$case_checkout" --bin-dir "$case_dir/InstallBin" --skills-dir "$case_dir/installbin"
    expect_status 1 || return 1
    expect_contains "$stderr_file" "$case_dir/InstallBin" || return 1
    if [ -e "$case_dir/InstallBin" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
      fail "a case-only folder collision changed the install"
      return 1
    fi
  fi
  return 0
}

case_skill_target_directory_stops() {
  setup_case skill-target-directory-stops || return 1
  mkdir -p "$case_skills/lagom-mode/SKILL.md" || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_skills/lagom-mode/SKILL.md" || return 1
  expect_contains "$stderr_file" "--force" || return 1
  if [ ! -d "$case_skills/lagom-mode/SKILL.md" ]; then
    fail "the folder at the skill file path was changed"
    return 1
  fi
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "a folder at a skill file path changed the install"
    return 1
  fi
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --force
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  if [ ! -d "$case_data/lagom-mode/backup/lagom-mode/SKILL.md" ]; then
    fail "backup has no copy of the folder at the skill file path"
    return 1
  fi
  return 0
}

case_skill_folder_from_receipt_replaced() {
  setup_case skill-folder-from-receipt-replaced || return 1
  checkout_old="$case_dir/checkout-v1.0"
  checkout_new="$case_dir/checkout-v1.1"
  make_checkout "$checkout_old" "1.0.0" || return 1
  make_checkout "$checkout_new" "1.1.0" || return 1
  mkdir -p "$checkout_old/skills/lagom-mode/extra" || return 1
  printf 'old\n' > "$checkout_old/skills/lagom-mode/extra/part.txt" || return 1
  printf 'new\n' > "$checkout_new/skills/lagom-mode/extra" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$checkout_old" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  if [ ! -f "$case_skills/lagom-mode/extra/part.txt" ]; then
    fail "the old skill folder did not install its nested file"
    return 1
  fi
  printf 'local change\n' >> "$case_skills/lagom-mode/extra/part.txt" || return 1
  snapshot_install > "$case_dir/before"
  run_install "$checkout_new"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_skills/lagom-mode/extra" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a changed file in the folder at a skill file path changed the install"
    return 1
  fi
  cp "$checkout_old/skills/lagom-mode/extra/part.txt" "$case_skills/lagom-mode/extra/part.txt" || return 1
  run_install "$checkout_new"
  expect_status 0 || return 1
  if [ ! -f "$case_skills/lagom-mode/extra" ] || [ -d "$case_skills/lagom-mode/extra" ]; then
    fail "the new skill file did not replace the old folder"
    return 1
  fi
  if ! cmp -s "$checkout_new/skills/lagom-mode/extra" "$case_skills/lagom-mode/extra"; then
    fail "the new skill file does not match the checkout"
    return 1
  fi
  check_skills "$case_skills" "$checkout_new" || return 1
  if [ -d "$case_data/lagom-mode/backup" ]; then
    fail "a folder that matches the receipt made a backup"
    return 1
  fi
  return 0
}

case_bin_dir_special_characters_path_line() {
  setup_case bin-dir-special-characters-path-line || return 1
  special_bin="$case_dir/bin \$HOME \"q\" \\b \`true\` !a 's'"
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$special_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$special_bin" 1.0.0 || return 1
  line="$(grep '^export PATH=' "$stdout_file" | head -n 1)"
  if [ -z "$line" ]; then
    fail "no PATH line printed: $(cat "$stdout_file")"
    return 1
  fi
  got="$(PATH=/usr/bin:/bin; eval "$line"; printf '%s' "$PATH")"
  if [ "$got" != "$special_bin:/usr/bin:/bin" ]; then
    fail "the PATH line sets '$got' instead of '$special_bin:/usr/bin:/bin'"
    return 1
  fi
  pasted="$(printf '%s\n%s\n' "$line" 'printf "RESULT:%s\n" "$PATH"' | env PATH=/usr/bin:/bin HOME="$case_home" HISTFILE=/dev/null bash --norc --noprofile -i 2>/dev/null | sed -n 's/^RESULT://p' | tail -n 1)"
  if [ "$pasted" != "$special_bin:/usr/bin:/bin" ]; then
    fail "the PATH line pasted at a prompt sets '$pasted' instead of '$special_bin:/usr/bin:/bin'"
    return 1
  fi
  return 0
}

case_skills_dir_case_uses_receipt() {
  setup_case skills-dir-case-uses-receipt || return 1
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ ! -d "$case_dir/caseprobe" ] || [ ! "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    checkout2="$case_dir/checkout-v1.1"
    make_checkout "$checkout2" "1.1.0" || return 1
    skills_mixed="$case_dir/SkillsFolder"
    skills_lower="$case_dir/skillsfolder"
    run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
    run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$skills_mixed"
    expect_status 0 || return 1
    run_install "$checkout2" --skills-dir "$skills_lower"
    expect_status 0 || return 1
    check_tool_versions "$case_bin" 1.1.0 || return 1
    check_skills "$skills_mixed" "$checkout2" || return 1
    check_skills "$skills_lower" "$checkout2" || return 1
    receipt="$case_data/lagom-mode/receipt"
    expect_line "$receipt" "version 1.1.0" || return 1
    expect_line "$receipt" "skills-dir $skills_mixed" || return 1
    expect_line "$receipt" "skills-dir $skills_lower" || return 1
    count="$(grep -c '^skills-dir ' "$receipt")"
    if [ "$count" -ne 2 ]; then
      fail "the receipt has $count skills-dir lines for two letter-case folders, expected 2"
      return 1
    fi
    return 0
  fi
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  skills_mixed="$case_dir/SkillsFolder"
  skills_lower="$case_dir/skillsfolder"
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$skills_mixed"
  expect_status 0 || return 1
  run_install "$checkout2" --skills-dir "$skills_lower"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.1.0 || return 1
  check_skills "$skills_mixed" "$checkout2" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.1.0" || return 1
  expect_line "$receipt" "skills-dir $skills_mixed" || return 1
  count="$(grep -c '^skills-dir ' "$receipt")"
  if [ "$count" -ne 1 ]; then
    fail "the receipt has $count skills-dir lines after a case-only spelling, expected 1"
    return 1
  fi
  run_install "$checkout2" --skills-dir "$case_dir/SKILLSFOLDER"
  expect_status 0 || return 1
  count="$(grep -c '^skills-dir ' "$receipt")"
  if [ "$count" -ne 1 ]; then
    fail "the receipt has $count skills-dir lines after a second run with another letter case, expected 1"
    return 1
  fi
  checkout3="$case_dir/checkout-v1.2"
  make_checkout "$checkout3" "1.2.0" || return 1
  awk -v from="$skills_mixed/" -v to="$skills_lower/" '
    $1 == "sha256" && index($3, from) == 1 {
      $3 = to substr($3, length(from) + 1)
    }
    { print }' "$receipt" > "$receipt.new" || return 1
  if ! grep -Fq -- " $skills_lower/" "$receipt.new"; then
    fail "the receipt has no checksum line under $skills_lower"
    return 1
  fi
  mv "$receipt.new" "$receipt" || return 1
  run_install "$checkout3"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.2.0 || return 1
  check_skills "$skills_mixed" "$checkout3" || return 1
  expect_line "$receipt" "version 1.2.0" || return 1
  expect_line "$receipt" "skills-dir $skills_mixed" || return 1
  return 0
}

case_path_case_matches_bin_dir() {
  setup_case path-case-matches-bin-dir || return 1
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ ! -d "$case_dir/caseprobe" ] || [ ! "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    bin_mixed="$case_dir/INSTALL-BIN"
    run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
    run_install "$case_checkout" --bin-dir "$bin_mixed" --skills-dir "$case_skills"
    expect_status 0 || return 1
    if ! grep -Fq 'export PATH=' "$stdout_file"; then
      fail "the script printed no PATH line for a bin folder off the PATH on a case-sensitive file system"
      return 1
    fi
    check_tool_versions "$bin_mixed" 1.0.0 || return 1
    run_path="$case_fakebin:$bin_mixed:/usr/bin:/bin"
    run_install "$case_checkout" --bin-dir "$bin_mixed"
    expect_status 0 || return 1
    if grep -Fq 'export PATH=' "$stdout_file"; then
      fail "the script printed a PATH line for a bin folder on the PATH with the same letter case"
      return 1
    fi
    check_tool_versions "$bin_mixed" 1.0.0 || return 1
    other="$case_dir/other-bin"
    mkdir -p "$other" || return 1
    write_fake_tool "$other" crapper
    run_path="$case_fakebin:$other:$bin_mixed:/usr/bin:/bin"
    run_install "$case_checkout" --bin-dir "$bin_mixed"
    expect_status 1 || return 1
    expect_contains "$stderr_file" "$other/crapper" || return 1
    return 0
  fi
  bin_mixed="$case_dir/INSTALL-BIN"
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin_mixed" --skills-dir "$case_skills"
  expect_status 0 || return 1
  if grep -Fq 'export PATH=' "$stdout_file"; then
    fail "the script printed a PATH line for a bin folder that is on PATH with other letter case"
    return 1
  fi
  check_tool_versions "$case_bin" 1.0.0 || return 1
  snapshot_install > "$case_dir/before"
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin_mixed"
  expect_status 0 || return 1
  if grep -Fq 'export PATH=' "$stdout_file"; then
    fail "the script printed a PATH line for a repeated install with the bin folder in other letter case"
    return 1
  fi
  check_tool_versions "$case_bin" 1.0.0 || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a repeated install with the bin folder in other letter case changed the install"
    return 1
  fi
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  write_fake_tool "$other" crapper
  snapshot_install > "$case_dir/before"
  run_path="$case_fakebin:$other:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin_mixed"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$other/crapper" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a tool before the bin folder changed the install"
    return 1
  fi
  cargo_bin="$case_home/.CARGO/bin"
  mkdir -p "$cargo_bin" || return 1
  write_fake_tool "$cargo_bin" crapper
  rm -f "$other/crapper" || return 1
  run_path="$case_fakebin:$cargo_bin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin_mixed"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "cargo uninstall crapper" || return 1
  return 0
}

case_receipt_write_fails_keeps_old() {
  setup_case receipt-write-fails || return 1
  for skill in lagom-mode crapper dryer mutator; do
    rm -rf "$case_checkout/skills/$skill" || return 1
    mkdir -p "$case_checkout/skills/$skill" || return 1
    printf '%s\n' '---' 'version: 1.0.0' '---' > "$case_checkout/skills/$skill/SKILL.md" || return 1
    printf 'lic\n' > "$case_checkout/skills/$skill/LICENSE" || return 1
  done
  skills2="$case_skills/skills2"
  mkdir -p "$skills2" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --skills-dir "$skills2"
  expect_status 0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_file "$receipt" || return 1
  snapshot_install > "$case_dir/before"
  run_file_limit=1
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --skills-dir "$skills2"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "Could not write the receipt" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a failed receipt write changed the installed files or the old receipt"
    return 1
  fi
  if find "$case_data/lagom-mode" -name '.receipt.*' -print | grep -q .; then
    fail "a failed receipt write left a temporary receipt file"
    return 1
  fi
  run_file_limit=""
  return 0
}

case_cut_off_checksum_receipt_installs() {
  setup_case cut-off-checksum-receipt || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_file "$receipt" || return 1
  skill_file="$case_skills/lagom-mode/LICENSE"
  if ! grep -Fq -- " $skill_file" "$receipt"; then
    fail "the receipt has no checksum line for $skill_file"
    return 1
  fi
  awk -v path="$skill_file" '
    $1 == "sha256" && $3 == path { print "sha256 3fa9c1"; next }
    { print }' "$receipt" > "$receipt.new" || return 1
  mv "$receipt.new" "$receipt" || return 1
  expect_line "$receipt" "sha256 3fa9c1" || return 1
  run_install "$case_checkout"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  if grep -Fqx -- "sha256 3fa9c1" "$receipt"; then
    fail "the receipt still has the cut-off checksum line"
    return 1
  fi
  return 0
}

case_skill_list_write_failure_stops() {
  setup_case skill-list-write-failure-stops || return 1
  for skill in lagom-mode crapper dryer mutator; do
    rm -rf "$case_checkout/skills/$skill" || return 1
    mkdir -p "$case_checkout/skills/$skill" || return 1
    printf '%s\n' '---' 'version: 1.0.0' '---' > "$case_checkout/skills/$skill/SKILL.md" || return 1
    printf 'lic\n' > "$case_checkout/skills/$skill/LICENSE" || return 1
  done
  long_name="$(awk 'BEGIN { s = ""; for (i = 0; i < 240; i++) s = s "x"; print s }')"
  extra=0
  while [ "$extra" -lt 30 ]; do
    printf 'x\n' > "$case_checkout/skills/lagom-mode/$long_name$extra" || return 1
    extra=$((extra + 1))
  done
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_file_limit=8
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  if [ "$install_status" -eq 0 ]; then
    fail "a failed skill list write reported success"
    return 1
  fi
  expect_contains "$stderr_file" "Could not write the receipt" || return 1
  extra=0
  while [ "$extra" -lt 30 ]; do
    if [ ! -f "$case_skills/lagom-mode/$long_name$extra" ]; then
      fail "the failed run did not install $case_skills/lagom-mode/$long_name$extra"
      return 1
    fi
    extra=$((extra + 1))
  done
  run_file_limit=""
  return 0
}

case_parent_step_path_collision_stops() {
  setup_case parent-step-path-collision-stops || return 1
  shared="$case_dir/shared"
  mkdir -p "$shared" || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_dir/missing/../shared" --skills-dir "$shared"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$shared" || return 1
  if [ -n "$(ls -A "$shared")" ]; then
    fail "the shared bin and skills folder got entries: $(ls -A "$shared")"
    return 1
  fi
  if [ -e "$case_dir/missing" ]; then
    fail "the collision check created the missing folder $case_dir/missing"
    return 1
  fi
  if [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "the shared folder wrote a receipt"
    return 1
  fi
  run_install "$case_checkout" --bin-dir "$case_dir/missing/../install-bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "bin-dir $case_bin" || return 1
  if [ -e "$case_dir/missing" ]; then
    fail "the successful install created the missing folder $case_dir/missing"
    return 1
  fi
  return 0
}

case_path_entry_parent_step_ignored() {
  setup_case path-entry-parent-step-ignored || return 1
  missing="$case_dir/missing"
  run_path="$case_fakebin:$missing/../install-bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  expect_contains "$stdout_file" "export PATH='$case_bin':\"\$PATH\"" || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  if [ -e "$missing" ]; then
    fail "the PATH check created the missing folder $missing"
    return 1
  fi
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  write_fake_tool "$other" crapper
  snapshot_install > "$case_dir/before"
  run_path="$case_fakebin:$missing/../install-bin:$other:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$other/crapper" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a PATH conflict after a missing-folder entry changed the install"
    return 1
  fi
  return 0
}
case_relative_missing_path_entry_ignored() {
  setup_case relative-missing-path-entry-ignored || return 1
  missing_rel="no-such-install-path-$$"
  bare_rel="no-such-install-bin-$$"
  run_path="$missing_rel/node_modules/.bin:~/bin:$bare_rel:$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  expect_contains "$stdout_file" "export PATH='$case_bin':\"\$PATH\"" || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  for rel in "$missing_rel" "$bare_rel"; do
    if [ -e "$rel" ]; then
      fail "the PATH check created the relative folder $rel"
      return 1
    fi
  done
  if [ -e "~" ]; then
    fail "the PATH check created the folder ~ in the current folder"
    return 1
  fi
  run_path="$missing_rel/node_modules/.bin:~/bin:$bare_rel:$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  if grep -Fq 'export PATH=' "$stdout_file"; then
    fail "the script printed a PATH line for a bin folder after missing relative entries"
    return 1
  fi
  check_tool_versions "$case_bin" 1.0.0 || return 1
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  write_fake_tool "$other" crapper
  snapshot_install > "$case_dir/before"
  run_path="$missing_rel/node_modules/.bin:~/bin:$bare_rel:$case_fakebin:$other:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$other/crapper" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a PATH conflict after missing relative entries changed the install"
    return 1
  fi
  return 0
}

case_tilde_path_entry_is_literal() {
  setup_case tilde-path-entry-is-literal || return 1
  bin_home="$case_home/bin"
  run_path="$case_fakebin:~/bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin_home" --skills-dir "$case_skills"
  expect_status 0 || return 1
  expect_contains "$stdout_file" "export PATH='$bin_home':\"\$PATH\"" || return 1
  check_tool_versions "$bin_home" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  write_fake_tool "$other" crapper
  snapshot_install > "$case_dir/before"
  lookup_before="$case_fakebin:~/bin:$other"
  expected_conflict="$(lookup_in_path "$bash_bin" crapper "$lookup_before" "$case_home" "")"
  case "$expected_conflict" in
    "$bin_home"/*) expected_conflict="" ;;
  esac
  run_path="$lookup_before:$bin_home:/usr/bin:/bin"
  run_install "$checkout2"
  receipt="$case_data/lagom-mode/receipt"
  if [ -n "$expected_conflict" ]; then
    expect_status 1 || return 1
    expect_contains "$stderr_file" "$expected_conflict" || return 1
    snapshot_install > "$case_dir/after"
    if ! cmp -s "$case_dir/before" "$case_dir/after"; then
      fail "a conflict after a literal tilde PATH entry changed the install"
      return 1
    fi
    check_tool_versions "$bin_home" 1.0.0 || return 1
    expect_line "$receipt" "version 1.0.0" || return 1
  else
    expect_status 0 || return 1
    check_tool_versions "$bin_home" 1.1.0 || return 1
    check_skills "$case_skills" "$checkout2" || return 1
    expect_line "$receipt" "version 1.1.0" || return 1
  fi
  return 0
}

case_tilde_path_entry_conflict_stops() {
  setup_case tilde-path-entry-conflict-stops || return 1
  cargo_bin="$case_home/.cargo/bin"
  mkdir -p "$cargo_bin" || return 1
  write_fake_tool "$cargo_bin" crapper
  run_path="$case_fakebin:~/.cargo/bin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$cargo_bin/crapper" || return 1
  expect_contains "$stderr_file" "cargo uninstall crapper" || return 1
  if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
    fail "a tilde PATH conflict changed the install"
    return 1
  fi
  return 0
}

case_tilde_parent_step_path_entry_ignored() {
  setup_case tilde-parent-step-path-entry-ignored || return 1
  target="$case_home/tilde-target"
  mkdir -p "$target" || return 1
  write_fake_tool "$target" crapper
  entry="~/missing/../tilde-target"
  lookup_before="$case_fakebin:$entry"
  expected_conflict="$(lookup_in_path "$bash_bin" crapper "$lookup_before" "$case_home" "")"
  run_path="$lookup_before:$case_bin:/usr/bin:/bin"
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  if [ -n "$expected_conflict" ]; then
    expect_status 1 || return 1
    expect_contains "$stderr_file" "$expected_conflict" || return 1
    snapshot_install > "$case_dir/after"
    if ! cmp -s "$case_dir/before" "$case_dir/after"; then
      fail "a tilde PATH entry with a parent step changed the install"
      return 1
    fi
  else
    expect_status 0 || return 1
    check_tool_versions "$case_bin" 1.0.0 || return 1
    check_skills "$case_skills" "$case_checkout" || return 1
  fi
  if [ -e "$case_home/missing" ]; then
    fail "the PATH check created the missing folder $case_home/missing"
    return 1
  fi
  return 0
}

case_tilde_plus_path_entry_conflict_stops() {
  setup_case tilde-plus-path-entry-conflict-stops || return 1
  tool_dir="$case_dir/tilde-plus-cwd"
  mkdir -p "$tool_dir" || return 1
  write_fake_tool "$tool_dir" crapper
  lookup_before="$case_fakebin:~+"
  expected_conflict="$(lookup_in_path "$bash_bin" crapper "$lookup_before" "$case_home" "$tool_dir")"
  run_cwd="$tool_dir"
  run_path="$lookup_before:$case_bin:/usr/bin:/bin"
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  if [ -n "$expected_conflict" ]; then
    expect_status 1 || return 1
    expect_contains "$stderr_file" "$expected_conflict" || return 1
    snapshot_install > "$case_dir/after"
    if ! cmp -s "$case_dir/before" "$case_dir/after"; then
      fail "a tilde-plus PATH conflict changed the install"
      return 1
    fi
    if [ -e "$case_data/lagom-mode/receipt" ] || [ -e "$case_bin/crapper" ]; then
      fail "a tilde-plus PATH conflict changed the install"
      return 1
    fi
  else
    expect_status 0 || return 1
  fi
  return 0
}

case_tilde_tool_folder_entry_reinstall_passes() {
  setup_case tilde-tool-folder-entry-reinstall-passes || return 1
  bin_home="$case_home/bin"
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  write_fake_tool "$other" crapper
  run_path="$case_fakebin:~/bin:$bin_home:$other:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$bin_home" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$bin_home" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_install "$checkout2"
  expect_status 0 || return 1
  check_tool_versions "$bin_home" 1.1.0 || return 1
  check_skills "$case_skills" "$checkout2" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "version 1.1.0" || return 1
  if grep -Fq 'export PATH=' "$stdout_file"; then
    fail "the script printed a PATH line for a bin folder that is on PATH"
    return 1
  fi
  return 0
}

case_non_executable_path_entry_ignored() {
  setup_case non-executable-path-entry-ignored || return 1
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  printf 'not a program\n' > "$other/crapper" || return 1
  chmod 644 "$other/crapper" || return 1
  run_path="$case_fakebin:$other:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  if [ ! -f "$other/crapper" ] || [ -x "$other/crapper" ]; then
    fail "the non-executable file was changed"
    return 1
  fi
  return 0
}

case_backslash_skills_path_checksum_receipt() {
  setup_case backslash-skills-path-checksum-receipt || return 1
  skills_backslash="$case_dir/skills\\dir"
  mkdir -p "$skills_backslash" || return 1
  for skill in lagom-mode crapper dryer mutator; do
    cp -R "$case_checkout/skills/$skill" "$skills_backslash/$skill" || return 1
  done
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$skills_backslash"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$skills_backslash" "$case_checkout" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "skills-dir $skills_backslash" || return 1
  for tool in crapper dryer mutator; do
    expect_line "$receipt" "sha256 $(sha_file "$case_bin/$tool") $case_bin/$tool" || return 1
  done
  for skill in lagom-mode crapper dryer mutator; do
    for file in "$skills_backslash/$skill"/*; do
      [ -f "$file" ] || continue
      expect_line "$receipt" "sha256 $(sha_file "$file") $file" || return 1
    done
  done
  checkout2="$case_dir/checkout-v1.1"
  make_checkout "$checkout2" "1.1.0" || return 1
  run_install "$checkout2"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.1.0 || return 1
  check_skills "$skills_backslash" "$checkout2" || return 1
  expect_line "$receipt" "version 1.1.0" || return 1
  for skill in lagom-mode crapper dryer mutator; do
    for file in "$skills_backslash/$skill"/*; do
      [ -f "$file" ] || continue
      expect_line "$receipt" "sha256 $(sha_file "$file") $file" || return 1
    done
  done
  return 0
}

case_skills_dir_receipt_folder_overlap_stops() {
  setup_case skills-dir-receipt-folder-overlap-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_xdg=""
  default_skills="$case_home/.local/share"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$default_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  expect_contains "$stderr_file" "$default_skills/lagom-mode" || return 1
  if [ -e "$default_skills" ] || [ -e "$case_bin/crapper" ]; then
    fail "a skills folder equal to the default data folder changed the files"
    return 1
  fi
  run_xdg="$case_data"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_data"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  expect_contains "$stderr_file" "$case_data/lagom-mode" || return 1
  if [ -n "$(ls -A "$case_data")" ] || [ -e "$case_bin/crapper" ]; then
    fail "a skills folder equal to XDG_DATA_HOME changed the files"
    return 1
  fi
  run_xdg="$case_skills/lagom-mode/data"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  expect_contains "$stderr_file" "$case_skills/lagom-mode" || return 1
  expect_contains "$stderr_file" "$case_skills/lagom-mode/data/lagom-mode" || return 1
  if [ -n "$(ls -A "$case_skills")" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "a receipt folder inside a skill folder changed the files"
    return 1
  fi
  run_xdg="$case_data"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_data/lagom-mode/backup"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  expect_contains "$stderr_file" "$case_data/lagom-mode" || return 1
  if [ -e "$case_data/lagom-mode" ] || [ -e "$case_bin/crapper" ]; then
    fail "a skills folder inside the receipt folder changed the files"
    return 1
  fi
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ -d "$case_dir/caseprobe" ] && [ "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    run_xdg="$case_dir/DataCase"
    run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_dir/datacase"
    expect_status 1 || return 1
    expect_contains "$stderr_file" "receipt folder" || return 1
    expect_contains "$stderr_file" "different --skills-dir" || return 1
    expect_contains "$stderr_file" "$case_dir/DataCase/lagom-mode" || return 1
    if [ -e "$case_dir/DataCase" ] || [ -e "$case_bin/crapper" ]; then
      fail "a case-only skills folder equal to XDG_DATA_HOME changed the files"
      return 1
    fi
    run_xdg="$case_dir/dataskills/lagom-mode/data"
    run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_dir/DataSkills"
    expect_status 1 || return 1
    expect_contains "$stderr_file" "receipt folder" || return 1
    expect_contains "$stderr_file" "different --skills-dir" || return 1
    if [ -e "$case_dir/DataSkills" ] || [ -e "$case_bin/crapper" ]; then
      fail "a case-only receipt folder inside a skill folder changed the files"
      return 1
    fi
  fi
  return 0
}

case_receipt_in_skills_folder_force_stops() {
  setup_case receipt-in-skills-folder-force-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --skills-dir "$case_data" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a receipt folder collision with --force changed the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ] || [ ! -f "$case_data/lagom-mode/receipt" ]; then
    fail "--force put a backup of the receipt folder inside it or lost the receipt"
    return 1
  fi
  run_install "$case_checkout" --skills-dir "$case_data"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a receipt folder collision changed the install"
    return 1
  fi
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ -d "$case_dir/caseprobe" ] && [ "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    snapshot_install > "$case_dir/before"
    run_xdg="$case_dir/ForceData"
    run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_dir/forcedata" --force
    expect_status 1 || return 1
    expect_contains "$stderr_file" "receipt folder" || return 1
    expect_contains "$stderr_file" "different --skills-dir" || return 1
    snapshot_install > "$case_dir/after"
    if ! cmp -s "$case_dir/before" "$case_dir/after"; then
      fail "--force with a case-only receipt folder overlap changed the install"
      return 1
    fi
    if [ -e "$case_dir/ForceData" ]; then
      fail "--force with a case-only receipt folder overlap created $case_dir/ForceData"
      return 1
    fi
  fi
  return 0
}

case_receipt_folder_symlink_stops() {
  setup_case receipt-folder-symlink-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_file "$receipt" || return 1
  printf 'local change\n' >> "$case_skills/lagom-mode/SKILL.md" || return 1
  link_data="$case_dir/link-data"
  mkdir -p "$link_data" || return 1
  ln -s "$case_skills/lagom-mode" "$link_data/lagom-mode" || return 1
  cp "$receipt" "$case_skills/lagom-mode/receipt" || return 1
  snapshot_install > "$case_dir/before"
  run_xdg="$link_data"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a receipt folder link to a skill folder changed the install"
    return 1
  fi
  run_install "$case_checkout" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a receipt folder link to a skill folder changed the install"
    return 1
  fi
  if [ -d "$case_skills/lagom-mode/backup" ]; then
    fail "--force put the backup inside the linked skill folder"
    return 1
  fi
  if ! grep -Fq "local change" "$case_skills/lagom-mode/SKILL.md"; then
    fail "--force lost the local change in the linked skill folder"
    return 1
  fi
  inner_data="$case_dir/inner-data"
  mkdir -p "$inner_data" "$case_skills/lagom-mode/state" || return 1
  ln -s "$case_skills/lagom-mode/state" "$inner_data/lagom-mode" || return 1
  cp "$receipt" "$case_skills/lagom-mode/state/receipt" || return 1
  snapshot_install > "$case_dir/before"
  run_xdg="$inner_data"
  run_install "$case_checkout" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a receipt folder link inside a skill folder changed the install"
    return 1
  fi
  if [ -d "$case_skills/lagom-mode/state/backup" ]; then
    fail "--force put the backup inside the linked folder in the skill folder"
    return 1
  fi
  return 0
}

case_backup_folder_symlink_stops() {
  setup_case backup-folder-symlink-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  receipt_dir="$case_data/lagom-mode"
  expect_file "$receipt_dir/receipt" || return 1
  printf 'local change\n' >> "$case_skills/lagom-mode/SKILL.md" || return 1
  old_backup="$case_skills/lagom-mode/old"
  mkdir -p "$old_backup" || return 1
  printf 'old backup\n' > "$old_backup/keep.txt" || return 1
  ln -s "$old_backup" "$receipt_dir/backup" || return 1
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "backup folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  expect_contains "$stderr_file" "Move or remove the backup folder $receipt_dir/backup" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a backup folder link inside a skill folder changed the install"
    return 1
  fi
  if [ -d "$old_backup/lagom-mode" ] || [ -d "$old_backup/lagom-mode.1" ]; then
    fail "--force copied the skill folder into the linked backup folder inside it"
    return 1
  fi
  expect_file "$old_backup/keep.txt" || return 1
  if ! grep -Fq "local change" "$case_skills/lagom-mode/SKILL.md"; then
    fail "--force lost the local change in the linked skill folder"
    return 1
  fi
  rm "$receipt_dir/backup" || return 1
  ln -s "$case_skills/lagom-mode" "$receipt_dir/backup" || return 1
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "backup folder" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  expect_contains "$stderr_file" "Move or remove the backup folder $receipt_dir/backup" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a backup folder link to a skill folder changed the install"
    return 1
  fi
  if [ -d "$case_skills/lagom-mode/lagom-mode" ]; then
    fail "--force copied the skill folder into itself through the linked backup folder"
    return 1
  fi
  if ! grep -Fq "local change" "$case_skills/lagom-mode/SKILL.md"; then
    fail "--force lost the local change in the skill folder through the linked backup folder"
    return 1
  fi
  return 0
}

case_backup_folder_inside_tool_target_stops() {
  setup_case backup-folder-inside-tool-target-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  snapshot_install > "$case_dir/before"
  tool_target="$case_bin/crapper"
  run_xdg="$tool_target"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  run_xdg="$case_data"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "inside the tool target $tool_target" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a backup folder inside a tool target changed the install"
    return 1
  fi
  return 0
}

case_bin_dir_backup_folder_overlap_stops() {
  setup_case bin-dir-backup-folder-overlap-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  printf 'local change\n' >> "$case_skills/crapper/SKILL.md" || return 1
  backup_bin="$case_data/lagom-mode/backup"
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --bin-dir "$backup_bin" --skills-dir "$case_skills" --force --impl rust
  expect_status 1 || return 1
  expect_contains "$stderr_file" "backup folder" || return 1
  expect_contains "$stderr_file" "different --bin-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with the bin folder at the backup folder changed the install"
    return 1
  fi
  if [ -e "$backup_bin" ]; then
    fail "--force with the bin folder at the backup folder created $backup_bin"
    return 1
  fi
  if ! grep -Fq "local change" "$case_skills/crapper/SKILL.md"; then
    fail "--force with the bin folder at the backup folder lost the local change"
    return 1
  fi
  mkdir -p "$backup_bin" || return 1
  ln -s "$backup_bin" "$case_dir/bin-link" || return 1
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --bin-dir "$case_dir/bin-link" --skills-dir "$case_skills" --force --impl rust
  expect_status 1 || return 1
  expect_contains "$stderr_file" "backup folder" || return 1
  expect_contains "$stderr_file" "different --bin-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a bin folder link to the backup folder changed the install"
    return 1
  fi
  if [ -e "$backup_bin/crapper" ] || [ -e "$backup_bin/dryer" ] || [ -e "$backup_bin/mutator" ]; then
    fail "--force with a bin folder link to the backup folder put a tool there"
    return 1
  fi
  if ! grep -Fq "local change" "$case_skills/crapper/SKILL.md"; then
    fail "--force with a bin folder link to the backup folder lost the local change"
    return 1
  fi
  return 0
}

case_skill_folder_file_stops() {
  setup_case skill-folder-file-stops || return 1
  printf 'keep\n' > "$case_skills/lagom-mode" || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$case_skills/lagom-mode" || return 1
  expect_contains "$stderr_file" "not a directory" || return 1
  if ! grep -Fqx 'keep' "$case_skills/lagom-mode"; then
    fail "the file at the skill folder path was changed"
    return 1
  fi
  if [ -e "$case_data/lagom-mode" ] || [ -e "$case_bin/crapper" ] || [ -e "$case_skills/crapper" ]; then
    fail "a file at a skill folder path changed the install"
    return 1
  fi
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "not a directory" || return 1
  if ! grep -Fqx 'keep' "$case_skills/lagom-mode"; then
    fail "--force changed the file at the skill folder path"
    return 1
  fi
  if [ -e "$case_data/lagom-mode" ] || [ -e "$case_bin/crapper" ] || [ -e "$case_skills/crapper" ]; then
    fail "--force with a file at a skill folder path changed the install"
    return 1
  fi
  return 0
}

case_missing_checksum_program_stops() {
  setup_case missing-checksum-program-stops || return 1
  limited="$case_dir/limited-bin"
  mkdir -p "$limited" || return 1
  ln -s "$case_fakebin/cargo" "$limited/cargo" || return 1
  ln -s "$(command -v sed)" "$limited/sed" || return 1
  {
    printf '#!/bin/sh\n'
    printf 'exit 0\n'
  } > "$limited/cc" || return 1
  chmod +x "$limited/cc" || return 1
  run_path="$limited"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "Neither shasum nor sha256sum is installed." || return 1
  if [ -e "$case_data/lagom-mode" ] || [ -e "$case_bin/crapper" ] || [ -e "$case_skills/lagom-mode" ]; then
    fail "a run without a checksum program changed the install"
    return 1
  fi
  return 0
}

case_path_entry_symlink_parent_ignored() {
  setup_case path-entry-symlink-parent-ignored || return 1
  mkdir -p "$case_dir/deep/real" || return 1
  ln -s "$case_dir/deep/real" "$case_dir/link" || return 1
  bogus="$case_dir/link/../install-bin"
  run_path="$case_fakebin:$bogus:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  expect_contains "$stdout_file" "export PATH='$case_bin':\"\$PATH\"" || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  other="$case_dir/other-bin"
  mkdir -p "$other" || return 1
  write_fake_tool "$other" crapper
  snapshot_install > "$case_dir/before"
  run_path="$case_fakebin:$bogus:$other:$case_bin:/usr/bin:/bin"
  run_install "$case_checkout"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "$other/crapper" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a PATH conflict after a symlink parent entry changed the install"
    return 1
  fi
  return 0
}

case_symlink_parent_folder_option_resolves() {
  setup_case symlink-parent-folder-option-resolves || return 1
  mkdir -p "$case_dir/deep/real" || return 1
  ln -s "$case_dir/deep/real" "$case_dir/link" || return 1
  run_path="$case_fakebin:/usr/bin:/bin"
  run_install "$case_checkout" --bin-dir "$case_dir/link/../new-bin" --skills-dir "$case_dir/link/../zz-none/skills"
  expect_status 0 || return 1
  check_tool_versions "$case_dir/deep/new-bin" 1.0.0 || return 1
  check_skills "$case_dir/deep/zz-none/skills" "$case_checkout" || return 1
  if [ -e "$case_dir/new-bin" ] || [ -e "$case_dir/zz-none" ]; then
    fail "a folder option with a symlink and two dots used the link parent"
    return 1
  fi
  expect_contains "$stdout_file" "export PATH='$case_dir/deep/new-bin':\"\$PATH\"" || return 1
  receipt="$case_data/lagom-mode/receipt"
  expect_line "$receipt" "bin-dir $case_dir/deep/new-bin" || return 1
  expect_line "$receipt" "skills-dir $case_dir/deep/zz-none/skills" || return 1
  run_cwd="$case_dir/link"
  run_install "$case_checkout" --skills-dir "../rel-skills"
  expect_status 0 || return 1
  check_skills "$case_dir/deep/rel-skills" "$case_checkout" || return 1
  if [ -e "$case_dir/rel-skills" ]; then
    fail "a relative folder option from a symlink folder used the link parent"
    return 1
  fi
  expect_line "$receipt" "skills-dir $case_dir/deep/rel-skills" || return 1
  return 0
}

case_cdpath_relative_script_path() {
  setup_case cdpath-relative-script-path || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  run_cwd="$case_dir"
  run_cdpath="$case_dir"
  run_install "checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$case_skills" "$case_checkout" || return 1
  expect_file "$case_data/lagom-mode/receipt" || return 1
  return 0
}

case_checkout_is_skill_target_stops() {
  setup_case checkout-is-skill-target-stops || return 1
  checkout_at_target="$case_skills/lagom-mode"
  make_checkout "$checkout_at_target" "1.0.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  snapshot_install > "$case_dir/before"
  run_install "$checkout_at_target" --bin-dir "$case_bin" --skills-dir "$case_skills" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "is the skill folder" || return 1
  expect_contains "$stderr_file" "Move the checkout out of" || return 1
  expect_contains "$stderr_file" "$checkout_at_target" || return 1
  expect_contains "$stderr_file" "--skills-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a checkout at a skill target changed the checkout or the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ] || [ -e "$case_bin/crapper" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "--force with a checkout at a skill target made a backup or installed files"
    return 1
  fi
  if [ ! -f "$checkout_at_target/install.sh" ]; then
    fail "--force with a checkout at a skill target deleted the checkout"
    return 1
  fi
  run_install "$checkout_at_target" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "is the skill folder" || return 1
  expect_contains "$stderr_file" "Move the checkout out of" || return 1
  expect_contains "$stderr_file" "$checkout_at_target" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a checkout at a skill target changed the checkout or the install without --force"
    return 1
  fi
  if [ -e "$case_bin/crapper" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "a checkout at a skill target installed files without --force"
    return 1
  fi
  skills_link="$case_dir/skills-link"
  ln -s "$case_skills" "$skills_link" || return 1
  run_install "$checkout_at_target" --bin-dir "$case_bin" --skills-dir "$skills_link" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "is the skill folder" || return 1
  expect_contains "$stderr_file" "Move the checkout out of" || return 1
  expect_contains "$stderr_file" "$checkout_at_target" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a linked skills folder changed the checkout or the install"
    return 1
  fi
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ -d "$case_dir/caseprobe" ] && [ "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    snapshot_install > "$case_dir/before"
    run_install "$checkout_at_target" --bin-dir "$case_bin" --skills-dir "$case_dir/Skills" --force
    expect_status 1 || return 1
    expect_contains "$stderr_file" "is the skill folder" || return 1
    expect_contains "$stderr_file" "Move the checkout out of" || return 1
    expect_contains "$stderr_file" "$checkout_at_target" || return 1
    snapshot_install > "$case_dir/after"
    if ! cmp -s "$case_dir/before" "$case_dir/after"; then
      fail "--force with a skills folder in another letter case changed the checkout or the install"
      return 1
    fi
    if [ -d "$case_data/lagom-mode/backup" ] || [ -e "$case_bin/crapper" ]; then
      fail "--force with a skills folder in another letter case made a backup or installed files"
      return 1
    fi
  fi
  return 0
}

case_checkout_inside_skill_target_stops() {
  setup_case checkout-inside-skill-target-stops || return 1
  checkout_in_target="$case_skills/lagom-mode/checkout"
  mkdir -p "$case_skills/lagom-mode" || return 1
  make_checkout "$checkout_in_target" "1.0.0" || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  snapshot_install > "$case_dir/before"
  run_install "$checkout_in_target" --bin-dir "$case_bin" --skills-dir "$case_skills" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "is inside the skill folder" || return 1
  expect_contains "$stderr_file" "Move the checkout out of" || return 1
  expect_contains "$stderr_file" "$checkout_in_target" || return 1
  expect_contains "$stderr_file" "$case_skills/lagom-mode" || return 1
  expect_contains "$stderr_file" "--skills-dir" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with a checkout inside a skill target changed the checkout or the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ] || [ -e "$case_bin/crapper" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "--force with a checkout inside a skill target made a backup or installed files"
    return 1
  fi
  if [ ! -f "$checkout_in_target/install.sh" ]; then
    fail "--force with a checkout inside a skill target deleted the checkout"
    return 1
  fi
  run_install "$checkout_in_target" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "is inside the skill folder" || return 1
  expect_contains "$stderr_file" "Move the checkout out of" || return 1
  if [ -e "$case_bin/crapper" ] || [ -e "$case_data/lagom-mode/receipt" ]; then
    fail "a checkout inside a skill target installed files without --force"
    return 1
  fi
  mkdir -p "$case_dir/CaseProbe" || return 1
  if [ -d "$case_dir/caseprobe" ] && [ "$case_dir/CaseProbe" -ef "$case_dir/caseprobe" ]; then
    snapshot_install > "$case_dir/before"
    run_install "$checkout_in_target" --bin-dir "$case_bin" --skills-dir "$case_dir/Skills" --force
    expect_status 1 || return 1
    expect_contains "$stderr_file" "is inside the skill folder" || return 1
    expect_contains "$stderr_file" "$case_skills/lagom-mode" || return 1
    snapshot_install > "$case_dir/after"
    if ! cmp -s "$case_dir/before" "$case_dir/after"; then
      fail "--force with a skills folder in another letter case changed the checkout or the install"
      return 1
    fi
    if [ -d "$case_data/lagom-mode/backup" ] || [ -e "$case_bin/crapper" ]; then
      fail "--force with a skills folder in another letter case made a backup or installed files"
      return 1
    fi
  fi
  return 0
}

case_skills_dir_in_checkout_sources_stops() {
  setup_case skills-dir-in-checkout-sources-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  snapshot_checkout > "$case_dir/before"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_checkout/skills" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "source folder $case_checkout/skills" || return 1
  expect_contains "$stderr_file" "the checkout $case_checkout" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  snapshot_checkout > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with --skills-dir at the checkout skills source changed the checkout or the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ]; then
    fail "--force with --skills-dir at the checkout skills source made a backup"
    return 1
  fi
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_checkout/tools" --force
  expect_status 1 || return 1
  expect_contains "$stderr_file" "source folder $case_checkout/tools" || return 1
  expect_contains "$stderr_file" "the checkout $case_checkout" || return 1
  expect_contains "$stderr_file" "different --skills-dir" || return 1
  snapshot_checkout > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "--force with --skills-dir at the checkout tools source changed the checkout or the install"
    return 1
  fi
  if [ -d "$case_data/lagom-mode/backup" ]; then
    fail "--force with --skills-dir at the checkout tools source made a backup"
    return 1
  fi
  return 0
}

case_skills_dir_inside_checkout_installs() {
  setup_case skills-dir-inside-checkout-installs || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  target_skills="$case_checkout/.claude/skills"
  snapshot_dir "$case_checkout/skills" "$case_checkout/tools" > "$case_dir/sources-before"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$target_skills"
  expect_status 0 || return 1
  check_tool_versions "$case_bin" 1.0.0 || return 1
  check_skills "$target_skills" "$case_checkout" || return 1
  expect_file "$case_data/lagom-mode/receipt" || return 1
  snapshot_dir "$case_checkout/skills" "$case_checkout/tools" > "$case_dir/sources-after"
  if ! cmp -s "$case_dir/sources-before" "$case_dir/sources-after"; then
    fail "a skills folder elsewhere in the checkout changed the checkout sources"
    return 1
  fi
  return 0
}

case_receipt_folder_in_checkout_sources_stops() {
  setup_case receipt-folder-in-checkout-sources-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  snapshot_checkout > "$case_dir/before"
  run_xdg="$case_checkout/skills"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder $case_checkout/skills/lagom-mode" || return 1
  expect_contains "$stderr_file" "source folder $case_checkout/skills" || return 1
  expect_contains "$stderr_file" "the checkout $case_checkout" || return 1
  expect_contains "$stderr_file" "XDG_DATA_HOME" || return 1
  snapshot_checkout > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a receipt folder in the checkout skills source changed the checkout or the install"
    return 1
  fi
  run_xdg="$case_checkout/tools"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt folder $case_checkout/tools/lagom-mode" || return 1
  expect_contains "$stderr_file" "source folder $case_checkout/tools" || return 1
  expect_contains "$stderr_file" "the checkout $case_checkout" || return 1
  expect_contains "$stderr_file" "XDG_DATA_HOME" || return 1
  snapshot_checkout > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a receipt folder in the checkout tools source changed the checkout or the install"
    return 1
  fi
  return 0
}

case_receipt_path_is_folder_stops() {
  setup_case receipt-path-is-folder-stops || return 1
  run_path="$case_fakebin:$case_bin:/usr/bin:/bin"
  receipt_dir="$case_data/lagom-mode"
  mkdir -p "$receipt_dir/receipt" || return 1
  printf 'keep\n' > "$receipt_dir/receipt/keep.txt" || return 1
  snapshot_install > "$case_dir/before"
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt path $receipt_dir/receipt" || return 1
  expect_contains "$stderr_file" "is a folder" || return 1
  expect_contains "$stderr_file" "Move or remove" || return 1
  snapshot_install > "$case_dir/after"
  if ! cmp -s "$case_dir/before" "$case_dir/after"; then
    fail "a receipt path that is a folder changed the install"
    return 1
  fi
  if [ ! -d "$receipt_dir/receipt" ] || [ ! -f "$receipt_dir/receipt/keep.txt" ]; then
    fail "a receipt path that is a folder was replaced"
    return 1
  fi
  if [ -e "$case_bin/crapper" ] || [ -e "$case_skills/lagom-mode" ]; then
    fail "a receipt path that is a folder installed files"
    return 1
  fi
  rm -rf "$receipt_dir/receipt" || return 1
  link_target="$case_dir/link-target"
  mkdir -p "$link_target" || return 1
  printf 'keep\n' > "$link_target/keep.txt" || return 1
  ln -s "$link_target" "$receipt_dir/receipt" || return 1
  run_install "$case_checkout" --bin-dir "$case_bin" --skills-dir "$case_skills"
  expect_status 1 || return 1
  expect_contains "$stderr_file" "receipt path $receipt_dir/receipt" || return 1
  expect_contains "$stderr_file" "is a folder" || return 1
  if [ ! -L "$receipt_dir/receipt" ] || [ ! -f "$link_target/keep.txt" ]; then
    fail "a receipt path link to a folder was replaced"
    return 1
  fi
  if [ -e "$case_bin/crapper" ] || [ -e "$case_skills/lagom-mode" ]; then
    fail "a receipt path link to a folder installed files"
    return 1
  fi
  return 0
}

run_case() {
  local case_name="$1"
  local func="$2"
  if "$func"; then
    printf 'PASS %s\n' "$case_name"
  else
    printf 'FAIL %s\n' "$case_name"
    failures=$((failures + 1))
  fi
}

run_case first-install case_first_install
run_case default-bin-dir case_default_bin_dir
run_case no-skills-dir case_no_skills_dir
run_case two-skills-dirs case_two_skills_dirs
run_case later-skills-dir-is-added case_later_skills_dir_is_added
run_case unknown-option case_unknown_option
run_case help case_help
run_case upgrade-uses-receipt case_upgrade_uses_receipt
run_case downgrade case_downgrade
run_case receipt-content case_receipt_content
run_case build-fails-keeps-old case_build_fails_keeps_old
run_case failed-build-leaves-no-folders case_failed_build_leaves_no_folders
run_case wrong-built-version-keeps-old case_wrong_built_version_keeps_old
run_case missing-cargo case_missing_cargo
run_case old-cargo case_old_cargo
run_case missing-c-compiler case_missing_c_compiler
run_case other-tool-first-on-path case_other_tool_first_on_path
run_case cargo-tool-names-uninstall case_cargo_tool_names_uninstall
run_case changed-skill-stops case_changed_skill_stops
run_case added-skill-file-stops case_added_skill_file_stops
run_case force-keeps-backup case_force_keeps_backup
run_case run-again-after-stopped-run case_run_again_after_stopped_run
run_case symlinked-skill-stops case_symlinked_skill_stops
run_case bin-dir-not-on-path case_bin_dir_not_on_path
run_case impl-recorded-only-when-given case_impl_recorded_only_when_given
run_case blood-not-available case_blood_not_available
run_case blood-receipt-names-impl-rust case_blood_receipt_names_impl_rust
run_case nothing-outside-named-folders case_nothing_outside_named_folders
run_case run-again-after-killed-run case_run_again_after_killed_run
run_case quoted-tilde-path case_quoted_tilde_path
run_case force-command-keeps-folders case_force_command_keeps_folders
run_case broken-c-compiler case_broken_c_compiler
run_case unwritable-bin-stops-before-changes case_unwritable_bin_stops_before_changes
run_case home-unset-with-folders case_home_unset_with_folders
run_case blood-receipt-command-keeps-folders case_blood_receipt_command_keeps_folders
run_case leftover-receipt-temp-removed case_leftover_receipt_temp_removed
run_case tool-target-folder-or-link-stops case_tool_target_folder_or_link_stops
run_case bin-dir-matches-skills-dir-stops case_bin_dir_matches_skills_dir_stops
run_case skill-target-directory-stops case_skill_target_directory_stops
run_case skill-folder-from-receipt-replaced case_skill_folder_from_receipt_replaced
run_case bin-dir-special-characters-path-line case_bin_dir_special_characters_path_line
run_case skills-dir-case-uses-receipt case_skills_dir_case_uses_receipt
run_case path-case-matches-bin-dir case_path_case_matches_bin_dir
run_case receipt-write-fails-keeps-old case_receipt_write_fails_keeps_old
run_case cut-off-checksum-receipt-installs case_cut_off_checksum_receipt_installs
run_case skill-list-write-failure-stops case_skill_list_write_failure_stops
run_case parent-step-path-collision-stops case_parent_step_path_collision_stops
run_case path-entry-parent-step-ignored case_path_entry_parent_step_ignored
run_case relative-missing-path-entry-ignored case_relative_missing_path_entry_ignored
run_case tilde-path-entry-is-literal case_tilde_path_entry_is_literal
run_case tilde-path-entry-conflict-stops case_tilde_path_entry_conflict_stops
run_case tilde-parent-step-path-entry-ignored case_tilde_parent_step_path_entry_ignored
run_case tilde-plus-path-entry-conflict-stops case_tilde_plus_path_entry_conflict_stops
run_case tilde-tool-folder-entry-reinstall-passes case_tilde_tool_folder_entry_reinstall_passes
run_case non-executable-path-entry-ignored case_non_executable_path_entry_ignored
run_case backslash-skills-path-checksum-receipt case_backslash_skills_path_checksum_receipt
run_case skills-dir-receipt-folder-overlap-stops case_skills_dir_receipt_folder_overlap_stops
run_case receipt-in-skills-folder-force-stops case_receipt_in_skills_folder_force_stops
run_case receipt-folder-symlink-stops case_receipt_folder_symlink_stops
run_case backup-folder-symlink-stops case_backup_folder_symlink_stops
run_case bin-dir-backup-folder-overlap-stops case_bin_dir_backup_folder_overlap_stops
run_case backup-folder-inside-tool-target-stops case_backup_folder_inside_tool_target_stops
run_case skill-folder-file-stops case_skill_folder_file_stops
run_case missing-checksum-program-stops case_missing_checksum_program_stops
run_case path-entry-symlink-parent-ignored case_path_entry_symlink_parent_ignored
run_case symlink-parent-folder-option-resolves case_symlink_parent_folder_option_resolves
run_case cdpath-relative-script-path case_cdpath_relative_script_path
run_case checkout-is-skill-target-stops case_checkout_is_skill_target_stops
run_case checkout-inside-skill-target-stops case_checkout_inside_skill_target_stops
run_case skills-dir-in-checkout-sources-stops case_skills_dir_in_checkout_sources_stops
run_case skills-dir-inside-checkout-installs case_skills_dir_inside_checkout_installs
run_case receipt-folder-in-checkout-sources-stops case_receipt_folder_in_checkout_sources_stops
run_case receipt-path-is-folder-stops case_receipt_path_is_folder_stops

if [ "$failures" -ne 0 ]; then
  exit 1
fi
exit 0
