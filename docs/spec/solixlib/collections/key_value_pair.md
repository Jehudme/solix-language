# `solix.collections` — Key Value Pair

| Field | Value |
| :--- | :--- |
| **Tier** | Leaf Specification |
| **Architecture** | `solixlib` |
| **Status** | Normative Reference |
| **Source Scope** | [`libraries/solixlib/src/collections/KeyValuePair.slx`](../../../../libraries/solixlib/src/collections/KeyValuePair.slx) |
| **Last Verified** | `2026-12-04` |

## Summary

The `KeyValuePair<K, V>` class in `package solix.collections;` provides a lightweight, ordered two-element container pairing a map key of type `K` with its associated value of type `V`. Its primary role in the standard library is serving as the element type returned by [`IMap<K, V>::entries()`](interfaces.md), allowing callers of [`HashMap`](hash_map.md) and [`TreeMap`](tree_map.md) to materialize, iterate, and inspect key-value associations uniformly as a [`List`](list.md) of pairs.

Implemented entirely in pure Solix bytecode without `__native_solixlib` FFI calls, `KeyValuePair<K, V>` stores two public instance fields (`key` and `value`) and implements [`IStringable`](../core/interfaces.md). Under Solix Automatic Reference Counting (ARC), each `KeyValuePair<K, V>` instance holds strong references to both `key` and `value` for the lifetime of the pair (or until either field is reassigned), releasing them deterministically when the pair's reference count drops to zero.

> [!NOTE]
> Entries returned by `HashMap::entries()` and `TreeMap::entries()` are newly allocated `KeyValuePair<K, V>` snapshots copying the key and value references at call time. Mutating a returned `KeyValuePair`'s public `key` or `value` field does not modify the originating map's internal entry.

## Method Summary

| Method / Member | Returns | Throws / Traps | Description |
| :--- | :--- | :--- | :--- |
| `key` / `value` | `K` / `V` | — | Public fields storing the entry's key and value. |
| `KeyValuePair(K key, V value)` | `KeyValuePair<K, V>` | — | Constructs a key-value pair storing `key` and `value`. |
| `get_key()` / `get_value()` | `K` / `V` | — | Accessors returning `this.key` and `this.value`. |
| `to_string()` | `String` | — | Formats `"<key>=<value>"`. |

## Representation, Fields & Constructor

`KeyValuePair<K, V>` exposes its two fields directly as `public K key;` and `public V value;` alongside the single two-argument constructor `public KeyValuePair(K key, V value)`. Because no validation or hashing is performed at construction time, `null` keys or values are accepted whenever permitted by `K` and `V`.

```solix
public class KeyValuePair<K, V> implements IStringable {
    public K key;
    public V value;

    public KeyValuePair(K key, V value);
}
```

Because `key` and `value` are stored directly in the object header's field slots without wrapper indirection, `KeyValuePair<K, V>` carries minimal per-instance memory overhead. Both fields remain mutable after construction, though callers treating pairs as immutable entry snapshots should prefer the accessor methods.

## Public Methods & Formatting

`KeyValuePair<K, V>` exposes two accessor methods and a string formatter implementing `IStringable`. Calling `public K get_key()` returns `this.key`, and `public V get_value()` returns `this.value`. Calling `public String to_string()` constructs a [`String`](../core/string.md) formatted as `[<key>: <value>]` via string concatenation (`new String("[" + this.key + ": " + this.value + "]")`).

```solix
public K get_key();
public V get_value();
public String to_string();
```

`KeyValuePair<K, V>` does not implement `IEquatable<T>`, `IHashable`, or `IComparable<T>`, and it throws no collection-specific exceptions or `E033x` diagnostics. Equality checks on a `List<KeyValuePair<K, V>>` therefore fall back to reference identity unless callers compare `get_key()` and `get_value()` explicitly.

## Example

The following `GL-0011`-compliant example constructs `KeyValuePair<String, int32>` instances directly and iterates over pairs returned from a `TreeMap<String, int32>`.

```solix
package example.collections.kvp;

import solix.collections.KeyValuePair;
import solix.collections.List;
import solix.collections.TreeMap;
import solix.io.Console;
import solix.core.String;

public class Main {
    public static int32 main() {
        KeyValuePair<String, int32> header_pair = new KeyValuePair<String, int32>(
            new String("timeout_ms"),
            5000
        );
        Console::println(header_pair.to_string());

        TreeMap<String, int32> port_map = new TreeMap<String, int32>();
        port_map.put(new String("http"), 80);
        port_map.put(new String("https"), 443);

        List<KeyValuePair<String, int32>> entry_list = port_map.entries();
        int32 entry_index = 0;
        while (entry_index < entry_list.size()) {
            KeyValuePair<String, int32> current_pair = entry_list.get(entry_index);
            Console::println(current_pair.get_key() + ": " + String::from_int32(current_pair.get_value()));
            entry_index = entry_index + 1;
        }
        return 0;
    }
}
```

---

## References

### Uses / Redirects To
- [`Collections Index`](README.md) — Parent `solix.collections` category overview.
- [`Core Interfaces`](../core/interfaces.md) — Defines `IStringable` implemented by `KeyValuePair<K, V>`.
- [`String`](../core/string.md) — Documents the `String` type returned by `to_string()`.

### Used By / Referenced From
- [`Collections Index`](README.md) — Indexes `key_value_pair.md` under `solix.collections`.
- [`Interfaces`](interfaces.md) — References `KeyValuePair<K, V>` in the `IMap<K, V>::entries()` contract.
- [`HashMap`](hash_map.md) — Allocates `KeyValuePair<K, V>` instances when materializing `entries()`.
- [`TreeMap`](tree_map.md) — Allocates `KeyValuePair<K, V>` instances in sorted key order when materializing `entries()`.
