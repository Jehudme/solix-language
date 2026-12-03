# Extern Import Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/standard.rs`](../../../../../crates/solix-compilation/src/phases/standard.rs), [`crates/solix-compilation/src/phases/dependency.rs`](../../../../../crates/solix-compilation/src/phases/dependency.rs), [`crates/solix-compilation/src/phases/emitter/external_mangler.rs`](../../../../../crates/solix-compilation/src/phases/emitter/external_mangler.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `extern import` declaration imports symbols from an external compiled library package on demand, instructing the compiler to resolve that package from the configured module solver during parsing and bind strictly against its precompiled `.slxast` API metadata without recompiling target sources. Modeled as `ImportStatement` with `is_extern: true` in [`modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), it bridges standalone scripts, dynamic toolchain invocations, and modular library builds where an external dependency is named directly in source code rather than only in `manifest.yaml`.

Whereas standard [`import`](import.md) expects target packages to already exist within the compilation unit or within dependencies pre-loaded by `DependencyResolutionPhase` prior to lexing, `extern import` actively drives [`resolve_extern_import`](../../../../../crates/solix-compilation/src/phases/dependency.rs) inside [`ParsingPhase`](../../../../../crates/solix-compilation/src/phases/standard.rs) as soon as parsing finishes. This separation keeps Solix's fast pre-compiled library ingestion model intact: external dependencies must carry embedded Section 7 `.slxast` payloads (`E0325`), pass SHA-256 checksum validation when verification is enabled (`E0291`), and obey the single-version `visible_packages` invariant (`E0327`).

> [!IMPORTANT]
> An `extern import` requires a configured `ModuleSolver` (backed by the local package store or explicit dependency binaries) and a target library compiled with embedded export AST metadata; libraries compiled without export metadata fail with `E0325` (`DependencyMissingExportedAst`). See [Dependency Solver](../../../compilation/dependency_system/solver.md) and [SLXAST Metadata](../../../compilation/outputs/slxast_metadata.md).

End-to-end, `extern import` executes across three stages: `ParserState::parse_top_level_element` recognizes the single `extern` modifier preceding `import` and records `is_extern: true`; `ParsingPhase` invokes `resolve_extern_import` for each unique root package prefix—expanding transitive `public` dependency edges and marking synthesized API sources in `external_source_ids`; and Pass 1 through emission treat the imported declarations as external symbols (`is_external_source`), exempting them from local `E0326` ownership checks, skipping local bytecode emission, and mangling call and allocation sites via [`ExternalSymbolMangler`](../../../../../crates/solix-compilation/src/phases/emitter/external_mangler.rs).

## Syntax and Lexical Grammar

```ebnf
extern_import ::= "extern" "import" ident { ( "." | "::" ) ident } [ ( "." | "::" ) "*" ] [ "as" ident ] ";" ;
```

Syntactically, `extern import` is parsed by [`ParserState::parse_top_level_element`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) rather than a dedicated statement branch inside `parse_program`. First, `parse_modifiers` consumes leading modifier tokens. When the next token is `TokenKind::KeywordImport` and the collected modifier list contains **exactly one** element equal to `Modifier::Extern`, `parse_top_level_element` delegates to `parse_import_statement(true, None)`, producing an `ImportStatement` with `is_extern: true`. Just like standard `import`, path segments may use either `.` or `::`, may end in a wildcard `.*` or `::*`, may specify a contextual `as LocalAlias`, and must terminate with `;` (`E0101` / `E0193` if omitted).

## Contextual Rules, Modifiers, and Type Semantics

`extern import` shares all positional restrictions of standard [`import`](import.md): it is valid solely at the top level of a compilation unit before any type, alias-dependent class, or function declaration. Placing `extern import` after `self.has_parsed_declaration` becomes `true` emits `E0113` (`ImportAfterDeclaration`). Placing `extern import` inside a function or method body causes `parse_statement_in_block` to consume `extern` as an illegal local modifier (`E0155` `ExternInsideFunction`) and then emit `E0113` (`ImportAfterDeclaration`) on `import`.

Only the single modifier `extern` is allowed on `extern import`. Combining `extern` with any visibility or storage modifier—such as `public extern import physics_lib.Body;` or `extern extern import ...;`—causes `modifiers.len() == 1` to fail in `parse_top_level_element`, emitting `E0185` (`ModifierOnModuleStatement`).

Unlike standard `import`, which defers symbol resolution until Pass 1 of the binder, `extern import` triggers immediate dependency resolution at the tail of `ParsingPhase::run` in [`standard.rs`](../../../../../crates/solix-compilation/src/phases/standard.rs). The compiler walks `context.ast` with an advancing index cursor (`while ast_cursor < context.ast.len()`), extracts the first path segment (`import_statement.path.first()`) of each `is_extern` statement as the root package name, deduplicates package names across the session, and calls `dependency::resolve_extern_import`:

1. **Solver Lookup (`E0290`, `E0289`):** If the package is already present in `context.visible_packages` or `context.loaded_api_packages`, resolution returns immediately. Otherwise `resolve_extern_import` requires `context.solver` (`E0290` `ExternalPackageNotFound` if absent) and queries `solver.resolve_latest(package_name)`, mapping missing packages to `E0290` and SemVer incompatibility to `E0289` (`IncompatibleDependencyVersion`).
2. **Transitive Graph & Integrity (`E0291`, `E0327`):** `resolve_dependency_seeds` marks the resolved package as `is_direct: true`, `chain_visible: true`, and `public_reexport: false` (because an `extern import` in a source file does not automatically mark the dependency as a `public` transitive re-export in `manifest.yaml`), checks SHA-256 digests when `verify_checksums` is enabled (`E0291` `DependencyChecksumMismatch`), registers the build in `visible_packages` (`E0327` `VisiblePackageConflict` if another major version or content hash of the same package is already visible), and recursively queues transitive `public` dependencies.
3. **API Ingestion (`E0325`):** `ingest_package_api_source` verifies `program.has_export_ast()` (`E0325` `DependencyMissingExportedAst` if missing), allocates a synthetic external `source_id` via `context.mark_external_source(source_id)`, records its package in `external_source_packages`, and loads either lazy indexed `exported_ast_bytes`, selectively pruned deserialized `ProgramAst`, or synthesized `api_header` / `manifest_to_source` signatures. Because newly ingested ASTs append to `context.ast`, the `ast_cursor` loop in `ParsingPhase` also processes any transitive `extern import` directives inside ingested API headers.

Once ingested, Pass 1 exempts every `external_source_id` from `E0326` (`PackageOwnershipMismatch`) and populates `SymbolTable` with its exported symbols, while `BinderPhase` enforces that public library signatures do not leak types from non-publicly re-exported external dependencies (`E0328` `PrivateDependencyTypeLeak`). Note that `extern import` resolves strictly against the **first segment** of the import path as the package name; multi-segment subpackage paths such as `extern import physics_lib.rigid.Body;` look up package `physics_lib` in the solver and then bind `physics_lib::rigid::Body` during Pass 1 (`E0201` / `E0232` if that symbol does not exist inside `physics_lib`).

> [!WARNING]
> Because `extern import` treats the first path segment as the package store lookup key (`physics_lib` in `extern import physics_lib.Body;`), using a multi-part root package name containing dots that does not match the stored package name causes `E0290` (`ExternalPackageNotFound`). Keep the leading identifier aligned with the installed package name in the store or `manifest.yaml`.

## Ownership, Lowering, and Runtime Behavior

External symbols ingested via `extern import` never emit duplicate implementation bytecode into the consuming `.slxb` module. Both `ast_dce.rs` and `pipeline.rs` skip `context.is_external_source(source_id)` during dead-code pruning and function emission, while `ClassLayout::is_extern` marks imported class layouts as external.

When the consuming code instantiates an externally imported class, accesses its static fields, invokes its methods, or catches an external exception class, `Emitter` invokes [`ExternalSymbolMangler`](../../../../../crates/solix-compilation/src/phases/emitter/external_mangler.rs) (`mangle_extern_class`, `mangle_extern_static`, `mangle_extern_constructor`, `mangle_extern_call`) to encode content-addressed names of the form `<pkg>#<sha256_16>::<Symbol>` into the bytecode constant pool. At runtime, objects allocated via `AllocObjectExtern` behave identically on the `VirtualHeap` under ARC—using the owning library's `BlockHeader`, vtable, and `@dtor` destructor—while the VM's [Dependency Verification](../../../runtime/loader/dependency_verification.md) and [Binary Loader](../../../runtime/loader/binary_loader.md) bind the content-addressed symbols to the verified library binary.

## Verified Examples and Anti-Patterns

The valid example below uses `extern import` to load a precompiled package `physics_lib` directly from the module solver, rename an imported symbol with `as`, and construct/mutate an external object under ARC.

```solix
package app.sim_runner;

import solix.io.Console;
extern import physics_lib.Body as RigidBody;

public class Main {
    public static int32 main() {
        RigidBody player_body = new RigidBody(75);
        Console::println("External rigid body initialized");
        return 0;
    }
}
```

The anti-pattern below demonstrates invalid `extern import` usage: attaching extra modifiers (`E0185`), placing `extern import` after a declaration (`E0113`), using `extern` inside a function block (`E0155`), or importing from a package absent from the solver (`E0290`) or compiled without `.slxast` metadata (`E0325`).

```solix
// Anti-Pattern: extra modifiers, post-declaration placement, or unresolvable package
package app.sim_invalid;

// public extern import physics_lib.Body;   // E0185: ModifierOnModuleStatement (only 'extern' allowed)
// extern import missing_pkg.Widget;        // E0290: ExternalPackageNotFound (not in package store)
// extern import raw_bin_only.Thing;        // E0325: DependencyMissingExportedAst (no .slxast)

public class Anchor {
}

// extern import physics_lib.Body;          // E0113: ImportAfterDeclaration (must precede declarations)

public class Main {
    public static int32 main() {
        // extern import physics_lib.Body;  // E0155: ExternInsideFunction + E0113: ImportAfterDeclaration
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Indexes `extern import` alongside the other compilation-unit module directives.
- [Import Declaration](import.md) — Defines the shared `ImportStatement` path, wildcard, `as` alias, and six-tier lookup rules.
- [Extern Modifier](../../modifiers/extern.md) — Documents the `extern` keyword across `extern import`, external classes, fields, and functions.
- [Dependency Solver](../../../compilation/dependency_system/solver.md) — Details SemVer resolution invoked by `resolve_extern_import`.
- [Checksum Verification](../../../compilation/dependency_system/checksum_verification.md) — Explains SHA-256 verification gates (`E0291`) applied to resolved dependencies.
- [SLXAST Metadata](../../../compilation/outputs/slxast_metadata.md) — Specifies the embedded Section 7 AST payload required (`E0325`) by `extern import`.
- [External Symbol Mangling](../../../compilation/pipeline/emitter/external_mangler.md) — Covers `<pkg>#<sha256_16>::...` mangling emitted for externally imported symbols.
- [Binary Loader](../../../runtime/loader/binary_loader.md) — Explains runtime resolution of external dependency binaries and `AllocObjectExtern` targets.

### Used By / Referenced From
- [Declarations Index](README.md) — Lists `extern import` among Solix's 14 declaration forms.
- [Statements Index](../README.md) — References module declarations within the language statement hierarchy.
- [Import Declaration](import.md) — Redirects readers needing on-demand solver resolution to this specification.
- [Dependency Resolution Phase](../../../compilation/pipeline/dependency_resolution.md) — Shares `resolve_dependency_seeds` and `ingest_package_api_source` with `extern import`.
- [Language Architecture](../../../../architecture/language.md) — Summarizes `extern import` syntax, `E0113`, `E0185`, and `E0325` contracts.
