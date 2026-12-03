# Enum Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines a fixed nominal set of named variants (`EnumName::Variant`). Variants resolve via scope operator `::` and are valid compile-time constants in `switch` cases (`E0322` on non-exhaustive match if unchecked).

> [!NOTE]
> Permitted Context: **Top-level compilation unit (`public`, `internal`)**

## 1. Syntax (EBNF)

```ebnf
enum_decl ::= [modifiers] "enum" ident "{" ident [ "=" literal ] { "," ident [ "=" literal ] } "}" ;
```

## 2. Example

```solix
public enum Direction { North, East, South, West }
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Switch Statement](../control_flow/switch.md) — Constant variant branching.
- [Scope Resolution](../../expressions/scope_resolution.md) — `Direction::North` lookup.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
