# `solix.collections` — Tree Set

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/TreeSet.slx`](../../../../libraries/solixlib/src/collections/TreeSet.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`TreeSet<T>` is the standard sorted unique-element set in `package solix.collections;`, implementing [`ISet<T>`](interfaces.md), `IReadOnlyCollection<T>`, `IIterable<T>`, and [`IStringable`](../core/interfaces.md). `TreeSet.slx` also exports `TreeSetIterator<T>` implementing [`IIterator<T>`](interfaces.md) for sorted cursor traversal. Internally, `TreeSet<T>` wraps a [`TreeMap<T, bool>`](tree_map.md) (`internal_map`) alongside an optional `int32(*)(T, T) custom_comparator` function pointer, guaranteeing $O(\log n)$ membership tests, insertions, removals, and sorted in-order iteration.

Implemented in pure Solix bytecode with zero `__native_solixlib` FFI dependencies, `TreeSet<T>` inherits AVL balancing and `weak` parent-pointer cycle avoidance from `TreeMap<T, bool>`. `TreeSet<T>` also defines a deterministic destructor `~TreeSet()` that calls `this.clear()`, forwarding cleanup into `TreeMap::clear()` so all AVL subtree links are released immediately upon destruction. Because `TreeSetIterator<T>` captures a sorted `List<T>` snapshot from `internal_map.keys()` at creation time, active iterators remain isolated from subsequent set modifications.

> [!NOTE]
> Use `TreeSet<T>` when elements must stay sorted or when `first()`, `last()`, or half-open `subset()` queries are needed. When ordering is not required, [`HashSet<T>`](hash_set.md) provides faster amortized $O(1)$ membership operations.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `TreeSet(...)` (4 overloads) / `~TreeSet()` | `TreeSet<T>` / — | — | Constructs a sorted set (empty, custom comparator, `T[]`, or `ICollection<T>`); destructor calls `clear()`. |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries element count/emptiness or clears backing `TreeMap<T, bool>`. |
| `contains(T)` / `add(T)` / `remove(T)` | `bool` | — | $O(\log n)$ membership check, unique insertion, or removal. |
| `first()` / `last()` | `T` | `NoSuchElementException` | Returns smallest or largest element in $O(\log n)$. |
| `subset(T from_element, T to_element)` | `TreeSet<T>` | — | Returns a new sorted `TreeSet<T>` containing elements in `[from_element, to_element)`. |
| `to_array()` / `to_list()` / `iterator()` / `for_each(...)` | `T[]` / `List<T>` / `IIterator<T>` / `void` | `NoSuchElementException` (`next()`) | Produces sorted ascending snapshots or opens `TreeSetIterator<T>`. |
| `union_with` / `intersect_with` / `difference_with` (`TreeSet<T>` \| `ISet<T>`) | `void` | — | In-place set algebra operations. |
| `is_subset_of` / `is_superset_of` (`TreeSet<T>` \| `ISet<T>`) | `bool` | — | Tests subset or superset relationships. |
| `to_string()` | `String` | — | Formats sorted elements as a string representation. |

## Constructors and Comparator Delegation

`TreeSet<T>` exposes four public constructors:

```solix
public TreeSet()
public TreeSet(int32(*)(T, T) comparator)
public TreeSet(T[] items)
public TreeSet(ICollection<T> other_collection)
```

The default constructor creates an empty `TreeMap<T, bool>` using natural `String`/`IComparable<T>`/relational ordering, while `TreeSet(int32(*)(T, T) comparator)` stores `custom_comparator` and forwards it to `new TreeMap<T, bool>(comparator)`. Both bulk constructors (`TreeSet(T[] items)` and `TreeSet(ICollection<T> other_collection)`) are null-safe and insert all elements from the source array or collection in order, deduplicating duplicates automatically.

## Membership, Ordered Queries, and `TreeSetIterator<T>`

`TreeSet<T>` implements the standard set surface alongside ordered boundary and range methods:

```solix
public int32 size()
public bool is_empty()
public void clear()
~TreeSet()
public bool contains(T item)
public bool add(T item)
public bool remove(T item)
public T first()
public T last()
public TreeSet<T> subset(T from_element, T to_element)
public T[] to_array()
public List<T> to_list()
public IIterator<T> iterator()
public void for_each(void(*)(T) action_callback)
public String to_string()
```

`add(item)` inserts `(item, true)` into `internal_map` and returns `true` only if `item` was not already present; `remove(item)` deletes `item` and returns `true` only if it existed. `first()` and `last()` return the minimum and maximum elements in the set, throwing [`NoSuchElementException`](../core/exceptions.md) (`"TreeSet is empty"`) if `is_empty()` is `true`.

`subset(from_element, to_element)` constructs a new `TreeSet<T>(this.custom_comparator)` containing all elements in the half-open interval `[from_element, to_element)` (elements greater than or equal to `from_element` and strictly less than `to_element`). When `custom_comparator != null`, bounds are evaluated using `custom_comparator`; otherwise, `subset` evaluates `current_element >= from_element` and `current_element < to_element`.

`to_list()`, `to_array()`, `iterator()`, `for_each(action_callback)`, and `to_string()` all emit or visit elements in ascending sorted order. `TreeSetIterator<T>` exposes `has_next()` and `next()`, throwing `NoSuchElementException` (`"Iterator exhausted"`) if `next()` is called past the end.

> [!WARNING]
> Calling `first()` or `last()` on an empty `TreeSet<T>` throws `NoSuchElementException`. Additionally, when using `subset` without a `custom_comparator`, element types must support relational `<` and `>=` operators directly.

## Set Algebra Operations

`TreeSet<T>` implements all five `ISet<T>` algebraic operations, overloaded for both `TreeSet<T>` and `ISet<T>` parameters:

```solix
public void union_with(TreeSet<T> other_set)
public void union_with(ISet<T> other_set)
public void intersect_with(TreeSet<T> other_set)
public void intersect_with(ISet<T> other_set)
public void difference_with(TreeSet<T> other_set)
public void difference_with(ISet<T> other_set)
public bool is_subset_of(TreeSet<T> other_set)
public bool is_subset_of(ISet<T> other_set)
public bool is_superset_of(TreeSet<T> other_set)
public bool is_superset_of(ISet<T> other_set)
```

`union_with` and `difference_with` treat `null` as a no-op, whereas `intersect_with(null)` clears the receiver set. `is_subset_of(null)` returns `false`, and `is_superset_of(null)` returns `true`.

## Usage Example

```solix
package examples.collections.treeset;

import solix.collections.IIterator;
import solix.collections.TreeSet;
import solix.core.NoSuchElementException;
import solix.io.Console;

public class Main {
    public static int32 main() {
        TreeSet<int32> priority_levels = new TreeSet<int32>();
        priority_levels.add(40);
        priority_levels.add(10);
        priority_levels.add(30);
        priority_levels.add(20);
        priority_levels.add(20);

        Console::println("First: " + priority_levels.first());
        Console::println("Last: " + priority_levels.last());

        TreeSet<int32> mid_range = priority_levels.subset(15, 35);
        Console::println("Subset [15, 35): " + mid_range.to_string());

        IIterator<int32> sorted_cursor = priority_levels.iterator();
        while (sorted_cursor.has_next()) {
            Console::println("Level: " + sorted_cursor.next());
        }

        priority_levels.clear();
        try {
            int32 missing_first = priority_levels.first();
            Console::println(missing_first);
        } catch (NoSuchElementException empty_error) {
            Console::println("Expected error: " + empty_error.get_message());
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent `solix.collections` package overview.
- [`TreeMap`](tree_map.md) — Provides the backing AVL tree, `weak` parent links, destructor cleanup, and ordered key queries used by `TreeSet<T>`.
- [`solix.collections` Interfaces](interfaces.md) — Defines `ISet<T>`, `IIterator<T>`, `IIterable<T>`, and `IReadOnlyCollection<T>`.
- [`Collections` Utility](collections_util.md) — Supplies `Collections::to_string<T>` used by `TreeSet::to_string()`.
- [`Exceptions`](../core/exceptions.md) — Defines `NoSuchElementException` thrown by `first()`, `last()`, and `TreeSetIterator::next()`.

### Used By / Referenced From
- [Collections Index](README.md) — Indexes `tree_set.md` as the standard AVL-ordered unique set specification.
