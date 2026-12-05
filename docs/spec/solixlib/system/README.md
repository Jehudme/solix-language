# System, Process & VM Control Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/`](../../../../libraries/solixlib/src/system/) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.system` package provides Solix applications with host operating-system integration, child process orchestration, system-namespace console aliasing, and live virtual machine introspection. Rather than exposing raw OS descriptors, C environment pointers, or internal VM memory structures directly, `solix.system` wraps these capabilities in ARC-managed Solix classes whose lifecycles and error semantics integrate cleanly with standard exception handling and deterministic destruction.

Responsibilities across `solix.system` divide into four operational areas. Host environment and platform queries live in [`Environment`](environment.md), which exposes process-local virtualized environment variables, platform and CPU detection, process IDs, working and temporary directory helpers, process termination, and distribution container detection. Subprocess execution is split between [`Process`](process.md)—which configures arguments, spawns OS processes, captures streams, and enforces deterministic cleanup via `~Process()`—and [`ProcessResult`](process_result.md), an immutable-by-convention record carrying the captured exit code, standard output, and standard error. Terminal I/O convenience is provided by the compile-time namespace alias `solix.system.Console` ([`Console.slx`](../../../../libraries/solixlib/src/system/Console.slx): `alias Console = solix::io::Console;`), which re-exports [`solix.io.Console`](../io/console.md) into `solix.system` with zero bytecode or FFI overhead. Finally, runtime telemetry and garbage-collection tuning are exposed through [`Vm`](vm.md) and its 56-channel [`VmMetrics`](vm_metrics.md) snapshot model.

> [!NOTE]
> All host-facing operations in [`Environment`](environment.md), [`Process`](process.md), and [`Vm`](vm.md) delegate through `private static native` bindings into [`sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) inside the `__native_solixlib` companion crate ([Native Companion](../packaging/native_companion.md)). Pure Solix declarations such as [`ProcessResult`](process_result.md), [`VmMetrics`](vm_metrics.md), and the `solix.system.Console` alias (`alias Console = solix::io::Console;` targeting [`solix.io.Console`](../io/console.md)) execute with zero FFI overhead of their own.

## Module Types

| Spec | Description |
| :--- | :--- |
| [environment](environment.md) | Environment variables, host OS/CPU metadata, directories, process ID/exit, and container detection (`Environment`). |
| [process](process.md) | Child OS process builder, lifecycle controller, stream reader, and deterministic `~Process()` destructor (`Process`). |
| [process_result](process_result.md) | Captured exit code, standard output, and standard error record implementing `IStringable` (`ProcessResult`). |
| [Console (`solix.io`)](../io/console.md) | Re-exported as `solix.system.Console` via `alias Console = solix::io::Console;` in `system/Console.slx`. |
| [vm](vm.md) | 56-channel VM telemetry queries, container predicates, and synchronous cycle collector controls (`Vm`). |
| [vm_metrics](vm_metrics.md) | Structured 56-field `int64` runtime telemetry snapshot populated by `Vm::metrics()` (`VmMetrics`). |

---

## References

### Uses / Redirects To
- [environment](environment.md) — Specifies `Environment` static methods for environment variables, host platform metadata, directories, process exit, and container kind detection.
- [process](process.md) — Specifies `Process` constructors, argument serialization, native handle management, stream capture, and `~Process()` cleanup.
- [process_result](process_result.md) — Specifies `ProcessResult` fields, constructors, `success()`, and `IStringable::to_string()` behavior.
- [Console (`solix.io`)](../io/console.md) — Canonical specification for `Console`, re-exported into `solix.system` via `alias Console = solix::io::Console;`.
- [vm](vm.md) — Specifies `Vm::get_metric`, `Vm::metrics`, container predicates, `Vm::collect_cycles`, and `Vm::set_cycle_threshold`.
- [vm_metrics](vm_metrics.md) — Documents all 56 `int64` telemetry channels (`0..=55`) exposed on `VmMetrics`.
- [Packaging Native Companion](../packaging/native_companion.md) — Documents the `__native_solixlib` (`solixlib_native`) FFI boundary and `sys_process.rs` symbol registration.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Lists `solix.system` as the standard library subsystem for host environment, subprocesses, and VM introspection.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Summarizes `solix.system` types, `PROCESS_TABLE` handle management, and 56-channel `VmMetrics` telemetry.
- [Cycle Collector Spec](../../runtime/memory/cycle_collector.md) — References `Vm::collect_cycles()` and `Vm::set_cycle_threshold()` as guest-level cycle collection triggers.
- [JIT Slow-Path Bridge](../../runtime/execution/jit/slow_path_bridge.md) — Documents VM-side telemetry counters surfaced alongside runtime execution.
