# Bytecode Emitter Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/`](../../../../../crates/solix-compilation/src/phases/emitter/) |
| **Last Verified** | `2026-12-23` |

## Summary

The bytecode emitter is the final code-generation stage of the Solix compiler, transforming semantically bound and optimized ASTs into fixed 8-byte 64-bit register virtual machine bytecode packaged inside a [`BinaryProgram`](../../outputs/slxb_format.md). Rather than emitting stack-machine instructions that require repeated operand pushing and popping, Solix targets a register-based ISA where every function operates on a private frame of 16-bit virtual registers, enabling direct expression destination targeting, compact instruction encoding, and deterministic automatic reference counting (ARC).

Execution begins in the [Bytecode Emitter Driver](bytecode_emitter.md), which orchestrates dead-code pruning, static memory partitioning (collecting static declarations from local compilation units only), module `@init` synthesis, class vtable/itable compilation (skipping external non-prelude non-generic interfaces), function body lowering, constant pool finalization, debug source-map calculation, static dependency linking, and public API export serialization. As each function body is lowered, the driver coordinates specialized subsystems for [Sliding Register Allocation](register_allocator.md), [Constant Pool Deduplication](constant_pool.md), [Control Flow & Loop Lowering](control_flow.md), [Object Model Lowering](object_model.md), and [Closure & Lambda Lowering](closures.md).

> [!NOTE]
> All emitted instructions target the 64-bit fixed-width instruction words defined in the [Runtime VM ISA](../../../runtime/execution/isa.md), and every compile-time capacity limit—such as constant pool overflow (`E0301`), frame register overflow (`E0302`), call argument overflow (`E0303`), 32-bit jump offset overflow (`E0304`), and 16-bit direct-call function IDs (`E0311`)—is documented in [Emission Diagnostics](../../diagnostics/emission_errors.md).

Cross-cutting runtime guarantees are woven directly into the emission pass rather than deferred to post-processing. The emitter tracks reference-typed registers in `CompiledFunction::reference_registers`, inserts deterministic retain/release pairs through [Deterministic ARC Insertion](arc_insertion.md) (including discarded overloaded `Unary`/`Binary` statement results), lowers class binary/unary/subscript (`[]`) operator overloads via `CallDirect` or verified `CallExtern` while preserving `EqRef`/`NeqRef` for unoverloaded external classes, records zero-cost unwind ranges via [Zero-Cost Exception Handler Tables](exception_tables.md), and mangles external package references with content-addressed SHA-256 digests in the [Content-Addressed External Mangler](external_mangler.md).

## Emitter Modules

| Module | Responsibility |
| :--- | :--- |
| [Bytecode Emitter Driver](bytecode_emitter.md) | Top-level `emit_context` orchestration, `Emitter<'ctx>` expression lowering, and `BinaryProgram` assembly |
| [Closures Lowering](closures.md) | Free-variable capture analysis, `@lambda_<id>` synthesis, and `PackClosure` / `UnpackCaptures` emission |
| [Control Flow Lowering](control_flow.md) | Structured branches, loops, single-pass jump backpatching, and non-local exit ARC cleanup |
| [Object Model Lowering](object_model.md) | `CompiledClass` vtable/itable compilation, `weak` fields, tuples, typed arrays, and virtual dispatch |
| [Static Layout](static_layout.md) | Module `VirtualHeap` static slot assignment and `@init` (Function ID `0`) synthesis |
| [Register Allocator](register_allocator.md) | 16-bit per-frame virtual register allocation, scratch recycling, and contiguous call windows |
| [Constant Pool](constant_pool.md) | Deduplicated `i64`, bit-exact `f64`, and UTF-8 `String` literal pool management |
| [ARC Insertion](arc_insertion.md) | Deterministic `IncRef` / `DecRef` placement across assignments, overwrites, block-expression ownership transfers, and scope exits |
| [Exception Tables](exception_tables.md) | Sorted `[try_start, try_end) -> handler_pc` `ExceptionHandlerEntry` emission |
| [External Mangler](external_mangler.md) | `<pkg>#<sha256_16>` content-addressed symbol mangling for dynamic dependencies |
| [Static Linker](static_linker.md) | Reachability pruning, standalone static dependency merging, `tracing::debug!` pruning metrics, and `AttributeMetadataTable` target relocation into unified `.slxb` v1.3 modules |
| [API Export](api_export.md) | Section 6 `ExportManifest` (including `attributes`), Section 7 compressed `ProgramAst` (`SLXAST01`), and Section 8 `AttributeMetadataTable` serialization |

---

## References

### Uses / Redirects To
- [Bytecode Emitter Driver](bytecode_emitter.md) — Explains `emit_context` pass ordering, `Emitter<'ctx>` destination-driven expression lowering, and `BinaryProgram` construction.
- [Closures Lowering](closures.md) — Specifies AST free-variable capture analysis, `@lambda_<id>` function synthesis, and `PackClosure` / `UnpackCaptures` emission.
- [Control Flow Lowering](control_flow.md) — Details `LoopContext` tracking, signed 32-bit jump backpatching, `finally` inlining, lexical ARC drops on `break`/`continue`/`return`, and `BlockRangeEntry` recording for attributed `{ ... }` blocks (`block_index_by_span`).
- [Object Model Lowering](object_model.md) — Documents `compile_class_layout`, vtable/itable generation, `FLAG_WEAK` field access, `AllocArray`, and `AllocTuple`.
- [Static Layout](static_layout.md) — Describes deterministic static slot allocation and `@init` module initializer synthesis.
- [Register Allocator](register_allocator.md) — Specifies lexical scope register binding, `BTreeSet` scratch recycling, and contiguous call window reservation.
- [Constant Pool](constant_pool.md) — Documents `ConstantPoolBuilder` deduplication for `i64`, `f64`, and UTF-8 strings within the 16-bit index limit.
- [ARC Insertion](arc_insertion.md) — Explains deterministic `IncRef` and `DecRef` placement rules for reference-counted values.
- [Exception Tables](exception_tables.md) — Details zero-cost exception handler table construction and `finally` block stack unwinding.
- [External Mangler](external_mangler.md) — Specifies `<pkg>#<sha256_16>::<Symbol>` external link operand formatting, prelude symbol exclusion (`is_builtin_prelude_symbol`), and `CallExtern` dispatch for leaf external classes.
- [Static Linker](static_linker.md) — Documents reachability analysis and static dependency merging into standalone binaries.
- [API Export](api_export.md) — Explains `ExportManifest` and compressed AST metadata serialization for downstream consumers.
- [SLXB Format](../../outputs/slxb_format.md) — Defines the binary container layout produced by the emitter pipeline.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — Defines the 64-bit instruction formats (`Format A/B/C/Call`) targeted by the emitter.
- [Emission Errors](../../diagnostics/emission_errors.md) — Catalogs `E0301`–`E0314` and `E9001` diagnostics raised during emission.

### Used By / Referenced From
- [Pipeline Index](../README.md) — Positions the bytecode emitter as the final compilation phase following semantic binding and optimization.
- [Runtime Loader](../../../runtime/loader/binary_loader.md) — Consumes the emitted `BinaryProgram` and `.slxb` sections for verification and execution.
