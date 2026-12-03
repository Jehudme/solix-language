# `solix doc` — API Documentation Generator

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/doc.rs`](../../../../crates/solix-toolchain/src/commands/doc.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix doc` subcommand extracts triple-slash (`///`) and block (`/* ... */`) documentation comments alongside public declarations from a Solix project or source directory, rendering a browsable static API reference in either HTML or Markdown. It operates directly on source syntax without requiring a full bytecode build, allowing incomplete or platform-specific libraries to generate documentation even when downstream compilation targets are not present.

Mechanically, `execute_doc` inspects the target `[PATH]` for a `manifest.yaml` (or `manifest.toml`) to determine project metadata (`name`, `version`, `description`) and profile-configured source directories, falling back to `src/` or the target directory itself when no manifest is present. It then runs the compiler's lexer (`lex_context`) and resilient parser (`parse_context_resilient`) to build ASTs for every discovered `.slx` file, extracts preceding doc comments and structured tags (`@param`, `@return`, `@throws`, `@deprecated`) for classes, interfaces, enums, and top-level functions, and writes the rendered site to `--output`.

> [!NOTE]
> For details on the HTML template layout, Markdown file naming (`<package>_<Type>.md`), and doc-comment tag parsing rules, see [Doc Generator Tool](../tools/doc_generator.md). For how `manifest.yaml` defines source roots per profile, see [Build Profiles](../../compilation/project_config/profiles.md).

## Synopsis & Source Discovery

```bash
solix doc [PATH] [-o, --output <DIR>] [-f, --format <html|markdown>] [--open] [-p, --profile <PROFILE>]
```

The optional `[PATH]` positional argument specifies the workspace root or project directory and defaults to `.` (the current working directory). When a manifest is found via `find_manifest_path`, `execute_doc` resolves the build profile named by `-p` or `--profile <PROFILE>`—defaulting to `"release"`, and falling back to `"default"` if `"release"` is not defined—to obtain the list of `sources` directories to scan. If no manifest exists, `solix doc` scans `<PATH>/src` if that directory exists, or `<PATH>` directly otherwise.

During recursive traversal (`collect_solix_sources`), hidden directories starting with `.` as well as `target` and `build` are skipped. If zero `.slx` files are discovered, the command exits with error `[E0303]` (`No Solix source files (*.slx) found for documentation`). Because `solix doc` uses `parse_context_resilient` rather than full semantic binding, syntax errors in one file do not prevent documentation extraction from valid declarations in the same or sibling files.

## Output Formats & Flags

The `-o <DIR>` or `--output <DIR>` flag sets the destination directory for generated files and defaults to `docs/api`. Missing directories are created automatically; failure to create the directory or write generated pages fails with `[E0302]`.

The `-f <FORMAT>` or `--format <FORMAT>` flag selects the output renderer and defaults to `"html"`. Passing `html` emits a self-contained static HTML site (`index.html`, per-type pages, stylesheets, and client-side search). Passing `markdown` (or `md`, matched case-insensitively) emits a root `README.md` package index alongside one `<package_with_underscores>_<TypeName>.md` reference page per documented type or top-level function, translating `@param`, `@return`, `@throws`, and `@deprecated` tags into structured Markdown sections and `> [!WARNING]` callouts.

The `--open` flag launches the generated `index.html` in the system's default web browser after generation completes. Browser launching is performed only when HTML output is selected; when `--format markdown` is active, `--open` is ignored.

## Usage Examples

Generating the default HTML API reference into `docs/api` and opening it in the default browser:

```bash
solix doc --open
```

```text
Generated API documentation for 14 types into 'docs/api'
```

Generating Markdown API documentation for a specific project profile into a custom directory:

```bash
solix doc ./my-library --profile release --format markdown --output build/docs/md
```

## References

### Uses / Redirects To
- [Commands Index](README.md) — Lists `solix doc` alongside peer CLI subcommands in the toolchain command catalog.
- [CLI Dispatcher](../cli/dispatcher.md) — Defines global CLI routing and clap argument parsing for `DocArgs`.
- [Doc Generator Tool](../tools/doc_generator.md) — Specifies doc-comment parsing (`@param`, `@return`, `@throws`, `@deprecated`) and HTML/Markdown template generation.
- [Build Profiles](../../compilation/project_config/profiles.md) — Explains how `manifest.yaml` profiles configure the `sources` directories scanned by `solix doc`.

### Used By / Referenced From
- [Commands Index](README.md) — Indexes `solix doc` as the static API documentation generator.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introduces `solix doc` in the user-facing CLI walkthrough.
