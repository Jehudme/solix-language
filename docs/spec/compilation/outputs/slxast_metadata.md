# `.slxast` Embedded Library API Metadata (`SLXAPI01`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/bytecode/light_ast.rs`](../../../../crates/solix-common/src/bytecode/light_ast.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) |
| **Last Verified** | `2026-12-14` |

## Summary

When Solix compiles a library or module, [`crates/solix-compilation/src/phases/export_api.rs`](../../../../crates/solix-compilation/src/phases/export_api.rs) constructs a compact, versioned binary Light-AST (`PublicApiAst`, magic `SLXAPI01`) and embeds it into Section 7 (`exported_ast_bytes`) of the `.slxb` container (with `.zip` remaining the outer `.slxp` package container). This eliminates text header generation and re-lexing/re-parsing, enabling downstream builds, `solix check`, `solix info --api`, and IDE language services to ingest a library's public surface directly.

To prevent namespace collisions and protect internal implementation details, `generate_public_api_ast` qualifies every exported type, alias, method, and field with its effective `pkg::Symbol` path, strips bodies from non-generic, non-inline methods, erases types belonging to private dependencies from private fields, and automatically detects and records transitive `public` dependencies (`public_dependencies`) referenced in exported public signatures.

> [!NOTE]
> Section 6 (`ExportManifest`) and Section 7 (`exported_ast_bytes`) are embedded directly inside `.slxb` containers and can be read without decoding bytecode instructions via `BinaryProgram::from_bytes_manifest_only`, as specified in [`.slxb` Bytecode Container Format](slxb_format.md).

## Binary Light-AST (`PublicApiAst`) Generation

`generate_public_api_ast` iterates over all local compilation sources (`!context.is_external_source(source_id)`) and converts each `ProgramAst` declaration directly into structured `PublicApiItem` nodes (`Class`, `Interface`, `Enum`, `Function`, `Static`, `TypeAlias`) using `SymbolTable` and `resolve_type_annotation` to qualify every `PublicTypeRef` (`pkg::ns::Type`).

Visibility filtering depends on the active build profile (`BuildProfile::Debug` vs release/test). Declarations marked `extern` are always skipped so re-exported external symbols are not duplicated. In non-debug builds, `private` and `internal` classes, non-`public` classes, `private` methods, `private` constructors, destructors, `private` operators, and non-`public` non-`const` top-level fields are omitted.

Method and function bodies are omitted (`body_ast: None`) for concrete non-inline declarations because their compiled bytecode already resides in Section 5 of the `.slxb` binary. However, `export_api.rs` serializes `PublicBodyAst` (`BlockStatement` + `source_slice` + optional constructor `super(...)` expressions) for generic classes, generic methods, variadic methods, and `inline` methods/constructors so downstream callers can monomorphize or inline them with zero re-lexing or re-parsing.

## Private Dependency Type Erasure & Transitive Public Re-Exports

When a public class contains `private` fields (preserved for instance layout awareness), those fields might reference types imported from a `private` dependency (`visible_packages` entry where `is_public_reexport == false`). `ApiExportContext::type_references_private_dep` recursively inspects `Type::Class`, `Type::Interface`, `Type::Enum`, `Type::Alias`, `Type::Array`, `Type::Tuple`, and `Type::FunctionPointer` to detect any reference to a private dependency package.

> [!WARNING]
> If a private field's resolved type references a private dependency, `resolve_public_type` erases it to `"string"` when `resolved_full.is_reference_type()` is `true`, or `"int32"` when it is a value type. This preserves ARC reference-versus-value slot parity without leaking unexported dependency symbols into downstream builds.

Conversely, `collect_transitive_public_dependencies` scans all `PublicTypeRef` entries in the exported `PublicApiAst` for `pkg::...` prefixes belonging to `public` dependencies (`is_public_reexport == true`), automatically recording them in `PublicApiAst::public_dependencies` and `ExportManifest::dependencies` so downstream consumers resolve transitive types seamlessly.

## `SLXAPI01` Binary Payload Format

`PublicApiAst::encode` prefixes `bincode`-serialized `PublicApiAst` (`version = 1`) with the 8-byte magic header `b"SLXAPI01"` (`PUBLIC_API_AST_MAGIC`):

| Offset / Region | Encoding | Description |
| :--- | :--- | :--- |
| `0..8` | `[u8; 8]` | Magic header `b"SLXAPI01"` (`PUBLIC_API_AST_MAGIC`). |
| `8..` | `bincode` | Serialized `PublicApiAst` (`version`, package metadata, `public_dependencies`, `items`). |

When `exported_ast_bytes` is empty (for example in synthetic test manifests), `ExportManifest::resolve_public_api_ast` constructs a `PublicApiAst` directly in memory via `PublicApiAst::from_export_manifest`. Human-readable API previews for `solix info --api` are rendered via `PublicApiAst::render_api_signature_summary`.

When `light_ast_loader.rs::decode_body_ast` encounters a `PublicBodyAst` whose non-self-describing `bincode` `serialized_block` or `serialized_super_args` payload fails to decode (for example older `.slxp` libraries built prior to AST field additions such as `BlockStatement::attributes` or `Parameter::attributes`), it transparently falls back to re-lexing and re-parsing `PublicBodyAst::source_slice` and remapping spans into the backing arena so older packages remain fully executable without silent stubbing.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent category overview indexing all compiler output specifications.
- [`.slxb` Bytecode Container Format (`SLXB` v1.1)](slxb_format.md) — Specifies Section 6 (`ExportManifest`) and Section 7 (`exported_ast_bytes`) framing inside `.slxb` containers.
- [Visibility Rules](../../compilation/project_config/visibility_rules.md) — Defines `public` vs `private` dependency visibility rules that govern `is_public_reexport` and type erasure.

### Used By / Referenced From
- [Outputs Index](README.md) — Indexes this metadata specification alongside `.slxb` and `.slxasm`.
- [API Export Phase](../pipeline/emitter/api_export.md) — Invokes `generate_public_api_ast` during the emitter phase to populate library exports.
- [Toolchain Info Command](../../toolchain/commands/info.md) — Reads `PublicApiAst` (`resolve_public_api_ast().render_api_signature_summary()`) when inspecting library APIs via `solix info --api`.
