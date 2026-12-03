# `.slxasm` Bytecode Disassembly Format

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `compilation` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-compilation/src/phases/emitter/disassembler.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Human-readable text disassembly rendering header flags, constant pools, class VTable layouts, function registers (`r0..`), exception ranges, and instruction mnemonics emitted by `emit_disassembly` or `solix info --disasm`.

## Format Contract
* Human-readable text disassembly rendering header flags, constant pools, class VTable layouts, function registers (`r0..`), exception ranges, and instruction mnemonics emitted by `emit_disassembly` or `solix info --disasm`.

---

## References

### Uses / Redirects To
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime VM ISA](../../runtime/execution/isa.md) — Encoded bytecode instruction words.

### Used By / Referenced From
- [Outputs Index](README.md) — Parent outputs group.
- [Runtime Binary Loader](../../runtime/loader/binary_loader.md) — Consumes emitted formats.
