# `solix.collections` — Priority Queue

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/PriorityQueue.slx`](../../../../libraries/solixlib/src/collections/PriorityQueue.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`PriorityQueue<T>` is a generic binary min-heap in `package solix.collections;` implementing [`IReadOnlyCollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md). By default, it orders elements using `<` so the smallest element sits at the root and is returned first by `peek()` and `dequeue()`; alternatively, callers can supply a custom comparator function pointer `int32(*)(T, T)` to define arbitrary min-heap, max-heap, or multi-key priority orderings.

The heap is stored in a flat [`List<T>`](list.md) (`heap_elements`) using standard 0-based binary-tree index arithmetic: for a node at `element_index`, its parent resides at `(element_index - 1) / 2` and its left and right children reside at `2 * element_index + 1` and `2 * element_index + 2`. Insertions append to the end of `heap_elements` and restore the heap invariant via `sift_up`, whereas extractions swap the last element into index `0` and restore the invariant via `sift_down`. All memory ownership and ARC reference counting are managed through `List<T>`.

> [!NOTE]
> `PriorityQueue<T>` and `PriorityQueueIterator<T>` are implemented **100% in pure Solix** on top of `List<T>` without `__native_solixlib` FFI calls (see [Native Companion](../packaging/native_companion.md)).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `PriorityQueue()` / `PriorityQueue(int32(*)(T, T) comparator)` | `PriorityQueue<T>` | — | Constructs a min-heap using `IComparable<T>` / natural order or custom `comparator`. |
| `enqueue(T item)` / `push(T item)` | `void` | `OutOfMemoryException` (via `List`) | Inserts `item` and restores binary-heap order via sift-up in $O(\log n)$. |
| `dequeue()` / `pop()` | `T` | `InvalidOperationException` | Removes and returns the highest-priority (minimum) element in $O(\log n)$. |
| `peek()` | `T` | `InvalidOperationException` | Inspects the root minimum element in $O(1)$ without removal. |
| `size()` / `is_empty()` / `clear()` / `contains(T)` | `int32` / `bool` / `void` | — | Queries count/emptiness/membership or clears the backing heap list. |
| `to_array()` / `for_each(...)` / `iterator()` / `to_string()` | `T[]` / `void` / `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Traverses backing heap-array order or formats as string. |

## Binary-Heap Semantics & Generic Constraints

When constructed without a comparator (`custom_comparator == null`), `has_higher_priority(first_item, second_item)` handles `null` deterministically before falling back to `first_item < second_item`: if both items are `null`, neither has higher priority (`false`); if only `first_item` is `null`, it has lower priority (`false`); if only `second_item` is `null`, `first_item` has higher priority (`true`). Non-null elements in default mode must therefore support the `<` operator (such as `int32`, `int64`, `float64`, or types supporting `<`).

When a `custom_comparator` of type `int32(*)(T, T)` is supplied, `has_higher_priority(first_item, second_item)` invokes `custom_comparator(first_item, second_item)` and treats a return value `< 0` as `first_item` having higher priority than `second_item`. Because `PriorityQueue<T>` implements `IReadOnlyCollection<T>` rather than `ICollection<T>`, it does not expose arbitrary `remove(T item)` by value; removal always extracts the highest-priority root via `dequeue()` or `pop()`.

> [!IMPORTANT]
> **Heap-Array Iteration Order:** Both `PriorityQueueIterator<T>` and `to_array()` traverse `heap_elements` in internal heap-array index order (`0..size()`), **not** sorted priority order. To consume elements in priority order, repeatedly call `dequeue()` while `!is_empty()`.

## Constructors & Public API

### Constructors

```solix
public PriorityQueue()
public PriorityQueue(int32(*)(T, T) comparator)
```

`PriorityQueue()` creates an empty min-heap with `custom_comparator = null`. `PriorityQueue(int32(*)(T, T) comparator)` creates an empty heap governed by `comparator`, where returning a negative `int32` places the first argument closer to the root.

### Heap Operations & Collection Methods

```solix
public void enqueue(T item)
public void push(T item)
public T dequeue()
public T pop()
public T peek()
public int32 size()
public bool is_empty()
public void clear()
public T[] to_array()
public bool contains(T item)
public void for_each(void(*)(T) action_callback)
public IIterator<T> iterator()
public String to_string()
```

`enqueue(T item)` and its alias `push(T item)` append `item` to `heap_elements` and call `sift_up` in $O(\log N)$ amortized time. `dequeue()` and its alias `pop()` guard against an empty heap—throwing `InvalidOperationException("PriorityQueue is empty")` if empty—then save index `0`, remove the last element with `heap_elements.remove_at(last_index)`, place that last element at index `0` if elements remain, and call `sift_down(0)` in $O(\log N)$ time. `peek()` throws `InvalidOperationException("PriorityQueue is empty")` when empty and otherwise returns `heap_elements.get(0)` in $O(1)$ time.

`size()` and `is_empty()` run in $O(1)$ time. `clear()`, `to_array()`, `contains(T item)`, and `to_string()` delegate to `heap_elements` (note that `to_string()` calls `Collections::to_string<T>(this.heap_elements)`) in $O(N)$ time. `for_each(void(*)(T) action_callback)` returns immediately if `action_callback == null` and otherwise forwards to `heap_elements.for_each(action_callback)` in $O(N)$ time.

### Iteration (`PriorityQueueIterator<T>`)

```solix
public class PriorityQueueIterator<T> implements IIterator<T>
public PriorityQueueIterator(List<T> heap)
public bool has_next()
public T next()
```

`iterator()` returns a `PriorityQueueIterator<T>` over `heap_elements` starting at `iteration_index = 0`. `has_next()` returns `iteration_index < heap_items.size()`, and `next()` returns the element at `iteration_index` before incrementing it, throwing `NoSuchElementException("Iterator exhausted")` once exhausted.

## Complexity & Error Behavior

`enqueue` / `push` and `dequeue` / `pop` run in $O(\log N)$ time ($O(\log N)$ amortized on insertion when `List<T>` resizes), `peek`, `size`, and `is_empty` run in $O(1)$ time, and `contains`, `clear`, `to_array`, `for_each`, and `to_string` run in $O(N)$ time. Space complexity is $O(N)$.

> [!WARNING]
> Unlike `Deque<T>`, `Queue<T>`, and `Stack<T>` (which throw `NoSuchElementException` on empty removal/peek), `PriorityQueue<T>.dequeue()`, `pop()`, and `peek()` throw `InvalidOperationException("PriorityQueue is empty")` when the heap is empty. `PriorityQueueIterator<T>.next()` still throws `NoSuchElementException` when exhausted.

## Usage Example

```solix
package example.collections;

import solix.collections.PriorityQueue;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 compare_descending(int32 left_value, int32 right_value) {
        if (left_value > right_value) {
            return -1;
        }
        if (left_value < right_value) {
            return 1;
        }
        return 0;
    }

    public static int32 main() {
        PriorityQueue<int32> min_heap = new PriorityQueue<int32>();
        min_heap.enqueue(30);
        min_heap.enqueue(10);
        min_heap.enqueue(20);
        Console::println("Min root: " + String::from_int(min_heap.dequeue()));

        PriorityQueue<int32> max_heap = new PriorityQueue<int32>(Main::compare_descending);
        max_heap.push(30);
        max_heap.push(10);
        max_heap.push(20);
        Console::println("Max root: " + String::from_int(max_heap.dequeue()));
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent category overview indexing all `solix.collections` types.
- [List](list.md) — Backing dynamic array (`heap_elements`) storing the binary heap nodes.
- [Collection Interfaces](interfaces.md) — Defines `IReadOnlyCollection<T>`, `IIterable<T>`, and `IIterator<T>` implemented by `PriorityQueue<T>` and `PriorityQueueIterator<T>`.
- [Collections Utility](collections_util.md) — Provides `Collections::to_string<T>` used by `PriorityQueue<T>.to_string()`.
- [Core Exceptions](../core/exceptions.md) — Defines `InvalidOperationException` and `NoSuchElementException` thrown by `PriorityQueue<T>` and `PriorityQueueIterator<T>`.

### Used By / Referenced From
- [Collections Index](README.md) — Lists `PriorityQueue<T>` in the `solix.collections` module table.
