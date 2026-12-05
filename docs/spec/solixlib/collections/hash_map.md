# `solix.collections` — Hash Map

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/HashMap.slx`](../../../../libraries/solixlib/src/collections/HashMap.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

`HashMap<K, V>` is the standard unordered associative dictionary in `package solix.collections;`, implementing [`IMap<K, V>`](interfaces.md) and [`IStringable`](../core/interfaces.md). It maps keys to values in amortized $O(1)$ time using a separate-chaining hash table backed by a contiguous bucket array of singly linked `HashMapEntry<K, V>` nodes. Each entry caches its computed 32-bit non-negative `hash_code` alongside `key`, `value`, and `next_entry` so bucket traversal and table resizing avoid recomputing key hashes.

Implemented entirely in pure Solix bytecode with zero `__native_solixlib` FFI dependencies, `HashMap<K, V>` participates directly in deterministic Automatic Reference Counting (ARC). The map retains strong references to its `table` array and every `HashMapEntry<K, V>` chain, which in turn retain strong references to stored `key` and `value` objects. Because `HashMapEntry<K, V>` links only forward via `next_entry` without parent back-pointers, chains are acyclic; calling `clear()` iterates over every bucket slot and sets `this.table[bucket_index] = null`, deterministically releasing all entry chains and stored key-value references.

> [!NOTE]
> `HashMap<K, V>` does not preserve insertion or sorted key order. When ordered traversal or range/navigable queries (`first_key`, `floor_key`, `ceiling_key`) are required, use [`TreeMap<K, V>`](tree_map.md). For unique element sets backed by `HashMap`, see [`HashSet<T>`](hash_set.md).

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `HashMap(...)` (6 overloads) | `HashMap<K, V>` | — | Constructs a map with optional initial capacity, custom `hasher`, and `key_equality` callbacks. |
| `size()` / `is_empty()` / `clear()` | `int32` / `bool` / `void` | — | Queries entry count/emptiness or clears all hash buckets. |
| `contains_key(K)` / `contains_value(V)` | `bool` | — | Tests key presence ($O(1)$ avg) or value presence ($O(n)$ scan). |
| `get(K lookup_key)` | `V` | `KeyNotFoundException` | Returns the value mapped to `lookup_key` or throws if absent. |
| `get_or_default(K lookup_key, V default_val)` | `V` | — | Returns the mapped value or `default_val` if absent. |
| `put(K insert_key, V insert_value)` | `void` | `OutOfMemoryException` (resize beyond `2^30`) | Inserts or updates a key-value mapping, rehashing at 0.75 load factor. |
| `remove(K target_key)` | `V` | — | Removes `target_key` and returns its previous value (`default(V)` if absent). |
| `keys()` / `values()` / `entries()` | `List<K>` / `List<V>` / `List<KeyValuePair<K, V>>` | — | Materializes snapshot lists of keys, values, or `KeyValuePair<K, V>` entries. |
| `for_each(void(*)(K, V) action_callback)` / `to_string()` | `void` / `String` | — | Invokes `action_callback` over each entry or formats `"{k=v, ...}"`. |

## Constructors, Capacity, and Load-Factor Resizing

`HashMap<K, V>` exposes six public constructors allowing callers to customize initial bucket capacity, key hashing via an `int32(*)(K)` function pointer, and key equality via a `bool(*)(K, K)` function pointer:

```solix
public HashMap()
public HashMap(int32 initial_capacity)
public HashMap(int32(*)(K) hasher)
public HashMap(int32 initial_capacity, int32(*)(K) hasher)
public HashMap(int32(*)(K) hasher, bool(*)(K, K) key_equality)
public HashMap(int32 initial_capacity, int32(*)(K) hasher, bool(*)(K, K) key_equality)
```

When `initial_capacity` is omitted, `HashMap` allocates a 16-bucket table with `resize_threshold = 12`. When `initial_capacity` is supplied, values less than `4` are clamped up to `4`, and `resize_threshold` is set to `(initial_capacity / 4) * 3` (a 75% load factor). Whenever `put` inserts a new key and `entry_count >= resize_threshold`, the map checks whether `table.length >= 1073741824`; if so, it throws [`OutOfMemoryException`](../core/exceptions.md) (`"HashMap maximum capacity exceeded"`). Otherwise, `resize` allocates a new bucket array of `table.length * 2` slots, updates `resize_threshold` to `(new_capacity / 4) * 3`, and relinks existing `HashMapEntry<K, V>` nodes into their new buckets without reallocating entry objects.

## Key Hashing and Equality Contracts

Every lookup, insertion, and removal computes a non-negative 32-bit hash via `calculate_hash` and maps it to a bucket index via `hash_val % table_length` (normalizing negative remainders by adding `table_length`). The hash resolution order is deterministic:

1. If `lookup_key == null`, the hash is `0`.
2. If a `custom_hasher` function pointer was provided to the constructor, `HashMap` invokes `custom_hasher(lookup_key) & 0x7FFFFFFF`.
3. Otherwise, if `lookup_key instanceof String`, it calls `((String)lookup_key).hash_code() & 0x7FFFFFFF`.
4. Otherwise, if `lookup_key instanceof IHashable`, it calls `((IHashable)lookup_key).hash_code() & 0x7FFFFFFF`.
5. For all other types (including primitives), it delegates to [`Primitives::hash_any<K>(lookup_key)`](../core/primitives.md) masked with `& 0x7FFFFFFF`.

When scanning a bucket chain, `HashMap` first compares `current_entry.hash_code == hash_val` before invoking `check_keys_equal`. If a `key_equality_fn` was supplied, it invokes `key_equality_fn(first_key, second_key)`. Otherwise, it checks reference/primitive equality (`first_key == second_key`), rejects asymmetric `null` pairs, dispatches `String::equals` when both keys are `String`, dispatches [`IEquatable<K>::equals`](../core/interfaces.md) when `first_key instanceof IEquatable`, and returns `false` otherwise.

> [!IMPORTANT]
> Custom `hasher` and `key_equality` function pointers **MUST** remain consistent: if `key_equality(first_key, second_key)` returns `true`, `hasher(first_key)` and `hasher(second_key)` **MUST** produce equal values.

## Public Methods, Views, and Error Behavior

`HashMap<K, V>` implements the full `IMap<K, V>` surface plus `for_each`:

```solix
public int32 size()
public bool is_empty()
public void clear()
public bool contains_key(K lookup_key)
public bool contains_value(V target_value)
public V get(K lookup_key)
public V get_or_default(K lookup_key, V default_val)
public void put(K insert_key, V insert_value)
public V remove(K target_key)
public List<K> keys()
public List<V> values()
public List<KeyValuePair<K, V>> entries()
public void for_each(void(*)(K, V) action_callback)
public String to_string()
```

`size()` returns `entry_count`, `is_empty()` returns `entry_count == 0`, and `clear()` nulls all bucket slots and resets `entry_count` to `0`. `contains_key(lookup_key)` probes the matching bucket chain, whereas `contains_value(target_value)` scans all buckets and compares values using [`Collections::are_equal<V>`](collections_util.md) in $O(n)$ time.

`get(lookup_key)` returns the mapped value if found or throws [`KeyNotFoundException`](../core/exceptions.md) (`"Key not found in HashMap"`) when absent. `get_or_default(lookup_key, default_val)` returns `default_val` without throwing when the key is missing. `put(insert_key, insert_value)` overwrites `current_entry.value` in place if `insert_key` already exists, or prepends a new `HashMapEntry<K, V>` to the bucket head and increments `entry_count` (triggering `resize` if `entry_count >= resize_threshold`). `remove(target_key)` unlinks the matching entry, decrements `entry_count`, and returns its stored value, or returns `default(V)` if the key was not present.

Snapshot views `keys()`, `values()`, and `entries()` allocate and return a [`List`](list.md) sized to `entry_count` containing all keys, values, or [`KeyValuePair<K, V>`](key_value_pair.md) instances in current bucket order. `for_each(action_callback)` invokes `action_callback(key, value)` across all entries (returning immediately as a no-op if `action_callback == null`). `to_string()` formats the map as `"{key: value, ...}"` using [`StringBuilder`](../core/string_builder.md) and `String::from_any`.

> [!WARNING]
> Calling `get(lookup_key)` on an absent key throws `KeyNotFoundException`. Use `contains_key` or `get_or_default` when missing keys are expected.

## Usage Example

```solix
package examples.collections.hashmap;

import solix.collections.HashMap;
import solix.collections.KeyValuePair;
import solix.collections.List;
import solix.core.KeyNotFoundException;
import solix.core.String;
import solix.io.Console;

public class Main {
    public static int32 main() {
        HashMap<String, int32> user_scores = new HashMap<String, int32>(8);
        user_scores.put(new String("alice"), 120);
        user_scores.put(new String("bob"), 95);
        user_scores.put(new String("alice"), 150);

        Console::println("Alice score: " + user_scores.get(new String("alice")));
        Console::println("Charlie fallback: " + user_scores.get_or_default(new String("charlie"), 0));

        List<KeyValuePair<String, int32>> all_entries = user_scores.entries();
        for (int32 entry_index = 0; entry_index < all_entries.size(); entry_index = entry_index + 1) {
            KeyValuePair<String, int32> pair_item = all_entries.get(entry_index);
            Console::println(pair_item.key.to_string() + " => " + pair_item.value);
        }

        try {
            int32 missing_score = user_scores.get(new String("missing"));
            Console::println(missing_score);
        } catch (KeyNotFoundException lookup_error) {
            Console::println("Expected error: " + lookup_error.get_message());
        }
        return 0;
    }
}
```

## References

### Uses / Redirects To
- [Collections Index](README.md) — Parent `solix.collections` package overview comparing `HashMap` against `TreeMap` and linear containers.
- [`solix.collections` Interfaces](interfaces.md) — Defines `IMap<K, V>` implemented by `HashMap<K, V>`.
- [`IHashable` & `IEquatable`](../core/interfaces.md) — Defines the hashing and equality interfaces inspected by `HashMap` for key types.
- [`Primitives`](../core/primitives.md) — Provides `Primitives::hash_any<K>` fallback hashing.
- [`KeyValuePair`](key_value_pair.md) — Defines the entry tuple returned by `HashMap::entries()`.
- [`Exceptions`](../core/exceptions.md) — Defines `KeyNotFoundException` and `OutOfMemoryException` thrown by `HashMap`.

### Used By / Referenced From
- [Collections Index](README.md) — Indexes `hash_map.md` as the standard unordered map specification.
- [`HashSet`](hash_set.md) — Wraps `HashMap<T, bool>` internally to implement unique set membership and set algebra.
