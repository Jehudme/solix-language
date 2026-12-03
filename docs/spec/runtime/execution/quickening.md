# Inline Call & Field Quickening

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Solix bytecode emits symbolic and polymorphic instructions (`CallSymbol`, `CallExtern`, `CallVirtual`, `AllocObjectExtern`, `GetStaticGlobal`, `SetStaticGlobal`) when targets live across module boundaries, reside in host native plugins, or depend on runtime receiver types. Executing constant-pool string lookups or vtable resolutions on every iteration would bottleneck hot loops, so `VirtualMachine` performs **in-place quickening** on first execution—rewriting the 8-byte [ISA](isa.md) instruction word directly to a specialized direct opcode.

For virtual method calls (`CallVirtual`), where the target depends on the dynamic receiver's `vtable_id`, quickening pairs with a per-call-site **monomorphic inline cache** (`MonomorphicCallSite`) stored in `VirtualMachine::monomorphic_call_caches`. On a cache hit, `CallVirtualDirect` bypasses `flat_vtables` indexing entirely; on a cache miss (polymorphic call site), the VM de-quickens the instruction back to `CallVirtual` with bit 15 (`0x8000`) set so the site never thrashes between quickened and unquickened states.

> [!IMPORTANT]
> In-place quickening is safe under `#![deny(unsafe_op_in_unsafe_fn)]` because `VirtualMachine::patch_instruction` requires `&mut self`, guaranteeing exclusive access to `RuntimeContext::all_functions`, and refreshes `func_code[function_id].inst_ptr` immediately after mutating the instruction vector.

## 1. In-Place Patching Mechanics (`patch_instruction`)

Every quickening transition calls `VirtualMachine::patch_instruction(function_id, instruction_pc, new_instruction)` in `engine.rs`. Because every instruction in the [VM ISA](isa.md) is an aligned 8-byte word, overwriting a single `Instruction` at `instruction_pc` never alters instruction offsets or invalidates branch targets. `patch_instruction` writes `new_instruction` into `RuntimeContext`, refreshes `self.func_code[function_id].inst_ptr` from `compiled_fn.instructions.as_ptr()`, and increments `self.quickened_instructions_count` for [VmTelemetry](interpreter.md).

## 2. Symbolic, Extern & Allocation Quickening Transitions

Cold handlers in `vm/fast.rs` resolve symbolic targets once and patch the instruction for all subsequent executions:

**`CallSymbol` -> `CallNativeDirect` or `CallDirect`:** `execute_call_symbol` resolves `sym_str` from the binary's constant pool and queries `NativeRegistry::resolve_symbol(&sym_str, true)`. If a native callback is found, it invokes `invoke_native_callback_fast` and writes the result to `caller_dst`; it then quickens the instruction to `CallNativeDirect` **only** when `self.context.symbol_to_function_id.get(&sym_str)` yields a `global_id` whose `function_meta[global_id].native_fn.is_some()` (strictly guarding against patching non-native or synthetic IDs). If no native callback matches, `execute_call_symbol` looks up `global_id` in `symbol_to_function_id` (trapping `R0007` `FunctionNotFound` if missing or self-referential) and patches the word to `CallDirect`.

**`CallExtern` -> `CallDirect`:** `execute_call_extern` checks `NativeRegistry::resolve_symbol(&sym_str, false)` first; if not a native host function, it resolves `global_id` via `RuntimeContext::resolve_function_symbol(&sym_str)` and patches the instruction in place to `CallDirect` (still checking for native override on the resolved `func.symbol` before pushing a frame).

**`AllocObjectExtern` -> `AllocObject`:** `execute_alloc_object_extern` resolves `vtable_id`, `size`, and `is_pod()` from `RuntimeContext::resolve_vtable_info(sym_str)`, allocates the heap object, and patches the Format B instruction into a Format A `AllocObject` encoding `vtable_id` in `src1`, `alloc_size` in `src2`, and `FLAG_POD` if applicable.

**`GetStaticGlobal` / `SetStaticGlobal` -> `GetStaticDirect` / `SetStaticDirect`:** External static accesses resolve the global static slot offset once and patch to direct-indexed static opcodes.

## 3. Monomorphic Inline Caches (`CallVirtual` <-> `CallVirtualDirect`)

`VirtualMachine::monomorphic_call_caches` is a two-dimensional table `Vec<Vec<Option<MonomorphicCallSite>>>` indexed by `[function_id][caller_pc]`, where each entry stores:

```text
MonomorphicCallSite {
    expected_vtable_id: u32,
    original_slot: u16,
    target_func_id: u32,
}
```

When `CallVirtual` executes, it extracts `is_polymorphic = (raw_target & 0x8000) != 0` and `slot = (raw_target & 0x7FFF) as usize`, reads `vtable_id` from the receiver object, and resolves `global_func_id` via `flat_vtables[vtable_id][slot]`. If `!is_polymorphic` and `u16::try_from(global_func_id)` succeeds, the VM populates `monomorphic_call_caches[func_idx][caller_pc]` with `(vtable_id, slot, global_func_id)` and patches the instruction to `CallVirtualDirect` with `call_target = target_func_u16`.

On subsequent executions, `CallVirtualDirect` reads the receiver's `vtable_id` and compares it against `site.expected_vtable_id`. On a match, it dispatches `site.target_func_id` directly with zero `flat_vtables` lookup. On a mismatch (indicating a second runtime class at the same call site), the VM unquickens the instruction back to `CallVirtual` with `call_target = site.original_slot | 0x8000` (marking it permanently polymorphic alongside `MonomorphicCallSite::POLYMORPHIC_VTABLE_ID = u32::MAX`) and resolves `flat_vtables[vtable_id][site.original_slot]` for the current call.

> [!NOTE]
> The [Cranelift JIT](jit/README.md) reads `monomorphic_call_caches` during native codegen so monomorphic `CallVirtualDirect` sites can emit guarded direct calls in compiled machine code as well.

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem overview.
- [VM ISA](isa.md) — `Format Call`, `CallSymbol`, `CallExtern`, `CallNativeDirect`, `CallVirtual`, and `CallVirtualDirect` encodings.
- [Objects & VTables](objects_and_vtables.md) — `flat_vtables` and `vtable_id` layout used by `MonomorphicCallSite`.
- [Interpreter Dispatch](interpreter.md) — `run_fast_trap` hot loop that executes quickened instructions.
- [Native Registry](native_registry.md) — Resolves host callbacks during `CallSymbol` and `CallExtern` quickening.
- [Cranelift JIT](jit/README.md) — Consumes `monomorphic_call_caches` for guarded native devirtualization.
- [Runtime Traps](../errors/runtime_traps.md) — `R0007` (`FunctionNotFound`) when symbolic resolution fails.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Call Frames](call_frames.md) — Maintains `FunctionCodeSpan::inst_ptr` updated by `patch_instruction`.
