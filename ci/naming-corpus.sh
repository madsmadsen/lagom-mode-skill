#!/usr/bin/env bash
# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
#
# The naming corpus (CR-35, MU-33): the sources and the expected rows that crapper and mutator both
# check, so that `crapper --lines` and `mutator --lines` name the same function.
#
# Each crate keeps its own copy of `tests/naming/` (the file `expected.txt` and the directory
# `sources/`). No crate depends on the other. The copy in `tools/crapper/` is the reference. The rows
# of `expected.txt` come from the scanner of crapper (see `tools/crapper/tests/naming_parity.rs`).
#
# Usage:
#   ci/naming-corpus.sh check   Exit 0 when the two copies are byte for byte the same, else exit 1.
#   ci/naming-corpus.sh sync    Replace the copy in mutator with the copy in crapper.
#
# To change the corpus: edit `tools/crapper/tests/naming/`, run
# `NAMING_REGENERATE=1 cargo test --test naming_parity` in `tools/crapper/`, read the diff of
# `expected.txt`, run `ci/naming-corpus.sh sync`, then run the tests of both crates.

set -euo pipefail

root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
reference="$root/tools/crapper/tests/naming"
copy="$root/tools/mutator/tests/naming"

case "${1:-}" in
  check)
    if diff -r "$reference" "$copy"; then
      echo "naming corpus: the two copies are the same"
    else
      echo "naming corpus: tools/mutator/tests/naming differs from tools/crapper/tests/naming. Run ci/naming-corpus.sh sync." >&2
      exit 1
    fi
    ;;
  sync)
    rm -rf "$copy"
    cp -R "$reference" "$copy"
    echo "naming corpus: copied tools/crapper/tests/naming to tools/mutator/tests/naming"
    ;;
  *)
    echo "usage: ci/naming-corpus.sh check|sync" >&2
    exit 2
    ;;
esac
