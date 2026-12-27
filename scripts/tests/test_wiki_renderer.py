"""Unit tests for offline syntax highlighting, Mermaid SVG, and backlinks in build_docs_site.py."""

import pathlib
import sys
import unittest

SCRIPTS_DOCS = pathlib.Path(__file__).resolve().parents[1] / "docs"
if str(SCRIPTS_DOCS) not in sys.path:
    sys.path.insert(0, str(SCRIPTS_DOCS))

import build_docs_site  # noqa: E402


class WikiRendererTests(unittest.TestCase):
    def test_highlight_solix_code(self) -> None:
        html_out = build_docs_site.highlight_code('public int32 count = 42; // note', "solix")
        self.assertIn('<span class="tok-kw">public</span>', html_out)
        self.assertIn('<span class="tok-ty">int32</span>', html_out)
        self.assertIn('<span class="tok-num">42</span>', html_out)
        self.assertIn('<span class="tok-com">// note</span>', html_out)

    def test_highlight_other_languages(self) -> None:
        self.assertIn('tok-kw', build_docs_site.highlight_code('fn main() { let val = 1; }', "rust"))
        self.assertIn('tok-str', build_docs_site.highlight_code('key: "value"', "yaml"))
        self.assertIn('tok-kw', build_docs_site.highlight_code('solix build --release', "bash"))
        self.assertIn('tok-op', build_docs_site.highlight_code('<expr> ::= "a" | "b"', "ebnf"))

    def test_render_mermaid_flowchart_svg(self) -> None:
        diagram = "flowchart LR\n  A[Start] --> B[Finish]\n"
        html_out = build_docs_site.render_mermaid_block(diagram)
        self.assertIn('<svg class="mermaid-svg"', html_out)
        self.assertIn(">Start<", html_out)
        self.assertIn(">Finish<", html_out)
        self.assertIn("View source", html_out)

    def test_compute_backlinks(self) -> None:
        root = pathlib.Path("/tmp/solix_wiki_test")
        page_a = build_docs_site.DocPage(
            source_path=root / "a.md",
            repo_rel_path="docs/a.md",
            out_rel_path="a.html",
            section="guide",
            title="Page Alpha",
            headings=[],
            plain_excerpt="",
            markdown_text="See [Beta](b.md) for details.",
        )
        page_b = build_docs_site.DocPage(
            source_path=root / "b.md",
            repo_rel_path="docs/b.md",
            out_rel_path="b.html",
            section="guide",
            title="Page Beta",
            headings=[],
            plain_excerpt="",
            markdown_text="Target page.",
        )
        page_map = {
            (root / "a.md").resolve(): "a.html",
            (root / "b.md").resolve(): "b.html",
        }
        backlinks = build_docs_site.compute_backlinks([page_a, page_b], page_map)
        self.assertEqual(backlinks.get("b.html"), [("Page Alpha", "a.html")])


if __name__ == "__main__":
    unittest.main()
