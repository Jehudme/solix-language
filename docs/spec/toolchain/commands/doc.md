# `solix doc` — API Documentation Generator

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/doc.rs`](../../../../crates/solix-toolchain/src/commands/doc.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-06` |

## Summary

The `solix doc` subcommand extracts triple-slash (`///`) and block (`/* ... */`) documentation comments alongside public declarations from a Solix project or source directory, rendering a static API reference in HTML or Markdown directly from resilient AST parsing without requiring full downstream linking.

> [!NOTE]
> For HTML template layout, Markdown file naming (`<package>_<Type>.md`), and `@param`/`@return`/`@throws`/`@deprecated` tag parsing rules, see [Doc Generator Tool](../tools/doc_generator.md).

## Synopsis

```bash
solix doc [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional workspace root or project directory containing `manifest.yaml` (default: `.`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `-o`, `--output` | `<DIR>` | `docs/api` | Output directory for generated HTML or Markdown documentation (created automatically). |
| `-f`, `--format` | `<html\|markdown>` | `html` | Output renderer format (`html` or `markdown`/`md`, matched case-insensitively). |
| `--open` | flag | `false` | Open the generated `index.html` in the system's default web browser (ignored when `--format markdown` is active). |
| `-p`, `--profile` | `<PROFILE>` | `release` (fallback `default`) | Target manifest build profile supplying source roots to scan. |

## Behavioral Workflow

1. **Source Root Resolution:** Inspects `[PATH]` for `manifest.yaml` (or `manifest.toml`, or accepts a direct path to a manifest file). If found, resolves `--profile` (defaulting to `release`, then `default`) to read its `sources` files and directories; otherwise scans `<PATH>/src` if present, or `<PATH>` directly. Recursive collection skips hidden directories (`.git`, etc.), `target`, and `build`, and guards against circular symlinks via canonical directory tracking.
2. **Resilient Extraction:** Runs the lexer and resilient parser (`parse_context_resilient`) over all discovered `.slx` files so syntax errors in one file do not block documentation generation for sibling declarations. Extracts doc comments (preserving multi-line `/** ... */` line order) and `@param`, `@return`, `@throws`, and `@deprecated` tags across classes, interfaces, enums, generic types, operators, destructors, and top-level functions (with collision-free disambiguated filenames for overloaded functions).
3. **Rendering & Exit Codes:** Writes either a self-contained HTML site (`index.html`, per-type pages, stylesheets, client-side search) or Markdown (`README.md` + `<package>_<Type>.md` pages) into `--output`, optionally opening `index.html` when `--open` is passed with HTML output. Exits `0` on success, or non-zero with `[E0353]` (zero `.slx` files found) or `[E0352]` (filesystem write failure).

## Usage Examples

Generate the default HTML API reference into `docs/api` and open it in the browser:

```bash
solix doc --open
```

```text
Generated API documentation for 14 types into 'docs/api'
```

Generate Markdown API documentation for a library's `release` profile into a custom folder:

```bash
solix doc ./my-library --profile release --format markdown --output build/docs/md
```

```text
Generated API documentation for 9 types into 'build/docs/md'
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix doc` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `DocArgs`.
- [Doc Generator Tool](../tools/doc_generator.md) — Specifies doc-comment parsing (`@param`, `@return`, `@throws`, `@deprecated`) and HTML/Markdown template generation.
- [Build Profiles](../../compilation/project_config/profiles.md) — Explains how `manifest.yaml` profiles configure the `sources` directories scanned by `solix doc`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix doc` as the static API documentation generator.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix doc` in the user-facing CLI walkthrough.
