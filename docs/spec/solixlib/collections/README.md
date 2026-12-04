# Generic Collections Index

| Field | Value |
| :--- | :--- |
| **Tier** | Category Overview |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/`](../../../../libraries/solixlib/src/collections/) |
| **Last Verified** | `2026-12-03` |

## Summary

The `solix.collections` package provides the standard generic container, adapter, and sequence-algorithm layer of the Solix Standard Library (`solixlib`). Every data structure in this module is implemented in pure Solix bytecode on top of [`solix.core`](../core/README.md) primitives, core interfaces, and exception types, without delegating to `__native_solixlib` FFI bridges. Because collections are parameterized over arbitrary value and reference types, they participate directly in the runtime's deterministic Automatic Reference Counting (ARC) memory model, retaining strong references to stored elements and clearing backing slots or breaking back-pointer cycles when elements are removed or containers are destroyed.

All containers and adapters in `solix.collections` build on a unified contract hierarchy defined in [`interfaces.md`](interfaces.md), which separates read-only traversal (`IIterator<T>`, `IIterable<T>`, `IReadOnlyCollection<T>`) from mutable sequence, double-ended, set, and associative operations (`ICollection<T>`, `IList<T>`, `IDeque<T>`, `ISet<T>`, `IMap<K, V>`). Sequence equality, string formatting, sorting, and binary search are centralized in [`Collections`](collections_util.md) and [`Algorithms`](algorithms.md), ensuring consistent behavior across array-backed, node-backed, hashed, and tree-ordered containers.

> [!NOTE]
> Pure Solix collections rely on [`Primitives`](../core/primitives.md) for generic fallback hashing (`Primitives::hash_any<T>`) and [`String`](../core/string.md) / [`StringBuilder`](../core/string_builder.md) for element rendering, while native FFI boundaries for I/O, compression, and cryptography are documented separately in [Native Companion](../packaging/native_companion.md).

Choosing a collection depends on access pattern, ordering guarantees, and memory layout. Contiguous array-backed containers ([`List`](list.md), [`Stack`](stack.md), [`Queue`](queue.md), [`Deque`](deque.md), [`PriorityQueue`](priority_queue.md), [`CircularBuffer`](circular_buffer.md)) optimize cache locality and indexed or amortized-end operations. Node-linked and balanced-tree containers ([`LinkedList`](linked_list.md), [`TreeMap`](tree_map.md), [`TreeSet`](tree_set.md)) use explicit `weak` back-references (`previous_node` and `parent_node`) so cyclic node graphs never leak under ARC, while [`HashMap`](hash_map.md) and [`HashSet`](hash_set.md) provide amortized constant-time lookup via separate chaining.

## Module Types

| Spec | Description |
| :--- | :--- |
| [`interfaces`](interfaces.md) | Core generic contracts: `IIterator`, `IIterable`, `IReadOnlyCollection`, `ICollection`, `IList`, `IDeque`, `ISet`, and `IMap`. |
| [`algorithms`](algorithms.md) | Generic sorting, binary search, and sequence manipulation routines in `Algorithms`. |
| [`collections_util`](collections_util.md) | Static equality (`Collections::are_equal`) and iterable formatting (`Collections::to_string`) helpers. |
| [`key_value_pair`](key_value_pair.md) | Ordered `KeyValuePair<K, V>` tuple class returned by map entry views. |
| [`list`](list.md) | Growable array-backed `List<T>` and `ListIterator<T>` with functional combinators and sorting. |
| [`linked_list`](linked_list.md) | Doubly linked `LinkedList<T>`, `LinkedListNode<T>` (with `weak` `previous_node`), and `LinkedListIterator<T>`. |
| [`stack`](stack.md) | LIFO `Stack<T>` collection and `StackIterator<T>`. |
| [`queue`](queue.md) | FIFO `Queue<T>` collection. |
| [`deque`](deque.md) | Double-ended `Deque<T>` collection. |
| [`priority_queue`](priority_queue.md) | Binary-heap `PriorityQueue<T>`. |
| [`circular_buffer`](circular_buffer.md) | Fixed-capacity ring buffer `CircularBuffer<T>`. |
| [`hash_map`](hash_map.md) | Separate-chaining `HashMap<K, V>` with 75% load-factor resizing and custom hasher/equality hooks. |
| [`tree_map`](tree_map.md) | AVL-balanced ordered `TreeMap<K, V>` with `weak` parent links and navigable key queries. |
| [`hash_set`](hash_set.md) | `HashMap`-backed unique `HashSet<T>`, `HashSetIterator<T>`, and algebraic set operations. |
| [`tree_set`](tree_set.md) | `TreeMap`-backed sorted unique `TreeSet<T>`, `TreeSetIterator<T>`, and range `subset` queries. |
| [`bit_set`](bit_set.md) | Compact bit-vector `BitSet`. |

---

## References

### Uses / Redirects To
- [`interfaces`](interfaces.md) — Defines the foundational iterator, collection, list, deque, set, and map interfaces implemented across `solix.collections`.
- [`algorithms`](algorithms.md) — Provides generic sorting and search algorithms invoked by `List::sort` and user code.
- [`collections_util`](collections_util.md) — Supplies `Collections::are_equal` and `Collections::to_string` used by lists, maps, and sets.
- [`key_value_pair`](key_value_pair.md) — Defines `KeyValuePair<K, V>` returned by `IMap::entries` implementations.
- [`list`](list.md) — Specifies the growable array-backed `List<T>` and `ListIterator<T>`.
- [`linked_list`](linked_list.md) — Specifies the doubly linked `LinkedList<T>` with `weak` predecessor links and deterministic destructor cleanup.
- [`stack`](stack.md) — Specifies the LIFO `Stack<T>` container and its iterator.
- [`queue`](queue.md) — Specifies the FIFO `Queue<T>` container.
- [`deque`](deque.md) — Specifies the double-ended `Deque<T>` container.
- [`priority_queue`](priority_queue.md) — Specifies the binary-heap `PriorityQueue<T>` container.
- [`circular_buffer`](circular_buffer.md) — Specifies the fixed-capacity ring buffer `CircularBuffer<T>`.
- [`hash_map`](hash_map.md) — Specifies the separate-chaining `HashMap<K, V>` associative container.
- [`tree_map`](tree_map.md) — Specifies the AVL-balanced ordered `TreeMap<K, V>` associative container.
- [`hash_set`](hash_set.md) — Specifies the hash-backed unique `HashSet<T>` container.
- [`tree_set`](tree_set.md) — Specifies the AVL-ordered unique `TreeSet<T>` container.
- [`bit_set`](bit_set.md) — Specifies the compact bit-vector `BitSet` container.
- [`solix.core`](../core/README.md) — Supplies `IStringable`, `IEquatable`, `IHashable`, `IComparable`, `Optional`, `String`, `Primitives`, and exception classes.
- [Packaging Native Companion](../packaging/native_companion.md) — Documents the `__native_solixlib` boundary contrasted with pure Solix collections.

### Used By / Referenced From
- [Solixlib Index](../README.md) — Integrates `solix.collections` as the standard container subsystem within the Solix Standard Library.
- [Generics Guide](../../../guide/10_generics.md) — Introduces generic classes, interfaces, and collection usage in user-facing tutorials.
