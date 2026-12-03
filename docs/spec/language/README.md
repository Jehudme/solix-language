# Language Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-common/src/tokens.rs`](../../../../crates/solix-common/src/tokens.rs), [`crates/solix-compilation/src/phases/parser/`](../../../../crates/solix-compilation/src/phases/parser/) |
| **Last Verified** | `2026-12-03` |

## Summary
Master index of all normative Solix language specifications covering lexical tokens, static types, primitive scalar/composite types, modifiers, statements, and expressions.

> [!IMPORTANT]
> Every leaf specification in `docs/spec/language/` documents one syntactic construct or type category and includes EBNF syntax, modifier compatibility, evaluation semantics, and valid/invalid examples.

## Language Categories

| Category | Scope | Entrypoint |
| :--- | :--- | :--- |
| **Lexical Grammar** | Identifiers, numeric/char/string literals, comments, keywords & operators | [lexical.md](lexical.md) |
| **Type System** | Nominal classes/interfaces/enums, generics, arrays, tuples & coercion rules | [types.md](types.md) |
| **Primitives** | 16 built-in primitive types (`int8`..`uint64`, `float32/64`, `bool`, `char`, `string`, `tuple`, `void`, `array`) | [primitives/README.md](primitives/README.md) |
| **Modifiers** | 14 visibility, storage, dispatch, inline & FFI qualifiers | [modifiers/README.md](modifiers/README.md) |
| **Statements** | Expression statements, 14 declarations & 16 control-flow statements | [statements/README.md](statements/README.md) |
| **Expressions** | Precedence, primary expressions, operators, calls, casts & lambdas | [expressions/README.md](expressions/README.md) |

---

## References

### Uses / Redirects To
- [Lexical Grammar](lexical.md) — Character encoding, tokens, literals, comments & operators.
- [Type System](types.md) — Static typing, generic instantiation, subtyping & casts.
- [Primitives Index](primitives/README.md) — All 16 built-in primitive types.
- [Modifiers Index](modifiers/README.md) — All 14 declaration & member modifiers.
- [Statements Index](statements/README.md) — Expression, declaration & control-flow statements.
- [Expressions Index](expressions/README.md) — All 21 value-producing expression forms.

### Used By / Referenced From
- [Language Architecture](../../architecture/language.md) — Parent domain architecture.
- [Specifications Hub](../README.md) — Top-level specifications directory.
- [Lexical Grammar](lexical.md) — Member specification.
- [Type System](types.md) — Member specification.
- [Primitives Index](primitives/README.md) — Member category.
- [Modifiers Index](modifiers/README.md) — Member category.
- [Statements Index](statements/README.md) — Member category.
- [Expressions Index](expressions/README.md) — Member category.
