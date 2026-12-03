# Local Variable Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Declares a lexically scoped local register binding. Marked `const` prevents re-assignment; reference locals trigger deterministic ARC `DecRef` at block exit.

> [!NOTE]
> Permitted Context: **Inside any statement block (`[const] Type name [= expr];`)**

## 1. Syntax (EBNF)

```ebnf
var_decl ::= [ "const" ] type_annotation ident [ "=" expression ] ";" ;
```

## 2. Example

```solix
int32 score = 10;
const float64 gravity = 9.81;
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Const Modifier](../../modifiers/const.md) — Read-only local bindings.
- [Block Statement](../control_flow/block.md) — Lexical scope & ARC cleanup boundary.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
