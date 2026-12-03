# Pass 1: Symbol Discovery

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Pass 1 (`execute_pass1_symbol_discovery`) constructs the global semantic outline across all `ProgramAst` units in the compilation context before any inheritance edges or method bodies are inspected. By populating `SymbolTable` and `GenericBlueprintRegistry` up front, Solix guarantees order-independent name resolution across files, allowing classes, interfaces, enums, functions, and type aliases to reference one another regardless of file ordering.

Before registering individual declarations, Pass 1 pre-scans every file's `package` header to populate `known_packages` and `package_namespace_segments`, while enforcing root-package ownership (`E0326`) on all local (non-external) source files. When a project declares a `root_package` in its manifest, every local source file's declared `package` path must match `root_package` or reside within a sub-namespace (`<root_package>::...`), preventing accidental namespace hijacking across packages.

> [!NOTE]
> Whenever Pass 1 needs to interpret a syntactic `TypeAnnotation` (for example, resolving alias targets or top-level function signatures), it delegates to [Type Resolver](type_resolver.md). Downstream inheritance and class member layout are deferred to [Type Hierarchy](type_hierarchy.md).

After pre-registering packages, Pass 1 walks each file's `import` statements, `alias` declarations, and top-level `Declaration` items (`Class`, `Interface`, `Enum`, `Method`, and `Field`), inserting `SymbolEntry` records into `SymbolTable` and registering generic class and generic alias blueprints into `GenericBlueprintRegistry`. Pass 1 concludes with two post-pass validation loops: one that re-resolves alias targets, detects unresolved alias targets (`E0231`) and circular alias chains (`E0230`), and another that verifies every wildcard and named import against known packages and global symbols (`E0232`, `E0201`).

## Pass Ordering and Root Ownership (`E0326`)

When `bind_context` initializes `SymbolTable`, it normalizes `CompilationOptions::package_name` by trimming whitespace and replacing `.` with `::`, storing the result in `SymbolTable::root_package`, and pre-registers `root_package` and all dependency packages from `visible_packages` (or `dependencies_map` when `visible_packages` is empty) via `register_known_package`. Pass 1 then executes a dedicated pre-registration loop over `source_asts` before processing any declarations.

For every local source file (`!symbol_table.external_source_ids.contains(&source_id)`), if the file declares a `package` statement and `root_package` is non-empty, Pass 1 checks whether the normalized `full_prefix` equals `root_package` or starts with `format!("{root_package}::")`. Any mismatch emits `BindingError::PackageOwnershipMismatch` (`E0326`), recording both `declared_package` and `root_package`. If a local source file omits a `package` statement while `root_package` is non-empty, Pass 1 automatically assigns `root_package` as the file's default `package_prefix` and records its segments in `package_namespace_segments` and `file_packages`. External dependency files (`external_source_ids`) are exempt from `E0326` ownership checks because they belong to their own upstream package namespaces.

> [!IMPORTANT]
> Package ownership enforcement (`E0326`) runs before declaration registration so that `file_packages`, `known_packages`, and `package_namespace_segments` are complete across all local and external ASTs before any symbol lookup or collision check executes.

## Declaration Registration and Namespace Collisions

During the main per-file pass, Pass 1 computes each declaration's effective package via `compute_effective_package(file_package, declaration_namespace)`, which combines the file-level `package` prefix with any declaration-level `namespace_path` without duplicating shared prefixes. If a top-level `Class`, `Interface`, or `Enum` has an empty `effective_package` and its unqualified name matches an entry in `known_packages` or `package_namespace_segments`, Pass 1 emits `BindingError::SymbolCollidesWithPackageName` (`E0321`).

For every top-level `Class`, `Interface`, `Enum`, and `Alias`, Pass 1 checks `symbol_table.global_names` for an existing entry under `fully_qualified_name` and emits `BindingError::DuplicateSymbol` (`E0202`) on collision. Generic classes (non-empty `generic_params`) are additionally stored as `GenericBlueprint` records in `GenericBlueprintRegistry` so [Type Checking](type_checking.md) can monomorphize concrete specializations on demand. Nested `Enum`, `Class`, and `Interface` declarations inside a class body are also discovered in Pass 1 and linked into their enclosing class's `members` list with `parent_symbol` pointing to the outer class `SymbolId`. Enum variants are registered as `is_static: true, is_const: true` child symbols with sequential `slot_index` values, and duplicate variant names within the same enum emit `E0202`.

## Post-Pass Alias and Import Validation

Once all files have populated `SymbolTable`, Pass 1 executes two global validation sweeps that depend on complete cross-file visibility. First, the alias validation sweep re-resolves each alias's `target_type_ast` against the now-populated `SymbolTable` and updates its `Type::Alias` entry. Non-primitive targets that fail to resolve in `all_alias_names`, `symbol_table`, or `blueprint_registry` emit `BindingError::UnresolvedAliasTarget` (`E0231`). Pass 1 then walks the `alias_targets` map to detect cycles, emitting `BindingError::CircularAlias` (`E0230`) if an alias transitively references itself. Parameterized generic aliases also clone the target `GenericBlueprint` under the alias's name and parameter list.

Second, the import validation sweep inspects every `ImportEntry` in `symbol_table.file_imports`. Wildcard imports (`import pkg::*;`) must either start with `std::` or match a package in `known_packages` or `file_packages`; otherwise Pass 1 emits `BindingError::CannotResolveImport` (`E0232`). Non-wildcard imports (`import pkg::Symbol;`) are looked up via `symbol_table.lookup_global`. If missing, Pass 1 checks whether the parent package prefix exists: if the package exists but the symbol does not, it emits `BindingError::UndefinedSymbol` (`E0201`); if the package itself is unknown, it emits `E0232`.

---

## References

### Uses / Redirects To
- [Binder Index](README.md) — Parent overview describing how Pass 1 fits into the multi-pass semantic binder pipeline.
- [Type Resolver](type_resolver.md) — Specifies `resolve_type_annotation`, used by Pass 1 to lower alias targets and free-function signatures.
- [Type Hierarchy](type_hierarchy.md) — Consumes the `SymbolTable` outline produced by Pass 1 to build inheritance graphs and class layouts.
- [Binder Errors](../../diagnostics/binder_errors.md) — Documents all `E0201`–`E0328` semantic diagnostics, including `E0202`, `E0230`, `E0231`, `E0232`, `E0321`, and `E0326`.

### Used By / Referenced From
- [Binder Index](README.md) — Invokes `execute_pass1_symbol_discovery` as the first semantic pass inside `bind_context`.
- [Type Checking](type_checking.md) — Relies on Pass 1 `SymbolTable`, `file_imports`, and `GenericBlueprintRegistry` entries during body traversal.
