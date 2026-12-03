# Binary Container Loader

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/context.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Deserializes `.slxb` and extracted `.slxp` payloads via checked `BinaryProgram::from_bytes`, interns UTF-8 string constants on `VirtualHeap`, computes single-pass `content_sha256`, and relocates multi-binary class/vtable/function tables (`R0013`, `R0024`).

## Loader Contract
* Deserializes `.slxb` and extracted `.slxp` payloads via checked `BinaryProgram::from_bytes`, interns UTF-8 string constants on `VirtualHeap`, computes single-pass `content_sha256`, and relocates multi-binary class/vtable/function tables (`R0013`, `R0024`).

---

## References

### Uses / Redirects To
- [Loader Index](README.md) — Parent loader group.
- [Runtime Traps](../errors/runtime_traps.md) — `R0008`, `R0013`, `R0020`, `R0023`–`R0025`.
- [SLXB Format](../../compilation/outputs/slxb_format.md) — Binary layout decoded.
- [SLXB Symbols](../../compilation/outputs/slxb_symbols.md) — Content-addressed symbols.

### Used By / Referenced From
- [Loader Index](README.md) — Parent loader group.
