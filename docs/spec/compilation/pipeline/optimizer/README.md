# Optimization Passes Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/optimizer/`](../../../../../crates/solix-compilation/src/phases/optimizer/) |
| **Last Verified** | `2026-12-23` |

## Summary

The Solix compiler organizes optimization across three coordinated stages of the compilation pipeline rather than a single monolithic pass. During semantic binding, [`GenericBlueprintRegistry`](monomorphizer.md) instantiates concrete specializations of generic classes on demand so downstream layout, type checking, and bytecode emission operate exclusively on monomorphic types with known field offsets and vtable identifiers. Before bytecode emission begins, [`AstInlinerPhase`](ast_inliner.md) expands eligible small functions, methods, and local lambdas at the AST level up to `CompilationOptions::inline_threshold`, while [`enforce_and_prune_ast`](dead_code_elimination.md) validates executable entrypoints and strips unreachable local declarations when `strip_dead_code` is enabled.

After `EmitterPhase` lowers the typed AST into register-based virtual machine instructions, [`BytecodeOptimizerPhase`](bytecode_optimizer.md) executes a multi-round optimization pipeline over each `CompiledFunction`. This post-emission stage begins with flow-sensitive [escape analysis and scalar replacement](escape_analysis.md) (`apply_scalar_replacement` and `apply_arc_elision`) to eliminate non-escaping `POD` heap allocations (including typed `GetFieldI32`/`GetFieldF64`/`SetFieldI32`/`SetFieldF64` accesses and loops with disjoint exception handlers) and redundant `IncRef`/`DecRef` pairs—treating `CallCallable`, `CallSymbol`, `TailCallDirect`, `EqRef`/`NeqRef`, and `CallVirtualDirect` as escaping—then converges peephole, copy-propagation, superinstruction-fusion, and [loop optimization](loop_optimization.md) passes alongside exact relative-branch and exception-table recalculation.

Pass activation and aggressiveness are governed by `CompilationOptions::optimization_level` (`0..=3`), `inline_threshold`, `bytecode_optimization`, and `strip_dead_code`. When compiling `executable` targets or running static linking, post-emission reachability in `reachability.rs` complements AST pruning by rewriting external calls to direct calls and compacting vtables across linked dependencies.

> [!NOTE]
> Preset defaults for `inline_threshold`, `bytecode_optimization`, and `strip_dead_code` across debug and release builds are defined in [Optimization Presets](../../project_config/optimization_presets.md) and [Target Kinds](../../project_config/target_kinds.md).

## Optimization Passes

| Pass | Phase Stage | Target |
| :--- | :--- | :--- |
| [Generic Blueprint Monomorphizer](monomorphizer.md) | Binder (`GenericBlueprintRegistry`) | Specializes generic classes on demand and enforces `E0216`, `E0297`, and `E0318` |
| [AST Function & Method Inliner](ast_inliner.md) | Pre-Emission AST (`AstInlinerPhase`) | Expands eligible bodies up to `CompilationOptions::inline_threshold`, preserves typed expression spans on guard-return ternaries, and logs inline decisions via `tracing` |
| [ARC Escape Analysis & Scalar Replacement](escape_analysis.md) | Post-Emission Bytecode (`escape_analysis.rs`) | Performs `NoEscape` SRA on `POD` aggregates and elides paired `IncRef`/`DecRef` ops |
| [Bytecode Peephole Optimizer](bytecode_optimizer.md) | Post-Emission Bytecode (`BytecodeOptimizerPhase`) | Executes post-link inlining (including `Throw`-safe callees), SROA, RLE with register promotion, dead-register-def elimination, CFG unreachable-block stripping, copy propagation, superinstruction fusion, `ModI32Imm`, and leaf inlining |
| [Loop Invariant Motion & Scalar Loop Specialization](loop_optimization.md) | Post-Emission Bytecode (`bytecode_optimizer.rs`) | Rotates loops, hoists invariants, marks array fills, and flattens additive recursion |
| [AST & Bytecode Dead Code Elimination](dead_code_elimination.md) | Pre-Emission & Static Linker (`ast_dce.rs`, `reachability.rs`) | Enforces `E0310` entrypoints, prunes unreachable declarations/functions, and remaps `AttributeMetadataTable` targets (`prune_dead_functions_post_opt`) |

---

## References

### Uses / Redirects To
- [Generic Blueprint Monomorphizer (`monomorphizer.rs`)](monomorphizer.md) — Specifies on-demand generic class specialization, name mangling, bounds checking, and depth enforcement (`E0318`).
- [AST Function & Method Inliner (`ast_inliner.rs`)](ast_inliner.md) — Specifies pre-emission AST inlining eligibility, guard-return flattening, `inline_threshold`, and `MAX_INLINE_DEPTH` bounds.
- [ARC Escape Analysis (`escape_analysis.rs`)](escape_analysis.md) — Specifies `EscapeCategory` classification, scalar replacement of non-escaping `POD` objects, and ARC elision.
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Specifies convergent peephole optimization, superinstruction fusion, leaf inlining, tail-call lowering, and `old_pc_to_new_pc` remapping of `CompiledFunction::block_ranges` (refreshing Section 8 `AttributeTargetKind::Block` PC bounds).
- [Loop Invariant Motion & Scalar Loop Specialization](loop_optimization.md) — Specifies loop rotation, loop-invariant constant hoisting, `ForLoopI32` array-fill marking, and additive recursion lowering.
- [AST & Bytecode Dead Code Elimination (`ast_dce.rs`, `reachability.rs`)](dead_code_elimination.md) — Specifies entrypoint validation (`E0310`), AST reachability pruning, and static-linker bytecode compaction.
- [Optimization Presets](../../project_config/optimization_presets.md) — Defines how optimization levels `0..=3` derive `inline_threshold` and `bytecode_optimization`.
- [Target Kinds](../../project_config/target_kinds.md) — Defines how `executable` vs `library` targets derive `strip_dead_code` defaults.

### Used By / Referenced From
- [Pipeline Index](../README.md) — Places `AstInlinerPhase` and `BytecodeOptimizerPhase` within the end-to-end compilation phase sequence.
- [Emitter Index](../emitter/README.md) — Documents `ast_dce.rs` and `reachability.rs` alongside bytecode emission and static linking.
- [Generics Guide](../../../../guide/10_generics.md) — Provides user-facing `.slx` examples of generic classes instantiated by the monomorphizer.
