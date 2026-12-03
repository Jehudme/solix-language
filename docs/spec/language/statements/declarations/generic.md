# Generic Type & Method Parameters

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Parameterizes classes, interfaces, aliases, and methods over concrete type arguments. Compiler monomorphizer specializes concrete instantiations (`E0318` on invalid type arg counts or unbound constraints).

> [!NOTE]
> Permitted Context: **`<TypeParam1, TypeParam2>` on `class`, `interface`, `alias`, `method`**

## 1. Syntax (EBNF)

```ebnf
generic_params ::= "<" ident { "," ident } ">" ;
```

## 2. Example

```solix
public class Box<ValueType> {
    public ValueType item;
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Monomorphizer Pass](../../../compilation/pipeline/optimizer/monomorphizer.md) — Compile-time concrete specialization.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — `E0318` generic mismatch errors.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
