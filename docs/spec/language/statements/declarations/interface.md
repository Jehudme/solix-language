# Interface Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines a pure abstract behavioral contract implemented by classes via `implements`. Interface methods are dispatched at runtime through compiled itables (`CallInterface`).

> [!NOTE]
> Permitted Context: **Top-level compilation unit (`public`, `internal`, `extern`)**

## 1. Syntax (EBNF)

```ebnf
interface_decl ::= [modifiers] "interface" ident [generic_params] "{" { method_sig } "}" ;
```

## 2. Example

```solix
public interface IDrawable {
    void draw();
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Class Declaration](class.md) — Class conformance via `implements`.
- [Method Declaration](method.md) — Interface method signatures.
- [Objects & VTables](../../../runtime/execution/objects_and_vtables.md) — Itable interface dispatch mechanics.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
