# Destructor Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Deterministic RAII cleanup hook invoked automatically when an object's strong ARC reference count reaches zero. Must accept zero parameters, take zero modifiers, match its enclosing class name (`DestructorNameMismatch`), and appear at most once per class (`MultipleDestructorsInClass`); throwing inside a destructor triggers `E0320`.

> [!NOTE]
> Permitted Context: **Inside `class` body (`~ClassName() { ... }`, zero modifiers allowed)**

## 1. Syntax (EBNF)

```ebnf
dtor_decl ::= "~" ClassIdent "(" ")" block ;
```

## 2. Example

```solix
~FileHandle() {
    this.close_internal();
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [ARC Memory Model](../../../runtime/memory/arc.md) — Zero-refcount destructor invocation.
- [Exception Unwinding](../../../runtime/memory/unwinding.md) — RAII destructor drops on `throw` unwind.
- [Binder Errors](../../../compilation/diagnostics/binder_errors.md) — `E0320` destructor diagnostic.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
