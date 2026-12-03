# Local Package Registry Index (`registry.json`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/registry.rs`](../../../../crates/solix-toolchain/src/registry.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The local package registry (`$SOLIX_PKG_DIR/registry.json`, defaulting to `~/.solix/packages/registry.json`) maintains an authoritative JSON inventory of every package and executable installed in the local store. Rather than forcing CLI inspection commands such as `solix list` or `solix uninstall` to scan and decompress every `.slxarc`, `.slxp`, and `.slxb` artifact on disk, `PackageRegistry` caches package names, semantic versions, build profiles, SHA-256 digests, timestamps, native library checksums, and platform metadata in a single indexed manifest.

Because users or external scripts may copy, delete, or manually place package directories into `~/.solix/packages/` outside CLI commands, `PackageRegistry::load_or_sync` implements automatic self-healing on load. Before returning the registry, it ensures [First-Run Bundled Standard Library Bootstrap](bundled_bootstrap.md) has run, backfills platform metadata on legacy records, scans the store directory for any unregistered `<name>-<profile>@<version>` or legacy `<name>/<version>/` folders, and atomically persists the reconciled `registry.json` back to disk.

> [!IMPORTANT]
> All writes to `registry.json` use an atomic write-flush-rename sequence (`registry.json.tmp.<pid>` -> `fs::rename`), guaranteeing that interrupted CLI invocations never leave a truncated or unparseable registry manifest.

## Registry Schema & `PackageRecord` Fields

`PackageRegistry` serializes a `schema_version` integer (defaulting to `1`) and a `packages` array of `PackageRecord` objects, while keeping `registry_file_path` as a `#[serde(skip)]` runtime-only field. Each `PackageRecord` captures the complete metadata required for display, verification, rebuilds, and uninstallation:

| Field | Type | Purpose |
| :--- | :--- | :--- |
| `name` | `String` | Canonical package identifier. |
| `version` | `String` | Semantic version string (e.g., `"2.0.0"`). |
| `kind` | `String` | Container artifact format (`"slxb"`, `"slxp"`, or `"slxarc"`). |
| `target_kind` | `TargetKind` | Compilation target classification (`"executable"` or `"library"`). |
| `build_profile` | `String` | Recorded build profile (`"debug"`, `"release"`, or `"test"`). |
| `sha256` | `String` | Lowercase hexadecimal SHA-256 digest of the installed artifact. |
| `size_bytes` | `u64` | Byte size of the installed artifact on disk. |
| `installed_at_unix_secs` | `u64` | Installation UNIX epoch timestamp in seconds. |
| `installed_at_iso8601` | `String` | UTC timestamp formatted via `format_iso8601_timestamp` (`YYYY-MM-DDTHH:MM:SSZ`). |
| `source` | `Option<PathBuf>` | Optional path to the original source project directory (aliased from `source_project_dir`). |
| `artifact_path` | `PathBuf` | Filesystem path to the installed `.slxarc`, `.slxp`, or `.slxb` file. |
| `native_libraries` | `HashMap<String, String>` | Map of bundled native library entry paths to their SHA-256 digests. |
| `description` | `String` | Package summary string from the manifest or binary metadata. |
| `license` | `String` | SPDX license identifier. |
| `authors` | `Vec<String>` | Package author and maintainer names. |
| `platforms` | `Vec<String>` | Supported target platforms (e.g., `["universal"]` or normalized platform tokens). |

When loading an existing `registry.json` whose entries have an empty `platforms` list, `load_or_sync` infers supported platforms automatically. Records with no `native_libraries` default to `["universal"]`, whereas records containing `bin/<target>/...` or `lib/<target>/...` native library keys extract and normalize each `<target>` token via `solix_common::project::normalize_platform_token` into a sorted platform list.

## Self-Healing Directory Backfill

If `registry.json` does not yet exist or if package folders exist on disk without corresponding `PackageRecord` entries, `PackageRegistry::load_or_sync` scans every non-hidden directory inside the store root (skipping `registry.json` and `cache`). It recognizes both profile-aware `<name>-<profile>@<version>` (or `<name>@<version>`) directories and legacy nested `<name>/<version>/` directories whose version segment parses as a valid `PackageVersion`.

For each unlisted directory, `backfill_package_from_dir` locates `<name>.slxp`, `<name>.slxarc`, or `<name>.slxb` (falling back to the first matching extension in the directory). Archive candidates are inspected with `SlxpPackage::inspect` and hashed with `sha256_file` from [Store & Registry SHA-256 Utilities](sha256_utils.md), while standalone `.slxb` binaries are decoded with `BinaryProgram::from_bytes` and hashed with `sha256_hex`. Whenever any backfilled record is added—or when `registry.json` did not previously exist—`load_or_sync` calls `save()` to write the updated manifest.

## Querying, Registration & Unregistration

`PackageRegistry::get` resolves an installed record from a package specification string and an optional explicit version override. Input strings are parsed by `parse_package_spec`, which strips any trailing `:public` or `:private` dependency visibility token and extracts `(package_name, profile_filter, version_filter)` across `<name>:<profile>@<version>`, `<name>@<version>:<profile>`, `<name>:<profile>`, `<name>@<version>`, `<name>`, and legacy `<name>-<profile>@<version>` forms. When no profile is specified, `get` applies deterministic `release` -> `debug` -> `test` fallback; when no version is specified, it selects the highest `PackageVersion` by SemVer ordering.

Mutations preserve uniqueness per `(name, build_profile, version)` triple. `PackageRegistry::register` updates an existing matching record in place or appends a new one before saving. `PackageRegistry::unregister` and `unregister_matching` remove records filtered by name, optional version, optional profile, and optional kind (`"package"` matching `"package"`, `"slxp"`, or `"slxarc"`, and `"binaries"` matching `"binaries"` or `"slxb"`), persisting `registry.json` only when at least one record was removed.

---

## References

### Uses / Redirects To
- [Package Store Index](README.md) — Parent category overview for the local storage subsystem.
- [Local Package & Binary Store Layout](package_store.md) — Defines the `~/.solix/packages/` directory structure scanned by `load_or_sync`.
- [First-Run Bundled Standard Library Bootstrap](bundled_bootstrap.md) — Invoked automatically at the start of `PackageRegistry::load_or_sync`.
- [Store & Registry SHA-256 Utilities](sha256_utils.md) — Supplies `sha256_file` and `sha256_hex` for backfill digest calculation.
- [Checksum Verification](../../compilation/dependency_system/checksum_verification.md) — Specifies how recorded artifact and native library digests are enforced.

### Used By / Referenced From
- [Package Store Index](README.md) — Lists this specification as the normative contract for `registry.json`.
- [Commands Index](../commands/README.md) — `solix install`, `solix uninstall`, `solix list`, and `solix export` read and mutate `PackageRegistry`.
