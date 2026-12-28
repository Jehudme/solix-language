# Language Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../../crates/solix-common/src/tokens.rs), [`crates/solix-common/src/types.rs`](../../../crates/solix-common/src/types.rs), [`crates/solix-compilation/src/phases/lexing/lexer.rs`](../../../crates/solix-compilation/src/phases/lexing/lexer.rs), [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../crates/solix-compilation/src/phases/parser/parser.rs), [`crates/solix-compilation/src/phases/binder/type_resolver.rs`](../../../crates/solix-compilation/src/phases/binder/type_resolver.rs) |
| **Last Verified** | `2026-12-24` |

## Summary

The `docs/spec/language/` hierarchy defines the complete user-facing normative specification of the Solix programming language, spanning character-level lexical tokens, the static nominal and structural type system, all `16` built-in primitive types, `14` orthogonal declaration and member modifiers, top-level and local statement forms, and `21` value-producing expressions. For a high-level architectural narrative tying these language constructs to compilation and VM execution, consult the [Language Architecture](../../architecture/language.md) monograph.

Solix designs its surface grammar around explicit compilation-unit boundaries, unambiguous operator separation, and deterministic memory lifetimes. Every `.slx` source file declares an optional `package` namespace, ordered `import` and `extern import` directives, and explicit type or package-level declarations without bare top-level statements. Namespace-qualified type paths, static members, and enum variants always use `::`, whereas instance fields, properties, and method calls use `.`. Heap-allocated object references are managed deterministically by Automatic Reference Counting (ARC) paired with `weak` non-owning fields and parameterless `~ClassName()` destructors, while numeric, boolean, and character scalars remain non-nullable value types copied by value.

> [!NOTE]
> **Compiler & Runtime Lowering:** Every specification in `docs/spec/language/` defines strictly the observable Solix language contract (grammar, static typing, evaluation order, diagnostics, and ARC lifetime guarantees). For compiler front-end passes, AST lowering, monomorphization, and bytecode generation, see the [Compilation Pipeline Index](../compilation/pipeline/README.md); for register value encoding, vtable dispatch, ARC heap management, and VM traps, see the [Runtime Specification Index](../runtime/README.md).

> [!TIP]
> Readers learning Solix idioms before consulting formal contracts can start with the [Hello World Tutorial](../../guide/02_hello_world.md) and [Variables & Types Guide](../../guide/05_variables_and_types.md).

> [!NOTE]
> **Audience Boundary:** Language specifications govern surface syntax, typing, and runtime-observable semantics. `Source Scope` metadata links and compiler/VM lowering details (such as bytecode opcodes or pass order) are non-normative implementation notes; formal internals live in [Compilation Specs](../compilation/README.md) and [Runtime Specs](../runtime/README.md).

## Language Categories

| Category | Scope | Entrypoint |
| :--- | :--- | :--- |
| **Lexical Grammar** | UTF-8 BOM handling, whitespace, comments, ASCII identifiers, `58` reserved keywords, contextual identifiers, numeric/char/string literals, operators, delimiters, and `E0000`–`E0018` / `E0150`–`E0153` diagnostics | [lexical.md](lexical.md) |
| **Static Type System** | EBNF type annotations, `::` vs `.` path rules, value vs ARC reference categories, subtyping, variance, lossless widening chains, binary promotion, and contextual literal narrowing | [types.md](types.md) |
| **Primitives** | All `16` built-in primitive types (`int8`..`int64`, `uint8`..`uint64`, `float32`, `float64`, `bool`, `char`, `string`, `tuple`, `void`, `array`) | [primitives/README.md](primitives/README.md) |
| **Modifiers** | All `14` orthogonal visibility, storage, ARC ownership, polymorphic dispatch, inlining, and FFI qualifiers plus pairwise compatibility matrix | [modifiers/README.md](modifiers/README.md) |
| **Statements** | Expression statements, `14` top-level/member/local declaration forms, and `16` structured control-flow statements | [statements/README.md](statements/README.md) |
| **Expressions** | `15`-tier operator precedence table, primary expressions, casts, `instanceof`, `sizeof`, `default`, member/static calls, arrays, function pointers, and lambdas | [expressions/README.md](expressions/README.md) |
| **Attributes** | Declarative `@Attr(...)` metadata annotations, generic templates & marker bounds, meta-attributes (`@Retention`, `@Target`, `@Repeatable`, `@Requires<T>`, `@ConflictsWith<T>`), built-in hints/diagnostics, constant validation (`E0340`–`E0353`), and runtime reflection queries | [attributes/README.md](attributes/README.md) |
| **Built-in Prelude Types** | Non-attribute `solix.core` built-in classes & enums: `Thread`, `Atomic<T>`, `Mutex<T>`, lock guards, `ConditionVariable`, `Exception` hierarchy, and generic marker bounds | [builtins/README.md](builtins/README.md) |

---

## References

### Uses / Redirects To
- [Lexical Grammar](lexical.md): Specifies the UTF-8 character stream, comments, identifiers, keyword table, literal forms, operators, and lexical diagnostics.
- [Static Type System](types.md): Specifies type annotation syntax, nominal and structural type categories, subtyping, variance, widening, and coercions.
- [Primitives Index](primitives/README.md): Indexes all 16 built-in scalar value, unit, and heap reference primitive types.
- [Modifiers Index](modifiers/README.md): Indexes all 14 orthogonal visibility, storage, ownership, dispatch, inlining, and FFI modifiers.
- [Statements Index](statements/README.md): Indexes expression statements, declaration forms, and structured control-flow statements.
- [Expressions Index](expressions/README.md): Indexes all 21 value-producing expression forms and the 15-tier operator precedence ladder.
- [Attributes](attributes/README.md): Specifies declarative `@Attr(...)` annotations, `solix.core.Attribute`, generics, meta-attributes, built-ins, validation errors, and retention semantics.
- [Built-in Prelude Types](builtins/README.md): Specifies all non-attribute `solix.core` built-in classes and enums (`Thread`, `Atomic<T>`, `Mutex<T>`, exceptions, and marker bounds).
- [Language Architecture](../../architecture/language.md): Provides the end-to-end architectural treatise connecting the language surface to compiler phases and VM execution.
- [Compilation Pipeline Index](../compilation/pipeline/README.md): Documents lexing, parsing, semantic binding, optimization, and bytecode emission internals.
- [Runtime Specification Index](../runtime/README.md): Documents VM execution, ISA opcodes, ARC heap management, unwinding, and runtime traps.

### Used By / Referenced From
- [Language Architecture](../../architecture/language.md): Delegates formal per-construct syntax, modifier matrices, and type rules to this specification hierarchy.
- [Specifications Hub](../README.md): Links the language domain alongside compilation, runtime, toolchain, standard library, and CI/CD specifications.
- [Lexical Grammar](lexical.md): Belongs to this category as the foundational terminal-token specification.
- [Static Type System](types.md): Belongs to this category as the foundational static typing specification.
- [Primitives Index](primitives/README.md): Serves as a child category under this language specification index.
- [Modifiers Index](modifiers/README.md): Serves as a child category under this language specification index.
- [Statements Index](statements/README.md): Serves as a child category under this language specification index.
- [Expressions Index](expressions/README.md): Serves as a child category under this language specification index.
- [Attributes](attributes/README.md): Belongs to this category as the normative attribute annotation specification.
