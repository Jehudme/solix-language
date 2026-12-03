# `solix.collections` — Queue

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Queue.slx`](../../../../../libraries/solixlib/src/collections/Queue.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
FIFO `Queue` collection.

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `Queue<T>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `int32 size()`
- `bool is_empty()`
- `void clear()`
- `void enqueue(T item)`
- `void add(T item)`
- `T dequeue()`
- `T peek()`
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
