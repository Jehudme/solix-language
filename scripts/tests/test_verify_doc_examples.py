"""Unit tests for scripts/ci/verify_doc_examples.py."""

import pathlib
import sys
import unittest

SCRIPTS_CI = pathlib.Path(__file__).resolve().parents[1] / "ci"
if str(SCRIPTS_CI) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_CI))

import verify_doc_examples  # noqa: E402


SAMPLE_DOC = """# Sample

```solix
package demo;
public class Main {
    public static int32 main() {
        return 0;
    }
}
```

```solix,compile_fail
package bad;
this is invalid;
```

```solix,no_check
int32 value = 42;
```

```bash
solix run
```
"""


class VerifyDocExamplesTests(unittest.TestCase):
    def test_extract_solix_blocks_and_tags(self) -> None:
        blocks = verify_doc_examples.extract_solix_blocks(SAMPLE_DOC, pathlib.Path("sample.md"))
        self.assertEqual(len(blocks), 3)
        self.assertTrue(blocks[0].is_full_program)
        self.assertFalse(blocks[0].is_opt_out)
        self.assertTrue(blocks[1].is_opt_out)
        self.assertIn("compile_fail", blocks[1].tags)
        self.assertTrue(blocks[2].is_opt_out)
        self.assertFalse(blocks[2].is_full_program)
        self.assertEqual(blocks[0].line_number, 3)

    def test_fragment_detection(self) -> None:
        fragment = verify_doc_examples.CodeBlock(
            path=pathlib.Path("frag.md"),
            line_number=1,
            info="solix",
            code="int32 value = 10;\n",
        )
        self.assertTrue(fragment.is_solix)
        self.assertFalse(fragment.is_opt_out)
        self.assertFalse(fragment.is_full_program)


if __name__ == "__main__":
    unittest.main()
