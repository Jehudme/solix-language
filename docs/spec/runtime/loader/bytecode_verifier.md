# Pre-Execution Bytecode Verifier

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/verifier.rs`](../../../../crates/solix-runtime/src/verifier.rs), [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Pre-Execution Bytecode Verifier (`crates/solix-runtime/src/verifier.rs`) is a load-time ahead-of-time (AOT) static proof pass that audits every relocated instruction and exception handler before the virtual machine ever executes guest code. Compiled under `#![forbid(unsafe_code)]`, the verifier guarantees that register accesses, call windows, branch targets, constant pool loads, static variable slots, and object field offsets remain strictly within allocated bounds, allowing the hot interpreter loop and Cranelift JIT to elide redundant per-instruction bounds checks.

`RuntimeContext::new` invokes `verify_program_with_classes(&loaded_binaries, &all_functions, &all_classes, current_static_offset)` immediately after multi-binary relocation and `FLAG_POD` annotation, and strictly *before* sentinel `OpCode::Return` insertion. Passing the relocated `all_classes` slice (rather than relying on `verify_program`, which flattens un-relocated `LoadedBinary::classes`) ensures that `ClassVerificationIndex` reflects the exact post-relocation `vtable_id` keys, `max_instance_size`, `max_vtable_len`, and `max_iface_slots` seen at runtime.

> [!IMPORTANT]
> Any verification failure—whether an unrecognized opcode, out-of-range register, invalid branch offset, or misaligned field access—aborts `RuntimeContext::new` with `RuntimeError::BinaryLoadError` (`R0013`) before a `VirtualMachine` can be constructed. Corresponding runtime-equivalent trap codes (`R0009`–`R0012`) are documented in [Runtime Traps](../errors/runtime_traps.md).

Because verification runs once per `RuntimeContext` load, the hot `run_fast_trap` interpreter loop can execute without per-instruction `pc < inst_len` checks once the loader appends sentinel `OpCode::Return` instructions to functions that could otherwise fall through to `instructions.len()`.

## `verify_program_with_classes` Invariants & Exception Table Proofs

`verify_program_with_classes` first constructs `ClassVerificationIndex::from_classes(all_classes)`, recording `has_class_metadata = !all_classes.is_empty()`, a map from relocated `vtable_id` to `instance_size`, the global `max_instance_size`, `max_vtable_len`, and per-interface `max_iface_slots`. For each function at `global_function_index`, it locates the owning `LoadedBinary` via `[function_id_offset .. function_id_offset + function_count)` to determine `owning_binary_pool_len`.

Before inspecting instructions, the verifier validates every `ExceptionHandlerEntry` in `func.exception_handlers`:

1. **Try Region Bounds:** `try_start_pc <= try_end_pc` and `try_end_pc <= instruction_count`.
2. **Handler & Finally PCs:** `handler_pc < instruction_count`, and if `finally_pc` is `Some(pc)`, `pc < instruction_count`.
3. **Register Bounds:** `catch_reg < num_registers` and every register in `try_ref_regs` is strictly less than `num_registers`.

If any exception table entry violates these bounds, `verify_program_with_classes` rejects the binary with `RuntimeError::BinaryLoadError` (`R0013`), preventing out-of-bounds jumps or register corruption during stack unwinding.

## Per-Instruction Bounds, Call Windows & Field Alignment Proofs

For every 8-byte instruction word at `instruction_index`, `verify_instruction` decodes `OpCode::from_u8(raw_opcode, instruction_index)` and rejects unrecognized opcode bytes. Every register operand (`dst`, `src1`, `src2`, `cond_reg`, `call_dst`, `callee_reg`, `receiver_reg`, and superinstruction `acc_reg` or `step_reg`) is checked against `register_count` (`func.num_registers`).

Control-flow instructions (`Jump`, `Switch`, `JumpIfTrue`, `JumpIfFalse`, `GetArrayJumpIfFalse`, `GetArrayJumpIfTrue`, `ForLoopI32`, `JumpIfI32Imm`, and typed `JumpIf*` superinstructions) compute `target_signed = instruction_index + offset` using checked signed arithmetic and require `0 <= target_signed <= instruction_count`. Allowing `target_signed == instruction_count` permits structured loops and branches that exit at the logical end of a function, which the loader subsequently terminates with a sentinel `Return`.

Windowed call and closure instructions (`CallDirect`, `TailCallDirect`, `CallNativeDirect`, `CallSymbol`, `CallExtern`, `CallCallable`, `CallVirtual`, `CallInterface`, `CallVirtualDirect`, `PackClosure`, and `UnpackCaptures`) verify that when `arg_count > 0`, `arg_base.saturating_add(arg_count) <= register_count`. Direct call opcodes (`CallDirect`, `TailCallDirect`, `CallNativeDirect`, `PackClosure`) additionally prove `call_target() < total_functions`, while symbol-based calls (`CallSymbol`, `CallExtern`) and `LoadConst`, `LoadF64`, `AllocObjectExtern`, `GetStaticGlobal`, `SetStaticGlobal`, and `AddF64Imm`/`SubF64Imm`/`MulF64Imm` prove their constant-pool index is strictly less than `constant_pool_len`. Static slot opcodes (`GetStatic`, `SetStatic`, `GetStaticDirect`, `SetStaticDirect`) require `imm32() < total_static_space`.

Object, tuple, and field opcodes enforce structural heap safety when `class_index.has_class_metadata` is true:

- **Object Allocation (`AllocObject`):** `vtable_id` (`src1`) must exist in `class_sizes_by_vtable`, and `alloc_size` (`src2`) must satisfy `alloc_size >= 8 && alloc_size >= expected_size`.
- **Virtual & Interface Dispatch:** `CallInterface` checks `slot < max_iface_slots[iface_id]` when `iface_id != 0`; `CallVirtual` and `CallVirtualDirect` check `(call_target() & 0x7FFF) < max_vtable_len`.
- **Field Alignment & Bounds (`check_field_bounds`):** `GetField*` and `SetField*` require `field_offset >= 8` (past the 8-byte `BlockHeader` / vtable slot), `field_offset % 4 == 0`, and `field_offset + min_width <= max_instance_size`, where `min_width` is `8` for `GetFieldF64`/`SetFieldF64` or tags `7 | 8 | 10 | 12`, `4` for `GetFieldI32`/`SetFieldI32` or tags `5 | 6 | 9`, `2` for tags `3 | 4`, and `1` otherwise.
- **Tuples & Loops:** `AllocTuple` and `GetTuple` cap element counts and slot indices at `MAX_TUPLE_ELEMENTS = 4096`. `ForLoopI32` validates that if flag bit `0x80` is set, `(flags & 0x1F) < register_count`, and otherwise `(flags & 0x0F) == 0`.

## Sentinel `Return` Insertion & Fast-Path Eligibility

Immediately after `verify_program_with_classes` returns `Ok(())`, `RuntimeContext::new` runs `needs_sentinel_return(func)` on every function. If the function is empty, does not end in an unconditional terminator (`Return`, `ReturnValue`, `Exit`, `Throw`, `Jump`, `Switch`), or contains any branch targeting `instructions.len()`, the loader pushes `Instruction::format_a(OpCode::Return, 0, 0, 0, 0)` onto `func.instructions`.

Because `FunctionRuntimeMeta::logical_inst_len` retains the pre-sentinel instruction count for debugging and disassembly, while the physical instruction slice ends with a guaranteed terminator, `run_fast_trap::<false, _>` in the execution engine does not need a per-instruction `pc >= inst_len` bounds check.

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Places bytecode verification as Stage 3 of the runtime loader pipeline.
- [Binary Container Loader](binary_loader.md) — Relocates functions and classes before invoking `verify_program_with_classes`, and inserts sentinel `Return` instructions afterward.
- [Execution ISA](../execution/isa.md) — Defines the instruction formats (`format_a`, `format_b`, `format_call`), opcode tags, and flag bitfields validated by the verifier.
- [Interpreter](../execution/interpreter.md) — Documents how `run_fast_trap` relies on verified register windows and sentinel `Return` insertion to elide bounds checks.
- [Runtime Traps](../errors/runtime_traps.md) — Documents `R0009`–`R0013` covering invalid instructions, opcodes, field offsets, static slots, and binary load errors.

### Used By / Referenced From
- [Loader Index](README.md) — Indexes this specification as Stage 3 of the loader pipeline.
- [Runtime Context](../embedding/runtime_context.md) — Documents the `RuntimeContext::new` verification gate that must pass before `VirtualMachine` construction.
