# `solix.collections` — Tree Map

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/TreeMap.slx`](../../../../libraries/solixlib/src/collections/TreeMap.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`TreeMap<K, V>` is the standard ordered associative map in `package solix.collections;`, implementing [`IMap<K, V>`](interfaces.md) and [`IStringable`](../core/interfaces.md). Unlike [`HashMap<K, V>`](hash_map.md), which stores entries in unordered hash buckets, `TreeMap<K, V>` maintains keys in sorted order inside a self-balancing AVL binary search tree of `TreeMapNode<K, V>` nodes. Lookup, insertion, removal, and navigable boundary queries (`first_key`, `last_key`, `floor_key`, `ceiling_key`, `lower_key`, `higher_key`) all execute in worst-case $O(\log n)$ time.

Implemented in pure Solix bytecode with zero `__native_solixlib` FFI dependencies, `TreeMap<K, V>` is explicitly engineered for deterministic Automatic Reference Counting (ARC) without reference cycles. Each `TreeMapNode<K, V>` holds strong references to `left_child` and `right_child`, but declares its upward link as `public weak TreeMapNode<K, V> parent_node`. Because `parent_node` is `weak`, parent-child pointer pairs never form strong ARC cycles. In addition, `TreeMap` defines a deterministic destructor `~TreeMap()` that invokes `this.clear()`, recursively unlinking `left_child`, `right_child`, and `parent_node` across every subtree (`clear_subtree`) so large trees are dismantled cleanly when destroyed.

> [!NOTE]
> Use `TreeMap<K, V>` when sorted key iteration or floor/ceiling/range queries are required. When ordering is unnecessary and amortized $O(1)$ lookups are preferred, use [`HashMap<K, V>`](hash_map.md). For sorted unique sets backed by `TreeMap`, see [`TreeSet<T>`](tree_set.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `TreeMap()` / `TreeMap(int32(*)(K, K) comparator)` / `~TreeMap()` | `TreeMap<K, V>` / — | — | Constructs an AVL-balanced map with default or custom comparator; destructor calls `clear()`. |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries entry count/emptiness or iteratively breaks all tree links. |
| `contains_key(K)` / `contains_value(V)` | `bool` | — | $O(\log n)$ key lookup or $O(n)$ value scan. |
| `get(K lookup_key)` | `V` | `KeyNotFoundException` | Returns mapped value in $O(\log n)$ or throws if absent. |
| `get_or_default(K lookup_key, V default_val)` | `V` | — | Returns mapped value or `default_val` if absent. |
| `put(K, V)` / `remove(K)` | `void` / `V` | — | Inserts/updates or removes key in $O(\log n)$ while preserving AVL balance. |
| `first_key()` / `last_key()` | `K` | `NoSuchElementException` | Returns minimum or maximum key in the tree. |
| `floor_key(K)` / `ceiling_key(K)` / `lower_key(K)` / `higher_key(K)` | `K` | `NoSuchElementException` | Navigable predecessor/successor queries (`<=`, `>=`, `<`, `>`). |
| `keys()` / `values()` / `entries()` | `List<K>` / `List<V>` / `List<KeyValuePair<K, V>>` | — | In-order ascending snapshots of keys, values, or key-value pairs. |
| `for_each(void(*)(K, V))` / `to_string()` | `void` / `String` | — | In-order entry traversal or formatted `"{k=v, ...}"` string. |

## Constructors and Key Comparator Contract

`TreeMap<K, V>` provides two public constructors:

```solix
public TreeMap()
public TreeMap(int32(*)(K, K) comparator)
```

When a custom `int32(*)(K, K)` comparator function pointer is supplied, `compare_keys(first_key, second_key)` delegates all ordering decisions directly to `custom_comparator(first_key, second_key)`. When `custom_comparator` is `null`, `compare_keys` applies the default ordering protocol: `null` is treated as strictly less than any non-null key (`null == null` returns `0`, `first_key == null` returns `-1`, `second_key == null` returns `1`); if both keys are [`String`](../core/string.md), it delegates to `String::compare_to`; if `first_key instanceof IComparable`, it delegates to [`IComparable<K>::compare_to`](../core/interfaces.md); otherwise it falls back to primitive `<` and `>` comparisons.

> [!IMPORTANT]
> The comparator or `IComparable<K>` implementation **MUST** define a consistent total order across all keys inserted into the `TreeMap`. Mutating a key in place in a way that alters its sort order after insertion corrupts tree invariants.

## AVL Tree Balancing and Node Lifecycle

Every `TreeMapNode<K, V>` tracks an `int32 height` initialized to `1`. The balance factor of a node is `height(left_child) - height(right_child)`. After inserting a new leaf in `put` or unlinking a node in `remove`, `TreeMap` calls `rebalance_ancestors(starting_node)` to walk upward along `weak parent_node` links, recomputing heights and restoring the AVL invariant (`-1 <= balance_factor <= 1`) via single (`rotate_right`, `rotate_left`) or double (`rotate_left` + `rotate_right` for Left-Right; `rotate_right` + `rotate_left` for Right-Left) rotations.

During `remove(target_key)`, if the target node has both `left_child` and `right_child`, `TreeMap` locates the in-order successor (`find_min_node(node_to_remove.right_child)`), copies the successor's `key` and `value` into `node_to_remove`, and unlinks the successor node instead. The unlinked node's `left_child`, `right_child`, and `parent_node` references are explicitly nulled before `rebalance_ancestors` runs.

## Public Methods, Navigable Queries, and Error Behavior

`TreeMap<K, V>` implements all `IMap<K, V>` operations, six navigable key queries, and deterministic cleanup:

```solix
public int32 size()
public bool is_empty()
public void clear()
~TreeMap()
public bool contains_key(K lookup_key)
public bool contains_value(V target_value)
public V get(K lookup_key)
public V get_or_default(K lookup_key, V default_val)
public void put(K insert_key, V insert_value)
public V remove(K target_key)
public K first_key()
public K last_key()
public K floor_key(K target_key)
public K ceiling_key(K target_key)
public K lower_key(K target_key)
public K higher_key(K target_key)
public List<K> keys()
public List<V> values()
public List<KeyValuePair<K, V>> entries()
public void for_each(void(*)(K, V) action_callback)
public String to_string()
```

`get(lookup_key)` throws [`KeyNotFoundException`](../core/exceptions.md) (`"Key not found in TreeMap"`) if `lookup_key` is absent, while `get_or_default(lookup_key, default_val)` returns `default_val`. `put(insert_key, insert_value)` updates `value` in place when `compare_keys` returns `0`, or inserts a new node and rebalances. `remove(target_key)` returns the previous value or `default(V)` when absent. `contains_value(target_value)` performs a linear scan over `this.values()`.

The six navigable key queries return keys relative to the sorted order:
* `first_key()` and `last_key()` return the minimum and maximum keys in the map, throwing [`NoSuchElementException`](../core/exceptions.md) (`"TreeMap is empty"`) when empty.
* `floor_key(target_key)` returns the greatest key `<= target_key`, and `ceiling_key(target_key)` returns the least key `>= target_key`.
* `lower_key(target_key)` returns the greatest key strictly `< target_key`, and `higher_key(target_key)` returns the least key strictly `> target_key`.

All four boundary queries (`floor_key`, `ceiling_key`, `lower_key`, `higher_key`) throw `NoSuchElementException` when no qualifying key exists in the tree. `keys()`, `values()`, `entries()`, `for_each(action_callback)`, and `to_string()` all traverse the AVL tree in ascending in-order sequence.

> [!WARNING]
> Calling `first_key()`, `last_key()`, `floor_key()`, `ceiling_key()`, `lower_key()`, or `higher_key()` when no matching key exists throws `NoSuchElementException`. Check `is_empty()` or guard with `try`/`catch` when querying boundary keys.

## Usage Example

```solix
package examples.collections.treemap;

import solix.collections.List;
import solix.collections.TreeMap;
import solix.core.NoSuchElementException;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        TreeMap<int32, String> status_codes = new TreeMap<int32, String>();
        status_codes.put(500, new String("Internal Server Error"));
        status_codes.put(200, new String("OK"));
        status_codes.put(404, new String("Not Found"));
        status_codes.put(301, new String("Moved Permanently"));

        Console::println("First key: " + status_codes.first_key());
        Console::println("Floor of 400: " + status_codes.floor_key(400));
        Console::println("Ceiling of 400: " + status_codes.ceiling_key(400));
        Console::println("Ordered map: " + status_codes.to_string());

        List<int32> ordered_keys = status_codes.keys();
        Console::println("Key count: " + ordered_keys.size());

        try {
            int32 lower_than_min = status_codes.lower_key(200);
            Console::println(lower_than_min);
        } catch (NoSuchElementException boundary_error) {
            Console::println("Expected boundary error: " + boundary_error.get_message());
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent `solix.collections` package overview.
- [`solix.collections` Interfaces](interfaces.md) — Defines `IMap<K, V>` implemented by `TreeMap<K, V>`.
- [`IComparable`](../core/interfaces.md) — Defines the default key ordering interface checked by `TreeMap::compare_keys`.
- [`KeyValuePair`](key_value_pair.md) — Defines the entry tuple returned by `TreeMap::entries()`.
- [`Exceptions`](../core/exceptions.md) — Defines `KeyNotFoundException` and `NoSuchElementException` thrown by `TreeMap`.

### Used By / Referenced From
- [Collections Index](README.md) — Indexes `tree_map.md` as the standard AVL-ordered map specification.
- [`TreeSet`](tree_set.md) — Wraps `TreeMap<T, bool>` internally to implement ordered unique sets and `subset` range queries.
