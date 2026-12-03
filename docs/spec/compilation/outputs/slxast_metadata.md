# `.slxast` Embedded Library API Metadata (`SLXAST01`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

When Solix compiles a library or module, [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) generates a namespace-qualified API header (`api_header`, stored in Section 6 `ExportManifest`) and a pre-parsed binary AST payload (`exported_ast_bytes`, stored in Section 7 of the `.slxb` container). Together, these artifacts enable downstream builds, `solix check`, and IDE language services to ingest a library's public surface in sub-millisecond time without re-lexing or re-parsing original `.slx` source files.

To prevent namespace collisions and protect internal implementation details, `generate_api_header` qualifies every exported type, alias, method, and field with its effective `pkg::Symbol` path, strips bodies from non-generic, non-inline methods, and erases types belonging to private dependencies from private fields. For larger libraries containing `>= 16` top-level declarations (`INDEXED_AST_THRESHOLD = 16`), `encode_indexed_program_ast` upgrades Section 7 to the `SLXAST01` indexed format so consumers can deserialize only the declarations actually referenced by the importing unit.

> [!NOTE]
> Section 6 (`ExportManifest`) and Section 7 (`exported_ast_bytes`) are embedded directly inside `.slxb` containers and can be read without decoding bytecode instructions via `BinaryProgram::from_bytes_manifest_only`, as specified in [`.slxb` Bytecode Container Format](slxb_format.md).

## Namespace-Qualified API Header Generation

`generate_api_header` iterates over all local compilation sources (`!context.is_external_source(source_id)`) and emits a synthetic Solix declaration header beginning with `// Auto-generated Solix API declarations for <package_name> v<package_version>`. For each `ProgramAst`, it determines `file_package` from the `package ...;` statement (or `context.options.package_name` normalized with `::`) and combines it with each declaration's `namespace_path` via `compute_effective_package`.

Visibility filtering depends on the active build profile (`BuildProfile::Debug` vs release/test). Declarations marked `extern` are always skipped so re-exported external headers are not duplicated. In non-debug builds, `private` and `internal` classes, non-`public` classes, `private` methods, `private` constructors, `private` operators, and non-`public` non-`const` top-level fields are omitted. Exported classes, interfaces, top-level methods, and top-level fields are emitted with `extern` prefixes (`extern public class ...`, `extern public interface ...`), while `public enum` declarations are emitted with their variant names and optional explicit values.

Method, constructor, destructor, and operator bodies are omitted (`;`) for concrete non-inline declarations because their compiled bytecode already resides in Section 5 of the `.slxb` binary. However, `export_api.rs` preserves full source `{ ... }` bodies for generic classes, generic methods, variadic methods, and `inline` methods/constructors so downstream callers can monomorphize or inline them during compilation.

## Private Dependency Type Erasure

When a public class contains `private` fields (which are preserved in debug-profile API headers or for instance layout awareness), those fields might reference types imported from a `private` dependency (`visible_packages` entry where `is_public_reexport == false`). `ApiExportContext::type_references_private_dep` recursively inspects `Type::Class`, `Type::Interface`, `Type::Enum`, `Type::Alias`, `Type::Array`, `Type::Tuple`, and `Type::FunctionPointer` to detect any reference to a private dependency package.

> [!WARNING]
> If a private field's resolved type references a private dependency, `format_type_annotation` erases it to `"string"` when `resolved_full.is_reference_type()` is `true`, or `"int32"` when it is a value type. This preserves ARC reference-versus-value slot parity without leaking unexported dependency symbols into downstream builds.

## `SLXAST01` Indexed AST Binary Format

After generating `api_header`, `generate_api_header_and_ast` tokenizes and parses the header into a clean `ProgramAst` (returning empty AST bytes if `api_header` is blank or fails lexing/parsing). When `program_ast.declarations.len() < 16`, the entire `ProgramAst` is serialized directly with `bincode::serialize`.

When `program_ast.declarations.len() >= 16` (`INDEXED_AST_THRESHOLD`), `encode_indexed_program_ast` produces an `SLXAST01` indexed payload structured as four contiguous regions:

| Offset / Region | Encoding | Description |
| :--- | :--- | :--- |
| `0..8` | `[u8; 8]` | Magic header `b"SLXAST01"` (`INDEXED_AST_MAGIC`). |
| `8..12` | `u32` LE | Byte length (`header_len`) of the serialized `IndexedAstHeader`. |
| `12..12 + header_len` | `bincode` | Serialized `IndexedAstHeader` (`source_id`, `span`, `package`, `imports`, `aliases`, `entries`). |
| `12 + header_len..` | `bincode` blobs | Concatenated raw `bincode`-serialized `Declaration` payloads addressed by `(byte_offset, byte_len)`. |

Each `IndexedDeclEntry` in `IndexedAstHeader::entries` records `simple_name`, `qualified_name`, `namespace`, `byte_offset`, `byte_len`, `always_keep`, and `referenced_names`. Top-level `Constructor`, `Destructor`, and `Operator` declarations set `always_keep = true` with empty names so lazy loaders never prune them. For named declarations, `collect_decl_identifiers` scans the declaration's `api_header` span for ASCII identifier tokens (`[A-Za-z_][A-Za-z0-9_]*`), deduplicates them while excluding `simple_name`, and stores them in `referenced_names` so downstream consumers can compute transitive closure dependencies before selectively deserializing only the required declaration blobs.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent category overview indexing all compiler output specifications.
- [`.slxb` Bytecode Container Format (`SLXB` v1.1)](slxb_format.md) — Specifies Section 6 (`ExportManifest`) and Section 7 (`exported_ast_bytes`) framing inside `.slxb` containers.
- [Visibility Rules](../../compilation/project_config/visibility_rules.md) — Defines `public` vs `private` dependency visibility rules that govern `is_public_reexport` and type erasure.

### Used By / Referenced From
- [Outputs Index](README.md) — Indexes this metadata specification alongside `.slxb` and `.slxasm`.
- [API Export Phase](../pipeline/emitter/api_export.md) — Invokes `generate_api_header_and_ast` during the emitter phase to populate library exports.
- [Toolchain Info Command](../../toolchain/commands/info.md) — Reads `ExportManifest` and `api_header` metadata when inspecting library APIs via `solix info --api`.
