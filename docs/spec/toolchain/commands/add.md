# `solix add` — Dependency Manifest Registration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), [`crates/solix-toolchain/src/cli.rs`](../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix add` subcommand resolves a package requirement against the local Solix package store and registers or updates its typed `DependencySpec` entry across all build profiles in a project's `manifest.yaml`. Implemented in `execute_add` inside [`crates/solix-toolchain/src/commands/workflow.rs`](../../../../crates/solix-toolchain/src/commands/workflow.rs), it eliminates manual YAML editing errors by validating version constraints and visibility settings before serializing the updated manifest back to disk.

When invoked, `solix add` locates the project's `manifest.yaml`, bootstraps any bundled first-party packages into the local store if needed, and parses the positional package specifier. If the user omits an explicit version constraint, `solix add` queries `ClientModuleSolver::resolve_latest` in the local package store to pin the newest installed version of that package (falling back to `"*"` if the package is not yet installed locally). It then inserts the resulting `DependencySpec`—recording `version`, `profile`, and `visibility`—into every profile defined in `manifest.yaml`.

> [!NOTE]
> `solix add` modifies `manifest.yaml` metadata only; it does not download packages from a remote registry. Ensure the target package is already installed in your local store via [`solix install`](install.md), or consult [Requirement Syntax](../../compilation/dependency_system/requirement_syntax.md) for supported version constraint formats.

### Synopsis

```bash
solix add <PACKAGE> [--path <DIR>] [--dep-profile <PROFILE>] [--visibility <private|public>] [--pkg-dir <DIR>]
```

## Argument & Flag Mechanics

The required positional `<PACKAGE>` argument accepts a package specifier parsed by `parse_package_spec`, such as `"raylib"`, `"raylib@5.5.0"`, or `"raylib@1.0.0#debug"`. When a version segment is present after `@`, `solix add` validates it immediately via `PackageVersion::parse_constraint`, aborting before touching `manifest.yaml` if the constraint is malformed. When no version segment is provided, `ClientModuleSolver` searches the local package store for the latest installed version of the named package and falls back to `"*"` if no installed copy exists.

Project discovery and store lookup are controlled by `--path <DIR>` and `--pkg-dir <DIR>`. The `--path` flag specifies the project root directory containing `manifest.yaml` and defaults to the current working directory (`"."`); if no manifest exists there, `solix add` fails with an error. The `--pkg-dir` flag overrides the default local package store root (`~/.solix/packages/`) for both bundled-package bootstrapping and `resolve_latest` lookups.

Dependency linking and re-export semantics are controlled by `--dep-profile <PROFILE>` and `--visibility <private|public>`. The `--dep-profile` flag sets which build profile of the dependency package to link against (for example `release`, `debug`, or `test`) and defaults to `"release"`, though an explicit `#<profile>` suffix inside `<PACKAGE>` takes precedence over `--dep-profile`. The `--visibility` flag accepts `"private"` or `"public"` (defaulting to `"private"`), controlling whether types imported from the dependency may be re-exported in the current package's public API; see [Visibility Rules](../../compilation/project_config/visibility_rules.md) for how the compiler enforces this boundary.

> [!IMPORTANT]
> `manifest.yaml` must define at least one profile under `profiles:` for `solix add` to succeed; if `profiles` is empty, the command aborts with an error because dependencies are stored per profile.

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
