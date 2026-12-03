# CLI Argument Dispatcher (`cli.rs`, `main.rs`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `toolchain` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-toolchain/src/cli.rs, crates/solix-toolchain/src/main.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Parses `solix` CLI invocations via `clap`, prints `--version` cleanly, runs first-use bundled package bootstrap, and routes each of the 19 `Commands` variants to its command executor.

## CLI Component Contract
* Parses `solix` CLI invocations via `clap`, prints `--version` cleanly, runs first-use bundled package bootstrap, and routes each of the 19 `Commands` variants to its command executor.

---

## References

### Uses / Redirects To
- [CLI Core Index](README.md) — Parent CLI core group.

### Used By / Referenced From
- [CLI Core Index](README.md) — Parent CLI core group.
