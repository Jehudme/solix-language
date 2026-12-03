# `solix info` — Container, Disassembly & API Inspection

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/commands/info.rs`, [`crates/solix-toolchain/src/cli.rs`](../../../../../crates/solix-toolchain/src/cli.rs) |
| **Last Verified** | `2026-12-03` |

## Summary
Inspects `.slxb` binary containers or `.slxp` package archives, displaying headers, Symbol Identity digests, dependencies, API metadata (`--api`), or `.slxasm` bytecode disassembly (`--disasm`).

### Synopsis
```bash
solix info <TARGET> [-o, --output <PATH>] [--json] [--api] [--disasm] [--pkg-dir <DIR>]
```

---

## References

### Uses / Redirects To
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Dispatcher](../cli/dispatcher.md) — Global routing & `--version`.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Decoded binary header & sections.
- [SLXASM Disassembly](../../compilation/outputs/slxasm_disassembly.md) — Rendered `--disasm` output.
- [SLXAST Metadata](../../compilation/outputs/slxast_metadata.md) — Rendered `--api` export declarations.

### Used By / Referenced From
- [Commands Index](README.md) — Parent CLI commands list.
- [CLI Overview Guide](../../../guide/02_cli_overview.md) — Introductory showcase.
