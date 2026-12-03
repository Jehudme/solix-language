# Modifier: `static`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `static` modifier (Lifetime & Dispatch).

> [!NOTE]
> Category: **Lifetime & Dispatch** | Permitted on: **Fields, methods**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "static" { modifier_kw } ;
```

* **Semantics:** Binds member to the class namespace rather than instances; MUST be invoked via `ClassName::member` (`E02xx` if accessed via `.`).
* **Constraints:** Duplicate `static` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`public static int32 next_id() { return 1; }`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// static static int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
