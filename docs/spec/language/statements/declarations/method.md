# Method & Function Declaration

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/parser/statements/declarations.rs`](../../../../../../crates/solix-compilation/src/phases/parser/statements/declarations.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Defines callable code accepting typed parameters (`0..=255` general / fast-path JIT limits) and returning either a typed value or `void`. Top-level `static int32 main()` (or `main(string[] args)`) acts as program entrypoint.

> [!NOTE]
> Permitted Context: **Top-level free functions or inside `class` / `interface`**

## 1. Syntax (EBNF)

```ebnf
method_decl ::= [modifiers] type_annotation ident [generic_params] "(" [param_list] ")" ( block | ";" ) ;
```

## 2. Example

```solix
public int32 add_values(int32 left_val, int32 right_val) {
    return left_val + right_val;
}
```

---

## References

### Uses / Redirects To
- [Declarations Index](README.md) — Parent declarations group.
- [Static Type System](../../types.md) — Type annotations in declarations.
- [Return Statement](../control_flow/return.md) — Returning values to callers.
- [Entry Resolution](../../../runtime/loader/entry_resolution.md) — `Main::main` entrypoint discovery.
- [Bytecode Emitter](../../../compilation/pipeline/emitter/bytecode_emitter.md) — Function bytecode & register lowering.

### Used By / Referenced From
- [Declarations Index](README.md) — Parent declarations group.
- [Statements Index](../README.md) — Top-level statement hierarchy.
