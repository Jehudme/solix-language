# CLI Core Specifications Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Specifies the root CLI command dispatcher, external process runner, telemetry reporter, and embedded toolchain asset materializer.

## CLI Core Modules

| Component | Focus |
| :--- | :--- |
| [Dispatcher](dispatcher.md) | Root `clap` router, `--version` & bundled store check |
| [Process Runner](process_runner.md) | Cross-platform executable discovery & hook spawning |
| [Telemetry](telemetry.md) | `--time` & `--metrics` text/JSON formatting |
| [Embedded Assets](embedded_assets.md) | Compile-time bundled `solixlib` & offline wiki assets |

---

## References

### Uses / Redirects To
- [CLI Argument Dispatcher (`cli.rs`, `main.rs`)](dispatcher.md) — Parses `solix` CLI invocations via `clap`, prints `--version` cleanly, runs first-use bund
- [Subprocess Execution Helper (`process.rs`)](process_runner.md) — Locates host binaries (`PATH` / standard install prefixes) via `find_executable_in_path` a
- [Compile & Run Telemetry Reporter (`telemetry.rs`)](telemetry.md) — Formats `--time` and `--metrics [text|json]` reports (`CompileMetricsReport`, `RunMetricsR
- [Compile-Time Embedded Assets (`assets.rs`, `build.rs`)](embedded_assets.md) — Embeds pre-built universal `solixlib` archives and staged offline HTML wiki portal bundles
- [Commands Index](../commands/README.md) — Routed 19 subcommands.
- [Bundled Bootstrap](../store/bundled_bootstrap.md) — Auto-bootstrapped embedded packages.
- [Wiki Generator](../tools/wiki_generator.md) — Static HTML staged for embedding.

### Used By / Referenced From
- [Toolchain Index](../README.md) — Parent toolchain domain.
- [Commands Index](../commands/README.md) — Calls dispatcher & shared helpers.
- [Installation Guide](../../../guide/01_installation.md) — `solix --version` verification.
