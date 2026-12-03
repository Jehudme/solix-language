# Language Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../../crates/solix-common/src/tokens.rs), [`crates/solix-common/src/types.rs`](../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The `docs/spec/language/` hierarchy defines the complete normative surface specification of the Solix programming language, spanning character-level lexical tokens, the static nominal and structural type system, all `16` built-in primitive types, `14` orthogonal declaration and member modifiers, top-level and local statement forms, and `21` value-producing expressions. Together, these specifications form the authoritative source-level contract consumed by the compiler front-end in [`crates/solix-compilation`](../../../crates/solix-compilation/src/pipeline.rs) and the canonical shared data models in [`crates/solix-common`](../../../crates/solix-common/src/lib.rs). For a high-level architectural narrative tying these components together from end to end, consult the [Language Architecture](../../architecture/language.md) monograph.

Solix models its surface grammar around explicit compilation-unit boundaries, unambiguous operator syntax, and deterministic memory lifetimes rather than implicit scripting conventions or unconstrained dynamic dispatch. Every `.slx` source file declares an optional `package` namespace, ordered `import` and `extern import` directives, and explicit type or package-level declarations without bare top-level statements. Across the entire syntax tree, namespace-qualified type paths, static members, and enum variants use the scope-resolution operator `::`, whereas instance fields, properties, and method calls use `.`. Object references are deterministically managed by Automatic Reference Counting (ARC) paired with `weak` back-reference fields and parameterless `~ClassName()` destructors, while numeric scalars remain unboxed 64-bit register values that can never hold `null`.

Each category in this directory maps cleanly onto successive stages of the [Compilation Architecture](../../architecture/compilation.md) and lowers deterministically into the [Runtime VM Architecture](../../architecture/runtime.md). Byte-level scanning in the [Lexical Grammar](lexical.md) yields zero-copy `Span`-indexed [`Token`](../../../crates/solix-common/src/tokens.rs) streams consumed by the recursive-descent parser to build `ProgramAst` nodes and [`TypeAnnotation`](../../../crates/solix-compilation/src/phases/parser/statements/types.rs) trees. Subsequent binder passes resolve symbols against package scopes, compute single-inheritance vtable and interface-itable [`ClassLayout`](../compilation/pipeline/binder/layout.md) offsets, enforce strict [Static Type System](types.md) widening and subtyping rules, monomorphize generic blueprints, insert lexical ARC `IncRef`/`DecRef` barriers, and emit register bytecode executed over tagged `Value` registers and the `VirtualHeap`.

> [!IMPORTANT]
> Every leaf specification beneath `docs/spec/language/` documents a single syntactic or semantic subject in depth, providing verified EBNF productions, contextual validity and modifier-interaction rules, ownership and bytecode lowering semantics, exact diagnostic codes (`E0000`–`E0328`), and runnable `GL-0011`-compliant `.slx` examples paired with failing counter-examples.

> [!NOTE]
> Readers learning Solix idioms before consulting formal compiler contracts can start with the [Hello World Tutorial](../../guide/03_hello_world.md) and [Variables & Types Guide](../../guide/04_variables_and_types.md), while compiler contributors implementing front-end passes should follow the inline links from each language specification into the [Compiler Pipeline Index](../compilation/pipeline/README.md).

## Language Categories

| Category | Scope | Entrypoint |
| :--- | :--- | :--- |
| **Lexical Grammar** | UTF-8 BOM handling, whitespace, comments, ASCII identifiers, `58` reserved keywords, contextual identifiers, numeric/char/string literals, operators, delimiters, and `E0000`–`E0018` / `E0150`–`E0153` diagnostics | [lexical.md](lexical.md) |
| **Static Type System** | EBNF type annotations, `::` vs `.` path rules, value vs ARC reference categories, subtyping, variance, lossless widening chains, contextual literal narrowing, and `Type` resolution | [types.md](types.md) |
| **Primitives** | All `16` built-in primitive types (`int8`..`int64`, `uint8`..`uint64`, `float32`, `float64`, `bool`, `char`, `string`, `tuple`, `void`, `array`) | [primitives/README.md](primitives/README.md) |
| **Modifiers** | All `14` orthogonal visibility, storage, ARC ownership, polymorphic dispatch, inline, and FFI qualifiers | [modifiers/README.md](modifiers/README.md) |
| **Statements** | Expression statements, `14` top-level/member/local declaration forms, and `16` structured control-flow statements | [statements/README.md](statements/README.md) |
| **Expressions** | Operator precedence, primary expressions, casts, `instanceof`, `sizeof`, `default`, member/static calls, arrays, function pointers, and lambdas | [expressions/README.md](expressions/README.md) |

---

## References

### Uses / Redirects To
- [Lexical Grammar](lexical.md) — Specifies the UTF-8 character stream, comments, identifiers, keyword table, literal forms, operators, and lexical diagnostics.
- [Static Type System](types.md) — Specifies type annotation syntax, nominal and structural type categories, subtyping, variance, coercions, and runtime lowering.
- [Primitives Index](primitives/README.md) — Indexes all 16 built-in scalar value, unit, and heap reference primitive types.
- [Modifiers Index](modifiers/README.md) — Indexes all 14 orthogonal visibility, storage, ownership, dispatch, inlining, and FFI modifiers.
- [Statements Index](statements/README.md) — Indexes expression statements, declaration forms, and structured control-flow statements.
- [Expressions Index](expressions/README.md) — Indexes all 21 value-producing expression forms and operator precedence rules.
- [Language Architecture](../../architecture/language.md) — Provides the end-to-end architectural treatise connecting the language surface to compiler phases and VM execution.

### Used By / Referenced From
- [Language Architecture](../../architecture/language.md) — Delegates formal per-construct syntax, modifier matrices, and type rules to this specification hierarchy.
- [Specifications Hub](../README.md) — Links the language domain alongside compilation, runtime, toolchain, standard library, and CI/CD specifications.
- [Lexical Grammar](lexical.md) — Belongs to this category as the foundational terminal-token specification.
- [Static Type System](types.md) — Belongs to this category as the foundational static typing specification.
- [Primitives Index](primitives/README.md) — Serves as a child category under this language specification index.
- [Modifiers Index](modifiers/README.md) — Serves as a child category under this language specification index.
- [Statements Index](statements/README.md) — Serves as a child category under this language specification index.
- [Expressions Index](expressions/README.md) — Serves as a child category under this language specification index.
