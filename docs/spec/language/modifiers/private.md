# Modifier: `private`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `private` modifier (Access Visibility).

> [!NOTE]
> Category: **Access Visibility** | Permitted on: **Class fields, methods, constructors**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "private" { modifier_kw } ;
```

* **Semantics:** Restricts member access strictly to methods inside the declaring class (`E02xx` on external access).
* **Constraints:** Duplicate `private` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`private int32 secret_key;`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// private private int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.
- [Binder Visibility Audit](../../compilation/pipeline/binder/visibility_audit.md) — Cross-package & member access checks.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
