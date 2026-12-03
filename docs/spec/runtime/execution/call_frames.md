# Call Frame ABI (`CallFrame`, 32 Bytes)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/frame/call_frame.rs`](../../../../crates/solix-runtime/src/frame/call_frame.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../crates/solix-runtime/src/vm/engine.rs), [`crates/solix-runtime/src/vm/fast.rs`](../../../../crates/solix-runtime/src/vm/fast.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Each active Solix function invocation is represented by a `#[repr(C)]` 32-byte `CallFrame` stored in `VirtualMachine::call_frames`, paired with a sliding window into the contiguous `VirtualMachine::register_stack`. By keeping `CallFrame` exactly 32 bytes (enforced at compile time on 64-bit targets via `assert!(std::mem::size_of::<CallFrame>() == 32)`), two frames fit into a single 64-byte CPU cache line and frame pushes avoid heap allocations.

To eliminate `func_code` table lookups on every `Return` or `ReturnValue`, each `CallFrame` caches `inst_ptr: *const Instruction`, `binary_id: u16`, and `caller_dst: u16` directly inside the activation record. When a callee returns, [Interpreter Dispatch](interpreter.md) pops the frame, writes the return value into `caller_reg_base + caller_dst`, and immediately resumes execution from the caller's cached `inst_ptr` and `pc`. Call depth is bounded by `RuntimeOptions::max_call_stack_depth`, trapping with `R0002` (`StackOverflow`) if exceeded.

> [!IMPORTANT]
> `crates/solix-runtime/src/frame/call_frame.rs` enforces `#![forbid(unsafe_code)]`, while `VirtualMachine::push_frame_window` and `run_fast_trap` operate under `#![deny(unsafe_op_in_unsafe_fn)]` and rely on `register_base + register_count <= register_stack.len()` before indexing raw register pointers.

## 1. Exact 32-Byte `CallFrame` & `FunctionCodeSpan` Layouts

On 64-bit targets, `CallFrame` packs eight fields into 32 bytes with zero wasted padding:

| Offset | Size | Field | Type | Purpose |
| :--- | :--- | :--- | :--- | :--- |
| `+0x00` | 4 | `function_id` | `u32` | Global function index in `RuntimeContext::all_functions`. |
| `+0x04` | 4 | `pc` | `u32` | Instruction program counter within the function's bytecode chunk. |
| `+0x08` | 4 | `register_base` | `u32` | Base index in `VirtualMachine::register_stack` for this frame's window. |
| `+0x0C` | 4 | `register_count` | `u32` | Total register slots allocated for this frame. |
| `+0x10` | 8 | `inst_ptr` | `*const Instruction` | Cached base pointer to the function's `&[Instruction]` slice. |
| `+0x18` | 4 | `active_closure` | `Option<NonZeroU32>` | Optional non-null heap address of the frame's closure environment. |
| `+0x1C` | 2 | `binary_id` | `u16` | Binary container index that defined this function. |
| `+0x1E` | 2 | `caller_dst` | `u16` | Destination register index in the caller's frame for return writeback. |

`VirtualMachine::func_code` mirrors this cache-friendly discipline with `FunctionCodeSpan`, a second `#[repr(C)]` 32-byte struct (`shl $5` indexing, compile-time asserted to 32 bytes) storing `inst_ptr`, `inst_len`, `static_base_offset`, `trivial_leaf_imm`, `trivial_leaf_kind`, `trivial_leaf_param`, `binary_id`, `num_registers`, `has_references`, and `is_native`. Because `RuntimeContext::all_functions` instruction buffers are never reallocated after `VirtualMachine` construction and [Inline Quickening](quickening.md) patches instructions in place under `&mut VirtualMachine`, `FunctionCodeSpan` safely implements `Send` and `Sync`.

## 2. Sliding Register Windows & Argument Overlap

`VirtualMachine::register_stack` is a single flat `Vec<Value>` shared across all frames. When a caller invokes a callee with `call_arg_count` arguments starting at `caller_arg_base`, the VM computes `caller_arg_start = caller_reg_base + call_arg_base` and `caller_frame_end = caller_reg_base + caller_frame.register_count`. If `call_arg_count > 0` and `caller_arg_start + call_arg_count >= caller_frame_end` (meaning the arguments sit at the top edge of the caller's register window), the callee's `new_reg_base` is placed directly at `caller_arg_start` with `needs_arg_copy = false`—passing arguments in place with zero copies.

Otherwise, `new_reg_base` is placed at `caller_frame_end` and the `call_arg_count` argument `Value`s are copied into `register_stack[new_reg_base .. new_reg_base + call_arg_count]`. The callee's total window size is `num_regs = span.num_registers.max(call_arg_count)`, and remaining slots are initialized to `Value::Null` when required (notably when `span.has_references` is true so ARC cleanup never observes stale references).

On `Return` or `ReturnValue`, `pop_and_return_value!` pops the top `CallFrame`. If `call_frames.len() <= target_depth`, the VM stores the return `Value` (or `Value::Null` for `Return`) into `last_return_value` and exits `run_fast_trap`. Otherwise, it writes `ret_val` into `caller_reg_base + frame.caller_dst` and reloads `inst_ptr`, `pc`, `reg_base`, `current_binary_id`, and `current_static_base` from the restored caller frame.

## 3. Fast Frame Push, Tail Calls & Stack Overflow Traps

In the hot call path of `run_fast_trap`, calls that satisfy `!span.is_native && !span.has_references && required_regs <= register_stack.len() && call_arg_count <= 2 && frame_len < call_frames.capacity() && frame_len < max_call_stack_depth` execute an inline frame push: up to two arguments are copied via raw pointers if needed, `CallFrame` is pushed without vector reallocation, and the loop immediately continues at `pc = 0` in the callee. Calls that exceed capacity, require reference-slot zeroing, or invoke native functions fall through to `push_frame_window` or `invoke_native_call_id`.

For `TailCallDirect`, the VM reuses the current `CallFrame` in place rather than pushing a new record: arguments at `reg_base + call_arg_base` are shifted down to `reg_base` (via direct register moves for 1–2 arguments or `std::ptr::copy` for 3+), `function_id`, `binary_id`, `register_count`, `inst_ptr`, and `active_closure` are overwritten on `caller_frame`, and execution jumps to `pc = 0` with zero stack growth.

> [!WARNING]
> Exceeding `RuntimeOptions::max_call_stack_depth` on any non-tail call immediately aborts frame creation and raises `R0002` (`StackOverflow`) via [Runtime Traps](../errors/runtime_traps.md).

---

## References

### Uses / Redirects To
- [Execution Index](README.md) — Parent execution subsystem overview.
- [VM ISA](isa.md) — `Format Call`, `Return`, `ReturnValue`, and `TailCallDirect` encodings.
- [Value Model](value_model.md) — `Value` elements stored inside `register_stack` windows.
- [Interpreter Dispatch](interpreter.md) — Frame caching, `reload_frame!`, and `pop_and_return_value!`.
- [Runtime Traps](../errors/runtime_traps.md) — `R0002` (`StackOverflow`) trap semantics.

### Used By / Referenced From
- [Execution Index](README.md) — Parent execution group.
- [Objects & VTables](objects_and_vtables.md) — Uses `CallFrame::active_closure` for `UnpackCaptures`.
- [Inline Quickening](quickening.md) — Updates `FunctionCodeSpan::inst_ptr` when patching instructions.
