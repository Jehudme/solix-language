# Runtime Configuration (`RuntimeOptions`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-runtime/src/options.rs`](../../../../crates/solix-runtime/src/options.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`RuntimeOptions` is the declarative, `#![forbid(unsafe_code)]` configuration struct and fluent builder API used by Rust embedders and the `solix` CLI to parameterize a Solix virtual machine before any bytecode is loaded or heap memory is allocated. It centralizes resource bounds (`heap_size`, `max_call_stack_depth`), execution-engine policies (`safe_mode`, `jit_mode`, `track_metrics`, `sandboxed`), Bacon–Rajan cycle-collector tuning (`cycle_collector`, `cycle_threshold`, `cycle_budget_us`), program inputs (`binaries`, `binary_paths`, `native_libraries`, `entry_point`, `args`), and host integration hooks (`native_functions`, `solver`, `verify_checksums`, `output_sink`).

Because `RuntimeOptions` is consumed by [`RuntimeContext::new`](runtime_context.md) rather than mutated mid-execution, all security-sensitive and structural choices, such as whether SHA-256 checksums are enforced or whether non-sandboxed native operations are blocked, are locked in before bytecode verification and symbol resolution begin. This immutability boundary prevents guest code or dynamically loaded shared libraries from weakening host-imposed limits after initialization.

> [!NOTE]
> When `solix run` or `solix test` constructs `RuntimeOptions` from CLI arguments, invalid cycle-collector parameters (such as `--cycle-threshold 0`) are rejected before VM creation with diagnostic [`E0341`](../errors/cycle_config.md).

## Memory-Safety Boundary & Resource Defaults

The `options.rs` module is compiled with `#![forbid(unsafe_code)]`, ensuring that configuration construction, `SLXB` byte deserialization via `with_binary_bytes`, and `OutputSink` callback wrapping cannot perform unsafe pointer operations. `RuntimeOptions::new()` delegates to `RuntimeOptions::default()`, establishing deterministic baseline limits: `DEFAULT_HEAP_SIZE` is `64 * 1024 * 1024` bytes (64 MiB) for dynamic [`VirtualHeap`](../memory/virtual_heap.md) allocations, and `DEFAULT_MAX_CALL_STACK_DEPTH` is `65_536` activation frames before the VM raises [`R0002`](../errors/runtime_traps.md#r0002--stackoverflow).

Cycle collection is enabled by default (`cycle_collector: true`) with `cycle_threshold: 1024` purple candidate roots and `cycle_budget_us: None` (unbounded collection pass). Metrics tracking defaults to `track_metrics: true`, recording instruction dispatch counts and peak stack depth in [`VmTelemetry`](virtual_machine.md), while `safe_mode` defaults to `false` so [`VirtualMachine`](virtual_machine.md) dispatches through the unchecked fast interpreter loop after passing AOT verification.

> [!CAUTION]
> Setting `verify_checksums` to `false` (via `with_verify_checksums(false)` or CLI `--no-verify`) disables cryptographic SHA-256 validation on transitive package dependencies and native shared libraries, and permits hash-aliased symbol matching in [`RuntimeContext`](runtime_context.md). Embedders running untrusted binaries MUST keep `verify_checksums: true` and SHOULD enable `with_sandboxed(true)` to block non-sandboxed host filesystem and native operations (`R0016`).

## Execution Modes, JIT Override & Cycle Tuning

The `safe_mode`, `jit_mode`, and `sandboxed` fields control how [`VirtualMachine`](virtual_machine.md) dispatches bytecode and enforces runtime invariants. When `safe_mode` is `true`, both [`VirtualHeap`](../memory/virtual_heap.md) and the interpreter loop perform explicit per-access bounds and invariant checks; when `false`, the engine relies on Tier 1 AOT guarantees from the [Bytecode Verifier](../loader/bytecode_verifier.md) and runs the raw-pointer fast loop.

The `jit_mode: Option<JitMode>` field acts as an optional global override over per-function compiled JIT policies. When `None` (the default, also configurable via `with_jit_override(None)`), each function uses the `JitMode` (`Off`, `Tiered`, or `Eager`) recorded in its `CompiledFunction` metadata; when `Some(mode)` (set via `with_jit_mode(mode)`), `VirtualMachine::effective_jit_mode` forces every function to follow that policy, as detailed in [JIT Eligibility](../execution/jit/eligibility.md).

For ARC cycle reclamation, `with_cycle_collector(bool)` toggles Bacon & Rajan (2001) collection, `with_cycle_threshold(usize)` sets the purple-buffer length that triggers `VirtualMachine::collect_cycles()`, and `with_cycle_budget_us(u64)` bounds each collection pass in microseconds, deferring remaining candidate roots to subsequent cycles as specified in [Cycle Collector](../memory/cycle_collector.md).

## Program Inputs, Container Metadata & Host Hooks

Embedders supply executable code through `with_binary(BinaryProgram)`, `with_binaries(...)`, `with_binary_bytes(&[u8])` (which deserializes `.slxb` bytes immediately and returns `RuntimeError::BinaryLoadError` on failure), or `with_binary_path(impl AsRef<Path>)` (deferred until `RuntimeContext::new`). Native extensions are attached either as Rust callbacks via `with_native_function(name, NativeFunction)` or as dynamic shared library paths via `with_native_library` / `with_native_libraries`. Guest CLI arguments are forwarded via `with_args`, and an optional entry symbol override is set via `with_entry_point` or `with_optional_entry_point`.

When executing packaged containers (`"package"` for `.slxp`/`.slxpac`/`.slxarc`, `"binaries"` for `.slxb`, or `"source"` for `.slx`), the host populates `with_container_kind`, `with_container_resource_root`, and `with_container_resources(count, total_bytes)`, which surface in VM metric IDs `36`–`41` (and are forwarded to `SOLIX_CONTAINER_KIND` / `SOLIX_RESOURCE_ROOT` during `solix run`). To resolve missing external dependencies at load time, embedders attach an `Arc<dyn ModuleSolver>` via `with_solver`. Finally, `with_output_sink(OutputSink)` installs an `OutputCallback` (`Arc<dyn Fn(&str, bool) + Send + Sync>`) that intercepts guest `print` and `println` streams for IDEs or DAP clients.

| Field | Type | Default | Builder Method(s) |
| :--- | :--- | :--- | :--- |
| `entry_point` | `Option<String>` | `None` | `with_entry_point`, `with_optional_entry_point` |
| `binaries` | `Vec<BinaryProgram>` | `Vec::new()` | `with_binary`, `with_binaries`, `with_binary_bytes` |
| `binary_paths` | `Vec<PathBuf>` | `Vec::new()` | `with_binary_path` |
| `native_libraries` | `Vec<PathBuf>` | `Vec::new()` | `with_native_library`, `with_native_libraries` |
| `heap_size` | `usize` | `64 MiB` (`DEFAULT_HEAP_SIZE`) | `with_heap_size` |
| `max_call_stack_depth` | `usize` | `65_536` (`DEFAULT_MAX_CALL_STACK_DEPTH`) | `with_max_call_stack_depth` |
| `args` | `Vec<String>` | `Vec::new()` | `with_args` |
| `safe_mode` | `bool` | `false` | `with_safe_mode` |
| `jit_mode` | `Option<JitMode>` | `None` | `with_jit_mode`, `with_jit_override` |
| `track_metrics` | `bool` | `true` | `with_metrics_tracking` |
| `sandboxed` | `bool` | `false` | `with_sandboxed` |
| `cycle_collector` | `bool` | `true` | `with_cycle_collector` |
| `cycle_threshold` | `usize` | `1024` | `with_cycle_threshold` |
| `cycle_budget_us` | `Option<u64>` | `None` | `with_cycle_budget_us` |
| `thread_stop_timeout_ms` | `u64` | `5000` | `with_thread_stop_timeout_ms` |
| `thread_stop_budget` | `u64` | `10_000` | `with_thread_stop_budget` |
| `entry_thread_mode` | `ThreadMode` | `ThreadMode::Fiber` | `with_entry_thread_mode` |
| `guest_thread_mode` | `Option<ThreadMode>` | `None` (inherits `.slxb`, fallback `Os`) | `with_guest_thread_mode` |
| `verify_checksums` | `bool` | `true` | `with_verify_checksums` |
| `native_functions` | `HashMap<String, NativeFunction>` | `HashMap::new()` | `with_native_function` |
| `solver` | `Option<Arc<dyn ModuleSolver>>` | `None` | `with_solver` |
| `output_sink` | `Option<OutputSink>` | `None` | `with_output_sink` |

---

## References

### Uses / Redirects To
- [Embedding Index](README.md): Parent embedding group outlining the three-stage host embedding lifecycle.
- [Coordinated Binary Context (`RuntimeContext`)](runtime_context.md): Consumes `RuntimeOptions` to load binaries, verify checksums, and build flat dispatch tables.
- [Virtual Machine Lifecycle (`VirtualMachine`)](virtual_machine.md): Applies `heap_size`, `safe_mode`, `jit_mode`, `cycle_*`, and `output_sink` during execution.
- [Cycle Collector Configuration Diagnostic (`E0341`)](../errors/cycle_config.md): Documents CLI validation of `--cycle-threshold` and `--cycle-budget-us` before `RuntimeOptions` construction.
- [JIT Eligibility](../execution/jit/eligibility.md): Specifies how `jit_mode: Option<JitMode>` overrides per-function Cranelift compilation policies.

### Used By / Referenced From
- [Embedding Index](README.md): Parent embedding group.
- [Toolchain Run Command](../../toolchain/commands/run.md): Maps `solix run` flags onto `RuntimeOptions` builder methods.
