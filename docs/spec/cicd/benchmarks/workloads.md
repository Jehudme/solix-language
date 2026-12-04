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

* **`01_fib_recursive` (`fib.slx`, expected `RESULT: 2178309`):** Computes recursive Fibonacci `fib(32)`, stressing function call prologue/epilogue overhead, register-window frame allocation, and conditional return paths.
* **`02_tight_loop_int` (`loop.slx`, expected `RESULT: 342161131`):** Executes an 8,000,000-iteration integer accumulation loop, measuring loop-counter induction, register-resident arithmetic, and JIT loop compilation.
* **`03_nbody_float64` (`nbody.slx`, expected `RESULT: 14340304`):** Runs a 2,000,000-step 64-bit floating-point gravitational N-body simulation, exercising `float64` register arithmetic, `sqrt` math intrinsics, and floating-point instruction dispatch.
* **`04_ackermann_stack` (`ackermann.slx`, expected `RESULT: 7635`):** Evaluates the deeply recursive Ackermann function repeated 15 times, testing deep call-stack growth, tail-heavy recursion pressure, and stack-limit checks.

## Memory, ARC & Object-Oriented Dispatch (`05`–`08`)

Suites `05` through `08` measure object allocation rates, Automatic Reference Counting (ARC) overhead, and polymorphic method dispatch in the [Runtime Architecture](../../../architecture/runtime.md):

* **`05_object_churn_pod` (`churn.slx`, expected `RESULT: 913288672`):** Allocates and discards 3,000,000 plain-old-data `Point` instances in a tight loop, stressing fast-path heap allocation, ARC retain/release elimination, and immediate deallocation.
* **`06_binary_trees_arc` (`btrees.slx`, expected `RESULT: 687761806`):** Builds and traverses recursive binary trees of `Node` objects across 100 outer iterations via `build_tree` and `check_tree`, exercising nested ARC reference graphs and recursive destructor cascades.
* **`07_virtual_dispatch` (`vdispatch.slx`):** Instantiates `Circle`, `Square`, and `Triangle` subclasses extending `Shape` and dispatches virtual methods across 1,200,000 iterations, evaluating vtable lookup cost and monomorphic/polymorphic inline caching.
* **`08_interface_dispatch` (`idispatch.slx`, expected `RESULT: 24000000`):** Dispatches `IWorker` interface calls across `WorkerA` and `WorkerB` implementations for 2,000,000 iterations, isolating interface-table (`itable`) resolution overhead.

## Arrays, Generics, Closures & Control Flow (`09`–`14`)

Suites `09` through `14` target indexed collections, parameterized types, first-class functions, and exception handling:

* **`09_sieve_bool_array` (`sieve.slx`, expected `RESULT: 78498`):** Runs the Sieve of Eratosthenes counting primes up to 1,000,000 (`78498` primes), measuring boolean array indexing, bounds-check overhead (`solix_fast` vs `solix_safe`), and nested stride loops.
* **`10_matrix_multiply_2d` (`matmul.slx`, expected `RESULT: 1499836352`):** Performs 400 repetitions of 2D matrix multiplication, stressing nested array/index addressing and multiply-accumulate throughput.
* **`11_generic_containers` (`generics.slx`, expected `RESULT: 128282240`):** Exercises generic `Box<T>` instantiation and member access over 800,000 iterations, validating monomorphized/generic type performance.
* **`12_closures_capture` (`closures.slx`, expected `RESULT: 226000000`):** Invokes lexical closures capturing outer state across 4,000,000 iterations, measuring closure environment allocation and upvalue access.
* **`13_function_pointers` (`fnptr.slx`, expected `RESULT: 165333298`):** Dispatches indirect calls across `fn1`, `fn2`, and `fn3` function pointers over 2,000,000 iterations, isolating indirect call-target overhead.
* **`14_exception_zero_cost` (`exc.slx`, expected `RESULT: 208990000`):** Combines 2,000,000 non-throwing `try` iterations with 20,000 thrown `MyException` iterations, verifying both zero-cost happy-path `try` overhead and stack-unwinding performance when exceptions actually throw.

## String Processing & Multi-Binary Linking (`15`–`16`)

The final two suites evaluate standard-library string operations and cross-module linking in the [Compilation Architecture](../../../architecture/compilation.md):

* **`15_string_processing` (`strproc.slx`, expected `RESULT: 47500000`):** Invokes `StrProcApp::process` over 1,500,000 iterations to stress string allocation, slicing/inspection, and immutable string handling.
* **`16_multi_binary_link` (`lib.slx` + `main.slx`, expected `RESULT: 960000000`):** Compiles `Calculator::compute` in `lib.slx` alongside `MultiApp::main` in `main.slx` and executes 3,000,000 cross-module static calls, validating static linking and cross-unit call performance.

> [!TIP]
> When iterating on a specific compiler optimization or VM opcode locally, pass `--workload <substring>` (for example `python3 scripts/bench/solix_bench.py run --workload 07_virtual --solix-only`) to isolate a single scenario in seconds before running the full sixteen-workload suite.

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
