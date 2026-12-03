# `solix.collections` — Circular Buffer

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/CircularBuffer.slx`](../../../../../libraries/solixlib/src/collections/CircularBuffer.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Fixed-capacity ring buffer `CircularBuffer`.

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `CircularBufferIterator<T>`, class `CircularBuffer<T>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `bool has_next()`
- `T next()`
- `int32 capacity()`
- `int32 size()`
- `bool is_empty()`
- `bool is_full()`
- `void clear()`
- `void write(T item)`
- `void add(T item)`
- `T read()`
- `T peek()`
- `T get(int32 index)`
- `bool contains(T item)`
- `bool remove(T item)`
- `T[] to_array()`
- `IIterator<T> iterator()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Collections Index](README.md) — Parent module category.
