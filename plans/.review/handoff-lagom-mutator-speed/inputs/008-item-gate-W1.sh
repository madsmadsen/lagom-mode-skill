#!/bin/bash
# The item gate of W1 (plans 31 and 46): the tool runs of `review.ts lagom --lint --item W1`
# in flow step 7 of /implement. Run it at the root of your worktree, with each change committed. It judges nothing:
# ITEM_GATE gives the rules. ITEM_GATE_COVERAGE_COMMAND and ITEM_GATE_TEST_COMMAND replace the commands of the work
# item when they are set. An empty value means no command. A rule of `<plans>/.review/config.json` replaces the
# commands of the work item for its files; `commands.tsv` lists the commands of each run. Plan 48: a failed run of crapper
# or mutator also gets a run `-base` at the file base, in a worktree below '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed' that step-finish removes.
# Plan 53: the runs of one tool with the same coverage command share one run of the tool with --coverage-only when its
# --help lists --coverage-only and --coverage-report (`coverage-groups.tsv`), and the runs `-base` share one for each
# base key. The state of the groups and the keys is in files below <dir>/share, because bash 3.2 has no associative array.
# Plan 54: the runs of mutator read the copies of the crapper group of their command, with no producer of mutator, when
# each copy is an lcov.info and each file of mutator with that command has an extension of .rs (<dir>/share/mutator-<key>.joined).
# Plan 55: a consumer reads only the fresh copies (<state>.fresh); a producer with no fresh report closes its group.
# Plan 55: the script writes head, root, review-ts.sha256, tools.tsv and lines.tsv, and at a done end the manifest, which step-check reads for its gate rows.
# Plan 55: the results of the runs `-base` and of their coverage stay in the part gate/ of the base cache of the work item until step-finish. review.ts keeps its own entries in the part review/, and the script never reads or writes them.
# Plan 55: the script stops at the first run that no rule can pass (stop_at), and prints it.
# Plan 55: bash <script> <file> runs only the runs of one file and judges rule 3 for it (rule3). It writes no manifest and no done line, so it is never a run of the item gate.
# Plan 55: a single crapper file whose command mutator can join is a group of one.
[ $# -le 1 ] || { echo "item gate: give at most one file" >&2; exit 2; }
om=; one=; [ $# -eq 0 ] || { om=1; one=$1; }
case "$(pwd -P)/" in '/Users/mm/src/lagom-mode-skill/.git/lagom/'*) ;; *) echo "item gate: run this script at the root of your worktree below "'/Users/mm/src/lagom-mode-skill/.git/lagom/' >&2; exit 2 ;; esac
[ "$(git rev-parse --show-toplevel)" = "$(pwd -P)" ] || { echo "item gate: run this script at the root of your worktree" >&2; exit 2; }
[ -z "$(git status --porcelain --untracked-files=all)" ] || { echo "item gate: commit each change first" >&2; exit 2; }
COV='mkdir -p coverage && cd tools/mutator && cargo llvm-cov --lcov --output-path ../../coverage/lcov.info'; [ -z "${ITEM_GATE_COVERAGE_COMMAND+set}" ] || COV=$ITEM_GATE_COVERAGE_COMMAND
TST='cd tools/mutator && cargo test'; [ -z "${ITEM_GATE_TEST_COMMAND+set}" ] || TST=$ITEM_GATE_TEST_COMMAND
# Plan 55 §11 item 17: the one-file mode has its own logs folder, whose name item --merged never takes.
if [ -n "$om" ]; then L=$(mktemp -d "${TMPDIR:-/tmp}/item-gate-one-W1-XXXXXX"); who="item gate of W1, one file $one"
else L=$(mktemp -d "${TMPDIR:-/tmp}/item-gate-W1-XXXXXX"); who="item gate of W1"; fi
mkdir -p "$L/share"; gc=0; bj=0
echo $$ > "$L/pid"
# Plan 55 §9 item 1: the head, the root, the review.ts and the tool programs of this run, for the gate rows of step-check.
git rev-parse HEAD > "$L/head"
pwd -P > "$L/root"
printf '%s\n' '1a1f8dfcfc2b7d49b73c25203be640617219192836f76d146048f01dabce0bf7' > "$L/review-ts.sha256"
# file_sha <program>: the sha256 of the file that `command -v` names, else nothing.
file_sha() { local q; q=$(command -v "$1" 2>/dev/null) || return 0; [ -f "$q" ] || return 0; shasum -a 256 < "$q" | cut -d ' ' -f 1; }
printf 'crapper\t%s\t%s\nmutator\t%s\t%s\n' "${REVIEW_CRAPPER:-crapper}" "$(file_sha "${REVIEW_CRAPPER:-crapper}")" \
  "${REVIEW_MUTATOR:-mutator}" "$(file_sha "${REVIEW_MUTATOR:-mutator}")" > "$L/tools.tsv"
for k in '180a31cb26da96da70758422003847e5b8cbe1d8' 'd13ab17b387e5bffa2382b446f8f251d6a9f7f8c' 'd3c37a6914059b36ff215c850affc173e4aee83d' '6c8190ff0b1b5f49c03fe163a4a798063deef871' '1b834cf4f47527b005c5a05cd7950656deca4977' 'b08e6c26cc7649156e96de5c96c2fbd5c249089e'; do printf '%s\n' "$k"; done > "$L/commits"
git rev-list --reverse --topo-order --first-parent --no-merges HEAD --not 'b08e6c26cc7649156e96de5c96c2fbd5c249089e' 'refs/heads/master' >> "$L/commits"
c=
kill_tree() { local k; for k in $(pgrep -P "$1"); do kill_tree "$k"; done; kill -TERM "$1" 2>/dev/null; }
stop() { trap - TERM INT HUP; [ -z "$c" ] || kill_tree "$c"; rm -f "$L/pid"; echo "$who: stopped, logs $L"; exit 143; }
trap stop TERM INT HUP
echo "$who: head $(cat "$L/head"), $(grep -c . "$L/commits") commits, logs $L"
# Plan 55 §11 item 1: excused <tool> <file> returns 0 for a file that rule 8 (a lagom exception) or rule 10 (a waiver) names.
excused() { return 1; }
# Plan 55 §11 item 3: the stop at a run that no rule can pass.
stop_at() { rm -rf .metrics; rm -f "$L/pid"; echo "$who: failed at run $n ($1 $2: exit $3), logs $L"; exit 1; }
# Plan 55 §10 item 2: good <entry> <name> <name> returns 0 when the file files of the entry lists both names and each
# file that it lists has its sha256.
good() { [ -f "$1/files" ] && cut -c 67- "$1/files" | grep -qxF -- "$2" && cut -c 67- "$1/files" | grep -qxF -- "$3" && (cd "$1" && shasum -a 256 -c -s files) 2>/dev/null; }
# Plan 55 §10 item 3: seal <tmp> <entry> writes the file files of the folder tmp last and moves the folder to entry. When
# another writer made entry first, the folder of this writer goes.
seal() {
  (cd "$1" && find . -type f ! -name files -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256) > "$1/files"
  if [ ! -e "$2" ]; then mv -- "$1" "$2"; [ ! -e "$2/${1##*/}" ] || rm -rf "$2/${1##*/}"; else rm -rf "$1"; fi
}
ext() { local n="${1##*/}"; case "$n" in ?*.*) printf '.%s' "${n##*.}" ;; esac; }
is_test() {
  local n="${1##*/}" re='(_test\.(go|clj|cljc|cljs|bb|py)|\.(test|spec)\.(ts|tsx|mts|cts|js|jsx|mjs|cjs)|_tests\.rs)$|^test_[^/]*\.py$|^conftest\.py$'
  [[ $n =~ $re ]] && return 0
  case "/$1" in */__tests__/*|*/spec/*|*/specs/*|*/test/*|*/testdata/*|*/tests/*) return 0 ;; esac
  [ "$n" = tests.rs ] && case "/$1" in */src/*) return 0 ;; esac
  return 1
}
file_base() {
  local k
  while read -r k; do
    [ -n "$(git diff-tree -r --root --no-commit-id --name-only "$k" -- ":(literal)$1")" ] && { git rev-parse -q --verify "$k^1" || true; return 0; }
  done < "$L/commits"
}
lines_of() {
  local b; b=$(file_base "$1")
  : > "$L/plus"
  [ -z "$b" ] || git diff -U0 --no-color --no-ext-diff "$b" HEAD -- "$1" | sed -n 's/^@@ -[^ ]* +\([0-9][0-9]*\)\(,\([0-9][0-9]*\)\)\{0,1\} @@.*/\1 \3/p' |
    while read -r c d; do i=$c; while [ "$i" -lt $((c + ${d:-1})) ]; do echo "$i"; i=$((i + 1)); done; done > "$L/plus"
  git blame --ignore-revs-file '' --porcelain HEAD -- "$1" |
    awk -v f="$L/commits" -v p="$L/plus" -v b="$b" 'BEGIN { while ((getline k < f) > 0) own[k] = 1; while ((getline k < p) > 0) plus[k] = 1 }
      /^[0-9a-f]+ [0-9]+ [0-9]+/ && ($1 in own) && (b == "" || ($3 in plus)) { print $3 }' |
    paste -sd, -
}
# Plan 48 §9 item 1: the old-side lines of the hunks of `git diff -U0 <file base> HEAD` whose new side holds a changed
# line of the file ($2, from lines_of), joined with commas, as baseLines of review.ts does it.
old_lines_of() {
  local b w; b=$(file_base "$1"); w=",$2,"
  [ -n "$b" ] || return 0
  git diff -U0 --no-color --no-ext-diff "$b" HEAD -- "$1" | sed -n 's/^@@ -\([0-9][0-9]*\)\(,\([0-9][0-9]*\)\)\{0,1\} +\([0-9][0-9]*\)\(,\([0-9][0-9]*\)\)\{0,1\} @@.*/\1,\3,\4,\6/p' |
    while IFS=, read -r a o c d; do
      h=; i=$c; while [ "$i" -lt $((c + ${d:-1})) ]; do case "$w" in *",$i,"*) h=1 ;; esac; i=$((i + 1)); done
      [ -n "$h" ] || continue
      if [ "${o:-1}" -gt 0 ]; then i=$a; while [ "$i" -lt $((a + ${o:-1})) ]; do echo "$i"; i=$((i + 1)); done
      else [ "$a" -le 0 ] || echo "$a"; echo $((a + 1)); fi
    done | sort -nu | paste -sd, -
}
# Plan 53 §2 item 1: the key of a coverage command.
skey() { printf '%s' "$1" | shasum -a 256 | cut -d ' ' -f 1; }
# Plan 53 §2 item 3: shares <tool> <program> runs `<program> --help` one time for each tool, and returns 0 when its
# output lists --coverage-only and --coverage-report as whole words (flagListed of review.ts).
shares() {
  local o
  if [ ! -f "$L/share/$1.probe" ]; then
    if o=$("$2" --help 2>&1) && printf '%s\n' "$o" | grep -Eq '(^|[ ,[])--coverage-only([^A-Za-z0-9_-]|$)' \
      && printf '%s\n' "$o" | grep -Eq '(^|[ ,[])--coverage-report([^A-Za-z0-9_-]|$)'; then echo yes; else echo no; fi > "$L/share/$1.probe"
  fi
  [ "$(cat "$L/share/$1.probe")" = yes ]
}
# Plan 53 §2 item 5: take <exit> <log> <list> <start marker> <copy directory> <state prefix> checks the list of a
# producer as plan 51 §3 does, copies each listed report to <copy directory>/dir-<k>/<name>, writes <state>.copies,
# <state>.fresh and <state>.ready, and prints nothing. Else it prints the reason to close. <state>.copies lists every
# copy, as the record of the producer; the consumers read <state>.fresh, the copies of the reports that the coverage
# command wrote (plan 55).
take() {
  local x="$1" log="$2" list="$3" start="$4" dest="$5" sp="$6" p m k cp_to
  if [ "$x" = 4 ]; then
    if m=$(grep -m 1 -o 'Coverage command failed:.*' "$log"); then printf 'producer exit 4: %s\n' "$(printf '%s' "$m" | sed 's/^Coverage command failed:[[:blank:]]*//')"
    else echo "producer exit 4"; fi
    return 0
  fi
  [ "$x" = 0 ] || { echo "producer exit $x"; return 0; }
  [ -s "$list" ] || { echo "producer list: empty list"; return 0; }
  : > "$sp.seen"
  while IFS= read -r p || [ -n "$p" ]; do
    case "$p" in /*) ;; *) echo "producer list: $p"; return 0 ;; esac
    case "${p##*/}" in lcov.info|coverage.out|jacoco.xml) ;; *) echo "producer list: $p"; return 0 ;; esac
    { [ -f "$p" ] && ! grep -qxF -- "$p" "$sp.seen"; } || { echo "producer list: $p"; return 0; }
    printf '%s\n' "$p" >> "$sp.seen"
  done < "$list"
  : > "$sp.dirs"; : > "$sp.copies"; : > "$sp.fresh"
  while IFS= read -r p || [ -n "$p" ]; do
    k=$(grep -nxF -- "${p%/*}" "$sp.dirs" | head -n 1 | cut -d : -f 1)
    [ -n "$k" ] || { printf '%s\n' "${p%/*}" >> "$sp.dirs"; k=$(grep -c '' "$sp.dirs"); }
    cp_to="$dest/dir-$((k - 1))/${p##*/}"
    { mkdir -p "${cp_to%/*}" && cp "$p" "$cp_to"; } || { echo "copy failed: $p"; return 0; }
    printf '%s\n' "$cp_to" >> "$sp.copies"
    # The listed path, not the copy: cp gives the copy a new time.
    [ -z "$(find "$p" -prune -newer "$start")" ] || printf '%s\n' "$cp_to" >> "$sp.fresh"
  done < "$list"
  [ -s "$sp.fresh" ] || { echo "producer list: no fresh report"; return 0; }
  touch "$sp.ready"
}
# Plan 53 §2 item 5: the `SF:` lines of each fresh copy of an lcov.info that the file $1 lists, as <copy>:SF:<path>.
fresh_sf() {
  local p
  while IFS= read -r p; do [ "${p##*/}" != lcov.info ] || grep -H '^SF:' "$p"; done < "$1"
  true
}
# Plan 48 §9 item 2: the run of a failed head run at its file base, in the worktree '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed'/base-<12 hex>-W1
# with the marker <dir>.setup. It is not a run of the gate: only rules 3 and 4 read it. $1 is the tool, $2 the file,
# $3 its changed lines, and the rest the command words of the head run before --lines. Plan 55 §11 item 2: bres is the
# exit code of the base run (none without one), and bdir the real path of its worktree (empty on a hit of the cache).
base_run() {
  local tool="$1" file="$2" hl="$3" hn=$n b ol d s log x bp bc bsf p4 r w p th rk re ck ce t
  local -a words
  shift 3
  bres=none; bdir=
  b=$(file_base "$file"); [ -n "$b" ] || return 0
  git cat-file -e "$b:$file" 2>/dev/null || return 0
  ol=$(old_lines_of "$file" "$hl"); [ -n "$ol" ] || return 0
  s=$(printf '%s' '' | shasum -a 256 | cut -d ' ' -f 1)
  # Plan 55 §10 item 2: the key of the run entry of the base cache. A program with a / that does not start with / has no key.
  rk=; re=; th=
  if [ -n '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/base-cache-8cdd214a38e4-W1/gate' ]; then
    case "$1" in /*) th=$(file_sha "$1") ;; */*) ;; *) th=$(file_sha "$1") ;; esac
  fi
  if [ -n "$th" ]; then
    rk=$({ printf '%s\n' "base-run v1 gate" "$tool" "$b" "$file" "$ol" "$th" "$s"; [ $# -le 1 ] || printf '%s\n' "${@:2}"; } | shasum -a 256 | cut -d ' ' -f 1)
    re='/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/base-cache-8cdd214a38e4-W1/gate'/run-$rk
    if [ -d "$re" ] && ! good "$re" ./exit ./log; then rm -rf "$re"; fi
    if [ -d "$re" ]; then
      cp "$re/log" "$L/$hn-$tool-base.log"
      [ ! -d "$re/metrics" ] || cp -R "$re/metrics" "$L/$hn-$tool-base.metrics"
      [ "$tool" != crapper ] || { grep -H '^SF:' "$re/sf" 2>/dev/null; true; } > "$L/$hn-crapper-base.sf"
      bres=$(cat "$re/exit")
      echo "item gate: base run of $tool $file from the cache"
      printf '%s\t%s\texit %s\t%s\n' "$tool-base" "$file" "$bres" "$L/$hn-$tool-base.log" | tee -a "$L/runs.tsv"
      return 0
    fi
  fi
  # Plan 53 §3: the base key of the tool, the base commit, the extension of the file and the command. A key whose
  # coverage command failed two times in a row runs no more tool.
  bp=
  if [ -n "$rc" ]; then
    bp="$L/share/base-$(printf '%s\n%s\n%s\n%s' "$tool" "$b" "$(ext "$file")" "$rc" | shasum -a 256 | cut -d ' ' -f 1)"
    if [ -f "$bp.failed" ]; then
      printf '%s\t%s\tcannot be measured: the coverage command failed at the base, log %s\n' "$tool-base" "$file" "$(cat "$bp.failed")" | tee -a "$L/runs.tsv"
      return 0
    fi
  fi
  # Plan 55 §10 item 4: the coverage entry of the base key. A key whose coverage is in the base cache runs no producer.
  ck=; ce=
  if [ -n "$bp" ] && [ -n "$th" ]; then
    ck=$(printf '%s\n' "base-coverage v1" "$tool" "$b" "$(ext "$file")" "$rc" "$th" "$s" | shasum -a 256 | cut -d ' ' -f 1)
    ce='/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/base-cache-8cdd214a38e4-W1/gate'/cov-$ck
    if [ -d "$ce" ] && ! good "$ce" ./copies ./fresh; then rm -rf "$ce"; fi
  fi
  if [ -n "$ce" ] && [ ! -f "$bp.start" ] && [ -d "$ce" ]; then
    cp "$ce/copies" "$bp.copies"; cp "$ce/fresh" "$bp.fresh"; touch "$bp.start" "$bp.ready"
    echo "item gate: base coverage of $tool at ${b:0:12} from the cache"
  fi
  d='/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed'/base-${b:0:12}-W1
  if [ "$(git -C "$d" rev-parse HEAD 2>/dev/null)" != "$b" ] || [ "$(cat "$d.setup" 2>/dev/null)" != "$s" ]; then
    git worktree remove --force "$d" > /dev/null 2>&1; rm -rf "$d" "$d.setup"
    mkdir -p '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed'
    git worktree add --detach -q "$d" "$b" > "$L/$hn-base-add.log" 2>&1 || {
      printf '%s\t%s\tcannot be measured: git worktree add exited %s\n' "$tool-base" "$file" "$?" | tee -a "$L/runs.tsv"; return 0; }
    if [ -n '' ]; then
      (cd "$d" && REVIEW_REPO='/Users/mm/src/lagom-mode-skill' exec bash -c '') > "$L/$hn-base-setup.log" 2>&1 & c=$!; wait "$c"; x=$?; c=
      if [ "$x" -ne 0 ]; then
        git worktree remove --force "$d" > /dev/null 2>&1; rm -rf "$d"
        printf '%s\t%s\tcannot be measured: base_setup_command exited %s, log %s\n' "$tool-base" "$file" "$x" "$L/$hn-base-setup.log" | tee -a "$L/runs.tsv"
        return 0
      fi
    fi
    printf '%s\n' "$s" > "$d.setup"
  fi
  bdir=$(cd "$d" && pwd -P)
  # Plan 53 §3: one producer for each base key, with the first file of the key, in the base worktree. A ready key gives
  # the base run --coverage-report <copy> pairs in place of --coverage-command <command>.
  words=("$@"); bc=; bsf=; p4=
  if [ -n "$bp" ]; then
    if [ ! -f "$bp.start" ] && shares "$tool" "$1"; then
      touch "$bp.start"
      (cd "$d" && exec "$1" --coverage-only --coverage-command "$rc" "$file") > "$bp.list" 2> "$L/$hn-$tool-base-coverage.log" & c=$!; wait "$c"; x=$?; c=
      printf '%s\t%s\texit %s\t%s\n' "$tool-base-coverage" "$file" "$x" "$L/$hn-$tool-base-coverage.log" | tee -a "$L/runs.tsv"
      t="$L/coverage-share/base-$tool-${b:0:12}-$bj"
      r=$(take "$x" "$L/$hn-$tool-base-coverage.log" "$bp.list" "$bp.start" "$t" "$bp"); bj=$((bj + 1))
      [ -z "$r" ] || printf '%s\n' "$r" > "$bp.closed"
      [ "$x" != 4 ] || p4=1
      # Plan 55 §10 item 4: the copies of a ready key go to the base cache, with the paths in the entry in copies and fresh.
      if [ -n "$ce" ] && [ -f "$bp.ready" ] && [ ! -e "$ce" ]; then
        mkdir -p '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/base-cache-8cdd214a38e4-W1/gate'
        rm -rf "$ce.tmp-$$"; mkdir -p "$ce.tmp-$$"
        if cp -R "$t"/. "$ce.tmp-$$"/; then
          while IFS= read -r p; do printf '%s\n' "$ce${p#"$t"}"; done < "$bp.copies" > "$ce.tmp-$$/copies"
          while IFS= read -r p; do printf '%s\n' "$ce${p#"$t"}"; done < "$bp.fresh" > "$ce.tmp-$$/fresh"
          seal "$ce.tmp-$$" "$ce"
        else rm -rf "$ce.tmp-$$"; fi
      fi
    fi
    if [ -f "$bp.ready" ]; then
      words=(); r=
      for w in "$@"; do
        if [ "$r" = drop ]; then r=done; continue; fi
        if [ -z "$r" ] && [ "$w" = --coverage-command ]; then
          r=drop; while IFS= read -r p; do words+=(--coverage-report "$p"); done < "$bp.fresh"; continue
        fi
        words+=("$w")
      done
      bc=1; bsf="$bp.fresh"
    fi
  fi
  while :; do
    log="$L/$hn-$tool-base.log"
    touch "$L/$hn-base.start"
    (cd "$d" && rm -rf .metrics && exec "${words[@]}" --lines "$ol" "$file") > "$log" 2>&1 & c=$!; wait "$c"; x=$?; c=
    { [ -n "$bc" ] && [ "$x" = 1 ]; } || break
    # Plan 53 §3 item 5: a consumer that exits 1 closes the key, keeps its own log and snapshot, and the same base run
    # runs again with --coverage-command under the same number. Plan 55: it also removes the coverage entry of the key.
    rm -f "$bp.ready"; printf 'consumer exit 1: %s\n' "$file" > "$bp.closed"
    [ -z "$ce" ] || rm -rf "$ce"
    mv "$log" "$L/$hn-$tool-base-consumer.log"
    [ ! -d "$d/.metrics" ] || cp -R "$d/.metrics" "$L/$hn-$tool-base-consumer.metrics"
    printf '%s\t%s\texit %s\t%s\n' "$tool-base-consumer" "$file" "$x" "$L/$hn-$tool-base-consumer.log" | tee -a "$L/runs.tsv"
    words=("$@"); bc=; bsf=
  done
  bres=$x
  # Plan 53 §3 item 6: after a producer exit 4, a second failed coverage command marks the key failed.
  [ -z "$p4" ] || [ "$x" != 4 ] || ! grep -q 'Coverage command failed:' "$log" || printf '%s\n' "$log" > "$bp.failed"
  [ ! -d "$d/.metrics" ] || cp -R "$d/.metrics" "$L/$hn-$tool-base.metrics"
  if [ -n "$bsf" ]; then
    [ "$tool" != crapper ] || fresh_sf "$bsf" > "$L/$hn-crapper-base.sf"
  else
    [ "$tool" != crapper ] || { (cd "$d" && find coverage target/coverage -type f -name lcov.info -newer "$L/$hn-base.start" -exec grep -H '^SF:' {} + 2>/dev/null); true; } > "$L/$hn-crapper-base.sf"
  fi
  printf '%s\t%s\texit %s\t%s\n' "$tool-base" "$file" "$x" "$log" | tee -a "$L/runs.tsv"
  # Plan 55 §10 items 2 and 3: the run entry of a base run that exits 0 or 2 (crapper) or 0 or 3 (mutator). Its sf holds
  # the SF: lines that the run read, without the path of the worktree.
  if [ -n "$re" ]; then
    case "$tool $x" in "crapper 0"|"crapper 2"|"mutator 0"|"mutator 3")
      mkdir -p '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed/base-cache-8cdd214a38e4-W1/gate'
      t="$re.tmp-$$"; rm -rf "$t"; mkdir -p "$t"
      printf '%s\n' "$x" > "$t/exit"; cp "$log" "$t/log"
      [ ! -d "$d/.metrics" ] || cp -R "$d/.metrics" "$t/metrics"
      [ "$tool" != crapper ] || awk -v a="$d/" -v b="$bdir/" '{ i = index($0, ":SF:"); p = substr($0, i + 4)
        if (index(p, a) == 1) p = substr(p, length(a) + 1); else if (index(p, b) == 1) p = substr(p, length(b) + 1); print "SF:" p }' "$L/$hn-crapper-base.sf" > "$t/sf"
      seal "$t" "$re" ;;
    esac
  fi
}
# Plan 55 §11 item 19: rule 3 of ITEM_GATE for the crapper run $1 of the file $2, in the one-file mode. An entry of a
# crap.edn is a line that starts with `  {:name `, in the form of render_row of crapper.
has_entry() { [ -f "$1" ] && grep -q '^  {:name ' "$1"; }
# has_sf <sf file> <file> [<root>] [<root>] returns 0 when a line has, after its first :SF:, the file or <root>/<file>.
has_sf() {
  [ -f "$1" ] || return 1
  awk -v f="$2" -v p1="$3" -v p2="$4" 'BEGIN { want[f] = 1; if (p1 != "") want[p1 "/" f] = 1; if (p2 != "") want[p2 "/" f] = 1 }
    { i = index($0, ":SF:"); if (i && (substr($0, i + 4) in want)) { found = 1; exit } } END { exit !found }' "$1"
}
rule3() {
  local h="$L/$1-crapper.metrics/crap.edn" bs="$L/$1-crapper-base.metrics/crap.edn" e b
  if excused crapper "$2"; then echo "pass by an exception of the user"; return 0; fi
  e=$(ext "$2")
  case "$e" in .rs|.ts|.tsx|.mts|.cts|.js|.jsx|.mjs|.cjs|.py)
    if has_entry "$h" && ! has_sf "$L/$1-crapper.sf" "$2" "$(cat "$L/root")"; then echo "fail: no_coverage: no SF: record for $2"; return 0; fi ;;
  esac
  [ "$rx" != 0 ] || { echo pass; return 0; }
  b=$(file_base "$2")
  case "$e" in .rs|.ts|.tsx|.mts|.cts|.js|.jsx|.mjs|.cjs|.py)
    if has_entry "$bs" && ! has_sf "$L/$1-crapper-base.sf" "$2" "$bdir" '/var/folders/2m/v4v35cbs2w13w751q8zqnvym0000gn/T/omp-review/handoff-lagom-mutator-speed'/base-${b:0:12}-W1; then echo "fail: the base cannot be measured: no_coverage"; return 0; fi ;;
  esac
  awk -v hf="$h" -v bf="$bs" '
    function val(l, k,   i, s) { i = index(l, ":" k " "); if (!i) return "nil"; s = substr(l, i + length(k) + 2); sub(/[,}].*/, "", s); return s }
    function str(l, k,   i, s) { i = index(l, ":" k " \""); if (!i) return ""; s = substr(l, i + length(k) + 3); sub(/".*/, "", s); return s }
    function key(l) { return substr(l, index(l, ":name "), index(l, ", :complexity") - index(l, ":name ")) }
    function counted(c) { return c == "nil" || c + 0 > 10 }
    BEGIN {
      while ((getline l < bf) > 0) if (l ~ /^  \{:name / && counted(val(l, "crap"))) { k = key(l); nb[k]++; bl[k] = l }
      while ((getline l < hf) > 0) if (l ~ /^  \{:name / && counted(val(l, "crap"))) hl[++nh] = l
      if (!nh) { print "fail: the head reason exit 2 has no function to compare"; exit }
      for (i = 1; i <= nh; i++) {
        l = hl[i]; k = key(l); name = str(l, "name"); ns = str(l, "namespace")
        if (nb[k] != 1) { print "fail: " ns "/" name ": " (nb[k] > 1 ? nb[k] " functions" : "no function") " with this namespace and name at the base"; exit }
        hc = val(l, "crap"); bc = val(bl[k], "crap"); hx = val(l, "complexity"); bx = val(bl[k], "complexity")
        if (hc == "nil" || bc == "nil" || hx == "nil" || bx == "nil") { print "fail: " name ": no :crap or :complexity to compare"; exit }
        if (hc + 0 > bc + 0) { print "fail: " name ": CRAP " hc " at the head is above " bc " at the base"; exit }
        if (hx + 0 > bx + 0) { print "fail: " name ": complexity " hx " at the head is above " bx " at the base"; exit }
      }
      print "pass by the base"
    }'
}
# Plan 44 §4a: the commands of one file, in the order of review.ts: the rule of the file, then the work item.
cmds_of() {
  rule=; mwn=; mmb=; rt=$TST; rc=$COV
  case "$1" in
    *) ;;
  esac
  bw='(^|[^A-Za-z0-9_])(playwright|cypress)([^A-Za-z0-9_]|$)'; [[ $rt =~ $bw ]] && mwn=1
  return 0
}
crapper_files=(); crapper_lines=(); dryer_files=(); mutator_files=(); mutator_lines=()
: > "$L/changed-lines.tsv"
while IFS= read -r -d '' p; do
  e=$(ext "$p")
  l=$(lines_of "$p")
  case "$e" in .clj|.cljc|.cljs|.bb|.java|.go|.ts|.tsx|.mts|.cts|.js|.jsx|.mjs|.cjs|.rs|.py|.cljd) dryer_files+=("$p"); printf '%s\t%s\n' "$p" "$l" >> "$L/changed-lines.tsv" ;; esac
  is_test "$p" && continue
  [ -n "$l" ] || continue
  tk=
  case "$e" in .clj|.cljc|.cljs|.bb|.java|.go|.ts|.tsx|.mts|.cts|.js|.jsx|.mjs|.cjs|.rs|.py) crapper_files+=("$p"); crapper_lines+=("$l"); tk=1 ;; esac
  case "$e" in .clj|.cljc|.cljs|.bb|.java|.go|.ts|.tsx|.mts|.cts|.js|.jsx|.mjs|.cjs|.rs|.py|.cljd) mutator_files+=("$p"); mutator_lines+=("$l"); tk=1 ;; esac
  # Plan 55 §9 item 2: the changed lines of each file of crapper or mutator, for the gate rows of step-check.
  [ -z "$tk" ] || printf '%s\t%s\n' "$p" "$l" >> "$L/lines.tsv"
done < <(while read -r k; do git diff-tree -r -z --root --no-commit-id --name-only --diff-filter=d "$k" -- . ':(exclude)plans/.review'; done < "$L/commits" |
  LC_ALL=C sort -zu | while IFS= read -r -d '' p; do git cat-file -e "HEAD:$p" 2>/dev/null && printf '%s\0' "$p"; done)
touch "$L/lines.tsv"
# Plan 55 §11 item 18: the one-file mode keeps only the file of its argument.
if [ -n "$om" ]; then
  fs=(); ls=(); i=0; while [ $i -lt ${#crapper_files[@]} ]; do [ "${crapper_files[$i]}" != "$one" ] || { fs+=("$one"); ls+=("${crapper_lines[$i]}"); }; i=$((i + 1)); done
  crapper_files=("${fs[@]}"); crapper_lines=("${ls[@]}")
  fs=(); ls=(); i=0; while [ $i -lt ${#mutator_files[@]} ]; do [ "${mutator_files[$i]}" != "$one" ] || { fs+=("$one"); ls+=("${mutator_lines[$i]}"); }; i=$((i + 1)); done
  mutator_files=("${fs[@]}"); mutator_lines=("${ls[@]}")
  fs=(); for p in "${dryer_files[@]}"; do [ "$p" != "$one" ] || fs+=("$p"); done; dryer_files=("${fs[@]}")
  awk -F '\t' -v f="$one" '$1 == f' "$L/changed-lines.tsv" > "$L/changed-lines.tsv.tmp"; mv "$L/changed-lines.tsv.tmp" "$L/changed-lines.tsv"
  if [ ${#crapper_files[@]} -eq 0 ] && [ ${#mutator_files[@]} -eq 0 ] && [ ${#dryer_files[@]} -eq 0 ]; then
    rm -f "$L/pid"; echo "$who: not a changed file of the work item"; exit 2
  fi
fi
# Plan 53 §2 item 2: the files of each tool, each with a NUL byte, by the key of their coverage command. A key file with
# two or more files is a group, and so is a crapper key file with one file when joins_one holds (plan 55 §12).
for f in "${crapper_files[@]}"; do cmds_of "$f"; [ -z "$rc" ] || printf '%s\0' "$f" >> "$L/share/crapper-$(skey "$rc").files"; done
for f in "${mutator_files[@]}"; do cmds_of "$f"; [ -z "$rc" ] || printf '%s\0' "$f" >> "$L/share/mutator-$(skey "$rc").files"; done
: > "$L/coverage-groups.tsv"
# Plan 53 §2 item 4: produce <tool> <program> <key> <command> runs the producer of a group before its first file.
produce() {
  local t="$1" sp="$L/share/$1-$3" g x log r f
  local -a fs
  g=$gc; gc=$((gc + 1)); printf '%s\n' "$g" > "$sp.g"
  if ! shares "$t" "$2"; then r="the --help of $t does not list --coverage-only and --coverage-report"
  else
    fs=(); while IFS= read -r -d '' f; do fs+=("$f"); done < "$sp.files"
    log="$L/$t-coverage-$g.log"
    touch "$L/share/$g.start"
    "$2" --coverage-only --coverage-command "$4" "${fs[@]}" > "$L/share/$g.list" 2> "$log" & c=$!; wait "$c"; x=$?; c=
    printf '%s\t%s\texit %s\t%s\n' "$t-coverage" - "$x" "$log" | tee -a "$L/runs.tsv"
    r=$(take "$x" "$log" "$L/share/$g.list" "$L/share/$g.start" "$L/coverage-share/$t-$g" "$sp")
  fi
  [ -z "$r" ] || { printf '%s\n' "$r" > "$sp.closed"; echo "item gate: coverage group $g of $t: closed, $r"; }
  printf '%s\t%s\t%s\t%s\n' "$t" "$g" "$4" "$r" >> "$L/coverage-groups.tsv"
}
# Plan 54 §3: join_group <program> decides one time for the key of rc whether mutator reads the copies of the crapper
# group, in the order of the conditions, and writes yes or the reason to <dir>/share/mutator-<key>.joined.
join_group() {
  local cp="$L/share/crapper-$(skey "$rc")" jp="$L/share/mutator-$(skey "$rc")" g r= p q f
  g=$(cat "$cp.g")
  if [ ! -f "$cp.ready" ] || [ -f "$cp.closed" ]; then r="the crapper group is closed"
  elif ! shares mutator "$1"; then r="the --help of mutator does not list --coverage-only and --coverage-report"
  else
    # .seen holds the listed path of each copy, in the same order.
    while IFS= read -r p && IFS= read -r q <&3; do case "$p" in */lcov.info) ;; *) r="a listed report is not lcov.info: $q"; break ;; esac; done < "$cp.copies" 3< "$cp.seen"
    [ -n "$r" ] || while IFS= read -r -d '' f; do case "$(ext "$f")" in .rs) ;; *) r="no parity case for the extension of $f"; break ;; esac; done < "$jp.files"
  fi
  if [ -z "$r" ]; then echo yes > "$jp.joined"; echo "item gate: mutator joins coverage group $g"
  else printf '%s\n' "$r" > "$jp.joined"; echo "item gate: mutator does not join coverage group $g: $r"; fi
}
# Plan 55 §12 item 4: joins_one returns 0 when mutator has a key file for the command rc, and each of its files has an
# extension of .rs.
joins_one() {
  local f jf="$L/share/mutator-$(skey "$rc").files"
  [ -f "$jf" ] || return 1
  while IFS= read -r -d '' f; do case "$(ext "$f")" in .rs) ;; *) return 1 ;; esac; done < "$jf"
  return 0
}
# Plan 53 §2 item 6: group_words <tool> <program> sets the head words hc of the file of cmds_of: --coverage-report
# <copy> pairs for a ready group, else the words cov. consumer is the group number, sf_from the list of fresh copies.
# Plan 54 §3: a mutator file whose command has a crapper group first takes the join decision; joined is set for a run
# that reads the copies of crapper. A .joined file with yes or a consumer exit 1 is the state of the mutator group.
# Plan 55: the words hold only the fresh copies (<state>.fresh).
group_words() {
  local p cp
  hc=("${cov[@]}"); consumer=; sf_from=; group_at=; joined=
  [ -n "$rc" ] || return 0
  group_at="$L/share/$1-$(skey "$rc")"
  cp="$L/share/crapper-$(skey "$rc")"
  if [ "$1" = mutator ] && [ -f "$cp.g" ]; then
    [ -f "$group_at.joined" ] || join_group "$2"
    case "$(cat "$group_at.joined")" in
      yes)
        hc=(); while IFS= read -r p; do hc+=(--coverage-report "$p"); done < "$cp.fresh"
        consumer=$(cat "$cp.g"); joined=1; return 0 ;;
      "consumer exit 1: "*) return 0 ;;
    esac
  fi
  [ $(tr -cd '\000' < "$group_at.files" | wc -c) -gt 1 ] || { [ "$1" = crapper ] && joins_one; } || return 0
  [ -f "$group_at.g" ] || produce "$1" "$2" "$(skey "$rc")" "$rc"
  [ -f "$group_at.ready" ] || return 0
  hc=(); while IFS= read -r p; do hc+=(--coverage-report "$p"); done < "$group_at.fresh"
  consumer=$(cat "$group_at.g"); sf_from="$group_at.fresh"
}
# Plan 53 §2 item 8: a consumer that exits 1 closes its group; the file then runs again (again=1) under the same n.
consumer_failed() {
  rm -f "$group_at.ready"; printf 'consumer exit 1: %s\n' "$2" > "$group_at.closed"
  echo "item gate: coverage group $consumer of $1: closed, consumer exit 1: $2"
  printf '%s\t%s\t%s\t%s\n' "$1" "$consumer" "$rc" "consumer exit 1: $2" >> "$L/coverage-groups.tsv"
  consumer=; sf_from=; again=1
}
# Plan 54 §3: a joined consumer that exits 1 stops the join of its key; the crapper group stays as it is.
join_failed() {
  printf 'consumer exit 1: %s\n' "$1" > "$group_at.joined"
  echo "item gate: mutator does not join coverage group $consumer: consumer exit 1: $1"
  consumer=; sf_from=; joined=; again=1
}
n=0; consumer=; sf_from=; again=; joined=
run() {
  local tool="$1" file="$2" log x st; shift 2
  if [ -n "$again" ]; then again=; else n=$((n + 1)); fi
  log="$L/$n-$tool.log"
  touch "$L/$n.start"
  rm -rf .metrics
  "$@" > "$log" 2>&1 & c=$!; wait "$c"; x=$?; c=; rx=$x
  if [ -n "$consumer" ] && [ "$x" = 1 ]; then
    mv "$log" "$L/$n-$tool-consumer.log"
    [ ! -d .metrics ] || cp -R .metrics "$L/$n-$tool-consumer.metrics"
    printf '%s\t%s\texit %s\t%s\n' "$tool-consumer" "$file" "$x" "$L/$n-$tool-consumer.log" | tee -a "$L/runs.tsv"
    return 0
  fi
  # Plan 55 §9 item 2: a run of crapper or mutator with no copies reads each lcov.info below coverage/ and target/coverage/.
  if [ -z "$consumer" ] && { [ "$tool" = crapper ] || [ "$tool" = mutator ]; }; then
    st=$(find coverage target/coverage -type f -name lcov.info ! -newer "$L/$n.start" 2>/dev/null)
    if [ -n "$st" ]; then
      printf '%s\n' "$st" > "$L/$n.stale"
      echo "item gate: run $n also read reports from before the run: $(printf '%s\n' "$st" | paste -sd , - | sed 's/,/, /g')"
    fi
  fi
  [ -d .metrics ] && cp -R .metrics "$L/$n-$tool.metrics"
  if [ -n "$sf_from" ]; then [ "$tool" != crapper ] || fresh_sf "$sf_from" > "$L/$n-crapper.sf"
  else [ "$tool" = crapper ] && { find coverage target/coverage -type f -name lcov.info -newer "$L/$n.start" -exec grep -H '^SF:' {} + 2>/dev/null; true; } > "$L/$n-crapper.sf"
  fi
  printf '%s\t%s\texit %s\t%s\n' "$tool" "$file" "$x" "$log" | tee -a "$L/runs.tsv"
}
: > "$L/commands.tsv"
i=0; while [ $i -lt ${#crapper_files[@]} ]; do
  f=${crapper_files[$i]}; cmds_of "$f"; bres=none; bdir=
  cov=(); [ -z "$rc" ] || cov=(--coverage-command "$rc")
  group_words crapper "${REVIEW_CRAPPER:-crapper}"
  printf '%s\t%s\t%s\t%s\t\t\t\t%s\n' crapper "$f" "$rule" "$rc" "$consumer" >> "$L/commands.tsv"
  run crapper "$f" "${REVIEW_CRAPPER:-crapper}" --threshold 10 "${hc[@]}" --lines "${crapper_lines[$i]}" "$f"
  if [ -n "$consumer" ] && [ "$rx" = 1 ]; then
    consumer_failed crapper "$f"
    printf '%s\t%s\t%s\t%s\t\t\t\t%s\n' crapper "$f" "$rule" "$rc" "$consumer" >> "$L/commands.tsv"
    run crapper "$f" "${REVIEW_CRAPPER:-crapper}" --threshold 10 "${cov[@]}" --lines "${crapper_lines[$i]}" "$f"
  fi
  [ "$rx" != 2 ] || [ ! -f "$L/$n-crapper.metrics/crap.edn" ] || base_run crapper "$f" "${crapper_lines[$i]}" "${REVIEW_CRAPPER:-crapper}" --threshold 10 "${cov[@]}"
  case "$rx" in 0) ;; 2) case "$bres" in 0|2) ;; *) excused crapper "$f" || stop_at crapper "$f" 2 ;; esac ;; *) stop_at crapper "$f" "$rx" ;; esac
  if [ -n "$om" ]; then
    r3=$(rule3 "$n" "$f"); echo "item gate: rule 3 of $f: $r3"
    case "$r3" in "fail: "*) rm -rf .metrics; rm -f "$L/pid"; echo "$who: failed rule 3: ${r3#fail: }, logs $L"; exit 1 ;; esac
  fi
  i=$((i + 1))
done
consumer=; sf_from=
[ ${#dryer_files[@]} -eq 0 ] || run dryer - "${REVIEW_DRYER:-dryer}" --threshold 0.8 --edn "${dryer_files[@]}"
[ ${#dryer_files[@]} -eq 0 ] || [ "$rx" = 0 ] || stop_at dryer - "$rx"
i=0; while [ $i -lt ${#mutator_files[@]} ]; do
  f=${mutator_files[$i]}; cmds_of "$f"; bres=none; bdir=
  cov=(); [ -z "$rc" ] || cov=(--coverage-command "$rc")
  tst=(); [ -z "$rt" ] || tst=(--test-command "$rt")
  mw=(); [ -z "$mwn" ] || mw=(--max-workers "$mwn")
  mm=(); [ -z "$mmb" ] || mm=(--max-memory-mb "$mmb")
  group_words mutator "${REVIEW_MUTATOR:-mutator}"
  printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' mutator "$f" "$rule" "$rc" "$rt" "$mwn" "$mmb" "$consumer" >> "$L/commands.tsv"
  run mutator "$f" "${REVIEW_MUTATOR:-mutator}"  "${hc[@]}" "${tst[@]}" "${mw[@]}" "${mm[@]}" --lines "${mutator_lines[$i]}" "$f"
  if [ -n "$consumer" ] && [ "$rx" = 1 ]; then
    if [ -n "$joined" ]; then join_failed "$f"; else consumer_failed mutator "$f"; fi
    printf '%s\t%s\t%s\t%s\t%s\t%s\t%s\t%s\n' mutator "$f" "$rule" "$rc" "$rt" "$mwn" "$mmb" "$consumer" >> "$L/commands.tsv"
    run mutator "$f" "${REVIEW_MUTATOR:-mutator}"  "${cov[@]}" "${tst[@]}" "${mw[@]}" "${mm[@]}" --lines "${mutator_lines[$i]}" "$f"
  fi
  case "$rx" in 0|3) ! grep -rqE ':uncovered [1-9]' "$L/$n-mutator.metrics" 2>/dev/null || base_run mutator "$f" "${mutator_lines[$i]}" "${REVIEW_MUTATOR:-mutator}"  "${cov[@]}" "${tst[@]}" "${mw[@]}" "${mm[@]}" ;; esac
  case "$rx" in 0) ;; 3) excused mutator "$f" || stop_at mutator "$f" 3 ;; *) stop_at mutator "$f" "$rx" ;; esac
  i=$((i + 1))
done
consumer=; sf_from=
# Plan 55 §11 item 21: the end of the one-file mode: no linter, no end check, no manifest and no done line.
if [ -n "$om" ]; then rm -rf .metrics; rm -f "$L/pid"; echo "$who: no stop, logs $L"; exit 0; fi
echo "item gate: linter gate not configured"
rm -rf .metrics
# Plan 55 §9 item 3: the end check, then the manifest of each file of the logs directory.
mf=1
if [ "$(git rev-parse HEAD)" != "$(cat "$L/head")" ] || [ -n "$(git status --porcelain --untracked-files=no)" ]; then
  echo "item gate of W1: the worktree changed during the run, no manifest"; mf=
fi
rm -f "$L/pid"
[ -z "$mf" ] || { (cd "$L" && find . -type f ! -name manifest ! -name manifest.tmp ! -name pid -print0 | LC_ALL=C sort -z | xargs -0 shasum -a 256) > "$L/manifest.tmp" && mv "$L/manifest.tmp" "$L/manifest"; }
echo "item gate of W1: done, logs $L"

