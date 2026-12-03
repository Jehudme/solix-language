# `solix build` — Declarative Project & Native Packaging (`.slxp`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/build.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Executes Phases 0–6 of `manifest.yaml` building: environment checks, pre/post hooks, Docker-containerized Cargo/CMake native libraries, Solix bytecode compilation, checksums, and `.slxp` packaging.

### Synopsis
```bash
solix build [PATH] [OPTIONS]
```
### Flags
* `PATH` (default `.`), `--platform <TARGET>`, `--profile <PROFILE>`, `-i, --install` (`--sync`), `-f, --force`, `--check-env` (`--verify-only`), `--target <TRIPLE>`, `--jit <off|tiered|eager>`, `--kind <executable|library>`, `--embed-ast` / `--no-embed-ast`, `--strip-dead-code` / `--no-strip-dead-code`, `--disasm`.

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [Project Builder](../../compilation/bundling/project_builder.md) — Full Phase 0–6 build orchestration.
- [SLXP Container](../../compilation/bundling/slxp_container.md) — Packaged ZIP output format.
- [Cross Compilation](../../compilation/bundling/cross_compilation.md) — `--platform` & Docker matrix.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
