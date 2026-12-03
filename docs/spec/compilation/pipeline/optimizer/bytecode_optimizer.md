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

To avoid thread-pool startup overhead on small modules, `BytecodeOptimizerPhase::run` executes sequentially when `functions.len() < 16` (`PARALLEL_OPTIMIZE_THRESHOLD`) and switches to Rayon parallel iteration (`par_iter_mut`) at `16` or more functions. Every function first passes through `optimize_function`, followed by up to three rounds of cross-function leaf inlining, a final [loop optimization](loop_optimization.md) and peephole convergence pass, and tail-call and primitive-field specialization.

> [!NOTE]
> Loop-specific transformations inside `bytecode_optimizer.rs`—including loop rotation, invariant hoisting, array-fill marking, and binary additive self-recursion lowering—are specified in [Loop Invariant Motion & Scalar Loop Specialization](loop_optimization.md).

## Function-Level Pass Pipeline & Peephole Convergence

Inside `optimize_function`, each `CompiledFunction` executes a fixed sequence of passes: [scalar replacement (`apply_scalar_replacement`) and ARC elision (`apply_arc_elision`)](escape_analysis.md), `elide_redundant_arc_ops`, an initial `optimize_peephole_passes` pass, `elide_borrowed_local_arc_ops`, `elide_fresh_null_set_fields`, `propagate_entry_constants`, a second `optimize_peephole_passes` pass, `hoist_loop_invariant_constants`, `eliminate_common_subexpressions`, dead `PackClosure` elimination (`eliminate_dead_pack_closures` followed by `elide_redundant_arc_ops` when any closure is removed), up to four iterations of `specialize_diamond_pack_closure_calls`, and a final `optimize_peephole_passes` pass.

`optimize_peephole_passes` wraps the instruction stream in `IntermediateInstruction` records tracking `original_pc`, `covered_original_pcs`, and `jump_target_old_pc`, using a dense `RegisterBitSet` (two inline `u64` words for `<= 128` registers plus overflow storage) to avoid hash-set allocations during forward CFG liveness checks. It runs up to `6` convergent passes (`max_passes = 6`), performing `propagate_block_copies`, `propagate_single_def_copies`, `Nop` stripping, dead `Mov` and dead `Load*` elimination (`is_dead_after_use`), dead jump threading, and algebraic constant folding. Whenever instructions are removed or fused, `optimize_peephole_passes` remaps every relative jump offset, `SourceMapEntry`, `local_variables` PC range, and `exception_handlers` range against the surviving stream indices.

## Superinstruction Fusion & Modulo Magic

During peephole convergence, adjacent instructions in straight-line basic blocks (verified free of critical branch targets via `collect_critical_targets`) are fused into compact VM superinstructions. Arithmetic operations with small `LoadI32` immediates fuse into `AddI32Imm`, `SubI32Imm`, `MulI32Imm`, and `ModI32Imm`; at runtime, `ModI32Imm` with positive divisors `< 1024` indexes the precomputed `MOD_MAGIC_TABLE` in `crates/solix-runtime/src/vm/fast.rs` to replace integer division with multiply-shift arithmetic. Conditional branches fuse with comparisons and constants into `JumpIfLtI32`..`JumpIfNeqI32` and `JumpIfI32Imm`.

Bitwise-masked additions fuse into `AddBandI32` both during peephole passes and in `fuse_post_licm_add_load_band` after loop-invariant constant hoisting, while floating-point multiply-add sequences fuse into `MulAddF64`. Store instructions followed immediately by `DecRef` on the stored reference register fuse into `SetField` or `SetArray` with `FLAG_MOVE` (`0x80`) set in the instruction flags byte, transferring ownership without an extra decrement.

## Leaf Inlining, Closure Specialization & Tail Passes

After initial per-function optimization, if the program contains both `CallDirect` sites and eligible leaf functions (`exception_handlers.is_empty()`, `param_count > 0`, `1..=8` instructions, and either a constructor symbol or—when `inline_threshold > 0`—a pure reference-free non-`main` function), `BytecodeOptimizerPhase` runs up to `3` rounds of `build_leaf_inline_candidates` and `inline_leaf_functions`, re-running `optimize_function` on any modified caller.

Following the final loop and peephole convergence passes, `BytecodeOptimizerPhase` executes three tail passes across all functions: `mark_array_fill_loops`, `lower_tail_calls` (converting eligible tail `CallDirect` + `Return`/`ReturnValue` pairs into `TailCallDirect` using `func_has_refs`), and `specialize_primitive_field_accesses` (lowering generic `GetField`/`SetField` on known `int32` and `float64` fields to `GetFieldI32`, `GetFieldF64`, `SetFieldI32`, and `SetFieldF64`). When `emit_export_metadata` is enabled, `functions_by_source` is synchronized with the optimized `program.functions`.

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
