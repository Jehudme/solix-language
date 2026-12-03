# `solix.collections` — Priority Queue

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/PriorityQueue.slx`](../../../../../libraries/solixlib/src/collections/PriorityQueue.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Binary-heap `PriorityQueue`.

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `PriorityQueueIterator<T>`, class `PriorityQueue<T>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `bool has_next()`
- `T next()`
- `void enqueue(T item)`
- `void push(T item)`
- `T dequeue()`
- `T pop()`
- `T peek()`
- `int32 size()`
- `bool is_empty()`
- `void clear()`
- `T[] to_array()`
- `bool contains(T item)`
- `void for_each(void(*)`
- `IIterator<T> iterator()`
- `String to_string()`

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Collections Index](README.md) — Parent module category.
