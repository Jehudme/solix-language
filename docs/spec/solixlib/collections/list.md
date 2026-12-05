# `solix.collections` — List

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/List.slx`](../../../../libraries/solixlib/src/collections/List.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`List<T>` and its companion cursor `ListIterator<T>` in `package solix.collections;` implement a contiguous, dynamically resized array-backed sequence conforming to [`IList<T>`](interfaces.md), [`ICollection<T>`](interfaces.md), [`IIterable<T>`](interfaces.md), and [`IStringable`](../core/interfaces.md). It is the default general-purpose sequence container in Solix when indexed random access ($O(1)$) and cache-friendly iteration matter more than mid-sequence insertion.

Both classes are written in pure Solix bytecode without `__native_solixlib` FFI backing. Under Solix Automatic Reference Counting (ARC), `List<T>` retains strong references to its backing array `this.data` and every active element in `[0, this.count)`. When elements are removed via `remove_at` or cleared via `clear()`, `List<T>` explicitly writes `default(T)` into vacated slots so stale object references are released immediately rather than lingering in unused tail capacity.

> [!NOTE]
> Element equality checks in `index_of`, `contains`, and `remove` delegate to [`Collections::are_equal`](collections_util.md), while `sort` delegates to [`Algorithms::sort`](algorithms.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `data` / `count` | `T[]` / `int32` | — | Public backing storage array and active element count. |
| `List()` / `(int32)` / `(T[])` / `(ICollection<T>)` / `List::of<T, args...>(...)` | `List<T>` | `IllegalArgumentException` (negative capacity) | Constructs a dynamic array list or packs variadic arguments. |
| `size()` / `capacity()` / `is_empty()` / `clear()` / `shrink_to_fit()` | `int32` / `bool` / `void` | — | Queries dimensions, clears slots to `default(T)`, or compacts backing array. |
| `ensure_capacity(int32 minimum_capacity)` | `void` | `OutOfMemoryException` (beyond `2^30`) | Ensures backing capacity is at least `minimum_capacity`. |
| `get(int32)` / `set(int32, T)` / `operator[]` / `insert(int32, T)` / `remove_at(int32)` | `T` / `void` | `IndexOutOfBoundsException` | Indexed read, replace, `[]` subscript get/set, insertion, or removal. |
| `add(T)` / `remove(T)` / `index_of(T)` / `contains(T)` | `void` / `bool` / `int32` / `bool` | `OutOfMemoryException` (`add` overflow) | Appends element, removes first match, or searches via `Collections::are_equal`. |
| `sub_list(int32, int32)` / `reverse()` / `sort(comparator)` | `List<T>` / `void` | `IndexOutOfBoundsException` (`sub_list`), `ArgumentNullException` (`sort`) | Slices a sub-range, reverses in place, or sorts via `Algorithms::sort`. |
| `filter` / `map<U>` / `reduce` / `any` / `all` / `count_if` / `find` / `for_each` | varies | `ArgumentNullException`, `NoSuchElementException` (1-arg `reduce` on empty) | Higher-order functional queries and transformations. |
| `to_array()` / `iterator()` / `to_string()` | `T[]` / `IIterator<T>` / `String` | `NoSuchElementException` (`next()`) | Copies elements, opens `ListIterator<T>`, or formats as string. |

## Internal Representation, Capacity & ARC Ownership

`List<T>` exposes two public fields: `public T[] data;` (the backing contiguous array) and `public int32 count;` (the logical element count). The allocated capacity is `this.data.length`, which is always at least `4` after construction and grows dynamically as elements are appended.

Capacity growth is governed by `ensure_capacity(int32 minimum_capacity)`. Any request where `minimum_capacity < 0` or `minimum_capacity > 1073741824` ($2^{30}$) throws [`OutOfMemoryException`](../core/exceptions.md). When `minimum_capacity > this.data.length`, `List<T>` doubles the current array length (`this.data.length * 2`), clamping overflow or values above `1073741824` to `1073741824`, and raising `new_capacity` to `minimum_capacity` if doubling is still insufficient. A new `T[new_capacity]` array is allocated, active elements `[0, count)` are copied, and `this.data` is replaced. Conversely, `shrink_to_fit()` reallocates `this.data` to `count > 4 ? count : 4` whenever `this.data.length > this.count`, reclaiming excess heap capacity while preserving the minimum floor of `4`.

> [!IMPORTANT]
> `clear()` overwrites every slot in `[0, this.count)` with `default(T)` and resets `this.count` to `0`, releasing ARC-managed elements immediately while keeping the allocated `this.data.length` capacity intact for reuse.

## Constructors & Static Factory

`List<T>` provides four constructors and one variadic static factory. The parameterless `List()` constructor allocates a backing array of `16` elements with `count = 0`. `List(int32 initial_capacity)` throws [`IllegalArgumentException`](../core/exceptions.md) if `initial_capacity < 0`, clamps values below `4` up to `4`, and initializes `count = 0`. `List(T[] initial_items)` falls back to capacity `16` when `initial_items == null`, or copies all elements from `initial_items` into a backing array of length `max(initial_items.length, 4)`. `List(ICollection<T> other_collection)` similarly defaults to capacity `16` on `null`, or allocates `max(other_collection.size(), 4)` and populates elements via `other_collection.iterator()`.

The static factory `List::of<T, args...>(args... items)` accepts a variadic argument pack, allocates a `List<T>` sized to `items.length`, and appends each element cast to `T` in argument order.

```solix
public List();
public List(int32 initial_capacity);
public List(T[] initial_items);
public List(ICollection<T> other_collection);
public static List<T> of<T, args...>(args... items);
```

## Core Sequence, Indexing & Mutation Methods

Read-only inspection methods include `int32 size()` (returns `this.count`), `int32 capacity()` (returns `this.data.length`), `bool is_empty()`, `T[] to_array()` (returns a freshly allocated dense `T[this.count]` copy), and `String to_string()` (delegates to `Collections::to_string<T>(this)`).

Positional access and mutation validate indices strictly. `T get(int32 index)`, `T operator[](int32 index)`, `T set(int32 index, T item)`, and `void operator[](int32 index, T item)` require `0 <= index < this.count`, throwing `IndexOutOfBoundsException` otherwise; `set` returns the overwritten element. `void add(T item)` ensures capacity for `this.count + 1` and appends at the tail in amortized $O(1)$ time. `void insert(int32 index, T item)` permits `0 <= index <= this.count` (throwing `IndexOutOfBoundsException` outside that range), ensures capacity, shifts elements `[index, count)` right by one slot, and stores `item`. `T remove_at(int32 index)` requires `0 <= index < this.count`, shifts `[index + 1, count)` left by one slot, clears `this.data[this.count - 1]` to `default(T)` for ARC release, decrements `this.count`, and returns the removed element.

```solix
public int32 size();
public int32 capacity();
public bool is_empty();
public void clear();
public T[] to_array();
public void ensure_capacity(int32 minimum_capacity);
public void shrink_to_fit();
public T get(int32 index);
public T set(int32 index, T item);
public T operator[](int32 index);
public void operator[](int32 index, T item);
public void add(T item);
public void insert(int32 index, T item);
public T remove_at(int32 index);
public bool remove(T item);
public int32 index_of(T item);
public bool contains(T item);
public List<T> sub_list(int32 start_index, int32 count_to_take);
public void reverse();
public String to_string();
```

Value-based search and slicing build on these primitives. `int32 index_of(T item)` scans `[0, this.count)` using `Collections::are_equal<T>(this.data[search_index], item)` and returns the first matching index or `-1`. `bool contains(T item)` returns `this.index_of(item) != -1`, and `bool remove(T item)` removes the first match via `remove_at` and returns `true` if found. `List<T> sub_list(int32 start_index, int32 count_to_take)` throws `IndexOutOfBoundsException` if `start_index < 0`, `count_to_take < 0`, or `start_index + count_to_take > this.count`, and otherwise returns a new `List<T>` containing the requested slice. `void reverse()` reverses the elements in place using two converging indices.

## Functional Combinators, Sorting & Iteration

`List<T>` provides higher-order traversal and transformation methods accepting function pointers. `void for_each(void(*)(T) action)` silently returns if `action == null`; otherwise it invokes `action` on each element from `0` to `this.count - 1`. By contrast, `filter`, `map`, `reduce`, `any`, `all`, `count_if`, `find`, and `sort` all throw [`ArgumentNullException`](../core/exceptions.md) when given a `null` callback.

`List<T> filter(bool(*)(T) predicate)` returns a new `List<T>` of matching elements. `List<U> map<U>(U(*)(T) transform)` allocates a `List<U>(this.count)` and appends `transform(element)` for each item. Two `reduce` overloads are provided: `T reduce(T initial_value, T(*)(T, T) accumulator)` folds left starting from `initial_value` (returning `initial_value` on an empty list), whereas `T reduce(T(*)(T, T) accumulator)` throws `NoSuchElementException` if `this.count == 0` and otherwise folds left starting from `this.data[0]`. `bool any(bool(*)(T) predicate)`, `bool all(bool(*)(T) predicate)`, and `int32 count_if(bool(*)(T) predicate)` evaluate predicates across `[0, this.count)` (with `any` and `all` short-circuiting). `Optional<T> find(bool(*)(T) predicate)` returns [`Optional::of`](../core/optional.md) for the first match or `Optional::empty()`. `void sort(int32(*)(T, T) comparator)` delegates in-place sorting to `Algorithms::sort<T>(this, comparator)`.

```solix
public void for_each(void(*)(T) action);
public List<T> filter(bool(*)(T) predicate);
public List<U> map<U>(U(*)(T) transform);
public T reduce(T initial_value, T(*)(T, T) accumulator);
public T reduce(T(*)(T, T) accumulator);
public bool any(bool(*)(T) predicate);
public bool all(bool(*)(T) predicate);
public int32 count_if(bool(*)(T) predicate);
public Optional<T> find(bool(*)(T) predicate);
public void sort(int32(*)(T, T) comparator);
public IIterator<T> iterator();
```

`IIterator<T> iterator()` returns `new ListIterator<T>(this.data, this.count)`. `ListIterator<T>` stores `data`, `count`, and `cursor = 0`. `has_next()` returns `this.cursor < this.count`, and `next()` throws `NoSuchElementException("Iterator exhausted")` when `this.cursor >= this.count`. Because `ListIterator<T>` captures the `data` array reference and `count` at creation time, a subsequent reallocation (`ensure_capacity` or `shrink_to_fit`) leaves the iterator reading the previous array snapshot, whereas in-place `set` mutations without reallocation are visible to the iterator.

```solix
public class ListIterator<T> implements IIterator<T> {
    public ListIterator(T[] data_array, int32 element_count);
    public bool has_next();
    public T next();
}
```

## Example

The following `GL-0011`-compliant program constructs a `List<int32>`, filters even numbers, sorts in ascending order, and iterates the result.

```solix
package example.collections.list;

import solix.collections.IIterator;
import solix.collections.List;
import solix.io.Console;
import solix.core.String;

public class Main {
    private static bool is_even(int32 candidate) {
        return (candidate % 2) == 0;
    }

    private static int32 compare_ascending(int32 left_val, int32 right_val) {
        if (left_val < right_val) {
            return -1;
        }
        if (left_val > right_val) {
            return 1;
        }
        return 0;
    }

    public static int32 main() {
        List<int32> numbers = new List<int32>(4);
        numbers.add(12);
        numbers.add(7);
        numbers.add(4);
        numbers.add(9);
        numbers.add(2);

        List<int32> evens = numbers.filter(Main::is_even);
        evens.sort(Main::compare_ascending);

        IIterator<int32> cursor = evens.iterator();
        while (cursor.has_next()) {
            Console::println(String::from_int32(cursor.next()));
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Collections Index`](README.md) — Parent `solix.collections` category overview.
- [`Interfaces`](interfaces.md) — Defines `IList<T>`, `ICollection<T>`, `IIterable<T>`, and `IIterator<T>`.
- [`Collections Utilities`](collections_util.md) — Provides `Collections::are_equal` and `Collections::to_string`.
- [`Algorithms`](algorithms.md) — Provides `Algorithms::sort` invoked by `List::sort`.
- [`Core Exceptions`](../core/exceptions.md) — Defines `IllegalArgumentException`, `IndexOutOfBoundsException`, `ArgumentNullException`, `NoSuchElementException`, and `OutOfMemoryException`.
- [`Optional`](../core/optional.md) — Documents `Optional<T>` returned by `List::find`.

### Used By / Referenced From
- [`Collections Index`](README.md) — Indexes `list.md` as the primary contiguous sequence container.
- [`Interfaces`](interfaces.md) — Returns `List<T>` from `IMap::keys`, `IMap::values`, and `IMap::entries`.
- [`HashMap`](hash_map.md) — Materializes key, value, and entry snapshots as `List` instances.
- [`TreeMap`](tree_map.md) — Materializes sorted key, value, and entry snapshots as `List` instances.
- [`HashSet`](hash_set.md) — Returns `List<T>` from `to_list()` and snapshots keys in `HashSetIterator<T>`.
- [`TreeSet`](tree_set.md) — Returns `List<T>` from `to_list()` and snapshots sorted keys in `TreeSetIterator<T>`.
