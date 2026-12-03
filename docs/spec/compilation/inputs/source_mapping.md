# Source File Mapping & Diagnostics Origin

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | ``crates/solix-common/src/span.rs`, `crates/solix-compilation/src/phases/parser/statements/span_remap.rs`` |
| **Last Verified** | `2026-12-03` |

## Summary
Associates compiled AST spans and bytecode source maps with `SourceId` indices and file path tables for multi-file packages and manifest-synthesized entrypoints.

> [!NOTE]
> Defined with `#![forbid(unsafe_code)]` and deterministic value semantics so repeated builds remain reproducible across host OSes.

## Contract Details
* Associates compiled AST spans and bytecode source maps with `SourceId` indices and file path tables for multi-file packages and manifest-synthesized entrypoints.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent inputs group.
- [Pipeline Index](../pipeline/README.md) — Pipeline stages consuming inputs.
- [Language Architecture](../../../architecture/language.md) — Surface language semantics.

### Used By / Referenced From
- [Inputs Index](README.md) — Parent inputs group.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Configures semantic-only inputs.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Configures bytecode emission inputs.
