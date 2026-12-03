# Host VM Embedding Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/options.rs`](../../../../../crates/solix-runtime/src/options.rs), [`crates/solix-runtime/src/context.rs`](../../../../../crates/solix-runtime/src/context.rs), [`crates/solix-runtime/src/vm/engine.rs`](../../../../../crates/solix-runtime/src/vm/engine.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies the public Rust embedding API (`RuntimeOptions`, `RuntimeContext`, `VirtualMachine`) for executing and controlling Solix bytecode inside host applications.

## Embedding Entrypoints

| Type | Responsibility |
| :--- | :--- |
| [Runtime Options](runtime_options.md) | Heap, stack, JIT, cycle collector & I/O sink configuration |
| [Runtime Context](runtime_context.md) | Multi-binary loading, SHA-256 validation & symbol tables |
| [Virtual Machine](virtual_machine.md) | `@init`, `execute`, `invoke_entry`, telemetry & `shutdown` |

---

## References

### Uses / Redirects To
- [Runtime Configuration (`RuntimeOptions`)](runtime_options.md) — Configures `heap_size` (`DEFAULT_HEAP_SIZE = 64 MiB`), `max_call_stack_depth` (`DEFAULT_MA
- [Coordinated Binary Context (`RuntimeContext`)](runtime_context.md) — Loads single or multiple dependent `.slxb` programs, validates dependency SHA-256 checksum
- [Virtual Machine Lifecycle (`VirtualMachine`)](virtual_machine.md) — Constructs and initializes VM state (`new_initialized` / `try_new` running `@init` once), 

### Used By / Referenced From
- [Runtime Index](../README.md) — Parent runtime tree.
- [Toolchain Run Command](../../toolchain/commands/run.md) — CLI runner embedding `VirtualMachine`.
- [DAP Launch](../../toolchain/services/dap/launch.md) — Attaches `VmDebugHook` onto `VirtualMachine`.
