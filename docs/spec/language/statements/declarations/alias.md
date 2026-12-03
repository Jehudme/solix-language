# Type Alias Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs), [`crates/solix-compilation/src/phases/export_api.rs`](../../../../../crates/solix-compilation/src/phases/export_api.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `alias` declaration defines a transparent compile-time synonym—optionally parameterized over generic type arguments—for an existing primitive, composite, callable, or nominal type. Modeled as `AliasStatement` in [`modules.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/modules.rs) and stored in `ProgramAst::aliases`, it allows developers to assign domain-meaningful names to complex parameterized instantiations (such as nested collections or function pointer signatures) without introducing a wrapper class, heap allocation, or distinct runtime identity.

Solix treats type aliases strictly as transparent type substitutions rather than distinct nominal types (`newtype` wrappers). Inside `solix_common::Type`, `Type::Alias { alias_name, target_type }` forwards every semantic classification query—including reference vs value storage, numeric signedness, GC/ARC eligibility, and `unwrap_alias()`—directly to `target_type`. Because aliases carry zero runtime representation, values typed with an alias are freely interchangeable with values of the underlying target type, while Pass 1 still enforces full static integrity by rejecting missing target types (`E0231`), cyclic alias chains (`E0230`), duplicate global names (`E0202`), and private dependency type leaks (`E0328`).

> [!NOTE]
> Unlike `import ... as LocalAlias` (which renames an imported symbol solely inside the importing file's lexical scope), `alias` declares a named symbol inside the file's package namespace and exports it in library `.slxast` metadata via [API Export](../../../compilation/pipeline/emitter/api_export.md).

Across compilation, `alias` declarations are parsed in the compilation unit outside function and class bodies, resolved in two stages during Pass 1 so aliases can reference forward-declared types in the same package, registered into `GenericBlueprintRegistry` when parameterized so generic instantiations (`StringMap<int32>`) monomorphize cleanly, and serialized into library API headers before disappearing completely into their unwrapped target types during bytecode emission.

## Syntax and Lexical Grammar

```ebnf
alias_decl      ::= "alias" qualified_ident [ "<" ident { "," ident } ">" ] "=" type_annotation ";" ;
qualified_ident ::= ident { "::" ident } ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_alias_statement` consumes `TokenKind::KeywordAlias` and parses the alias name via `parse_qualified_name()`, splitting any leading `::`-delimited namespace segments into `namespace_path` and the final identifier into `name_span`. Unlike `package` and `import` statements, an `alias` identifier path accepts only `::` (not `.`). Next, if `<` (`TokenKind::OperatorLessThan`) appears, the parser consumes a non-empty comma-separated list of bare identifier tokens (`Vec<Span>`) and requires a closing `>` (`E0165` `ExpectedCloseAngle` if omitted). Notice that generic parameters on `alias` are bare identifiers without `: Bound` constraints or `...` variadic pack markers; parameter bounds live on the underlying target class or interface blueprint.

Following the name and optional generic parameter list, `parse_alias_statement` requires `=` (`TokenKind::OperatorAssign`); any other token emits `E0146` (`MalformedAlias`). The right-hand side is parsed by `parse_type_annotation()`, accepting any valid [Static Type System](../../types.md) annotation: primitive keywords, `::`-qualified class/interface/enum names, nested generics (`Map<string, List<int32>>`), array suffixes (`uint8[]`), tuple annotations (`(int32, string)` or `tuple<int32, string>`), and function pointer signatures (`int32(*)(string)`). Writing `.` inside a named type path on the right-hand side triggers `E0157` (`DotNotAllowedInTypePath`), and omitting the trailing `;` triggers `E0101` or `E0193`.

## Contextual Rules, Modifiers, and Type Semantics

`alias` declarations are valid strictly at the top level of a compilation unit (`ProgramAst::aliases`). They may appear among top-level declarations, whereas placing `alias` inside a function, method, or statement block is invalid (`parse_statement_in_block` has no `KeywordAlias` branch and falls through to expression error recovery, emitting `E0103` or `E0147`). Placing `alias` inside a `class` or `interface` body similarly fails member parsing.

`alias` statements accept **zero modifiers**. In `parse_top_level_element`, if `parse_modifiers` collects any modifier (`public`, `private`, `internal`, `extern`, `const`, etc.) immediately before `TokenKind::KeywordAlias`, the parser emits `E0185` (`ModifierOnModuleStatement`). Every top-level alias is implicitly visible within its package and exported in `.slxast` headers during [API Export](../../../compilation/pipeline/emitter/api_export.md).

Semantic binding in [`pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs) processes aliases in two phases so aliases can reference classes, interfaces, enums, or other aliases declared later in the same file or in sibling compilation units:

1. **Initial Symbol Registration (`E0202`):** Pass 1 computes `effective_package = compute_effective_package(&package_prefix, &decl_namespace)`, constructs `fully_qualified_name`, and inserts a `SymbolEntry` with `Type::Alias { alias_name, target_type }` into `SymbolTable`. If `fully_qualified_name` already exists in `symbol_table.global_names`, Pass 1 emits `E0202` (`DuplicateSymbol`).
2. **Post-Pass Target Resolution & Cycle Detection (`E0231`, `E0230`):** Once every file's top-level declarations and blueprints have been registered, Pass 1 re-evaluates `resolve_type_annotation` on `target_type_ast` so forward references resolve accurately. For non-primitive target names (`!is_primitive`), Pass 1 checks `all_alias_names`, `symbol_table`, and `blueprint_registry`; an unknown target type emits `E0231` (`UnresolvedAliasTarget`). Pass 1 then walks the `alias_targets` chain with a `visited` set and emits `E0230` (`CircularAlias`) if any alias refers directly or transitively to itself (`alias First = Second; alias Second = First;`).
3. **Generic Alias Blueprints:** When `generic_params` is non-empty, Pass 1 looks up the target type's `GenericBlueprint` in `blueprint_registry` and registers a corresponding `GenericBlueprint` under the alias's `name` and `fully_qualified_name`, enabling parameterized instantiations such as `StringMap<int32>` to resolve and monomorphize cleanly in [Monomorphizer](../../../compilation/pipeline/optimizer/monomorphizer.md).
4. **Private Dependency Leak Guard (`E0328`):** During `BinderPhase`, `validate_library_public_api_visibility` inspects every `ProgramAst::aliases` target annotation; exposing a type belonging to a `private` dependency (`visibility: private`) emits `E0328` (`PrivateDependencyTypeLeak`).

> [!IMPORTANT]
> Inside [`type_resolver.rs`](../../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs), resolving a non-generic alias produces `Type::Alias { alias_name, target_type }`, whereas instantiating a generic alias with concrete type arguments yields `Type::Class { symbol_name: alias_name, type_arguments }` backed by the alias's registered `GenericBlueprint`. Because `Type::unwrap_alias()` and Pass 3 type equality unwrap aliases transparently, an alias introduces zero nominal conversion barriers against its target type.

## Ownership, Lowering, and Runtime Behavior

Type aliases impose zero runtime memory overhead, introduce no vtable entries, and alter neither stack/register sizing nor ARC retain/release semantics beyond the underlying `target_type`. When `target_type` is an unboxed value type (such as `alias ByteMask = uint8;` or `alias FlagBit = bool;`), variables typed with the alias occupy immediate 64-bit VM registers copied by value ([Runtime Value Model](../../../runtime/execution/value_model.md)). When `target_type` is a reference type (`string`, array, tuple, class, or interface), variables and fields typed with the alias allocate and reference-count identically to `target_type` under [ARC](../../../runtime/memory/arc.md).

For library targets, [`export_api.rs`](../../../compilation/pipeline/emitter/api_export.md) writes `alias <qualified_name><generic_part> = <target_type>;` verbatim into `api_header` and preserves `IndexedAstHeader::aliases` in Section 7 (`.slxast`) of the compiled `.slxb` binary so downstream projects importing the library can use its exported aliases directly. During bytecode emission of executable code, aliases unwrap cleanly to their concrete primitive, class, array, tuple, or function-pointer types with no separate runtime artifact.

## Verified Examples and Anti-Patterns

The valid example below defines concrete, function-pointer, and generic `alias` declarations at file top level, showing transparent interoperability between an alias and its underlying target type.

```solix
package app.alias_demo;

import solix.collections.Map;
import solix.io.Console;

alias ByteMask = uint8;
alias IntTransform = int32(*)(int32);
alias StringLookup<ValueType> = Map<string, ValueType>;

public class Main {
    public static int32 double_value(int32 input_value) {
        return input_value * 2;
    }

    public static int32 main() {
        ByteMask flags = 255;
        uint8 raw_flags = flags;
        IntTransform mapper = Main::double_value;
        StringLookup<int32> scores = new StringLookup<int32>();
        scores.put("total", mapper(cast(raw_flags, int32)));
        Console::println("Alias entry computed");
        return 0;
    }
}
```

The anti-pattern below shows common `alias` errors: attaching modifiers (`E0185`), omitting `=` (`E0146`), using `.` instead of `::` in the target type path (`E0157`), forming an alias cycle (`E0230`), or naming a nonexistent target type (`E0231`).

```solix
// Anti-Pattern: invalid modifiers, dot paths, cycles, and missing target types
package app.alias_invalid;

// public alias BadMod = int32;                     // E0185: ModifierOnModuleStatement
// alias MissingEq int32;                           // E0146: MalformedAlias (missing '=')
// alias DottedTarget = solix.core.String;          // E0157: DotNotAllowedInTypePath (use '::')
// alias MissingTarget = UnknownRecordType;         // E0231: UnresolvedAliasTarget
// alias CycleAlpha = CycleBeta;                    // E0230: CircularAlias
// alias CycleBeta = CycleAlpha;                    // E0230: CircularAlias

public class Main {
    public static int32 main() {
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Lists `alias` among Solix's four compilation-unit module declarations.
- [Static Type System](../../types.md) — Specifies the `type_annotation` grammar, `::`-qualified path rules (`E0157`), and value/reference categories accepted by `alias`.
- [Generic Declaration](generic.md) — Explains generic type parameterization and monomorphization blueprints used by generic aliases.
- [Binder Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) — Details Pass 1 two-stage alias validation (`E0230`, `E0231`) and generic blueprint registration.
- [Binder Type Resolver](../../../compilation/pipeline/binder/type_resolver.md) — Explains conversion from `TypeAnnotation` to `Type::Alias` and transparent unwrapping.
- [API Export](../../../compilation/pipeline/emitter/api_export.md) — Specifies preservation of top-level `alias` declarations in `.slxast` library headers.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — Catalogs `E0202`, `E0230`, `E0231`, and `E0328`.
- [Parser Errors](../../../compilation/diagnostics/parser_errors.md) — Catalogs `E0146`, `E0157`, `E0165`, and `E0185`.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `alias` as a top-level declaration construct.
- [Statements Index](../README.md) — References module declarations within the statement hierarchy.
- [Static Type System](../../types.md) — Links `alias` for named concrete and parameterized type synonyms.
- [API Export](../../../compilation/pipeline/emitter/api_export.md) — Serializes `ProgramAst::aliases` into Section 7 `.slxast` metadata.
- [Language Architecture](../../../../architecture/language.md) — Summarizes `alias` placement, cycle checks (`E0230`), and unresolved-target diagnostics (`E0231`).
