# Runtime Loader Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/context.rs`](../../../../../crates/solix-runtime/src/context.rs), [`crates/solix-runtime/src/verifier.rs`](../../../../../crates/solix-runtime/src/verifier.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies container deserialization, dependency integrity checks, bytecode verification, static initialization ordering, and entrypoint resolution.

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
- [Binary Container Loader](binary_loader.md) — Deserializes `.slxb` and extracted `.slxp` payloads via checked `BinaryProgram::from_bytes
- [Load-Time Dependency & Native Verification](dependency_verification.md) — Validates external `<pkg>#<sha256_16>` binary hashes and host native library SHA-256 diges
- [Pre-Execution Bytecode Verifier](bytecode_verifier.md) — Audits every `CompiledFunction` prior to execution: valid opcode bytes, register indices `
- [Topological `@init` Static Initialization](static_initialization.md) — Executes `@init` static field initializers strictly post-order (dependencies before caller
- [Entrypoint Discovery & Signature Validation](entry_resolution.md) — Locates `public static` `Main::main` (or explicit `--entry` symbol), rejecting missing ent
- [Execution ISA](../execution/isa.md) — Verified opcode specifications.
- [Runtime Errors](../errors/runtime_traps.md) — Loader trap codes.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime tree.
- [Runtime Context](../embedding/runtime_context.md) — Drives container loading.
- [Toolchain Run Command](../../toolchain/commands/run.md) — Loads target binaries/packages.
- [Toolchain Test Command](../../toolchain/commands/test.md) — Resolves `TestRunner::test` entry.
- [DAP Launch](../../toolchain/services/dap/launch.md) — Attaches verifier & entry debuggee.
