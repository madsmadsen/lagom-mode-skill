#!/bin/sh
# Test command for the Blood parity fixture. Each grep pins one line of
# src/demo/app.blood. A mutant that changes a pinned line fails the command and
# counts as killed.
set -e
f=src/demo/app.blood
grep -Fq -e 'if x > 0 { 1 } else { 0 }' "$f"
grep -Fq -e 'ready && !ok' "$f"
