# `solix.collections` — Deque

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Deque.slx`](../../../../../libraries/solixlib/src/collections/Deque.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Double-ended `Deque` collection.

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `DequeIterator<T>`, class `Deque<T>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `bool has_next()`
- `T next()`
- `int32 size()`
- `bool is_empty()`
- `void clear()`
- `void add_first(T item)`
- `void add_last(T item)`
- `void push_front(T item)`
- `void push_back(T item)`
- `void add(T item)`
- `T remove_first()`
- `T remove_last()`
- `T pop_front()`
- `T pop_back()`
- `T peek_first()`
- `T peek_last()`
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
