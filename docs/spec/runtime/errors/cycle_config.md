# Cycle Collector Configuration Diagnostic (`E0341`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/commands/run.rs`](../../../../crates/solix-toolchain/src/commands/run.rs), [`crates/solix-runtime/src/options.rs`](../../../../crates/solix-runtime/src/options.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

Diagnostic `E0341` is a pre-execution CLI validation error emitted by `solix run` and `solix test` when the user supplies an invalid Bacon & Rajan (2001) ARC cycle-collector threshold (`--cycle-threshold 0`). Rather than allowing a zero threshold to trigger a synchronous cycle-collection scan on every single ARC reference decrement—which would degrade runtime throughput to quadratic behavior—the toolchain rejects `cycle_threshold == 0` before constructing [`RuntimeOptions`](../embedding/runtime_options.md) or instantiating [`VirtualMachine`](../embedding/virtual_machine.md).

Because [`RuntimeOptions`](../embedding/runtime_options.md) itself is a `#![forbid(unsafe_code)]` Rust API with a default `cycle_threshold` of `1024` and `cycle_budget_us: None`, `E0341` acts as the CLI boundary guard ensuring user-supplied flags remain within sane operational bounds. At the C-ABI boundary, [`solix_vm_set_cycle_threshold`](../ffi/abi_contract.md) enforces the same invariant defensively by clamping `threshold.max(1)` so native plugins cannot inadvertently set a zero threshold at runtime.

> [!NOTE]
> Disabling cycle collection entirely does not use `--cycle-threshold 0`; instead, pass `--cycle-collector off` (or `false` / `0`), which sets `RuntimeOptions::cycle_collector = false`.

## Configuration Validation & Flag Mechanics

### `E0341` — Invalid Cycle Collector Configuration

**Trigger Condition:** Raised by `crates/solix-toolchain/src/commands/run.rs` (and mirrored across `RunArgs`, `TestArgs`, and CLI flag parsing in `cli.rs`) when `--cycle-threshold` is parsed as `0`. The toolchain immediately aborts command execution with the formatted diagnostic message:

```text
[E0341] Invalid cycle collector configuration parameter: cycle threshold must be greater than zero.
```

**Behavioral Context & Recovery:** In [`VirtualMachine::release_reference`](../embedding/virtual_machine.md), whenever an object's reference count decrements to a non-zero value and `can_contain_references(header.tag)` holds, the block is marked `GcColor::Purple` and pushed onto `purple_buffer`. Once `purple_buffer.len() >= cycle_threshold`, the VM invokes `collect_cycles()` to reclaim cyclic garbage, optionally bounded in duration by `--cycle-budget-us <microseconds>` (`RuntimeOptions::cycle_budget_us`). A threshold of `0` would satisfy `purple_buffer.len() >= 0` unconditionally on every decrement.

To resolve `E0341`, supply a strictly positive integer to `--cycle-threshold` (for example `--cycle-threshold 1024`, matching the default in `RuntimeOptions::default()`), or omit the flag to inherit the default `1024` purple-root threshold. If deterministic, zero-overhead ARC without cycle detection is desired, disable the collector via `--cycle-collector off` while leaving `--cycle-threshold` at a positive value.

---

## References

### Uses / Redirects To
- [Runtime Errors Index](README.md) — Parent runtime errors group indexing `R0000`–`R0027` and `E0341`.
- [Runtime Configuration (`RuntimeOptions`)](../embedding/runtime_options.md) — Defines `cycle_collector`, `cycle_threshold`, and `cycle_budget_us` defaults.
- [Cycle Collector](../memory/cycle_collector.md) — Specifies the Bacon–Rajan purple-buffer algorithm and `cycle_budget_us` root deferral.

### Used By / Referenced From
- [Runtime Errors Index](README.md) — Parent runtime errors group.
- [Toolchain Run Command](../../toolchain/commands/run.md) — Validates `--cycle-threshold` before building `RuntimeOptions`.
- [LSP Diagnostics](../../toolchain/services/lsp/diagnostics_and_actions.md) — Maps `E0341` to this specification anchor.
