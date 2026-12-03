# Modifier: `const`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `const` modifier (Immutability).

> [!NOTE]
> Category: **Immutability** | Permitted on: **Class fields, local variable declarations**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "const" { modifier_kw } ;
```

* **Semantics:** Marks binding immutable after initialization; reassignment fails binding (`E02xx`).
* **Constraints:** Duplicate `const` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`const int32 max_retries = 3;`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// const const int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
