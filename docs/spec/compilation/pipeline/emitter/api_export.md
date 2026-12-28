# Library API Metadata Serializer (`export_api.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/export_api.rs`](../../../../../crates/solix-compilation/src/phases/export_api.rs), [`crates/solix-compilation/src/phases/emitter/pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Downstream Solix packages ingest compiled `.slxb` libraries without requiring original `.slx` source trees by reading two complementary export artifacts generated at the end of bytecode emission: the JSON-encoded Section 6 `ExportManifest` (recording package/profile identity and `public` re-exports) and the Section 7 binary `SLXAPI01` Light-AST payload (`exported_ast_bytes: Vec<u8>`). When `CompilationOptions::emit_export_metadata` (`embed_ast`) is enabled, [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs) invokes `generate_public_api_ast` in [`export_api.rs`](../../../../../crates/solix-compilation/src/phases/export_api.rs) to emit `PublicApiAst` (`SLXAPI01`) directly from typed declarations without generating or re-parsing text `api_header` stubs.

For large libraries containing at least `16` top-level declarations (`INDEXED_AST_THRESHOLD = 16`), `encode_indexed_program_ast` wraps the serialized declarations in the `SLXAST01` lazy-indexed binary format. Rather than forcing every downstream consumer to deserialize an entire standard-library AST when importing a single class or function, `SLXAST01` pairs a compact `IndexedAstHeader` with per-declaration byte slices and `referenced_names` dependency lists so `DependencyResolutionPhase` can selectively load only the transitive closure of imported declarations.

> [!NOTE]
> For the binary section offsets of Section 6 (`ExportManifest`) and Section 7 (`exported_ast_bytes`) inside `.slxb` containers, consult [SLXB Format](../../outputs/slxb_format.md) and [SLXAST Metadata](../../outputs/slxast_metadata.md).

## Local-Only `api_header` Generation

`generate_api_header` iterates over `(source_index, ast_option)` in `CompilationContext`, skipping any external dependency source (`context.is_external_source(source_id)` is `true`) so only declarations owned by the compiled package are exported. It begins with a comment banner naming `package_name` and `package_version` (plus `package_description` if non-empty), resolves `file_package` from the source's `package` statement or `options.package_name`, and formats type aliases, classes, interfaces, enums, top-level methods, and top-level fields with fully qualified `effective_package::Name` identifiers. Non-generic classes omit destructors from `PublicApiAst`, while generic classes export their destructor declarations with serialized `body_ast` so downstream monomorphization retains `@dtor` cleanup semantics.

Private dependency boundaries are enforced during type formatting inside `ApiExportContext::format_type_annotation` when `erase_private_refs` is enabled. Using `is_from_private_dependency` and `type_references_private_dep`, the exporter inspects resolved types against `context.visible_packages`; if a type originates from a dependency where `is_public_reexport` is `false`, any reference type is erased to `"string"` and any value type is erased to `"int32"` in non-public signatures, preventing private transitive dependency types from leaking into downstream symbol resolution.

## `ProgramAst` Re-Parsing and `SLXAST01` Indexed Encoding

`generate_api_header_and_ast` first builds `api_header` via `generate_api_header`. If `api_header` is non-empty, it immediately re-tokenizes (`tokenize_source(0, &api_header)`) and re-parses (`parse_source(0, &tokens, &api_header)`) the generated header string into a self-contained `ProgramAst` whose source spans align with `api_header` rather than the original implementation files. If lexing or parsing fails, it returns `(api_header, Vec::new())`.

When `program_ast.declarations.len() < INDEXED_AST_THRESHOLD` (`16`), `generate_api_header_and_ast` serializes the entire `ProgramAst` directly via `bincode::serialize(&program_ast)`. When `program_ast.declarations.len() >= 16`, it invokes `encode_indexed_program_ast` to emit the `SLXAST01` indexed layout:

```text
+------------------+------------------+------------------------+------------------------+
| Magic: "SLXAST01"| header_len (u32) | IndexedAstHeader       | Concatenated bincode   |
| (8 bytes)        | (little-endian)  | (bincode serialized)   | Declaration blobs      |
+------------------+------------------+------------------------+------------------------+
```

Each entry in `IndexedAstHeader::entries` is an `IndexedDeclEntry` recording `simple_name`, `qualified_name`, `namespace`, `byte_offset`, `byte_len` into the trailing declaration blob buffer, `always_keep` (`true` for top-level `Constructor`, `Destructor`, and `Operator` declarations that cannot be pruned by name), and `referenced_names` (deduplicated ASCII identifiers scanned from the declaration's `api_header` slice, excluding its own name). `IndexedAstHeader` also preserves `source_id`, `span`, `package`, `imports`, and `aliases` so downstream selective loaders can reconstruct a valid `ProgramAst` containing only the requested declarations and their transitive `referenced_names` dependencies.

## Section 6 `ExportManifest` and Section 7 Assembly

In [`pipeline.rs`](../../../../../crates/solix-compilation/src/phases/emitter/pipeline.rs), the emitter populates `program.exported_ast_bytes`, sets `program.set_target_kind(context.options.target_kind)`, stamps `program.set_thread_mode(context.options.thread_mode)`, `program.set_recommended_heap_size(context.options.heap_size)`, and `program.set_recommended_rate_limit(context.options.rate_limit)` into the `SLXB` header, sets the `SLXB` header flag bit via `program.set_has_export_ast(context.options.emit_export_metadata)`, and constructs `ExportManifest` with `entry_point`, `package_name`, `package_version`, `package_description`, `build_profile`, `native_library_checksums`, `dependencies` (sorted by name in dynamic mode, or empty in `LinkMode::Static`), `dynamic_libraries`, `exported_classes`, `exported_enums`, `exported_functions`, `exported_statics`, `generic_templates`, `api_header`, `source_files`, `exported_ast_bytes`, and `target_kind`.

> [!WARNING]
> If a `.slxb` container's Section 6 JSON payload cannot be deserialized into `ExportManifest` during loading or linking, [`binary.rs`](../../../../../crates/solix-common/src/bytecode/binary.rs) raises `EmissionError::MalformedExportManifest` (`E0313`).

## References

### Uses / Redirects To
- [SLXB Format](../../outputs/slxb_format.md): Defines the binary layout of Section 6 (`ExportManifest`) and Section 7 (`SLXAST01` / `ProgramAst`) in `.slxb` files.
- [SLXAST Metadata](../../outputs/slxast_metadata.md): Documents the `SLXAST01` indexed AST container format and lazy dependency loading contract.
- [Static Linker](static_linker.md): Explains why `ExportManifest::dependencies` is cleared when `LinkMode::Static` bundles dependencies into a single binary.
- [Emission Errors](../../diagnostics/emission_errors.md): Documents `MalformedExportManifest` (`E0313`) emitted when `ExportManifest` deserialization fails.

### Used By / Referenced From
- [Bytecode Emitter Index](README.md): Indexes library API metadata serialization within the emitter subsystem.
- [Compilation Architecture](../../../../architecture/compilation.md): Integrates `ExportManifest` and `SLXAST01` generation into the library compilation output stage.
