# Loop Invariant Motion & Scalar Loop Specialization

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs`](../../../../../crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Loop optimization passes inside `crates/solix-compilation/src/phases/optimizer/bytecode_optimizer.rs` transform backward-branch loops and tight integer recurrences after initial function-level peepholes and leaf inlining have converged. These passes eliminate redundant per-iteration constant loads, convert top-tested loops into bottom-tested structures with fewer branches, fuse masked accumulator patterns after invariant hoisting, flag contiguous array-fill loops for batch native execution, and flatten binary additive self-recursion into iterative accumulator loops.

Each loop transformation runs as part of `BytecodeOptimizerPhase` only when `CompilationOptions::bytecode_optimization` is `true`, and all instruction rewrites preserve exact relative branch targets, `local_variables` PC bounds, and `exception_handlers` intervals.

> [!NOTE]
> For the surrounding function-level peephole, copy-propagation, and superinstruction pipeline that feeds into these loop passes, see [Bytecode Peephole Optimizer](bytecode_optimizer.md).

## Loop Rotation & Invariant Hoisting

In the post-inline optimization stage of `BytecodeOptimizerPhase::run`, each function first runs `rotate_bottom_tested_loops`, which restructures eligible top-tested loops so the loop condition sits at the back-edge, reducing unconditional jumps inside the hot loop body. An `optimize_peephole_passes` pass immediately normalizes the rotated control flow before `hoist_loop_invariant_constants` runs.

`hoist_loop_invariant_constants` identifies natural backward-jump loops and moves loop-invariant constant loads and pure invariant expressions into the loop preheader whenever their destination registers are not redefined inside the loop body and hoisting cannot alter exception or side-effect ordering. Running `hoist_loop_invariant_constants` before `fuse_post_licm_add_load_band` is essential: if `AddI32 + LoadI32(mask) + Band` were fused prematurely, the `LoadI32(mask)` constant would be trapped inside the fused `AddBandI32` pattern and could not be hoisted out of the loop. After LICM, `eliminate_common_subexpressions`, `elide_borrowed_local_arc_ops`, and another `optimize_peephole_passes` run, `fuse_post_licm_add_load_band` scans for any remaining `AddI32 + LoadI32(mask) + Band` sequences and rewrites them into `LoadI32(mask) + AddBandI32 + Nop` when the intermediate sum register is dead after the bitwise `AND`.

## Scalar Loop Specialization & Array-Fill Marking

In the final tail pass of `BytecodeOptimizerPhase::run`, `mark_array_fill_loops` inspects backward-edge `ForLoopI32` instructions whose relative offset (`src2() as i16`) equals `-1` (meaning the loop body consists of a single instruction immediately preceding `ForLoopI32`). When that preceding instruction is `OpCode::SetArray` and its index register (`src1()`) matches `ForLoopI32`'s induction register (`dst()`), while the array register, stored value register, bound register, and optional step register (`(flags & 0x80) != 0`) do not alias the induction register, `mark_array_fill_loops` sets flag bit `0x20` on `ForLoopI32`. At runtime, this bit authorizes the VM to execute the unit-stride fill as a single batch slice operation instead of dispatching per-element bytecode iterations.

> [!IMPORTANT]
> `mark_array_fill_loops` skips any `ForLoopI32` instruction that is itself a critical branch target (`critical_targets.contains(&pc_idx)`) or whose induction register aliases the array, value, bound, or step register.

## Binary Additive Self-Recursion Lowering

`transform_binary_additive_self_recursion` recognizes a specific 8-instruction, 1-parameter, reference-free, exception-handler-free function shape corresponding to pure binary additive self-recursion (`if (value <= threshold) { return value; } return self(value - step_one) + self(value - step_two);`). Specifically, it verifies a `JumpIfI32Imm` guard on register `0` (`flags == 4 || flags == 5`) jumping over `ReturnValue(r0)`, followed by two `SubI32Imm` + self `CallDirect` pairs with positive steps and an `AddI32` + `ReturnValue`.

When all structural and register-disjointness preconditions hold, the pass rewrites the 8-instruction body into a 10-instruction, 4-register iterative accumulator loop (`acc = 0; do { acc += self(value - step_one); value -= step_two; } while (...)`). This transformation halves the total number of VM call frames allocated during recursive evaluation and places the remaining recursive argument register at the top of the caller frame.

---

## References

### Uses / Redirects To
- [Optimizer Index](README.md) — Indexes loop optimization alongside the other post-emission optimizer passes.
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Documents the `BytecodeOptimizerPhase` pass order that invokes loop rotation, LICM, post-LICM fusion, array-fill marking, and recursion lowering.
- [Optimization Presets](../../project_config/optimization_presets.md) — Controls `bytecode_optimization` activation.

### Used By / Referenced From
- [Optimizer Index](README.md) — Links to `loop_optimization.md` from the optimization passes catalog.
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Delegates loop-specific pass mechanics to this specification.
