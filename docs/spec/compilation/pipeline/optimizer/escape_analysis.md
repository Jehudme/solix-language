# ARC Escape Analysis (`escape_analysis.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/optimizer/escape_analysis.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/escape_analysis.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`escape_analysis.rs` (`crates/solix-compilation/src/phases/optimizer/escape_analysis.rs`) implements flow-sensitive escape classification, Scalar Replacement of Aggregates (SRA) for non-escaping plain-old-data (`POD`) objects, and Automated Reference Counting (ARC) elision on compiled bytecode functions. It executes as the opening stage of [`BytecodeOptimizerPhase`](bytecode_optimizer.md) whenever `CompilationOptions::bytecode_optimization` is enabled, precomputing lightweight constructor and getter summaries via `EscapeFunctionSummaries::from_functions` (sequentially below `16` functions, in parallel with Rayon at `16` or more).

Because Solix manages heap objects through deterministic ARC rather than a tracing-only collector, eliminating unnecessary heap allocations and reference-count traffic yields immediate latency and throughput gains. When escape analysis proves that a newly allocated `POD` class instance never leaves the current function frame, `apply_scalar_replacement` decomposes its fields into local scalar registers and removes the `AllocObject` instruction entirely. For heap references that remain allocated, `apply_arc_elision` and downstream `FLAG_MOVE` fusion strip redundant `IncRef`/`DecRef` pairs along verified non-escaping paths.

> [!NOTE]
> `EscapeFunctionSummaries::from_functions` gates Rayon parallel iteration behind `PARALLEL_ESCAPE_THRESHOLD = 16`, avoiding thread-pool startup overhead on small modules while avoiding full `CompiledFunction` table clones before per-function optimization begins in [`BytecodeOptimizerPhase`](bytecode_optimizer.md).

## Escape Classification & Instruction Sinks

`classify_allocations` scans each `AllocObject` instruction and assigns its target register one of three `EscapeCategory` states: `NoEscape` (strictly local to the function frame and eligible for SRA), `ArgEscape` (passed only to non-escaping or borrowed parameters), or `GlobalEscape` (must remain heap-allocated). Before tracing dataflow, `classify_allocations` filters out non-`POD` classes: any class with a `destructor_id`, a `base_vtable_id`, a non-empty `itable`, or any `reference_field_offsets` or `weak_field_offsets` is immediately marked `GlobalEscape`. Allocations enclosed by backward-jump loops when the function has non-empty `exception_handlers` are also conservatively marked `GlobalEscape`.

For surviving `POD` candidates, forward CFG dataflow tracks register aliases using the shared dense `RegisterBitSet` from [`bytecode_optimizer.rs`](bytecode_optimizer.md) and invokes `evaluate_instruction_escape` at every instruction. An alias triggers `GlobalEscape` if it is returned (`ReturnValue`), thrown (`Throw`), stored into an object field (`SetField`, `SetFieldI32`, `SetFieldF64`), stored into an array (`SetArray`), written to a static slot (`SetStatic`, `SetStaticDirect`, `SetStaticGlobal`), passed to dynamic or external calls (`CallVirtual`, `CallInterface`, `CallVirtualDirect`, `CallExtern`, `CallNativeDirect`), captured in a closure (`PackClosure`), packed into a tuple (`AllocTuple`), or inspected by runtime type checks (`Instanceof`, `CastCheck`, `TupleInstanceof`).

## Scalar Replacement of Aggregates (SRA)

`apply_scalar_replacement` runs in a fixed-point loop over `NoEscape` allocations ordered by program counter, invoking `try_scalar_replace_one` until no further replacements succeed. To eliminate constructor and accessor overhead without interprocedural aliasing hazards, `EscapeFunctionSummaries` pre-identifies pure forwarding constructors (`analyze_forwarding_constructor`, which contain only `SetField` from parameter registers to `this` plus `Mov`/`Nop`/`Return`) and pure single-field getters (`analyze_forwarding_getter`, which contain only `GetField` from `this`, optional `IncRef`/`Mov`, and `ReturnValue` with no exception handlers).

Before mutating any instruction, `try_scalar_replace_one` pre-validates all constructor argument producers, forwarding getter calls, and direct `GetField`/`SetField` accesses within the allocation's enclosing loop or function bounds. Once validated, the `AllocObject`, constructor `CallDirect`, and field-access instructions are rewritten to read and write dedicated scalar registers, completely eliminating heap allocation and stack-to-heap marshaling for temporary `POD` structs and wrappers.

## Non-Escaping ARC Elision & Ownership Transfer

After scalar replacement, `apply_arc_elision` removes paired `IncRef` and `DecRef` instructions on non-escaping local aliases. Starting from each `IncRef`, the pass scans forward up to `48` instructions (`start_index + 1..min(start_index + 48, instruction_count)`) looking for a matching `DecRef` on the same register. It permits forward conditional branch diamonds provided all forward targets remain within the window and no external jump lands inside the span (`collect_arc_branch_targets`), but aborts if it encounters `Return`, `ReturnValue`, `Exit`, `Throw`, `Switch`, backward branches, any call or heap-mutation opcode that could alias or release the referenced object, or any throwing instruction when `target_register` is tracked in `function.reference_registers` or an enclosing `try` handler.

To eliminate additional ARC traffic on escaping stores, [`BytecodeOptimizerPhase`](bytecode_optimizer.md) complements `apply_arc_elision` with `FLAG_MOVE` (`0x80`) store fusion: when a `SetField` or `SetArray` storing a reference register is immediately followed by a `DecRef` of that same register, the optimizer sets `FLAG_MOVE` on the store instruction and removes the trailing `DecRef`, transferring ownership directly into the heap slot without an intermediate decrement.

> [!IMPORTANT]
> `apply_arc_elision` never elides `IncRef`/`DecRef` across function calls, exception-throwing boundaries, or external branch targets, preserving deterministic destruction order for classes with `~ClassName()` destructors.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Indexes `escape_analysis.rs` as part of the post-emission optimization pipeline.
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Invokes `apply_scalar_replacement` and `apply_arc_elision` and performs `FLAG_MOVE` store fusion.
- [Optimization Presets](../../project_config/optimization_presets.md) — Controls `bytecode_optimization` activation across optimization levels.

### Used By / Referenced From
- [Optimizer Index](README.md) — Links to `escape_analysis.md` from the optimization passes catalog.
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Calls `EscapeFunctionSummaries::from_functions`, `apply_scalar_replacement`, and `apply_arc_elision` at the start of `BytecodeOptimizerPhase`.
