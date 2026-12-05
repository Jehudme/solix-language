# Benchmark Workloads & Scenarios

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`benchmarks/workloads/`](../../../../benchmarks/workloads/), [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py) |
| **Last Verified** | `2026-12-03` |

## Summary

The [`benchmarks/workloads/`](../../../../benchmarks/workloads/) directory houses sixteen self-contained benchmark suites (`01_fib_recursive` through `16_multi_binary_link`) designed to stress distinct subsystems of the Solix compiler, bytecode optimizer, register VM, Cranelift JIT, and ARC memory manager. Each workload directory contains functionally equivalent implementations across five source languages—Solix (`.slx`), C (`.c`), Java (`.java`), Lua (`.lua`), and Python 3 (`.py`)—allowing [`scripts/bench/solix_bench.py`](../../../../scripts/bench/solix_bench.py) to benchmark Solix against six execution engines on identical algorithms.

To guarantee that compiler optimizations, quickening, or JIT lowering never silently miscompile a benchmark, every workload implementation must print a deterministic `RESULT:<value>` checksum line to standard output. During `solix_bench.py verify`, `extract_result_checksum` extracts this value from every engine and fails the gate if any available runtime disagrees with Solix. Execution mechanics, precompilation caching, and RSS telemetry collection are detailed in [Benchmark Runner Harness (`solix_bench.py`)](harness.md).

The sixteen scenarios span four functional tiers: pure compute and recursion (`01`–`04`), heap allocation, ARC retention, and OOP dispatch (`05`–`08`), arrays, generics, closures, and zero-cost exceptions (`09`–`14`), and string processing plus multi-module linking (`15`–`16`). For details on how these workload timings are aggregated into cross-language and PR comparison tables, see [Cross-Language & PR Baseline Reporting](comparison.md).

## Workload Discovery, Ordering & Checksum Invariant

`BenchmarkRunner.get_workload_dirs` scans `benchmarks/workloads/`, ignoring hidden directories and sorting subdirectories lexicographically so suites always execute in deterministic `01`–`16` order. Passing `--workload <substring>` to `verify` or `run` filters the list to directories whose names contain the substring.

For single-file workloads, `_ordered_solix_files` passes the lone `.slx` file to `solix compile` or `solix run`. When a workload contains multiple `.slx` files—specifically `16_multi_binary_link`, which pairs `lib.slx` with `main.slx`—`_ordered_solix_files` sorts any file whose name contains `"lib"` ahead of other `.slx` files so library symbols are compiled and linked in dependency order.

> [!IMPORTANT]
> Every workload must emit a single `RESULT:<value>` line (for example `RESULT: 2178309`) whose numeric payload is identical across Solix, C, Java, Lua, LuaJIT, and Python 3. Any floating-point workload converts or scales its final state into a deterministic integer checksum so cross-engine IEEE-754 formatting differences never cause false verification failures.

## Compute & Recursion Micro-Workloads (`01`–`04`)

The first four suites isolate scalar arithmetic, branching, call-frame overhead, and floating-point throughput without heap allocation:

| Workload | Solix Source | Expected Checksum | Primary Subsystem Stressed |
| :--- | :--- | :--- | :--- |
| `01_fib_recursive` | `fib.slx` | `RESULT: 2178309` | Recursive `fib(32)` call prologue/epilogue, register frames, conditional returns |
| `02_tight_loop_int` | `loop.slx` | `RESULT: 342161131` | 8,000,000-iteration integer accumulation loop, induction, JIT loop compilation |
| `03_nbody_float64` | `nbody.slx` | `RESULT: 14340304` | 2,000,000-step `float64` N-body simulation, `sqrt` intrinsics, FP dispatch |
| `04_ackermann_stack` | `ackermann.slx` | `RESULT: 7635` | Deeply recursive Ackermann repeated 15 times, call-stack growth and limit checks |

## Memory, ARC & Object-Oriented Dispatch (`05`–`08`)

Suites `05` through `08` measure object allocation rates, Automatic Reference Counting (ARC) overhead, and polymorphic method dispatch in the [Runtime Architecture](../../../architecture/runtime.md):

| Workload | Solix Source | Expected Checksum | Primary Subsystem Stressed |
| :--- | :--- | :--- | :--- |
| `05_object_churn_pod` | `churn.slx` | `RESULT: 913288672` | 3,000,000 POD `Point` allocations/deallocations, ARC retain/release elimination |
| `06_binary_trees_arc` | `btrees.slx` | `RESULT: 687761806` | 100 iterations of recursive `Node` binary trees (`build_tree`/`check_tree`), ARC destructor cascades |
| `07_virtual_dispatch` | `vdispatch.slx` | Cross-engine parity | `Circle`/`Square`/`Triangle` subclasses of `Shape` over 1,200,000 virtual calls, vtables & inline caches |
| `08_interface_dispatch` | `idispatch.slx` | `RESULT: 24000000` | `IWorker` calls across `WorkerA`/`WorkerB` over 2,000,000 iterations, `itable` lookup |

## Arrays, Generics, Closures & Control Flow (`09`–`14`)

Suites `09` through `14` target indexed collections, parameterized types, first-class functions, and exception handling:

| Workload | Solix Source | Expected Checksum | Primary Subsystem Stressed |
| :--- | :--- | :--- | :--- |
| `09_sieve_bool_array` | `sieve.slx` | `RESULT: 78498` | Sieve of Eratosthenes up to 1,000,000, boolean array indexing & bounds checks |
| `10_matrix_multiply_2d` | `matmul.slx` | `RESULT: 1499836352` | 400 repetitions of 2D matrix multiplication, nested indexing & multiply-accumulate |
| `11_generic_containers` | `generics.slx` | `RESULT: 128282240` | Generic `Box<T>` instantiation and member access over 800,000 iterations |
| `12_closures_capture` | `closures.slx` | `RESULT: 226000000` | Lexical closures capturing outer state over 4,000,000 iterations, upvalue access |
| `13_function_pointers` | `fnptr.slx` | `RESULT: 165333298` | Indirect dispatch across `fn1`, `fn2`, `fn3` function pointers over 2,000,000 iterations |
| `14_exception_zero_cost` | `exc.slx` | `RESULT: 208990000` | 2,000,000 non-throwing `try` iterations + 20,000 thrown `MyException` unwinds |

## String Processing & Multi-Binary Linking (`15`–`16`)

The final two suites evaluate standard-library string operations and cross-module linking in the [Compilation Architecture](../../../architecture/compilation.md):

| Workload | Solix Source | Expected Checksum | Primary Subsystem Stressed |
| :--- | :--- | :--- | :--- |
| `15_string_processing` | `strproc.slx` | `RESULT: 47500000` | `StrProcApp::process` over 1,500,000 iterations, immutable string slicing/inspection |
| `16_multi_binary_link` | `lib.slx` + `main.slx` | `RESULT: 960000000` | 3,000,000 cross-module static calls (`Calculator::compute` -> `MultiApp::main`) |

```bash
# Verify a single workload's RESULT:<value> parity across all available engines
python3 scripts/bench/solix_bench.py verify --workload 07_virtual

# Benchmark a single scenario locally on Solix only
python3 scripts/bench/solix_bench.py run --workload 07_virtual --solix-only
```

> [!TIP]
> When iterating on a specific compiler optimization or VM opcode locally, pass `--workload <substring>` to isolate a single scenario in seconds before running the full sixteen-workload suite.

---

## References

### Uses / Redirects To
- [Performance Benchmarks Index](README.md) — Parent category overview indexing all benchmark specifications.
- [Benchmark Runner Harness (`solix_bench.py`)](harness.md) — Specifies how workloads are discovered, compiled, executed in isolated processes, and checksum-verified.
- [Cross-Language & PR Baseline Reporting](comparison.md) — Explains how workload timings are compared across engines, branches, and releases.
- [Compilation Architecture](../../../architecture/compilation.md) — Details multi-file compilation, generics, and static linking exercised by workloads `11` and `16`.
- [Runtime Architecture](../../../architecture/runtime.md) — Explains VM dispatch, Cranelift JIT, ARC heap management, and zero-cost exception tables stressed by workloads `01`–`15`.

### Used By / Referenced From
- [Performance Benchmarks Index](README.md) — Indexes this workload catalog as the canonical inventory of benchmark scenarios.
- [Benchmark Runner Harness (`solix_bench.py`)](harness.md) — References these workload definitions and `RESULT:<value>` checksums for `verify` and `run`.
- [Cross-Language & PR Baseline Reporting](comparison.md) — Aggregates per-workload results into comparison tables and geometric mean summaries.
- [CICD Architecture](../../../architecture/cicd.md) — Summarizes the sixteen benchmark suites in the CI/CD architecture monograph.
