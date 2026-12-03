# Enum Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass1_symbol_discovery.rs), [`crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

An `enum` declaration defines a closed nominal value type backed by a fixed set of named compile-time integer variants (`EnumName::Variant`). Modeled as `EnumDeclaration` and `EnumVariant` in [`declarations.rs`](../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs), enumerations allow programs to represent finite state spaces, protocol flags, and domain modes with full static type safety, zero heap allocation, and compile-time exhaustiveness verification in `switch` statements.

Unlike heap-allocated classes or tagged-union algebraic data types, Solix models every `enum` as a lightweight nominal 32-bit integer value type. Variants carry no attached payload fields or methods; instead, each variant binds directly to a distinct 64-bit-checked integer discriminant during compilation and lowers to a signed 32-bit immediate constant (`OpCode::LoadI32`) at bytecode emission. This representation ensures that passing, returning, comparing, or storing enum values in class fields incurs zero ARC reference-counting traffic and occupies only a 4-byte field slot inside heap objects.

> [!NOTE]
> Enum variants are accessed statically through the scope-resolution operator (`Direction::North`) and participate in compile-time exhaustiveness checking inside [Switch Statements](../control_flow/switch.md), where omitting a variant without a `default:` branch triggers `E0322` (`InexhaustiveEnumSwitch`).

Across the compiler pipeline, `ParserState::parse_enum_declaration` validates enum visibility modifiers, parses the qualified enum name, and requires at least one comma-separated variant (`E0191`). [Pass 1 Symbol Discovery](../../../compilation/pipeline/binder/symbol_discovery.md) inserts both the `Type::Enum` parent symbol and its `static const` variant members into `SymbolTable`. [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md) folds each variant's optional constant integer expression, enforces uniqueness across both variant identifiers (`E0202`) and numeric discriminants (`E0245`), and records the resolved constant in `slot_index`. Finally, [Pass 3 Type Checking](../../../compilation/pipeline/binder/type_checking.md) validates variant lookups and `switch` exhaustiveness before the bytecode emitter inlines variant references directly as `LoadI32` constants.

## Syntax and Lexical Grammar

```ebnf
enum_decl      ::= [ enum_modifiers ] "enum" qualified_ident "{" enum_variant { "," enum_variant } [ "," ] "}" ;
enum_modifiers ::= { "public" | "internal" } ;
qualified_ident::= ident { "::" ident } ;
enum_variant   ::= ident [ "=" expression ] ;
```

In [`parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs), `parse_enum_declaration` consumes `TokenKind::KeywordEnum` after `parse_modifiers()` collects leading modifier keywords. It immediately calls `validate_modifiers` against the two permitted enum modifiers (`public` and `internal`), recording `E0198` (`InvalidEnumModifier`) for any disallowed qualifier, `E0172` for duplicates, and `E0173` if both `public` and `internal` appear. After parsing the `::`-qualified enum name via `parse_qualified_name()`, the parser requires an opening `{` (`TokenKind::PunctuationOpenBrace`), emitting `E0182` (`ExpectedEnumBrace`) if omitted; enumerations do not accept generic type parameters or `extends`/`implements` clauses.

Inside the braces, `parse_enum_declaration` loops while the next token is not `}`, consuming an identifier per variant and optionally consuming `=` (`TokenKind::OperatorAssign`) followed by a constant expression parsed via `parse_expression()`. A comma separates successive variants, and a trailing comma before `}` is accepted cleanly because the loop re-checks for `}` after consuming the comma. Once `}` is consumed (`E0161` `ExpectedCloseBrace` if missing), the parser checks `variants.is_empty()` and returns `E0191` (`EmptyEnumDeclaration`) for empty enumerations such as `enum Empty {}`.

## Contextual Rules, Modifiers, and Type Semantics

Enumerations are valid at compilation-unit top level (`ProgramAst::declarations`) and nested inside a class body (`ClassMember::Enum`). Declaring an `enum` inside a function, method, or statement block triggers `E0115` (`EnumInLocalScope`) during parsing, and declaring one inside an `interface` body is disallowed. At top level without a namespace prefix, an enum name must not collide with any known package or package segment (`E0321` `SymbolCollidesWithPackageName`), and duplicate enum symbols emit `E0202` (`DuplicateSymbol`).

Modifier support on `enum` declarations is strictly limited to visibility (`public` or `internal`, defaulting to package-internal visibility when omitted). Besides the parse-time `E0198` check, [Pass 2 Type Hierarchy](../../../compilation/pipeline/binder/type_hierarchy.md) guards AST invariants by emitting `E0278` (`NativeOnNonMethodOrFunction`) if `native` appears and `E0275` (`ModifierNotApplicableToDeclaration`) if `extern` appears. Enumerations cannot be `abstract`, `final`, `static`, `const`, or `weak`, and cannot be instantiated with `new` or used as a class's `extends` target (`E0205` `InvalidBaseClass` in a `class` declaration, and `E0237` `ImplementedTypeMustBeInterface` in an `implements` clause).

During Pass 1, every variant inside an `enum` is registered as a child member of the enum symbol with `is_static: true`, `is_const: true`, and `symbol_type: Type::Enum { symbol_name }`. Duplicate variant names within the same enum emit `E0202` (`DuplicateSymbol`) in Pass 1. In Pass 2, `evaluate_integer_constant` computes each variant's discriminant starting from `0` for the first variant and incrementing via `checked_add(1)` for each subsequent variant without an explicit initializer. Explicit initializers support signed and unsigned integer literals, unary `+`, `-`, and `~`, and binary `+`, `-`, `*`, `/`, `%`, `<<` (shift amount `0..64`), `>>` (shift amount `0..64`), `&`, `|`, and `^` over integer constants. Any non-constant or non-integer expression (such as a string, float, or function call), division or modulo by zero, shift outside `0..64`, or 64-bit signed overflow during auto-increment triggers `E0246` (`EnumExplicitValueNotInteger`). Moreover, Pass 2 tracks all assigned discriminant values in a `seen_values` set and emits `E0245` (`DuplicateEnumVariant`) if two variants resolve to the same integer value, preventing ambiguous runtime equality or `switch` collisions.

> [!IMPORTANT]
> Enum types are strictly nominal: an `enum` value does not implicitly coerce to `int32` or another `enum` type (`E0203` `TypeMismatch`), and `null` cannot be assigned to an enum variable because `Type::Enum::is_reference_type()` is `false`. Variants must be referenced via [Scope Resolution](../../expressions/scope_resolution.md) (`EnumName::Variant`) or nested class qualification (`OuterClass::EnumName::Variant`).

In Pass 3, `switch` statements whose discriminant has type `Type::Enum` perform compile-time exhaustiveness analysis whenever no `default:` clause is present. The type checker collects every `SymbolId` in the enum's `members` list and verifies that every variant appears among the `case` labels; missing even one variant emits `E0322` (`InexhaustiveEnumSwitch`). When all variants are covered (or a `default:` branch exists), Pass 3 also treats the `switch` as exhaustive for definite-assignment tracking of local variables initialized across every branch.

## Ownership, Lowering, and Runtime Behavior

Because `Type::Enum` returns `false` for both `is_reference_type()` and `is_gc_managed_reference_type()`, enum values carry zero heap allocation and zero [ARC](../../../runtime/memory/arc.md) retain/release overhead. Local variables and parameters of enum type reside directly in 64-bit `CallFrame` registers as unboxed 32-bit integer payloads (`Value` model), copied by value on assignment and return without invoking `IncRef` or `DecRef`. Inside heap-allocated class instances, Pass 2 lays out each enum field with a 4-byte field size (`field_size = 4`) and assigns field type tag `5` (matching `Int32` in [`pass2_type_hierarchy.rs`](../../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs)), omitting enum fields from both `reference_field_offsets` and `weak_field_offsets`.

During bytecode emission, [`emitter.rs`](../../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) resolves `EnumName::Variant` against the precomputed `enum_variants` constant map populated from Pass 2's `slot_index` values and emits `OpCode::LoadI32` with `variant_val as i32` directly into the destination register. Consequently, enum variant reads perform zero static-partition loads (`GetStatic`) and zero memory dereferences at runtime. In `switch` statements, enum `case` labels evaluate directly as 32-bit integer comparisons against the loaded variant discriminant, and for library builds, [API Export](../../../compilation/pipeline/emitter/api_export.md) serializes `EnumDeclaration` definitions and variant values into `.slxast` headers so downstream packages resolve variant constants at compile time.

## Verified Examples and Anti-Patterns

The valid example below declares both auto-numbered and explicitly valued enumerations—at file top level and nested inside a class—and exercises exhaustive `switch` branching without a `default:` fallback.

```solix
package app.enum_demo;

import solix.io.Console;

public enum HttpStatus {
    Ok = 200,
    Created = 201,
    Accepted,
    BadRequest = 400,
    NotFound = 404
}

public class Workflow {
    public enum Stage {
        Pending,
        Active,
        Completed
    }

    public static string describe_stage(Workflow::Stage current_stage) {
        switch (current_stage) {
            case Workflow::Stage::Pending:
                return "pending";
            case Workflow::Stage::Active:
                return "active";
            case Workflow::Stage::Completed:
                return "completed";
        }
    }
}

public class Main {
    public static int32 main() {
        HttpStatus response_status = HttpStatus::Accepted;
        if (response_status == HttpStatus::Accepted) {
            Console::println(Workflow::describe_stage(Workflow::Stage::Active));
        }
        return 0;
    }
}
```

The anti-pattern below demonstrates invalid `enum` declarations and usages: empty variant lists (`E0191`), non-integer explicit values (`E0246`), duplicate numeric discriminants (`E0245`), disallowed modifiers (`E0198`), local-scope enum definitions (`E0115`), and non-exhaustive `switch` statements lacking a `default:` branch (`E0322`).

```solix
// Anti-Pattern: empty enums, invalid discriminants, and inexhaustive switch
package app.enum_invalid;

// public enum EmptyEnum {}                          // E0191: EmptyEnumDeclaration
// public static enum StaticEnum { First }          // E0198: InvalidEnumModifier

public enum Priority {
    Low = 1,
    Medium = 1,                                     // E0245: DuplicateEnumVariant (1 already used)
    // High = "urgent"                              // E0246: EnumExplicitValueNotInteger
    Critical = 2
}

public class Main {
    public static int32 main() {
        // enum LocalMode { Fast, Safe }            // E0115: EnumInLocalScope
        Priority level = Priority::Low;
        // switch (level) {                         // E0322: InexhaustiveEnumSwitch (Critical missing)
        //     case Priority::Low:
        //         return 1;
        //     case Priority::Medium:
        //         return 2;
        // }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Categorizes `enum` among Solix's nominal type declarations.
- [Static Type System](../../types.md) — Defines how `Type::Enum` behaves as a nominal non-reference value type.
- [Modifiers Index](../../modifiers/README.md) — Specifies `public` and `internal` visibility modifiers permitted on `enum` declarations.
- [Scope Resolution](../../expressions/scope_resolution.md) — Details `::` lookup semantics for `EnumName::Variant` and nested `ClassName::EnumName::Variant`.
- [Switch Statement](../control_flow/switch.md) — Specifies constant `case` matching and compile-time `E0322` exhaustiveness checking.
- [Symbol Discovery Pass](../../../compilation/pipeline/binder/symbol_discovery.md) — Explains registration of enum types and `static const` variant symbols.
- [Type Hierarchy Pass](../../../compilation/pipeline/binder/type_hierarchy.md) — Details constant folding (`E0246`), duplicate discriminant detection (`E0245`), and 4-byte field sizing.

### Used By / Referenced From
- [Declarations Index](README.md) — Indexes `enum` as a top-level and nested class member declaration.
- [Statements Index](../README.md) — Organizes `enum` within the top-level declaration statement hierarchy.
- [Switch Statement](../control_flow/switch.md) — Relies on enum variant definitions for exhaustive constant case analysis (`E0322`).
- [Scope Resolution](../../expressions/scope_resolution.md) — Resolves `EnumName::Variant` expressions directly against registered enum members.
