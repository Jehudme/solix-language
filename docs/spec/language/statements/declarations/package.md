# Package Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/symbols.rs`](../../../../../crates/solix-compilation/src/phases/binder/symbols.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `package` declaration establishes the owning namespace for every top-level type, alias, function, and global field defined within a `.slx` compilation unit. Modeled as `PackageStatement` in [`modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs) and stored in `ProgramAst::package`, it assigns each source file a canonical `::`-separated package prefix in [`SymbolTable`](../../../../../crates/solix-compilation/src/phases/binder/symbols.rs) so symbols across files in the same module share an unqualified package scope while remaining cleanly isolated from external packages.

Solix treats `package` as both an organizational namespace and a project-ownership boundary. Rather than letting arbitrary source files claim ownership of unrelated third-party namespaces, Pass 1 of semantic binding validates every local source file's declared package against the project's configured root package in `manifest.yaml` (or compiler `--package` options), ensuring that each file declares either the root package itself or a subpackage underneath it (`E0326`). Unqualified top-level symbols are likewise prevented from shadowing or colliding with active package names or individual namespace segments (`E0321`).

> [!IMPORTANT]
> When a local project file omits a `package` declaration while a root `package_name` is configured, Pass 1 defaults that file's `file_packages` entry to the normalized root package rather than leaving it unnamespaced; see [Manifest Schema](../../../compilation/project_config/manifest_schema.md) and [Binder Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md).

Mechanically, `package` is a purely compile-time metadata directive that generates zero executable bytecode or runtime allocations. `ParserState::parse_package_statement` accepts either `.` or `::` segment separators, normalizes the segments into `::`-delimited prefixes during Pass 1 (`execute_pass1_symbol_discovery`), registers the package and its segments into `SymbolTable`, qualifies all top-level symbols as `<effective_package>::<SymbolName>`, and propagates that namespace into [API Export](../../../compilation/pipeline/emitter/api_export.md) headers and constant-pool symbol strings.

## Syntax and Lexical Grammar

```ebnf
package_stmt ::= "package" ident { ( "." | "::" ) ident } ";" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_package_statement` consumes the reserved keyword `package`, requires an initial identifier via `consume_identifier()`, and then loops while the lookahead token is either `TokenKind::PunctuationDot` (`.`) or `TokenKind::PunctuationDoubleColon` (`::`), consuming a subsequent identifier on each iteration. The sequence terminates with a mandatory semicolon (`consume_semicolon()`), and the resulting `PackageStatement` records the combined byte `Span` from `package` through `;` alongside the `Vec<Span>` of identifier segments.

Unlike type annotations—which strictly forbid `.` via `E0157`—both `.` and `::` (and even mixed separators in a single path, though idiomatic Solix uses `.` consistently in module headers) parse identically because Pass 1 extracts the slice of each identifier `Span` and joins them with `"::"`. Omitting an identifier after `package` or after a separator triggers `E0102` (`ExpectedIdentifier`), and omitting the trailing `;` triggers `E0101` (`ExpectedSemicolon`) or `E0193` (`MissingOperatorInExpression` when another expression token immediately follows). Comments and whitespace may precede `package` freely because the lexer strips trivia prior to `parse_program`.

## Contextual Rules, Modifiers, and Type Semantics

A compilation unit admits at most one `package` statement, and it must appear as the very first statement in the file. In `ParserState::parse_program`, encountering a second `package` statement when `program.package.is_some()` emits `E0112` (`DuplicatePackageStatement`). If any `import` statement (`!program.imports.is_empty()`) or any top-level declaration (`self.has_parsed_declaration`) precedes `package`, the parser emits `E0111` (`PackageStatementNotFirst`), though it still populates `program.package` so subsequent semantic passes can continue analyzing the file without cascading false negatives. Attempting to write `package` inside a function, method, constructor, or other statement block causes `parse_statement_in_block` to emit `E0111` (`PackageStatementNotFirst`) and emit an empty recovery block. Placing `package` directly inside a `class` or `interface` body violates member syntax (`E0128` or parser error recovery).

`package` statements accept zero modifiers. In `parse_top_level_element`, if `parse_modifiers` consumes any modifier (`public`, `private`, `internal`, `extern`, `static`, etc.) immediately before `TokenKind::KeywordPackage`, the parser rejects the construct with `E0185` (`ModifierOnModuleStatement`).

During Pass 1 (`execute_pass1_symbol_discovery`) in [`pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), an initial pre-pass over all `source_asts` enforces package ownership and builds the global package registry before any symbol lookups occur:

1. **Normalization:** Both `symbol_table.root_package` (from `CompilationOptions.package_name`) and the `package` statement's path segments normalize `.` into `"::"`, so `package app.network.http;` yields `"app::network::http"`.
2. **Root-Package Ownership (`E0326`):** For every non-external source file (`!symbol_table.external_source_ids.contains(&source_id)`), if `normalized_root` is non-empty and the file declares a non-empty package `full_prefix`, `full_prefix` must either equal `normalized_root` exactly or start with `"{normalized_root}::"`. Any foreign prefix—such as declaring `package other_lib.utils;` inside a project whose `manifest.yaml` package is `my_app`—emits `E0326` (`PackageOwnershipMismatch`). External API sources ingested from compiled dependencies are exempt because their `source_id` is marked in `external_source_ids`.
3. **Default Package Assignment:** When a local source file omits `package`, Pass 1 defaults `file_packages[source_id]` to `normalized_root` when configured (or `""` for standalone unanchored snippets).
4. **Namespace Registry and Collision Prevention (`E0321`):** Pass 1 inserts `full_prefix` into `symbol_table.known_packages` and inserts every individual segment (`"app"`, `"network"`, `"http"`) into `symbol_table.package_namespace_segments`. If an unnamespaced top-level `class`, `interface`, or `enum` (`effective_package.is_empty()`) shares an identifier with any entry in `known_packages` or `package_namespace_segments`, Pass 1 emits `E0321` (`SymbolCollidesWithPackageName`).
5. **Effective Package Computation:** Top-level declarations may carry an inline `namespace_path` (such as `public class sub::Helper`). Pass 1 calls `compute_effective_package(file_package, declaration_namespace)`: if `declaration_namespace` is empty, it uses `file_package`; if `file_package` is empty or `declaration_namespace` already equals or begins with `file_package::`, it uses `declaration_namespace`; otherwise it joins `"{file_package}::{declaration_namespace}"`.

> [!NOTE]
> Inside `SymbolTable::resolve_symbol`, declarations belonging to the caller's `active_package` or `file_packages[source_id]` occupy **Tier 3** of name resolution—higher priority than wildcard `.*` imports (Tier 4) and global lookups (Tier 5), and shadowed only by local block scopes (Tier 1) and explicit non-wildcard `import` statements (Tier 2).

## Ownership, Lowering, and Runtime Behavior

`package` has zero runtime memory footprint, does not allocate on the `VirtualHeap`, and creates no ARC retain/release traffic or runtime VM instructions. Its effect is realized entirely in symbol naming, API export, and static/dynamic linking. Every class, interface, enum, alias, top-level function, and global field receives a `fully_qualified_name` formed as `<effective_package>::<SymbolName>` when `effective_package` is non-empty, which becomes its canonical key in `SymbolTable::global_names`, `ClassLayout`, vtable metadata, and emitted constant-pool symbol strings.

When compiling a library artifact (`kind: library` or `--embed-ast`), [API Export](../../../compilation/pipeline/emitter/api_export.md) reads `ProgramAst::package` (falling back to `options.package_name`) to qualify every exported alias, class, interface, enum, global field, and free function in Section 7 (`SLXAST01`) of the `.slxb` binary. When downstream consumers import that library, [External Symbol Mangling](../../../compilation/pipeline/emitter/external_mangler.md) prefixes external references with `<pkg>#<sha256_16>::...`, where `<pkg>` identifies the content-addressed package artifact independently of subpackage hierarchy.

## Verified Examples and Anti-Patterns

The valid example below declares a subpackage of a project rooted at `demo_app` (or standalone) and demonstrates how sibling declarations inside the same package namespace resolve without needing an explicit self-import.

```solix
package demo_app.math_helpers;

import solix.io.Console;

public class VectorMath {
    public static int32 add_pair(int32 left_value, int32 right_value) {
        return left_value + right_value;
    }
}

public class Main {
    public static int32 main() {
        int32 combined_sum = VectorMath::add_pair(14, 28);
        Console::println("Sum computed inside demo_app.math_helpers");
        return combined_sum - 42;
    }
}
```

The anti-pattern below shows the parse-time and bind-time violations triggered by duplicate `package` statements (`E0112`), placing `package` after an `import` (`E0111`), prefixing `package` with a modifier (`E0185`), or declaring a package outside the project's configured `manifest.yaml` root package (`E0326`).

```solix
// Anti-Pattern: misplaced, duplicated, modified, or foreign package directives
import solix.io.Console;

// package demo_app.core;          // E0111: PackageStatementNotFirst (appears after import)
// public package demo_app.core;   // E0185: ModifierOnModuleStatement (modifiers forbidden)
// package demo_app.core;
// package demo_app.extra;         // E0112: DuplicatePackageStatement (only one allowed per file)
// package foreign_pkg.utils;      // E0326: PackageOwnershipMismatch (outside manifest root package)

public class Main {
    public static int32 main() {
        Console::println("invalid package placement");
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists `package` among Solix's four module-level preamble directives.
- [Import Declaration](import.md) — Consumes symbols exported from other packages declared with `package`.
- [Static Type System](../../types.md) — Explains `::`-qualified type paths rooted in package namespaces.
- [Manifest Schema](../../../compilation/project_config/manifest_schema.md) — Defines the project `package_name` enforced by `E0326` ownership validation.
- [Binder Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) — Details Pass 1 package normalization, `known_packages` registration, and `E0321`/`E0326` checks.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0101`, `E0102`, `E0111`, `E0112`, and `E0185`.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0321` (`SymbolCollidesWithPackageName`) and `E0326` (`PackageOwnershipMismatch`).
- [API Export](../../../compilation/pipeline/emitter/api_export.md) — Uses `ProgramAst::package` to namespace exported `.slxast` declarations.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `package` as the first declaration construct in compilation units.
- [Statements Index](../README.md) — References module declarations within the top-level statement hierarchy.
- [Language Architecture](../../../../architecture/language.md) — Summarizes `package` ordering (`E0111`, `E0112`) and Pass 1 ownership rules (`E0326`, `E0321`).
- [Binder Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) — Consumes `PackageStatement` nodes from `ProgramAst`.
