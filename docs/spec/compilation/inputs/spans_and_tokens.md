# Source Spans & Lexical Token Streams

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | ``crates/solix-common/src/span.rs`, `crates/solix-common/src/tokens.rs`` |
| **Last Verified** | `2026-12-03` |

## Summary
Defines byte-offset `Span { start, end, source_id }` coordinates and `Token { kind, span }` slices shared cleanly across lexing, parsing, binding, emission, and LSP diagnostics.

> [!NOTE]
> Defined with `#![forbid(unsafe_code)]` and deterministic value semantics so repeated builds remain reproducible across host OSes.

## Contract Details
* Defines byte-offset `Span { start, end, source_id }` coordinates and `Token { kind, span }` slices shared cleanly across lexing, parsing, binding, emission, and LSP diagnostics.

---

## References

### Uses / Redirects To
- [Inputs Index](README.md) — Parent inputs group.
- [Pipeline Index](../pipeline/README.md) — Pipeline stages consuming inputs.

### Used By / Referenced From
- [Inputs Index](README.md) — Parent inputs group.
- [Toolchain Check Command](../../toolchain/commands/check.md) — Configures semantic-only inputs.
- [Toolchain Compile Command](../../toolchain/commands/compile.md) — Configures bytecode emission inputs.
