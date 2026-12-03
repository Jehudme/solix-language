# `solix init` — Existing Directory Manifest Initialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix init` subcommand initializes a declarative `manifest.yaml` inside an existing directory without creating or overwriting any `.slx` source files, test files, or `.gitignore` entries. Implemented in `execute_init` inside [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), it provides a lightweight migration path for turning an existing collection of Solix source files into a structured project compatible with `solix check`, `solix compile package`, `solix build`, and `solix add`.

When invoked, `solix init` resolves the target directory (creating it via `create_dir_all` only if it does not yet exist on disk), checks whether a manifest file is already present, and writes a minimal `manifest.yaml` pre-populated with YAML anchors for `src` and the bundled `solix` standard library dependency, alongside `release` and `debug` build profiles targeting `Main::main`. Because it never touches `src/`, `tests/`, or `resources/`, developers can safely run `solix init` in directories that already contain hand-written source trees.

> [!NOTE]
> If you are starting a brand-new project from scratch and want starter `src/main.slx`, `tests/test_main.slx`, `.gitignore`, and optional native bridge templates, use [`solix new`](new.md) rather than `solix init`. For the full field reference of the generated file, see [Manifest Schema](../../compilation/project_config/manifest_schema.md).

### Synopsis

```bash
solix init [PATH] [--name <NAME>] [--force]
```

## Argument & Flag Behavior

The optional positional `PATH` argument specifies the directory in which to create `manifest.yaml` and defaults to the current working directory (`.`). `execute_init` canonicalizes the path when the directory already exists, or creates the directory tree if it does not exist yet. Before writing anything, it calls `find_manifest_path` to check whether a manifest already exists in that directory; if one is found and `--force` is not set, `solix init` bails with an error instructing the user to pass `--force` to overwrite.

The `--name <NAME>` flag overrides the package identifier written under `configuration.name`. When `--name` is omitted, `solix init` derives the project name from the target directory's basename, falling back to `"solix_project"` if a basename cannot be extracted. Unlike `solix new`, `solix init` does not expose flags for custom descriptions, licenses, authors, or native bridges; instead, it emits fixed defaults (`version: "0.1.0"`, `description: "A Solix project"`, `license: "Apache-2.0"`, `authors: []`) together with the embedded standard library version returned by `default_bundled_solix_version()` and two profiles (`release` at `optimization_level: 3` targeting `all` platforms, and `debug` at `optimization_level: 0` targeting `host`).

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and command routing.
- [Manifest Schema](../../compilation/project_config/manifest_schema.md) — Defines the `manifest.yaml` configuration and profile fields emitted by `solix init`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix init` as the existing-directory manifest initializer.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Demonstrates `solix init` in the introductory CLI walkthrough.
