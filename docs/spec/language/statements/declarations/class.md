# Class Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines a nominal ARC heap-allocated reference type supporting single superclass inheritance (`extends`), multi-interface conformance (`implements`), fields, constructors, at most one destructor (`~Name()`), methods, and overloaded operators.

> [!NOTE]
> Permitted Context: **Top-level compilation unit (`public`, `internal`, `abstract`, `final`, `extern`)**

## 1. Syntax (EBNF)

```ebnf
class_decl ::= [modifiers] "class" ident [generic_params] ["extends" type] ["implements" type_list] "{" { class_member } "}" ;
```

## 2. Example

```solix
public class Counter {
    private int32 total;
    public Counter() { this.total = 0; }
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Modifiers Index](../../modifiers/README.md) — Class modifiers (`public`, `internal`, `abstract`, `final`).
- [Field Declaration](field.md) — Class fields.
- [Method Declaration](method.md) — Instance/static methods.
- [Constructor Declaration](constructor.md) — Object initialization.
- [Destructor Declaration](destructor.md) — Deterministic cleanup.
- [Object Layout](../../../runtime/memory/object_layout.md) — Runtime instance field offsets.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
