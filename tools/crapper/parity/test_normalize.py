# Copyright (C) 2026 Mads Madsen <mads@onmadsen.com>
# SPDX-License-Identifier: MIT
"""Tests for parity/run.py normalize() (CR-PB-3: output differences from the original).

Stdlib only. Run from tools/crapper/: python3.12 -m unittest parity/test_normalize.py
"""

from __future__ import annotations

import importlib.util
import os
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

RUN_PATH = Path(__file__).with_name("run.py")


def load_run():
    spec = importlib.util.spec_from_file_location("parity_run", RUN_PATH)
    module = importlib.util.module_from_spec(spec)
    sys.modules[spec.name] = module
    spec.loader.exec_module(module)
    return module


run = load_run()
MISSING = Path("/nonexistent")


class NormalizeGoTestTime(unittest.TestCase):
    def test_go_test_elapsed_time_becomes_placeholder(self):
        # CR-PB-3: go test prints wall-clock time, which is runner noise, not tool behaviour.
        stdout = b"ok  \texample.com/x/calc\t0.261s\tcoverage: 22.2% of statements\n"
        expected = b"ok  \texample.com/x/calc\t<TIME>s\tcoverage: 22.2% of statements\n"
        self.assertEqual(run.normalize(stdout, MISSING), expected)

    def test_time_without_surrounding_tabs_is_unchanged(self):
        # CR-PB-3: only the tab-delimited go test elapsed field is replaced.
        stdout = b"Sum  2  0.0%  6.0\nThreshold 0.5s\n"
        self.assertEqual(run.normalize(stdout, MISSING), stdout)

    def test_project_path_is_still_replaced_with_root(self):
        # CR-PB-3: the project-path replacement keeps working alongside the time placeholder.
        stdout = b"/nonexistent/calc.go\t0.264s\tok\n"
        expected = b"<ROOT>/calc.go\t<TIME>s\tok\n"
        self.assertEqual(run.normalize(stdout, MISSING), expected)


class NormalizePortOnlyHelp(unittest.TestCase):
    def test_lines_help_block_is_left_out(self):
        # CR-26: the port lists --lines in its help text. The original has no such option.
        before = b"  --threshold <number>          Exit 2.\n"
        after = b"\nArguments:\n"
        block = run.PORT_ONLY_HELP[0]
        self.assertEqual(run.normalize(before + block + after, MISSING), before + after)

    def test_coverage_only_help_block_is_left_out(self):
        # CR-37: the port lists --coverage-only in its help text. The original has no such option.
        before = b"  --coverage-command <cmd>      Run this command.\n"
        after = b"  --threshold <number>          Exit 2.\n"
        block = run.PORT_ONLY_HELP[1]
        self.assertEqual(run.normalize(before + block + after, MISSING), before + after)

    def test_coverage_report_help_block_is_left_out(self):
        # CR-38: the port lists --coverage-report in its help text. The original has no such option.
        before = b"  --coverage-only               Run --coverage-command.\n"
        after = b"  --threshold <number>          Exit 2.\n"
        block = run.PORT_ONLY_HELP[2]
        self.assertEqual(run.normalize(before + block + after, MISSING), before + after)

    def test_exit_codes_block_is_left_out(self):
        # CR-3, CR-13: the port documents its exit codes. The original has no such block.
        before = b"  --threshold <number>          Exit 2.\n\n"
        after = b"Arguments:\n"
        block = run.PORT_ONLY_HELP[3]
        self.assertEqual(run.normalize(before + block + after, MISSING), before + after)

    def test_csharp_languages_help_block_is_left_out(self):
        # CR-40: the port reads C#. The original reads no C#.
        text = b"Rust (.rs), Python (.py).\n" + run.PORT_ONLY_HELP[4] + b"\nOptions:\n"
        self.assertEqual(
            run.normalize(text, MISSING), b"Rust (.rs), Python (.py).\n\nOptions:\n"
        )

    def test_csharp_uml_viewer_help_row_is_left_out(self):
        # CR-40: the port names C# in the uml-viewer table. The original does not.
        before = b"  Python       dotted module path, or module.Class for methods\n"
        block = run.PORT_ONLY_HELP[5]
        self.assertEqual(run.normalize(before + block, MISSING), before)

    def test_csharp_coverage_help_row_is_left_out(self):
        # CR-42: the port names C# in the coverage table. The original runs no C# coverage.
        table = b"  Python       coverage.py LCOV, via pytest or unittest, per project\n"
        normalized = run.normalize(table + run.PORT_ONLY_HELP[6], MISSING)
        self.assertEqual(normalized, table)

    def test_coverage_basis_help_block_is_left_out(self):
        # CR-48: the port lists --coverage-basis in its help text. The original has no such option.
        before = b"  --coverage-report <path>      Read this coverage report.\n"
        after = b"  --threshold <number>          Exit 2.\n"
        block = run.PORT_ONLY_HELP[7]
        self.assertEqual(run.normalize(before + block + after, MISSING), before + after)

    def test_port_help_without_port_only_blocks_is_the_recorded_help(self):
        # CR-40, CR-26, CR-37, CR-38, CR-3, CR-13: every port-only block is removed from the help
        # of the port, and what remains is the help that the original recorded.
        binary = os.environ.get("CRAPPER_BIN")
        if not binary:
            self.skipTest("CRAPPER_BIN is not set")
        done = subprocess.run([binary, "--help"], capture_output=True, check=False)
        self.assertEqual(done.returncode, 0)
        recorded = (RUN_PATH.with_name("recorded") / "help-long" / "stdout.txt").read_bytes()
        self.assertEqual(run.normalize(done.stdout, MISSING), recorded)


class NormalizeBasisColumn(unittest.TestCase):
    HEADER = b"Function                       Namespace                             CC    Cov%     CRAP Basis      "
    SEPARATOR = b"-" * 100
    ROW = b"choose                         app                                    3 100.0%      3.0 line       "

    def test_basis_column_is_dropped_from_a_port_table(self):
        # CR-50: the port adds the Basis column; the normalizer drops its 12 trailing characters.
        port = b"\n".join([self.HEADER, self.SEPARATOR, self.ROW, b""])
        expected = b"\n".join(
            [self.HEADER[:-12], self.SEPARATOR[:-12], self.ROW[:-12], b""]
        )
        self.assertEqual(run.normalize(port, MISSING), expected)

    def test_table_of_the_original_stays_byte_identical(self):
        # CR-50: a table of the original has no Basis header, so it stays byte-identical.
        original = b"\n".join(
            [
                b"Function                       Namespace                             CC    Cov%     CRAP",
                b"-" * 88,
                b"choose                         app                                    3 100.0%      3.0",
                b"",
            ]
        )
        self.assertEqual(run.normalize(original, MISSING), original)

    def test_five_spaces_after_basis_is_not_a_basis_header(self):
        # CR-50: only the header that ends with Basis and its 6 padding spaces starts the column.
        text = b"note Basis     \n"
        self.assertEqual(run.normalize(text, MISSING), text)

    def test_text_after_an_empty_line_is_not_trimmed(self):
        # CR-50: the table ends at the next empty line.
        port = b"\n".join(
            [self.HEADER, self.SEPARATOR, self.ROW, b"", b"after the table line", b""]
        )
        expected = b"\n".join(
            [
                self.HEADER[:-12],
                self.SEPARATOR[:-12],
                self.ROW[:-12],
                b"",
                b"after the table line",
                b"",
            ]
        )
        self.assertEqual(run.normalize(port, MISSING), expected)


class RecordRunWritesStderr(unittest.TestCase):
    # CR-46: a recorded run keeps the stderr of the original next to its stdout.
    def test_stderr_is_written_next_to_stdout_and_exit(self):
        outcome = run.Outcome(6, b"out\n", b"CRAP threshold cannot be checked\n", None, None)
        with tempfile.TemporaryDirectory() as tmp:
            run.record_run("fix-x", outcome, Path(tmp))
            target = Path(tmp) / "recorded" / "fix-x"
            self.assertEqual((target / "exit.txt").read_text(encoding="utf-8"), "6\n")
            self.assertEqual((target / "stdout.txt").read_bytes(), b"out\n")
            self.assertEqual((target / "stderr.txt").read_bytes(), b"CRAP threshold cannot be checked\n")
            self.assertFalse((target / "crap.edn").exists())

    def test_a_new_recording_replaces_the_old_folder(self):
        # CR-46: a second recording of the same run leaves no file of the first one.
        first = run.Outcome(0, b"a\n", b"", b"edn\n", None)
        second = run.Outcome(1, b"b\n", b"err\n", None, None)
        with tempfile.TemporaryDirectory() as tmp:
            run.record_run("fix-x", first, Path(tmp))
            run.record_run("fix-x", second, Path(tmp))
            target = Path(tmp) / "recorded" / "fix-x"
            self.assertEqual((target / "stderr.txt").read_bytes(), b"err\n")
            self.assertFalse((target / "crap.edn").exists())


if __name__ == "__main__":
    unittest.main()
