# Source File Mapping & Diagnostics Origin

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/CompilationContext.rs`](../../../../crates/solix-compilation/src/CompilationContext.rs), [`crates/solix-compilation/src/phases/parser/statements/span_remap.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/span_remap.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`CompilationContext` maintains the authoritative mapping between numeric `u16` `source_id` indices, source file names or paths, raw UTF-8 source text, and per-file compilation artifacts. Because Rust's `HashMap` uses randomized hashing, iterating `CompilationOptions::codes` directly would assign unstable file indices across runs; `CompilationContext` therefore normalizes key order at construction time so every build assigns identical `source_id` values.

Mechanically, `CompilationContext::new` collects all keys from `options.codes`, sorts them lexicographically, and pushes each file into six parallel vectors indexed by `source_id`: `source_names`, `sources`, `tokens`, `ast`, `dependencies`, and `dependents`. Additional sources—such as synthesized external dependency API stubs—can be registered dynamically via `CompilationContext::add_source`, which enforces the `u16` capacity ceiling and emits `E0018` (`SourceLimitExceeded`) if more than 65,536 sources would be registered.

> [!IMPORTANT]
> Every [Source Span](spans_and_tokens.md) stores `id: u16`, limiting a single compilation unit to at most 65,536 registered sources (`0..=65535`). Exceeding this ceiling triggers `LexingError::source_limit_exceeded()` (`E0018`) inside `CompilationContext::add_source`.

When external dependency packages are loaded from precompiled `.slxb` or `.slxp` containers, their deserialized `ProgramAst` nodes originally carry `source_id = 0` from the upstream build. `CompilationContext` tracks these external entries separately in `external_source_ids` and `external_source_packages`, and `remap_program_ast_source_id` recursively rewrites every embedded `Span.id` in the deserialized AST to the newly allocated `source_id` so diagnostics and generic monomorphization slice the correct external source buffer.

## Deterministic `source_id` Allocation and Lookup

During `CompilationContext::new`, the `codes` map is converted into a sorted key vector (`sorted_keys.sort()`). For each key in sorted order, `CompilationContext::new` appends the name to `source_names`, clones the source text into `sources`, and initializes empty slots in `tokens`, `ast`, `dependencies`, and `dependents`. Because `source_id` equals the vector index, `get_source_name(source_id)` and `get_source_code(source_id)` perform direct `O(1)` slice indexing, while `get_source_id(name)` scans `source_names` and converts the matching position to `u16`.

`get_lexeme(span)` resolves any [Span](spans_and_tokens.md) directly against `&self.sources[span.id as usize][span.start as usize..span.end as usize]`. Dynamic registration through `add_source(name, code)` computes `u16::try_from(self.sources.len())`, returning `Err(CompilationDiagnostic::from(LexingError::source_limit_exceeded()))` (`E0018`) on overflow before pushing new entries to all six parallel vectors and returning the assigned `u16` `source_id`.

## Incremental Invalidation and Dependency Graphs

Interactive callers such as the language server update individual buffers without rebuilding the entire context by calling `update_source(source_id, new_code)`. When `source_id` is within bounds, `update_source` replaces `sources[index]`, clears `tokens[index]`, resets `ast[index]` to `None`, and invalidates both `binding_artifacts` and `emission_artifacts` so downstream semantic and code-generation stages recompute against the edited file.

Module import relationships are stored symmetrically in `dependencies` (forward edges: `dependencies[from_source]` lists `to_source` IDs imported by `from_source`) and `dependents` (reverse edges: `dependents[to_source]` lists `from_source` IDs that import `to_source`). `register_dependency(from_source, to_source)` inserts both edges without duplicates, while `clear_dependencies_for(from_source)` removes all outbound edges from `from_source` and prunes the matching back-references in `dependents`.

To determine which files must be rebound after a file edit, `get_transitive_dependents(source_id)` performs a graph traversal over `get_dependents`, collecting every reachable dependent `source_id` into a `HashSet` and sorting the final `Vec<u16>` with `sort_unstable()` for deterministic incremental invalidation order.

## External Source Tracking and AST Span Remapping

When dependency resolution loads external packages, `CompilationContext` records package-level visibility in `visible_packages: HashMap<String, VisiblePackageEntry>` (storing `package_name`, `version`, `profile`, `sha256`, `hash16`, `is_direct`, and `is_public_reexport`), tracks already-loaded API packages in `loaded_api_packages`, and records CLI-linked packages in `cli_linked_packages` when `options.implicit_link_dependency_binaries` is `true`. Source IDs synthesized for external packages are flagged via `mark_external_source(source_id)`, queried via `is_external_source(source_id)`, and mapped back to their normalized package name in `external_source_packages`.

Because deserialized external `ProgramAst` payloads retain `source_id = 0` from their original compilation, `crates/solix-compilation/src/phases/parser/statements/span_remap.rs` provides `remap_program_ast_source_id(program, target_source_id)`. This function updates `program.source_id` and `program.span.id`, then recursively traverses every `PackageStatement`, `ImportStatement`, `AliasStatement`, `Declaration` (classes, interfaces, enums, fields, methods, constructors, destructors, operators), `Statement`, `Expression`, and `TypeAnnotation` to rewrite every `Span.id` to `target_source_id`.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent category overview indexing all compiler input and context contracts.
- [Compilation Options (`CompilationOptions`)](compilation_options.md) — Supplies the initial `codes` map and `implicit_link_dependency_binaries` flag consumed by `CompilationContext::new`.
- [Source Spans & Lexical Token Streams](spans_and_tokens.md) — Defines `Span { id, start, end }` whose `id` field indexes into `CompilationContext::source_names` and `sources`.
- [Pipeline Index](../pipeline/README.md) — Documents the lexing, parsing, and dependency phases that populate `tokens`, `ast`, and `dependencies`.
- [Language Architecture](../../../architecture/language.md) — Defines surface language `package` and `import` semantics that establish dependency edges.

### Used By / Referenced From
- [Inputs Index](README.md) — Indexes this specification as the normative reference for `source_id` allocation and span remapping.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Populates `CompilationContext` from project source files for semantic diagnostics.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Populates `CompilationContext` and external dependency sources for bytecode emission.
