# Import Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Brings classes, enums, interfaces, or free functions from another module or resolved dependency into lexical scope. Supports dot/colon paths, wildcard `.*`, and aliases (`as LocalAlias`).

> [!NOTE]
> Permitted Context: **Top of compilation unit after `package`**

## 1. Syntax (EBNF)

```ebnf
import_stmt ::= "import" ident { ("." | "::") ident } [ ("." | "::") "*" ] [ "as" ident ] ";" ;
```

## 2. Example

```solix
import solix.io.Console;
import solix.collections.List as ArrayList;
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Package Declaration](package.md) — Target package namespace.
- [Dependency Resolution Phase](../../../compilation/pipeline/dependency_resolution.md) — Resolves imported external symbols.
- [Visibility Rules](../../../compilation/project_config/visibility_rules.md) — Rejects `private` transitive leaks (`E0327`).

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
