# `solix.system` — Vm

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/Vm.slx`](../../../../libraries/solixlib/src/system/Vm.slx), [`libraries/solixlib/natives/solixlib_native/src/sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs) |
| **Last Verified** | `2026-12-03` |

## Summary

`Vm` is the static virtual machine introspection and cycle-collector control class in `package solix.system;`. It gives running Solix programs direct, read-only visibility into 56 integer telemetry channels spanning heap allocation, ARC reference counting, call-stack depth, bytecode execution, container packaging context, and host OS resource usage, alongside explicit hooks to tune or trigger the VM's cycle collector.

For single-channel reads, `Vm::get_metric(int32 metric_id)` delegates directly to `Vm::native_get_metric(metric_id)`, which forwards the channel ID through `SolixVmContext.get_vm_metric` via `vm_native_get_metric` in [`sys_process.rs`](../../../../libraries/solixlib/natives/solixlib_native/src/sys_process.rs). For full-state inspection, `Vm::metrics()` allocates a [`VmMetrics`](vm_metrics.md) instance and populates all 56 `int64` fields (`0` through `55`) sequentially from `Vm::native_get_metric`.

To complement deterministic ARC reclamation when object graphs form reference cycles, `Vm` also exposes `Vm::collect_cycles()` and `Vm::set_cycle_threshold(int32 threshold)`. Both methods cross [`SolixVmContext`](../packaging/native_companion.md) into the VM runtime's [`Cycle Collector`](../../runtime/memory/cycle_collector.md), enabling latency-sensitive workloads to trigger synchronous trial-deletion sweeps or adjust the `purple_buffer` collection threshold dynamically.

> [!IMPORTANT]
> `Vm::collect_cycles()` executes synchronous cycle collection on the calling VM thread and returns the number of reclaimed objects as `int64`. For the underlying three-phase `MarkGray` / `Scan` / `CollectWhite` algorithm and `cycle_budget_us` bounds, see [`Cycle Collector`](../../runtime/memory/cycle_collector.md).

## Telemetry Queries (`get_metric`, `metrics`)

`Vm::get_metric(int32 metric_id)` returns a single `int64` counter for the requested channel ID. In `vm_native_get_metric`, the `int32` argument is cast to `u32` and passed to `read_vm_metric(vm_context, metric_id)`; out-of-range channel IDs or calls lacking a valid `SolixVmContext` evaluate to `0`. `Vm::metrics()` constructs a fresh [`VmMetrics`](vm_metrics.md) object and assigns channels `0..=11` (Memory & Heap), `12..=19` (ARC & Cycle Collector), `20..=27` (Call Stack), `28..=35` (Functions & Bytecode Execution), `36..=43` (Container & Environment Context), and `44..=55` (Host Process & System).

```solix
public static int64 get_metric(int32 metric_id)
public static VmMetrics metrics()
```

> [!NOTE]
> Because `Vm::metrics()` performs 56 sequential `native_get_metric` calls without locking the entire VM across reads, individual counters reflect instantaneous values at the moment each channel is queried. Use `Vm::get_metric(metric_id)` in tight diagnostic loops when only one counter is needed.

## Container Predicates

`Vm` provides three boolean convenience predicates that inspect the container-context telemetry channels directly without allocating a full `VmMetrics` object: `is_container_slxpac()` tests channel `36 == 1`, `is_container_slxarc()` tests channel `37 == 1`, and `is_container_slxb()` tests channel `38 == 1`.

```solix
public static bool is_container_slxpac()
public static bool is_container_slxarc()
public static bool is_container_slxb()
```

Unlike [`Environment::is_container_slxpac()`](environment.md) and [`Environment::is_container_slxarc()`](environment.md), which fall back to the `SOLIX_CONTAINER_KIND` host environment variable when VM metric `36` or `37` is `0`, `Vm`'s predicates reflect solely the active VM container state reported by `native_get_metric`.

## Cycle Collector Controls (`collect_cycles`, `set_cycle_threshold`)

`Vm::collect_cycles()` invokes `Vm::native_collect_cycles()`, which calls `invoke_collect_cycles(vm_context)` in `sys_process.rs` and returns the number of cyclic objects collected as an `int64`. `Vm::set_cycle_threshold(int32 threshold)` invokes `Vm::native_set_cycle_threshold(threshold)`, forwarding `threshold as u32` to `invoke_set_cycle_threshold(vm_context, threshold)` to update the `purple_buffer` size threshold at which automatic cycle collection triggers.

```solix
public static int64 collect_cycles()
public static void set_cycle_threshold(int32 threshold)
```

## Usage Example

The following `GL-0011`-compliant program tunes the cycle threshold, triggers a synchronous cycle collection sweep, and prints heap and ARC telemetry from [`VmMetrics`](vm_metrics.md):

```solix
package vm_introspection_demo;

import solix.core.String;
import solix.io.Console;
import solix.system.Vm;
import solix.system.VmMetrics;

public class Main {
    public static int32 main() {
        Vm::set_cycle_threshold(256);
        int64 reclaimed_count = Vm::collect_cycles();
        VmMetrics snapshot = Vm::metrics();

        Console::println("Reclaimed cycles: " + String::from_int64(reclaimed_count));
        Console::println("Live heap bytes: " + String::from_int64(snapshot.heap_live_bytes));
        Console::println("ARC incref count: " + String::from_int64(snapshot.arc_incref_count));
        Console::println("VM instructions: " + String::from_int64(snapshot.vm_instructions_executed));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent category overview for `solix.system`.
- [VmMetrics](vm_metrics.md) — Documents all 56 `int64` fields populated by `Vm::metrics()`.
- [Environment](environment.md) — Documents container predicates with `SOLIX_CONTAINER_KIND` fallback alongside `Vm::is_container_*`.
- [Native Companion](../packaging/native_companion.md) — Specifies `SolixVmContext` callbacks (`get_vm_metric`, `collect_cycles`, `set_cycle_threshold`) used by `sys_process.rs`.
- [Cycle Collector](../../runtime/memory/cycle_collector.md) — Specifies the VM's trial-deletion cycle collector invoked by `Vm::collect_cycles()`.

### Used By / Referenced From
- [System Index](README.md) — Indexes `Vm` as the runtime telemetry and cycle-collector control facade.
- [Solixlib Architecture](../../../architecture/solixlib.md) — References `Vm::metrics()`, `Vm::collect_cycles()`, and `Vm::set_cycle_threshold()`.
- [Runtime Architecture](../../../architecture/runtime.md) — Notes `solix::system::Vm` as the guest-facing runtime control surface.
- [Cycle Collector](../../runtime/memory/cycle_collector.md) — References `Vm::collect_cycles()` as the guest trigger for synchronous cycle collection.
