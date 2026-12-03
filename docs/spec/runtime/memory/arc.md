# Deterministic Automatic Reference Counting (ARC)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `runtime` |
| **Status** | Normative Reference |
| **Source Scope** | `crates/solix-runtime/src/memory/arc.rs` |
| **Last Verified** | `2026-12-03` |

## Summary
Retains (`inc_ref`) and releases (`dec_ref`) heap references deterministically on assignments and scope exits; triggers immediate destructor (`~ClassName()`) execution when strong `ref_count == 0`, respects `FLAG_WEAK` non-owning references, and buffers cycle-capable decrements when cycles exist.

## Memory Contract
* Retains (`inc_ref`) and releases (`dec_ref`) heap references deterministically on assignments and scope exits; triggers immediate destructor (`~ClassName()`) execution when strong `ref_count == 0`, respects `FLAG_WEAK` non-owning references, and buffers cycle-capable decrements when cycles exist.

---

## References

### Uses / Redirects To
- [Memory Index](README.md) — Parent memory group.
- [Runtime Traps](../errors/runtime_traps.md) — Memory & unwinding traps.
- [Weak Modifier](../../language/modifiers/weak.md) — Non-owning `weak` field syntax.
- [Destructor Declaration](../../language/statements/declarations/destructor.md) — Deterministic cleanup hooks.

### Used By / Referenced From
- [Memory Index](README.md) — Parent memory group.
