# Optimization Passes Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/optimizer/`](../../../../../../crates/solix-compilation/src/phases/optimizer/) |
| **Last Verified** | `2026-12-03` |

## Summary
Indexes AST-level and bytecode-level optimization passes executed under `optimization_level >= 1` and executable release builds.

## Optimization Passes

| Pass | Phase Stage | Target |
| :--- | :--- | :--- |
| [AST Inliner](ast_inliner.md) | Pre-Emission AST | Expands eligible bodies up to `inline_threshold` |
| [Monomorphizer](monomorphizer.md) | Binder / Pre-Emission | Specializes generic classes & methods |
| [Bytecode Optimizer](bytecode_optimizer.md) | Post-Emission Bytecode | Peepholes, jump threading & modulo magic |
| [Loop Optimization](loop_optimization.md) | Bytecode Optimizer | LICM & additive recursion lowering |
| [Escape Analysis](escape_analysis.md) | Pre/Post-Emission | `FLAG_MOVE` & elided ARC refcount traffic |
| [Dead Code Elimination](dead_code_elimination.md) | Emission Reachability | Strips unreachable declarations on executables |

---

## References

### Uses / Redirects To
- [AST Function & Method Inliner (`ast_inliner.rs`)](ast_inliner.md) — Inlines small/eligible functions marked `inline` or below `CompilationOptions::inline_thre
- [Generic Blueprint Monomorphizer (`monomorphizer.rs`)](monomorphizer.md) — Instantiates specialized concrete classes and methods from generic templates (`<Type>`) on
- [Bytecode Peephole Optimizer (`bytecode_optimizer.rs`)](bytecode_optimizer.md) — Executes constant folding, dead jump threading, register copy propagation, post-LICM `AddB
- [Loop Invariant Motion & Scalar Loop Specialization](loop_optimization.md) — Hoists loop-invariant computations, flattens binary additive self-recursion into accumulat
- [ARC Escape Analysis (`escape_analysis.rs`)](escape_analysis.md) — Identifies non-escaping local temporaries and ownership transfers (`FLAG_MOVE`) to elimina
- [AST & Bytecode Dead Code Elimination (`ast_dce.rs`, `reachability.rs`)](dead_code_elimination.md) — Prunes unreferenced classes, static globals, methods, and unreachable functions when compi
- [Optimization Presets](../../project_config/optimization_presets.md) — Controls pass activation (`0..=3`).
- [Target Kinds](../../project_config/target_kinds.md) — Determines `strip_dead_code` defaults.

### Used By / Referenced From
- [Pipeline Index](../README.md) — Standard compilation pipeline.
- [Emitter Index](../emitter/README.md) — Emits optimized bytecode streams.
- [Generics Guide](../../../../guide/10_generics.md) — Monomorphization showcase.
