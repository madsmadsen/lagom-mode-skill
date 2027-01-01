#!/usr/bin/env bash
# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
#
# Installs the three tools and the four skills from this checkout (RL-6 to RL-12).

set -u
unset CDPATH

work_dir=""
active_temp=""

err() {
  printf '%s\n' "$1" >&2
}

print_help() {
  printf '%s\n' \
    'Usage: ./install.sh [options]' \
    '' \
    'Install the four skills and the three tools from this checkout.' \
    '' \
    'Options:' \
    '  --impl blood|rust   Tool implementation to install (default: rust)' \
    '  --bin-dir <dir>     Folder for the tools (default: ~/.local/bin)' \
    '  --skills-dir <dir>  Folder for the skills. Repeat to install in more folders.' \
    '  --force             Copy a changed skill folder to backup/ and replace it' \
    '  --help              Print this help and exit' \
    '' \
    'Examples:' \
    '  ./install.sh --skills-dir ~/.claude/skills' \
    '  ./install.sh --skills-dir ~/.codex/skills'
}

cleanup() {
  if [ -n "${active_temp:-}" ]; then
    rm -f "$active_temp" 2>/dev/null || true
    active_temp=""
  fi
  if [ -n "${work_dir:-}" ] && [ -d "$work_dir" ]; then
    rm -rf "$work_dir" 2>/dev/null || true
    work_dir=""
  fi
}

on_signal() {
  cleanup
  exit 1
}

option_error() {
  printf '%s\n' "$1" >&2
  print_help >&2
  exit 1
}

dir_of() {
  local _path="$1" _dir
  case "$_path" in
    */*) _dir="${_path%/*}" ;;
    *) _dir="." ;;
  esac
  if [ -z "$_dir" ]; then
    _dir="/"
  fi
  printf '%s\n' "$_dir"
}

collapse_path() {
  local _in="$1" _out="" _part
  _in="${_in#/}"
  while [ -n "$_in" ]; do
    _part="${_in%%/*}"
    case "$_in" in
      */*) _in="${_in#*/}" ;;
      *) _in="" ;;
    esac
    case "$_part" in
      ""|.) ;;
      ..)
        if [ -n "$_out" ]; then
          _out="${_out%/*}"
        fi
        ;;
      *)
        _out="$_out/$_part"
        ;;
    esac
  done
  if [ -z "$_out" ]; then
    printf '/\n'
  else
    printf '%s\n' "$_out"
  fi
}

resolve_existing_prefix() {
  local _path="$1" _suffix _probe _base _parent _canon
  _suffix=""
  _probe="$_path"
  while [ "$_probe" != "/" ] && [ "${_probe%/}" != "$_probe" ]; do
    _probe="${_probe%/}"
  done
  while [ ! -d "$_probe" ]; do
    _base="${_probe##*/}"
    if [ -z "$_base" ] || [ "$_probe" = "/" ]; then
      break
    fi
    _suffix="/$_base$_suffix"
    _parent="${_probe%/*}"
    if [ -z "$_parent" ]; then
      _probe="/"
    else
      _probe="$_parent"
    fi
  done
  if [ -d "$_probe" ]; then
    _canon="$(cd -P "$_probe" 2>/dev/null && pwd -P)" || _canon="$_probe"
  else
    _canon="$_probe"
  fi
  if [ -z "$_canon" ]; then
    _canon="/"
  fi
  if [ "$_canon" = "/" ]; then
    printf '/%s\n' "${_suffix#/}"
  else
    printf '%s%s\n' "$_canon" "$_suffix"
  fi
}

abs_path_literal() {
  local _path="$1" _resolved
  case "$_path" in
    /*) ;;
    *) _path="$(pwd)/$_path" ;;
  esac
  _resolved="$(resolve_existing_prefix "$_path")"
  _resolved="$(collapse_path "$_resolved")"
  _resolved="$(resolve_existing_prefix "$_resolved")"
  _resolved="$(collapse_path "$_resolved")"
  printf '%s\n' "$_resolved"
}

abs_path() {
  local _path="$1"
  case "$_path" in
    "~") _path="${HOME:-}" ;;
    "~/"*) _path="${HOME:-}/${_path#"~/"}" ;;
  esac
  abs_path_literal "$_path"
}

skill_version_from_file() {
  local _file="$1"
  [ -r "$_file" ] || return 1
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
    }' "$_file"
}

cargo_version_from_file() {
  local _file="$1"
  [ -r "$_file" ] || return 1
  awk '
    /^\[package\]/ { in_pkg = 1; next }
    /^\[/ { in_pkg = 0 }
    in_pkg && /^version = "/ {
      line = $0
      sub(/^version = "/, "", line)
      sub(/"$/, "", line)
      print line
      exit
    }' "$_file"
}

sha256_file() {
  local _out _sum
  if [ "$sha_tool" = "shasum" ]; then
    _out="$(shasum -a 256 "$1")" || return 1
  else
    _out="$(sha256sum "$1")" || return 1
  fi
  _sum="${_out%% *}"
  printf '%s\n' "${_sum#\\}"
}

old_checksum_for() {
  local _want="$1" _line _rest _sum _path _want_key
  [ "$receipt_exists" -eq 1 ] || return 0
  while IFS= read -r _line || [ -n "$_line" ]; do
    case "$_line" in
      "sha256 "*)
        _rest="${_line#sha256 }"
        _sum="${_rest%% *}"
        _path="${_rest#* }"
        if [ "$_path" = "$_want" ]; then
          printf '%s\n' "$_sum"
          return 0
        fi
        ;;
    esac
  done < "$receipt_path"
  _want_key="$(path_case_key "$_want")"
  while IFS= read -r _line || [ -n "$_line" ]; do
    case "$_line" in
      "sha256 "*)
        _rest="${_line#sha256 }"
        _sum="${_rest%% *}"
        _path="${_rest#* }"
        case "$_path" in
          /*) ;;
          *) continue ;;
        esac
        if [ "$(path_case_key "$_path")" = "$_want_key" ]; then
          printf '%s\n' "$_sum"
          return 0
        fi
        ;;
    esac
  done < "$receipt_path"
  return 0
}

path_case_key() {
  local _path="$1" _probe _toggled
  _probe="$_path"
  while [ "$_probe" != "/" ] && [ ! -d "$_probe" ]; do
    case "$_probe" in
      */*) _probe="${_probe%/*}" ;;
      *) _probe="/" ;;
    esac
    if [ -z "$_probe" ]; then
      _probe="/"
    fi
  done
  if [ -d "$_probe" ] && [ "$_probe" != "/" ]; then
    _toggled="$(printf '%s' "$_probe" | tr '[:lower:][:upper:]' '[:upper:][:lower:]')"
    if [ "$_toggled" != "$_probe" ] && [ -d "$_toggled" ] && [ "$_probe" -ef "$_toggled" ]; then
      printf '%s\n' "$_path" | tr '[:upper:]' '[:lower:]'
      return 0
    fi
  fi
  printf '%s\n' "$_path"
}

same_path() {
  if [ "$1" = "$2" ]; then
    return 0
  fi
  [ "$(path_case_key "$1")" = "$(path_case_key "$2")" ]
}

path_entry_usable() {
  local _entry="$1" _probe _base
  if [ -d "$_entry" ]; then
    return 0
  fi
  _probe="$_entry"
  while [ "$_probe" != "/" ] && [ "${_probe%/}" != "$_probe" ]; do
    _probe="${_probe%/}"
  done
  while [ -n "$_probe" ] && [ "$_probe" != "/" ] && [ ! -d "$_probe" ]; do
    _base="${_probe##*/}"
    if [ "$_base" = ".." ]; then
      return 1
    fi
    case "$_probe" in
      */*) _probe="${_probe%/*}" ;;
      *) _probe="/" ;;
    esac
    if [ -z "$_probe" ]; then
      _probe="/"
    fi
  done
  return 0
}

path_entry_matches_bin_dir() {
  path_entry_usable "$1" || return 1
  same_path "$(abs_path_literal "$1")" "$bin_dir"
}

folder_matches_receipt() {
  local _folder="$1" _files _file _sum _old _count=0
  [ "$receipt_exists" -eq 1 ] || return 1
  _files="$(find "$_folder" ! -type d -print 2>/dev/null)" || return 1
  [ -n "$_files" ] || return 1
  while IFS= read -r _file; do
    if [ -L "$_file" ] || [ ! -f "$_file" ]; then
      return 1
    fi
    _sum="$(sha256_file "$_file")" || return 1
    _old="$(old_checksum_for "$_file")"
    if [ -z "$_old" ] || [ "$_sum" != "$_old" ]; then
      return 1
    fi
    _count=$((_count + 1))
  done < <(printf '%s\n' "$_files")
  [ "$_count" -gt 0 ]
}

add_unique_dir() {
  local _dir="$1" _i=0
  if [ -z "$_dir" ]; then
    return 0
  fi
  while [ "$_i" -lt "$skills_count" ]; do
    if same_path "${skills_dirs[$_i]}" "$_dir"; then
      return 0
    fi
    _i=$((_i + 1))
  done
  skills_dirs[$skills_count]="$_dir"
  skills_count=$((skills_count + 1))
}

find_conflict_for_tool() {
  local _tool="$1" _rest _entry _before _found _found_dir
  conflict_path=""
  conflict_dir=""
  if [ "$bin_on_path" -ne 1 ]; then
    return 0
  fi
  _before=""
  _rest="$PATH:"
  while [ -n "$_rest" ]; do
    _entry="${_rest%%:*}"
    _rest="${_rest#*:}"
    if [ -z "$_entry" ]; then
      _entry="."
    fi
    if path_entry_matches_bin_dir "$_entry"; then
      break
    fi
    if [ -z "$_before" ]; then
      _before="$_entry"
    else
      _before="$_before:$_entry"
    fi
  done
  [ -n "$_before" ] || return 0
  _found="$(PATH="$_before"; export PATH; type -P "$_tool" 2>/dev/null)" || return 0
  [ -n "$_found" ] || return 0
  if [ ! -f "$_found" ] || [ ! -x "$_found" ]; then
    return 0
  fi
  _found_dir="$(abs_path_literal "$(dir_of "$_found")")"
  if same_path "$_found_dir" "$bin_dir"; then
    return 0
  fi
  conflict_path="$_found"
  conflict_dir="$_found_dir"
  return 0
}

is_replace_target() {
  local _target="$1" _i=0
  while [ "$_i" -lt "$replace_count" ]; do
    if [ "${replace_targets[$_i]}" = "$_target" ]; then
      return 0
    fi
    _i=$((_i + 1))
  done
  return 1
}

check_write_dir() {
  local _dir="$1" _existing _parent
  _existing="$_dir"
  while [ ! -d "$_existing" ]; do
    if [ -e "$_existing" ] || [ -L "$_existing" ]; then
      err "Could not create $_dir. $_existing is not a directory. Move it away and run again."
      return 1
    fi
    _parent="$(dir_of "$_existing")"
    if [ "$_parent" = "$_existing" ]; then
      break
    fi
    _existing="$_parent"
  done
  if [ ! -d "$_existing" ]; then
    err "Could not create $_dir. Check permissions and run again."
    return 1
  fi
  if [ ! -w "$_existing" ] || [ ! -x "$_existing" ]; then
    err "Cannot write to $_dir. Check permissions and run again."
    return 1
  fi
  return 0
}

check_write_dirs() {
  local _i=0 _target_skills_dir _skill
  check_write_dir "$bin_dir" || return 1
  check_write_dir "$receipt_dir" || return 1
  while [ "$_i" -lt "$skills_count" ]; do
    _target_skills_dir="${skills_dirs[$_i]}"
    for _skill in lagom-mode crapper dryer mutator; do
      check_write_dir "$_target_skills_dir/$_skill" || return 1
    done
    _i=$((_i + 1))
  done
  return 0
}

shell_quote() {
  printf "'%s'" "$(printf '%s' "$1" | sed "s/'/'\\\\''/g")"
}

install_file() {
  local _src="$1" _dest="$2" _mode="$3" _dir _tmp
  _dir="$(dir_of "$_dest")"
  mkdir -p "$_dir" || return 1
  _tmp="$(mktemp "$_dir/.lagom-install-tmp.XXXXXX")" || return 1
  active_temp="$_tmp"
  if ! cp -p "$_src" "$_tmp"; then
    rm -f "$_tmp"
    active_temp=""
    return 1
  fi
  if [ -n "$_mode" ]; then
    if ! chmod "$_mode" "$_tmp"; then
      rm -f "$_tmp"
      active_temp=""
      return 1
    fi
  fi
  if ! mv "$_tmp" "$_dest"; then
    rm -f "$_tmp"
    active_temp=""
    return 1
  fi
  active_temp=""
  return 0
}

validate_versions() {
  local _tool _skill _version
  if [ ! -r "$root/VERSION" ]; then
    err "VERSION is missing from $root."
    return 1
  fi
  set_version="$(tr -d '[:space:]' < "$root/VERSION")" || {
    err "Could not read $root/VERSION."
    return 1
  }
  if [ -z "$set_version" ]; then
    err "VERSION is empty."
    return 1
  fi
  for _tool in crapper dryer mutator; do
    _version="$(cargo_version_from_file "$root/tools/$_tool/Cargo.toml")" || {
      err "Could not read the version of $_tool."
      return 1
    }
    if [ -z "$_version" ]; then
      err "tools/$_tool/Cargo.toml has no package version."
      return 1
    fi
  done
  for _skill in lagom-mode crapper dryer mutator; do
    _version="$(skill_version_from_file "$root/skills/$_skill/SKILL.md")" || {
      err "Could not read the version of skill $_skill."
      return 1
    }
    if [ -z "$_version" ]; then
      err "skills/$_skill/SKILL.md has no metadata.version."
      return 1
    fi
  done
  return 0
}

build_tools() {
  local _tool
  build_root="$work_dir/cargo"
  mkdir -p "$build_root" || return 1
  for _tool in crapper dryer mutator; do
    if ! CARGO_TARGET_DIR="$work_dir/target" cargo install --locked --path "$root/tools/$_tool" --root "$build_root"; then
      err "Failed to build $_tool. The old install was not changed."
      return 1
    fi
    if [ ! -x "$build_root/bin/$_tool" ]; then
      err "The build of $_tool produced no binary in $build_root/bin. The old install was not changed."
      return 1
    fi
  done
  return 0
}

check_built_tools() {
  local _tool _version _expected _actual
  for _tool in crapper dryer mutator; do
    _version="$(cargo_version_from_file "$root/tools/$_tool/Cargo.toml")" || return 1
    _expected="$_tool $_version (rust)"
    _actual=""
    if ! _actual="$("$build_root/bin/$_tool" --version 2>"$work_dir/version-$_tool.err")"; then
      err "The built $_tool failed --version. The old install was not changed."
      return 1
    fi
    if [ "$_actual" != "$_expected" ]; then
      err "The built $_tool reports '$_actual', expected '$_expected'. The old install was not changed."
      return 1
    fi
  done
  return 0
}

make_backups() {
  local _backup_root _i _target _base _dest _n
  if [ "$replace_count" -eq 0 ]; then
    return 0
  fi
  _backup_root="$receipt_dir/backup"
  mkdir -p "$_backup_root" || {
    err "Could not create $_backup_root. Check permissions and run again."
    return 1
  }
  _i=0
  while [ "$_i" -lt "$replace_count" ]; do
    _target="${replace_targets[$_i]}"
    _base="${_target##*/}"
    _dest="$_backup_root/$_base"
    _n=1
    while [ -e "$_dest" ] || [ -L "$_dest" ]; do
      _dest="$_backup_root/$_base.$_n"
      _n=$((_n + 1))
    done
    if ! cp -R "$_target" "$_dest"; then
      err "Could not copy $_target to $_dest. The old install was not changed."
      return 1
    fi
    _i=$((_i + 1))
  done
  return 0
}

install_skills() {
  local _i=0 _target_skills_dir _skill _src_dir _target _entries _oldfile _rel _src_file _dest _dirs _olddir
  while [ "$_i" -lt "$skills_count" ]; do
    _target_skills_dir="${skills_dirs[$_i]}"
    for _skill in lagom-mode crapper dryer mutator; do
      _src_dir="$root/skills/$_skill"
      _target="$_target_skills_dir/$_skill"
      if is_replace_target "$_target"; then
        if ! rm -rf "$_target"; then
          err "Could not replace $_target."
          return 1
        fi
      elif [ -d "$_target" ]; then
        _entries="$(find "$_target" ! -type d -print 2>/dev/null)" || {
          err "Could not list $_target."
          return 1
        }
        if [ -n "$_entries" ]; then
          while IFS= read -r _oldfile; do
            _rel="${_oldfile#"$_target"/}"
            if [ ! -f "$_src_dir/$_rel" ]; then
              rm -f "$_oldfile" || {
                err "Could not remove old skill file $_oldfile."
                return 1
              }
            fi
          done < <(printf '%s\n' "$_entries")
        fi
        _dirs="$(find "$_target" -depth -type d -print 2>/dev/null)"
        if [ -n "$_dirs" ]; then
          while IFS= read -r _olddir; do
            if [ "$_olddir" != "$_target" ]; then
              rmdir "$_olddir" 2>/dev/null || true
            fi
          done < <(printf '%s\n' "$_dirs")
        fi
      fi
      _entries="$(find "$_src_dir" -type f -print 2>/dev/null)" || {
        err "Could not list $_src_dir."
        return 1
      }
      if [ -n "$_entries" ]; then
        while IFS= read -r _src_file; do
          _rel="${_src_file#"$_src_dir"/}"
          _dest="$_target/$_rel"
          if ! install_file "$_src_file" "$_dest" ""; then
            err "Could not install $_dest. Check permissions and run again."
            return 1
          fi
        done < <(printf '%s\n' "$_entries")
      fi
    done
    _i=$((_i + 1))
  done
  return 0
}

remove_leftover_temps() {
  local _dir="$1" _prefix="$2" _file
  [ -d "$_dir" ] || return 0
  for _file in "$_dir/$_prefix"*; do
    if [ -f "$_file" ] && [ ! -L "$_file" ]; then
      if ! rm -f "$_file"; then
        err "Could not remove the temporary file $_file."
        return 1
      fi
    fi
  done
  return 0
}

install_tools() {
  local _tool
  remove_leftover_temps "$bin_dir" ".lagom-install-tmp." || return 1
  for _tool in crapper dryer mutator; do
    if ! install_file "$build_root/bin/$_tool" "$bin_dir/$_tool" "0755"; then
      err "Could not install $bin_dir/$_tool. Check permissions and run again."
      return 1
    fi
  done
  return 0
}

write_receipt_body() {
  local _tool _skill _version _sum _i=0 _target_skills_dir _target _entries _file
  printf 'version %s\n' "$set_version"
  for _skill in lagom-mode crapper dryer mutator; do
    _version="$(skill_version_from_file "$root/skills/$_skill/SKILL.md")" || return 1
    printf 'part skill %s %s\n' "$_skill" "$_version"
  done
  for _tool in crapper dryer mutator; do
    _version="$(cargo_version_from_file "$root/tools/$_tool/Cargo.toml")" || return 1
    printf 'part tool %s %s\n' "$_tool" "$_version"
  done
  printf 'bin-dir %s\n' "$bin_dir"
  _i=0
  while [ "$_i" -lt "$skills_count" ]; do
    printf 'skills-dir %s\n' "${skills_dirs[$_i]}"
    _i=$((_i + 1))
  done
  if [ "$impl_given" -eq 1 ] || [ -n "$old_impl" ]; then
    printf 'impl %s\n' "$impl"
  fi
  for _tool in crapper dryer mutator; do
    _sum="$(sha256_file "$bin_dir/$_tool")" || return 1
    printf 'sha256 %s %s\n' "$_sum" "$bin_dir/$_tool"
  done
  _i=0
  while [ "$_i" -lt "$skills_count" ]; do
    _target_skills_dir="${skills_dirs[$_i]}"
    for _skill in lagom-mode crapper dryer mutator; do
      _target="$_target_skills_dir/$_skill"
      _entries="$(find "$_target" -type f -print | sort)" || return 1
      if [ -n "$_entries" ]; then
        while IFS= read -r _file; do
          _sum="$(sha256_file "$_file")" || return 1
          printf 'sha256 %s %s\n' "$_sum" "$_file"
        done < <(printf '%s\n' "$_entries")
      fi
    done
    _i=$((_i + 1))
  done
  return 0
}

write_receipt() {
  local _tmp _body
  mkdir -p "$receipt_dir" || {
    err "Could not create $receipt_dir. Check permissions and run again."
    return 1
  }
  remove_leftover_temps "$receipt_dir" ".receipt." || return 1
  _tmp="$(mktemp "$receipt_dir/.receipt.XXXXXX")" || return 1
  active_temp="$_tmp"
  if ! _body="$(write_receipt_body)"; then
    rm -f "$_tmp"
    active_temp=""
    err "Could not write the receipt $receipt_path."
    return 1
  fi
  # Write through cat so a failed write, for example a full disk, is reported.
  if ! printf '%s\n' "$_body" | cat > "$_tmp"; then
    rm -f "$_tmp"
    active_temp=""
    err "Could not write the receipt $receipt_path."
    return 1
  fi
  if ! mv "$_tmp" "$receipt_path"; then
    rm -f "$_tmp"
    active_temp=""
    err "Could not write the receipt $receipt_path."
    return 1
  fi
  active_temp=""
  return 0
}

check_tool_targets() {
  local _tool _dest _dest_key _i _target_skills_dir _target_skill _target_skill_key _backup_dir _backup_key
  _backup_dir="$receipt_dir/backup"
  _backup_key="$(path_case_key "$(abs_path_literal "$_backup_dir")")"
  for _tool in crapper dryer mutator; do
    _dest="$bin_dir/$_tool"
    _dest_key="$(path_case_key "$_dest")"
    if [ -L "$_dest" ]; then
      err "$_dest is a symbolic link. Remove the link and run the installer again. --force does not replace symbolic links."
      return 1
    fi
    if [ -e "$_dest" ] && [ ! -f "$_dest" ]; then
      err "$_dest exists and is not a file. Move it away and run the installer again."
      return 1
    fi
    case "$_dest_key" in
      "$_backup_key"|"$_backup_key"/*)
        err "The bin folder $bin_dir puts the tool target $_dest in the backup folder $_backup_dir. Use a different --bin-dir or set another XDG_DATA_HOME."
        return 1
        ;;
    esac
    case "$_backup_key" in
      "$_dest_key"/*)
        err "The bin folder $bin_dir puts the backup folder $_backup_dir inside the tool target $_dest. Use a different --bin-dir or set another XDG_DATA_HOME."
        return 1
        ;;
    esac
    _i=0
    while [ "$_i" -lt "$skills_count" ]; do
      _target_skills_dir="${skills_dirs[$_i]}"
      _target_skill="$_target_skills_dir/$_tool"
      _target_skill_key="$(path_case_key "$_target_skill")"
      case "$_target_skill_key" in
        "$_dest_key"|"$_dest_key"/*)
          err "The skills folder $_target_skills_dir puts $_target_skill where the tool $_dest belongs. Use a different --skills-dir or --bin-dir."
          return 1
          ;;
      esac
      _i=$((_i + 1))
    done
  done
  return 0
}

check_skill_target_overlap() {
  local _target_skills_dir="$1" _target="$2" _target_key="$3" _root_key="$4" _root_phrase="$5" _fix="$6"
  if [ "$_target_key" = "$_root_key" ]; then
    err "The skills folder $_target_skills_dir makes $_target the same folder as $_root_phrase. $_fix"
    return 1
  fi
  case "$_target_key" in
    "$_root_key"/*)
      err "The skills folder $_target_skills_dir puts $_target inside $_root_phrase. $_fix"
      return 1
      ;;
  esac
  case "$_root_key" in
    "$_target_key"/*)
      err "The skills folder $_target_skills_dir puts $_root_phrase inside the skill folder $_target. $_fix"
      return 1
      ;;
  esac
  return 0
}

check_folder_in_source() {
  local _folder="$1" _folder_key="$2" _label="$3" _fix="$4" _source="$5" _source_key="$6" _root="$7" _phrase
  _phrase="the source folder $_source of the checkout $_root"
  if [ "$_folder_key" = "$_source_key" ]; then
    err "The $_label folder $_folder is the same folder as $_phrase. $_fix"
    return 1
  fi
  case "$_folder_key" in
    "$_source_key"/*)
      err "The $_label folder $_folder is inside $_phrase. $_fix"
      return 1
      ;;
  esac
  return 0
}

check_receipt_path() {
  local _path="$1"
  if [ -d "$_path" ]; then
    err "The receipt path $_path is a folder. Move or remove it and run the installer again."
    return 1
  fi
  return 0
}

check_skill_targets() {
  local _i=0 _target_skills_dir _skill _target _target_key _receipt_key _backup_dir _backup_key _root_key
  local _skills_src _tools_src _skills_src_key _tools_src_key
  _receipt_key="$(path_case_key "$(abs_path_literal "$receipt_dir")")"
  _backup_dir="$receipt_dir/backup"
  _backup_key="$(path_case_key "$(abs_path_literal "$_backup_dir")")"
  _root_key="$(path_case_key "$(abs_path_literal "$root")")"
  _skills_src="$root/skills"
  _tools_src="$root/tools"
  _skills_src_key="$(path_case_key "$(abs_path_literal "$_skills_src")")"
  _tools_src_key="$(path_case_key "$(abs_path_literal "$_tools_src")")"
  check_folder_in_source "$receipt_dir" "$_receipt_key" "receipt" "Set another XDG_DATA_HOME." "$_skills_src" "$_skills_src_key" "$root" || return 1
  check_folder_in_source "$receipt_dir" "$_receipt_key" "receipt" "Set another XDG_DATA_HOME." "$_tools_src" "$_tools_src_key" "$root" || return 1
  check_folder_in_source "$_backup_dir" "$_backup_key" "backup" "Move or remove the backup folder $_backup_dir, or set another XDG_DATA_HOME." "$_skills_src" "$_skills_src_key" "$root" || return 1
  check_folder_in_source "$_backup_dir" "$_backup_key" "backup" "Move or remove the backup folder $_backup_dir, or set another XDG_DATA_HOME." "$_tools_src" "$_tools_src_key" "$root" || return 1
  while [ "$_i" -lt "$skills_count" ]; do
    _target_skills_dir="${skills_dirs[$_i]}"
    for _skill in lagom-mode crapper dryer mutator; do
      _target="$_target_skills_dir/$_skill"
      _target_key="$(path_case_key "$_target")"
      if [ "$_root_key" = "$_target_key" ]; then
        err "The checkout $root is the skill folder $_target. Move the checkout out of $_target or use a different --skills-dir. --force does not replace the checkout."
        return 1
      fi
      case "$_root_key" in
        "$_target_key"/*)
          err "The checkout $root is inside the skill folder $_target. Move the checkout out of $_target or use a different --skills-dir. --force does not replace the checkout."
          return 1
          ;;
      esac
      check_skill_target_overlap "$_target_skills_dir" "$_target" "$_target_key" "$_skills_src_key" "the source folder $_skills_src of the checkout $root" "Use a different --skills-dir." || return 1
      check_skill_target_overlap "$_target_skills_dir" "$_target" "$_target_key" "$_tools_src_key" "the source folder $_tools_src of the checkout $root" "Use a different --skills-dir." || return 1
      check_skill_target_overlap "$_target_skills_dir" "$_target" "$_target_key" "$_receipt_key" "the receipt folder $receipt_dir" "Use a different --skills-dir or set another XDG_DATA_HOME." || return 1
      check_skill_target_overlap "$_target_skills_dir" "$_target" "$_target_key" "$_backup_key" "the backup folder $_backup_dir" "Move or remove the backup folder $_backup_dir, use a different --skills-dir, or set another XDG_DATA_HOME." || return 1
    done
    _i=$((_i + 1))
  done
  return 0
}

# Main

case "$0" in
  */*) script_dir="${0%/*}" ;;
  *) script_dir="." ;;
esac
root="$(cd -P "$script_dir" && pwd -P)" || {
  err "Could not find the checkout folder."
  exit 1
}

impl="rust"
impl_given=0
bin_dir_arg=""
bin_dir_given=0
force=0
show_help=0
unknown=""
skills_args_count=0
skills_args=()

while [ $# -gt 0 ]; do
  case "$1" in
    --impl)
      if [ $# -lt 2 ]; then
        option_error "Option --impl needs a value: blood or rust."
      fi
      shift
      case "$1" in
        blood|rust)
          impl="$1"
          impl_given=1
          ;;
        *)
          option_error "Invalid value for --impl: $1. Use blood or rust."
          ;;
      esac
      ;;
    --bin-dir)
      if [ $# -lt 2 ] || [ -z "$2" ]; then
        option_error "Option --bin-dir needs a folder."
      fi
      shift
      bin_dir_arg="$1"
      bin_dir_given=1
      ;;
    --skills-dir)
      if [ $# -lt 2 ] || [ -z "$2" ]; then
        option_error "Option --skills-dir needs a folder."
      fi
      shift
      skills_args[$skills_args_count]="$1"
      skills_args_count=$((skills_args_count + 1))
      ;;
    --force)
      force=1
      ;;
    --help)
      show_help=1
      ;;
    *)
      unknown="$1"
      break
      ;;
  esac
  shift
done

if [ -n "$unknown" ]; then
  printf 'Unknown option: %s\n' "$unknown" >&2
  print_help >&2
  exit 1
fi
if [ "$show_help" -eq 1 ]; then
  print_help
  exit 0
fi
if [ "$impl_given" -eq 1 ] && [ "$impl" = "blood" ]; then
  err "This release has no Blood version of the tools."
  exit 1
fi
folders_args=""
if [ "$bin_dir_given" -eq 1 ]; then
  folders_args="$folders_args --bin-dir $(shell_quote "$bin_dir_arg")"
fi
i=0
while [ "$i" -lt "$skills_args_count" ]; do
  folders_args="$folders_args --skills-dir $(shell_quote "${skills_args[$i]}")"
  i=$((i + 1))
done
force_command="./install.sh --force"
if [ "$impl_given" -eq 1 ]; then
  force_command="$force_command --impl $impl"
fi
force_command="$force_command$folders_args"
rust_command="./install.sh --impl rust"
if [ "$force" -eq 1 ]; then
  rust_command="$rust_command --force"
fi
rust_command="$rust_command$folders_args"

home_dir="${HOME:-}"
if [ -z "$home_dir" ]; then
  i=0
  while [ "$i" -lt "$skills_args_count" ]; do
    case "${skills_args[$i]}" in
      "~"|"~/"*)
        err "HOME is not set. Use an absolute path instead of ${skills_args[$i]}."
        exit 1
        ;;
    esac
    i=$((i + 1))
  done
  if [ "$bin_dir_given" -eq 1 ]; then
    case "$bin_dir_arg" in
      "~"|"~/"*)
        err "HOME is not set. Use an absolute path instead of $bin_dir_arg."
        exit 1
        ;;
    esac
  fi
fi

xdg_data="${XDG_DATA_HOME:-}"
if [ -z "$xdg_data" ]; then
  if [ -z "$home_dir" ]; then
    err "HOME is not set. Set HOME or set XDG_DATA_HOME."
    exit 1
  fi
  xdg_data="$home_dir/.local/share"
fi
receipt_base="$(abs_path "$xdg_data")"
receipt_dir="$receipt_base/lagom-mode"
receipt_path="$receipt_dir/receipt"
check_receipt_path "$receipt_path" || exit 1
receipt_exists=0
old_bin_dir=""
old_impl=""
old_skills_count=0
old_skills_dirs=()
if [ -f "$receipt_path" ]; then
  receipt_exists=1
  while IFS= read -r line || [ -n "$line" ]; do
    case "$line" in
      "bin-dir "*)
        old_bin_dir="${line#bin-dir }"
        ;;
      "impl "*)
        old_impl="${line#impl }"
        ;;
      "skills-dir "*)
        old_skills_dirs[$old_skills_count]="${line#skills-dir }"
        old_skills_count=$((old_skills_count + 1))
        ;;
    esac
  done < "$receipt_path"
fi
if [ "$impl_given" -eq 0 ] && [ -n "$old_impl" ]; then
  impl="$old_impl"
fi
if [ "$impl" = "blood" ]; then
  err "The receipt $receipt_path records impl blood. This release has no Blood version of the tools. Run $rust_command to install the Rust tools."
  exit 1
fi

if [ "$bin_dir_given" -eq 1 ]; then
  bin_dir="$(abs_path "$bin_dir_arg")"
elif [ "$receipt_exists" -eq 1 ] && [ -n "$old_bin_dir" ]; then
  bin_dir="$(abs_path "$old_bin_dir")"
elif [ "$receipt_exists" -eq 1 ]; then
  err "The receipt $receipt_path has no bin-dir. Pass --bin-dir or remove the receipt."
  exit 1
else
  if [ -z "$home_dir" ]; then
    err "HOME is not set. Set HOME, or pass --bin-dir <dir>."
    exit 1
  fi
  bin_dir="$(abs_path "$home_dir/.local/bin")"
fi

skills_dirs=()
skills_count=0
if [ "$receipt_exists" -eq 1 ]; then
  i=0
  while [ "$i" -lt "$old_skills_count" ]; do
    add_unique_dir "$(abs_path "${old_skills_dirs[$i]}")"
    i=$((i + 1))
  done
fi
i=0
while [ "$i" -lt "$skills_args_count" ]; do
  add_unique_dir "$(abs_path "${skills_args[$i]}")"
  i=$((i + 1))
done
if [ "$skills_count" -eq 0 ]; then
  err "No skills folder is selected. Pass --skills-dir <dir>, for example:"
  err "  --skills-dir ~/.claude/skills"
  err "  --skills-dir ~/.codex/skills"
  exit 1
fi

if ! command -v cargo >/dev/null 2>&1; then
  err "cargo is missing. Install Rust 1.90 or later from https://rustup.rs."
  exit 1
fi
cargo_version_output="$(cargo --version 2>/dev/null)" || {
  err "cargo --version failed. Install Rust 1.90 or later from https://rustup.rs."
  exit 1
}
cargo_version_word="${cargo_version_output#cargo }"
cargo_version_word="${cargo_version_word%% *}"
cargo_version_word="${cargo_version_word%%[-+]*}"
cargo_invalid=0
case "$cargo_version_word" in
  *.*) ;;
  *) cargo_invalid=1 ;;
esac
cargo_major="${cargo_version_word%%.*}"
cargo_rest="${cargo_version_word#*.}"
cargo_minor="${cargo_rest%%.*}"
case "$cargo_major" in
  ''|*[!0-9]*) cargo_invalid=1 ;;
esac
case "$cargo_minor" in
  ''|*[!0-9]*) cargo_invalid=1 ;;
esac
if [ "$cargo_invalid" -ne 0 ]; then
  err "Could not read the cargo version from: $cargo_version_output. Install Rust 1.90 or later from https://rustup.rs."
  exit 1
fi
cargo_major_number=$((10#$cargo_major))
cargo_minor_number=$((10#$cargo_minor))
if [ "$cargo_major_number" -lt 1 ] || { [ "$cargo_major_number" -eq 1 ] && [ "$cargo_minor_number" -lt 90 ]; }; then
  err "cargo $cargo_version_word is older than 1.90. Update Rust with: rustup update stable"
  exit 1
fi
cc_ok=1
if ! command -v cc >/dev/null 2>&1; then
  cc_ok=0
elif ! printf 'int main(void){return 0;}\n' | cc -x c -c - -o /dev/null >/dev/null 2>&1; then
  cc_ok=0
fi
if [ "$cc_ok" -ne 1 ]; then
  err "No C compiler 'cc' found. On macOS run: xcode-select --install. On Ubuntu install build-essential."
  exit 1
fi

if command -v shasum >/dev/null 2>&1; then
  sha_tool="shasum"
elif command -v sha256sum >/dev/null 2>&1; then
  sha_tool="sha256sum"
else
  err "Neither shasum nor sha256sum is installed. Install one of them and run the installer again."
  exit 1
fi

if [ -n "${CARGO_HOME:-}" ]; then
  cargo_bin_dir="$(abs_path "$CARGO_HOME/bin")"
elif [ -n "$home_dir" ]; then
  cargo_bin_dir="$(abs_path "$home_dir/.cargo/bin")"
else
  cargo_bin_dir=""
fi
bin_on_path=0
path_rest="$PATH:"
while [ -n "$path_rest" ]; do
  path_entry="${path_rest%%:*}"
  path_rest="${path_rest#*:}"
  if [ -z "$path_entry" ]; then
    path_entry="."
  fi
  if path_entry_matches_bin_dir "$path_entry"; then
    bin_on_path=1
    break
  fi
done

path_conflicts=0
for tool in crapper dryer mutator; do
  find_conflict_for_tool "$tool"
  if [ -n "$conflict_path" ]; then
    path_conflicts=1
    err "Another $tool comes before $bin_dir on PATH: $conflict_path"
    if same_path "$conflict_dir" "$cargo_bin_dir"; then
      err "Remove it with: cargo uninstall $tool"
    else
      err "Remove it or put $bin_dir before its folder on PATH."
    fi
  fi
done
if [ "$path_conflicts" -ne 0 ]; then
  exit 1
fi
check_tool_targets || exit 1
check_skill_targets || exit 1

replace_count=0
replace_targets=()
validation_failed=0
skills_dir_i=0
while [ "$skills_dir_i" -lt "$skills_count" ]; do
  target_skills_dir="${skills_dirs[$skills_dir_i]}"
  for skill in lagom-mode crapper dryer mutator; do
    target="$target_skills_dir/$skill"
    src_dir="$root/skills/$skill"
    if [ -L "$target" ]; then
      err "$target is a symbolic link. Remove the link and run the installer again. --force does not replace symbolic links."
      exit 1
    fi
    if [ -e "$target" ] && [ ! -d "$target" ]; then
      err "$target exists and is not a directory. Move it away and run the installer again."
      exit 1
    fi
    if [ ! -d "$target" ]; then
      continue
    fi
    folder_conflict=0
    entries="$(find "$target" ! -type d -print 2>/dev/null)" || {
      err "Could not list $target."
      exit 1
    }
    if [ -n "$entries" ]; then
      while IFS= read -r found; do
        case "${found##*/}" in
          .lagom-install-tmp.*) continue ;;
        esac
        if [ -L "$found" ] || [ ! -f "$found" ]; then
          if [ "$force" -ne 1 ]; then
            err "File $found is not a regular file and is not from the receipt or the new version."
          fi
          folder_conflict=1
          continue
        fi
        rel="${found#"$target"/}"
        src_file="$src_dir/$rel"
        installed_sum="$(sha256_file "$found")" || {
          err "Could not read $found."
          exit 1
        }
        old_sum="$(old_checksum_for "$found")"
        new_sum=""
        if [ -f "$src_file" ]; then
          new_sum="$(sha256_file "$src_file")" || {
            err "Could not read $src_file."
            exit 1
          }
        fi
        if [ -n "$old_sum" ] && [ "$installed_sum" = "$old_sum" ]; then
          :
        elif [ -n "$new_sum" ] && [ "$installed_sum" = "$new_sum" ]; then
          :
        else
          if [ "$force" -ne 1 ]; then
            err "File $found differs from the receipt and the new version."
          fi
          folder_conflict=1
        fi
      done < <(printf '%s\n' "$entries")
    fi
    if [ "$folder_conflict" -eq 0 ] && [ -d "$target" ]; then
      src_entries="$(find "$src_dir" -type f -print 2>/dev/null)" || {
        err "Could not list $src_dir."
        exit 1
      }
      if [ -n "$src_entries" ]; then
        while IFS= read -r src_file; do
          rel="${src_file#"$src_dir"/}"
          if [ -d "$target/$rel" ] && [ ! -L "$target/$rel" ]; then
            if [ "$force" -ne 1 ] && ! folder_matches_receipt "$target/$rel"; then
              err "File $target/$rel is a folder and is not from the receipt or the new version."
              folder_conflict=1
            elif [ "$force" -eq 1 ]; then
              folder_conflict=1
            fi
          fi
        done < <(printf '%s\n' "$src_entries")
      fi
    fi
    if [ "$folder_conflict" -eq 1 ]; then
      if [ "$force" -ne 1 ]; then
        err "Run $force_command to copy $target to $receipt_dir/backup and replace it."
        validation_failed=1
      else
        replace_targets[$replace_count]="$target"
        replace_count=$((replace_count + 1))
      fi
    fi
  done
  skills_dir_i=$((skills_dir_i + 1))
done
if [ "$validation_failed" -ne 0 ]; then
  exit 1
fi

validate_versions || exit 1
check_write_dirs || exit 1

work_dir="$(mktemp -d "${TMPDIR:-/tmp}/lagom-install.XXXXXX")" || {
  err "Could not create a temporary folder."
  exit 1
}
trap cleanup EXIT
trap on_signal HUP INT TERM

build_tools || exit 1
check_built_tools || exit 1
make_backups || exit 1
install_skills || exit 1
install_tools || exit 1
write_receipt || exit 1
cleanup

printf 'Installed lagom-mode %s to %s\n' "$set_version" "$bin_dir"
i=0
while [ "$i" -lt "$skills_count" ]; do
  printf 'Installed skills to %s\n' "${skills_dirs[$i]}"
  i=$((i + 1))
done
if [ "$bin_on_path" -ne 1 ]; then
  printf 'Add %s to PATH:\n' "$bin_dir"
  printf 'export PATH=%s:"$PATH"\n' "$(shell_quote "$bin_dir")"
fi
exit 0
