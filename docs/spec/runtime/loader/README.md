# Runtime Loader Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/context.rs`](../../../../crates/solix-runtime/src/context.rs), [`crates/solix-runtime/src/verifier.rs`](../../../../crates/solix-runtime/src/verifier.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Runtime Loader pipeline transforms one or more `.slxb` compiled binaries or extracted `.slxp` package payloads into a verified, relocated `RuntimeContext` ready for VM execution. Because Solix supports multi-module dynamic linking, content-addressed external packages, and native C-ABI shared libraries, the loader must establish memory-safety, cryptographic-integrity, and symbol-uniqueness guarantees before any guest instruction is dispatched.

The pipeline proceeds through five sequential stages. First, the [Binary Container Loader](binary_loader.md) deserializes raw `.slxb` byte streams with strict bounds checking, detects duplicate global definitions, and relocates static slots, function tables, and class vtables into a unified address space. In parallel with multi-binary ingestion, [Load-Time Dependency & Native Verification](dependency_verification.md) performs a breadth-first traversal of declared package dependencies and validates both bytecode SHA-256 digests and host shared-library checksums. Once all units and native libraries are assembled, the [Pre-Execution Bytecode Verifier](bytecode_verifier.md) proves register-window, branch-target, pool, static-slot, and object-field bounds across every function before sentinel `Return` instructions are appended.

> [!IMPORTANT]
> Every parsing, relocation, dependency-checking, and verification module in `solix-common` and `solix-runtime` (`binary.rs`, `project.rs`, `context.rs`, and `verifier.rs`) is compiled with `#![forbid(unsafe_code)]`. Only after those pure-Rust proofs succeed does `VirtualMachine` transition into `#![deny(unsafe_op_in_unsafe_fn)]` execution paths.

After `RuntimeContext` construction completes, [Topological `@init` Static Initialization](static_initialization.md) orders module static initializers post-order across dependency edges so every dependency's static fields are populated before dependent modules observe them. Finally, [Entrypoint Discovery & Signature Validation](entry_resolution.md) resolves the target `Main::main` or `--entry` symbol, validates its visibility and signature, packs CLI arguments if requested, and hands control to the execution engine.

## Loader Pipeline

| Stage | Purpose |
| :--- | :--- |
| [Binary Loader](binary_loader.md) | Parses `.slxb`/`.slxp`, interns constants & relocates modules |
| [Dependency Verification](dependency_verification.md) | SHA-256 package & native library validation |
| [Bytecode Verifier](bytecode_verifier.md) | Bounds-checks opcodes, registers, jumps & pools |
| [Static Initialization](static_initialization.md) | Topological post-order `@init` evaluation |
| [Entry Resolution](entry_resolution.md) | Resolves `Main::main` / `--entry` (`R0008`, `R0020`) |

---

## References

### Uses / Redirects To
- [Binary Container Loader](binary_loader.md) — Deserializes `.slxb` payloads via checked `BinaryProgram::from_bytes`, computes single-pass `content_sha256`, interns strings, and relocates multi-binary tables (`R0013`, `R0024`).
- [Load-Time Dependency & Native Verification](dependency_verification.md) — Runs BFS dependency resolution, validates `<pkg>#<sha256_16>` hashes and native library SHA-256 digests, and documents `--no-verify` (`R0023`, `R0025`).
- [Pre-Execution Bytecode Verifier](bytecode_verifier.md) — Audits every `CompiledFunction` via `verify_program_with_classes` for opcode, register, jump, pool, static, and field-offset invariants prior to sentinel `Return` insertion (`R0010`, `R0012`, `R0013`).
- [Topological `@init` Static Initialization](static_initialization.md) — Orders and executes `@init` static initializers post-order across dependencies during `VirtualMachine::new_initialized`.
- [Entrypoint Discovery & Signature Validation](entry_resolution.md) — Resolves `Main::main` or `--entry`, enforces `public` visibility and CLI parameter/return contracts, and injects `string[] args` (`R0008`, `R0020`).
- [Execution ISA](../execution/isa.md) — Defines the 64-bit instruction encodings and opcode semantics audited by the bytecode verifier.
- [Runtime Traps](../errors/runtime_traps.md) — Documents all loader and execution trap codes including `R0008`, `R0013`, `R0020`, and `R0023`–`R0025`.

### Used By / Referenced From
- [Runtime Index](../README.md) — References this loader index as the first stage of the runtime specification hierarchy.
- [Runtime Context](../embedding/runtime_context.md) — Describes the host-facing `RuntimeContext` struct whose `new` constructor orchestrates the loader pipeline.
- [Toolchain Run Command](../../toolchain/commands/run.md) — Invokes the loader pipeline when executing compiled `.slxb` or `.slxp` artifacts from the CLI.
- [Toolchain Test Command](../../toolchain/commands/test.md) — Invokes the loader pipeline with `TestRunner::test` entrypoint resolution.
- [DAP Launch](../../toolchain/services/dap/session_and_launch.md) — Configures debugged target loading, verification, and entrypoint attachment through the loader pipeline.
