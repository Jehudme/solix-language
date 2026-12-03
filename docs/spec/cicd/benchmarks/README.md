# Performance Benchmarks Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `cicd` |
| **Status** | Normative Reference |
| **Source Scope** | [`scripts/bench/solix_bench.py`](../../../../../scripts/bench/solix_bench.py) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies the Solix automated benchmark runner, telemetry sampling, workloads, and Markdown comparison generators.

## Benchmark Modules

- [Benchmark Runner Harness (`solix_bench.py`)](harness.md) — Executes isolated child-process benchmarks measuring compilation latency, VM/JIT execution throughput, an
- [Benchmark Workloads & Scenarios](workloads.md) — Defines micro- and macro-workloads spanning numeric loops, recursion, virtual/interface dispatch, object/
- [Cross-Language & PR Baseline Reporting](comparison.md) — Compares Solix VM/JIT against C (`-O3`), LuaJIT, `luac`-precompiled Lua, Python 3, Java OpenJDK, and the

---

## References

### Uses / Redirects To
- [Benchmark Runner Harness (`solix_bench.py`)](harness.md) — Executes isolated child-process benchmarks measuring compilation latency, VM/JIT execution
- [Benchmark Workloads & Scenarios](workloads.md) — Defines micro- and macro-workloads spanning numeric loops, recursion, virtual/interface di
- [Cross-Language & PR Baseline Reporting](comparison.md) — Compares Solix VM/JIT against C (`-O3`), LuaJIT, `luac`-precompiled Lua, Python 3, Java Op
- [Compilation Architecture](../../../architecture/compilation.md) — Compiler latency measured.
- [Runtime Architecture](../../../architecture/runtime.md) — VM & JIT execution measured.

### Used By / Referenced From
- [CICD Index](../README.md) — Parent CICD tree.
- [CI Workflow](../workflows/ci.md) — Executes `pr-benchmark` job.
- [Dev Release Workflow](../workflows/dev_release.md) — Publishes dev comparison tables.
