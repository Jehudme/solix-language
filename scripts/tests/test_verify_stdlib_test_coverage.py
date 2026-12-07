#!/usr/bin/env python3
"""Unit tests for scripts/ci/verify_stdlib_test_coverage.py."""

from __future__ import annotations

from pathlib import Path
import sys
import tempfile
import unittest

REPO_ROOT = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(REPO_ROOT / "scripts" / "ci"))

import verify_stdlib_test_coverage as gate  # noqa: E402


class TestVerifyStdlibTestCoverage(unittest.TestCase):
    def test_detects_uncovered_class_ctor_method_overload_and_operator(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_dir:
            root = Path(tmp_dir)
            src_dir = root / "libraries" / "solixlib" / "src" / "demo"
            tests_dir = root / "libraries" / "solixlib" / "tests"
            src_dir.mkdir(parents=True)
            tests_dir.mkdir(parents=True)

            (src_dir / "Box.slx").write_text(
                """package solix.demo;

public enum BoxKind {
    SMALL = 0,
    LARGE = 1,
}

public interface IBox {
    int32 size();
}

public class Box implements IBox {
    private int32 val;
    public Box() { this.val = 0; }
    public Box(int32 v) { this.val = v; }
    public int32 size() { return this.val; }
    public static Box create(string label) { return new Box(); }
    public static Box create(int32 v) { return new Box(v); }
    public Box operator+(Box other) { return new Box(this.val + other.val); }
    private void helper() {}
}
""",
                encoding="utf-8",
            )

            # Test covers Box(), size(), create(string), but misses Box(int32), create(int32), operator+, BoxKind
            (tests_dir / "test_demo.slx").write_text(
                """package solix.tests;
import solix.demo.Box;
import solix.demo.IBox;

public class TestDemo {
    public static bool test_box() {
        Box b = new Box();
        IBox ib = b;
        int32 s = ib.size();
        Box c = Box::create("hi");
        return s == 0 && c.size() == 0;
    }
}
""",
                encoding="utf-8",
            )

            errors, total, covered = gate.verify_stdlib_test_coverage(root)
            joined = "\n".join(errors)
            self.assertEqual(total, 7)
            self.assertEqual(covered, 4)
            self.assertIn("Uncovered public enum BoxKind", joined)
            self.assertIn("Uncovered public constructor Box(int32)", joined)
            self.assertIn("Uncovered public method Box::static create(int32)", joined)
            self.assertIn("Uncovered public operator Box::operator+(Box)", joined)
            self.assertNotIn("Box()", joined)
            self.assertNotIn("Box::size()", joined)
            self.assertNotIn("Box::static create(string)", joined)

    def test_passes_when_all_public_apis_and_overloads_are_covered(self) -> None:
        with tempfile.TemporaryDirectory() as tmp_dir:
            root = Path(tmp_dir)
            src_dir = root / "libraries" / "solixlib" / "src" / "demo"
            tests_dir = root / "libraries" / "solixlib" / "tests"
            src_dir.mkdir(parents=True)
            tests_dir.mkdir(parents=True)

            (src_dir / "Box.slx").write_text(
                """package solix.demo;

public enum BoxKind {
    SMALL = 0,
}

public interface IBox {
    int32 size();
}

public class Box implements IBox {
    private int32 val;
    public Box() { this.val = 0; }
    public Box(int32 v) { this.val = v; }
    public int32 size() { return this.val; }
    public static Box create(string label) { return new Box(); }
    public static Box create(int32 v) { return new Box(v); }
    public Box operator+(Box other) { return new Box(this.val + other.val); }
}
""",
                encoding="utf-8",
            )

            (tests_dir / "test_demo.slx").write_text(
                """package solix.tests;
import solix.demo.Box;
import solix.demo.IBox;
import solix.demo.BoxKind;

public class TestDemo {
    public static bool test_box() {
        BoxKind kind = BoxKind::SMALL;
        Box b1 = new Box();
        Box b2 = new Box(42);
        IBox ib = b2;
        Box c1 = Box::create("ok");
        Box c2 = Box::create(7);
        Box sum = b1 + b2;
        return ib.size() == 42 && c1.size() == 0 && c2.size() == 7 && sum.size() == 42;
    }
}
""",
                encoding="utf-8",
            )

            errors, total, covered = gate.verify_stdlib_test_coverage(root)
            self.assertEqual(errors, [], f"Expected zero errors, got: {errors}")
            self.assertEqual(total, 7)
            self.assertEqual(covered, 7)


if __name__ == "__main__":
    unittest.main()
