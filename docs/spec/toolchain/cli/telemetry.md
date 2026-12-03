# Compile & Run Telemetry Reporter (`telemetry.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/telemetry.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Formats `--time` and `--metrics [text|json]` reports (`CompileMetricsReport`, `RunMetricsReport`, `ProcessTelemetry`) covering compiler phase timings, bytecode sizes, instruction counts, JIT compilation metrics, and peak RSS.

## CLI Component Contract
* Formats `--time` and `--metrics [text|json]` reports (`CompileMetricsReport`, `RunMetricsReport`, `ProcessTelemetry`) covering compiler phase timings, bytecode sizes, instruction counts, JIT compilation metrics, and peak RSS.

---

## References

### Uses / Redirects To
- [CLI Core Index](README.md) — Parent CLI core group.

### Used By / Referenced From
- [CLI Core Index](README.md) — Parent CLI core group.
