# Relative Link Integrity Auditor (`verify_doc_links.py`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/ci/verify_doc_links.py`](../../../../scripts/ci/verify_doc_links.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The Relative Link Integrity Auditor ([`scripts/ci/verify_doc_links.py`](../../../../scripts/ci/verify_doc_links.py)) provides a fast, zero-dependency check that every internal Markdown link across `docs/` resolves to an existing file on disk. While the [Comprehensive Documentation Verifier](doc_verification.md) also performs link checking as Stage 3 of its broader parity suite, `verify_doc_links.py` isolates link validation into a lightweight standalone gate that contributors and pre-commit or doc-site build pipelines can invoke independently without scanning Rust or C source trees.

The script discovers all `*.md` files recursively under `docs/`, ignores fenced code blocks and inline backtick spans so generic type syntax or example snippets are never misparsed as links, and resolves every remaining `[text](target)` reference relative to the containing file's parent directory. If `docs/` is missing or any broken link is detected, the auditor prints each offending file, line number, and resolved target path before exiting `1`; otherwise, it reports the total verified file count and exits `0`.

> [!NOTE]
> For full codebase-to-documentation parity checks—including CLI subcommands, `--long` flags, diagnostic codes, and `GL-0010` header markers—run [verify_docs.py](doc_verification.md) alongside this auditor.

## Scanning Scope, Exclusion Rules, and Exit Semantics

`verify_doc_links.py` takes no command-line arguments and anchors its scan to `repo_root / "docs"` computed from its own script location (`Path(__file__).resolve().parent.parent.parent`).

```bash
python3 scripts/ci/verify_doc_links.py
```

```text
Scanning 407 markdown files for link integrity...
[PASS] Verified 407 files: Zero broken links found.
```

For each sorted `*.md` file under `docs/`, the scanner tracks fenced code blocks delimited by lines starting with three backticks and skips all lines inside fenced blocks. On prose and table lines, it strips inline code spans matching `` `[^`]*` `` before applying `LINK_REGEX` (`\[([^\]]+)\]\(([^)]+)\)`).

Each extracted `target_url` is evaluated by `check_link` according to its scheme:

| Link Form | Resolution Behavior | Failure Condition |
| :--- | :--- | :--- |
| `http://`, `https://`, `mailto:` | Skipped without network I/O. | Never fails. |
| `#anchor` (or empty path before `#`) | Treated as intra-page anchor and skipped. | Never fails. |
| `file:///...` | Parsed with `urllib.parse.urlparse`; checks `Path(parsed.path).exists()`. | Fails if the absolute path does not exist on disk. |
| Relative path (with optional `#fragment`) | Strips `#fragment`, resolves `(source_file.parent / clean_target).resolve()`. | Fails if the resolved target path does not exist on disk. |

| Exit Code | Condition |
| :--- | :--- |
| `0` | All relative and `file:///` links across `docs/` resolve to existing files. |
| `1` | `docs/` does not exist or one or more broken links were detected (printed with `file:line: [text](target) -> reason`). |

> [!TIP]
> Because `verify_doc_links.py` runs in milliseconds with only the Python standard library, running `python3 scripts/ci/verify_doc_links.py` locally after renaming or moving any file under `docs/` catches dangling relative paths immediately.

---

## References

### Uses / Redirects To
- [Verification Index](README.md) — Parent verification category overview indexing all CI gates.
- [Comprehensive Documentation Verifier](doc_verification.md) — Runs link validation as Stage 3 alongside CLI, manifest, diagnostic, FFI, and `GL-0010` parity audits.
- [Docs Site Builder](../publishing/docs_site_builder.md) — Offline HTML portal generator that relies on valid relative links across `docs/guide/`, `docs/architecture/`, and `docs/spec/`.

### Used By / Referenced From
- [Verification Index](README.md) — Lists `verify_doc_links.py` as the dedicated Markdown link integrity gate.
- [CI Workflow](../workflows/ci.md) — Executes documentation link checks on pull requests and pushes to `dev`.
