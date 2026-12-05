# `solix add` — Dependency Manifest Registration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-04` |

## Summary

The `solix add` subcommand validates a package specifier against the local Solix package store and registers or updates its typed `DependencySpec` entry (`version`, `profile`, `visibility`) across all build profiles in a project's `manifest.yaml`.

> [!NOTE]
> `solix add` edits `manifest.yaml` only; it does not download remote packages. Install packages into the local store first with [`solix install`](install.md), or consult [Requirement Syntax](../../compilation/dependency_system/requirement_syntax.md) for version constraint formats.

## Synopsis

```bash
solix add <PACKAGE> [OPTIONS]
```

## Options & Flags

Positional arguments:
- `<PACKAGE>`: Required package specifier (e.g., `raylib`, `raylib@5.5.0`, or `raylib@1.0.0#debug`).

| Flag / Alias | Value | Default | Description |
| :--- | :--- | :--- | :--- |
| `--path` | `<DIR>` | `.` | Project root directory containing `manifest.yaml`. |
| `--dep-profile` | `<PROFILE>` | `release` | Dependency build profile to link against (overridden by an explicit `#<profile>` suffix in `<PACKAGE>`). |
| `--visibility` | `<private\|public>` | `private` | Controls whether types imported from this dependency may be re-exported in the package's public API. |
| `--pkg-dir` | `<DIR>` | `~/.solix/packages` | Override the local package store root directory queried for version resolution. |

## Behavioral Workflow

1. **Manifest & Store Setup:** Locates `manifest.yaml` inside `--path` (failing if absent or if `profiles:` is empty) and bootstraps bundled first-party packages into the active package store (`--pkg-dir` or `~/.solix/packages/`).
2. **Specifier Parsing & Version Pinning:** Parses `<PACKAGE>` via `parse_package_spec`. If an explicit `@<version>` constraint is supplied, validates it immediately via `PackageVersion::parse_constraint`. If omitted, queries `ClientModuleSolver::resolve_latest` to pin the newest locally installed version (falling back to `"*"` if not yet installed). An inline `#<profile>` suffix takes precedence over `--dep-profile`.
3. **Manifest Update & Exit Codes:** Writes the resulting `DependencySpec` into every profile in `manifest.yaml` and saves the updated file. Exits `0` on success and non-zero if `manifest.yaml` is missing, has no profiles, or contains an invalid version constraint.

> [!IMPORTANT]
> `manifest.yaml` must define at least one profile under `profiles:` for `solix add` to succeed because dependencies are stored per profile. See [Visibility Rules](../../compilation/project_config/visibility_rules.md) for how `--visibility public` vs `private` is enforced by the binder.

## Usage Examples

Add a locally installed package by name, automatically pinning the latest installed version:

```bash
solix add raylib
```

```text
Added dependency 'raylib@5.5.0' (profile: release, visibility: private) to manifest.yaml
```

Add an explicit version constraint re-exported publicly and linked against its `debug` profile:

```bash
solix add mathkit@^1.2.0 --dep-profile debug --visibility public --path ./my_library
```

```text
Added dependency 'mathkit@^1.2.0' (profile: debug, visibility: public) to ./my_library/manifest.yaml
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI subcommand registry indexing all 19 `solix` commands.
- [CLI Dispatcher](../cli/dispatcher.md) — Documents top-level `clap` parsing and command routing.
- [Requirement Syntax](../../compilation/dependency_system/requirement_syntax.md) — Specifies valid package name, version constraint, and `#profile` syntax.
- [Visibility Rules](../../compilation/project_config/visibility_rules.md) — Details `private` versus `public` dependency re-export enforcement in the binder.
- [Package Store](../store/package_store.md) — Describes the `~/.solix/packages/` directory queried by `ClientModuleSolver`.

### Used By / Referenced From
- [Commands Index](README.md) — Lists `solix add` as the dependency manifest registration command.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Demonstrates adding dependencies in the getting-started CLI workflow.
