# Primitive Type: `string`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs), [`crates/solix-runtime/src/native/builtins.rs`](../../../../crates/solix-runtime/src/native/builtins.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `string` built-in type represents an immutable, heap-allocated UTF-8 byte sequence in Solix. Although users write `string` alongside primitive keywords in declarations, parameters, and return types, [`resolve_type_annotation`](../../compilation/pipeline/binder/type_resolver.md) resolves `"string"` (as well as `"std.string"` and `"std::string"`) into `Type::Class { symbol_name: "std.string", type_arguments: [] }`, making `string` a nullable reference type (`Type::is_reference_type() == true`) rather than an immediate register scalar.

This hybrid representation lets Solix treat `string` uniformly with reference types for `null` assignability, function signatures, and `8`-byte field slots while giving it dedicated compiler and VM fast paths. Literal strings (`"..."`) are scanned on a single line by [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), decoded for escapes by [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs), deduplicated into the module constant pool, and loaded into the VM heap as immortal `BlockTag::String` allocations (`ref_count == MAX_REF_COUNT`).

> [!IMPORTANT]
> Unlike `class` instances, arrays, tuples, and closures, `string` returns `false` from `Type::is_gc_managed_reference_type()` in [`crates/solix-common/src/types.rs`](../../../../crates/solix-common/src/types.rs). Because `BlockTag::String` buffers contain raw UTF-8 bytes with zero outgoing object pointers, they never enter `ClassLayout::reference_field_offsets`, cannot form reference cycles, and require no cycle-collector scanning.

At the language level, `string` provides built-in `.length` byte-length inspection, bounds-checked read-only subscripting (`text[index]`) returning [`char`](char.md), value-based equality (`==` and `!=`), `switch` case matching over string literals, `+` concatenation against arbitrary operands via `__builtin_str_concat`, and seamless interoperability with the full object-oriented [`solix::core::String`](../../solixlib/core/string.md) class in the standard library.

## Syntax and Lexical Grammar

```ebnf
string_type_spec ::= "string" ;
string_literal   ::= '"' { escape_sequence | non_newline_string_char } '"' ;
escape_sequence  ::= "\\" ( "n" | "t" | "r" | "\\" | "'" | '"' | "0"
                          | "x" HEX_DIGIT HEX_DIGIT
                          | "u" "{" HEX_DIGIT { HEX_DIGIT } "}" ) ;
```

Unlike the 14 primitive type keywords in [`tokens.rs`](../../../../crates/solix-common/src/tokens.rs), `string` is lexed as `TokenKind::Identifier` and mapped to `std.string` during AST type resolution in [`type_resolver.rs`](../../../../crates/solix-compilation/src/phases/binder/type_resolver.rs). String literals (`"..."`), however, have their own terminal token `TokenKind::String`. In `handle_string()` inside [`lexer.rs`](../../../../crates/solix-compilation/src/phases/lexing/lexer.rs), the scanner requires a closing `"` on the same source line; hitting `\n`, `\r`, or EOF before closing emits `E0011` (`UnterminatedStringLiteral`) in [Lexer Errors](../../compilation/diagnostics/lexer_errors.md).

During parsing, `parse_string_literal()` in [`parser.rs`](../../../../crates/solix-compilation/src/phases/parser/parser.rs) walks the quoted slice and calls `decode_escape_sequence()` for every `\`. Valid escapes are `\n`, `\t`, `\r`, `\\`, `\'`, `\"`, `\0`, `\xHH` (two hex digits), and `\u{...}` (`1` to `6` hex digits forming a valid Unicode scalar value). Any invalid or truncated escape records `E0151` (`InvalidEscapeSequence`) and substitutes `'\0'` so parsing can continue. As a type annotation, `string` composes freely into `string[]`, `string[][]`, `(string, int32)`, and `string(*)(int32)`.

> [!NOTE]
> Use primitive `string` for lightweight immutable text values, `+` concatenation, `.length` queries, and `switch` branching; import [`solix::core::String`](../../solixlib/core/string.md) when you need rich methods such as `trim()`, `substring()`, `split()`, `contains()`, or `IStringable`/`IComparable` interface conformance.

## Contextual Rules, Modifiers, and Type Semantics

Because `string` lowers to `Type::Class { symbol_name: "std.string" }`, it is valid everywhere reference types are accepted: local variables, parameters, return types, class fields, `const` constants, `extern` and `native` FFI bindings, generic arguments (`List<string>`), and exception assertion messages (`assert cond, "message";`). Because `Type::Null.is_assignable_to` succeeds for any `is_reference_type() == true` target, `string` variables and fields may hold `null`, and `string` values can be compared to `null` with `==` or `!=`.

Modifier behavior reflects `string`'s reference status. A `const string` field or local variable requires a constant initializer (`E0287` otherwise) and rejects reassignment (`E0210` / `E0253`). Class fields of type `string` accept visibility modifiers and `static`; furthermore, because `is_reference_type()` is `true` for `std.string`, [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) permits `weak string` fields at the type check (storing the offset in `weak_field_offsets`), though `string` values cannot themselves create ownership cycles. Local `string` variables reject visibility modifiers (`E0117`).

In [`pass3_type_checking.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass3_type_checking.rs), `+` is overloaded specially for `string`: whenever either the left or right operand has type `std.string` (or `string`), `left + right` type-checks as `std.string` regardless of whether the companion operand is another `string`, a numeric scalar, a `bool`, a `char`, or an object. All other arithmetic (`-`, `*`, `/`, `%`) and bitwise (`&`, `|`, `^`, `<<`, `>>`, `~`) operators reject `string` (`E0203` or `E0288`), and relational ordering operators (`<`, `<=`, `>`, `>=`) emit `E0248` (`BinaryOperatorTypeMismatch`) unless acting on a class that overloads those operators.

Two built-in member/subscript operations apply directly to `string`: `text.length` resolves to `int32` (using `::` instead of `.` triggers `E0227` `InstanceAccessViaScopeResolution`), and `text[index]` requires an integer index (`E0203` otherwise) and resolves to `char`. Note that `string` is immutable: `text` characters cannot be mutated through `text[index] = 'X'` at runtime, and `assert` requires its optional second argument to be `string` or `solix::core::String`, emitting `E0317` (`AssertMessageNotString`) otherwise. In [`switch`](../statements/control_flow/switch.md) statements, `string` discriminants bypass the class `operator ==` requirement (`E0292`) and compare `case` strings by UTF-8 content via `OpCode::EqString`.

## Ownership, Lowering, and Runtime Behavior

At the semantic and layout boundary, `string` exhibits a deliberate split between reference identity and non-GC byte storage. In [`pass2_type_hierarchy.rs`](../../../../crates/solix-compilation/src/phases/binder/passes/pass2_type_hierarchy.rs) and [`monomorphizer.rs`](../../../../crates/solix-compilation/src/phases/binder/monomorphizer.rs), a `string` field occupies `8` bytes (`Value::Ref` / `Value::Null` slot) with field type tag `13` (`"string"` in [`object_model.rs`](../../compilation/pipeline/emitter/object_model.md)), yet `is_gc_managed_reference_type()` returns `false` so `string` fields are omitted from `ClassLayout::reference_field_offsets` and skipped by the Bacon & Rajan [Cycle Collector](../../runtime/memory/cycle_collector.md).

In [`emitter.rs`](../../../../crates/solix-compilation/src/phases/emitter/emitter.rs), string literals are interned via `self.pool.add_string` into the binary's [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) and loaded with `OpCode::LoadConst`. When [`engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs) initializes a VM instance, every `ConstantPoolValue::String` is allocated once on the [Virtual Heap](../../runtime/memory/virtual_heap.md) with `BlockTag::String`, populated with raw UTF-8 bytes, and marked immortal by setting `header.ref_count = MAX_REF_COUNT` (`0x03FF_FFFF`). Calls to `inc_ref` and `dec_ref` in [`arc.rs`](../../../../crates/solix-runtime/src/memory/arc.rs) treat `MAX_REF_COUNT` as a permanent no-op, ensuring string literals never suffer deallocation churn.

Dynamic strings produced at runtime—such as `left + right` lowered to `CallSymbol` of `__builtin_str_concat` in [`builtins.rs`](../../../../crates/solix-runtime/src/native/builtins.rs) or FFI strings created by `solix_vm_alloc_string`—are allocated on `VirtualHeap` as mutable-free `BlockTag::String` blocks with normal ARC reference counts (`ref_count >= 1`). String equality (`==`, `!=`) lowers to `OpCode::EqString` and `OpCode::NeqString` in [`fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), which fast-path pointer identity (`addr_left == addr_right`) and `null` checks before comparing heap UTF-8 byte slices (`compare_heap_strings`). Calling `.length` emits `OpCode::ArrayLength`, reading `header.size` in O(1) time (or trapping with `R0005` `NullReferenceAccess` if `null`), and `text[index]` emits `OpCode::GetArray`, dispatching to `execute_get_array_special` on `BlockTag::String` to return the indexed byte as `Value::I32` or trap with `R0004` `IndexOutOfBounds` when `index < 0 || index >= header.size`.

> [!WARNING]
> Because `text.length` and `text[index]` operate on the `BlockTag::String` payload header size and byte array, they measure and index raw UTF-8 bytes rather than multi-byte Unicode code points; use [`solix::core::String`](../../solixlib/core/string.md) helpers when full text manipulation is needed.

## Verified Examples and Anti-Patterns

The valid example below demonstrates string literals, escape sequences, `null` handling, `+` concatenation with mixed types, `.length`, `char` indexing, content equality (`==`), `switch` dispatch, and `assert` diagnostics inside `Main`.

```solix
package app.prim_string;

import solix.io.Console;

public class Main {
    private static const string GREETING_PREFIX = "Solix";

    public static string format_badge(string label, int32 version_code) {
        if (label == null) {
            return "unknown:" + version_code;
        }
        return label + "-v" + version_code;
    }

    public static int32 main() {
        string title = Main::GREETING_PREFIX + "\tRuntime";
        string badge = Main::format_badge("core", 3);
        char initial_byte = badge[0];

        assert title.length > 0, "title must not be empty";

        switch (badge) {
            case "core-v3":
                Console::println(title, initial_byte == 'c');
                return 0;
            default:
                return 1;
        }
    }
}
```

Unclosed multi-line string literals, invalid escape sequences, relational ordering comparisons (`<`), non-integer subscripts, and non-string `assert` messages trigger compile-time errors across lexing, parsing, and semantic binding.

```solix
// Anti-Pattern: invalid escape, relational comparison, bad index, and non-string assert
package app.prim_string_invalid;

public class BrokenStrings {
    public static int32 main() {
        string bad_escape = "hello\q";      // E0151: InvalidEscapeSequence
        bool ordered = "alpha" < "beta";    // E0248: BinaryOperatorTypeMismatch
        string sample = "solix";
        char bad_idx = sample["0"];         // E0203: TypeMismatch (index must be integer)
        assert true, 404;                   // E0317: AssertMessageNotString
        return 0;
    }
}
```

In addition to the diagnostics shown above (`E0151`, `E0248`, `E0203`, `E0317`), forgetting the closing quote before a newline triggers `E0011` (`UnterminatedStringLiteral`) in the lexer, and dereferencing a `null` string via `.length` or `[0]` at runtime traps with `R0005` (`NullReferenceAccess`) in [Runtime Traps](../../runtime/errors/runtime_traps.md).

---

## References

### Uses / Redirects To
- [Primitives Index](README.md) — Indexes `string` alongside value scalars and reference aggregates.
- [Static Type System](../types.md) — Explains `std.string` normalization and reference assignability.
- [Lexical Grammar](../lexical.md) — Defines string literal token boundaries and escape sequences.
- [Char Primitive](char.md) — Specifies the `char` element type returned by `string[index]`.
- [Solixlib String](../../solixlib/core/string.md) — Documents the `solix::core::String` standard library class and methods.
- [Constant Pool](../../compilation/pipeline/emitter/constant_pool.md) — Details string literal interning in compiled `.slxb` modules.
- [Runtime Value Model](../../runtime/execution/value_model.md) — Describes `Value::Ref` pointers to immortal and dynamic `BlockTag::String` blocks.
- [Runtime Builtins](../../runtime/execution/builtins.md) — Covers `__builtin_str_concat` and `print`/`println` string formatting.

### Used By / Referenced From
- [Primitives Index](README.md) — Summarizes `string` as an immutable UTF-8 heap reference primitive.
- [Static Type System](../types.md) — References `string` as a built-in reference type.
- [Literal Expression](../expressions/literal.md) — Covers `LiteralValue::String` parsing and constant pool lowering.
- [Array & String Indexing](../expressions/array_access.md) — Documents `text[index]` bounds-checked byte indexing.
- [Assertion Statement](../statements/control_flow/assertion.md) — Requires `string` or `solix::core::String` for diagnostic messages (`E0317`).
- [Solixlib String](../../solixlib/core/string.md) — Wraps a `public string data;` backing reference.
