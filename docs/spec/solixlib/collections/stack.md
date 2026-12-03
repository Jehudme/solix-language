# `solix.collections` — Stack

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Stack.slx`](../../../../../libraries/solixlib/src/collections/Stack.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
LIFO `Stack` collection & iterator.

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `StackIterator<T>`, class `Stack<T>`
> **Implementation Boundary:** Pure Solix implementation.

## Exported Public Signatures (Excerpt)
- `bool has_next()`
- `T next()`
- `int32 size()`
- `bool is_empty()`
- `void clear()`
- `void push(T item)`
- `void add(T item)`
- `T pop()`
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
