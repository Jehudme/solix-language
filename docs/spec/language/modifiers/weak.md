# Modifier: `weak`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `weak` modifier (ARC Ownership).

> [!NOTE]
> Category: **ARC Ownership** | Permitted on: **Class instance fields**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "weak" { modifier_kw } ;
```

* **Semantics:** Stores a non-owning reference that does not increment strong refcounts and automatically yields `null` if the target object is freed (`FLAG_WEAK`).
* **Constraints:** Duplicate `weak` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`private weak Node parent_node;`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// weak weak int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.
- [ARC Memory Model](../../runtime/memory/arc.md) — Weak generation checks and zero-on-free.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
- [Memory & ARC Guide](../../../guide/07_memory_and_arc.md) — Weak cycle-breaking showcase.
