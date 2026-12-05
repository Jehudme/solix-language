# `solix.collections` — Interfaces

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/Interfaces.slx`](../../../../libraries/solixlib/src/collections/Interfaces.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `Interfaces.slx` module defines the eight foundational generic contracts of `package solix.collections;`: `IIterator<T>`, `IIterable<T>`, `IReadOnlyCollection<T>`, `ICollection<T>`, `IList<T>`, `IDeque<T>`, `ISet<T>`, and `IMap<K, V>`. Together, these interfaces decouple traversal, read-only inspection, sequential mutation, double-ended queuing, mathematical set algebra, and key-value association from concrete memory layouts such as contiguous arrays, doubly linked nodes, hash tables, or AVL trees.

Every interface in this module is declared in pure Solix bytecode with zero `__native_solixlib` FFI backing. Because Solix interfaces specify method signatures without instance fields, they impose no direct ARC storage overhead on their own; instead, concrete implementing classes manage element retention, `weak` back-links, and slot clearing according to their internal representation. Iterators returned by `IIterable<T>::iterator()` are independent cursor objects, and `IReadOnlyCollection<T>` and `IMap<K, V>` extend [`IStringable`](../core/interfaces.md) so every standard collection supports diagnostic string formatting via `to_string()`.

> [!NOTE]
> Interface contracts here rely on [`IStringable`](../core/interfaces.md) and [`String`](../core/string.md) from `solix.core`. Concrete implementations also depend on [`List`](list.md) and [`KeyValuePair`](key_value_pair.md) for `IMap<K, V>` view methods (`keys()`, `values()`, `entries()`).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `IIterator<T>`: `has_next()`, `next()` | `bool`, `T` | `NoSuchElementException` (`next()`) | Forward cursor over elements of a collection. |
| `IIterable<T>`: `iterator()` | `IIterator<T>` | — | Produces a fresh iterator over elements. |
| `IReadOnlyCollection<T>`: `size()`, `is_empty()`, `contains(T)`, `to_string()` | `int32`, `bool`, `bool`, `String` | — | Extends `IIterable<T>` & `IStringable` with read-only size and membership queries. |
| `ICollection<T>`: `add(T)`, `remove(T)`, `clear()`, `to_array()` | `void`, `bool`, `void`, `T[]` | — | Extends `IReadOnlyCollection<T>` with mutation and array export. |
| `IList<T>`: `get`, `set`, `insert`, `remove_at`, `index_of` | `T`, `T`, `void`, `T`, `int32` | `IndexOutOfBoundsException` | Extends `ICollection<T>` with positional indexed access. |
| `IDeque<T>`: `add_first`, `add_last`, `remove_first`, `remove_last`, `peek_first`, `peek_last` | `void`, `T` | `NoSuchElementException` | Extends `ICollection<T>` with double-ended queue operations. |
| `ISet<T>`: `add`, `remove`, `clear`, `to_array`, `union_with`, `intersect_with`, `difference_with`, `is_subset_of`, `is_superset_of` | `bool`, `void`, `T[]` | — | Extends `IReadOnlyCollection<T>` with unique membership and set algebra. |
| `IMap<K, V>`: `size`, `is_empty`, `clear`, `contains_key`, `contains_value`, `get`, `get_or_default`, `put`, `remove`, `keys`, `values`, `entries` | varies | `KeyNotFoundException` (`get`) | Extends `IStringable` with associative key-value operations. |

## Iteration & Read-Only Collection Contracts

The traversal hierarchy begins with `IIterator<T>` and `IIterable<T>`. An `IIterator<T>` exposes a two-step pull protocol: `bool has_next()` reports whether at least one unvisited element remains, and `T next()` advances the cursor and returns the next element. Concrete iterators throw [`NoSuchElementException`](../core/exceptions.md) when `next()` is called after `has_next()` returns `false`. `IIterable<T>` exposes `IIterator<T> iterator()` to produce a fresh traversal cursor over the container.

```solix
public interface IIterator<T> {
    bool has_next();
    T next();
}

public interface IIterable<T> {
    IIterator<T> iterator();
}
```

`IReadOnlyCollection<T>` extends both `IIterable<T>` and `IStringable`, forming the common read-only surface shared by linear collections and sets. It guarantees four operations: `int32 size()` returns the current element count, `bool is_empty()` returns `true` when `size() == 0`, `bool contains(T item)` tests membership (typically via [`Collections::are_equal`](collections_util.md) or key comparison/hashing), and `String to_string()` renders a human-readable representation.

```solix
public interface IReadOnlyCollection<T> extends IIterable<T>, IStringable {
    int32 size();
    bool is_empty();
    bool contains(T item);
    String to_string();
}
```

## Mutable Collection, List & Deque Contracts

`ICollection<T>` extends `IReadOnlyCollection<T>` with mutating operations and array export. Calling `void add(T item)` inserts an element, `bool remove(T item)` removes the first matching occurrence and returns `true` if the collection changed, `void clear()` resets the collection to empty (releasing ARC references to stored elements), and `T[] to_array()` allocates a new dense array containing the collection's elements in iteration order.

`IList<T>` extends `ICollection<T>` for zero-based positional access. `T get(int32 index)` and `T set(int32 index, T item)` read or overwrite the element at `index` (returning the previous element from `set`). `void insert(int32 index, T item)` shifts or links a new element at `index` (`0 <= index <= size()`), `T remove_at(int32 index)` removes and returns the element at `index`, and `int32 index_of(T item)` returns the zero-based index of the first matching element or `-1` if absent. Out-of-range indices throw [`IndexOutOfBoundsException`](../core/exceptions.md).

`IDeque<T>` extends `ICollection<T>` for double-ended insertion, removal, and inspection. `void add_first(T item)` and `void add_last(T item)` append to the front or back; `T remove_first()` and `T remove_last()` detach and return the front or back element; and `T peek_first()` and `T peek_last()` return the front or back element without removing it. Empty-deque removals and peeks throw `NoSuchElementException`.

```solix
public interface ICollection<T> extends IReadOnlyCollection<T> {
    void add(T item);
    bool remove(T item);
    void clear();
    T[] to_array();
}

public interface IList<T> extends ICollection<T> {
    T get(int32 index);
    T set(int32 index, T item);
    void insert(int32 index, T item);
    T remove_at(int32 index);
    int32 index_of(T item);
}

public interface IDeque<T> extends ICollection<T> {
    void add_first(T item);
    void add_last(T item);
    T remove_first();
    T remove_last();
    T peek_first();
    T peek_last();
}
```

> [!IMPORTANT]
> `ISet<T>` extends `IReadOnlyCollection<T>` rather than `ICollection<T>` because set insertion returns a `bool` (`true` if the element was newly inserted, `false` if it was already present) instead of `void`.

## Set & Associative Map Contracts

`ISet<T>` models a duplicate-free collection with in-place set algebra. Alongside `bool add(T item)`, `bool remove(T item)`, `void clear()`, and `T[] to_array()`, it defines `void union_with(ISet<T> other)` (adds all elements from `other`), `void intersect_with(ISet<T> other)` (retains only elements also in `other`), `void difference_with(ISet<T> other)` (removes all elements present in `other`), `bool is_subset_of(ISet<T> other)`, and `bool is_superset_of(ISet<T> other)`. Implementations include [`HashSet`](hash_set.md) and [`TreeSet`](tree_set.md).

`IMap<K, V>` extends `IStringable` to represent a key-to-value dictionary. It provides `int32 size()`, `bool is_empty()`, `void clear()`, `bool contains_key(K key)`, `bool contains_value(V value)`, `V get(K key)` (which throws [`KeyNotFoundException`](../core/exceptions.md) when `key` is absent), `V get_or_default(K key, V default_val)`, `void put(K key, V value)` (inserting or overwriting the mapping for `key`), and `V remove(K key)` (returning the removed value or `default(V)` when `key` is absent). Materialized snapshot views are exposed via `List<K> keys()`, `List<V> values()`, and `List<KeyValuePair<K, V>> entries()`. Implementations include [`HashMap`](hash_map.md) and [`TreeMap`](tree_map.md).

```solix
public interface ISet<T> extends IReadOnlyCollection<T> {
    bool add(T item);
    bool remove(T item);
    void clear();
    T[] to_array();
    void union_with(ISet<T> other);
    void intersect_with(ISet<T> other);
    void difference_with(ISet<T> other);
    bool is_subset_of(ISet<T> other);
    bool is_superset_of(ISet<T> other);
}

public interface IMap<K, V> extends IStringable {
    int32 size();
    bool is_empty();
    void clear();
    bool contains_key(K key);
    bool contains_value(V value);
    V get(K key);
    V get_or_default(K key, V default_val);
    void put(K key, V value);
    V remove(K key);
    List<K> keys();
    List<V> values();
    List<KeyValuePair<K, V>> entries();
}
```

## Example

The following `GL-0011`-compliant program programs against `IList<String>`, `IIterable<String>`, `IIterator<String>`, and `IMap<String, int32>` interfaces rather than concrete types, demonstrating polymorphic traversal and lookup.

```solix
package example.collections.interfaces;

import solix.collections.IList;
import solix.collections.IIterator;
import solix.collections.IMap;
import solix.collections.List;
import solix.collections.HashMap;
import solix.io.Console;
import solix.core.String;

public class Main {
    private static void print_collection(IList<String> items) {
        IIterator<String> cursor = items.iterator();
        while (cursor.has_next()) {
            Console::println(cursor.next());
        }
    }

    public static int32 main() {
        IList<String> names = new List<String>();
        names.add(new String("alpha"));
        names.add(new String("beta"));
        Main::print_collection(names);

        IMap<String, int32> scores = new HashMap<String, int32>();
        scores.put(new String("alpha"), 10);
        int32 alpha_score = scores.get_or_default(new String("alpha"), 0);
        Console::println(String::from_int32(alpha_score));
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Collections Index`](README.md) — Parent `solix.collections` category overview and container index.
- [`Core Interfaces`](../core/interfaces.md) — Defines `IStringable`, which `IReadOnlyCollection<T>` and `IMap<K, V>` extend.
- [`Core Exceptions`](../core/exceptions.md) — Defines `NoSuchElementException`, `IndexOutOfBoundsException`, and `KeyNotFoundException` thrown by interface implementations.
- [`List`](list.md) — Supplies the `List<T>` return type used by `IMap::keys`, `IMap::values`, and `IMap::entries`.
- [`KeyValuePair`](key_value_pair.md) — Supplies `KeyValuePair<K, V>` returned in `IMap::entries()`.

### Used By / Referenced From
- [`Collections Index`](README.md) — Lists `interfaces.md` as the foundational contract specification for `solix.collections`.
- [`List`](list.md) — Implements `IList<T>`, `ICollection<T>`, `IIterable<T>`, and `ListIterator<T> : IIterator<T>`.
- [`LinkedList`](linked_list.md) — Implements `IList<T>`, `IDeque<T>`, `ICollection<T>`, and `IIterable<T>`.
- [`HashMap`](hash_map.md) — Implements `IMap<K, V>`.
- [`TreeMap`](tree_map.md) — Implements `IMap<K, V>`.
- [`HashSet`](hash_set.md) — Implements `ISet<T>`, `IReadOnlyCollection<T>`, and `IIterable<T>`.
- [`TreeSet`](tree_set.md) — Implements `ISet<T>`, `IReadOnlyCollection<T>`, and `IIterable<T>`.
