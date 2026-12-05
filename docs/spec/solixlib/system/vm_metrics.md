# `solix.system` — Vm Metrics

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/system/VmMetrics.slx`](../../../../libraries/solixlib/src/system/VmMetrics.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`VmMetrics` is the pure-Solix telemetry snapshot class in `package solix.system;` populated by [`Vm::metrics()`](vm.md). It declares 56 `public int64` fields organized into six contiguous channel groups (`0` through `55`) covering heap memory, ARC and cycle collection, call stack occupancy, bytecode execution, container packaging context, and host OS process metrics.

Each field on `VmMetrics` corresponds 1:1 to a numeric `metric_id` accepted by [`Vm::get_metric(int32)`](vm.md). Separating the snapshot model (`VmMetrics.slx`) from the native query facade (`Vm.slx`) keeps `VmMetrics` free of any `native` dependencies: it is a plain ARC-managed Solix class whose fields can be read, passed across functions, or serialized after capture with zero ongoing VM overhead.

> [!NOTE]
> `VmMetrics` defines no custom methods or explicit destructor; the compiler synthesizes a default zero-argument constructor initializing all 56 `int64` fields to `0` before `Vm::metrics()` populates them sequentially from channels `0..=55`.

## Member Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `VmMetrics()` (synthesized) | `VmMetrics` | — | Default zero-argument constructor zero-initializing all 56 `int64` telemetry fields. |
| `heap_*` (channels `0..=11`) | `int64` | — | 12 virtual heap byte, block, compaction, and large-allocation counters. |
| `arc_*` (channels `12..=19`) | `int64` | — | 8 ARC reference-count, elision, and cycle-collector sweep counters. |
| `stack_*` (channels `20..=27`) | `int64` | — | 8 call-stack depth, register, spill, and exception-unwinding counters. |
| `func_*` / `vm_*` (channels `28..=35`) | `int64` | — | 8 function invocation, instruction, bytecode version, opt-level, and trap counters. |
| `container_*` (channels `36..=43`) | `int64` | — | 8 container format, profile, resource, native-lib, and manifest flags/counters. |
| `process_*` / `sys_*` (channels `44..=55`) | `int64` | — | 12 host OS process PID, CPU/uptime, RSS/VMS, FD, parallelism, and memory counters. |

## Class Declaration

```solix
package solix.system;

public class VmMetrics {
    // Memory & Heap (0..=11)
    public int64 heap_allocated_bytes;
    public int64 heap_freed_bytes;
    public int64 heap_live_bytes;
    public int64 heap_peak_bytes;
    public int64 heap_total_blocks;
    public int64 heap_live_blocks;
    public int64 heap_string_blocks;
    public int64 heap_array_blocks;
    public int64 heap_object_blocks;
    public int64 heap_closure_blocks;
    public int64 heap_gc_compact_count;
    public int64 heap_large_allocation_count;

    // ARC & Cycle Collector (12..=19)
    public int64 arc_incref_count;
    public int64 arc_decref_count;
    public int64 arc_free_count;
    public int64 arc_cycle_collector_runs;
    public int64 arc_cycle_collector_candidates;
    public int64 arc_cycles_collected;
    public int64 arc_cycle_collector_time_micros;
    public int64 arc_elided_ops_count;

    // Call Stack (20..=27)
    public int64 stack_current_depth;
    public int64 stack_max_depth;
    public int64 stack_frame_count;
    public int64 stack_spill_count;
    public int64 stack_allocated_slots;
    public int64 stack_active_registers;
    public int64 stack_exception_handlers_active;
    public int64 stack_unwind_count;

    // Functions & Bytecode Execution (28..=35)
    public int64 func_total_registered;
    public int64 func_total_invocations;
    public int64 func_native_invocations;
    public int64 func_inlined_invocations;
    public int64 vm_instructions_executed;
    public int64 vm_bytecode_version;
    public int64 vm_opt_level;
    public int64 vm_trap_count;

    // Container & Environment Context (36..=43)
    public int64 container_is_slxpac;
    public int64 container_is_slxarc;
    public int64 container_is_slxb;
    public int64 container_profile;
    public int64 container_resource_count;
    public int64 container_resource_total_bytes;
    public int64 container_native_lib_count;
    public int64 container_manifest_present;

    // Host Process & System (44..=55)
    public int64 process_pid;
    public int64 process_parent_pid;
    public int64 process_uptime_millis;
    public int64 process_cpu_time_millis;
    public int64 process_memory_rss_bytes;
    public int64 process_memory_vms_bytes;
    public int64 process_thread_count;
    public int64 process_open_fd_count;
    public int64 sys_available_parallelism;
    public int64 sys_page_size_bytes;
    public int64 sys_total_memory_bytes;
    public int64 sys_free_memory_bytes;
}
```

## Memory & Heap Channels (0..=11)

Channels `0` through `11` track managed heap allocation totals, live and peak byte watermarks, typed block counts (strings, arrays, objects, closures), compaction passes, and large-object allocations in the VM's [`Virtual Heap`](../../runtime/memory/virtual_heap.md).

| Channel ID | Field (`int64`) | Description |
| :--- | :--- | :--- |
| `0` | `heap_allocated_bytes` | Cumulative bytes allocated on the VM heap |
| `1` | `heap_freed_bytes` | Cumulative bytes freed on the VM heap |
| `2` | `heap_live_bytes` | Currently live bytes on the VM heap |
| `3` | `heap_peak_bytes` | Peak live bytes observed on the VM heap |
| `4` | `heap_total_blocks` | Cumulative heap blocks allocated |
| `5` | `heap_live_blocks` | Currently live heap blocks |
| `6` | `heap_string_blocks` | Live string heap blocks |
| `7` | `heap_array_blocks` | Live array heap blocks |
| `8` | `heap_object_blocks` | Live class object heap blocks |
| `9` | `heap_closure_blocks` | Live closure heap blocks |
| `10` | `heap_gc_compact_count` | Heap compaction pass count |
| `11` | `heap_large_allocation_count` | Large-allocation count |

## ARC & Cycle Collector Channels (12..=19)

Channels `12` through `19` report [`ARC`](../../runtime/memory/arc.md) reference-count traffic (`incref`, `decref`, immediate `free`), compiler-elided ARC operations, and [`Cycle Collector`](../../runtime/memory/cycle_collector.md) sweep statistics.

| Channel ID | Field (`int64`) | Description |
| :--- | :--- | :--- |
| `12` | `arc_incref_count` | Total strong reference increments executed |
| `13` | `arc_decref_count` | Total strong reference decrements executed |
| `14` | `arc_free_count` | Objects freed immediately on zero refcount |
| `15` | `arc_cycle_collector_runs` | Cycle collector sweep invocations |
| `16` | `arc_cycle_collector_candidates` | Purple-buffer candidate roots inspected |
| `17` | `arc_cycles_collected` | Cyclic objects reclaimed by trial deletion |
| `18` | `arc_cycle_collector_time_micros` | Cumulative cycle collector time in microseconds |
| `19` | `arc_elided_ops_count` | Statically elided ARC operations |

## Call Stack Channels (20..=27)

Channels `20` through `27` expose call-stack depth, active frame and register counts, register-spill activity, active exception-handler frames, and stack-unwinding events ([Unwinding](../../runtime/memory/unwinding.md)).

| Channel ID | Field (`int64`) | Description |
| :--- | :--- | :--- |
| `20` | `stack_current_depth` | Current call stack depth |
| `21` | `stack_max_depth` | Maximum call stack depth observed |
| `22` | `stack_frame_count` | Cumulative call frames pushed |
| `23` | `stack_spill_count` | Register spill operations |
| `24` | `stack_allocated_slots` | Total stack register slots allocated |
| `25` | `stack_active_registers` | Currently active registers |
| `26` | `stack_exception_handlers_active` | Active `try`/`catch` exception handlers |
| `27` | `stack_unwind_count` | Exception stack unwinds performed |

## Functions & Bytecode Execution Channels (28..=35)

Channels `28` through `35` record registered function counts, managed/native/inlined call counts, executed bytecode instruction totals, bytecode format version, active optimization level, and runtime trap counts.

| Channel ID | Field (`int64`) | Description |
| :--- | :--- | :--- |
| `28` | `func_total_registered` | Total functions registered in the VM |
| `29` | `func_total_invocations` | Total function invocations |
| `30` | `func_native_invocations` | Native FFI function invocations |
| `31` | `func_inlined_invocations` | Inlined call invocations |
| `32` | `vm_instructions_executed` | Total VM bytecode instructions executed |
| `33` | `vm_bytecode_version` | Loaded `.slxb` bytecode version |
| `34` | `vm_opt_level` | Active compilation optimization level |
| `35` | `vm_trap_count` | Runtime traps raised |

## Container & Environment Context Channels (36..=43)

Channels `36` through `43` expose the active distribution container format (`.slxpac`, `.slxarc`, or `.slxb`), build profile, embedded resource counts/sizes, native library count, and manifest presence. Channels `36`, `37`, and `38` are also queried individually by [`Vm::is_container_slxpac()`](vm.md), [`Vm::is_container_slxarc()`](vm.md), [`Vm::is_container_slxb()`](vm.md), and [`Environment`](environment.md).

| Channel ID | Field (`int64`) | Description |
| :--- | :--- | :--- |
| `36` | `container_is_slxpac` | `1` if running from an `.slxpac` package container |
| `37` | `container_is_slxarc` | `1` if running from an `.slxarc` archive container |
| `38` | `container_is_slxb` | `1` if running from a standalone `.slxb` bytecode file |
| `39` | `container_profile` | Active container build profile identifier |
| `40` | `container_resource_count` | Number of staged `res://` resources |
| `41` | `container_resource_total_bytes` | Total byte size of staged resources |
| `42` | `container_native_lib_count` | Number of bundled native libraries |
| `43` | `container_manifest_present` | `1` if a package manifest is embedded |

## Host Process & System Channels (44..=55)

Channels `44` through `55` report host OS process identifiers, uptime, CPU time, resident/virtual memory usage, thread and open file descriptor counts, and host hardware parallelism and memory capacity.

| Channel ID | Field (`int64`) | Description |
| :--- | :--- | :--- |
| `44` | `process_pid` | Host OS process ID |
| `45` | `process_parent_pid` | Host OS parent process ID |
| `46` | `process_uptime_millis` | Process uptime in milliseconds |
| `47` | `process_cpu_time_millis` | Process CPU time in milliseconds |
| `48` | `process_memory_rss_bytes` | Resident set size (RSS) in bytes |
| `49` | `process_memory_vms_bytes` | Virtual memory size (VMS) in bytes |
| `50` | `process_thread_count` | Active OS thread count |
| `51` | `process_open_fd_count` | Open file descriptor count |
| `52` | `sys_available_parallelism` | Available host hardware threads |
| `53` | `sys_page_size_bytes` | Host OS memory page size in bytes |
| `54` | `sys_total_memory_bytes` | Total host physical memory in bytes |
| `55` | `sys_free_memory_bytes` | Free host physical memory in bytes |

## Usage Example

The following `GL-0011`-compliant example captures a `VmMetrics` snapshot and reports memory, stack, and host process telemetry:

```solix
package vm_metrics_demo;

import solix.core.String;
import solix.io.Console;
import solix.system.Vm;
import solix.system.VmMetrics;

public class Main {
    public static int32 main() {
        VmMetrics metrics_snapshot = Vm::metrics();
        Console::println("Live blocks: " + String::from_int64(metrics_snapshot.heap_live_blocks));
        Console::println("Max stack depth: " + String::from_int64(metrics_snapshot.stack_max_depth));
        Console::println("Host PID: " + String::from_int64(metrics_snapshot.process_pid));
        Console::println("Page size (bytes): " + String::from_int64(metrics_snapshot.sys_page_size_bytes));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [System Index](README.md) — Parent category overview for `solix.system`.
- [Vm](vm.md) — Documents `Vm::metrics()` and `Vm::get_metric(int32)` which populate `VmMetrics` channels `0..=55`.
- [Virtual Heap](../../runtime/memory/virtual_heap.md) — Documents heap block layout tracked by channels `0..=11`.
- [ARC Memory Model](../../runtime/memory/arc.md) — Documents reference counting tracked by channels `12..=14` and `19`.
- [Cycle Collector](../../runtime/memory/cycle_collector.md) — Documents trial-deletion sweeps tracked by channels `15..=18`.
- [Unwinding](../../runtime/memory/unwinding.md) — Documents exception unwinding tracked by channels `26..=27`.

### Used By / Referenced From
- [System Index](README.md) — Indexes `VmMetrics` as the 56-channel telemetry snapshot model.
- [Vm](vm.md) — Returns `VmMetrics` from `Vm::metrics()`.
- [Solixlib Architecture](../../../architecture/solixlib.md) — Summarizes the 56-channel `VmMetrics` telemetry schema.
