# Import Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/symbols.rs`](../../../../../crates/solix-compilation/src/phases/binder/symbols.rs), [`crates/solix-compilation/src/phases/dependency.rs`](../../../../../crates/solix-compilation/src/phases/dependency.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `import` declaration brings classes, interfaces, enums, type aliases, free functions, or global fields from another local package or resolved external dependency into the current file's lexical scope. Represented by `ImportStatement` in [`modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs) with `is_extern: false` and stored in `ProgramAst::imports`, it supports single-symbol imports (`import solix.io.Console;`), local renaming via `as` (`import solix.collections.List as ArrayList;`), and package-wide wildcard imports (`import solix.math.*;`).

Solix keeps `import` strictly per-file and non-transitive at the lexical level so every compilation unit explicitly declares the unqualified names it brings into scope without polluting sibling files or creating implicit global symbol tables. At the same time, `import` integrates tightly with [`DependencyResolutionPhase`](../../../../../crates/solix-compilation/src/phases/dependency.rs) and package-visibility rules: dependencies declared as `private` in `manifest.yaml` (the default) remain accessible to the package's own `import` statements, whereas only `public` dependency edges propagate transitively into downstream consumers (`E0327`, `E0328`).

> [!NOTE]
> For imports that must resolve precompiled external library dependencies on demand without listing them upfront in `manifest.yaml`, use [`extern import`](extern_import.md). For dependency graph resolution and transitive `private`/`public` visibility rules, see [Dependency Resolution Phase](../../../compilation/pipeline/dependency_resolution.md) and [Visibility Rules](../../../compilation/project_config/visibility_rules.md).

Across compilation, `import` governs name resolution without adding runtime overhead. During parsing, `parse_import_statement` validates preamble ordering (`E0113`) and forbids modifiers (`E0185`). Before lexing, `DependencyResolutionPhase` even scans raw source `import` paths (`collect_needed_seed_symbols`) to selectively prune unused declarations when deserializing large dependency `.slxast` payloads. In Pass 1 of semantic binding, `ImportEntry` records are validated against `SymbolTable` (`E0232`, `E0201`), and in Pass 3 wildcard ambiguities (`E0224`) are caught at reference sites before bytecode emission lowers imported symbols to their fully qualified or content-addressed names.

## Syntax and Lexical Grammar

```ebnf
import_stmt ::= "import" ident { ( "." | "::" ) ident } [ ( "." | "::" ) "*" ] [ "as" ident ] ";" ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_import_statement(false, None)` consumes `TokenKind::KeywordImport`, parses the first identifier segment, and repeats over `TokenKind::PunctuationDot` (`.`) or `TokenKind::PunctuationDoubleColon` (`::`) separators. If `TokenKind::OperatorMultiply` (`*`) follows a separator, `is_wildcard` is set to `true` and segment parsing stops immediately. Next, the parser checks contextually for the identifier lexeme `"as"` (`as` is not a globally reserved keyword in `KEYWORDS`, allowing `as` as a normal variable or parameter name elsewhere) and consumes the local alias identifier when present, ending with a mandatory `;` (`E0101` or `E0193` if missing).

Notice that unlike type annotations—which reject `.` with `E0157` and mandate `::`—`import` paths accept both `.` and `::` (for example `import solix.io.Console;` or `import solix::io::Console;`). Pass 1 normalizes all path segments using `"::"` regardless of which separator the author wrote.

## Contextual Rules, Modifiers, and Type Semantics

All `import` statements must appear at the top level of the compilation unit after any `package` statement and before the first top-level `class`, `interface`, `enum`, global `field`, or free `method` declaration. In `ParserState::parse_program`, any `import` encountered after `self.has_parsed_declaration` becomes `true` emits `E0113` (`ImportAfterDeclaration`) while still appending the statement to `program.imports` for error recovery. Writing `import` inside a function, method, or statement block triggers `E0113` (`ImportAfterDeclaration`) inside `parse_statement_in_block` and produces an empty block.

Standard `import` statements accept **zero modifiers**. While `extern` may precede `import` to form an [`extern import`](extern_import.md), placing any other modifier—or multiple modifiers—before `import` (such as `public import solix.io.Console;` or `private import ...;`) causes `parse_top_level_element` to emit `E0185` (`ModifierOnModuleStatement`).

During Pass 1 (`execute_pass1_symbol_discovery`) in [`pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), each `ImportStatement` is converted into an `ImportEntry` inside `symbol_table.file_imports[source_id]` and verified after all declarations in all sources have been cataloged:

1. **Wildcard Validation (`E0232`):** For `is_wildcard == true`, Pass 1 verifies that the normalized package prefix either begins with `"std::"` or matches an entry in `symbol_table.known_packages` or `symbol_table.file_packages`. Unknown wildcard packages emit `E0232` (`CannotResolveImport`).
2. **Single-Symbol Validation (`E0201` / `E0232`):** For non-wildcard imports, Pass 1 queries `symbol_table.lookup_global(&import_entry.path)`. If absent, Pass 1 splits the parent package prefix: if the package exists in `known_packages` or `file_packages`, Pass 1 emits `E0201` (`UndefinedSymbol` — `"Symbol '<name>' not found in package '<pkg>'"`); if even the package is unknown, Pass 1 emits `E0232` (`CannotResolveImport`).

> [!WARNING]
> Wildcard imports are resolved lazily at reference sites in Pass 3. If two or more wildcard imports in the same file export identically named symbols and a declaration or expression references that unqualified name, `find_wildcard_matches` detects multiple candidates and Pass 3 emits `E0224` (`AmbiguousImport`), requiring an explicit `import ... as ...;` or `::`-qualified reference.

Within [`SymbolTable::resolve_symbol`](../../../../../crates/solix-compilation/src/phases/binder/symbols.rs), explicit single-symbol and `as`-aliased imports occupy **Tier 2** of the six-tier lookup hierarchy—taking precedence over same-package declarations (Tier 3), wildcard imports (Tier 4), direct `pkg::Symbol` lookups (Tier 5), and unique cross-package fallback (Tier 6), while yielding only to local lexical scopes (Tier 1). Note that `as LocalAlias` is designed for single-symbol imports (`!is_wildcard`): Tier 2 alias matching explicitly skips wildcard `ImportEntry` records. Also note that `import` does not bypass member visibility (`private`, `protected`, `internal`) or transitive dependency visibility: if an external dependency was resolved only through an unbroken `public` chain, `visible_packages` admits it, whereas conflicting major versions or SHA-256 builds of the same visible package trigger `E0327` (`VisiblePackageConflict`), and re-exporting a type from a `private` dependency in a library's public signature triggers `E0328` (`PrivateDependencyTypeLeak`).

## Ownership, Lowering, and Runtime Behavior

An `import` statement creates no runtime state, stack slots, heap objects, or ARC reference counts; it acts purely as a compile-time lexical mapping inside `SymbolTable::file_imports[source_id]`. Once Pass 3 binds every identifier and `TypeAnnotation` to its target `SymbolId` and `Type`, the AST import entries are no longer needed for execution.

When the imported symbol originates from a precompiled dependency (an external source ID marked during `DependencyResolutionPhase`), [External Symbol Mangling](../../../compilation/pipeline/emitter/external_mangler.md) rewrites references to that symbol into content-addressed names of the form `<pkg>#<sha256_16>::<Symbol>` in the emitted `.slxb` constant pool. Static class initializers from imported dependencies are also scheduled by reachability analysis (`reachability.rs`) and runtime [Static Initialization](../../../runtime/loader/static_initialization.md) so static state in an imported library initializes deterministically before first use.

## Verified Examples and Anti-Patterns

The valid example below shows standard `import` forms in a Solix compilation unit: a direct class import (`solix.io.Console`), an `as`-renamed class import avoiding local name clashes (`solix.collections.List as StringList`), and a wildcard package import (`solix.math.*`).

```solix
package app.import_demo;

import solix.io.Console;
import solix.collections.List as StringList;
import solix.math.*;

public class Main {
    public static int32 main() {
        StringList<string> labels = new StringList<string>();
        labels.add("alpha");
        int32 max_val = Math::max(4, 9);
        Console::println("Imported count: " + labels.size() + ", max: " + max_val);
        return 0;
    }
}
```

The anti-pattern below shows invalid usages: placing an `import` after a class declaration (`E0113`), attaching an access modifier (`E0185`), importing a missing symbol (`E0201` / `E0232`), or referencing an ambiguous symbol exposed by multiple wildcard imports (`E0224`).

```solix
// Anti-Pattern: misplaced, modified, unresolved, or ambiguous imports
package app.import_invalid;

// public import solix.io.Console;      // E0185: ModifierOnModuleStatement (modifiers forbidden)
// import solix.io.DoesNotExist;        // E0201: UndefinedSymbol (symbol missing in known package)
// import nonexistent.pkg.Helper;       // E0232: CannotResolveImport (package not found)

public class HelperAnchor {
}

// import solix.io.Console;             // E0113: ImportAfterDeclaration (must precede declarations)

public class Main {
    public static int32 main() {
        // Two wildcard imports both exporting 'Node' followed by 'Node item;' -> E0224: AmbiguousImport
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists `import` among the four compilation-unit module directives.
- [Package Declaration](package.md) — Establishes the target package namespaces consumed by `import`.
- [Extern Import Declaration](extern_import.md) — Extends `import` with `extern` for on-demand precompiled dependency resolution.
- [Static Type System](../../types.md) — Defines how imported nominal types are referenced inside `::`-qualified type annotations.
- [Dependency Resolution Phase](../../../compilation/pipeline/dependency_resolution.md) — Explains how dependencies referenced by `import` are resolved and selectively pruned before lexing.
- [Visibility Rules](../../../compilation/project_config/visibility_rules.md) — Governs `private` vs `public` transitive dependency visibility (`E0327`, `E0328`).
- [Binder Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) — Details `ImportEntry` registration, validation (`E0201`, `E0232`), and six-tier lookup.
- [External Symbol Mangling](../../../compilation/pipeline/emitter/external_mangler.md) — Explains `<pkg>#<sha256_16>::...` bytecode emission for imported external symbols.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `import` as a core module-level declaration.
- [Statements Index](../README.md) — Links module declarations under Solix's statement taxonomy.
- [Package Declaration](package.md) — Relies on `import` to bring symbols across packages into scope.
- [Extern Import Declaration](extern_import.md) — Builds directly on `import` grammar and `ImportEntry` semantics.
- [Dependency Resolution Phase](../../../compilation/pipeline/dependency_resolution.md) — Scans `import` statements to selectively load needed external `.slxast` symbols.
