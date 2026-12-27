# Runtime Errors & Traps Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/exceptions/errors.rs`](../../../../crates/solix-runtime/src/exceptions/errors.rs), [`crates/solix-toolchain/src/commands/run.rs`](../../../../crates/solix-toolchain/src/commands/run.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

The Runtime Errors & Traps subsystem defines the deterministic failure taxonomy emitted by the Solix virtual machine, binary loader, FFI bridge, and runtime CLI orchestrator. Every abnormal termination in `solix-runtime` maps through `RuntimeError`—defined under `#![forbid(unsafe_code)]` in `exceptions/errors.rs`—to a canonical `#[repr(i32)]` `RuntimeErrorCode` (`R0000`–`R0027`). When guest code raises an unhandled exception or triggers a hardware-equivalent fault such as division by zero, null dereference, or out-of-bounds indexing, the VM either unwinds to a matching `try`/`catch` handler or surfaces the deterministic `RuntimeError` to the host embedder and CLI.

Alongside execution traps (`R0000`–`R0027`), this category documents `E0341`, the pre-execution configuration diagnostic raised by the Solix toolchain when invalid Bacon–Rajan cycle-collector parameters (such as `--cycle-threshold 0`) are supplied on the command line before [`RuntimeOptions`](../embedding/runtime_options.md) is constructed. Separating load-time, configuration-time, and execution-time traps allows embedders and IDE tooling (such as LSP diagnostic URL routing) to pinpoint whether a failure originated from CLI flags, `.slxb` packaging, or guest bytecode execution.

> [!NOTE]
> When [`VirtualMachine::execute`](../embedding/virtual_machine.md) runs a standalone program, `Ok` completion returns `0` (or the guest integer exit code), whereas an uncaught `RuntimeError` returns `RuntimeErrorCode::as_i32()` (`1`–`27`) as the process exit status.

## Error Categories

| Spec | Code Range | Focus |
| :--- | :--- | :--- |
| [Runtime Trap Codes](runtime_traps.md) | `R0000`–`R0027` | Execution, heap, bounds, cast, FFI, loader & verification traps |
| [Cycle Collector Configuration Diagnostic](cycle_config.md) | `E0341` | Invalid CLI `--cycle-threshold` / `--cycle-budget-us` flags |
| [Toolchain CLI Diagnostics](toolchain_cli.md) | `E0351`–`E0353` | Missing `--entry` symbol (`E0351`), doc write failure (`E0352`), doc source discovery failure (`E0353`) |

---

## References

### Uses / Redirects To
- [Runtime Trap Codes (`R0000`–`R0027`)](runtime_traps.md) — Complete normative reference for every `RuntimeError` variant, `RuntimeErrorCode` numeric value, trigger condition, and recovery path.
- [Cycle Collector Configuration Diagnostic (`E0341`)](cycle_config.md) — Specifies pre-flight validation of `--cycle-threshold` and `--cycle-budget-us` in `solix run` and `solix test`.
- [Toolchain CLI Diagnostics (`E0351`–`E0353`)](toolchain_cli.md) — Specifies CLI-level entrypoint (`E0351`) and documentation generator (`E0352`, `E0353`) diagnostics.

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime architecture index.
- [Diagnostics Index](../../compilation/diagnostics/README.md) — Repository-wide diagnostic catalog linking compile-time `E0xxx` codes and runtime `R00xx` traps.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — Routes `E0341` and runtime error codes to documentation anchors.
