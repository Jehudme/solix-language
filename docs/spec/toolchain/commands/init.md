# `solix init` — Existing Directory Manifest Initialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix init` subcommand initializes a declarative `manifest.yaml` inside an existing directory without creating or overwriting `.slx` sources, tests, or `.gitignore` files, turning an existing source directory into a structured project compatible with `solix check`, `solix build`, `solix test`, and `solix add`.

> [!NOTE]
> To scaffold a brand-new project with starter `src/main.slx`, `tests/test_main.slx`, `.gitignore`, and optional native bridge templates, use [`solix new`](new.md). For the full schema of the generated manifest, see [Manifest Schema](../../compilation/project_config/manifest_schema.md).

## Synopsis

```bash
solix init [PATH] [OPTIONS]
```

## Options & Flags

Positional arguments:
- `[PATH]`: Optional target directory to initialize (default: `.`; created if it does not yet exist).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--name` | `<NAME>` | Directory basename (or `solix_project`) | Package identifier written under `configuration.name`. |
| `--force` | flag | `false` | Overwrite an existing `manifest.yaml` (or legacy manifest) if one is already present. |

## Behavioral Workflow

1. **Directory & Collision Check:** Canonicalizes `[PATH]` if it exists or creates the directory tree via `create_dir_all`. Checks for an existing manifest via `find_manifest_path`; if present and `--force` is not set, aborts with a non-zero exit code instructing the user to pass `--force`.
2. **Manifest Generation:** Derives the package name from `--name` or the directory basename (falling back to `"solix_project"`). Writes `manifest.yaml` with fixed metadata defaults (`version: "0.1.0"`, `description: "A Solix project"`, `license: "Apache-2.0"`, `authors: []`), YAML anchors for `src` and the bundled `solix` standard library dependency, and two profiles (`release` at `optimization_level: 3` targeting `all` platforms, and `debug` at `optimization_level: 0` targeting `host`, both targeting `Main::main`).
3. **Non-Destructive Guarantee & Exit Codes:** Never creates or modifies files in `src/`, `tests/`, or `resources/`. Exits `0` once `manifest.yaml` is written, or non-zero on collision or filesystem I/O failure.

## Usage Examples

Initialize a manifest in the current directory using the folder name as the package identifier:

```bash
solix init
```

```text
Initialized 'manifest.yaml' for project 'my_scripts' in '/path/to/my_scripts'
```

Initialize a directory with an explicit package name, overwriting an existing manifest:

```bash
solix init ./legacy_tool --name legacy_cli --force
```

```text
Initialized 'manifest.yaml' for project 'legacy_cli' in '/path/to/legacy_tool'
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and command routing.
- [Manifest Schema](../../compilation/project_config/manifest_schema.md) — Defines the `manifest.yaml` configuration and profile fields emitted by `solix init`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix init` as the existing-directory manifest initializer.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Demonstrates `solix init` in the introductory CLI walkthrough.
