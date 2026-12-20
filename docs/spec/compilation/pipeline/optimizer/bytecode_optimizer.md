# Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`BytecodeOptimizerPhase` in `crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs` runs post-emission over the emitted `BinaryProgram` whenever `CompilationOptions::bytecode_optimization` is `true`. Its goal is to shrink register pressure, collapse multi-instruction idioms into single VM superinstructions, eliminate redundant moves and ARC operations, and specialize leaf calls before `.slxb` serialization or JIT compilation.

To avoid thread-pool startup overhead on small modules, `BytecodeOptimizerPhase::run`, `EscapeFunctionSummaries::from_functions`, and `build_leaf_inline_candidates` execute sequentially when `functions.len() < 16` (`PARALLEL_OPTIMIZE_THRESHOLD`) and switch to Rayon parallel iteration (`par_iter` / `par_iter_mut`) at `16` or more functions. Every function first passes through `optimize_function`, followed by up to three rounds of cross-function leaf inlining, a final [loop optimization](loop_optimization.md) and peephole convergence pass, and tail-call and primitive-field specialization.

> [!NOTE]
> `elide_borrowed_local_arc_ops` and `eliminate_dead_pack_closures` iterate over each instruction's read operands via `for_each_read_reg` (O(1) per instruction) rather than scanning `0..num_registers`. Loop-specific transformations inside `bytecode_optimizer.rs`—including loop rotation, invariant hoisting, array-fill marking, and binary additive self-recursion lowering—are specified in [Loop Invariant Motion & Scalar Loop Specialization](loop_optimization.md).

## Function-Level Pass Pipeline & Peephole Convergence

```mermaid
flowchart TD
    Start["BytecodeOptimizerPhase::run (bytecode_optimization == true)"] --> Escape["Build EscapeFunctionSummaries"]
    Escape --> PerFn["Per-Function optimize_function (seq < 16, Rayon >= 16)"]

    subgraph fn_pipe ["optimize_function(func)"]
        direction TB
        F1["apply_scalar_replacement + apply_arc_elision"] --> F2["elide_redundant_arc_ops"]
        F2 --> F3["optimize_peephole_passes (up to 6 fixpoint iterations)"]
        F3 --> F4["elide_borrowed_local_arc_ops + elide_fresh_null_set_fields + propagate_entry_constants"]
        F4 --> F5["optimize_peephole_passes (fixpoint <= 6)"]
        F5 --> F6["hoist_loop_invariant_constants + eliminate_common_subexpressions"]
        F6 --> F7["eliminate_dead_pack_closures (+ elide_redundant_arc_ops if changed)"]
        F7 --> F8["specialize_diamond_pack_closure_calls (up to 4 iterations)"]
        F8 --> F9["optimize_peephole_passes (fixpoint <= 6)"]
    end

    PerFn --> InlineCheck{"has_call_direct && has_inlinable_leaf?"}
    InlineCheck -- "Yes (up to 3 rounds)" --> Inline["inline_leaf_functions + re-run optimize_function on changed callers"]
    Inline -- "changed && round < 3" --> Inline
    Inline -- "converged" --> FinalLoops
    InlineCheck -- "No" --> FinalLoops

    subgraph final_stage ["Post-Inline Loop & Tail Passes"]
        direction TB
        FinalLoops["rotate_bottom_tested_loops -> optimize_peephole_passes (fusion=true)"] --> FinalLICM["hoist_loop_invariant_constants -> CSE -> elide_borrowed_local_arc_ops -> peephole"]
        FinalLICM --> FinalPost["fuse_post_licm_add_load_band -> propagate_entry_constants -> transform_binary_additive_self_recursion"]
        FinalPost --> Tail["mark_array_fill_loops -> lower_tail_calls -> specialize_primitive_field_accesses"]
    end

    Tail --> Sync["Sync functions_by_source (if emit_export_metadata)"]
```

Inside `optimize_function`, each `CompiledFunction` executes a fixed sequence of passes: [scalar replacement (`apply_scalar_replacement`) and ARC elision (`apply_arc_elision`)](escape_analysis.md), `elide_redundant_arc_ops`, an initial `optimize_peephole_passes` pass, `elide_borrowed_local_arc_ops`, `elide_fresh_null_set_fields`, `propagate_entry_constants`, a second `optimize_peephole_passes` pass, `hoist_loop_invariant_constants`, `eliminate_common_subexpressions`, dead `PackClosure` elimination (`eliminate_dead_pack_closures` followed by `elide_redundant_arc_ops` when any closure is removed), up to four iterations of `specialize_diamond_pack_closure_calls`, a final `optimize_peephole_passes` pass, `elide_dead_mov_arc_triples` (removing straight-line `Mov` + `IncRef` + `DecRef` triples left by inlining and copy propagation), and `prune_unowned_reference_registers` (removing non-parameter, non-catch registers with no owning writes or ARC ops from `reference_registers` and `try_ref_regs`).

`optimize_peephole_passes` wraps the instruction stream in `IntermediateInstruction` records tracking `original_pc`, `covered_original_pcs`, and `jump_target_old_pc`, using a dense `pub(super) RegisterBitSet` (two inline `u64` words for `<= 128` registers plus overflow storage) and a reusable epoch-stamped `DeadnessScratch` buffer to avoid per-query heap allocations during forward CFG liveness checks (`is_dead_after_use` and `is_dead_after_use_raw`). It runs up to `6` convergent passes (`max_passes = 6`), performing `propagate_block_copies`, `propagate_single_def_copies`, `Nop` stripping, dead `Mov` and dead `Load*` elimination (`is_dead_after_use`), dead jump threading, and algebraic constant folding. Complementary passes constant-fold literal numeric casts and elide widening same-representation integer casts during emission, include `AddF64Imm`/`SubF64Imm`/`MulF64Imm` in `eliminate_common_subexpressions` (after `propagate_entry_constants` in final loop passes), and seed `elide_borrowed_local_arc_ops` with non-reassigned reference parameters and immortal constant arrays while filtering exception-handler registers per register instead of skipping the entire function. Whenever instructions are removed or fused, `optimize_peephole_passes` remaps every relative jump offset, `SourceMapEntry`, `local_variables` PC range, and `exception_handlers` range against the surviving stream indices.

## Superinstruction Fusion & Modulo Magic

During peephole convergence, adjacent instructions in straight-line basic blocks (verified free of critical branch targets via `collect_critical_targets`) are fused into compact VM superinstructions. Arithmetic operations with small `LoadI32` immediates fuse into `AddI32Imm`, `SubI32Imm`, `MulI32Imm`, and `ModI32Imm`; at runtime, `ModI32Imm` with positive divisors `< 1024` indexes the precomputed `MOD_MAGIC_TABLE` in `crates/solix-runtime/src/vm/fast.rs` to replace integer division with multiply-shift arithmetic. Conditional branches fuse with comparisons and constants into `JumpIfLtI32`..`JumpIfNeqI32` and `JumpIfI32Imm`.

Bitwise-masked additions fuse into `AddBandI32` both during peephole passes and in `fuse_post_licm_add_load_band` after loop-invariant constant hoisting, while floating-point multiply-add sequences fuse into `MulAddF64`. Store instructions followed immediately by `DecRef` on the stored reference register fuse into `SetField` or `SetArray` with `FLAG_MOVE` (`0x80`) set in the instruction flags byte, transferring ownership without an extra decrement.

### Concrete `.slxasm` Before / After Example

For an arithmetic-and-compare snippet (`if ((x + 1) % 7 < limit) { ... }`) plus an owned field store (`obj.child = new Node()`), peephole fusion collapses temporary immediate loads, fused comparisons, and store-release pairs:

```text
; Before BytecodeOptimizerPhase (unoptimized emission)
0000  LOAD_I32         r3, 1
0001  ADD_I32          r4, r0, r3
0002  LOAD_I32         r5, 7
0003  MOD_I32          r6, r4, r5
0004  LT_I32           r7, r6, r1
0005  JUMP_IF_FALSE    r7, @0009 (+4)
0006  ALLOC_OBJECT     r8, vtable:2, size:16B
0007  SET_FIELD        r2, r8, offset:8
0008  DEC_REF          r8
0009  RETURN

; After BytecodeOptimizerPhase (superinstructions + FLAG_MOVE + primitive specialization)
0000  ADD_I32_IMM      r4, r0, +1
0001  MOD_I32_IMM      r6, r4, +7             ; uses MOD_MAGIC_TABLE (divisor < 1024)
0002  JUMP_IF_GTE_I32  r6, r1, @0005 (+3)     ; inverted compare+branch fusion
0003  ALLOC_OBJECT     r8, vtable:2, size:16B
0004  SET_FIELD        r2, r8, offset:8       ; flags |= 0x80 (FLAG_MOVE), DEC_REF elided
0005  RETURN
```

## Leaf Inlining, Closure Specialization & Tail Passes

After initial per-function optimization, if the program contains both `CallDirect` sites and eligible leaf functions (`exception_handlers.is_empty()`, `param_count > 0`, `1..=8` instructions, and either a constructor symbol or—when `inline_threshold > 0`—a pure reference-free non-`main` function), `BytecodeOptimizerPhase` runs up to `3` rounds of `build_leaf_inline_candidates` and `inline_leaf_functions`, re-running `optimize_function` on any modified caller.

Following the final loop and peephole convergence passes, `BytecodeOptimizerPhase` executes three tail passes across all functions: `mark_array_fill_loops`, `lower_tail_calls` (converting eligible tail `CallDirect` + `Return`/`ReturnValue` pairs into `TailCallDirect` using `func_has_refs`), and `specialize_primitive_field_accesses` (lowering generic `GetField`/`SetField` on known `int32` and `float64` fields to `GetFieldI32`, `GetFieldF64`, `SetFieldI32`, and `SetFieldF64`). For executable binaries (`TargetKind::Executable` with `entry_point_id`), `prune_dead_functions_post_opt` then removes helpers, constructors, lambdas, and unused `vtable`/`itable` methods orphaned by scalar replacement, inlining, or dead-closure elimination (marking pruned slots as `u32::MAX` and preserving live destructors and invoked virtual/interface slots). When `emit_export_metadata` is enabled, `functions_by_source` is synchronized with the optimized `program.functions`.

> [!IMPORTANT]
> If `CompilationOptions::bytecode_optimization` is `false`, `BytecodeOptimizerPhase::run` returns `Ok(())` immediately without modifying `emission_artifacts.program`.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Places `BytecodeOptimizerPhase` as the post-emission bytecode optimization stage.
- [ARC Escape Analysis (`escape_analysis.rs`)](escape_analysis.md) — Specifies `apply_scalar_replacement` and `apply_arc_elision` invoked at the start of `optimize_function`.
- [Loop Invariant Motion & Scalar Loop Specialization](loop_optimization.md) — Specifies the loop rotation, LICM, array-fill, and additive recursion passes executed by `BytecodeOptimizerPhase`.
- [Optimization Presets](../../project_config/optimization_presets.md) — Controls `bytecode_optimization` and `inline_threshold` defaults.

### Used By / Referenced From
- [Optimizer Index](README.md) — Indexes `bytecode_optimizer.rs` as the post-emission bytecode optimizer.
- [Pipeline Index](../README.md) — Documents `BytecodeOptimizerPhase` execution after `EmitterPhase`.
