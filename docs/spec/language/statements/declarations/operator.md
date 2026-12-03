# Operator Overload Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines custom class semantics for arithmetic (`+`, `-`, `*`, `/`, `%`), comparison (`==`, `!=`, `<`, `<=`, `>`, `>=`), bitwise/unary (`&`, `~`, `!`, `++`, `--`), and indexing (`[]`) operators.

> [!NOTE]
> Permitted Context: **Inside `class` body (`public`, `inline`)**

## 1. Syntax (EBNF)

```ebnf
op_decl ::= [modifiers] [type_annotation] "operator" op_symbol "(" [param_list] ")" ["=>" type_annotation] block ;
```

## 2. Example

```solix
public Vector2 operator +(Vector2 right_vec) {
    return new Vector2(this.coord_x + right_vec.coord_x, this.coord_y + right_vec.coord_y);
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Binary Expression](../../expressions/binary.md) — Dispatches binary ops to overloads.
- [Unary Expression](../../expressions/unary.md) — Dispatches unary/inc/dec ops.
- [Binder Call Normalization](../../../compilation/pipeline/binder/call_normalization.md) — Lowers operator usage to method calls.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
