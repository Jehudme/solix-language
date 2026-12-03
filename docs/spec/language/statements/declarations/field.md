# Field Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Declares typed instance state stored in `VirtualHeap` object slots or per-program global state (`static`) stored in `VirtualHeap` static partition slots (`GetStatic`/`SetStatic`).

> [!NOTE]
> Permitted Context: **Inside `class` body (`public`, `protected`, `private`, `internal`, `static`, `const`, `weak`, `extern`)**

## 1. Syntax (EBNF)

```ebnf
field_decl ::= [modifiers] type_annotation ident [ "=" expression ] ";" ;
```

## 2. Example

```solix
private int32 health = 100;
public static int32 instance_count = 0;
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Class Declaration](class.md) — Enclosing object type.
- [Weak Modifier](../../modifiers/weak.md) — Non-owning `weak` reference fields.
- [Static Layout Emitter](../../../compilation/pipeline/emitter/static_layout.md) — Global `static` slot indices & `@init`.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
