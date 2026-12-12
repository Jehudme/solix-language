# Sliding Register Allocator (`register_allocator.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/register_allocator.rs`](../../../../../crates/solix-compilation/src/phases/emitter/register_allocator.rs) |
| **Last Verified** | `2026-12-12` |

## Summary

`RegisterAllocator` manages 16-bit virtual register assignment for a single function execution frame (`CompiledFunction`). Each Solix function frame receives a private register file indexed from `r0` up to `MAX_REGISTERS_PER_FRAME` (`u16::MAX`, or `65,535`), eliminating global register spilling while keeping instruction operands compact inside 64-bit VM words.

To support both lexical variable lifetimes and the Solix VM calling convention, the allocator separates long-lived parameter and local bindings from short-lived expression temporaries and contiguous call windows. Parameters always occupy the lowest registers (`r0 .. r(param_count - 1)`), lexical block locals are reclaimed upon scope exit, scratch temporaries are recycled in ascending order via a `BTreeSet<u16>`, and multi-argument calls reserve strictly contiguous register slices above the active monotonic watermark.

> [!IMPORTANT]
> Any register holding an ARC-managed heap reference must also be registered via `Emitter::track_reference_register` so `CompiledFunction::reference_registers` remains exact for deterministic cleanup and stack unwinding.

## Frame Layout & Lexical Scope Stack

`RegisterAllocator::new(param_count)` initializes a function frame with `next_register = param_count`, `peak_count = param_count`, an empty `free_registers: BTreeSet<u16>`, and a root `ScopeLevel` in `scopes`. Incoming parameters are bound sequentially in `scopes[0]` via `alloc_param(name)`, assigning registers `0` through `param_count - 1` and verifying that the index remains below `MAX_REGISTERS_PER_FRAME`.

As `Emitter<'ctx>` enters and exits `{ ... }` blocks or `for`-loop headers, it calls `enter_scope()` and `exit_scope()`. `enter_scope` pushes a new `ScopeLevel` containing `bindings: HashMap<String, u16>`, `allocated: Vec<u16>`, and `ref_allocated: BTreeSet<u16>`. Variable declarations call `alloc_local(name)` (or `bind_local(name, reg)` when binding pre-allocated registers such as unpacked closure captures), while `lookup_local(name)` searches `scopes` in reverse order from innermost to outermost so inner declarations shadow outer bindings cleanly.

When `exit_scope()` pops a non-root `ScopeLevel`, every register in `scope.allocated` with `reg >= param_count` is inserted into `free_registers` for reuse by subsequent locals or temporaries, and its `ref_allocated` entry is discarded so a recycled register reused for a primitive in a later scope is not treated as an active ARC reference. Helper queries `current_scope_allocated()`, `scopes_allocated_from(from_depth)`, `is_active_ref(reg)`, and `local_ref_alloc_history_since(mark)` allow [Control Flow Lowering](control_flow.md) and exception table emission to emit `DecRef` (followed by `LoadNull` on scope exit) strictly for registers that currently hold ARC references.

## Scratch Recycling & Contiguous Call Windows

Expression evaluation requests transient scratch storage via `alloc_temp()` and releases it via `free_temp(reg)`. Both `alloc_local` and `alloc_temp` delegate to `take_register()`, which pops the lowest-numbered register from `free_registers` whenever one is available and satisfies `recycled >= self.param_count && !self.is_active_local_or_param(recycled)`. Using a `BTreeSet<u16>` keeps frame sizes tight by preferring low-index recycled slots before advancing `next_register`. When no recycled register is eligible, `take_register` allocates `self.next_register` and increments it by `1`.

`free_temp(reg)` returns `reg` to `free_registers` only if `!is_active_local_or_param(reg)`, preventing accidental reuse of a register that holds a live local or parameter. When an expression must temporarily shield registers from recycling (for example across nested sub-expressions), `exclude_from_free` and `return_to_free` remove and restore those registers from `free_registers`.

Function calls, virtual/interface dispatches, closure packing (`PackClosure`), and capture unpacking (`UnpackCaptures`) require arguments or captures to reside in strictly contiguous registers. Calling `alloc_window(arg_count)` handles `arg_count == 0` by returning `0`, validates `arg_count <= MAX_ARGUMENTS_PER_CALL` (`255`), and allocates `[base .. base + arg_count)` directly at `self.next_register`. Advancing `next_register` rather than pulling from `free_registers` guarantees contiguity without fragmentation. Each register in the reserved window is removed from `free_registers` and passed to `update_peak`, and `free_window(base, arg_count)` returns non-parameter window slots to `free_registers` after the call completes.

## Capacity Diagnostics & ARC Register Tracking

Every register allocation updates `peak_count = max(peak_count, reg + 1)`, which is queried via `peak_registers()` at the end of function emission to set `CompiledFunction::register_count` for [Runtime Call Frames](../../../runtime/execution/call_frames.md).

> [!WARNING]
> Exceeding `MAX_REGISTERS_PER_FRAME` (`65,535`) in `alloc_param`, `take_register`, or `alloc_window` returns `EmissionError::RegisterOverflow` (`E0302`). Passing more than `MAX_ARGUMENTS_PER_CALL` (`255`) arguments to `alloc_window` returns `EmissionError::ArgumentCountOverflow` (`E0303`). Both diagnostics are cataloged in [Emission Errors](../../diagnostics/emission_errors.md).

---

## References

### Uses / Redirects To
- [Emitter Index](README.md) — Places `RegisterAllocator` within the per-function code generation subsystem.
- [Bytecode Emitter Driver](bytecode_emitter.md) — Drives `alloc_temp`, `alloc_local`, and `alloc_window` during AST lowering.
- [Control Flow Lowering](control_flow.md) — Queries `scope_depth` and `scopes_allocated_from` for non-local exit ARC cleanup.
- [Runtime Call Frames](../../../runtime/execution/call_frames.md) — Consumes `peak_registers()` to size runtime VM register windows.
- [Emission Errors](../../diagnostics/emission_errors.md) — Documents `E0302` (`RegisterOverflow`) and `E0303` (`ArgumentCountOverflow`).

### Used By / Referenced From
- [Emitter Index](README.md) — Indexes this specification as the frame register allocation module.
- [Closures Lowering](closures.md) — Uses `RegisterAllocator` both for outer free-variable lookup and for lambda `UnpackCaptures` windows.
