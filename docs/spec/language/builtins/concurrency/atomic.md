# `Atomic<T>` (`solix.core.Atomic`)

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `language` |
| **Status** | Normative Reference |
| **Source Scope** | [`crates/solix-compilation/src/prelude.slx`](../../../../../crates/solix-compilation/src/prelude.slx), [`crates/solix-runtime/src/native/sync_builtins.rs`](../../../../../crates/solix-runtime/src/native/sync_builtins.rs) |
| **Last Verified** | `2026-12-27` |

## Summary

`solix.core.Atomic<T>` provides thread-safe atomic reads, writes, exchanges, compare-and-exchange (CAS), and fetch-modify operations. Uncontended scalar operations are intercepted inline by Cranelift JIT codegen, while other cases use `sync_builtins.rs`.

## Constructor & Destructor

- `public Atomic(T initial)` - initializes the atomic slot to `initial`.
- `~Atomic()` - invokes `Atomic::native_destroy(this)` for deterministic cleanup.

## Methods

| Signature | Behavior |
| :--- | :--- |
| `public T load()` | Atomically reads and returns the current value. |
| `public void store(T desired)` | Atomically stores `desired`. |
| `public T exchange(T desired)` | Atomically replaces the value with `desired` and returns the previous value. |
| `public bool compare_exchange(T expected, T desired)` | Replaces the value with `desired` if it equals `expected`; returns `true` on swap. |
| `public T fetch_add(T delta)` | Atomically adds `delta` and returns the previous value. |
| `public T fetch_sub(T delta)` | Atomically subtracts `delta` and returns the previous value. |
| `public T fetch_and(T mask)` | Atomically computes bitwise AND with `mask` and returns the previous value. |
| `public T fetch_or(T mask)` | Atomically computes bitwise OR with `mask` and returns the previous value. |
| `public T fetch_xor(T mask)` | Atomically computes bitwise XOR with `mask` and returns the previous value. |

---

## References

### Uses / Redirects To
- [Concurrency Built-ins](README.md): Parent category index.
- [VM Built-in Intrinsics](../../../runtime/execution/builtins.md): Runtime `sync_builtins.rs` backing.

### Used By / Referenced From
- [Concurrency Built-ins](README.md): Lists `Atomic<T>` in the concurrency catalog.
- [Multithreading Guide](../../../../guide/16_multithreading.md): Usage examples for atomic counters and flags.
