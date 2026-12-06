#!/usr/bin/env python3
"""Unit tests for scripts/ci/verify_error_code_tests.py."""

from __future__ import annotations

from pathlib import Path
import sys
import tempfile
import unittest

REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT / "scripts" / "ci"))

import verify_error_code_tests as gate  # noqa: E402


class TestVerifyErrorCodeTests(unittest.TestCase):
    def test_real_repo_passes_100_percent_gate(self) -> None:
        errors = gate.verify_error_code_tests(REPO_ROOT)
        self.assertEqual(errors, [], f"Expected zero gate errors, got: {errors}")

    def test_detects_dead_variant_and_untested_code(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_dir:
            root = Path(tmp_dir)
            diag_file = root / "crates" / "solix-common" / "src" / "diagnostics" / "demo.rs"
            diag_file.parent.mkdir(parents=True)
            diag_file.write_text(
                'Self::LiveTested { .. } => "E0901",\n'
                'Self::DeadUntested { .. } => "E0902",\n',
                encoding="utf-8",
            )

            prod_file = root / "crates" / "solix-common" / "src" / "emitter.rs"
            prod_file.parent.mkdir(parents=True, exist_ok=True)
            prod_file.write_text(
                "fn emit() { let _ = DemoError::LiveTested; }\n",
                encoding="utf-8",
            )

            test_file = root / "crates" / "solix-common" / "tests" / "demo_tests.rs"
            test_file.parent.mkdir(parents=True, exist_ok=True)
            test_file.write_text(
                '#[test] fn checks_live() { assert_eq!(code, "E0901"); }\n',
                encoding="utf-8",
            )

            errors = gate.verify_error_code_tests(root)
            joined = "\n".join(errors)
            self.assertIn("Dead error variant E0902 (DeadUntested", joined)
            self.assertIn("Untested formal error code E0902 (DeadUntested)", joined)
            self.assertNotIn("E0901", joined)


if __name__ == "__main__":
    unittest.main()
