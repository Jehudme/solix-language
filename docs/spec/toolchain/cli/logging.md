# Structured Logging Subscriber (`logging.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/logging.rs`](../../../../crates/solix-toolchain/src/logging.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

`SolixLogSubscriber` is a zero-dependency `tracing` subscriber inside `solix-toolchain` that routes structured compiler and runtime telemetry to the console (always active) and optionally mirrors events to a text or JSON file for offline compilation comparison and diagnostics.

## Configuration & Formats

| Setting | CLI Flag | `manifest.yaml` Key | Values / Default |
| :--- | :--- | :--- | :--- |
| Verbosity | `--log-level <level>` | `profiles.<name>.log_level` | `off`, `error`, `warn` *(default)*, `info`, `debug`, `trace` |
| Mirror file | `--log-file <path>` | `profiles.<name>.log_file` (alias `log_output`) | Optional file path (console remains active) |
| File format | `--log-format <fmt>` | `profiles.<name>.log_format` | `text` (alias `txt`) or `json` (inferred from `.json` extension when omitted) |
| Warning promotion | `--deny-warnings` | `profiles.<name>.deny_warnings` | `false` *(default)* or `true` |

Environment fallback `SOLIX_LOG` overrides the manifest profile level when `--log-level` is not explicitly supplied on the CLI.

---

## References

### Uses / Redirects To
- [Compiler Warning Diagnostics](../../compilation/diagnostics/warning_codes.md) — Warning catalog controlled by `--deny-warnings`.
- [CLI Argument Dispatcher](dispatcher.md) — Passes parsed log flags into `SolixLogSubscriber`.

### Used By / Referenced From
- [CLI Core Index](README.md) — Indexes `logging.rs` alongside dispatcher, process runner, telemetry, and embedded assets.
- [Toolchain Architecture](../../../architecture/toolchain.md) — Integrates structured logging into the CLI architecture.
