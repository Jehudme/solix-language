# `solix.collections` — Hash Set

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/HashSet.slx`](../../../../libraries/solixlib/src/collections/HashSet.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`HashSet<T>` is the standard unordered unique-element set in `package solix.collections;`, implementing [`ISet<T>`](interfaces.md), `IReadOnlyCollection<T>`, `IIterable<T>`, and [`IStringable`](../core/interfaces.md). Alongside it, `HashSet.slx` exports `HashSetIterator<T>` implementing [`IIterator<T>`](interfaces.md) for cursor-based traversal. `HashSet<T>` delegates all storage, hashing, equality comparison, and dynamic resizing to an internal `HashMap<T, bool>` instance (`internal_map`), mapping each present element to `true`.

Implemented in pure Solix bytecode with zero `__native_solixlib` FFI backing, `HashSet<T>` inherits deterministic Automatic Reference Counting (ARC) behavior directly from [`HashMap`](hash_map.md). Elements inserted into the set are strongly retained as keys inside `internal_map`, and calling `clear()` or `remove(item)` releases those key references immediately. Because `HashSetIterator<T>` captures a snapshot `List<T>` via `internal_map.keys()` at construction time, iterating over a `HashSet<T>` is immune to structural mutations made to the set after `iterator()` is called.

> [!NOTE]
> `HashSet<T>` does not guarantee sorted iteration order. When elements must be traversed in ascending order or queried by range (`first`, `last`, `subset`), use [`TreeSet<T>`](tree_set.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `HashSet(...)` (8 overloads) | `HashSet<T>` | — | Constructs a set with optional capacity, `hasher`, `key_equality`, `T[]`, or `ICollection<T>`. |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries element count/emptiness or removes all entries. |
| `contains(T item)` / `add(T item)` / `remove(T item)` | `bool` | `OutOfMemoryException` (`add` rehash overflow) | Membership test, insertion (`true` if newly added), or removal (`true` if existed). |
| `to_array()` / `to_list()` / `iterator()` / `for_each(...)` | `T[]` / `List<T>` / `IIterator<T>` / `void` | `NoSuchElementException` (`next()`) | Copies elements, opens `HashSetIterator<T>`, or runs a callback per item. |
| `union_with` / `intersect_with` / `difference_with` (`HashSet<T>` \| `ISet<T>`) | `void` | — | Mutates `this` in place with set union, intersection, or difference. |
| `is_subset_of` / `is_superset_of` (`HashSet<T>` \| `ISet<T>`) | `bool` | — | Tests subset or superset relationships against another set. |
| `to_string()` | `String` | — | Formats set elements as a string representation. |

## Constructors and Hashing Delegation

`HashSet<T>` provides eight public constructors covering default allocation, initial capacity hints, custom hash/equality function pointers, and bulk population from arrays or existing collections:

```solix
public HashSet()
public HashSet(int32 initial_capacity)
public HashSet(int32(*)(T) hasher)
public HashSet(int32 initial_capacity, int32(*)(T) hasher)
public HashSet(int32(*)(T) hasher, bool(*)(T, T) key_equality)
public HashSet(int32 initial_capacity, int32(*)(T) hasher, bool(*)(T, T) key_equality)
public HashSet(T[] items)
public HashSet(ICollection<T> other_collection)
```

The first six constructors forward their `initial_capacity`, `hasher`, and `key_equality` arguments directly to `new HashMap<T, bool>(...)`, inheriting `HashMap`'s 75% load-factor resizing, `String`/`IHashable`/`Primitives::hash_any` dispatch, and `OutOfMemoryException` guard at `1073741824` buckets. The array constructor `HashSet(T[] items)` and collection constructor `HashSet(ICollection<T> other_collection)` are both null-safe: if the input is `null`, they construct an empty set; otherwise, they insert every element via `add`, automatically deduplicating repeats.

## Membership, Iteration, and `HashSetIterator<T>`

Core membership and conversion operations delegate to `internal_map`:

```solix
public int32 size()
public bool is_empty()
public void clear()
public bool contains(T item)
public bool add(T item)
public bool remove(T item)
public T[] to_array()
public List<T> to_list()
public IIterator<T> iterator()
public void for_each(void(*)(T) action_callback)
public String to_string()
```

`add(item)` checks `internal_map.contains_key(item)` first; if present, it returns `false` without modifying the map, and otherwise inserts `(item, true)` and returns `true`. `remove(item)` similarly returns `false` when `item` is absent or removes it from `internal_map` and returns `true`. `to_list()` returns `internal_map.keys()`, `to_array()` converts that list to `T[]`, and `to_string()` formats the element list via [`Collections::to_string<T>`](collections_util.md). `for_each(action_callback)` is a no-op when `action_callback == null`.

`iterator()` returns a `HashSetIterator<T>` initialized with `internal_map.keys()`:

```solix
public class HashSetIterator<T> implements IIterator<T> {
    public HashSetIterator(List<T> keys)
    public bool has_next()
    public T next()
}
```

Calling `next()` after `has_next()` returns `false` throws [`NoSuchElementException`](../core/exceptions.md) (`"Iterator exhausted"`).

## Set Algebra Operations

`HashSet<T>` implements all five in-place and relational set algebra methods required by `ISet<T>`, each overloaded for both concrete `HashSet<T>` and interface `ISet<T>` arguments:

```solix
public void union_with(HashSet<T> other_set)
public void union_with(ISet<T> other_set)
public void intersect_with(HashSet<T> other_set)
public void intersect_with(ISet<T> other_set)
public void difference_with(HashSet<T> other_set)
public void difference_with(ISet<T> other_set)
public bool is_subset_of(HashSet<T> other_set)
public bool is_subset_of(ISet<T> other_set)
public bool is_superset_of(HashSet<T> other_set)
public bool is_superset_of(ISet<T> other_set)
```

* `union_with(other_set)` adds every element from `other_set` into `this`, treating a `null` argument as a no-op.
* `intersect_with(other_set)` retains only elements also present in `other_set`; if `other_set == null`, it calls `this.clear()` because the intersection with an empty/null set is empty.
* `difference_with(other_set)` removes every element of `other_set` from `this`, treating `null` as a no-op.
* `is_subset_of(other_set)` returns `false` when `other_set == null` or `this.size() > other_set.size()`, and otherwise checks that every element of `this` is contained in `other_set`.
* `is_superset_of(other_set)` returns `true` when `other_set == null`, returns `false` when `other_set.size() > this.size()`, and otherwise checks that every element of `other_set` is contained in `this`.

> [!WARNING]
> Passing `null` to `intersect_with` clears the receiver `HashSet<T>` rather than acting as a no-op. Verify non-nullity before calling `intersect_with` if `null` represents an optional or uninitialized filter.

## Usage Example

```solix
package examples.collections.hashset;

import solix.collections.HashSet;
import solix.collections.IIterator;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        HashSet<String> backend_roles = new HashSet<String>();
        backend_roles.add(new String("admin"));
        backend_roles.add(new String("editor"));
        backend_roles.add(new String("admin"));

        HashSet<String> audit_roles = new HashSet<String>();
        audit_roles.add(new String("editor"));
        audit_roles.add(new String("viewer"));

        backend_roles.union_with(audit_roles);
        Console::println("Combined size: " + backend_roles.size());
        Console::println("Is superset of audit: " + backend_roles.is_superset_of(audit_roles));

        IIterator<String> role_cursor = backend_roles.iterator();
        while (role_cursor.has_next()) {
            Console::println("Role: " + role_cursor.next().to_string());
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent `solix.collections` package overview.
- [`HashMap`](hash_map.md) — Provides the backing separate-chaining table, custom hasher/equality support, and resizing behavior used by `HashSet<T>`.
- [`solix.collections` Interfaces](interfaces.md) — Defines `ISet<T>`, `IIterator<T>`, `IIterable<T>`, and `IReadOnlyCollection<T>`.
- [`Collections` Utility](collections_util.md) — Supplies `Collections::to_string<T>` used by `HashSet::to_string()`.
- [`Exceptions`](../core/exceptions.md) — Defines `NoSuchElementException` thrown by `HashSetIterator::next()`.

### Used By / Referenced From
- [Collections Index](README.md) — Indexes `hash_set.md` as the standard hash-backed unique set specification.
