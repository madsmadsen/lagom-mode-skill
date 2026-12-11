#!/bin/sh
# Test command for the C# parity fixture. Each grep pins one line of src/Calc.cs.
# A mutant that changes a pinned line fails the command and counts as killed.
set -e
f=src/Calc.cs
grep -Fq -e 'return a + b;' "$f"
grep -Fq -e 'return name ?? "none";' "$f"
