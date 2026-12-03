# `solix run` — Virtual Machine & JIT Execution

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/run.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Executes compiled `.slxb` binaries, `.slxp` packages (`solix run package`), or raw `.slx` source files (`solix run source`) inside the Solix Register VM.

### Synopsis
```bash
solix run [package|source] <TARGET> [OPTIONS] [-- <PROGRAM_ARGS>...]
```
### Flags (`run`, `run package`, `run source`)
* **Target & Linking:** `-l, --lib <PATH>`, `-e, --entry <SYMBOL>`, `-p, --profile <PROFILE>`, `--inline-threshold <N>` (`8`), `--pkg-dir <DIR>`, `--no-verify`.
* **VM, Memory & Cycle Collector:** `--heap-size <SIZE>` (`32MB`), `--max-stack <FRAMES>` (`1024`), `--cycle-collector <on|off|true|false|1|0>` (`on`), `--cycle-threshold <N>` (`1024`), `--cycle-budget-us <MICROSEC>`, `-v, --verbose`, `--safe`, `--jit <off|tiered|eager>`, `--metrics [text|json]`.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Runtime Options](../../runtime/embedding/runtime_options.md) — Configures VM memory, JIT & cycle limits.
- [Virtual Machine](../../runtime/embedding/virtual_machine.md) — VM startup, `@init` & execution.
- [Cycle Config Error](../../runtime/errors/cycle_config.md) — `E0341` cycle flag validation.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
