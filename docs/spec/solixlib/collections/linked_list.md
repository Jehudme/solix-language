# `solix.collections` — Linked List

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/LinkedList.slx`](../../../../../libraries/solixlib/src/collections/LinkedList.slx) |
| **Last Verified** | `2026-12-03` |

## Summary
Doubly linked list with `weak` parent/prev links (`LinkedList`).

> [!NOTE]
> **Package:** `package solix.collections;` | **Declarations:** class `LinkedListNode<T>`, class `LinkedListIterator<T>`, class `LinkedList<T>`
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
- `T remove_first()`
- `T remove_last()`
- `T pop_front()`
- `T pop_back()`
- `T peek_first()`
- `T peek_last()`
- `void add(T item)`
- `T get(int32 index)`
- `T set(int32 index, T item)`
- `void insert(int32 index, T item)`
- `T remove_at(int32 index)`
- `bool remove(T item)`
- `int32 index_of(T item)`
- `bool contains(T item)`
- `T[] to_array()`
- `void reverse()`
- `LinkedList<T> filter(bool(*)`
- `void for_each(void(*)`
- `IIterator<T> iterator()`

---

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent module category.
- [Native Companion](../packaging/native_companion.md) — `__native_solixlib` FFI boundary.

### Used By / Referenced From
- [Collections Index](README.md) — Parent module category.
