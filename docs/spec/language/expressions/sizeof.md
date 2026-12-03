# Sizeof Expression (`sizeof(Type)`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/expressions.rs`](../../../../crates/solix-compilation/src/phases/parser/statements/expressions.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), [`crates/solix-compilation/src/phases/emitter/emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `sizeof(Type)` introspection expression yields a compile-time `int32` constant representing the byte storage size of a primitive scalar, object handle, or class instance layout, modeled in the AST as `Expression::Sizeof { span, target_type }`. Unlike runtime reflection queries, `sizeof(Type)` accepts strictly a compile-time type annotation—never a value expression—and collapses completely to a single immediate integer load during bytecode emission, enabling constant buffer sizing, FFI struct stride calculations, and `const` layout metadata without runtime overhead.

In [`parse_primary`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), the `sizeof` keyword (`TokenKind::KeywordSizeof`) initiates primary expression parsing, requiring parenthesized type syntax parsed by `parse_type_annotation()`. During semantic analysis in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), Pass 3 resolves `target_type` against primitive keywords and the project `SymbolTable`, records the resolved type for the emitter, emits `E0201` (`UndefinedSymbol`) if the named type does not exist, and assigns the expression the result type `int32`.

> [!NOTE]
> For user-defined classes, `sizeof(ClassName)` reports `ClassLayout::instance_size_bytes`—the aligned payload byte footprint of the class's instance fields—whereas for reference handles such as `string`, arrays, tuples, and interfaces it reports the `8`-byte slot size.

During bytecode emission in [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), `Expression::Sizeof` performs zero memory inspection and zero allocation: `resolve_type_byte_size()` resolves the exact byte count at compile time and emits a single `OpCode::LoadI32` instruction into the destination register, incurring no Automatic Reference Counting (ARC) barriers or runtime traps.

## Syntax and Lexical Grammar

`sizeof` is a primary expression that requires parentheses around a valid `type_annotation`; parentless `sizeof int32` or value-operand `sizeof(variable_name)` forms are rejected syntactically when parsing the type argument.

```ebnf
sizeof_expr ::= "sizeof" "(" type_annotation ")" ;
```

In [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), matching `TokenKind::KeywordSizeof` checks immediately for `(` (`TokenKind::PunctuationOpenParen`), emitting `E0160` (`ExpectedOpenParen`) if omitted. It then delegates to `parse_type_annotation()`, which accepts primitive keywords, `::`-qualified class/enum/interface paths (`E0157` `DotNotAllowedInTypePath` if `.` is used), generic specializations (`Box<int32>`), tuple annotations, function-pointer signatures (`RetType(*)(ParamType)`), and trailing `[]` array brackets; passing a literal or non-type token raises `E0105` (`ExpectedTypeName`). Finally, `consume_close_paren()` enforces the closing `)` delimiter (`E0104` `ExpectedClosingDelimiter` in [Parser Errors](../../compilation/diagnostics/parser_errors.md)).

## Contextual Rules, Modifiers, and Type Semantics

Pass 3 in [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs) evaluates `Expression::Sizeof` by calling `resolve_type_annotation()` on `target_type`. If the resolved type is `Type::Error` or `Type::Unresolved(_)`, Pass 3 performs a fallback lookup of the raw type lexeme in `SymbolTable::resolve_symbol()`. If a symbol is found, its type is recorded in `node_types` for `target_type.span()`; otherwise Pass 3 emits `E0201` (`UndefinedSymbol`) in [Binder Errors](../../compilation/diagnostics/binder_errors.md). The expression itself always evaluates to `Type::Primitive(PrimitiveKind::Int32)`, which widens implicitly to `int64` or `float64` in typed contexts according to [Static Type System](../types.md) rules.

Because `is_constant_expression()` returns `true` for `Expression::Sizeof`, `sizeof(Type)` is legal inside [`const`](../modifiers/const.md) local variable and [`const` class field](../statements/declarations/field.md) initializers (for example `public const int32 HEADER_BYTES = sizeof(int64);`). It is valid across static methods, instance methods, constructors, destructors, lambdas, and generic declarations. However, because `sizeof` has no side effects, `is_valid_statement_expression()` returns `false`, causing a bare `sizeof(int32);` statement to fail Pass 3 with `E0324` (`InvalidExpressionStatement`).

> [!IMPORTANT]
> When `sizeof(ItemType)` appears inside a generic class or generic method, `parse_type_annotation()` parses `ItemType` as a named type and `emitter.rs` resolves the concrete monomorphized argument from the enclosing specialized class or function symbol before emitting `LoadI32`.

Notice that because `sizeof(variable_name)` parses `variable_name` as `TypeAnnotation::Named`, supplying a local variable name instead of a type name causes Pass 3 to look up `variable_name` as a type; if it resolves to a local variable rather than a class/enum/primitive, or does not exist in scope, semantic resolution fails or misinterprets it as an unknown symbol (`E0201`). Always pass an explicit type name or generic type parameter to `sizeof(...)`.

## Ownership, Lowering, and Runtime Behavior

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), lowering `Expression::Sizeof` consults `node_types` at `target_type.span()`. If the semantic type is `Type::Class { symbol_name, .. }`, the emitter extracts the short class name and invokes `resolve_type_byte_size()`, which returns `ClassLayout::instance_size_bytes` when the class appears in `class_layouts` (and `8` otherwise). For non-class types, `resolve_type_byte_size()` inspects the resolved type lexeme (substituting monomorphized generic arguments when inside a specialized generic class or method): `int8`, `uint8`, `bool`, and `char` resolve to `1` byte; `int16` and `uint16` resolve to `2` bytes; `int32`, `uint32`, and `float32` resolve to `4` bytes; `int64`, `uint64`, and `float64` resolve to `8` bytes; and any other unmapped reference handle type defaults to `8` bytes.

The emitter emits a single `Instruction::format_b_signed(OpCode::LoadI32, 0, dst, byte_size as i32)` directly into the target register `dst`. Because the result is an unboxed `Value::I32` scalar in the active [Call Frame](../../runtime/execution/call_frames.md), `sizeof` executes in one VM instruction with zero [Virtual Heap](../../runtime/memory/virtual_heap.md) allocation, zero ARC `IncRef`/`DecRef` instrumentation, and no runtime trap conditions. In class layouts built by [Object Model Translation](../../compilation/pipeline/emitter/object_model.md), `instance_size_bytes` reflects field packing and alignment computed during Pass 2 (`ClassLayout`).

## Verified Examples and Anti-Patterns

The valid program below inspects primitive byte widths, `const` sizing via `sizeof`, user-defined class payload sizing, and array handle sizing inside `Main`.

```solix
package app.sizeof_demo;

import solix.io.Console;

public class PacketHeader {
    public int64 sequence_id;
    public int32 flags;
    public uint8 version;
}

public class Main {
    public static const int32 WORD_BYTES = sizeof(int64);

    public static int32 main() {
        const int32 byte_width = sizeof(uint8);
        int32 int_width = sizeof(int32);
        int32 float_width = sizeof(float64);
        int32 header_bytes = sizeof(PacketHeader);
        int32 array_handle_bytes = sizeof(int32[]);

        Console::println(Main::WORD_BYTES + byte_width + int_width + float_width);
        Console::println(header_bytes + array_handle_bytes);
        return 0;
    }
}
```

The anti-pattern below shows three common errors: omitting parentheses around the type (`E0160`), supplying a literal or non-type token (`E0105`), passing an undefined type identifier (`E0201`), and evaluating `sizeof` as a standalone statement (`E0324`).

```solix
// Anti-Pattern: missing parens, expression operand, undefined type, and bare statement
package app.sizeof_invalid;

public class Main {
    public static int32 main() {
        // int32 missing_parens = sizeof int32;      // E0160: ExpectedOpenParen
        // int32 literal_arg = sizeof(42);           // E0105: ExpectedTypeName
        int32 missing_type = sizeof(NoSuchRecord);   // E0201: UndefinedSymbol
        sizeof(int64);                               // E0324: InvalidExpressionStatement
        return missing_type;
    }
}
```

Every invalid usage fails statically during parsing or Pass 3 type checking without emitting bytecode.

---

## References

### Uses / Redirects To
- [Static Type System](../types.md) — Defines `type_annotation` syntax and `PrimitiveKind::byte_size()` widths.
- [`const` Modifier](../modifiers/const.md) — Explains why `sizeof(Type)` is permitted in constant field and variable initializers.
- [Binder Type Checking](../../compilation/pipeline/binder/type_checking.md) — Details Pass 3 type resolution and `E0201`/`E0324` validation.
- [Object Model Translation](../../compilation/pipeline/emitter/object_model.md) — Documents `ClassLayout::instance_size_bytes` computation and field alignment.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Explains compile-time constant folding into `OpCode::LoadI32`.

### Used By / Referenced From
- [Expressions Index](README.md) — Parent catalog of all expression forms in Solix.
- [Expression Statement](../statements/expression_statement.md) — Explains why bare `sizeof(Type);` is rejected (`E0324`).
- [Runtime ISA](../../runtime/execution/isa.md) — Specifies `OpCode::LoadI32` emitted for `sizeof(Type)`.
