# Constructor Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Initializes newly allocated `VirtualHeap` instances (`new Class(args)`), optionally chaining to parent constructor with `: super(args)` before executing body statements.

> [!NOTE]
> Permitted Context: **Inside `class` body (`public`, `protected`, `private`, `internal`, `inline`, `extern`)**

## 1. Syntax (EBNF)

```ebnf
ctor_decl ::= [modifiers] ClassIdent "(" [param_list] ")" [ ":" "super" "(" [arg_list] ")" ] block ;
```

## 2. Example

```solix
public Player(string player_name) : super(player_name) {
    this.score = 0;
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Instantiation Expression](../../expressions/instantiation.md) — `new` heap allocation + constructor invocation.
- [Super Expression](../../expressions/super.md) — Superclass constructor chaining.
- [Class Declaration](class.md) — Enclosing class.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
