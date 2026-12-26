# VM Execution & JIT Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/`](../../../../crates/solix-runtime/src/vm/), [`crates/solix-common/src/bytecode/`](../../../../crates/solix-common/src/bytecode/) |
| **Last Verified** | `2026-12-23` |

## Summary

The Execution subsystem governs how verified Solix bytecode is decoded, dispatched, quickened, and optionally compiled to native machine code inside `VirtualMachine`. Rather than interpreting variable-length stack bytecodes, the Solix runtime executes fixed-width 8-byte register words defined by the [VM ISA](isa.md) over a contiguous `register_stack` partitioned into 32-byte [Call Frames](call_frames.md). Every register slot holds a strongly typed [Value Model](value_model.md) discriminant (`Null`, `Bool`, `I32`, `I64`, `F64`, `Ref`, or `FnPtr`), which bridges cleanly between safe Rust dispatch logic, NaN-boxed heap storage, and C-ABI native marshaling.

Execution begins once the [Loader Subsystem](../loader/README.md) has validated container checksums, populated `RuntimeContext`, and built `FunctionCodeSpan` descriptors for every loaded function. Package exports in `.slxp` binaries retain `ExportManifest` metadata—including `ExportedParameter.default_value` expressions and `api_header` declarations—so cross-package constructor/method calls and generic monomorphizations resolve identically to single-package builds. At runtime, [Interpreter Dispatch](interpreter.md) enters the monomorphized `run_fast_trap` loop, caching the active frame's `inst_ptr`, `pc`, and `reg_base` in local variables while routing error conditions through the compact 8-byte `VmTrap` wrapper. Virtual and interface method calls resolve through relocated `flat_vtables` and `flat_itables` described in [Objects & VTables](objects_and_vtables.md), and hot polymorphic or symbolic call sites are rewritten in place by [Inline Quickening](quickening.md) to eliminate repeated hash lookups and vtable indirections.

> [!IMPORTANT]
> While instruction encoding (`solix-common`) and value/frame metadata (`value/`, `frame/`, `objects/`) enforce `#![forbid(unsafe_code)]`, the hot interpreter loop (`vm/fast.rs`), engine (`vm/engine.rs`, including normalized `"package"` / `"binaries"` container metrics `36`–`38`), `ScopedContainerEnvGuard` (`vm/mod.rs`), and JIT backend (`vm/jit/`) operate under `#![deny(unsafe_op_in_unsafe_fn)]` and rely on bytecode verifier invariants to elide redundant per-instruction bounds checks.

When host or standard-library functions are invoked via `CallSymbol` or `CallNativeDirect`, execution crosses into [Built-in Intrinsics](builtins.md) or the [Native Registry](native_registry.md), while hot computational functions on supported 64-bit targets (`x86_64` and `aarch64`) can be promoted to native machine code by the [Cranelift JIT](jit/README.md) (which tracks `raw_i64_slots` on `Boxed` registers to preserve full 64-bit integers and defers `ThreadInterruptedException` delivery on `rt_safepoint_poll` entry polls until inside `try`/`finally` regions). Traps raised anywhere in the execution loop—from null dereferences (`R0005`) to stack overflows (`R0002`)—unwind through the exception handler and surface as structured codes documented in [Runtime Traps](../errors/runtime_traps.md).

## Execution Subsystems

| Component | Focus |
| :--- | :--- |
| [VM ISA](isa.md) | 8-byte instruction words (`Format A/B/C/Call`) and all 139 active opcode mnemonics |
| [Value Model](value_model.md) | Dual typed `Value` enum, 64-bit NaN-boxing, and 16-byte FFI tagged parts |
| [Call Frames](call_frames.md) | 32-byte `CallFrame`, sliding register windows, tail calls, and cached `inst_ptr` |
| [Objects & VTables](objects_and_vtables.md) | `ObjectInstance`, `ArrayInstance`, `TupleInstance`, `Closure`, `vtable`, and `itable` dispatch |
| [Interpreter Dispatch](interpreter.md) | `run_fast_trap`, `run_fast_step`, `VmTrap` ABI, leaf inlining, `MOD_MAGIC_TABLE`, and `tracing` startup/shutdown logs |
| [Inline Quickening](quickening.md) | In-place `CallSymbol`/`CallExtern`/`AllocObjectExtern` quickening and `MonomorphicCallSite` caches |
| [Built-in Intrinsics](builtins.md) | Built-in VM helpers, runtime intrinsics, and `RUNTIME` attribute reflection queries (`reflect_builtins.rs`, including guest-exception rethrowing from `__solix_reflect_invoke_static`) |
| [Native Registry](native_registry.md) | Qualified, hashed, and unhashed native symbol resolution |
| [Cranelift JIT](jit/README.md) | Tiered and eager native machine-code JIT engine |

---

## References

### Uses / Redirects To
- [VM ISA](isa.md) — Fixed-width 64-bit instruction set architecture and opcode encoding.
- [Value Model](value_model.md) — Runtime scalar, function-pointer, and heap-reference values.
- [Call Frames](call_frames.md) — Activation record layout, sliding register windows, and stack depth bounds.
- [Objects & VTables](objects_and_vtables.md) — Heap payload headers, virtual tables, and interface dispatch tables.
- [Interpreter Dispatch](interpreter.md) — Fast-path and single-step VM dispatch loops.
- [Inline Quickening](quickening.md) — Dynamic symbol, extern, allocation, and monomorphic call quickening.
- [Built-in Intrinsics](builtins.md) — VM built-in functions and runtime intrinsics (including `__solix_reflect_*` attribute, name, owner, type-arg, and exception-type queries).
- [Native Registry](native_registry.md) — FFI symbol registry and host callback resolution rules.
- [JIT Index](jit/README.md) — Cranelift JIT compilation engine and mode selection.
- [Runtime Traps](../errors/runtime_traps.md) — Trap codes `R0000`–`R0027` raised during execution.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime specification tree organizing all execution, memory, loader, and FFI subsystems.
- [Loader Index](../loader/README.md) — Verifies bytecode containers and constructs `RuntimeContext` before execution begins (relocating `Function`, `Parameter`, and `Block` attribute entries by `func_offset`).
- [Bytecode Emitter](../../compilation/pipeline/emitter/bytecode_emitter.md) — Emits targeted 64-bit VM instructions conforming to the ISA.
