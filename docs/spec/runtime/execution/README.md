# VM Execution & JIT Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/`](../../../../../crates/solix-runtime/src/vm/), [`crates/solix-common/src/bytecode/`](../../../../../crates/solix-common/src/bytecode/) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies the 64-bit register ISA, runtime value encoding, 32-byte call frames, vtables, fast interpreter dispatch, inline quickening, builtins, `NativeRegistry`, and Cranelift JIT compilation.

## Execution Subsystems

| Component | Focus |
| :--- | :--- |
| [VM ISA](isa.md) | 8-byte instruction words & all 139 active opcode mnemonics |
| [Value Model](value_model.md) | Unboxed & tagged 64-bit runtime `Value` representation |
| [Call Frames](call_frames.md) | 32-byte `CallFrame`, sliding register windows & cached `inst_ptr` |
| [Objects & VTables](objects_and_vtables.md) | Single-inheritance vtable & interface itable dispatch |
| [Interpreter Dispatch](interpreter.md) | `run_fast_trap`, `VmTrap` ABI, leaf calls & metrics gating |
| [Inline Quickening](quickening.md) | `CallSymbol`/`CallExtern`/`CallVirtual` runtime quickening |
| [Built-in Intrinsics](builtins.md) | Built-in VM helpers & runtime intrinsics |
| [Native Registry](native_registry.md) | Qualified, hashed & unhashed native symbol resolution |
| [Cranelift JIT](jit/README.md) | Tiered/eager native machine-code JIT engine |

---

## References

### Uses / Redirects To
- [VM ISA](isa.md) — Fixed-width 64-bit instruction set architecture.
- [Value Model](value_model.md) — Runtime scalar & heap reference values.
- [Call Frames](call_frames.md) — Activation record layout & stack discipline.
- [Objects & VTables](objects_and_vtables.md) — Virtual & interface method dispatch tables.
- [Interpreter Dispatch](interpreter.md) — Fast-path VM loop.
- [Inline Quickening](quickening.md) — Dynamic monomorphic & direct call quickening.
- [Built-in Intrinsics](builtins.md) — VM built-in functions.
- [Native Registry](native_registry.md) — FFI symbol registry & fallback rules.
- [JIT Index](jit/README.md) — Cranelift `0.138` JIT compilation engine.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime tree.
- [Loader Index](../loader/README.md) — Feeds verified bytecode to execution.
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Emits targeted VM instructions.
