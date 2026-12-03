# Modifier: `extern`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `extern` modifier (External Linkage).

> [!NOTE]
> Category: **External Linkage** | Permitted on: **Top-level `extern import`, classes, interfaces, fields, methods, constructors**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "extern" { modifier_kw } ;
```

* **Semantics:** References externally provided modules or pre-bound signatures without emitting duplicate local definitions.
* **Constraints:** Duplicate `extern` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`extern import solix.io.Console;`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// extern extern int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
