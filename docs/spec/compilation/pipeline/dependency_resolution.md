# Dependency Resolution Phase (`DependencyResolutionPhase`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/dependency.rs`](../../../../crates/solix-compilation/src/phases/dependency.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs), [`crates/solix-compilation/src/CompilationContext.rs`](../../../../crates/solix-compilation/src/CompilationContext.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`DependencyResolutionPhase` executes at the start of the compilation pipeline, before lexical analysis, to resolve all external packages declared in `CompilationOptions::dependency_specs` and preloaded in `CompilationOptions::dependency_binaries`. By resolving package identities, verifying Semantic Versioning compatibility, checking SHA-256 digests, and mounting external API surfaces into `CompilationContext` up front, the compiler guarantees that downstream lexing, parsing, and semantic binding observe a complete, deterministic view of all visible external types.

During execution, `run_dependency_resolution` constructs a flat, per-compilation-unit `visible_packages` dictionary via breadth-first graph traversal and enforces `private` versus `public` transitive visibility rules. Once a visible package is accepted, `ingest_package_api_source` mounts its binary container and deserializes its exported AST payload—preferring selective lazy deserialization of `SLXAST01` indexed headers so large libraries only materialize the declarations actually referenced by user code.

> [!NOTE]
> The underlying SemVer resolution and package-store lookup mechanics are specified in [Dependency Solver](../dependency_system/solver.md). The binary format of exported API manifests and `SLXAST01` sections emitted by library builds is specified in [SLXAST Metadata](../outputs/slxast_metadata.md).

## Phase Inputs, Seeding, and `extern import` Entrypoints

`DependencyResolutionPhase` implements `CompilationPhase::run` by delegating to `run_dependency_resolution(context)`. Before traversing the dependency graph, the phase collects two sets of direct root seeds into a `Vec<DependencyQueueItem>`. First, it scans `context.options.dependency_binaries` for preloaded `BinaryProgram` artifacts whose package names do not appear in `context.options.dependency_specs`, deriving each seed's name and `PackageVersion` from `BinaryProgram::package_name` and `package_version` (falling back to `export_manifest` fields or `lib_<index>` and `0.1.0`). These implicit preloaded seeds enter the queue with `is_direct = true`, `chain_visible = true`, and `public_reexport = false`. Second, it iterates over every `DependencyRequirement` in `context.options.dependency_specs`, matching any compatible preloaded binary via `find_matching_preloaded_binary` and setting `public_reexport` from `dependency_spec.visibility.is_public()`.

In addition to pre-lexing resolution, [`ParserPhase`](parser.md) invokes `resolve_extern_import` whenever top-level parsing discovers an `extern import` statement whose root package name is not yet present in `context.visible_packages` or `context.loaded_api_packages`. When triggered, `resolve_extern_import` queries `context.solver.resolve_latest(package_name)` and runs `resolve_dependency_seeds` with a single direct seed carrying the import statement's `Span` so any resolution error points directly to the offending [Extern Import Statement](../../language/statements/declarations/extern_import.md).

> [!IMPORTANT]
> Because `ParserPhase` runs `resolve_extern_import` in a `while ast_cursor < context.ast.len()` loop after parsing user files, any external ASTs mounted by `extern import` are appended to `context.ast` and inspected in subsequent loop iterations, ensuring transitive `extern import` declarations are resolved deterministically.

## Breadth-First Graph Traversal and `visible_packages` Construction

`resolve_dependency_seeds` drives a breadth-first `VecDeque<DependencyQueueItem>` loop to expand direct and transitive dependencies while constructing `context.visible_packages`, a map from bare package name to `VisiblePackageEntry`. Each `VisiblePackageEntry` records `package_name`, resolved `PackageVersion`, optional `profile`, the full 64-character hex `sha256` computed from container bytes, the 16-character `hash16` prefix (`solix_common::sha256_prefix_16`), `is_direct`, and `is_public_reexport`.

For each dequeued `DependencyQueueItem`, resolution checks preloaded binaries first and otherwise queries `context.solver.resolve_by_sha256`, appending `-{profile}` to the lookup name when a target profile is specified. If resolution succeeds, the phase verifies `version.is_compatible_with(&item.requirement.version)` and, when `context.options.verify_checksums` is enabled and an expected SHA-256 is present, checks `actual_sha256` against `item.requirement.sha256`. Deduplication tracks `(identity_key, item.chain_visible, item.public_reexport)` in `expanded_states`, where `identity_key` is `actual_sha256` when non-empty or `<name>@<version>` otherwise.

Every resolved binary is mounted into `context.options.dependency_binaries` via `ensure_dependency_binary_mounted` so runtime linking has access to transitive implementations even when their symbols are not directly visible. However, an entry is inserted into `context.visible_packages` and queued for API ingestion only when `item.chain_visible` is `true`. When expanding a package's `export_manifest.dependencies`, `resolve_dependency_seeds` computes:

* `child_chain_visible = item.chain_visible && transitive.visibility.is_public()`
* `child_public_reexport = item.public_reexport && transitive.visibility.is_public()`

A `private` dependency therefore remains invisible to downstream consumers: its types cannot be imported directly, and `is_public_reexport` tracks whether an unbroken `public` chain permits re-exporting its types in a library's own public API. If `context.visible_packages` already contains a package with the same bare name, `resolve_dependency_seeds` compares both `sha256` and `version.major`. Any divergence in content hash or major version triggers `BindingError::VisiblePackageConflict` (`E0327`) rather than silently shadowing one version with another; otherwise, `is_direct` and `is_public_reexport` are merged via logical OR.

For direct dependencies (`item.is_direct`), `resolve_dependency_seeds` also populates `context.dependencies_map`, embedding `actual_sha256` when `verify_checksums` is active and `link_mode != LinkMode::Static`, and upgrading `visibility` to `DependencyVisibility::Public` if any direct requirement marks it public. Before ingesting APIs, `visible_to_ingest` is sorted lexicographically by package name so `source_id` assignment across external packages is invariant to queue discovery order.

## `SLXAST01` External Header Deserialization and Selective Pruning

For each package in `visible_to_ingest` not yet in `context.loaded_api_packages`, `ingest_package_api_source` first checks `program.has_export_ast()`. Libraries compiled without exported AST metadata are rejected with `BindingError::DependencyMissingExportedAst` (`E0325`), because downstream type checking requires full AST signatures and generic definitions.

The phase obtains the human-readable API header string from `program.export_manifest.api_header` when present, or synthesizes one from the JSON-serialized `export_manifest` via `manifest_to_source`. It registers this source in `CompilationContext` via `add_source`, marks the resulting `source_id` as external (`mark_external_source`), and records the normalized `::`-delimited package name in `external_source_packages`.

When `program.export_manifest.exported_ast_bytes` is non-empty, `ingest_package_api_source` attempts three deserialization paths in priority order:

1. **Lazy Indexed Deserialization (`SLXAST01`):** `try_deserialize_indexed_ast` inspects the leading 8 bytes for `INDEXED_AST_MAGIC` (`b"SLXAST01"`), followed by a 4-byte little-endian `u32` `header_len`. It deserializes `IndexedAstHeader` (`source_id`, `span`, `package`, `imports`, `aliases`, and `entries: Vec<IndexedDeclEntry>`) via `bincode` from `[12 .. 12 + header_len]` and treats the remaining slice as concatenated declaration blobs. Using `collect_needed_seed_symbols`—which inspects user `ProgramAst::imports` or falls back to `scan_raw_source_imports` over comment/string-stripped user sources when user ASTs are not yet parsed—it seeds a `HashSet<String>` with imported symbols, wildcard user identifiers, and core types (`String`, `IStringable`, `Object`), plus types referenced by `header.aliases`. A fixed-point loop marks an `IndexedDeclEntry` as selected whenever `entry.always_keep` is true (constructors, destructors, operators), its `simple_name` or `qualified_name` is in `needed_symbols`, or its `namespace` starts with `<package_name>::core`, adding `entry.referenced_names` to `needed_symbols` on each match. Only selected slices `[byte_offset .. byte_offset + byte_len]` are deserialized from `decl_blobs` into `Declaration` nodes, remapped to the new `source_id` via `remap_program_ast_source_id`, and stored in `context.ast[source_id]`.
2. **Monolithic AST Deserialization Fallback:** If the `SLXAST01` magic header is absent, `ingest_package_api_source` attempts `bincode::deserialize::<ProgramAst>` and then `serde_json::from_slice::<ProgramAst>`. On success, it remaps `source_id` and runs `selectively_prune_ast`, which performs an analogous fixed-point reachability pass over the in-memory `ProgramAst` declarations before retaining only needed symbols.
3. **Header Re-Lex and Re-Parse Fallback:** If `exported_ast_bytes` is empty or fails to deserialize, the phase falls back to `tokenize_source` and `parse_source` on the API header text, surfacing any lexing or parsing diagnostics tagged with the external `source_id`.

## Diagnostics and Failure Modes

| Code | `BindingError` Variant | Trigger Condition |
| :--- | :--- | :--- |
| `E0289` | `IncompatibleDependencyVersion` | Resolved `PackageVersion` fails `is_compatible_with`, or `ModuleSolver` returns a non-not-found SemVer error |
| `E0290` | `ExternalPackageNotFound` | Package is missing from the store, no `ModuleSolver` is configured, or manifest serialization/synthesis fails |
| `E0291` | `DependencyChecksumMismatch` | Computed container SHA-256 differs from `requirement.sha256` while `verify_checksums` is enabled |
| `E0325` | `DependencyMissingExportedAst` | Visible dependency `BinaryProgram` returns `false` for `has_export_ast()` |
| `E0327` | `VisiblePackageConflict` | Two visible dependency paths resolve the same bare package name to different SHA-256 hashes or major versions |

> [!WARNING]
> Dependency resolution accumulates errors across the BFS queue and returns `Err(accumulated_diagnostics)` before ingesting API sources if any package fails resolution, SemVer checks, or checksum verification. Detailed descriptions of these diagnostics live in [Binder Errors](../diagnostics/binder_errors.md).

---

## References

### Uses / Redirects To
- [Pipeline Index](README.md) — Documents how `DependencyResolutionPhase` is ordered across compiler profiles.
- [Dependency Solver](../dependency_system/solver.md) — Specifies `ModuleSolver`, SemVer compatibility, and package-store lookup.
- [SLXAST Metadata](../outputs/slxast_metadata.md) — Specifies the `SLXAST01` binary layout emitted by `export_api.rs`.
- [Import Statement](../../language/statements/declarations/import.md) — Defines `import` path syntax used to seed selective AST deserialization.
- [Extern Import Statement](../../language/statements/declarations/extern_import.md) — Defines `extern import` declarations resolved dynamically during parsing.
- [Binder Errors](../diagnostics/binder_errors.md) — Documents `E0289`, `E0290`, `E0291`, `E0325`, and `E0327` diagnostics.

### Used By / Referenced From
- [Pipeline Index](README.md) — Lists `DependencyResolutionPhase` as Phase 0 of standard, profile, and check pipelines.
- [Parser Phase](parser.md) — Invokes `resolve_extern_import` when top-level parsing encounters `extern import` declarations.
- [LSP Workspace](../../toolchain/services/lsp/workspace.md) — Relies on resolved dependency ASTs for cross-package completion and diagnostics.
