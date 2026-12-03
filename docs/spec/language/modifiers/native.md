# Modifier: `native`

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/parser.rs`](../../../../../crates/solix-compilation/src/phases/parser/parser.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Normative contract for the `native` modifier (FFI Bridge).

> [!NOTE]
> Category: **FFI Bridge** | Permitted on: **Free functions, class methods (bodyless `;`)**

## 1. Syntax & Compatibility

```ebnf
modifier_list ::= "native" { modifier_kw } ;
```

* **Semantics:** Binds a Solix declaration to a host Rust/C runtime intrinsic or loaded dynamic library symbol (`NativeRegistry`).
* **Constraints:** Duplicate `native` on one declaration fails parsing (`DuplicateModifierOnDeclaration`); combining multiple access modifiers (`public private`) triggers `ConflictingVisibilityModifiers`.

## 2. Examples

```solix
`private static native void native_flush();`
```

```solix
// Anti-Pattern -> invalid on destructor (~ClassName) or duplicated
// native native int32 duplicate_mod = 1;
```

---

## References

### Uses / Redirects To
- [Modifiers Index](README.md) — Parent modifiers overview.
- [Binder Errors](../../compilation/diagnostics/binder_errors.md) — Semantic modifier diagnostics.
- [FFI Index](../../runtime/ffi/README.md) — Native C & Rust binding contract.

### Used By / Referenced From
- [Modifiers Index](README.md) — Modifiers table.
- [Declarations Index](../statements/declarations/README.md) — Declarations using modifiers.
- [Solixlib Native Companion](../../solixlib/packaging/native_companion.md) — Standard library native bindings.
