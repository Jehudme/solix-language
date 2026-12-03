# Bytecode Emitter Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/phases/emitter/`](../../../../../../crates/solix-compilation/src/phases/emitter/) |
| **Last Verified** | `2026-12-03` |

## Summary
Lowers bound & optimized ASTs into fixed 8-byte 64-bit Register VM bytecode (`BinaryProgram`), metadata, and API exports.

## Emitter Modules

| Module | Responsibility |
| :--- | :--- |
| [Bytecode Emitter Driver](bytecode_emitter.md) | Top-level emission pipeline |
| [Closures Lowering](closures.md) | Lambdas & `PackClosure`/`UnpackCaptures` |
| [Control Flow Lowering](control_flow.md) | Branches, loops & lexical scope drops |
| [Object Model Lowering](object_model.md) | Objects, `weak` fields & virtual dispatch |
| [Static Layout](static_layout.md) | Static slot indices & `@init` synthesis |
| [Register Allocator](register_allocator.md) | 64-bit register windows & ref bitmasks |
| [Constant Pool](constant_pool.md) | Deduplicated `i64`/`f64`/`string` literals |
| [ARC Insertion](arc_insertion.md) | Deterministic `IncRef`/`DecRef` placement |
| [Exception Tables](exception_tables.md) | Zero-cost `ExceptionHandlerEntry` emission |
| [External Mangler](external_mangler.md) | `<pkg>#<sha256_16>` content-addressed symbols |
| [Static Linker](static_linker.md) | Standalone static dependency merging |
| [API Export](api_export.md) | `ExportManifest` & Section 7 AST serializer |

---

## References

### Uses / Redirects To
- [Bytecode Emitter Driver (`emitter.rs`, `pipeline.rs`)](bytecode_emitter.md) — Orchestrates emission of static initializers (`@init`), classes, functions, constant pools
- [Closure & Lambda Lowering (`closures.rs`)](closures.md) — Computes lambda free-variable captures, emits stateless `FnPtr` references for empty captu
- [Control Flow & Loop Lowering (`control_flow.rs`)](control_flow.md) — Lowers `if`/`else`, `switch`, `for`, `while`, `do..while`, `break`, and `continue` with ba
- [Object Allocation, Fields & Dispatch Emission (`object_model.rs`)](object_model.md) — Emits `AllocObject`, constructor chaining (`: super`), `GetField`/`SetField` (including `F
- [Static Partition & `@init` Layout (`static_layout.rs`)](static_layout.md) — Assigns deterministic `VirtualHeap` static slot indices and synthesizes topological depend
- [Sliding Register Allocator (`register_allocator.rs`)](register_allocator.md) — Allocates local variables and expression temporaries within 16-bit per-frame registers whi
- [Constant Pool Builder (`constant_pool.rs`)](constant_pool.md) — Deduplicates `i64`, `f64`, and UTF-8 `String` literals into immutable `ConstantPool` indic
- [Deterministic ARC `IncRef`/`DecRef` Insertion](arc_insertion.md) — Inserts deterministic retain/release instructions at copies, overwrites, block exits, `ret
- [Zero-Cost Exception Handler Tables (`exceptions.rs`)](exception_tables.md) — Builds `[try_start, try_end) -> handler_pc` sorted `ExceptionHandlerEntry` records pairing
- [Content-Addressed External Mangling (`external_mangler.rs`)](external_mangler.md) — Generates `<pkg>#<sha256_16>::<Symbol>(<params>)` external link operands and `@`-prefixed 
- [Static Dependency Bundling (`reachability.rs`)](static_linker.md) — Merges statically linked library bytecode containers directly into unified standalone `.sl
- [Library API Metadata Serializer (`export_api.rs`)](api_export.md) — Populates Section 6 `ExportManifest` and Section 7 compressed `ProgramAst` (`SLXAST01`) wh
- [SLXB Format](../../outputs/slxb_format.md) — Target container binary format.
- [Runtime VM ISA](../../../runtime/execution/isa.md) — 8-byte opcode encoding.
- [Emission Errors](../../diagnostics/emission_errors.md) — `E0301`–`E0314` diagnostics.

### Used By / Referenced From
- [Pipeline Index](../README.md) — Final code generation stage.
- [Runtime Loader](../../../runtime/loader/binary_loader.md) — Loads emitted `.slxb` artifacts.
